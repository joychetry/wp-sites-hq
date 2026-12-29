// SPDX-License-Identifier: GPL-3.0-or-later
use super::compare::{compare, moving};
use super::*;

/// Pages of a made-up bakery, drawn by Chromium.
fn file(name: &str) -> Vec<u8> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pictures");
    std::fs::read(dir.join(format!("{name}.png"))).unwrap()
}

fn page(name: &str) -> Picture {
    Picture::read(&file(name)).unwrap()
}

#[test]
fn each_kind_of_change_gets_its_word() {
    let before = &page("page");
    let still = &moving(before, before);
    let slides = &moving(before, &page("slider"));
    let one = |(name, moves, word): (&str, &Vec<u8>, Looks)| {
        let d = compare(before, &page(name), moves).unwrap();
        let got = Looks::of(d.percent);
        let ok = if got == word {
            ""
        } else {
            "  <-- not as expected"
        };
        let (n, first) = (d.areas.len(), d.areas.first());
        format!(
            "{name}: {:.2}% {got:?}, {n} areas, {first:?}{ok}\n",
            d.percent
        )
    };
    let cases = [
        ("page", still, Looks::Same),
        ("slider", slides, Looks::Same),
        ("slider", still, Looks::Different),
        ("edited", still, Looks::Small),
        ("longer", still, Looks::Small),
        ("no-menu", still, Looks::Different),
        ("cards", still, Looks::Different),
        ("colours", still, Looks::Different),
        ("no-styles", still, Looks::Different),
    ];
    let all: String = std::thread::scope(|s| {
        let runs = cases.map(|c| s.spawn(move || one(c)));
        runs.map(|r| r.join().unwrap()).concat()
    });
    println!("{all}");
    assert!(!all.contains("<--"), "{all}");
}

#[test]
fn a_file_that_is_no_picture_of_a_page_is_told_from_one() {
    assert_eq!(Picture::read(&file("white")).err(), Some(Bad::OneColour));
    assert_eq!(Picture::read(b"<html>").err(), Some(Bad::Unreadable));
    let whole = file("page");
    assert_eq!(
        Picture::read(&whole[..whole.len() / 2]).err(),
        Some(Bad::Unreadable)
    );
    assert_eq!(Picture::read(&page("page").small()).err(), Some(Bad::Size));
    // A size nobody has the memory for is refused by what the file says, before it is unpacked.
    let mut huge = Vec::new();
    let e = png::Encoder::new(&mut huge, 200_000, 200_000);
    drop(e.write_header().unwrap());
    assert!(Picture::read(&huge).is_err());
}

#[test]
fn a_page_that_mostly_moves_by_itself_isnt_compared() {
    let (a, b) = (page("page"), page("no-styles"));
    assert_eq!(compare(&a, &a, &moving(&a, &b)), None);
}

#[test]
fn only_the_sites_own_web_addresses_go_to_a_browser() {
    let ok = |site: &str, path: &str| address(site, path, |_| false).map(|u| u.to_string());
    let a = ok("https://bakery.test/de", "/shop/?size=2").unwrap();
    assert!(
        a.starts_with("https://bakery.test/de/shop/?size=2&wpshq="),
        "{a}"
    );
    assert_ne!(
        a,
        ok("https://bakery.test/de", "/shop/?size=2").unwrap(),
        "new each time"
    );
    for near in [
        "http://127.0.0.1:8080",
        "http://[::1]",
        "http://192.168.1.4",
        "http://a.test",
    ] {
        assert!(ok(near, "/").is_ok(), "{near}");
    }
    for (site, path) in [
        ("http://bakery.example.com", "/"),
        ("http://203.0.113.9", "/"),
        ("http://[2001:db8::9]", "/"),
        ("https://user:secret@bakery.test", "/"),
        ("https://user@bakery.test", "/"),
        ("file:///etc", "/passwd"),
        ("--headless", "/"),
        // What is after the host can't make it another one.
        ("https://bakery.test", "@evil.test/"),
        ("https://bakery.test", ".evil.test/"),
        ("https://bakery.test", ":99/"),
    ] {
        assert!(ok(site, path).is_err(), "{site}{path}");
    }
    let why = address("https://bakery.test", "/", |_| true).unwrap_err();
    assert_eq!(why, "No pictures: this site is behind a folder password.");
}

