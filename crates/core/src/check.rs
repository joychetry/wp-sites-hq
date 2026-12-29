// SPDX-License-Identifier: GPL-3.0-or-later
//! The connection check: each thing a connection needs, tried in order, in plain words.
//! The window, onboarding and `wpshq doctor` show the same steps. Nothing on a site is changed.

use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use keyring_core::CredentialStore;
use reqwest::Url;
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::watch;
use tokio::time::Instant;

use crate::connect::{AppPassword, Grant, SiteError, at_least_7_1, plain, rest_url};
use crate::monitor::{any_answers, public_host};
use crate::net::{self, Limits, NetError, Reply, Retry};
use crate::oauth::{self, Discovery, Endpoint, OAuthError};
use crate::sites::{self, Mode, Site};
use crate::store::{SCHEMA_VERSION, Store};
use crate::vault::{self, Vault};
use crate::{Core, paths};

/// One step takes at most this long, and a whole check at most `ALL`.
const STEP: Duration = Duration::from_secs(15);
const ALL: Duration = Duration::from_secs(60);

/// Variables that can change which certificates are trusted. Names only, never values.
const TLS_ENV: &[&str] = &[
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "NODE_EXTRA_CA_CERTS",
    "REQUESTS_CA_BUNDLE",
    "CURL_CA_BUNDLE",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Ok,
    Note,
    Problem,
    Skipped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Computer,
    Site,
}

#[derive(Debug, Clone, Serialize)]
pub struct Step {
    pub id: &'static str,
    pub group: Group,
    pub title: &'static str,
    /// None: not run yet.
    pub level: Option<Level>,
    pub detail: String,
    pub fix: Option<Fix>,
}

/// What to do about a problem or a note.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Fix {
    pub title: String,
    pub why: String,
    pub steps: Vec<String>,
    /// A message to send to the host.
    pub message: Option<String>,
    pub acts: Vec<Act>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Do {
    UseAddress,
    Folder,
    Basic,
    SignIn,
    ConnectPlugin,
    DownloadPlugin,
}

/// A button that solves it.
#[derive(Debug, Clone, Serialize)]
pub struct Act {
    #[serde(rename = "do")]
    pub does: Do,
    pub label: &'static str,
    /// The address `UseAddress` fills in.
    pub value: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Running,
    Done,
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FolderPassword {
    None,
    Needed,
    Wrong,
    Accepted,
}

/// The one way to connect that fits the site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    Plugin,
    InstallPlugin,
    SwitchOn,
    Basic,
}

/// What the check learned about the site.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Found {
    pub home_status: Option<u16>,
    pub home_ms: Option<u64>,
    /// None: it couldn't be told.
    pub wordpress: Option<bool>,
    pub version: Option<String>,
    pub plugin: Option<&'static str>,
    pub plugin_version: Option<String>,
    pub connector_version: Option<String>,
    pub folder: Option<FolderPassword>,
    pub firewall: bool,
    pub way: Option<Way>,
}

/// A check as far as it got. Every step is in it from the start, so lines keep their place.
#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub id: u64,
    pub state: State,
    /// Where it stands, in one line.
    pub said: String,
    /// The step running now.
    pub now: Option<usize>,
    /// The site's address without its scheme; None: only this computer is checked.
    pub host: Option<String>,
    pub site_id: Option<i64>,
    pub steps: Vec<Step>,
    pub found: Found,
}

/// What to check. Without an address or a site: only this computer.
#[derive(Default)]
pub struct Ask {
    pub url: Option<String>,
    pub site_id: Option<i64>,
    pub folder: Option<AppPassword>,
    /// Check what Basic mode needs, not the plugin.
    pub basic: bool,
}

/// The last check, for its report.
pub(crate) struct Kept {
    id: u64,
    stop: watch::Sender<bool>,
    report: Option<String>,
}

const COMPUTER: [(&str, &str); 5] = [
    ("data", "Data folder"),
    ("database", "Database"),
    ("keychain", "Keychain"),
    ("internet", "Internet"),
    ("certificates", "Certificates"),
];
const ANY_SITE: [(&str, &str); 10] = [
    ("address", "Address"),
    ("name", "Name"),
    ("secure", "Secure connection"),
    ("home", "Home page"),
    ("folder", "Folder password"),
    ("redirect", "Address change"),
    ("wordpress", "WordPress"),
    ("version", "Version"),
    ("rest", "REST API"),
    ("plugin", "Plugin"),
];
const PLUGIN: [(&str, &str); 2] = [("switch", "Connection on"), ("page", "Sign-in page")];
const HEADER: (&str, &str) = ("header", "Sign-in header");
const POSTING: (&str, &str) = ("posting", "Posting");
const SIGN_IN: (&str, &str) = ("sign_in", "Your sign-in");
const TOOLS: (&str, &str) = ("tools", "Tools");
const APP_PASSWORDS: (&str, &str) = ("passwords", "Application passwords");

fn steps_for(site: bool, basic: bool, connected: bool) -> Vec<Step> {
    let mut all: Vec<(Group, (&str, &str))> = Vec::new();
    all.extend(COMPUTER.map(|s| (Group::Computer, s)));
    if site {
        all.extend(ANY_SITE.map(|s| (Group::Site, s)));
        let rest: &[(&str, &str)] = match (basic, connected) {
            (true, false) => &[APP_PASSWORDS],
            (true, true) => &[APP_PASSWORDS, SIGN_IN],
            (false, false) => &[PLUGIN[0], PLUGIN[1], POSTING],
            (false, true) => &[PLUGIN[0], PLUGIN[1], HEADER, POSTING, SIGN_IN, TOOLS],
        };
        all.extend(rest.iter().map(|s| (Group::Site, *s)));
    }
    all.into_iter()
        .map(|(group, (id, title))| Step {
            id,
            group,
            title,
            level: None,
            detail: String::new(),
            fix: None,
        })
        .collect()
}

type Told<'a> = &'a (dyn Fn(&Check) + Send + Sync);
/// A step's answer.
type Said = (Level, String, Option<Fix>);

fn ok(detail: impl Into<String>) -> Said {
    (Level::Ok, detail.into(), None)
}

fn note(detail: impl Into<String>, fix: Fix) -> Said {
    (Level::Note, detail.into(), Some(fix))
}

fn problem(detail: impl Into<String>, fix: Fix) -> Said {
    (Level::Problem, detail.into(), Some(fix))
}

fn skipped(detail: impl Into<String>) -> Said {
    (Level::Skipped, detail.into(), None)
}

fn fix(title: &str, why: &str) -> Fix {
    Fix {
        title: title.into(),
        why: why.into(),
        ..Fix::default()
    }
}

impl Fix {
    fn step(mut self, s: impl Into<String>) -> Self {
        self.steps.push(s.into());
        self
    }

    fn act(mut self, does: Do, label: &'static str) -> Self {
        self.acts.push(Act {
            does,
            label,
            value: None,
        });
        self
    }

    fn use_address(mut self, value: String) -> Self {
        self.acts.push(Act {
            does: Do::UseAddress,
            label: "Use that address",
            value: Some(value),
        });
        self
    }
}

struct Run<'a> {
    check: Check,
    told: Told<'a>,
    stop: watch::Receiver<bool>,
    step: Duration,
    ends: Instant,
    step_ends: Instant,
}

/// The check can't go on: stopped, or out of time. What is said about it is already in the step.
struct Halt;

impl<'a> Run<'a> {
    fn new(
        id: u64,
        steps: Vec<Step>,
        told: Told<'a>,
        stop: watch::Receiver<bool>,
        (step, all): (Duration, Duration),
    ) -> Self {
        let now = Instant::now();
        Self {
            check: Check {
                id,
                state: State::Running,
                said: String::new(),
                now: None,
                host: None,
                site_id: None,
                steps,
                found: Found::default(),
            },
            told,
            stop,
            step,
            ends: now + all,
            step_ends: now + step,
        }
    }

    fn tell(&mut self) {
        self.check.said = said(&self.check);
        (self.told)(&self.check);
    }

    fn begin(&mut self, id: &str) {
        self.check.now = self.check.steps.iter().position(|s| s.id == id);
        debug_assert!(self.check.now.is_some(), "no step {id}");
        self.step_ends = Instant::now() + self.step;
        self.tell();
    }

    /// The running step's answer.
    fn put(&mut self, (level, detail, fix): Said) {
        if let Some(step) = self.check.now.and_then(|i| self.check.steps.get_mut(i)) {
            step.level = Some(level);
            step.detail = detail;
            step.fix = fix;
        }
    }

    /// Wait for `work`, but not when the check is stopped or out of time: `work` is dropped then.
    async fn wait<T>(&mut self, work: impl Future<Output = T>) -> Result<T, Halt> {
        let ends = self.step_ends.min(self.ends);
        // None: out of time. A dropped sender is a stop too.
        let done = tokio::select! {
            biased;
            _ = self.stop.wait_for(|stop| *stop) => {
                self.check.state = State::Stopped;
                return Err(Halt);
            }
            () = tokio::time::sleep_until(ends) => None,
            done = work => Some(done),
        };
        match done {
            Some(done) => Ok(done),
            None => {
                self.put(problem(
                    if ends == self.ends && self.ends < self.step_ends {
                        "The check ran out of time here."
                    } else {
                        "This took too long, so the check stopped waiting."
                    },
                    fix("No answer in time", "Something is slow or drops requests without an answer. Check again in a few minutes. If it stays, send the report to your host."),
                ));
                Err(Halt)
            }
        }
    }

    /// The check is over: what didn't run is skipped.
    fn finish(&mut self) {
        if self.check.state == State::Running {
            self.check.state = State::Done;
        }
        self.check.now = None;
        for s in self.check.steps.iter_mut().filter(|s| s.level.is_none()) {
            s.level = Some(Level::Skipped);
            s.detail = "Not checked.".into();
        }
        self.check.said = said(&self.check);
    }
}

fn said(c: &Check) -> String {
    match c.state {
        State::Running => {
            let at = c.now.map_or(1, |i| i + 1);
            return format!("Checking\u{2026} step {at} of {}", c.steps.len());
        }
        State::Stopped => return "Stopped by you.".into(),
        State::Done => {}
    }
    if let Some(s) = c.steps.iter().find(|s| s.level == Some(Level::Problem)) {
        return format!("Stopped at: {}. {}", s.title, s.detail);
    }
    let notes = c
        .steps
        .iter()
        .filter(|s| s.level == Some(Level::Note))
        .count();
    match (notes, &c.host, c.site_id) {
        (1, ..) => "It works, with 1 note.".into(),
        (2.., ..) => format!("It works, with {notes} notes."),
        (_, None, _) => "Everything on this computer works.".into(),
        (_, _, Some(_)) => "The connection works.".into(),
        _ => "Everything a connection needs works.".into(),
    }
}

// ---- This computer ----

fn data_folder(home: &Path) -> std::io::Result<()> {
    paths::ensure_private_dir(home)?;
    // Its rights say nothing about a full disk, so write and take away a small file.
    let probe = home.join(format!(".check-{}", oauth::random_token(6)));
    let wrote = std::fs::write(&probe, [0u8; 4096]);
    let gone = std::fs::remove_file(&probe);
    wrote.and(gone)
}

fn data_said(home: &Path, shown: &str) -> Said {
    match data_folder(home) {
        Ok(()) => ok(shown),
        Err(e) => problem(
            format!("WP Sites HQ can't write to its folder: {shown} ({e})"),
            fix(
                "WP Sites HQ can't write to its folder",
                "Check the folder's permissions and free space.",
            ),
        ),
    }
}

fn database_said(version: Result<u32, String>) -> Said {
    match version {
        Ok(v) if v < SCHEMA_VERSION => ok(format!(
            "It opens (version {v}). The app brings it up to {SCHEMA_VERSION} when it starts."
        )),
        Ok(v) => ok(format!("It opens (version {v}).")),
        Err(e) => problem(
            format!("The database couldn't be read: {e}"),
            fix(
                "The database couldn't be read",
                "Restart the app. If it stays, send the report.",
            ),
        ),
    }
}

fn keychain_refused(e: &str) -> Said {
    // The vault's own errors start with these words already.
    let e = e
        .strip_prefix("Couldn't use the system keychain: ")
        .unwrap_or(e);
    problem(
        format!("The system keychain refused: {e}"),
        fix(
            "The system keychain refused",
            "WP Sites HQ keeps its key there. Unlock it, then check again. On Linux, install GNOME Keyring or KWallet.",
        ),
    )
}

/// Seal a small secret, read it back and delete it.
fn round_trip(conn: &Connection, vault: &Vault) -> Said {
    let name = "doctor:round-trip";
    let done = vault
        .put(conn, name, b"monks doctor")
        .and_then(|()| vault.delete(conn, name));
    match done {
        Ok(_) => ok("It keeps a secret and gives it back."),
        Err(e) => keychain_refused(&e.to_string()),
    }
}

fn certificates_said() -> Said {
    let set: Vec<&str> = TLS_ENV
        .iter()
        .copied()
        .filter(|v| std::env::var_os(v).is_some())
        // Cargo sets some of them for tests.
        .filter(|_| !cfg!(test))
        .collect();
    certificates(&set)
}

fn certificates(set: &[&str]) -> Said {
    if set.is_empty() {
        return ok("This computer's own list is used.");
    }
    note(
        format!(
            "These variables change which certificates are trusted: {}",
            set.join(", ")
        ),
        fix(
            "Certificates are set by hand",
            "WP Sites HQ doesn't need them. If a site's certificate is refused, remove them and restart the app.",
        ),
    )
}

