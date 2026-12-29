// SPDX-License-Identifier: GPL-3.0-or-later
//! The browser that takes the pictures: one that is installed, started without a window, with an
//! empty profile, for one page. The page never loads in this app. The profile lets it open web
//! addresses only: no download reaches the Downloads folder, and no link starts another program.

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

/// A page gets this long, then the browser and its children are stopped.
pub const LIMIT: Duration = Duration::from_secs(45);
/// How long the browser itself waits for a page that doesn't finish, in milliseconds.
const PAGE_WAIT: u32 = 25_000;
/// What a browser says is kept up to here; the rest is read and dropped, so it never waits for us.
const SAID: usize = 256 * 1024;
/// A picture of 1280 by 2400 can't be bigger.
const LARGEST: u64 = 40 * 1024 * 1024;

const OPTIONS: &[&str] = &[
    "--headless",
    "--dump-dom",
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-extensions",
    "--disable-sync",
    "--disable-default-apps",
    "--disable-component-update",
    "--disable-background-networking",
    "--disable-breakpad",
    "--no-pings",
    "--mute-audio",
    "--deny-permission-prompts",
    // No question from the keyring or the keychain for an empty profile.
    "--password-store=basic",
    "--use-mock-keychain",
    "--hide-scrollbars",
    "--force-device-scale-factor=1",
    "--window-size=1280,2400",
    "--virtual-time-budget=8000",
];

/// The new profile's only content. 3 blocks every download.
const PROFILE: &str = r#"{"download_restrictions":3,"policy":{"url_blocklist":["*"],"url_allowlist":["http://*","https://*"]}}"#;

/// All a browser gets of this app's surroundings. An AppImage sets library paths that break other
/// programs, and nothing that is only for this app is passed on.
const PASSED_ON: &[&str] = &[
    "HOME",
    "USER",
    "LOGNAME",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "TZ",
    "TMPDIR",
    "http_proxy",
    "https_proxy",
    "no_proxy",
    "HTTPS_PROXY",
    "NO_PROXY",
    // Windows.
    "SystemRoot",
    "SystemDrive",
    "windir",
    "ComSpec",
    "TEMP",
    "TMP",
    "USERNAME",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "ALLUSERSPROFILE",
    "ProgramData",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "ProgramW6432",
    "PROCESSOR_ARCHITECTURE",
    "NUMBER_OF_PROCESSORS",
];

/// An installed browser that can take pictures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Browser {
    #[serde(skip)]
    pub path: PathBuf,
    pub name: String,
    /// "159", or empty when it doesn't say.
    pub version: String,
    /// From Snap, which keeps it out of this app's folder.
    #[serde(skip)]
    pub snap: bool,
}

impl Browser {
    /// How it names itself to a site, HeadlessChrome and all, so the site is asked as the browser asks.
    pub fn agent(&self) -> String {
        let system = if cfg!(windows) {
            "Windows NT 10.0; Win64; x64"
        } else if cfg!(target_os = "macos") {
            "Macintosh; Intel Mac OS X 10_15_7"
        } else {
            "X11; Linux x86_64"
        };
        let v = if self.version.is_empty() {
            "0"
        } else {
            &self.version
        };
        format!(
            "Mozilla/5.0 ({system}) AppleWebKit/537.36 (KHTML, like Gecko) HeadlessChrome/{v}.0.0.0 Safari/537.36"
        )
    }
}

/// Where browsers are installed: name and file, the first one that is there wins.
#[cfg(windows)]
fn places() -> Vec<(&'static str, PathBuf)> {
    let mut out = Vec::new();
    for (name, file) in [
        ("Google Chrome", r"Google\Chrome\Application\chrome.exe"),
        ("Microsoft Edge", r"Microsoft\Edge\Application\msedge.exe"),
        ("Chromium", r"Chromium\Application\chrome.exe"),
        (
            "Brave",
            r"BraveSoftware\Brave-Browser\Application\brave.exe",
        ),
    ] {
        for root in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Some(root) = std::env::var_os(root).map(PathBuf::from) {
                out.push((name, root.join(file)));
            }
        }
    }
    out
}

#[cfg(target_os = "macos")]
fn places() -> Vec<(&'static str, PathBuf)> {
    let mut out = Vec::new();
    for name in [
        "Google Chrome",
        "Microsoft Edge",
        "Chromium",
        "Brave Browser",
    ] {
        let file = format!("Applications/{name}.app/Contents/MacOS/{name}");
        out.push((name, Path::new("/").join(&file)));
        out.extend(dirs::home_dir().map(|h| (name, h.join(&file))));
    }
    out
}