#[test]
fn a_page_that_used_up_its_time_wasnt_finished() {
    let after = |s| browser::unfinished("9 bytes written to file", Duration::from_secs(s));
    assert!(!after(24));
    assert!(after(25), "a file of the page never came");
    assert!(browser::unfinished("Page load timed out.", Duration::ZERO));
}

/// Pages for a real browser: `/` with a block at a known place, `/pushy` that tries to get out of the browser,
/// `/away` that goes to a mail program, `/slow` with a picture that never comes.
fn pages() -> String {
    use std::io::{BufRead, BufReader, Write};
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", server.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in server.incoming().flatten() {
            std::thread::spawn(move || {
                let mut asked = String::new();
                let _ = BufReader::new(&stream).read_line(&mut asked);
                let path = asked.split([' ', '?']).nth(1).unwrap_or_default();
                let more = match path {
                    "/" => "",
                    "/pushy" => {
                        "<script>const a = document.createElement('a'); a.download = 'wpshq-pushy-page.txt';
                         a.href = URL.createObjectURL(new Blob(['x'])); a.click()</script>
                         <iframe src='mailto:nobody@example.com' style='display:none'></iframe>"
                    }
                    "/away" => "<script>location.href = 'mailto:nobody@example.com'</script>",
                    "/slow" => "<img src=/never>",
                    "/never" => {
                        std::thread::sleep(Duration::from_secs(60));
                        return;
                    }
                    _ => {
                        let _ = (&stream).write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                        return;
                    }
                };
                let page = format!(
                    "<!doctype html><title>x</title><body style='margin:0;background:#fff'>
                     <div style='position:absolute;left:400px;top:300px;width:240px;height:160px;background:#c02060'></div>{more}"
                );
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    page.len()
                );
                let _ = (&stream).write_all((head + &page).as_bytes());
            });
        }
    });
    url
}

/// The command lines of the programs that work in one of our profiles.
fn still_running(work: &Path) -> Vec<String> {
    let mut list = if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap();
        let mut c = std::process::Command::new(format!(
            r"{root}\System32\WindowsPowerShell\v1.0\powershell.exe"
        ));
        c.args([
            "-NoProfile",
            "-Command",
            "Get-CimInstance Win32_Process | ForEach-Object { $_.CommandLine }",
        ]);
        c
    } else {
        let mut c = std::process::Command::new("ps");
        c.args(["-axww", "-o", "args="]);
        c
    };
    let out = list.output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let ours = work.display().to_string();
    let all = String::from_utf8_lossy(&out.stdout).into_owned();
    all.lines()
        .filter(|l| l.contains(&ours))
        .map(String::from)
        .collect()
}