/// Data folder, database, keychain and certificates for the CLI, which has no core: it opens
/// the store itself. A core that is running holds the keychain's key, so that step is its own.
pub fn computer_alone(home: &Path, keychain: Result<&CredentialStore, String>) -> Vec<Step> {
    let mut steps = steps_for(false, false, false);
    steps.retain(|s| s.id != "internet");
    let store = Store::open_beside(&paths::database(home));
    for step in &mut steps {
        let (level, detail, fix) = match step.id {
            "data" => data_said(home, &home.display().to_string()),
            "database" => database_said(match &store {
                Ok(s) => s.schema_version().map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            }),
            "keychain" => keychain_alone(home, &keychain, store.as_ref().ok()),
            _ => certificates_said(),
        };
        let failed = step.id == "data" && level == Level::Problem;
        (step.level, step.detail, step.fix) = (Some(level), detail, fix);
        if failed {
            steps.truncate(1);
            break;
        }
    }
    steps
}

fn keychain_alone(
    home: &Path,
    keychain: &Result<&CredentialStore, String>,
    store: Option<&Store>,
) -> Said {
    let home = home.canonicalize().unwrap_or_else(|_| home.to_path_buf());
    // Only the holder of the core lock may make the key: a running core could be making
    // its own right now, and two keys would leave one's records unreadable.
    let Ok(_lock) = crate::lock::CoreLock::acquire(&home) else {
        return ok("checked by the running app");
    };
    let keychain = match keychain {
        Ok(k) => *k,
        Err(e) => return keychain_refused(e),
    };
    match (vault::load_or_create_master_key(keychain, &home), store) {
        (Err(e), _) => keychain_refused(&e.to_string()),
        (Ok(_), None) => (
            Level::Note,
            "It answers. Nothing was saved to test it, because the database couldn't be read."
                .into(),
            None,
        ),
        (Ok(key), Some(store)) => round_trip(store.conn(), &Vault::new(&key)),
    }
}

/// The site's steps for the CLI: no sign-in, no core.
pub async fn site_alone(url: &str) -> Result<Check, String> {
    let http = net::client().map_err(|e| e.to_string())?;
    let mut steps = steps_for(true, false, false);
    steps.retain(|s| s.group == Group::Site || s.id == "internet");
    let (_keep, stop) = watch::channel(false);
    let mut run = Run::new(0, steps, &|_| {}, stop, (STEP, ALL));
    let ask = Ask {
        url: Some(url.into()),
        ..Ask::default()
    };
    let mut with = With {
        http,
        limits: Limits::once(net::Folders::default()),
        online: crate::security::Feeds::default().online,
        site: None,
    };
    let _ = with.check(&mut run, &ask).await;
    run.finish();
    Ok(run.check)
}

// ---- The site ----

/// What a check of a site works with.
struct With<'a> {
    http: reqwest::Client,
    /// Its own, so a folder password typed for the check is gone with it.
    limits: Limits,
    online: Vec<String>,
    /// Its sign-in is used only for a site that is connected already.
    site: Option<(&'a Arc<Core>, &'a Site)>,
}

/// The REST index, or why there is none.
struct Index {
    value: Option<Value>,
    /// `/wp-json/` didn't give it, `?rest_route=` did.
    plain: bool,
    /// The first answer that wasn't an index.
    refused: Option<Result<Reply, NetError>>,
}

/// "3 December 2026".
fn long_day(unix: i64) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let day = paths::day(unix);
    let mut parts = day.rsplitn(3, '-');
    let d = parts.next().unwrap_or_default().trim_start_matches('0');
    let m = parts.next().and_then(|m| m.parse::<usize>().ok());
    let month = m.and_then(|m| MONTHS.get(m.wrapping_sub(1)));
    format!(
        "{d} {} {}",
        month.unwrap_or(&""),
        parts.next().unwrap_or_default()
    )
}

/// A version a site gave, only when it looks like one: it is the site's text, and goes in the report.
fn version(v: Option<&str>) -> Option<String> {
    v.filter(|v| {
        v.len() <= 20
            && v.starts_with(|c: char| c.is_ascii_digit())
            && v.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
    })
    .map(String::from)
}

/// An address without its scheme, as people read it.
fn bare(url: &Url) -> String {
    let s = sites::url_string(url);
    s.split_once("://")
        .map_or(s.as_str(), |(_, rest)| rest)
        .to_string()
}

const CHECK_URL: &str = "Write the site's address, like https://example.com.";
const FIREWALL_TITLE: &str = "A firewall is turning the app away";

/// The way past a firewall that refuses `path`.
fn firewall(path: &str) -> Fix {
    Fix {
        message: Some(format!(
            "Please allow requests to {path} from the app \"WP Sites HQ\". Your firewall answers them with 403 (forbidden)."
        )),
        ..fix(
            FIREWALL_TITLE,
            "The site refuses requests from this app. A security plugin on the site or the host's own firewall does this.",
        )
        .step("Look at the site's security plugin. For example BBQ Firewall, Wordfence or All In One WP Security. Allow WP Sites HQ there, or turn the firewall off while you add the site.")
        .step("No security plugin? Send this message to your host.")
    }
}

fn install_plugin(folder: bool) -> Fix {
    let f = fix(
        "Put the free plugin on the site",
        if folder {
            "Basic mode can't work behind a folder password, so this site needs the plugin."
        } else {
            "The app works through a small plugin. With it, you can update, undo a plugin or theme update and sign in with one click. Classic Monks does the same job."
        },
    )
    .step("Download the plugin. It is a zip file: leave it zipped.")
    .step("Add it to the site. Under Plugins, Add Plugin, press Upload Plugin and choose the file.")
    .step("Press Install Now, then Activate.")
    .step("Already there? If you use a caching plugin, empty its cache, then check again.")
    .act(Do::DownloadPlugin, "Download the plugin");
    if folder {
        f
    } else {
        f.act(Do::Basic, "Use Basic mode instead")
    }
}

fn update_plugin(why: &str) -> Fix {
    fix("Update the plugin on the site", why).step(
        "On the site, open Dashboard, Updates and update the WP Sites HQ plugin or Classic Monks.",
    )
}

fn site_broken() -> Fix {
    fix(
        "The site has an error right now",
        "The site itself is broken, so fix that first. Your host's error log says why. If it started after an update, that update is the first place to look.",
    )
}

fn folder_fix(connected: bool) -> Fix {
    fix(
        "This site is behind a folder password",
        "The hosting asks for it before WordPress loads, often on a test site. It is not your WordPress password. Whoever set up the hosting has it.",
    )
    .act(
        Do::Folder,
        if connected { "Open this site in Sites" } else { "Enter the folder password" },
    )
}

/// A failed request that isn't about the site's certificate.
fn no_answer(e: &NetError, connected: bool) -> Said {
    match e.message {
        net::FOLDER_NEEDED | net::FOLDER_WRONG => problem(
            "The host asks for a folder password here.",
            folder_fix(connected),
        ),
        net::FOLDER_OLD_PLUGIN => problem(
            "The plugin on the site is too old for a folder password.",
            update_plugin(net::FOLDER_OLD_PLUGIN),
        ),
        _ if e.is_redirect_loop() => problem(
            "The site sends every request round in circles.",
            fix(
                "The site sends requests in circles",
                "This is often a caching or HTTPS setting that sends visitors back and forth. Your host can say which one.",
            ),
        ),
        m => problem(
            m,
            fix(
                "The site doesn't answer",
                "Open the address in your browser. If it doesn't load there either, the site or its hosting is down.",
            ),
        ),
    }
}

/// Run `work` with the site's own sign-in. It runs to its end even when the check stops: a token
/// renewed on the site whose answer is lost here would sign the site out.
async fn signed_in<T, F>(
    core: &Arc<Core>,
    work: impl FnOnce(Arc<Core>) -> F,
) -> Result<T, SiteError>
where
    T: Send + 'static,
    F: Future<Output = Result<T, SiteError>> + Send + 'static,
{
    let core = core.clone();
    let work = work(core.clone());
    let task = tokio::spawn(async move {
        let _work = core.working().await;
        work.await
    });
    task.await
        .unwrap_or_else(|_| Err(plain("WP Sites HQ had a problem with this step.")))
}

/// How the site took the token in one header alone.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Header {
    /// In Authorization, as the standard says.
    Arrives,
    /// Only in X-CM-Authorization.
    Removed,
    Neither,
}