/// The program itself before the names in PATH: those are often scripts that add a person's own options.
#[cfg(all(unix, not(target_os = "macos")))]
fn places() -> Vec<(&'static str, PathBuf)> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    in_path(&path)
}

#[cfg(all(unix, not(target_os = "macos")))]
pub(super) fn in_path(path: &std::ffi::OsStr) -> Vec<(&'static str, PathBuf)> {
    let mut out = Vec::new();
    for (name, files, commands) in [
        (
            "Google Chrome",
            &["/opt/google/chrome/chrome"][..],
            &["google-chrome-stable", "google-chrome"][..],
        ),
        (
            "Microsoft Edge",
            &["/opt/microsoft/msedge/msedge"],
            &["microsoft-edge-stable", "microsoft-edge"],
        ),
        (
            "Chromium",
            &[
                "/usr/lib/chromium/chromium",
                "/usr/lib64/chromium-browser/chromium-browser",
            ],
            &["chromium", "chromium-browser"],
        ),
        (
            "Brave",
            &["/opt/brave.com/brave/brave", "/opt/brave-bin/brave"],
            &["brave-browser", "brave-browser-stable", "brave"],
        ),
    ] {
        out.extend(files.iter().map(|f| (name, PathBuf::from(f))));
        for command in commands {
            // An empty or relative entry is whatever folder the app happens to run in.
            let dirs = std::env::split_paths(path).filter(|d| d.is_absolute());
            out.extend(dirs.map(|d| (name, d.join(command))));
        }
    }
    out
}

#[cfg(unix)]
fn runs(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(windows)]
fn runs(file: &Path) -> bool {
    file.is_file()
}

/// Installed from Snap: its command, or Ubuntu's script that hands over to it.
fn from_snap(file: &Path) -> bool {
    let snap = |p: &Path| p.starts_with("/snap") || p.ends_with("bin/snap");
    if cfg!(not(target_os = "linux")) {
        return false;
    }
    if snap(file) || file.canonicalize().is_ok_and(|p| snap(&p)) {
        return true;
    }
    let mut head = Vec::new();
    let read = std::fs::File::open(file).and_then(|f| f.take(4096).read_to_end(&mut head));
    read.is_ok() && head.starts_with(b"#!") && head.windows(10).any(|w| w == b"/snap/bin/")
}

/// The browser to use, if there is one. One from Snap only when there is no other.
pub fn find() -> Option<Browser> {
    choose(places())
}