/// The command for this one is in CONTRIBUTING.md.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts the browser of this computer"]
async fn a_real_browser_takes_a_picture() {
    let started = Instant::now();
    let browser = browser::find()
        .expect("no browser on this computer: this test needs Chrome, Edge, Chromium or Brave");
    println!(
        "{} {} at {}, found in {:?}",
        browser.name,
        browser.version,
        browser.path.display(),
        started.elapsed()
    );
    assert!(!browser.version.is_empty(), "its version isn't known");
    let w = crate::safe_update::tests::World::new(1).await;
    let core = &w.core;
    let url = pages();
    core.db(|c| c.execute("UPDATE sites SET url = ?1", [&url]))
        .unwrap();
    let site = core.site(w.id()).unwrap();
    let work = work(&core.home);
    let never = Arc::new(AtomicBool::new(false));
    let shot = async |path: &str, limit: u64| {
        core.pictures.limits.lock().unwrap().0 = Duration::from_secs(limit);
        let started = Instant::now();
        let until = started + Duration::from_secs(300);
        let got = core.picture_of(&site, path, &browser, until, &never).await;
        let took = started.elapsed();
        println!(
            "{path}: {took:?}, {:?}",
            got.as_ref().map(|p| p.as_ref().map(|_| "a picture"))
        );
        assert_eq!(
            std::fs::read_dir(&work).unwrap().count(),
            0,
            "a profile is left"
        );
        assert_eq!(still_running(&work), [""; 0], "a program is left");
        (got, took)
    };
    let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 16);
    let downloads = dirs::download_dir().map(|d| d.join("wpshq-pushy-page.txt"));
    assert!(
        downloads.as_ref().is_none_or(|f| !f.exists()),
        "{downloads:?} is there already"
    );
    for path in ["/", "/pushy"] {
        // The size is checked where a picture is read.
        let picture = shot(path, 45).await.0.unwrap().unwrap();
        for (x, y) in [(404, 304), (636, 304), (520, 380), (404, 456), (636, 456)] {
            assert!(
                near(picture.at(x, y), [0xc0, 0x20, 0x60]),
                "{path} {x},{y}: {:?}",
                picture.at(x, y)
            );
        }
        for (x, y) in [(396, 380), (644, 380), (520, 296), (520, 464)] {
            assert!(
                near(picture.at(x, y), [255; 3]),
                "{path} {x},{y}: {:?}",
                picture.at(x, y)
            );
        }
    }
    assert!(
        downloads.as_ref().is_none_or(|f| !f.exists()),
        "the page saved {downloads:?}"
    );
    let (away, _) = shot("/away", 45).await;
    assert_eq!(
        away.err().unwrap(),
        "the page went on to an address that isn't a web page"
    );
    let (late, _) = shot("/slow", 45).await;
    assert_eq!(
        late.err().unwrap(),
        "the page hadn't finished loading after 25 seconds"
    );
    let (stopped, took) = shot("/slow", 3).await;
    assert_eq!(
        stopped.err().unwrap(),
        "the page took longer than 3 seconds"
    );
    assert!(took < Duration::from_secs(8), "{took:?}");
}

/// A script in place of a browser.
#[cfg(unix)]
mod fake {
    use super::*;
    use crate::fleet::Action;
    use crate::safe_update::tests::World;
    use std::os::unix::fs::PermissionsExt;

    const WOO: &str = "woocommerce/woocommerce.php";

    struct Fake {
        dir: tempfile::TempDir,
    }

    impl Fake {
        /// Does what the file `does` says; `shot-N` or else `shot` is the picture it hands over.
        /// Each start is a line in `asked`, with its surroundings in `env`.
        fn new(core: &Core) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let me = dir.path().display();
            let script = format!(
                r#"#!/bin/sh
D='{me}'
for a in "$@"; do case "$a" in --screenshot=*) OUT="${{a#--screenshot=}}";; esac; done
echo "$@" >> "$D/asked"; env > "$D/env"
echo in >> "$D/moves"
N=$(wc -l < "$D/asked" | tr -d ' ')
does=$(cat "$D/does-$N" 2>/dev/null || cat "$D/does" 2>/dev/null)
case "$does" in
  hang) sleep 300 & echo $! > "$D/child"; echo $$ > "$D/me"; wait;;
  crash) kill -9 $$;;
  nothing) echo "net::ERR_FAILED" >&2;;
  late) yes "<p>a long page" | head -c 3000000; cp "$D/shot" "$OUT"; echo "Page load timed out." >&2;;
  left) cp "$D/shot" "$OUT"; echo '<body class="neterror"><div id="main-frame-error">';;
  tells) cp "$D/shot" "$OUT"; echo '<p>class="neterror" &lt;div id="main-frame-error"&gt;';;
  rubbish) echo "not a picture" > "$OUT";;
  link) ln -s "$D/shot" "$OUT";;
  chatty) yes "<p>a long page" | head -c 3000000; yes "a long complaint about nothing" | head -c 3000000 >&2; cp "$D/shot" "$OUT";;
  slow) sleep 0.3; cp "$D/shot" "$OUT";;
  *) if [ -f "$D/shot-$N" ]; then cp "$D/shot-$N" "$OUT"; else cp "$D/shot" "$OUT"; fi;;