impl With<'_> {
    fn connected(&self) -> bool {
        self.site.is_some()
    }

    async fn get(&self, key: &Url, url: &str) -> Result<Reply, NetError> {
        net::send(&self.limits, key.as_str(), Retry::ReadOnly, || {
            self.http.get(url)
        })
        .await
    }

    /// Every step from Internet on. `Err`: the check stopped where it is.
    async fn check(&mut self, run: &mut Run<'_>, ask: &Ask) -> Result<(), Halt> {
        let typed = ask.url.as_deref().map(sites::normalize_url);
        let public = match &typed {
            Some(Ok(u)) => public_host(u.as_str()).is_some(),
            _ => true,
        };
        run.begin("internet");
        let online = match run.wait(any_answers(&self.http, &self.online)).await {
            Ok(online) => online,
            Err(Halt) if run.check.state == State::Stopped => return Err(Halt),
            // No answer in time is no internet either.
            Err(Halt) => false,
        };
        let offline = fix(
            "This computer is offline",
            "Nothing is wrong with the address. Connect to the internet, then check again.",
        );
        run.put(match (online, public) {
            (true, _) => ok("This computer is online."),
            (false, true) => problem("This computer is offline.", offline),
            (false, false) => note(
                "This computer is offline. A site on this computer or network still works.",
                offline,
            ),
        });
        if run.check.steps.iter().any(|s| s.id == "certificates") {
            run.begin("certificates");
            run.put(certificates_said());
        }
        let Some(typed) = typed else {
            return Ok(());
        };
        if !online && public && typed.is_ok() {
            for s in run
                .check
                .steps
                .iter_mut()
                .filter(|s| s.group == Group::Site)
            {
                s.level = Some(Level::Skipped);
                s.detail = "Not checked: this computer is offline.".into();
            }
            return Ok(());
        }

        run.begin("address");
        let url = match typed {
            Ok(url) => url,
            Err(e) => {
                run.put(problem(e, fix("That isn't a site's address", CHECK_URL)));
                return Ok(());
            }
        };
        run.put(ok(bare(&url)));

        let Some(home) = self.reach(run, &url).await? else {
            return Ok(());
        };
        if !self.home(run, &url, home.as_ref()).await? {
            return Ok(());
        }
        let Ok(home) = home else { return Ok(()) };
        let Some(index) = self.wordpress(run, &url, &home).await? else {
            return Ok(());
        };
        self.connection(run, ask, &url, &index).await
    }

    /// Name and secure connection, and the home page they were tried with. `None`: no further.
    async fn reach(
        &mut self,
        run: &mut Run<'_>,
        url: &Url,
    ) -> Result<Option<Result<Reply, NetError>>, Halt> {
        let address = sites::url_string(url);
        let host = url.host_str().unwrap_or_default();
        let mut home = None;

        run.begin("name");
        if host.trim_matches(['[', ']']).parse::<IpAddr>().is_ok() {
            run.put(ok(
                "The address is a number, so there is no name to look up.",
            ));
        } else {
            let port = url.port_or_known_default().unwrap_or(443);
            let found = run
                .wait(async {
                    tokio::net::lookup_host((host, port))
                        .await
                        .map_or_else(|_| Vec::new(), Iterator::collect::<Vec<_>>)
                })
                .await?;
            if !found.is_empty() {
                // Looked up once. Some systems take 5 seconds for a `.local` name, and with
                // that on every request a site that is fine would run out of time.
                let to: Vec<_> = found.iter().map(|a| SocketAddr::new(a.ip(), 0)).collect();
                if let Ok(http) = net::client_builder().resolve_to_addrs(host, &to).build() {
                    self.http = http;
                }
                run.put(ok("The name leads to a server."));
            } else {
                // Behind a proxy only the proxy may know names, so the request itself decides.
                let started = Instant::now();
                let got = run.wait(self.get(url, &address)).await?;
                if matches!(&got, Err(e) if e.never_sent() && e.source.is_some()) {
                    run.put(problem(
                        format!("No server has the name {host}."),
                        fix(
                            "There is no site at this address",
                            &format!("Nothing on the internet answers to {host}. Check the spelling and the ending, like .com or .co.uk. The domain may also have ended."),
                        )
                        .step("Bought the name today? It can take a day to work everywhere."),
                    ));
                    return Ok(None);
                }
                run.put(ok("Reached through this computer's proxy."));
                home = Some((got, started.elapsed()));
            }
        }

        run.begin("secure");
        let (home, took) = match home {
            Some(home) => home,
            None => {
                let started = Instant::now();
                let Ok(got) = run.wait(self.get(url, &address)).await else {
                    if run.check.state != State::Stopped {
                        late_home(run);
                    }
                    return Err(Halt);
                };
                (got, started.elapsed())
            }
        };
        if let Err(e) = &home
            && e.is_tls()
        {
            run.put(tls_said(e, host));
            return Ok(None);
        }
        run.put(match (&home, url.scheme()) {
            (Err(e), "https") if e.source.is_some() && !e.is_redirect_loop() => {
                skipped("Not checked: the site didn't answer.")
            }
            (_, "https") => ok("The certificate is valid."),
            _ => ok("Not needed: the site is on this computer or your network."),
        });
        if let Ok(r) = &home {
            run.check.found.home_status = Some(r.status);
            run.check.found.home_ms = u64::try_from(took.as_millis()).ok();
        }
        Ok(Some(home))
    }

    /// Home page, folder password and address change. False: no further.
    async fn home(
        &self,
        run: &mut Run<'_>,
        url: &Url,
        home: Result<&Reply, &NetError>,
    ) -> Result<bool, Halt> {
        run.begin("home");
        let folder_given = self.limits.folders.header(url).is_some();
        let reply = match home {
            Err(e) if matches!(e.message, net::FOLDER_NEEDED | net::FOLDER_WRONG) => {
                run.put(ok("The host answered, and asks for a password first."));
                run.begin("folder");
                let wrong = e.message == net::FOLDER_WRONG;
                run.check.found.folder = Some(if wrong {
                    FolderPassword::Wrong
                } else {
                    FolderPassword::Needed
                });
                run.put(problem(
                    if wrong {
                        "The hosting didn't accept this username and password. Check both and try again."
                    } else {
                        "The host asks for a folder password."
                    },
                    folder_fix(self.connected()),
                ));
                return Ok(false);
            }
            Err(e) => {
                run.put(no_answer(e, self.connected()));
                return Ok(false);
            }
            Ok(r) => r,
        };
        let took = run.check.found.home_ms.unwrap_or_default() as f64 / 1000.0;
        run.put(match reply.status {
            _ if net::php_fatal(&reply.body) => problem(
                "The home page shows a PHP fatal error.",
                site_broken(),
            ),
            s @ 500.. => problem(
                format!("It answered {s}."),
                match s {
                    503 => fix(
                        "The site has an error right now",
                        "It answered with error 503. The site is in maintenance, too busy, or a security check in front of it blocked the app. Try again in a few minutes, then ask your host.",
                    ),
                    s => Fix {
                        why: format!("It answered with error {s}, so visitors can't see it either. {}", site_broken().why),
                        ..site_broken()
                    },
                },
            ),
            429 => note(
                "The site is limiting requests right now (429).",
                fix("Too many requests", "Wait a minute, then check again."),
            ),
            s @ (401 | 403) => note(
                format!("It refused the app ({s})."),
                fix(
                    "The home page refused the app",
                    "The site may still connect. If it doesn't, a security plugin or the host's firewall is the first place to look.",
                ),
            ),
            s @ 400.. => note(
                format!("It answered {s}."),
                fix(
                    "The home page isn't there",
                    "Visitors see an error too. Check that this is the site's address.",
                ),
            ),
            _ => ok(format!("Answered in {took:.1} seconds.")),
        });
        if run
            .check
            .steps
            .iter()
            .any(|s| s.id == "home" && s.level == Some(Level::Problem))
        {
            return Ok(false);
        }

        run.begin("folder");
        run.check.found.folder = Some(if folder_given {
            FolderPassword::Accepted
        } else {
            FolderPassword::None
        });
        run.put(ok(if folder_given {
            "The host accepted it."
        } else {
            "The host doesn't ask for one."
        }));

        run.begin("redirect");
        let to = reply
            .headers
            .get(reqwest::header::LOCATION)
            .filter(|_| (300..400).contains(&reply.status))
            .and_then(|v| v.to_str().ok())
            .and_then(|to| url.join(to).ok());
        let Some(to) = to else {
            run.put(ok("Visitors stay on this address."));
            return Ok(true);
        };
        let said = self.moved(run, url, &to).await?;
        let stops = said.0 == Level::Problem;
        run.put(said);
        Ok(!stops)
    }

    /// The home page sends visitors elsewhere. That address is only named, never asked.
    async fn moved(&self, run: &mut Run<'_>, url: &Url, to: &Url) -> Result<Said, Halt> {
        let host = to.host_str().unwrap_or_default().to_string();
        if Some(host.as_str()) == url.host_str() {
            return Ok(problem(
                "The site sends visitors from https to plain http.",
                fix(
                    "The site leaves the secure connection",
                    "The app won't send a sign-in over plain http. In WordPress, open Settings, General and write both addresses with https://.",
                ),
            ));
        }
        let detail = format!("The site sends visitors to {host}.");
        if self.connected() {
            return Ok(note(
                detail,
                fix(
                    "The site's address may have changed",
                    "If the site moved, remove it here and add it again with the new address.",
                ),
            ));
        }
        if public_host(url.as_str()).is_some() {
            let port = to.port_or_known_default().unwrap_or(443);
            let private = sites::is_local_host(to)
                || run
                    .wait(async {
                        tokio::net::lookup_host((host.as_str(), port))
                            .await
                            .is_ok_and(|mut all| all.any(|a| sites::is_local_ip(a.ip())))
                    })
                    .await?;
            if private {
                return Ok(problem(
                    "The site sends visitors to an address on a private network.",
                    fix(
                        "The site points to a private address",
                        "A site on the internet shouldn't do that, so the app doesn't follow it. In WordPress, check both addresses under Settings, General.",
                    ),
                ));
            }
        }
        // Only where it goes: a path or query in a redirect can carry anything.
        let mut there = to.clone();
        there.set_query(None);
        there.set_fragment(None);
        there.set_path(url.path());
        let _ = there.set_username("");
        let _ = there.set_password(None);
        let f = fix(
            "Use the address the site uses",
            "The app must talk to the address WordPress itself uses.",
        );
        Ok(problem(
            detail,
            match sites::normalize_url(there.as_str()) {
                Ok(u) => f.use_address(sites::url_string(&u)),
                Err(_) => f,
            },
        ))
    }

    async fn index(&self, url: &Url) -> Index {
        let mut refused = None;
        let base = sites::url_string(url);
        for (i, at) in oauth::rest_urls(&base, "/", false).iter().enumerate() {
            let got = self.get(url, at).await;
            if let Ok(r) = &got
                && r.status == 200
                && let Some(v) = r.json::<Value>()
                && v["namespaces"].is_array()
            {
                return Index {
                    value: Some(v),
                    plain: i == 1,
                    refused,
                };
            }
            let gone = got.is_err();
            refused.get_or_insert(got);
            if gone {
                break;
            }
        }
        Index {
            value: None,
            plain: false,
            refused,
        }
    }

    /// WordPress, its version and its REST API. `None`: no further.
    async fn wordpress(
        &self,
        run: &mut Run<'_>,
        url: &Url,
        home: &Reply,
    ) -> Result<Option<Index>, Halt> {
        run.begin("wordpress");
        let index = run.wait(self.index(url)).await?;
        let links = home.headers.get_all(reqwest::header::LINK);
        let root =
            crate::connect::rest_root_from_link(url, links.iter().filter_map(|v| v.to_str().ok()));
        let page = String::from_utf8_lossy(&home.body);
        let is_wp = index
            .value
            .as_ref()
            .is_some_and(|i| oauth::has_namespace(i, "wp/v2"))
            || links
                .iter()
                .any(|v| v.to_str().is_ok_and(|v| v.contains("https://api.w.org/")))
            || page.contains("/wp-content/")
            || page.contains("/wp-includes/");
        let blocked = matches!(&index.refused, Some(Ok(r)) if net::blocked(r));
        if index.value.is_none() && !blocked {
            // WordPress is at another folder of this address, by its own word.
            let real = root
                .as_deref()
                .and_then(|r| r.split("wp-json").next())
                .and_then(|r| r.split("?rest_route").next())
                .and_then(|r| sites::normalize_url(r).ok())
                .filter(|r| r.path().trim_end_matches('/') != url.path().trim_end_matches('/'));
            if let Some(real) = real {
                let f = fix(
                    "Use the address where WordPress is installed",
                    "This page belongs to a WordPress site at another address.",
                );
                run.put(problem(
                    format!("WordPress is at {}.", bare(&real)),
                    if self.connected() {
                        f
                    } else {
                        f.use_address(sites::url_string(&real))
                    },
                ));
                return Ok(None);
            }
        }
        if !is_wp && !blocked {
            run.check.found.wordpress = Some(false);
            run.put(problem(
                "This doesn't look like a WordPress site.",
                fix(
                    "This page isn't WordPress",
                    "The address works, but nothing on it says WordPress. The app only looks after WordPress sites.",
                )
                .step(format!(
                    "Use the address where WordPress is installed. If WordPress is in a folder, add the folder: {}/blog",
                    bare(url)
                )),
            ));
            return Ok(None);
        }
        run.check.found.wordpress = is_wp.then_some(true);
        run.put(if is_wp {
            ok("It is a WordPress site.")
        } else {
            skipped("Can't tell: the site refuses the app.")
        });

        run.begin("version");
        let mut v = None;
        if is_wp {
            v = version(
                run.wait(crate::connect::feed_version(&self.http, &self.limits, url))
                    .await?
                    .as_deref(),
            );
            if v.is_none()
                && let Some((core, site)) = self.site
                && !site.sign_in_again
                && site.capabilities["hq_status"] == true
            {
                let id = site.id;
                let hq = run
                    .wait(signed_in(core, move |core| async move {
                        core.call_ability_inner(id, "get-hq-status", json!({}))
                            .await
                    }))
                    .await?;
                v = hq
                    .ok()
                    .and_then(|hq| version(hq["wordpress"]["version"].as_str()));
            }
        }
        run.check.found.version = v.clone();
        run.put(match v {
            Some(v) if !at_least_7_1(&v) => {
                let said = problem(
                    format!("This site runs WordPress {v}."),
                    fix(
                        "Update WordPress on the site first",
                        &format!("The site runs WordPress {v}. The app needs 7.1 or newer, because older versions can't give it a safe sign-in."),
                    )
                    .step("Make a backup of the site with your host or your backup plugin.")
                    .step("On the site, open Dashboard, Updates and update WordPress."),
                );
                run.put(said);
                return Ok(None);
            }
            Some(v) => ok(format!("Version {v}.")),
            None if is_wp => ok("The site hides its version, which is fine."),
            None => skipped("Not checked."),
        });
        Ok(Some(index))
    }

    /// The REST API and everything after it, for the plugin or for Basic mode.
    async fn connection(
        &self,
        run: &mut Run<'_>,
        ask: &Ask,
        url: &Url,
        index: &Index,
    ) -> Result<(), Halt> {
        let basic = self
            .site
            .map_or(ask.basic, |(_, site)| site.mode == Mode::Basic);
        run.begin("rest");
        let mut said = Endpoint::default();
        let mut discovered = None;
        let rest = rest_said(index, url, self.connected());
        run.check.found.firewall |= matches!(&index.refused, Some(Ok(r)) if net::blocked(r));
        if rest.0 == Level::Problem {
            // The plugin's own addresses may answer where the list of them is hidden.
            let try_plugin = !basic
                && matches!(&index.refused, Some(Ok(r)) if !net::blocked(r) && r.status < 500);
            if try_plugin {
                let got = run
                    .wait(oauth::discover_with(
                        &self.http,
                        &self.limits,
                        url,
                        &mut said,
                    ))
                    .await?;
                if matches!(got, Ok(Some(_))) {
                    discovered = Some(got);
                }
            }
            if discovered.is_none() {
                run.put(rest);
                return Ok(());
            }
            run.put(note(
                "The site hides its list of REST addresses, but the plugin's own answers.",
                fix(
                    "The REST API is partly closed",
                    "A security plugin on the site does this. Nothing to do while the connection works.",
                ),
            ));
        } else {
            run.put(rest);
        }

        run.begin("plugin");
        self.plugin_found(run, index, discovered.is_some());
        let folder = self.limits.folders.header(url).is_some();
        if basic {
            return self.basic(run, url, index, folder).await;
        }
        let known = run.check.found.plugin;
        if known.is_none() {
            run.check.found.way = Some(Way::InstallPlugin);
            run.put(problem(
                "No WP Sites HQ plugin found.",
                install_plugin(folder),
            ));
            return Ok(());
        }
        run.put(ok(plugin_line(&run.check.found)));

        run.begin("switch");
        if let Some(off) = index.value.as_ref().and_then(oauth::switch_off) {
            // Older plugins don't list the address, so ask it before saying it is off.
            let got = run
                .wait(oauth::discover_with(
                    &self.http,
                    &self.limits,
                    url,
                    &mut said,
                ))
                .await?;
            // 404 is WordPress's answer for an address no plugin has: the switch is off.
            if said.status == 404 && !matches!(got, Ok(Some(_))) {
                run.check.found.way = Some(Way::SwitchOn);
                run.put(problem(
                    "The plugin is there, but its connection is off.",
                    Fix {
                        steps: switch_steps(off),
                        ..fix(
                            "Switch the plugin's connection on",
                            "The plugin is on the site, but it isn't taking connections from this app yet.",
                        )
                    },
                ));
                return Ok(());
            }
            discovered = Some(got);
        }
        run.put(ok("The plugin takes connections."));

        run.begin("page");
        let got = match discovered {
            Some(got) => got,
            None => {
                run.wait(oauth::discover_with(
                    &self.http,
                    &self.limits,
                    url,
                    &mut said,
                ))
                .await?
            }
        };
        let page = match got {
            // The endpoint itself was refused: the next steps say so, once.
            Err(_) | Ok(None) if said.blocked => {
                skipped("Not checked: the host refused the request before it.")
            }
            Ok(Some(d)) => self.sign_in_page(run, url, &d).await?,
            Ok(None) => problem(
                "The sign-in address is blocked.",
                blocked_page(oauth::BLOCKED),
            ),
            Err(e) => page_error(&e, self.connected()),
        };
        run.check.found.way = (page.0 != Level::Problem && !said.blocked).then_some(Way::Plugin);
        run.put(page);

        if let Some((core, site)) = self.site {
            run.begin("header");
            let h = if site.sign_in_again {
                skipped("Not checked: the site needs a new sign-in.")
            } else if folder {
                ok("Not needed: behind a folder password the app uses its own header.")
            } else {
                let at = site.clone();
                run.wait(signed_in(core, move |core| async move {
                    header(&core, &at).await
                }))
                .await?
                .map_or_else(
                    |_| skipped("Can't tell: the site didn't take the sign-in."),
                    |h| match h {
                        Header::Arrives => ok("The sign-in arrives as it was sent."),
                        Header::Removed => note(
                            "The host removes the sign-in header.",
                            fix(
                                "The app copes with this by itself",
                                "It also sends the sign-in in a header of its own. Nothing to do.",
                            ),
                        ),
                        Header::Neither => skipped("Can't tell: the site didn't take the sign-in."),
                    },
                )
            };
            run.put(h);
        }

        run.begin("posting");
        run.check.found.firewall |= said.blocked;
        let path = Url::parse(&said.url).map_or_else(
            |_| format!("{}/wp-json{}", bare(url), oauth::MCP_ROUTE),
            |u| bare(&u),
        );
        run.put(posting(&said, &path));
        if said.blocked || said.status >= 500 {
            return Ok(());
        }

        let Some((core, site)) = self.site else {
            return Ok(());
        };
        run.begin("sign_in");
        let at = site.clone();
        let list = if site.sign_in_again {
            Err(SiteError::SignInAgain)
        } else {
            run.wait(signed_in(core, move |core| async move {
                core.mcp(
                    &at,
                    Grant::Operator,
                    "tools/list",
                    json!({}),
                    Retry::ReadOnly,
                )
                .await
            }))
            .await?
        };
        let list = match list {
            Ok(list) => list,
            Err(e) => {
                run.put(sign_in_error(&e));
                return Ok(());
            }
        };
        run.put(ok("The site accepts it."));

        run.begin("tools");
        let (names, _) = crate::connect::tool_names(&list);
        run.put(if names.contains(&"update-plugin") {
            ok(format!("{} tools, updates included.", names.len()))
        } else {
            problem(
                "The connection has no update tools.",
                fix(
                    "The connection can't update anything",
                    "The site gave this app only part of its tools.",
                )
                .step("Sign in again, and on the site's page choose This is my WP Sites HQ app (operator).")
                .step("Still the same? Update the WP Sites HQ plugin or Classic Monks on the site.")
                .act(Do::SignIn, "Sign in again"),
            )
        });
        Ok(())
    }

    /// Which plugin of ours is on the site, and the versions known from its sign-in.
    fn plugin_found(&self, run: &mut Run<'_>, index: &Index, answers: bool) {
        let found = &mut run.check.found;
        let has = |n| {
            index
                .value
                .as_ref()
                .is_some_and(|i| oauth::has_namespace(i, n))
        };
        found.plugin = if index.value.as_ref().is_some_and(oauth::has_hq) {
            Some("WP Sites HQ plugin")
        } else if has("classic-monks/v1") {
            Some("Classic Monks")
        } else {
            answers.then_some("WP Sites HQ plugin or Classic Monks")
        };
        if let Some((_, site)) = self.site
            && found.plugin.is_some()
        {
            // Versions are never public, so these are from the last time the site was read.
            let caps = &site.capabilities;
            found.plugin = match caps["plugin"]["name"].as_str() {
                Some("WP Sites HQ") => Some("WP Sites HQ plugin"),
                Some("Classic Monks") => Some("Classic Monks"),
                Some("Classic Monks Pro") => Some("Classic Monks Pro"),
                _ => found.plugin,
            };
            found.plugin_version = version(site.cm_version.as_deref());
            found.connector_version = version(caps["connector"]["version"].as_str());
        }
    }

    /// The page the browser opens to sign in, asked for the way the browser would.
    async fn sign_in_page(
        &self,
        run: &mut Run<'_>,
        url: &Url,
        d: &Discovery,
    ) -> Result<Said, Halt> {
        // Some firewalls refuse the return address in it, so it is the one a real sign-in sends.
        let back = match oauth::Loopback::bind().await {
            Ok(l) => l.redirect_uri,
            Err(_) => oauth::REDIRECT_URIS[0].into(),
        };
        let state = oauth::random_token(24);
        let page = oauth::authorize_url(
            d,
            "wp-sites-hq-check",
            &back,
            &state,
            &oauth::pkce().challenge,
        );
        let Ok(page) = page else {
            return Ok(problem(
                "The site's sign-in address isn't valid.",
                update_plugin("The sign-in address the site gives can't be opened."),
            ));
        };
        // Anything but a firewall's refusal is the site's own page, or a step before it.
        if let Ok(r) = run.wait(self.get(url, &page)).await?
            && net::blocked(&r)
        {
            run.check.found.firewall = true;
            let path = Url::parse(&d.authorization_endpoint).map_or_else(
                |_| bare(url),
                |mut u| {
                    u.set_query(None);
                    bare(&u)
                },
            );
            return Ok(problem(
                "The sign-in address is blocked (403).",
                firewall(&path),
            ));
        }
        Ok(if d.issuer.ends_with("/classic-monks/v1") {
            ok("The site's sign-in page answers.")
        } else {
            note(
                "The sign-in page answers, but the plugin is an older version.",
                update_plugin(
                    "On sites with an object cache, older versions can lose the sign-in before the app gets it.",
                ),
            )
        })
    }

    async fn basic(
        &self,
        run: &mut Run<'_>,
        url: &Url,
        index: &Index,
        folder: bool,
    ) -> Result<(), Halt> {
        let there = run.check.found.plugin;
        run.check.found.way = Some(if there.is_some() {
            Way::Plugin
        } else {
            Way::Basic
        });
        if let Some(name) = there {
            let who = if name.ends_with("plugin") {
                format!("The {name}")
            } else {
                name.into()
            };
            run.put(note(
                format!("{who} is on this site, but Basic mode doesn't use it."),
                fix(
                    "Connect through the plugin",
                    "With it, you can update, undo a plugin or theme update and sign in with one click.",
                )
                .act(Do::ConnectPlugin, "Connect through the plugin"),
            ));
        } else if folder {
            run.check.found.way = Some(Way::InstallPlugin);
            run.put(problem(crate::connect::NEEDS_PLUGIN, install_plugin(true)));
            return Ok(());
        } else {
            run.put(ok("Not on the site. Basic mode doesn't need it."));
        }

        run.begin("passwords");
        let base = sites::url_string(url);
        let root = if index.plain {
            format!("{base}/?rest_route=/")
        } else {
            format!("{base}/wp-json/")
        };
        let at = rest_url(&root, "/wp/v2/users/me");
        let me = run.wait(self.get(url, &at)).await?;
        let auth = index.value.as_ref().and_then(|i| i.get("authentication"));
        let me = match me {
            Ok(me) => me,
            Err(e) => {
                run.put(no_answer(&e, self.connected()));
                return Ok(());
            }
        };
        if net::blocked(&me) {
            run.check.found.firewall = true;
            run.put(problem(
                "A firewall or the host blocks the users address (403).",
                firewall(&format!("{}/wp-json/wp/v2/users/me", bare(url))),
            ));
            return Ok(());
        }
        if auth.is_some_and(|a| a.get("application-passwords").is_none()) {
            run.put(problem(
                "Application passwords are switched off on this site.",
                fix(
                    "Basic mode needs application passwords",
                    "WordPress offers them on every site with https. A security plugin, such as Wordfence, can switch them off.",
                )
                .step("Switch application passwords on in the site's security plugin.")
                .step("Or put the free plugin on the site and connect through it."),
            ));
            return Ok(());
        }
        // Without a credential WordPress refuses in its own words, so the address works.
        let refused = me
            .json::<Value>()
            .is_some_and(|v| v["code"].is_string() || v["id"].is_number());
        if !refused {
            run.put(problem(
                format!("The users address answered {} and nothing the app could read.", me.status),
                fix(
                    "Basic mode can't read users",
                    "A security plugin may close this address to apps. Allow the REST API there, or connect through the plugin.",
                ),
            ));
            return Ok(());
        }
        run.put(ok("WordPress takes them."));

        let Some((core, site)) = self.site else {
            return Ok(());
        };
        run.begin("sign_in");
        let at = site.clone();
        let me = if site.sign_in_again {
            Err(SiteError::SignInAgain)
        } else {
            run.wait(signed_in(core, move |core| async move {
                let secret: AppPassword = core.load_secret(at.id)?;
                core.rest_get(&at.url, &at.api_url, "/wp/v2/users/me", &[], &secret)
                    .await
            }))
            .await?
        };
        run.put(match me {
            Err(e) => sign_in_error(&e),
            Ok(r) if r.status == 200 => ok("The site accepts it."),
            // WordPress says this only when no name and password reached it at all.
            Ok(r) if r.json::<Value>().is_some_and(|v| v["code"] == "rest_not_logged_in") => problem(
                "The host removes the sign-in header.",
                fix(
                    "The application password never arrives",
                    "Basic mode needs the Authorization header, and the host takes it out. The password itself may be right.",
                )
                .step("Ask the host to pass the Authorization header through.")
                .step("Or connect through the plugin, which doesn't need it.")
                .act(Do::ConnectPlugin, "Connect through the plugin"),
            ),
            Ok(_) => sign_in_error(&SiteError::SignInAgain),
        });
        Ok(())
    }
}