pub(super) fn choose(places: Vec<(&'static str, PathBuf)>) -> Option<Browser> {
    let mut found: Vec<(&str, PathBuf, bool)> = places
        .into_iter()
        .filter(|(_, file)| runs(file))
        .map(|(name, file)| {
            let snap = from_snap(&file);
            (name, file, snap)
        })
        .collect();
    found.sort_by_key(|f| f.2);
    // One that can't say its version may be only the start script of a browser that is gone.
    let says = found
        .iter()
        .enumerate()
        .find_map(|(n, f)| Some((n, version(&f.1)?)));
    let (n, version) = says.unwrap_or_default();
    let (name, path, snap) = found.into_iter().nth(n)?;
    Some(Browser {
        version,
        name: name.into(),
        path,
        snap,
    })
}

/// The first number of a version, "159" of "Chromium 159.0.7842.3 built on Debian".
fn major(said: &str) -> Option<String> {
    said.split_whitespace()
        .filter_map(|w| w.split_once('.'))
        .map(|(n, _)| n)
        .find(|n| !n.is_empty() && n.len() < 6 && n.bytes().all(|b| b.is_ascii_digit()))
        .map(String::from)
}

/// On Windows asking the program would open a window; its folder has one with the version's name.
#[cfg(windows)]
fn version(file: &Path) -> Option<String> {
    let mut all: Vec<u32> = std::fs::read_dir(file.parent()?)
        .ok()?
        .filter_map(|e| major(e.ok()?.file_name().to_str()?)?.parse().ok())
        .collect();
    all.sort_unstable();
    all.pop().map(|v| v.to_string())
}

#[cfg(unix)]
fn version(file: &Path) -> Option<String> {
    let mut c = Command::new(file);
    c.arg("--version").stdout(Stdio::piped());
    surroundings(&mut c, &std::env::temp_dir());
    let ran = run(c, Duration::from_secs(10), &[]).ok()?;
    major(&ran.printed)
}

/// Only what a browser needs, and the options a person set for their own browser left out.
fn surroundings(c: &mut Command, own: &Path) {
    c.env_clear();
    for name in PASSED_ON {
        // A proxy's address can have a password in it.
        if let Some(v) = std::env::var_os(name)
            && !(name.to_ascii_lowercase().ends_with("_proxy") && v.to_string_lossy().contains('@'))
        {
            c.env(name, v);
        }
    }
    if cfg!(unix) {
        c.env("PATH", "/usr/local/bin:/usr/bin:/bin")
            .env("XDG_CONFIG_HOME", own)
            .env("XDG_CACHE_HOME", own);
    }
}

/// How a program ended, after how long, and the start of what it printed and complained of.
struct Ran {
    end: End,
    took: Duration,
    printed: String,
    complained: String,
}

#[derive(Debug, PartialEq, Eq)]
enum End {
    ByItself,
    TimeLimit,
    Stopped,
}

/// A program this app started, with everything it started itself. However this ends, they are gone.
struct Running(Option<Child>);

impl Running {
    /// It ended by itself. Unix: not taken off the list yet, so its number still means its group.
    #[cfg(unix)]
    fn ended(&mut self) -> bool {
        use rustix::process::{Pid, WaitId, WaitIdOptions, waitid};
        let Some(child) = &self.0 else { return true };
        let pid = Pid::from_child(child);
        let how = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
        waitid(WaitId::Pid(pid), how).map_or(true, |s| s.is_some())
    }

    #[cfg(windows)]
    fn ended(&mut self) -> bool {
        let Some(child) = &mut self.0 else {
            return true;
        };
        !matches!(child.try_wait(), Ok(None))
    }
}

impl Drop for Running {
    #[cfg(unix)]
    fn drop(&mut self) {
        use rustix::process::{Pid, Signal, kill_process_group};
        // It is waited for only below, so the number can't be another program's by now.
        let Some(mut child) = self.0.take() else {
            return;
        };
        let group = Pid::from_child(&child);
        // Asked first: a browser that ends itself takes its files in the temporary folder with it.
        let _ = kill_process_group(group, Signal::TERM);
        let until = Instant::now() + Duration::from_secs(1);
        self.0 = Some(child);
        while !self.ended() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        child = self.0.take().expect("put there above");
        let _ = kill_process_group(group, Signal::KILL);
        let _ = child.wait();
    }

    #[cfg(windows)]
    fn drop(&mut self) {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        let Some(mut child) = self.0.take() else {
            return;
        };
        // While we hold the child, its number isn't given to another program.
        if matches!(child.try_wait(), Ok(None))
            && let Some(root) = std::env::var_os("SystemRoot")
        {
            let _ = Command::new(Path::new(&root).join(r"System32\taskkill.exe"))
                .args(["/T", "/F", "/PID", &child.id().to_string()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(NO_WINDOW)
                .status();
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Run a program until it ends, its time is over or somebody stops it.
fn run(mut c: Command, limit: Duration, stop: &[&AtomicBool]) -> std::io::Result<Ran> {
    c.stdin(Stdio::null()).stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        c.process_group(0);
    }
    let started = Instant::now();
    let mut child = c.spawn()?;
    // Apart, so a long page can't crowd out a complaint.
    let kept = [(); 2].map(|()| Arc::new(Mutex::new(Vec::new())));
    let (done, all) = std::sync::mpsc::channel();
    let pipes: [Option<Box<dyn Read + Send>>; 2] = [
        child.stdout.take().map(|p| Box::new(p) as _),
        child.stderr.take().map(|p| Box::new(p) as _),
    ];
    let mut running = Running(Some(child));
    let mut reading = 0;
    for (pipe, said) in pipes.into_iter().zip(&kept) {
        let Some(mut pipe) = pipe else { continue };
        let (said, done) = (said.clone(), done.clone());
        reading += 1;
        std::thread::spawn(move || {
            let mut part = [0; 4096];
            while let Ok(n @ 1..) = pipe.read(&mut part) {
                let mut said = said.lock().unwrap();
                let room = SAID.saturating_sub(said.len()).min(n);
                said.extend_from_slice(&part[..room]);
            }
            let _ = done.send(());
        });
    }
    let end = loop {
        if running.ended() {
            break End::ByItself;
        }
        if stop.iter().any(|s| s.load(Ordering::SeqCst)) {
            break End::Stopped;
        }
        if started.elapsed() >= limit {
            break End::TimeLimit;
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    let took = started.elapsed();
    drop(running);
    // The pipes close with the last of its programs.
    for _ in 0..reading {
        let _ = all.recv_timeout(Duration::from_secs(1));
    }
    let [printed, complained] =
        kept.map(|k| String::from_utf8_lossy(&k.lock().unwrap()).into_owned());
    Ok(Ran {
        end,
        took,
        printed,
        complained,
    })
}

/// Whether the browser drew a page it had not finished loading: often nothing, on white. It says so when
/// the page itself never came, but not when a file of the page didn't.
pub(super) fn unfinished(complained: &str, took: Duration) -> bool {
    took >= Duration::from_millis(PAGE_WAIT.into())
        || complained
            .to_ascii_lowercase()
            .contains("page load timed out")
}

/// Take a picture of `address` in `own`, an empty folder of this picture alone. Errs with why not,
/// to follow "The before picture didn't work: ".
pub fn take(
    browser: &Browser,
    address: &reqwest::Url,
    own: &Path,
    limit: Duration,
    stop: &[&AtomicBool],
) -> Result<Vec<u8>, String> {
    let started = |e: std::io::Error| format!("{} didn't start ({e})", browser.name);
    let file = own.join("picture.png");
    std::fs::create_dir(own.join("Default")).map_err(started)?;
    std::fs::write(own.join("Default").join("Preferences"), PROFILE).map_err(started)?;
    let with = |option: &str, path: &Path| {
        let mut o = OsString::from(option);
        o.push(path);
        o
    };
    let mut c = Command::new(&browser.path);
    c.args(OPTIONS)
        .arg(format!("--timeout={PAGE_WAIT}"))
        .arg(with("--user-data-dir=", own))
        .arg(with("--screenshot=", &file))
        // Written out by the address parser, so it begins with http and is never an option.
        .arg(address.as_str())
        .current_dir(own)
        .stdout(Stdio::piped());
    surroundings(&mut c, own);
    let ran = run(c, limit, stop).map_err(started)?;
    match ran.end {
        End::Stopped => return Err("it was stopped".into()),
        End::TimeLimit => {
            let s = limit.as_secs();
            return Err(format!("the page took longer than {s} seconds"));
        }
        End::ByItself => {}
    }
    if unfinished(&ran.complained, ran.took) {
        let s = PAGE_WAIT / 1000;
        return Err(format!(
            "the page hadn't finished loading after {s} seconds"
        ));
    }
    // The browser's own page about an address it won't open: the same picture each time.
    if ["neterror", "main-frame-error"]
        .iter()
        .all(|w| ran.printed.contains(w))
    {
        return Err("the page went on to an address that isn't a web page".into());
    }
    match std::fs::symlink_metadata(&file) {
        Ok(m) if m.is_file() && m.len() <= LARGEST => {}
        Ok(_) => {
            return Err(format!(
                "{} wrote a file that isn't a picture",
                browser.name
            ));
        }
        Err(_) if browser.snap => {
            return Err(
                "Chromium from Snap can't save pictures for WP Sites HQ. Install another browser"
                    .into(),
            );
        }
        Err(_) => return Err(format!("{} made no picture of the page", browser.name)),
    }
    std::fs::read(&file).map_err(|e| format!("the picture couldn't be read ({e})"))
}

/// Browsers a run of this app that was cut off left behind: only ones that work in `own`, the folder of
/// this app's own profiles. Windows doesn't say what a program was started with; there one ends by itself.
pub fn stop_left(own: &Path) {
    #[cfg(unix)]
    {
        let mut c = Command::new("ps");
        c.args(["-axww", "-o", "pid=,args="])
            .env("PATH", "/usr/bin:/bin");
        let Ok(out) = c.stdin(Stdio::null()).stderr(Stdio::null()).output() else {
            return;
        };
        let ours = format!("--user-data-dir={}/", own.display());
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let Some((pid, args)) = line.trim_start().split_once(' ') else {
                continue;
            };
            // Each leads its own group; a number that leads none is one of its children.
            if args.contains(&ours)
                && let Some(pid) = pid.parse().ok().and_then(rustix::process::Pid::from_raw)
            {
                let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
            }
        }
    }
    #[cfg(windows)]
    let _ = own;
}