esac
echo out >> "$D/moves"
"#
            );
            let f = Fake { dir };
            f.put("browser", script.as_bytes());
            let path = f.dir.path().join("browser");
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            f.put("shot", &file("page"));
            *core.pictures.browser.lock().unwrap() = Some(Browser {
                path,
                name: "Chromium".into(),
                version: "159".into(),
                snap: false,
            });
            f
        }

        fn put(&self, name: &str, bytes: &[u8]) {
            std::fs::write(self.dir.path().join(name), bytes).unwrap();
        }

        fn read(&self, name: &str) -> String {
            std::fs::read_to_string(self.dir.path().join(name)).unwrap_or_default()
        }

        /// Its own number, or that of the program it started, runs no more.
        fn gone(&self, name: &str) -> bool {
            let pid: i32 = self.read(name).trim().parse().unwrap();
            let pid = rustix::process::Pid::from_raw(pid).unwrap();
            for _ in 0..200 {
                if rustix::process::test_kill_process(pid).is_err() {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            false
        }
    }

    async fn world(sites: usize) -> (World, Fake) {
        let w = World::new(sites).await;
        for (_, id) in &w.sites {
            w.core
                .db(|c| c.execute("UPDATE sites SET check_pages = '[]' WHERE id = ?1", [id]))
                .unwrap();
        }
        let f = Fake::new(&w.core);
        (w, f)
    }

    fn woo(w: &World) -> Vec<(i64, Action)> {
        let up = |s: &(_, i64)| (s.1, Action::UpdatePlugin { plugin: WOO.into() });
        w.sites.iter().map(up).collect()
    }

    fn no_profile_left(w: &World) {
        let left: Vec<_> = std::fs::read_dir(work(&w.core.home))
            .map(|d| d.flatten().collect())
            .unwrap_or_default();
        assert!(left.is_empty(), "{left:?}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_update_has_its_pages_compared() {
        let (w, f) = world(1).await;
        // Once more for the parts that move, and once after.
        f.put("shot-3", &file("no-menu"));
        let job = w.run(woo(&w)).await;
        assert_eq!(job.items[0].state, ItemState::Done, "{:?}", job.items);
        assert_eq!(
            job.looks,
            [SiteLooks {
                site_id: w.id(),
                looks: Looks::Different,
                not_compared: 0
            }]
        );
        // A page without an answer is counted, so the word isn't taken for all of them.
        w.core.picture_row(job.id, w.id(), "/shop/", "x").unwrap();
        assert_eq!(w.core.job(job.id).unwrap().looks[0].not_compared, 1);
        w.core
            .db(|c| c.execute("DELETE FROM pictures WHERE path = '/shop/'", []))
            .unwrap();
        let sites = w.core.pictures_of(job.id).unwrap();
        let [site] = &sites[..] else {
            panic!("{sites:?}")
        };
        assert_eq!(
            (site.step, site.looks),
            (Step::Done, Some(Looks::Different))
        );
        let p = &site.pages[0];
        assert_eq!(
            (&*p.path, &*p.note, p.before, p.after),
            ("/", "", true, true)
        );
        assert!(!p.areas.is_empty() && p.before_at.is_some() && p.taken_at.is_some());

        assert_eq!(w.core.picture_page(p.id).unwrap(), w.site().url);

        // The window gets a picture, and only what is one.
        for (after, small) in [(false, false), (true, true)] {
            let data = w.core.picture(p.id, after, small).unwrap();
            assert!(
                data.starts_with("data:image/png;base64,iVBORw0KGgo"),
                "{}",
                &data[..60]
            );
        }
        let dir = folder(&w.core.home).join(job.id.to_string());
        let kept = dir.join(format!("{}-after.png", p.id));
        assert_eq!(
            std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
        std::fs::write(&kept, "<script>").unwrap();
        assert_eq!(w.core.picture(p.id, true, false), None);

        // What it was started with: the page's address last, nothing of this app's surroundings.
        let asked = f.read("asked");
        assert_eq!(asked.lines().count(), 3);
        for line in asked.lines() {
            let last = line.split(' ').next_back().unwrap();
            assert!(
                last.starts_with(&format!("{}/?wpshq=", w.site().url)),
                "{line}"
            );
            assert!(!line.contains("no-sandbox") && line.contains("--disable-extensions"));
        }
        for name in f
            .read("env")
            .lines()
            .filter_map(|l| Some(l.split_once('=')?.0))
        {
            let own = [
                "PATH",
                "PWD",
                "OLDPWD",
                "SHLVL",
                "_",
                "XDG_CONFIG_HOME",
                "XDG_CACHE_HOME",
            ];
            let passed = [
                "HOME", "USER", "LOGNAME", "LANG", "LC_ALL", "LC_CTYPE", "TZ", "TMPDIR", "TEMP",
                "TMP",
            ];
            assert!(
                own.contains(&name)
                    || passed.contains(&name)
                    || name.to_lowercase().ends_with("_proxy"),
                "{name}"
            );
        }
        no_profile_left(&w);
    }

    /// Its updates are done and its versions are read again: the after picture is still to come, so nobody says "not compared".
    #[tokio::test(flavor = "multi_thread")]
    async fn between_the_last_update_and_the_after_picture_it_isnt_done() {
        let (w, _f) = world(1).await;
        let job = w.run(woo(&w)).await.id;
        let step = || w.core.pictures_of(job).unwrap()[0].step;
        assert_eq!(step(), Step::Done);
        w.core
            .db(|c| {
                c.execute("UPDATE pictures SET taken_at = NULL, changed = NULL", [])?;
                c.execute("UPDATE jobs SET finished_at = NULL", [])
            })
            .unwrap();
        assert_eq!(step(), Step::Between);
        // Nothing follows once the job is over, or when it is known why.
        w.core
            .db(|c| c.execute("UPDATE jobs SET finished_at = 1", []))
            .unwrap();
        assert_eq!(step(), Step::Done);
        w.core
            .db(|c| {
                c.execute("UPDATE jobs SET finished_at = NULL", [])?;
                c.execute("UPDATE pictures SET note = 'why'", [])
            })
            .unwrap();
        assert_eq!(step(), Step::Done);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_picture_that_says_nothing_is_never_the_same() {
        let white = file("white");
        // What the browser does each time, the word, and the note's words.
        for (n, does, looks, note) in [
            (
                "",
                "white",
                None,
                "The before picture didn't work: it has one colour only",
            ),
            (
                "-3",
                "white",
                Some(Looks::Different),
                "The page is empty now",
            ),
            ("", "late", None, "hadn't finished loading after 25 seconds"),
            (
                "",
                "left",
                None,
                "went on to an address that isn't a web page",
            ),
            ("", "nothing", None, "Chromium made no picture of the page"),
            ("", "crash", None, "Chromium made no picture of the page"),
            ("", "rubbish", None, "isn't a picture"),
            ("", "link", None, "isn't a picture"),
            (
                "-3",
                "nothing",
                None,
                "The after picture didn't work: Chromium made no picture",
            ),
            (
                "-2",
                "nothing",
                None,
                "The before picture didn't work: Chromium made no picture",
            ),
            ("", "chatty", Some(Looks::Same), ""),
            // A page about browsers, not the browser's own.
            ("", "tells", Some(Looks::Same), ""),
        ] {
            let (w, f) = world(1).await;
            match does {
                "white" => f.put(&format!("shot{n}"), &white),
                does => f.put(&format!("does{n}"), does.as_bytes()),
            }
            let job = w.run(woo(&w)).await;
            assert_eq!(
                job.items[0].state,
                ItemState::Done,
                "{does}: {:?}",
                job.items
            );
            let site = w.core.pictures_of(job.id).unwrap().remove(0);
            assert_eq!(site.looks, looks, "{does}{n}: {site:?}");
            assert!(
                site.pages[0].note.contains(note),
                "{does}{n}: {}",
                site.pages[0].note
            );
            assert_eq!(job.looks.is_empty(), looks.is_none());
            no_profile_left(&w);
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_page_that_hangs_ends_at_the_limit_with_all_it_started() {
        let (w, f) = world(1).await;
        f.put("does", b"hang");
        *w.core.pictures.limits.lock().unwrap() = (Duration::from_secs(1), STAGE);
        let job = w.run(woo(&w)).await;
        assert_eq!(job.items[0].state, ItemState::Done, "{:?}", job.items);
        let site = w.core.pictures_of(job.id).unwrap().remove(0);
        assert_eq!(
            site.pages[0].note,
            "The before picture didn't work: the page took longer than 1 seconds."
        );
        assert!(f.gone("me") && f.gone("child"));
        no_profile_left(&w);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn all_pictures_of_a_site_end_with_their_time() {
        let (w, f) = world(1).await;
        f.put("does", b"hang");
        w.core
            .db(|c| {
                c.execute(
                    "UPDATE sites SET check_pages = '[\"/shop/\", \"/cart/\"]'",
                    [],
                )
            })
            .unwrap();
        *w.core.pictures.limits.lock().unwrap() =
            (Duration::from_secs(60), Duration::from_millis(500));
        let started = Instant::now();
        let job = w.run(woo(&w)).await;
        assert_eq!(job.items[0].state, ItemState::Done);
        assert!(started.elapsed() < Duration::from_secs(10));
        let pages = w.core.pictures_of(job.id).unwrap().remove(0).pages;
        assert_eq!(pages.len(), 3);
        assert!(pages[2].note.contains("no time left"), "{pages:?}");
        assert_eq!(f.read("asked").lines().count(), 1);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn two_browsers_at_most() {
        let (w, f) = world(5).await;
        f.put("does", b"slow");
        w.run(woo(&w)).await;
        let (mut open, mut most) = (0, 0);
        for l in f.read("moves").lines() {
            open += if l == "in" { 1 } else { -1 };
            most = most.max(open);
        }
        assert_eq!((open, most), (0, 2));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_page_that_doesnt_answer_200_has_no_picture() {
        let (w, f) = world(1).await;
        w.site().state().refuses_visitors = Some(403);
        let job = w.run(woo(&w)).await;
        assert_eq!(job.items[0].state, ItemState::Done, "{:?}", job.items);
        let site = w.core.pictures_of(job.id).unwrap().remove(0);
        assert_eq!(site.looks, None);
        assert_eq!(
            site.pages[0].note,
            "The before picture didn't work: the page answered 403."
        );
        assert_eq!(f.read("asked"), "", "no browser was started");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_folder_password_is_never_on_a_command_line() {
        let (w, f) = world(1).await;
        w.core
            .limits
            .folders
            .set(&w.site().url, "staging", "s3cret-word");
        let job = w.run(woo(&w)).await;
        let site = w.core.pictures_of(job.id).unwrap().remove(0);
        assert_eq!(
            site.pages[0].note,
            "No pictures: this site is behind a folder password."
        );
        assert_eq!(f.read("asked"), "");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn after_an_update_that_was_put_back_the_page_is_looked_at_and_after_a_broken_one_it_isnt()
     {
        let (w, f) = world(1).await;
        w.site().state().update_breaks = Some(("/", 500, ""));
        let job = w.run(woo(&w)).await;
        assert_eq!(job.items[0].state, ItemState::RolledBack, "{:?}", job.items);
        assert_eq!(job.looks[0].looks, Looks::Same);

        let (w, g) = world(1).await;
        w.site().state().update_breaks = Some(("/", 500, ""));
        w.site().state().put_back_is_no_help = true;
        let job = w.run(woo(&w)).await;
        assert_eq!(job.items[0].state, ItemState::Failed);
        let site = w.core.pictures_of(job.id).unwrap().remove(0);
        assert_eq!(site.looks, None);
        assert_eq!(
            site.pages[0].note,
            "No after picture: the site didn't work after the updates."
        );
        assert_eq!(
            (
                f.read("asked").lines().count(),
                g.read("asked").lines().count()
            ),
            (3, 2)
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn without_a_browser_or_with_pictures_off_updates_run_as_before() {
        let (w, f) = world(1).await;
        let change = || {
            vec![crate::fleet::Change {
                site_id: w.id(),
                action: Action::UpdatePlugin { plugin: WOO.into() },
            }]
        };
        let job = w
            .core
            .start_job_with("T", change(), None, Some(false))
            .await
            .unwrap();
        assert_eq!(w.wait(job.id).await.items[0].state, ItemState::Done);
        assert!(w.core.pictures_of(job.id).unwrap().is_empty());
        let off = crate::business::AppSettings {
            pictures: false,
            ..Default::default()
        };
        w.core.save_app_settings(&off).unwrap();
        let job = w.run(woo(&w)).await;
        assert!(w.core.pictures_of(job.id).unwrap().is_empty());
        // A person's choice for one job wins over the setting, but not over a missing browser.
        *w.core.pictures.browser.lock().unwrap() = None;
        let job = w
            .core
            .start_job_with("T", change(), None, Some(true))
            .await
            .unwrap();
        w.wait(job.id).await;
        assert!(w.core.pictures_of(job.id).unwrap().is_empty());
        assert_eq!(f.read("asked"), "");
    }

    async fn until(what: &str, f: impl Fn() -> bool) {
        for _ in 0..1000 {
            if f() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("{what}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_cancelled_job_and_an_app_that_closes_leave_no_browser() {
        let (w, f) = world(1).await;
        f.put("does", b"hang");
        let job = w
            .core
            .start_job(
                "T",
                vec![crate::fleet::Change {
                    site_id: w.id(),
                    action: woo(&w)[0].1.clone(),
                }],
            )
            .await
            .unwrap();
        until("a browser", || !f.read("me").is_empty()).await;
        let on = w.core.pictures_of(job.id).unwrap();
        assert_eq!(on[0].step, Step::Before);
        assert_eq!(w.core.job(job.id).unwrap().items[0].message, TAKING);
        assert!(
            w.core.pictures_delete().is_err(),
            "not under a browser's hands"
        );
        // As one that waited for its window.
        w.core
            .db(|c| c.execute("UPDATE job_items SET queued_for = 1", []))
            .unwrap();
        w.core.job_cancel(job.id).unwrap();
        assert!(f.gone("me") && f.gone("child"));
        until("no pictures", || {
            w.core.pictures_of(job.id).unwrap().is_empty()
        })
        .await;
        assert!(w.called("update-plugin").is_empty());

        f.put("me", b"");
        w.core
            .start_job(
                "T",
                vec![crate::fleet::Change {
                    site_id: w.id(),
                    action: woo(&w)[0].1.clone(),
                }],
            )
            .await
            .unwrap();
        until("a browser", || !f.read("me").is_empty()).await;
        w.core.end_pictures();
        assert!(f.gone("me") && f.gone("child"));
        no_profile_left(&w);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn what_a_crash_left_is_cleared_and_nothing_outside_our_folder() {
        let (w, f) = world(1).await;
        let theirs = f.dir.path().join("theirs");
        std::fs::create_dir(&theirs).unwrap();
        std::fs::write(theirs.join("photo.png"), "mine").unwrap();
        let own = work(&w.core.home).join("0123");
        std::fs::create_dir_all(&own).unwrap();
        std::os::unix::fs::symlink(&theirs, own.join("link")).unwrap();
        // A browser of ours that outlived the app, and one of somebody else.
        let start = |dir: &Path| {
            use std::os::unix::process::CommandExt;
            let mut c = std::process::Command::new("/bin/sh");
            c.args([
                "-c",
                "sleep 300; :",
                &format!("--user-data-dir={}", dir.display()),
            ]);
            c.process_group(0).spawn().unwrap()
        };
        let (mut ours, mut other) = (start(&own), start(&theirs));
        w.core.pictures_at_start();
        assert!(!ours.wait().unwrap().success());
        assert!(
            other.try_wait().unwrap().is_none(),
            "another program goes on"
        );
        let group = rustix::process::Pid::from_child(&other);
        rustix::process::kill_process_group(group, rustix::process::Signal::KILL).unwrap();
        other.wait().unwrap();
        assert!(!own.exists());
        assert_eq!(std::fs::read(theirs.join("photo.png")).unwrap(), b"mine");
        // A link in place of the folder itself.
        std::fs::remove_dir_all(work(&w.core.home)).ok();
        std::os::unix::fs::symlink(&theirs, work(&w.core.home)).unwrap();
        // And one among the folders of the jobs, where files nobody knows go.
        std::fs::create_dir_all(folder(&w.core.home)).unwrap();
        std::os::unix::fs::symlink(&theirs, folder(&w.core.home).join("9")).unwrap();
        w.core.pictures_at_start();
        assert!(theirs.join("photo.png").exists());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn pictures_go_after_30_days_or_when_there_is_no_room_and_the_word_stays() {
        let (w, _f) = world(1).await;
        let (a, b) = (w.run(woo(&w)).await.id, w.run(woo(&w)).await.id);
        let gone = |job| w.core.pictures_of(job).unwrap()[0].pages[0].gone.clone();
        let dir = |job: i64| folder(&w.core.home).join(job.to_string());
        let one: u64 = w.core.pictures_browser().bytes / 2;
        w.core.clear_pictures(one * 2);
        assert_eq!((gone(a), gone(b)), ("".into(), "".into()));
        w.core.clear_pictures(one * 3 / 2);
        assert_eq!((gone(a), gone(b)), ("room".into(), "".into()));
        assert!(!dir(a).exists() && dir(b).exists());
        w.core
            .db(|c| c.execute("UPDATE pictures SET taken_at = taken_at - 31 * 86400", []))
            .unwrap();
        w.core.clear_old_pictures();
        assert_eq!(gone(b), "age");
        assert!(!dir(b).exists());
        assert_eq!(w.core.job(b).unwrap().looks[0].looks, Looks::Same);
        let c = w.run(woo(&w)).await.id;
        assert_eq!(w.core.pictures_delete().unwrap().bytes, 0);
        assert_eq!((gone(c), dir(c).exists()), ("person".into(), false));
        // They go with their site.
        let d = w.run(woo(&w)).await.id;
        w.core.db(|c| c.execute("DELETE FROM sites", [])).unwrap();
        w.core.clear_old_pictures();
        assert!(!dir(d).exists());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_job_that_ran_by_itself_says_so_when_a_site_looks_different() {
        let (w, f) = world(2).await;
        f.put("shot", &file("page"));
        let job = w.run(woo(&w)).await.id;
        let alerts = || -> Vec<_> {
            w.core.evaluate_alerts();
            let all = w.core.alerts(false).unwrap();
            all.into_iter()
                .filter(|a| a.kind == "looks")
                .map(|a| (a.title, a.body, a.site_id, a.job))
                .collect()
        };
        w.core
            .db(|c| c.execute("UPDATE pictures SET changed = 50", []))
            .unwrap();
        assert_eq!(alerts(), [], "a person watched it");
        w.core
            .db(|c| c.execute("UPDATE job_items SET queued_for = 1", []))
            .unwrap();
        assert_eq!(
            alerts(),
            [(
                "2 sites look different after their updates".into(),
                "Site 1, Site 2. Compare the pictures from before and after. Nothing was put back because of them.".into(),
                None,
                Some(job)
            )]
        );
        w.core.pictures_seen(job, w.id()).unwrap();
        assert_eq!(alerts()[0].0, "Site 2 looks different after its updates");
        w.core
            .db(|c| c.execute("UPDATE pictures SET changed = 9", []))
            .unwrap();
        assert_eq!(alerts(), []);
    }

    #[test]
    fn a_browser_is_only_taken_from_a_real_place() {
        use browser::choose;
        let dir = tempfile::tempdir().unwrap();
        let put = |name: &str, mode: u32, body: &str| {
            let p = dir.path().join(name);
            std::fs::write(&p, body).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
            p
        };
        let good = put(
            "good",
            0o755,
            "#!/bin/sh\necho 'Chromium 159.0.7842.3 built on Debian'\n",
        );
        let plain = put("plain", 0o644, "x");
        let snap = put(
            "snap",
            0o755,
            "#!/bin/sh\n# exec /snap/bin/chromium\necho Chromium 1.2\n",
        );
        // The start script of a browser that isn't there any more.
        let left = put("left", 0o755, "#!/bin/sh\nexec /opt/gone/browser \"$@\"\n");
        let none = dir.path().join("none");
        let mut places = vec![
            ("A", none),
            ("B", plain),
            ("L", left.clone()),
            ("D", good.clone()),
        ];
        // Only Linux has browsers from Snap, and one that isn't comes before them.
        if cfg!(target_os = "linux") {
            places.insert(3, ("C", snap.clone()));
        }
        let got = choose(places).unwrap();
        assert_eq!(
            (&*got.name, &*got.version, got.path, got.snap),
            ("D", "159", good, false)
        );
        assert_eq!(choose(vec![("L", left)]).unwrap().version, "");
        #[cfg(target_os = "linux")]
        {
            assert!(choose(vec![("C", snap)]).unwrap().snap);
            let found = browser::in_path(std::ffi::OsStr::new(":.:bin:/usr/bin"));
            assert!(found.iter().all(|(_, p)| p.is_absolute()));
            assert!(
                found
                    .iter()
                    .any(|(_, p)| p == Path::new("/usr/bin/chromium"))
            );
        }
    }
}