/// The request for the home page got no answer in time: that is the home page's problem,
/// not the secure connection's.
fn late_home(run: &mut Run<'_>) {
    let late = run.check.now.and_then(|i| {
        let s = &run.check.steps[i];
        Some((s.level?, s.detail.clone(), s.fix.clone()))
    });
    run.put(skipped("Not checked: the site didn't answer."));
    run.begin("home");
    if let Some(late) = late {
        run.put(late);
    }
}

fn tls_said(e: &NetError, host: &str) -> Said {
    let expired = e.message == net::EXPIRED;
    let detail = match e.cert_ended() {
        Some(at) => format!("The certificate ended on {}.", long_day(at)),
        None => e.message.to_string(),
    };
    problem(
        detail,
        if expired {
            fix(
                "The site's certificate has expired",
                "Without a valid certificate nobody can tell your site from a copy, so the app won't send a sign-in to it. Visitors see a warning too.",
            )
            .step("Renew it in your hosting panel, then check again. Most hosts call it SSL and renew it for free.")
        } else {
            fix(
                "The secure connection failed",
                "Without a valid certificate nobody can tell your site from a copy, so the app won't send a sign-in to it.",
            )
            .step(format!("Ask your host for a certificate that covers {host}. Most hosts call it SSL and give it for free."))
            .step("On a local site (Studio, Local, mkcert), add its certificate authority to this computer's trusted certificates.")
        },
    )
}

fn rest_said(index: &Index, url: &Url, connected: bool) -> Said {
    let path = format!("{}/wp-json/", bare(url));
    let closed = |detail: String, why: &str| {
        problem(
            detail,
            fix("The REST API doesn't answer", why).step(format!("Allow {path} there.")),
        )
    };
    match &index.refused {
        _ if index.value.is_some() && !index.plain => ok("It answers."),
        Some(Ok(r)) if index.value.is_some() && net::blocked(r) => note(
            "A firewall or the host refuses /wp-json/, but its plain address answers.",
            firewall(&path),
        ),
        _ if index.value.is_some() => ok("It answers at its plain address."),
        Some(Err(e)) => no_answer(e, connected),
        Some(Ok(r)) if net::blocked(r) => problem(
            "A firewall or the host blocks the REST API (403).",
            firewall(&path),
        ),
        Some(Ok(r)) if net::php_fatal(&r.body) => {
            problem("The REST API shows a PHP fatal error.", site_broken())
        }
        Some(Ok(r)) if r.status >= 500 => problem(
            format!("The REST API answered {}.", r.status),
            site_broken(),
        ),
        Some(Ok(r)) if matches!(r.status, 401 | 403) => closed(
            format!(
                "The REST API answers only people who are signed in ({}).",
                r.status
            ),
            "A security or login plugin on the site closes it. The app needs it to connect.",
        ),
        Some(Ok(r)) if r.status == 200 => closed(
            "The REST API answered with a page, not with data.".into(),
            "A coming soon, login or cache plugin may answer in its place.",
        ),
        Some(Ok(r)) => closed(
            format!("The REST API answered {}.", r.status),
            "A security plugin may have switched it off. Or open Settings, Permalinks on the site and press Save Changes, which repairs its addresses.",
        ),
        None => closed(
            "The REST API didn't answer.".into(),
            "Check again in a minute.",
        ),
    }
}

fn plugin_line(found: &Found) -> String {
    let mut line = found.plugin.unwrap_or_default().to_string();
    for (what, v) in [
        ("", &found.plugin_version),
        (", connector", &found.connector_version),
    ] {
        if let Some(v) = v {
            line.push_str(&format!("{what} {v}"));
        }
    }
    line + "."
}

/// Where the switch is, from the one text that says it for each plugin.
fn switch_steps(off: &str) -> Vec<String> {
    off.split(". ")
        .skip(1)
        .map(|s| format!("{}.", s.trim_end_matches('.')))
        .collect()
}

fn blocked_page(why: &str) -> Fix {
    fix("The sign-in address is blocked", why)
        .step("Allow /.well-known/ in the site's security plugin or firewall, or ask the host to.")
        .step("Or update the WP Sites HQ plugin or Classic Monks on the site.")
}

/// The sign-in details couldn't be read. Only our own words, and the other plugin by its known name.
fn page_error(e: &OAuthError, connected: bool) -> Said {
    match e {
        OAuthError::Net(e) => no_answer(e, connected),
        OAuthError::Foreign(named) => {
            let who = if named.to_ascii_lowercase().contains("novamira") {
                "Another plugin (Novamira)"
            } else {
                "Another plugin"
            };
            problem(
                format!("{who} answers for the site's sign-in."),
                update_plugin(
                    "Two plugins offer a sign-in on this site, and this plugin is too old to step around the other one.",
                ),
            )
        }
        OAuthError::Site(why) if why == oauth::BLOCKED => {
            problem("The sign-in address is blocked.", blocked_page(why))
        }
        OAuthError::Site(why) => problem(
            why.clone(),
            update_plugin("The site's sign-in details can't be used."),
        ),
    }
}

fn posting(said: &Endpoint, path: &str) -> Said {
    match said.status {
        _ if said.blocked => problem(
            "The host blocks this kind of request (403).",
            Fix {
                message: Some(format!(
                    "Please allow POST requests to {path} from the app \"WP Sites HQ\". Your firewall answers them with 403 (forbidden)."
                )),
                ..firewall(path)
            },
        ),
        // The endpoint asks for a sign-in: just what it should say to a stranger.
        401 => ok("The site takes messages, and asks for a sign-in."),
        s @ 500.. => problem(format!("The plugin's address answered {s}."), site_broken()),
        s => note(
            format!("The plugin's address answered {s}."),
            fix(
                "An unusual answer",
                "The site may still connect. If it doesn't, send the report to your host.",
            ),
        ),
    }
}

/// A sign-in that didn't work. A site's own error text stays out: it can hold anything.
fn sign_in_error(e: &SiteError) -> Said {
    match e {
        SiteError::SignInAgain => problem(
            "The site no longer accepts the sign-in.",
            fix(
                "Sign in again",
                "The sign-in ended or was removed on the site. Signing in again keeps the site's group, tags and notes.",
            )
            .act(Do::SignIn, "Sign in again"),
        ),
        SiteError::NoAnswer(m) => problem(
            *m,
            fix("The site stopped answering", "Check again in a minute."),
        ),
        _ => problem(
            "The site answered the sign-in with an error.",
            fix(
                "The plugin had a problem",
                "Check again in a minute. If it stays, update the plugin on the site, or look in the site's error log.",
            ),
        ),
    }
}

/// Send the token in one header at a time.
async fn header(core: &Core, site: &Site) -> Result<Header, SiteError> {
    let token = core.access_token(site, Grant::Operator).await?.access_token;
    let bearer = format!("Bearer {token}");
    for (name, means) in [
        ("authorization", Header::Arrives),
        ("x-cm-authorization", Header::Removed),
    ] {
        let reply = net::send(&core.limits, &site.url, Retry::Write, || {
            core.http
                .post(&site.api_url)
                .header(name, &bearer)
                .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }))
        })
        .await?;
        if reply.status == 200 {
            return Ok(means);
        }
    }
    Ok(Header::Neither)
}

// ---- In the core ----

impl Core {
    /// Start a check. It replaces one still running; `told` hears every step.
    pub fn check_start(
        self: &Arc<Self>,
        ask: Ask,
        told: impl Fn(&Check) + Send + Sync + 'static,
    ) -> Result<u64, SiteError> {
        self.check_within(ask, (STEP, ALL), told)
    }

    fn check_within(
        self: &Arc<Self>,
        mut ask: Ask,
        limits: (Duration, Duration),
        told: impl Fn(&Check) + Send + Sync + 'static,
    ) -> Result<u64, SiteError> {
        let mut site = ask.site_id.map(|id| self.site(id)).transpose()?;
        if let (None, Some(url)) = (&site, &ask.url)
            && let Ok(url) = sites::normalize_url(url)
            && let Some(id) = self.db(|c| sites::find_by_url(c, &sites::url_string(&url)))?
        {
            site = Some(self.site(id)?);
        }
        let mut folders = self.limits.folders.clone();
        let mut secrets = Vec::new();
        if let Some(s) = &site {
            ask.url = Some(s.url.clone());
            secrets.extend(s.username.clone());
            secrets.extend(s.folder_user.clone());
        } else {
            // A site that isn't connected gets only what was typed for this check.
            folders = net::Folders::default();
            if let Some(f) = &ask.folder
                && let Some(Ok(url)) = ask.url.as_deref().map(sites::normalize_url)
            {
                let f = crate::connect::folder_input(f)?;
                folders.set(&sites::url_string(&url), &f.username, &f.password);
                secrets.extend(told_secrets(&f));
            }
        }
        ask.folder = None;
        let id = u64::from_le_bytes({
            let mut b = [0u8; 8];
            // JavaScript keeps whole numbers up to 2^53.
            getrandom::fill(&mut b[..6]).expect("the OS random source works");
            b
        });
        let (stop, stopped) = watch::channel(false);
        // Dropping the last check's sender stops it.
        *self.checking.lock().unwrap() = Some(Kept {
            id,
            stop,
            report: None,
        });
        let core = self.clone();
        tokio::spawn(async move {
            let basic = site.as_ref().map_or(ask.basic, |s| s.mode == Mode::Basic);
            let steps = steps_for(ask.url.is_some(), basic, site.is_some());
            let mut run = Run::new(id, steps, &told, stopped, limits);
            run.check.site_id = site.as_ref().map(|s| s.id);
            run.check.host = ask
                .url
                .as_deref()
                .map(|u| sites::normalize_url(u).map_or_else(|_| "The site".into(), |u| bare(&u)));
            let mut with = With {
                http: core.http.clone(),
                limits: Limits::once(folders),
                online: core.feeds.online.clone(),
                site: site.as_ref().map(|s| (&core, s)),
            };
            if core.check_computer(&mut run).await.is_ok() {
                let _ = with.check(&mut run, &ask).await;
            }
            run.finish();
            // The report is there before the window hears that the check is over.
            let text = report(&run.check, ask.url.as_deref(), &secrets);
            if let Some(kept) = core
                .checking
                .lock()
                .unwrap()
                .as_mut()
                .filter(|k| k.id == id)
            {
                kept.report = Some(text);
            }
            told(&run.check);
        });
        Ok(id)
    }

    /// Stop a check where it is. A request that uses the site's sign-in is left to finish.
    pub fn check_stop(&self, id: u64) {
        if let Some(k) = self.checking.lock().unwrap().as_ref()
            && k.id == id
        {
            let _ = k.stop.send(true);
        }
    }

    /// The report of the last check, as text a person can read before copying it.
    pub fn check_report(&self, id: u64) -> Result<String, SiteError> {
        let kept = self.checking.lock().unwrap();
        kept.as_ref()
            .filter(|k| k.id == id)
            .and_then(|k| k.report.clone())
            .ok_or_else(|| plain("That check isn't finished. Run it again."))
    }

    /// The data folder, database and keychain this core has open already: no second lock.
    async fn check_computer(self: &Arc<Self>, run: &mut Run<'_>) -> Result<(), Halt> {
        type Look = fn(&Core) -> Said;
        let looks: [(&str, Look); 3] = [
            ("data", |c| {
                let shown = c.home.display().to_string();
                let user = dirs::home_dir();
                data_said(&c.home, &redact(&shown, &[], "", user.as_deref()))
            }),
            ("database", |c| {
                let store = c.store.lock().unwrap();
                let read = store.schema_version().and_then(|v| {
                    // The version is in the header; a table shows the pages can be read.
                    store
                        .conn()
                        .query_row("SELECT count(*) FROM sites", [], |r| r.get::<_, i64>(0))?;
                    Ok(v)
                });
                database_said(read.map_err(|e| e.to_string()))
            }),
            ("keychain", |c| match c.vault() {
                Err(e) => keychain_refused(&e.to_string()),
                Ok(v) => round_trip(c.store.lock().unwrap().conn(), &v),
            }),
        ];
        for (id, look) in looks {
            run.begin(id);
            let core = self.clone();
            // A locked keychain can wait for a person, so it never holds up the runtime.
            let said = match run
                .wait(tokio::task::spawn_blocking(move || look(&core)))
                .await
            {
                Ok(said) => said.unwrap_or_else(|_| skipped("Not checked.")),
                Err(Halt) if run.check.state == State::Stopped => return Err(Halt),
                Err(Halt) if id == "keychain" => {
                    keychain_refused("it didn't answer. It may be asking you to unlock it")
                }
                Err(Halt) => continue,
            };
            run.put(said);
        }
        Ok(())
    }
}

// ---- The report ----

/// A folder password in the forms it travels in.
fn told_secrets(f: &AppPassword) -> Vec<String> {
    use base64::Engine;
    let b64 = |s: &str| base64::engine::general_purpose::STANDARD.encode(s);
    let percent = |s: &str| {
        let mut u = Url::parse("http://x/").expect("a valid address");
        let _ = u.set_password(Some(s));
        u.password().unwrap_or_default().to_string()
    };
    vec![
        b64(&format!("{}:{}", f.username, f.password)),
        b64(&f.password),
        percent(&f.password),
        f.password.clone(),
        f.username.clone(),
    ]
}

/// The operating system as people know it, "Ubuntu 26.04 LTS".
fn system() -> String {
    let run = |cmd: &str, args: &[&str]| {
        let mut c = std::process::Command::new(cmd);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            c.creation_flags(CREATE_NO_WINDOW);
        }
        let out = c.args(args).output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!text.is_empty()).then_some(text)
    };
    let name = match std::env::consts::OS {
        "macos" => run("sw_vers", &["-productVersion"]).map(|v| format!("macOS {v}")),
        "windows" => run("cmd", &["/c", "ver"]),
        _ => std::fs::read_to_string("/etc/os-release")
            .ok()
            .and_then(|t| {
                let name = t.lines().find_map(|l| l.strip_prefix("PRETTY_NAME="))?;
                Some(name.trim_matches('"').to_string())
            }),
    };
    format!(
        "{}, {}",
        name.unwrap_or_else(|| std::env::consts::OS.into()),
        std::env::consts::ARCH
    )
}

fn report(c: &Check, url: Option<&str>, secrets: &[String]) -> String {
    let found = &c.found;
    let now = oauth::now();
    let mut lines = vec![
        "WP Sites HQ connection check".to_string(),
        String::new(),
        format!("App          {}", crate::VERSION),
        format!("System       {}", system()),
        format!(
            "Time         {} {:02}:{:02} UTC",
            paths::day(now),
            now.rem_euclid(86_400) / 3600,
            now.rem_euclid(3600) / 60
        ),
    ];
    let address = url.and_then(|u| sites::normalize_url(u).ok());
    if let Some(u) = &address {
        lines.push(format!("Address      {}", sites::url_string(u)));
    }
    if let Some(v) = &found.version {
        lines.push(format!("WordPress    {v}"));
    }
    if found.plugin.is_some() {
        lines.push(format!("Plugin       {}", plugin_line(found)));
    }
    lines.push(format!("Result       {}", c.said));
    for group in [Group::Computer, Group::Site] {
        let mut steps = c.steps.iter().filter(|s| s.group == group).peekable();
        if steps.peek().is_none() {
            continue;
        }
        lines.push(String::new());
        lines.push(match (group, &address) {
            (Group::Computer, _) => "This computer".into(),
            (_, Some(u)) => bare(u),
            _ => "The site".into(),
        });
        for s in steps {
            let level = match s.level {
                Some(Level::Ok) => "ok",
                Some(Level::Note) => "note",
                Some(Level::Problem) => "problem",
                Some(Level::Skipped) | None => "skipped",
            };
            lines.push(format!("  {level:<8} {:<22} {}", s.title, s.detail));
        }
    }
    let home = dirs::home_dir();
    let host = address
        .as_ref()
        .and_then(|u| u.host_str())
        .unwrap_or_default();
    let mut text: Vec<String> = lines
        .iter()
        .map(|l| redact(l, secrets, host, home.as_deref()))
        .collect();
    text.push(String::new());
    text.join("\n")
}

const HIDDEN: &str = "[hidden]";
/// What follows one of these and a `:` or `=` is a secret, to the end of the line.
const SECRET_NAMES: &[&str] = &[
    "authorization",
    "cookie",
    "password",
    "passwd",
    "pwd",
    "pass",
    "secret",
    "token",
    "nonce",
    "session",
    "sessid",
    "phpsessid",
    "key",
    "auth",
    "code",
    "code_challenge",
    "code_verifier",
    "state",
    "user",
    "username",
    "user_login",
    "login",
    "log",
    "email",
    "sig",
    "signature",
];

/// One line of the report without anything that belongs to a person: secrets this check used,
/// anything that looks like one, addresses' user part and query, and the home folder's name.
/// `host` is the checked site's own name, which stays.
fn redact(line: &str, secrets: &[String], host: &str, home: Option<&Path>) -> String {
    let mut s: String = line
        .chars()
        .map(|c| {
            if c.is_control() || is_invisible(c) {
                ' '
            } else {
                c
            }
        })
        .take(400)
        .collect();
    if let Some(home) = home.and_then(Path::to_str).filter(|h| h.len() > 1) {
        s = s.replace(home, "~");
    }
    for root in ["/home/", "/Users/", "\\Users\\"] {
        while let Some(i) = s.find(root) {
            let from = i + root.len();
            let end = s[from..]
                .find(['/', '\\', ' ', '"', '\''])
                .map_or(s.len(), |e| from + e);
            // `C:` goes with it.
            let start = if s[..i].ends_with(':') {
                i.saturating_sub(2)
            } else {
                i
            };
            s.replace_range(start..end, "~");
        }
    }
    for secret in secrets.iter().filter(|x| !x.is_empty()) {
        s = hide_word(&s, secret, host);
    }
    // `password=let me in`, `Cookie: a=b; c=d`, `"token":"x"`: the rest of the line goes.
    if let Some(at) = named_secret(&s) {
        s.truncate(at);
        s.push_str(HIDDEN);
    }
    let mut out = String::new();
    let mut hide_next = false;
    for part in s.split_inclusive(' ') {
        let word = part.trim_end_matches(' ');
        let space = &part[word.len()..];
        let plain = word
            .trim_matches(|c: char| !c.is_ascii_alphanumeric())
            .to_ascii_lowercase();
        if std::mem::take(&mut hide_next) && !word.is_empty() && plain != "mode" {
            out.push_str(HIDDEN);
        } else {
            out.push_str(&clean_word(word, host));
            // `Bearer x`, `Basic x`, but not "Basic mode".
            hide_next = matches!(plain.as_str(), "bearer" | "basic" | "digest")
                || (hide_next && word.is_empty());
        }
        out.push_str(space);
    }
    hide_app_password(&out)
}

/// Characters that show as nothing, and could hide text or turn a line around.
fn is_invisible(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
}

/// Hide `secret` where it stands on its own, but not inside the site's own name.
fn hide_word(line: &str, secret: &str, host: &str) -> String {
    let mut out = String::new();
    let mut from = 0;
    while let Some(i) = line[from..].find(secret) {
        let (a, b) = (from + i, from + i + secret.len());
        let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        let inside = word(line[..a].chars().next_back()) || word(line[b..].chars().next());
        let in_host = !host.is_empty()
            && line
                .match_indices(host)
                .any(|(h, _)| h <= a && b <= h + host.len());
        // A short name is often part of a word; a long secret never is.
        if (inside && secret.len() < 8) || in_host {
            out.push_str(&line[from..b]);
        } else {
            out.push_str(&line[from..a]);
            out.push_str(HIDDEN);
        }
        from = b;
    }
    out.push_str(&line[from..]);
    out
}

/// Where the value of a named secret begins.
fn named_secret(line: &str) -> Option<usize> {
    // ASCII lowercasing keeps byte offsets.
    let lower = line.to_ascii_lowercase();
    lower
        .match_indices([':', '='])
        .filter(|(i, _)| {
            // The address itself: `https://token:x@host` is cut as an address.
            let name = lower[..*i].trim_end_matches(['"', '\'', ' ', '\\']);
            SECRET_NAMES.iter().any(|n| {
                name.strip_suffix(n)
                    .is_some_and(|before| !before.ends_with(|c: char| c.is_ascii_alphanumeric()))
            })
        })
        .map(|(i, _)| i + 1)
        .next()
}

fn clean_word(word: &str, host: &str) -> String {
    if let Some(i) = word.find("://") {
        let rest = &word[i + 3..];
        let rest = &rest[..rest.find(['?', '#']).unwrap_or(rest.len())];
        let end = rest.find('/').unwrap_or(rest.len());
        let (server, path) = rest.split_at(end);
        let server = server.rsplit('@').next().unwrap_or_default();
        return format!(
            "{}://{}{}",
            &word[..i],
            clean_parts(server, host),
            clean_parts(path, host)
        );
    }
    let lower = word.to_ascii_lowercase();
    if word.contains('@') || lower.contains("%40") {
        return HIDDEN.into();
    }
    let word = match word.find('?') {
        Some(i) if i + 1 < word.len() => &word[..i],
        _ => word,
    };
    clean_parts(word, host)
}

/// Hide the parts of a word or path that look like a token.
fn clean_parts(word: &str, host: &str) -> String {
    if word.eq_ignore_ascii_case(host) {
        return word.into();
    }
    word.split_inclusive(['/', '.', ':', ',', ';'])
        .map(|part| {
            let end = part.trim_end_matches(['/', '.', ':', ',', ';']);
            if is_token(end) {
                format!("{HIDDEN}{}", &part[end.len()..])
            } else {
                part.to_string()
            }
        })
        .collect()
}

/// `cmat_…`, or a long run no person would type.
fn is_token(s: &str) -> bool {
    if s.contains("cmat_") || s.contains("cmrt_") || s.contains("cmc_") {
        return true;
    }
    let digits = s.chars().filter(char::is_ascii_digit).count();
    let opaque = s
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '_' | '-' | '=' | '%' | '~'));
    opaque && ((s.len() >= 20 && digits > 0) || s.len() >= 32)
}

/// An application password as WordPress shows it: six groups of four.
fn hide_app_password(line: &str) -> String {
    let words: Vec<&str> = line.split(' ').collect();
    let four = |w: &&str| w.len() == 4 && w.chars().all(|c| c.is_ascii_alphanumeric());
    let at = words.windows(6).position(|w| w.iter().all(four));
    match at {
        Some(i) => {
            let mut kept = words[..i].to_vec();
            kept.push(HIDDEN);
            let rest = hide_app_password(&words[i + 6..].join(" "));
            kept.push(&rest);
            kept.join(" ")
        }
        None => line.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Options;
    use crate::security::Feeds;
    use crate::testsite::TestSite;
    use std::sync::Mutex;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    const FAST: (Duration, Duration) = (Duration::from_millis(400), Duration::from_secs(30));

    /// A core whose own online check asks `online`.
    async fn core(online: &str) -> (tempfile::TempDir, Arc<Core>) {
        let home = tempfile::tempdir().unwrap();
        let opts = Options {
            keychain: Ok(keyring_core::mock::Store::new().unwrap()),
            feeds: Feeds {
                online: vec![online.into()],
                ..Default::default()
            },
            ..Default::default()
        };
        let core = Core::start(home.path(), opts).await.unwrap();
        (home, core)
    }

    /// A site with the plugin, its connection on.
    async fn healthy() -> TestSite {
        let site = TestSite::start().await;
        let mut s = site.state();
        s.new_connector = true;
        s.mcp_listed = true;
        s.namespaces = vec!["classic-monks/v1", "wp-sites-hq/v1"];
        drop(s);
        site
    }

    fn browser(url: &str) -> std::io::Result<()> {
        let url = url.to_string();
        tokio::spawn(async move { reqwest::get(url).await });
        Ok(())
    }

    fn at(url: &str) -> Ask {
        Ask {
            url: Some(url.into()),
            ..Ask::default()
        }
    }

    async fn run_within(core: &Arc<Core>, ask: Ask, limits: (Duration, Duration)) -> Check {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        core.check_within(ask, limits, move |c| {
            let _ = tx.send(c.clone());
        })
        .unwrap();
        loop {
            let c = rx.recv().await.expect("the check ends");
            if c.state != State::Running {
                assert!(c.steps.iter().all(|s| s.level.is_some()), "{c:#?}");
                // Redaction takes nothing out of what the app itself says.
                let host = c.host.as_deref().unwrap_or_default();
                for s in &c.steps {
                    let line = format!("  problem  {} {}", s.title, s.detail);
                    assert_eq!(redact(&line, &[], host, None), line);
                }
                return c;
            }
        }
    }

    async fn run(core: &Arc<Core>, ask: Ask) -> Check {
        run_within(core, ask, (STEP, ALL)).await
    }

    fn step<'a>(c: &'a Check, id: &str) -> &'a Step {
        c.steps.iter().find(|s| s.id == id).expect(id)
    }

    #[track_caller]
    fn says(c: &Check, id: &str, level: Level, words: &str) {
        let s = step(c, id);
        assert_eq!(s.level, Some(level), "{id}: {}\n{c:#?}", s.detail);
        assert!(s.detail.contains(words), "{id}: {}", s.detail);
        if matches!(level, Level::Problem | Level::Note) {
            let fix = s.fix.as_ref().expect("a problem says what to do");
            assert!(!fix.title.is_empty() && !fix.why.is_empty(), "{fix:?}");
        }
    }

    /// The one problem, and every step after it skipped.
    #[track_caller]
    fn stops_at(c: &Check, id: &str, words: &str) {
        says(c, id, Level::Problem, words);
        let i = c.steps.iter().position(|s| s.id == id).unwrap();
        for s in &c.steps[..i] {
            assert_ne!(s.level, Some(Level::Problem), "{}: {}", s.id, s.detail);
        }
        for s in &c.steps[i + 1..] {
            assert_eq!(s.level, Some(Level::Skipped), "{}: {}", s.id, s.detail);
        }
        assert!(
            c.said
                .starts_with(&format!("Stopped at: {}. ", step(c, id).title)),
            "{}",
            c.said
        );
    }

    #[tokio::test]
    async fn a_new_site_with_the_plugin_has_everything_a_connection_needs() {
        let site = healthy().await;
        let (_h, core) = core(&site.url).await;
        let c = run(&core, at(&site.url)).await;
        assert!(c.steps.iter().all(|s| s.level == Some(Level::Ok)), "{c:#?}");
        assert_eq!(c.said, "Everything a connection needs works.");
        assert_eq!(c.steps.len(), 18);
        let f = &c.found;
        assert_eq!(f.home_status, Some(200));
        assert_eq!(f.version.as_deref(), Some("7.1.3"));
        assert_eq!(f.plugin, Some("WP Sites HQ plugin"));
        assert_eq!(f.folder, Some(FolderPassword::None));
        assert_eq!(f.way, Some(Way::Plugin));
        assert!(!f.firewall);
        // A stranger's site: no credential in any request, and only a handful of them.
        let s = site.state();
        assert!(s.requests.iter().all(|(.., own)| !own), "{:?}", s.requests);
        assert_eq!(
            s.requests.iter().filter(|(m, ..)| m == "POST").count(),
            1,
            "{:?}",
            s.requests
        );
        assert!(s.requests.len() <= 9, "{:#?}", s.requests);
    }

    #[tokio::test]
    async fn a_connected_site_is_checked_with_its_sign_in() {
        let site = healthy().await;
        let (_h, core) = core(&site.url).await;
        let s = core.add_site_oauth(&site.url, browser).await.unwrap();
        let ask = || Ask {
            site_id: Some(s.id),
            ..Ask::default()
        };
        let c = run(&core, ask()).await;
        assert_eq!(c.said, "The connection works.", "{c:#?}");
        assert_eq!(c.found.plugin, Some("Classic Monks Pro"));
        assert_eq!(c.found.connector_version.as_deref(), Some("1.1.0"));
        says(
            &c,
            "plugin",
            Level::Ok,
            "Classic Monks Pro 2.6.0-dev, connector 1.1.0.",
        );
        // Its address typed by hand is the same site.
        let c = run(&core, at(&site.url)).await;
        assert_eq!(c.site_id, Some(s.id));

        // The host takes the header out: a note, since the other header arrives.
        site.state().strip_authorization = true;
        let c = run(&core, ask()).await;
        says(&c, "header", Level::Note, "removes the sign-in header");
        says(&c, "sign_in", Level::Ok, "");
        assert_eq!(c.said, "It works, with 1 note.");
        site.state().strip_authorization = false;

        // Hidden version: the site is asked with its sign-in.
        site.state().feed_version = None;
        let c = run(&core, ask()).await;
        says(&c, "version", Level::Ok, "Version 7.1.3.");

        site.state().no_tools = vec!["update-plugin"];
        let c = run(&core, ask()).await;
        stops_at(&c, "tools", "no update tools");
        assert_eq!(
            step(&c, "tools").fix.as_ref().unwrap().acts[0].does,
            Do::SignIn
        );

        // The site ends the grant.
        site.state().access_tokens.clear();
        site.state().refresh = crate::testsite::Refresh::ServerError;
        let c = run(&core, ask()).await;
        says(&c, "header", Level::Skipped, "");
        stops_at(&c, "sign_in", "no longer accepts the sign-in");
        // Known to need one: nothing is sent with the old sign-in.
        site.state().requests.clear();
        let c = run(&core, ask()).await;
        stops_at(&c, "sign_in", "no longer accepts the sign-in");
        assert!(site.state().requests.iter().all(|(.., own)| !own));
    }

    #[tokio::test]
    async fn this_computer_good_and_bad() {
        let site = healthy().await;
        // Only the Unix part moves the folder; everywhere it has to live as long as the core.
        #[cfg_attr(not(unix), allow(unused_variables))]
        let (home, core1) = core(&site.url).await;
        let c = run(&core1, Ask::default()).await;
        assert_eq!(c.steps.len(), 5);
        assert!(c.host.is_none());
        for id in ["data", "database", "keychain", "internet"] {
            says(&c, id, Level::Ok, "");
        }

        // The tables are gone.
        core1
            .db(|c| c.execute_batch("PRAGMA foreign_keys = OFF; DROP TABLE sites;"))
            .unwrap();
        // The folder can't be written.
        #[cfg(unix)]
        let _gone = {
            let away = home.path().with_extension("away");
            std::fs::rename(home.path(), &away).unwrap();
            std::fs::write(home.path(), "a file").unwrap();
            away
        };
        let c = run(&core1, Ask::default()).await;
        says(&c, "database", Level::Problem, "couldn't be read");
        #[cfg(unix)]
        {
            says(&c, "data", Level::Problem, "can't write to its folder");
            std::fs::remove_file(home.path()).unwrap();
            std::fs::rename(_gone, home.path()).unwrap();
        }

        // No keychain, no internet.
        let home = tempfile::tempdir().unwrap();
        let opts = Options {
            keychain: Err("no D-Bus".into()),
            ..Default::default()
        };
        let bare = Core::start(home.path(), opts).await.unwrap();
        let c = run(&bare, Ask::default()).await;
        says(
            &c,
            "keychain",
            Level::Problem,
            "The system keychain refused: no D-Bus",
        );
        says(&c, "internet", Level::Problem, "This computer is offline.");

        let (level, detail, _) = certificates(&["SSL_CERT_FILE"]);
        assert_eq!(level, Level::Note);
        assert!(detail.ends_with("trusted: SSL_CERT_FILE"), "{detail}");
        assert_eq!(certificates(&[]).0, Level::Ok);
    }

    /// `wpshq doctor` may run beside an older app that uses the folder: only the app updates it.
    #[test]
    fn the_doctor_leaves_an_older_database_as_it_is() {
        let home = tempfile::tempdir().unwrap();
        let path = paths::database(home.path());
        crate::store::old_version(&path, 11, |_| {});
        let before = std::fs::read(&path).unwrap();
        let steps = computer_alone(home.path(), Err("no keychain here".into()));
        let said = steps.iter().find(|s| s.id == "database").unwrap();
        assert_eq!(said.level, Some(Level::Ok), "{}", said.detail);
        assert!(
            said.detail.starts_with("It opens (version 11). The app"),
            "{}",
            said.detail
        );
        assert!(std::fs::read(&path).unwrap() == before, "it was written to");
    }

    #[tokio::test]
    async fn offline_leaves_a_public_site_alone() {
        let site = healthy().await;
        let (_h, core) = core("http://127.0.0.1:9").await;
        let c = run(&core, at("https://bakery.wpshq")).await;
        says(&c, "internet", Level::Problem, "offline");
        for s in c.steps.iter().filter(|s| s.group == Group::Site) {
            assert_eq!(s.detail, "Not checked: this computer is offline.");
        }
        // A site on this computer works without the internet.
        let c = run(&core, at(&site.url)).await;
        says(&c, "internet", Level::Note, "offline");
        assert_eq!(c.said, "It works, with 1 note.");
    }

    #[tokio::test]
    async fn address_and_name() {
        let site = healthy().await;
        let (_h, core) = core(&site.url).await;
        for (typed, words) in [
            ("not an address", "isn't a site address"),
            ("http://example.com", "Use https://"),
            ("https://sam:pw@example.com", "Leave the user name"),
        ] {
            let c = run(&core, at(typed)).await;
            stops_at(&c, "address", words);
            assert!(!core.check_report(c.id).unwrap().contains("sam"));
        }
        let c = run(&core, at("https://exmaple.invalid")).await;
        stops_at(&c, "name", "No server has the name exmaple.invalid.");
    }

    #[tokio::test]
    async fn the_home_page_and_what_stands_before_it() {
        let site = healthy().await;
        let (_h, core) = core(&site.url).await;
        site.state().home_status = 503;
        stops_at(&run(&core, at(&site.url)).await, "home", "It answered 503.");
        site.state().home_status = 200;
        site.state().php_fatal = true;
        stops_at(&run(&core, at(&site.url)).await, "home", "PHP fatal error");
        site.state().php_fatal = false;
        site.state().refuses_visitors = Some(404);
        let c = run(&core, at(&site.url)).await;
        says(&c, "home", Level::Note, "It answered 404.");
        site.state().refuses_visitors = None;
        let c = run(&core, at("http://127.0.0.1:9")).await;
        stops_at(&c, "home", "Couldn't reach this site");

        // Folder password: needed, wrong, right.
        site.state().folder_password = Some(("staging".into(), "let me in".into()));
        let c = run(&core, at(&site.url)).await;
        stops_at(&c, "folder", "The host asks for a folder password.");
        assert_eq!(c.found.folder, Some(FolderPassword::Needed));
        let with = |password: &str| Ask {
            folder: Some(AppPassword {
                username: "staging".into(),
                password: password.into(),
            }),
            ..at(&site.url)
        };
        let c = run(&core, with("no")).await;
        stops_at(&c, "folder", "didn't accept");
        let c = run(&core, with("let me in")).await;
        assert_eq!(c.found.folder, Some(FolderPassword::Accepted));
        assert_eq!(c.said, "Everything a connection needs works.", "{c:#?}");
        // Used for the check only.
        assert!(core.limits.folders.username(&site.url).is_none());
        // Basic mode can't pass it without the plugin.
        site.state().namespaces.clear();
        let c = run(
            &core,
            Ask {
                basic: true,
                ..with("let me in")
            },
        )
        .await;
        stops_at(&c, "plugin", "folder password need the WP Sites HQ plugin");
    }

    #[tokio::test]
    async fn an_address_that_moved_is_named_and_not_asked() {
        let site = healthy().await;
        let (_h, core) = core(&site.url).await;
        // Another name for this computer: a request to it would arrive here.
        let away = site.url.replace("127.0.0.1", "localhost");
        site.state().home_location =
            Some(away.replace("http://", "http://sam:hunter2@") + "/?token=abc123");
        let c = run(&core, at(&site.url)).await;
        stops_at(&c, "redirect", "The site sends visitors to localhost.");
        let act = &step(&c, "redirect").fix.as_ref().unwrap().acts[0];
        assert_eq!(
            (act.does, act.value.as_deref()),
            (Do::UseAddress, Some(away.as_str()))
        );
        assert_eq!(
            site.state().requests.len(),
            2,
            "{:?}",
            site.state().requests
        );
        let text = core.check_report(c.id).unwrap();
        for secret in ["sam", "hunter2", "token", "abc123"] {
            assert!(!text.contains(secret), "{text}");
        }
    }

    #[tokio::test]
    async fn wordpress_its_version_and_the_rest_api() {
        let site = healthy().await;
        let (_h, core) = core(&site.url).await;
        site.state().feed_version = Some("6.8.2".into());
        stops_at(
            &run(&core, at(&site.url)).await,
            "version",
            "This site runs WordPress 6.8.2.",
        );
        site.state().feed_version = None;
        let c = run(&core, at(&site.url)).await;
        says(&c, "version", Level::Ok, "hides its version");
        // A version that isn't one is the site's own text: not shown.
        site.state().feed_version = Some("hunter2-secret".into());
        let c = run(&core, at(&site.url)).await;
        says(&c, "version", Level::Ok, "hides its version");

        // Issue 30: BBQ Firewall answers everything with its own 403.
        site.state().firewall = true;
        let c = run(&core, at(&site.url)).await;
        stops_at(
            &c,
            "rest",
            "A firewall or the host blocks the REST API (403).",
        );
        assert!(c.found.firewall && c.found.wordpress.is_none());
        let host = site.url.trim_start_matches("http://");
        let fix = step(&c, "rest").fix.as_ref().unwrap();
        assert!(
            fix.message
                .as_ref()
                .unwrap()
                .contains(&format!("{host}/wp-json/ "))
        );
        site.state().firewall = false;

        site.state().plain_permalinks = true;
        let c = run(&core, at(&site.url)).await;
        says(&c, "rest", Level::Ok, "plain address");
        site.state().plain_permalinks = false;

        // The list is behind a login wall, but the plugin answers.
        site.state().index_blocked = true;
        let c = run(&core, at(&site.url)).await;
        says(&c, "rest", Level::Note, "hides its list");
        assert_eq!(c.found.way, Some(Way::Plugin));
        site.state().mcp_off = true;
        let c = run(&core, at(&site.url)).await;
        stops_at(&c, "rest", "signed in (401)");

        site.state().no_link = true;
        let c = run(&core, at(&site.url)).await;
        stops_at(&c, "wordpress", "doesn't look like a WordPress site");
        assert_eq!(c.found.wordpress, Some(false));

        // A page of a WordPress site that is somewhere else on the same address.
        let c = run(&core, at(&format!("{}/shop", site.url))).await;
        stops_at(&c, "wordpress", "doesn't look like");
    }

    #[tokio::test]
    async fn a_page_of_a_site_names_the_address_wordpress_is_at() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let link = format!("<{base}/blog/wp-json/>; rel=\"https://api.w.org/\"");
        let app = axum::Router::new().route(
            "/blog/shop",
            axum::routing::get(move || async move { ([("link", link)], "shop") }),
        );
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let (_h, core) = core(&base).await;
        let c = run(&core, at(&format!("{base}/blog/shop"))).await;
        let host = base.trim_start_matches("http://");
        stops_at(&c, "wordpress", &format!("WordPress is at {host}/blog."));
        let act = &step(&c, "wordpress").fix.as_ref().unwrap().acts[0];
        assert_eq!(act.value, Some(format!("{base}/blog")));
    }

    #[tokio::test]
    async fn the_plugin_its_switch_and_its_sign_in_page() {
        let site = healthy().await;
        let (_h, core) = core(&site.url).await;
        // None.
        site.state().namespaces.clear();
        let c = run(&core, at(&site.url)).await;
        stops_at(&c, "plugin", "No WP Sites HQ plugin found.");
        assert_eq!(c.found.way, Some(Way::InstallPlugin));

        // Issues 25 and 37: there, but switched off. Where the switch is, per plugin.
        site.state().mcp_off = true;
        site.state().mcp_listed = false;
        for (ns, words) in [
            (vec!["classic-monks/v1"], "Classic Monks > AI > MCP Server"),
            (vec!["wp-sites-hq/v1"], "Settings > WP Sites HQ"),
            (vec!["monks-central/v1"], "Settings > WP Sites HQ"),
        ] {
            site.state().namespaces = ns;
            let c = run(&core, at(&site.url)).await;
            stops_at(&c, "switch", "its connection is off");
            assert_eq!(c.found.way, Some(Way::SwitchOn));
            let steps = &step(&c, "switch").fix.as_ref().unwrap().steps;
            assert!(steps[0].contains(words), "{steps:?}");
        }

        // Issue 25: the host blocks /.well-known/ and the plugin has no other way.
        site.state().mcp_off = false;
        site.state().mcp_listed = true;
        site.state().host_blocks_dots = true;
        let c = run(&core, at(&site.url)).await;
        says(
            &c,
            "page",
            Level::Problem,
            "The sign-in address is blocked.",
        );
        // The endpoint itself still takes a message, so that is told too.
        says(&c, "posting", Level::Ok, "");
        site.state().rest_discovery = true;
        let c = run(&core, at(&site.url)).await;
        says(&c, "page", Level::Ok, "");
        site.state().host_blocks_dots = false;

        // Issue 46: 8G Firewall refuses the sign-in address for what is in it.
        site.state().firewall_on = vec!["oauth/authorize?"];
        let c = run(&core, at(&site.url)).await;
        says(
            &c,
            "page",
            Level::Problem,
            "The sign-in address is blocked (403).",
        );
        assert!(c.found.firewall && c.found.way.is_none());
        site.state().firewall_on.clear();

        // POST is refused, everything else answers.
        site.state().no_posts = true;
        let c = run(&core, at(&site.url)).await;
        says(&c, "page", Level::Ok, "");
        stops_at(&c, "posting", "The host blocks this kind of request (403).");
        let message = step(&c, "posting").fix.as_ref().unwrap().message.clone();
        assert!(
            message
                .unwrap()
                .contains("allow POST requests to 127.0.0.1")
        );
        site.state().no_posts = false;
        site.state().mcp_says = Some((500, "boom".into()));
        let c = run(&core, at(&site.url)).await;
        says(&c, "posting", Level::Problem, "answered 500");
        site.state().mcp_says = None;

        // Issue 26: an old connector, which can lose the sign-in in an object cache.
        site.state().new_connector = false;
        site.state().rest_discovery = false;
        let c = run(&core, at(&site.url)).await;
        says(&c, "page", Level::Note, "older version");
        // Issue 23: Novamira answers in its place.
        site.state().novamira = true;
        let c = run(&core, at(&site.url)).await;
        says(
            &c,
            "page",
            Level::Problem,
            "Another plugin (Novamira) answers",
        );
    }

    #[tokio::test]
    async fn basic_mode_ends_with_its_own_step() {
        let site = TestSite::start().await;
        site.state().app_passwords = Some(true);
        let (_h, core) = core(&site.url).await;
        let ask = || Ask {
            basic: true,
            ..at(&site.url)
        };
        let c = run(&core, ask()).await;
        assert_eq!(c.said, "Everything a connection needs works.", "{c:#?}");
        assert_eq!(c.steps.last().unwrap().id, "passwords");
        assert_eq!(c.found.way, Some(Way::Basic));
        assert!(
            site.state()
                .requests
                .iter()
                .all(|(m, _, own)| m != "POST" && !own)
        );

        site.state().app_passwords = Some(false);
        stops_at(&run(&core, ask()).await, "passwords", "switched off");
        site.state().app_passwords = None;
        site.state().firewall_on = vec!["/users/me"];
        stops_at(&run(&core, ask()).await, "passwords", "(403)");
        site.state().firewall_on.clear();

        // Connected, and the plugin was added since (plugin issue 22).
        let pw = site.state().app_password.clone();
        let s = core.add_site_basic(&site.url, "admin", &pw).await.unwrap();
        let c = run(&core, at(&site.url)).await;
        assert_eq!(
            (c.site_id, c.said.as_str()),
            (Some(s.id), "The connection works.")
        );
        site.state().namespaces = vec!["wp-sites-hq/v1"];
        let c = run(&core, at(&site.url)).await;
        says(&c, "plugin", Level::Note, "Basic mode doesn't use it");
        assert_eq!(
            step(&c, "plugin").fix.as_ref().unwrap().acts[0].does,
            Do::ConnectPlugin
        );

        // A header that is taken out and a password that is wrong don't look alike.
        site.state().strip_authorization = true;
        let c = run(&core, at(&site.url)).await;
        says(&c, "sign_in", Level::Problem, "removes the sign-in header");
        site.state().strip_authorization = false;
        site.state().app_password = "changed".into();
        let c = run(&core, at(&site.url)).await;
        says(&c, "sign_in", Level::Problem, "no longer accepts");
        assert!(!core.check_report(c.id).unwrap().contains("admin"));
    }

    /// Accepts connections and never says a word.
    async fn silent() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let mut kept = Vec::new();
            while let Ok((conn, _)) = listener.accept().await {
                kept.push(conn);
            }
        });
        url
    }

    #[tokio::test]
    async fn time_limits_hold_and_stop_works_at_any_moment() {
        let site = healthy().await;
        let (_h, core) = core(&site.url).await;
        let mute = silent().await;
        let c = run_within(&core, at(&mute), FAST).await;
        stops_at(&c, "home", "took too long");
        says(&c, "secure", Level::Skipped, "");
        // The whole check's own limit.
        let all = Duration::from_millis(700);
        let started = Instant::now();
        let c = run_within(&core, at(&mute), (STEP, all)).await;
        stops_at(&c, "home", "ran out of time");
        assert!(started.elapsed() < Duration::from_secs(5));

        // Stopped while it waits.
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let id = core
            .check_start(at(&mute), move |c| {
                let _ = tx.send(c.clone());
            })
            .unwrap();
        assert!(core.check_report(id).is_err(), "not done yet");
        core.check_stop(id + 1);
        while let Some(c) = rx.recv().await {
            if c.now.is_some_and(|i| c.steps[i].id == "secure") {
                break;
            }
        }
        core.check_stop(id);
        let last = rx.recv().await.unwrap();
        assert_eq!(
            (last.state, last.said.as_str()),
            (State::Stopped, "Stopped by you.")
        );
        says(&last, "name", Level::Ok, "");
        says(&last, "home", Level::Skipped, "");
        assert!(core.check_report(id).unwrap().contains("Stopped by you."));

        // Stopped between two steps: the next one asks nothing.
        site.state().requests.clear();
        let slot = Arc::new(Mutex::new(None::<u64>));
        let (tx, rx) = tokio::sync::oneshot::channel();
        let tx = Mutex::new(Some(tx));
        let weak = Arc::downgrade(&core);
        let mine = slot.clone();
        let id = core
            .check_start(at(&site.url), move |c| {
                mine.lock().unwrap().get_or_insert(c.id);
                if c.now.is_some_and(|i| c.steps[i].id == "name") {
                    weak.upgrade().unwrap().check_stop(c.id);
                }
                if c.state != State::Running
                    && let Some(tx) = tx.lock().unwrap().take()
                {
                    let _ = tx.send(c.clone());
                }
            })
            .unwrap();
        let last = rx.await.unwrap();
        assert_eq!(Some(id), *slot.lock().unwrap());
        assert_eq!(last.state, State::Stopped);
        // Only the online check, which asks this same server.
        assert_eq!(
            site.state().requests.len(),
            1,
            "{:?}",
            site.state().requests
        );

        // A new check ends the one before it.
        let first = core.check_start(at(&mute), |_| {}).unwrap();
        let c = run(&core, Ask::default()).await;
        assert!(core.check_report(first).is_err());
        assert!(core.check_report(c.id).is_ok());
    }

    #[tokio::test]
    async fn a_stopped_check_never_loses_a_renewed_sign_in() {
        let site = healthy().await;
        let (_h, core) = core(&site.url).await;
        let s = core.add_site_oauth(&site.url, browser).await.unwrap();
        let mut t = core.tokens(s.id, Grant::Operator).unwrap();
        t.expires_at = 0;
        core.save_named(&Grant::Operator.secret(s.id), &t).unwrap();
        // Stop as soon as the token is about to be used.
        let (tx, rx) = tokio::sync::oneshot::channel();
        let tx = Mutex::new(Some(tx));
        let weak = Arc::downgrade(&core);
        core.check_start(at(&site.url), move |c| {
            if c.now.is_some_and(|i| c.steps[i].id == "header") {
                let core = weak.upgrade().unwrap();
                let id = c.id;
                tokio::spawn(async move {
                    while core.refreshes.load(std::sync::atomic::Ordering::SeqCst) == 0 {
                        tokio::task::yield_now().await;
                    }
                    core.check_stop(id);
                });
            }
            if c.state != State::Running
                && let Some(tx) = tx.lock().unwrap().take()
            {
                let _ = tx.send(());
            }
        })
        .unwrap();
        rx.await.unwrap();
        // Waits for the request left to finish.
        drop(core.work.write().await);
        assert_eq!(site.state().refreshes, 1);
        let new = core.tokens(s.id, Grant::Operator).unwrap();
        assert_ne!(new.refresh_token, t.refresh_token, "the new one was kept");
        assert!(!core.site(s.id).unwrap().sign_in_again);
    }

    /// A public name with a certificate, answered by a server here.
    async fn tls_site(
        name: &str,
        cert_for: &str,
        ends: i32,
        reply: &'static str,
    ) -> (String, reqwest::Client) {
        use tokio_rustls::rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
        let mut p = rcgen::CertificateParams::new(vec![cert_for.to_string()]).unwrap();
        p.not_after = rcgen::date_time_ymd(ends, 12, 3);
        let key = rcgen::KeyPair::generate().unwrap();
        let cert = p.self_signed(&key).unwrap();
        let der = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der()));
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let config = tokio_rustls::rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![cert.der().clone()], der)
            .unwrap();
        let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                if let Ok(mut tls) = acceptor.accept(tcp).await {
                    let mut buf = [0u8; 4096];
                    let _ = tls.read(&mut buf).await;
                    let _ = tls.write_all(reply.as_bytes()).await;
                    let _ = tls.shutdown().await;
                }
            }
        });
        let root = reqwest::Certificate::from_der(cert.der()).unwrap();
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .tls_certs_only([root])
            .resolve(name, addr)
            .build()
            .unwrap();
        (format!("https://{name}:{}", addr.port()), http)
    }

    async fn check_with(http: &reqwest::Client, url: &str, online: &str) -> Check {
        let (_keep, stop) = watch::channel(false);
        let steps = steps_for(true, false, false);
        let mut run = Run::new(1, steps, &|_| {}, stop, (STEP, ALL));
        let mut with = With {
            http: http.clone(),
            limits: Limits::once(net::Folders::default()),
            online: vec![online.into()],
            site: None,
        };
        let _ = with.check(&mut run, &at(url)).await;
        run.finish();
        run.check
    }

    #[tokio::test]
    async fn certificates_and_private_redirects_of_a_public_site() {
        let here = healthy().await;
        let name = "bakery.wpshq";
        const FINE: &str = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nhi";
        let (url, http) = tls_site(name, name, 2020, FINE).await;
        let c = check_with(&http, &url, &here.url).await;
        says(
            &c,
            "secure",
            Level::Problem,
            "The certificate ended on 3 December 2020.",
        );
        says(&c, "home", Level::Skipped, "");

        let (url, http) = tls_site(name, "other.wpshq", 2050, FINE).await;
        let c = check_with(&http, &url, &here.url).await;
        says(&c, "secure", Level::Problem, "for a different address");

        // Trusted by nobody.
        let (url, _) = tls_site(name, name, 2050, FINE).await;
        let port: u16 = url.rsplit(':').next().unwrap().parse().unwrap();
        let strict = reqwest::Client::builder()
            .resolve(name, ([127, 0, 0, 1], port).into())
            .build()
            .unwrap();
        let c = check_with(&strict, &url, &here.url).await;
        says(
            &c,
            "secure",
            Level::Problem,
            "isn't trusted by your computer",
        );

        let (url, http) = tls_site(name, name, 2050, FINE).await;
        let c = check_with(&http, &url, &here.url).await;
        says(&c, "secure", Level::Ok, "valid");
        says(&c, "wordpress", Level::Problem, "doesn't look like");

        for (to, words) in [
            ("https://192.168.1.1/admin", "private network"),
            ("https://router.lan/", "private network"),
            ("https://localhost/", "private network"),
            ("http://bakery.wpshq/", "plain http"),
        ] {
            let reply = format!(
                "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let (url, http) = tls_site(name, name, 2050, reply.leak()).await;
            let c = check_with(&http, &url, &here.url).await;
            says(&c, "redirect", Level::Problem, words);
            assert!(step(&c, "redirect").fix.as_ref().unwrap().acts.is_empty());
        }
    }

    #[tokio::test]
    async fn the_report_never_holds_what_a_site_or_person_keeps_secret() {
        let site = healthy().await;
        let (home, core) = core(&site.url).await;
        let secrets = [
            "hunter2pass",
            "cmat_planted",
            "Sam Baker",
            "stagingsam",
            "let me in 99",
            "wordpress_logged_in",
            "abcd efgh",
        ];
        site.state().title = "Sam Baker cmat_planted password=hunter2pass".into();
        site.state().folder_password = Some(("stagingsam".into(), "let me in 99".into()));
        let ask = |url: String| Ask {
            url: Some(url),
            folder: Some(AppPassword {
                username: "stagingsam".into(),
                password: "let me in 99".into(),
            }),
            ..Ask::default()
        };
        let clean = |c: &Check| {
            let text = core.check_report(c.id).unwrap();
            for secret in secrets {
                assert!(!text.contains(secret), "{secret} in:\n{text}");
            }
            assert!(!text.contains(home.path().to_str().unwrap()) || !text.contains("/home/"));
            assert!(text.contains("App          ") && text.contains("Result       "));
            text
        };
        let text = clean(
            &run(
                &core,
                ask(format!("{}/?token=hunter2pass#cmat_planted", site.url)),
            )
            .await,
        );
        assert!(
            text.contains(&format!("Address      {}\n", site.url)),
            "{text}"
        );
        assert!(
            text.contains("ok       Plugin                 WP Sites HQ plugin."),
            "{text}"
        );

        // Every place a site can put words of its own: errors, versions, redirects.
        site.state().mcp_says = Some((
            200,
            json!({ "error": { "message": "cmat_planted Cookie: wordpress_logged_in=hunter2pass" } }).to_string(),
        ));
        clean(&run(&core, ask(site.url.clone())).await);
        site.state().mcp_says = None;
        let s = core
            .add_site_oauth_folder(&site.url, ask(String::new()).folder, |u: &str| {
                let u = u.to_string();
                tokio::spawn(async move {
                    let http = reqwest::Client::new();
                    http.get(u)
                        .basic_auth("stagingsam", Some("let me in 99"))
                        .send()
                        .await
                });
                Ok(())
            })
            .await
            .unwrap();
        let known = || Ask {
            site_id: Some(s.id),
            ..Ask::default()
        };
        let c = run(&core, known()).await;
        assert_eq!(c.said, "The connection works.", "{c:#?}");
        clean(&c);
        site.state().mcp_says = Some((
            200,
            json!({ "error": { "message": "Sam Baker cmat_planted hunter2pass" } }).to_string(),
        ));
        let c = run(&core, known()).await;
        says(&c, "sign_in", Level::Problem, "with an error");
        clean(&c);
    }

    #[test]
    fn redaction_finds_secrets_wherever_they_are() {
        let secrets = vec!["admin".to_string(), "pa ss/w".to_string()];
        let home = Path::new("/srv/people/sam");
        let r = |l: &str| redact(l, &secrets, "admin.example.com", Some(home));
        for (line, keeps, never) in [
            (
                "https://sam:pw1@admin.example.com/a?token=t1#f1",
                "https://admin.example.com/a",
                "sam pw1 t1 f1",
            ),
            (
                "see https://x.test/cb?code=c1&state=s1 now",
                "https://x.test/cb",
                "c1 s1",
            ),
            ("sent to //sam:pw1@x.test", "sent to", "sam pw1"),
            ("https://x.test/%40sam%40y", "", ""),
            ("user%40x.test said no", "said no", "user%40"),
            ("write to sam@x.test today", "today", "sam x.test"),
            (
                "Authorization: Bearer abc.def",
                "Authorization:",
                "Bearer abc",
            ),
            ("got Bearer abc then", "then", "abc"),
            ("got Basic c2Ft then", "then", "c2Ft"),
            (
                "Set-Cookie: wordpress_logged_in_1=sam|17; path=/",
                "Set-Cookie:",
                "sam wordpress",
            ),
            (
                "X-CM-Authorization: Basic c2Ft",
                "X-CM-Authorization:",
                "c2Ft",
            ),
            ("{\"password\":\"let me in\",\"b\":1}", "", "let me in"),
            ("password = let me in", "", "let me in"),
            ("PHPSESSID=1a2b", "", "1a2b"),
            ("token cmat_x and cmrt_y", "token", "cmat_ cmrt_"),
            (
                "jwt eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.abc",
                "jwt",
                "eyJ",
            ),
            ("id 9f86d081884c7d659a2feaa0c55ad015", "id", "9f86d"),
            (
                "/reset/9f86d081884c7d659a2feaa0c55ad015/x",
                "/reset/",
                "9f86d",
            ),
            ("use abcd efgh ijkl mnop qrst uvwx now", "now", "abcd uvwx"),
            ("for admin, pa ss/w here", "here", "admin pa ss/w"),
            ("on admin.example.com", "admin.example.com", ""),
            ("/srv/people/sam/data", "~/data", "sam"),
            ("/home/sam/x and /Users/sam/x", "~/x and ~/x", "sam"),
            ("C:\\Users\\sam\\AppData", "~\\AppData", "sam"),
            (
                "a\r\nb\u{202e}c\u{200b}d\te",
                "a  b c d e",
                "\r \n \u{202e}",
            ),
        ] {
            let got = r(line);
            assert!(got.contains(keeps), "{line} -> {got}");
            // Two entries are words that would be blank here.
            for word in never.split_whitespace() {
                assert!(!got.contains(word), "{line} -> {got} still has {word}");
            }
        }
        assert_eq!(r("a\nb"), "a b", "one line stays one line");
        assert!(r(&"word ".repeat(1000)).len() < 500);
    }

    #[test]
    fn words_and_versions() {
        assert_eq!(long_day(1_796_169_600), "2 December 2026");
        for bad in ["", "v7", "7.1 <b>", "7.1.2.3.4.5.6.7.8.9.10.11", "secret"] {
            assert_eq!(version(Some(bad)), None, "{bad}");
        }
        assert_eq!(version(Some("7.1-beta2")).as_deref(), Some("7.1-beta2"));
        assert_eq!(
            switch_steps(oauth::HQ_OFF),
            [
                "In WordPress, open Settings > WP Sites HQ, turn on Allow WP Sites HQ to connect, then try again."
            ]
        );
        assert_eq!(switch_steps(oauth::CM_OFF).len(), 2);
    }
}
