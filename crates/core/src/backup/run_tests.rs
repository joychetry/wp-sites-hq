// SPDX-License-Identifier: GPL-3.0-or-later
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::fake::{self, NOW, Trick};
use super::keys::Kind;
use super::notes::Level;
use super::store::{List, SiteStore};
use super::*;
use crate::testsite::TestSite;
use crate::{CredentialStore, Options};

pub(super) struct Setup {
    pub(super) home: tempfile::TempDir,
    pub(super) keychain: Arc<CredentialStore>,
    pub(super) site: TestSite,
    pub(super) clock: (crate::rules::Clock, Arc<Mutex<jiff::Zoned>>),
    pub(super) id: i64,
    /// Asked whether this computer is online: it isn't.
    offline: String,
    /// WordPress.org, which knows no plugin and no theme.
    directory: String,
}

/// How long a test waits for something that always comes, also on a slow computer.
pub(super) const PATIENCE: Duration = Duration::from_secs(120);

/// An address that hangs up on everybody. A closed port would do too, but Windows tries one for two seconds each time.
async fn nobody() -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/", l.local_addr().unwrap());
    tokio::spawn(async move { while l.accept().await.is_ok() {} });
    url
}

/// An address that has nothing, and says so at once. The app asks again where nobody answers: a closed port took a restore
/// and its undo two seconds each, and many more on Windows.
async fn nothing() -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, axum::Router::new()).await });
    url
}

fn browser(url: &str) -> std::io::Result<()> {
    let url = url.to_string();
    tokio::spawn(async move { reqwest::get(url).await });
    Ok(())
}

impl Setup {
    pub(super) async fn new() -> (Self, Arc<Core>) {
        let site = TestSite::start().await;
        let layout = serde_json::json!({
            "address": site.url, "users": "wp_users", "usermeta": "wp_usermeta",
            "folders": { "wordpress": "", "content": "wp-content", "config": "" },
        });
        site.state().backup = Some(fake::Site {
            layout,
            ..Default::default()
        });
        let mut s = Self {
            home: tempfile::tempdir().unwrap(),
            keychain: keyring_core::mock::Store::new().unwrap(),
            site,
            clock: crate::rules::Clock::fake("2027-03-01T10:00:00[UTC]"),
            id: 0,
            offline: nobody().await,
            directory: nothing().await,
        };
        let core = s.start().await;
        s.id = core.add_site_oauth(&s.site.url, browser).await.unwrap().id;
        (s, core)
    }

    pub(super) async fn start(&self) -> Arc<Core> {
        let opts = Options {
            keychain: Ok(self.keychain.clone()),
            clock: self.clock.0.clone(),
            feeds: crate::security::Feeds {
                online: vec![self.offline.clone()],
                wordpress_org: self.directory.clone(),
                ..Default::default()
            },
            ..Default::default()
        };
        // The thread of a run that just ended can hold the app before this one a moment longer.
        let since = Instant::now();
        loop {
            match Core::start(self.home.path(), opts.clone()).await {
                Err(crate::CoreError::Lock(_)) if since.elapsed() < PATIENCE => {
                    tokio::time::sleep(Duration::from_millis(10)).await
                }
                r => return r.unwrap(),
            }
        }
    }

    pub(super) fn fake(&self, f: impl FnOnce(&mut fake::Site)) {
        f(self.site.state().backup.as_mut().unwrap());
    }

    pub(super) fn before(
        &self,
        f: impl FnMut(&mut fake::Site, &str, &serde_json::Value) -> Trick + Send + 'static,
    ) {
        self.fake(|s| {
            s.calls.clear();
            s.before = Some(Box::new(f));
        });
    }

    pub(super) fn later(&self, days: i64) {
        self.pass(days * 86_400);
    }

    pub(super) fn pass(&self, seconds: i64) {
        use jiff::ToSpan;
        let mut now = self.clock.1.lock().unwrap();
        *now = now.checked_add(seconds.seconds()).unwrap();
        self.fake(|f| f.now += seconds);
    }

    /// The next backup is stopped at the `n`th question for rows, and each question takes the site so many `seconds`.
    pub(super) fn stop_at(&self, core: &Arc<Core>, n: usize, seconds: i64) {
        let (c, site) = (Arc::downgrade(core), self.id);
        self.before(move |f, tool, _| {
            if tool == "backup-read-rows" {
                f.now += seconds;
                if f.count(tool) == n {
                    let core = c.upgrade().unwrap();
                    let id = {
                        let busy = core.backups.busy.lock().unwrap();
                        let mut all = busy.values();
                        all.find(|b| b.site_id == Some(site)).map(|b| b.id)
                    };
                    // Not while it is locked: the backup's own thread would panic on that, and end all tests.
                    core.stop_backup(id.unwrap());
                }
            }
            Trick::None
        });
    }

    /// How many tables each question for rows asked for from their start.
    fn begun(&self) -> Vec<usize> {
        let mut all = vec![];
        self.fake(|f| {
            for (_, args) in f.calls.iter().filter(|c| c.0 == "backup-read-rows") {
                let tables = args["tables"].as_array().unwrap().iter();
                all.push(tables.filter(|t| t["after"].is_null()).count());
            }
        });
        all
    }
}

pub(super) async fn idle(core: &Core) {
    idle_within(core, PATIENCE).await;
}

async fn idle_within(core: &Core, limit: Duration) {
    let since = Instant::now();
    loop {
        // A copy: nothing may panic while it is locked, as the backup's own thread needs it to end.
        let busy: Vec<Busy> = (core.backups.busy.lock().unwrap().values().cloned()).collect();
        if busy.is_empty() {
            return;
        }
        assert!(since.elapsed() < limit, "still busy: {busy:?}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

pub(super) async fn made(core: &Arc<Core>, site: i64) -> Backup {
    let id = core.back_up(site).unwrap();
    idle(core).await;
    core.backup_row(id).unwrap()
}

pub(super) type Contents = (
    BTreeMap<String, (Vec<u8>, i64, u32)>,
    BTreeMap<String, (String, String, u64)>,
);

pub(super) fn list_of(core: &Core, b: &Backup) -> (SiteStore, List) {
    let store = core.open_store(b).unwrap();
    let list = store.read_list(&b.list).unwrap();
    (store, list)
}

/// Every file and table as it comes out of the backup again.
pub(super) fn contents(core: &Core, b: &Backup) -> Contents {
    let (mut store, list) = list_of(core, b);
    let mut read = |kind, pieces: &[store::Piece]| {
        let all = pieces
            .iter()
            .map(|p| store.piece(&list.packs, kind, p).unwrap());
        all.collect::<Vec<_>>().concat()
    };
    let files = list
        .files
        .iter()
        .map(|f| {
            (
                f.path.clone(),
                (read(Kind::File, &f.pieces), f.mtime, f.mode),
            )
        })
        .collect();
    let tables = list.tables.iter().map(|t| {
        let sql = String::from_utf8(read(Kind::Rows, &t.pieces)).unwrap();
        (t.name.clone(), (t.structure.clone(), sql, t.rows))
    });
    (files, tables.collect())
}

pub(super) fn on_site(s: &Setup) -> Contents {
    let st = s.site.state();
    let site = st.backup.as_ref().unwrap();
    let files = site
        .files
        .iter()
        .map(|(p, f)| (p.clone(), (f.data.clone(), f.mtime, 420)));
    let tables = site.tables.iter().map(|(n, t)| {
        (
            n.clone(),
            (t.structure.clone(), t.rows.concat(), t.rows.len() as u64),
        )
    });
    (files.collect(), tables.collect())
}

fn notes_of(b: &Backup) -> Vec<(Level, &str)> {
    b.notes
        .iter()
        .map(|n| (n.level, n.title.as_str()))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_test_that_gives_up_leaves_the_others_running() {
    let (_s, core) = Setup::new().await;
    let entry = new_busy(9, None, "check", String::new(), watch::channel(false).0);
    core.backups.busy.lock().unwrap().insert(9, entry);
    let c = core.clone();
    let gave_up = tokio::spawn(async move { idle_within(&c, Duration::ZERO).await });
    assert!(gave_up.await.unwrap_err().is_panic());
    assert!(!core.backups.busy.is_poisoned());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_backup_holds_the_site_and_the_next_one_only_what_changed() {
    let (s, core) = Setup::new().await;
    let b = made(&core, s.id).await;
    assert_eq!((b.state.as_str(), b.message.as_str()), ("complete", ""));
    assert_eq!(contents(&core, &b), on_site(&s));
    assert_eq!((b.files, b.tables, b.rows), (35, 11, 470));
    assert_eq!(b.checked_at, b.ended_at);
    assert_eq!(notes_of(&b), [(Level::Info, "Caches")]);
    let (_store, list) = list_of(&core, &b);
    assert_eq!(list.folders.len(), 2, "an empty folder too");
    assert_eq!(list.database["session"][0], "SET NAMES utf8mb4");
    assert_eq!(list.tables[0].name, "wp_users", "in the site's order");
    drop(_store);

    s.fake(|f| {
        f.calls.clear();
        f.write("wp-content/uploads/new.jpg", vec![7; 100]);
        f.now += 10;
        f.files.remove("empty.txt");
    });
    s.later(1);
    let c = made(&core, s.id).await;
    assert_eq!(c.state, "complete");
    assert_eq!(contents(&core, &c), on_site(&s));
    s.fake(|f| {
        let asked: Vec<_> = f
            .calls
            .iter()
            .filter(|c| c.0 == "backup-read-files")
            .collect();
        assert_eq!(asked.len(), 1, "{asked:?}");
        assert_eq!(asked[0].1["items"].as_array().unwrap().len(), 1);
    });
    assert!(
        c.new_bytes * 5 < b.new_bytes,
        "{} of {}",
        c.new_bytes,
        b.new_bytes
    );
    // Older pieces weren't read again, and it says since when they were.
    assert_eq!(c.checked_at, b.checked_at);
    // By hand all of it is.
    core.check_backup(c.id).unwrap();
    idle(&core).await;
    assert_eq!(core.backup_row(c.id).unwrap().checked_at, c.ended_at);
    // After 30 days they are.
    s.later(31);
    let d = made(&core, s.id).await;
    assert_eq!(d.checked_at, d.ended_at);
    // Deleting the first keeps the others whole.
    core.delete_backup(b.id).unwrap();
    assert_eq!(contents(&core, &c).1, on_site(&s).1);
    core.delete_backup(c.id).unwrap();
    core.delete_backup(d.id).unwrap();
    assert!(!std::path::Path::new(&d.folder).exists());
    assert!(core.backups().unwrap().backups.is_empty());
}

/// Only backups that share a part with it say when that part was read.
#[tokio::test(flavor = "multi_thread")]
async fn a_backup_takes_no_time_from_one_it_shares_nothing_with() {
    let (s, core) = Setup::new().await;
    let a = made(&core, s.id).await;
    // Every file and table is another one.
    s.fake(|f| {
        for (path, file) in &mut f.files {
            file.data = format!("now {path}").into_bytes();
            file.ctime += 1000;
        }
        let tables = f.tables.iter_mut();
        tables.for_each(|(name, t)| t.rows = vec![format!("INSERT INTO `{name}` VALUES (1);\n")]);
    });
    s.later(1);
    let b = made(&core, s.id).await;
    assert_eq!(b.checked_at, b.ended_at, "nothing in it is old");
    s.later(1);
    core.check_backup(a.id).unwrap();
    idle(&core).await;
    let a = core.backup_row(a.id).unwrap();
    assert!(a.checked_at > b.checked_at);
    s.later(1);
    let c = made(&core, s.id).await;
    assert_eq!(c.checked_at, b.checked_at);
    // Made in the same second as the one before, it still isn't one that was read whole.
    let d = made(&core, s.id).await;
    core.check_backup(d.id).unwrap();
    idle(&core).await;
    let e = made(&core, s.id).await;
    assert!(e.checked_at < e.ended_at, "{e:?}");
    // One nobody read here, as after taking over a folder: then all of it is.
    // Nor is a time that is still to come one, from when the clock was wrong.
    for at in ["NULL", "ended_at + 9999999"] {
        core.db(|c| c.execute(&format!("UPDATE backups SET checked_at = {at}"), []))
            .unwrap();
        let f = made(&core, s.id).await;
        assert_eq!(f.checked_at, f.ended_at, "{at}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn killed_at_ten_random_points_it_equals_an_unbroken_one() {
    let (s, core) = Setup::new().await;
    core.backups.test.lock().unwrap().die_after = Some(1_000_000);
    let whole = made(&core, s.id).await;
    let steps = 1_000_000 - core.backups.test.lock().unwrap().die_after.unwrap();
    assert!(steps > 30, "{steps}");
    let want = contents(&core, &whole);
    core.delete_backup(whole.id).unwrap();
    drop(core);
    let mut seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos() as u64;
    println!("seed {seed}, {steps} steps");
    let mut core = s.start().await;
    let id = core.back_up(s.id).unwrap();
    let mut kills = 0;
    // Ten in one backup, each a few steps further.
    for _ in 0..10 {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        let after = 1 + (seed >> 33) as u32 % (steps / 11);
        core.backups.test.lock().unwrap().die_after = Some(after);
        idle(&core).await;
        let state = core.backup_row(id).unwrap().state;
        drop(core);
        core = s.start().await;
        assert_eq!(state, "running");
        kills += 1;
        core.resume_backups();
    }
    core.backups.test.lock().unwrap().die_after = None;
    idle(&core).await;
    let b = core.backup_row(id).unwrap();
    assert_eq!(b.state, "complete", "after {kills} kills: {}", b.message);
    assert_eq!(kills, 10);
    assert_eq!(contents(&core, &b), want);
    assert_eq!(core.backups().unwrap().backups.len(), 1);
}

/// Each place a kill can hit, one after another, with whatever the disk had by then.
#[tokio::test(flavor = "multi_thread")]
async fn killed_once_anywhere_it_still_equals_an_unbroken_one() {
    let (s, core) = Setup::new().await;
    let want = on_site(&s);
    drop(core);
    let mut at = 1;
    loop {
        let core = s.start().await;
        core.backups.test.lock().unwrap().die_after = Some(at);
        let id = core.back_up(s.id).unwrap();
        idle(&core).await;
        let died = core.backup_row(id).unwrap().state == "running"
            || core.backups.test.lock().unwrap().die_after == Some(0);
        drop(core);
        let core = s.start().await;
        core.resume_backups();
        idle(&core).await;
        let b = core.backup_row(id).unwrap();
        assert_eq!(b.state, "complete", "killed at {at}: {}", b.message);
        assert_eq!(contents(&core, &b), want, "killed at {at}");
        core.delete_backup(id).unwrap();
        if !died {
            break;
        }
        at += 3;
    }
    assert!(at > 30, "{at}");
}

/// Every row of the site says when it was written, so a mix of two times shows.
fn write_rows(s: &Setup, time: &str) {
    s.fake(|f| {
        for (name, t) in &mut f.tables {
            for (i, row) in t.rows.iter_mut().enumerate() {
                *row = format!("INSERT INTO `{name}` VALUES ({i},'row {i} of the {time}');\n");
            }
        }
    });
}

#[tokio::test(flavor = "multi_thread")]
async fn stopping_keeps_what_is_there_and_a_quarter_of_an_hour_later_the_tables_start_over() {
    // The tables begin 5 minutes into the run, which is stopped 10 minutes after that: the limit counts from their start.
    for (id, wait, over) in [(1, 300, false), (2, 301, true), (3, -601, true)] {
        let (s, core) = Setup::new().await;
        write_rows(&s, "morning");
        s.stop_at(&core, 3, 300);
        let b = made(&core, s.id).await;
        assert_eq!((b.id, b.state.as_str()), (1, "stopped"), "{id}");
        assert!(core.check_backup(1).is_err(), "nothing to check yet");
        let morning = on_site(&s);
        write_rows(&s, "evening");
        s.pass(wait);
        s.before(|_, _, _| Trick::None);
        let b = made(&core, s.id).await;
        assert_eq!((b.id, b.state.as_str()), (1, "complete"), "{id}");
        let (files, tables) = contents(&core, &b);
        assert_eq!(files, on_site(&s).0, "{id}");
        s.fake(|f| assert_eq!(f.count("backup-read-files"), 0, "{id}: no file twice"));
        assert_eq!(s.begun()[0] == 11, over, "{id}: {:?}", s.begun());
        if over {
            assert_eq!(tables, on_site(&s).1, "{id}: all of one time");
        } else {
            assert_eq!(
                tables["wp_users"], morning.1["wp_users"],
                "{id}: it went on"
            );
        }
    }
}

/// The limit is for what a run before left. The files of the run that goes on count, its own tables don't.
#[tokio::test(flavor = "multi_thread")]
async fn files_that_take_long_age_the_tables_before_them() {
    let (s, core) = Setup::new().await;
    s.stop_at(&core, 3, 0);
    assert_eq!(made(&core, s.id).await.state, "stopped");
    s.fake(|f| f.write("wp-content/uploads/new.jpg", vec![7; 100]));
    s.before(|f, tool, _| {
        if tool == "backup-read-files" {
            f.now += 1000;
        }
        Trick::None
    });
    assert_eq!(made(&core, s.id).await.state, "complete");
    assert_eq!(s.begun()[0], 11);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slow_database_stopped_again_and_again_still_ends_and_takes_no_more_room() {
    let (whole, core) = Setup::new().await;
    let unbroken = made(&core, whole.id).await;
    let (s, core) = Setup::new().await;
    // Each answer takes longer than the limit, and so does each stop.
    for n in [6, 2, 4, 3] {
        s.stop_at(&core, n, 1000);
        assert_eq!(made(&core, s.id).await.state, "stopped");
        assert_eq!(s.begun()[0], 11);
    }
    s.stop_at(&core, usize::MAX, 1000);
    let b = made(&core, s.id).await;
    assert_eq!((b.id, b.state.as_str()), (1, "complete"), "{}", b.message);
    assert_eq!(contents(&core, &b), on_site(&s));
    let begun = s.begun();
    assert_eq!(
        begun.iter().filter(|n| **n == 11).count(),
        1,
        "over once, then on to the end: {begun:?}"
    );
    // The notes and packs of five runs, but no row twice.
    let packs = |b: &Backup| -> u64 {
        let dir = std::path::Path::new(&b.folder).join("packs");
        let all = std::fs::read_dir(dir).unwrap();
        all.map(|e| e.unwrap().metadata().unwrap().len()).sum()
    };
    assert_eq!(packs(&b), packs(&unbroken));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_large_file_goes_on_in_the_middle_unless_it_changed() {
    let (s, core) = Setup::new().await;
    let big = "wp-content/uploads/film.mp4";
    let offsets = |s: &Setup| {
        let mut all = vec![];
        s.fake(|f| {
            for (_, args) in f.calls.iter().filter(|c| c.0 == "backup-read-files") {
                let items = args["items"].as_array().unwrap().iter();
                all.extend(
                    items
                        .filter(|i| i["path"] == big)
                        .map(|i| i["offset"].as_u64().unwrap()),
                );
            }
        });
        all
    };
    for (id, changed) in [(1, false), (2, true)] {
        let c = Arc::downgrade(&core);
        s.before(move |_, tool, args| {
            let middle = |i: &serde_json::Value| i["path"] == big && i["offset"].as_u64() > Some(0);
            if tool == "backup-read-files" && args["items"].as_array().unwrap().iter().any(middle) {
                c.upgrade().unwrap().stop_backup(id);
            }
            Trick::None
        });
        s.fake(|f| {
            f.write(big, vec![id as u8; 20_000]);
            f.now += 100;
        });
        assert_eq!(made(&core, s.id).await.state, "stopped");
        s.before(|_, _, _| Trick::None);
        if changed {
            s.fake(|f| {
                f.write(big, vec![9; 20_000]);
                f.now += 100;
            });
        }
        let b = made(&core, s.id).await;
        assert_eq!((b.id, b.state.as_str()), (id, "complete"));
        assert_eq!(offsets(&s)[0] == 0, changed, "{:?}", offsets(&s));
        assert_eq!(contents(&core, &b), on_site(&s));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn bad_answers_are_asked_for_again() {
    let (s, core) = Setup::new().await;
    let mut n = 0;
    s.before(move |_, tool, _| {
        n += 1;
        match n % 6 {
            1 => Trick::Status(500),
            2 => Trick::Status(413),
            3 if tool.contains("read") => Trick::Garble,
            4 if tool.contains("read") => Trick::Fewer(1),
            5 => Trick::Status(200),
            _ => Trick::None,
        }
    });
    let b = made(&core, s.id).await;
    assert_eq!(b.state, "complete", "{}", b.message);
    assert_eq!(contents(&core, &b), on_site(&s));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_site_that_only_fails_ends_it_and_says_where() {
    let (s, core) = Setup::new().await;
    let good = made(&core, s.id).await;
    let fail = |trick: fn() -> Trick| {
        move |_: &mut fake::Site, tool: &str, args: &serde_json::Value| {
            let big = args["tables"]
                .as_array()
                .is_some_and(|t| t.iter().any(|t| t["after"].is_string()));
            if tool == "backup-read-rows" && big {
                trick()
            } else {
                Trick::None
            }
        }
    };
    s.before(fail(|| Trick::Status(504)));
    let b = made(&core, s.id).await;
    assert_eq!(b.state, "failed");
    assert!(
        b.message
            .contains("got no answer in time, or none it could use (504)")
            && b.message.contains(" It stopped at wp_"),
        "{}",
        b.message
    );
    assert_eq!(
        contents(&core, &good),
        on_site(&s),
        "the one before is still good"
    );
    // Nothing of use in any answer counts too.
    s.before(fail(|| Trick::Fewer(0)));
    assert_eq!(made(&core, s.id).await.state, "failed");
    s.before(fail(|| Trick::Garble));
    assert_eq!(made(&core, s.id).await.state, "failed");
    // The connector's own words, at once.
    s.before(|_, _, _| {
        Trick::Refuse(
            "cm_network_site",
            "This is one site in a network. Back it up from https://main.test.",
        )
    });
    let b = made(&core, s.id).await;
    assert_eq!(
        b.message,
        "This is one site in a network. Back it up from https://main.test."
    );
    s.fake(|f| assert_eq!(f.calls.len(), 1));
    s.site.state().backup = None;
    let b = made(&core, s.id).await;
    assert_eq!(
        b.message,
        "This site's plugin can't make backups yet. Update WP Sites HQ on the site."
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn offline_waits_and_does_not_count() {
    let (s, core) = Setup::new().await;
    // Nothing else answers either: the address that tells hangs up.
    let mut n = 0;
    s.before(move |_, tool, _| {
        n += usize::from(tool == "backup-read-files");
        if (2..14).contains(&n) && tool == "backup-read-files" {
            Trick::HangUp
        } else {
            Trick::None
        }
    });
    let mut changes = core.subscribe();
    let id = core.back_up(s.id).unwrap();
    let mut said = false;
    while !core.backups.busy.lock().unwrap().is_empty() {
        said |= core
            .backups()
            .unwrap()
            .busy
            .iter()
            .any(|b| b.message.contains("offline"));
        let _ = tokio::time::timeout(Duration::from_millis(5), changes.recv()).await;
    }
    let b = core.backup_row(id).unwrap();
    assert_eq!(b.state, "complete", "{}", b.message);
    assert!(said);
    assert_eq!(contents(&core, &b), on_site(&s));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_table_that_changes_shape_starts_again() {
    let (s, core) = Setup::new().await;
    s.before(|f, tool, args| {
        if tool == "backup-read-rows"
            && args["tables"][0]["after"].is_string()
            && f.of("wp_big").structure.len() < 60
        {
            let t = f.of("wp_big");
            t.structure =
                "CREATE TABLE `wp_big` (id int, t text, another_column_that_is_new int)".into();
            t.rows = (0..300)
                .map(|i| format!("INSERT INTO `wp_big` VALUES ({i},'x',1);\n"))
                .collect();
        }
        Trick::None
    });
    let b = made(&core, s.id).await;
    assert_eq!(b.state, "complete");
    assert_eq!(
        contents(&core, &b).1,
        on_site(&s).1,
        "nothing of the old shape is left"
    );
    // One that changes every time never becomes a mix.
    s.before(|f, tool, _| {
        if tool == "backup-read-rows" {
            let n = f.calls.len();
            f.of("wp_big").structure = format!("CREATE TABLE `wp_big` (c{n} int)");
        }
        Trick::None
    });
    let b = made(&core, s.id).await;
    assert_eq!(b.state, "incomplete");
    assert_eq!(
        (b.notes[0].level, b.notes[0].names[0].as_str()),
        (Level::Bad, "wp_big")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn files_that_change_are_read_again_and_named_when_they_never_stop() {
    let (s, core) = Setup::new().await;
    s.before(|f, tool, args| {
        // The film changes once, halfway. The log grows with every request.
        if tool == "backup-read-files" {
            if args["items"][0]["offset"] == 8000
                && f.files["wp-content/uploads/film.mp4"].ctime < NOW
            {
                f.write("wp-content/uploads/film.mp4", vec![9; 15_000]);
            }
            f.now += 3;
            let mut log = f
                .files
                .get("wp-content/busy.txt")
                .map_or(vec![b'a'; 9000], |l| l.data.clone());
            log.extend([b'b'; 50]);
            f.write("wp-content/busy.txt", log);
        }
        Trick::None
    });
    s.fake(|f| f.write("wp-content/busy.txt", vec![b'a'; 9000]));
    let b = made(&core, s.id).await;
    assert_eq!(b.state, "complete", "{}", b.message);
    let moving = b
        .notes
        .iter()
        .find(|n| n.title.contains("changed while"))
        .unwrap();
    assert_eq!(
        (moving.level, &moving.names[..]),
        (Level::Miss, &["wp-content/busy.txt".to_owned()][..])
    );
    assert_eq!(
        contents(&core, &b).0["wp-content/uploads/film.mp4"].0,
        vec![9; 15_000]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_site_cannot_give_is_named_and_never_called_complete() {
    let (s, core) = Setup::new().await;
    s.fake(|f| {
        f.problems = vec![serde_json::json!({ "path": "wp-content/secret", "why": "unreadable" })];
        f.left_out.push(
            serde_json::json!({ "what": "view", "root": null, "path": "wp_totals", "why": "view" }),
        );
        f.of("wp_big").paged = "count";
        f.of("wp_terms").snapshot = false;
    });
    let b = made(&core, s.id).await;
    assert_eq!(b.state, "complete");
    let titles: Vec<_> = notes_of(&b)
        .into_iter()
        .filter(|n| n.0 == Level::Miss)
        .map(|n| n.1)
        .collect();
    assert_eq!(
        titles,
        [
            "Tables of an old kind",
            "Tables without a key",
            "Database views",
            "Files the site couldn't read"
        ]
    );
    // One table that can't be read, and a config that is gone: not complete.
    s.fake(|f| f.of("wp_posts").error = Some("row_too_large"));
    let b = made(&core, s.id).await;
    assert_eq!(
        (b.state.as_str(), b.notes[0].names[0].as_str()),
        ("incomplete", "wp_posts")
    );
    s.fake(|f| {
        f.of("wp_posts").error = None;
        f.files.remove("wp-config.php");
    });
    let b = made(&core, s.id).await;
    assert_eq!(
        (b.state.as_str(), b.notes[0].names[0].as_str()),
        ("incomplete", "wp-config.php")
    );
    // A table dropped meanwhile isn't an error.
    s.fake(|f| f.put("wp-config.php", vec![1]));
    s.before(|f, tool, _| {
        if tool == "backup-read-rows" {
            f.tables.retain(|t| t.0 != "wp_big");
        }
        Trick::None
    });
    let b = made(&core, s.id).await;
    assert_eq!(b.state, "complete");
    assert!(
        b.notes
            .iter()
            .any(|n| n.level == Level::Info && n.names == ["wp_big"])
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_full_disk_stops_it_cleanly() {
    let (s, core) = Setup::new().await;
    let good = made(&core, s.id).await;
    s.fake(|f| {
        f.put(
            "wp-content/uploads/big2.bin",
            (0..60_000u32).flat_map(u32::to_le_bytes).collect(),
        )
    });
    core.backups.test.lock().unwrap().room = Some(20_000);
    let b = made(&core, s.id).await;
    assert_eq!(b.state, "failed");
    assert!(
        b.message
            .starts_with("The disk with the backup folder is full."),
        "{}",
        b.message
    );
    core.check_backup(good.id).unwrap();
    idle(&core).await;
    assert!(!core.backup_row(good.id).unwrap().damaged);
    core.backups.test.lock().unwrap().room = None;
    let b = made(&core, s.id).await;
    assert_eq!(b.state, "complete", "{}", b.message);
    assert_eq!(contents(&core, &b), on_site(&s));
}

// Windows doesn't let a test rename a folder with open files in it, so there only `store_tests` has a folder that is gone.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_that_goes_stops_it_cleanly() {
    let (s, core) = Setup::new().await;
    let good = made(&core, s.id).await;
    s.fake(|f| {
        f.put(
            "wp-content/uploads/big2.bin",
            (0..60_000u32).flat_map(u32::to_le_bytes).collect(),
        )
    });
    let root = std::path::Path::new(&good.folder)
        .parent()
        .unwrap()
        .to_owned();
    let away = root.with_extension("away");
    let (from, to) = (root.clone(), away.clone());
    s.before(move |_, tool, _| {
        if tool == "backup-read-rows" && from.exists() {
            std::fs::rename(&from, &to).unwrap();
        }
        Trick::None
    });
    let b = made(&core, s.id).await;
    // On this system a file that is open moves along, so only the next new file finds out.
    assert_eq!(b.state, "failed", "{b:?}");
    assert!(b.message.contains("isn't there"), "{}", b.message);
    let o = core.backups().unwrap();
    assert!(!o.ready && o.can_choose);
    for r in [
        core.back_up(s.id).map(drop),
        core.check_backup(good.id),
        core.delete_backup(good.id),
    ] {
        assert!(r.unwrap_err().to_string().contains("isn't there"));
    }
    assert!(!root.exists(), "never made again");
    assert_eq!(
        core.backups().unwrap().backups.len(),
        2,
        "nothing was forgotten"
    );
    std::fs::rename(&away, &root).unwrap();
    s.before(|_, _, _| Trick::None);
    let b = made(&core, s.id).await;
    assert_eq!(b.state, "complete", "{}", b.message);
    assert_eq!(contents(&core, &b), on_site(&s));
}

#[tokio::test(flavor = "multi_thread")]
async fn two_apps_on_one_folder_keep_out_of_each_others_way() {
    let shared = tempfile::tempdir().unwrap();
    let (a, core_a) = Setup::new().await;
    let (b, core_b) = Setup::new().await;
    core_a.set_backup_folder(shared.path()).unwrap();
    core_b.set_backup_folder(shared.path()).unwrap();
    let (x, y) = (core_a.back_up(a.id).unwrap(), core_b.back_up(b.id).unwrap());
    idle(&core_a).await;
    idle(&core_b).await;
    let (x, y) = (core_a.backup_row(x).unwrap(), core_b.backup_row(y).unwrap());
    assert_eq!(
        (x.state.as_str(), y.state.as_str()),
        ("complete", "complete"),
        "{:?} {:?}",
        x.message,
        y.message
    );
    assert_ne!(x.folder, y.folder, "another key, another folder");
    assert_eq!(contents(&core_a, &x), on_site(&a));
    assert_eq!(contents(&core_b, &y), on_site(&b));
    // Held by another copy of the app: said, and nothing touched.
    let held = core_a.open_store(&x).unwrap();
    assert!(
        core_a
            .delete_backup(x.id)
            .unwrap_err()
            .to_string()
            .contains("Another WP Sites HQ")
    );
    let z = made(&core_a, a.id).await;
    assert!(z.message.contains("Another WP Sites HQ"), "{}", z.message);
    drop(held);
    assert_eq!(made(&core_a, a.id).await.state, "complete");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_damaged_part_is_found_told_and_not_used_again() {
    let (s, core) = Setup::new().await;
    let a = made(&core, s.id).await;
    let b = made(&core, s.id).await;
    let pack = std::fs::read_dir(std::path::Path::new(&a.folder).join("packs"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let mut bytes = std::fs::read(&pack).unwrap();
    bytes[300] ^= 1;
    std::fs::write(&pack, bytes).unwrap();
    core.check_backup(b.id).unwrap();
    idle(&core).await;
    assert!(
        core.backup_row(a.id).unwrap().damaged && core.backup_row(b.id).unwrap().damaged,
        "both use it"
    );
    let c = made(&core, s.id).await;
    assert_eq!((c.state.as_str(), c.damaged), ("complete", false));
    assert_eq!(c.checked_at, c.ended_at, "the damaged ones say nothing");
    core.check_backup(c.id).unwrap();
    idle(&core).await;
    assert!(!core.backup_row(c.id).unwrap().damaged);
    assert_eq!(contents(&core, &c), on_site(&s));
}

/// Found by the backup itself, on the day everything is read.
#[tokio::test(flavor = "multi_thread")]
async fn a_backup_repairs_what_older_ones_lost() {
    let (s, core) = Setup::new().await;
    let a = made(&core, s.id).await;
    let pack = std::fs::read_dir(std::path::Path::new(&a.folder).join("packs"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let mut bytes = std::fs::read(&pack).unwrap();
    bytes[300] ^= 1;
    std::fs::write(&pack, bytes).unwrap();
    s.later(31);
    let b = made(&core, s.id).await;
    assert_eq!(b.state, "complete", "{}", b.message);
    assert_eq!(contents(&core, &b), on_site(&s));
}

#[tokio::test(flavor = "multi_thread")]
async fn removing_a_site_keeps_its_backups_until_they_are_deleted() {
    let (s, core) = Setup::new().await;
    let b = made(&core, s.id).await;
    let ids = core.backup_ids(s.id).unwrap();
    s.before(|_, _, _| Trick::None);
    core.back_up(s.id).unwrap();
    core.remove_site(s.id).await.unwrap();
    assert!(
        core.backups.busy.lock().unwrap().is_empty(),
        "it was stopped first"
    );
    let row = core.backup_row(b.id).unwrap();
    assert_eq!((row.site_id, row.site_name.is_empty()), (None, false));
    core.check_backup(b.id).unwrap();
    idle(&core).await;
    assert!(
        !core.backup_row(b.id).unwrap().damaged,
        "the key isn't the site's"
    );
    core.delete_backups(&ids).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_key_is_made_once_and_kept() {
    let (s, core) = Setup::new().await;
    assert!(core.recovery_key().is_err() && core.recovery_key_saved().is_err());
    made(&core, s.id).await;
    let key = core.recovery_key().unwrap();
    assert!(core.backups().unwrap().key_saved_at.is_none());
    core.recovery_key_saved().unwrap();
    assert!(core.backups().unwrap().key_saved_at.is_some());
    made(&core, s.id).await;
    assert_eq!(*core.recovery_key().unwrap(), *key);
    // It opens what is on the disk by itself.
    let b = core.backup_row(1).unwrap();
    let other = Arc::new(BackupKey::from_recovery(&key).unwrap());
    SiteStore::open(std::path::Path::new(&b.folder), other, "me")
        .unwrap()
        .read_list(&b.list)
        .unwrap();
    // One that can't be read is never replaced.
    core.db(|c| {
        c.execute(
            "UPDATE credentials SET blob = zeroblob(80) WHERE name = 'backup:key'",
            [],
        )
    })
    .unwrap();
    assert_eq!(core.back_up(s.id).unwrap_err().to_string(), KEY_UNREADABLE);
    let blob: Vec<u8> = core
        .db(|c| {
            c.query_row(
                "SELECT blob FROM credentials WHERE name = 'backup:key'",
                [],
                |r| r.get(0),
            )
        })
        .unwrap();
    assert_eq!(blob, vec![0; 80]);
}

/// Agents can't start, list or read backups, and the recovery key is nowhere but in the window.
#[tokio::test(flavor = "multi_thread")]
async fn agents_get_nothing_of_backups_and_the_recovery_key_is_nowhere_else() {
    let (s, core) = Setup::new().await;
    let b = made(&core, s.id).await;
    let key = core.recovery_key().unwrap();
    core.recovery_key_saved().unwrap();
    let mut said = vec![core.export(false).unwrap(), core.export(true).unwrap()];
    said.push(serde_json::to_string(&core.activity_log(None).unwrap()).unwrap());
    said.push(serde_json::to_string(&core.backups().unwrap()).unwrap());
    let name = core.site(s.id).unwrap().name;
    // As it is in JSON, where each `\` of Windows is two.
    let folder = serde_json::to_string(&b.folder).unwrap();
    let folder = folder.trim_matches('"');
    for method in crate::ipc::SOCKET_METHODS.iter().chain(&[
        "backups.list",
        "backup.start",
        "backup.key",
        "backup_recovery_key",
    ]) {
        if method.contains("shutdown") {
            continue;
        }
        for params in [
            serde_json::Value::Null,
            serde_json::json!({ "site": name, "id": b.id, "tool": "backup-start", "args": {} }),
        ] {
            let got = crate::ipc::call(&core.home, method, params).await;
            let got = match got {
                Ok(v) => {
                    assert!(!method.starts_with("backup"), "{method}");
                    v.to_string()
                }
                Err(e) => e.to_string(),
            };
            assert!(
                !got.contains(folder) && !got.contains(&b.folder) && !got.contains(&b.list),
                "{method}: {got}"
            );
            said.push(got);
        }
    }
    s.fake(|f| f.calls.clear());
    for tool in fake::TOOLS {
        let params = serde_json::json!({ "site": name, "tool": tool, "args": {} });
        assert!(
            crate::ipc::call(&core.home, "site.run", params)
                .await
                .is_err()
        );
    }
    s.fake(|f| assert!(f.calls.is_empty(), "nothing reached the site"));
    let bare = key.replace('-', "");
    for text in said {
        assert!(!text.contains(&*key) && !text.contains(&bare) && !text.contains(&key[..9]));
    }
    // Nor in anything on the disk.
    let mut dirs = vec![core.home.clone()];
    while let Some(dir) = dirs.pop() {
        for e in std::fs::read_dir(dir).unwrap() {
            let path = e.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else if let Ok(bytes) = std::fs::read(&path) {
                let raw = core.backup_key(false).unwrap().unwrap();
                for secret in [key.as_bytes(), bare.as_bytes(), raw.bytes()] {
                    assert!(
                        !bytes.windows(secret.len()).any(|w| w == secret),
                        "{}",
                        path.display()
                    );
                }
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_look_says_what_a_backup_would_hold_and_stores_nothing() {
    let (s, core) = Setup::new().await;
    let look = core.look_at_backup(s.id).await.unwrap();
    assert_eq!(
        (look.files, look.tables, look.big, look.slow),
        (35, 11, false, false)
    );
    assert_eq!(look.left_out[0].title, "Caches");
    assert!(look.bytes > 60_000 && look.least < look.most);
    // Next to nothing, many small files, few large ones, and rows.
    s.fake(|f| {
        assert_eq!(f.count("backup-read-files"), 3);
        assert_eq!(f.count("backup-read-rows"), 1);
    });
    let o = core.backups().unwrap();
    assert!(o.backups.is_empty() && !o.has_key && o.ready && o.can_choose);
    assert!(!core.home.join("backups").exists());
}

/// The guess before a backup goes by the requests that it makes.
#[tokio::test(flavor = "multi_thread")]
async fn the_requests_for_files_are_counted_as_they_are_made() {
    let (s, core) = Setup::new().await;
    s.fake(|f| {
        for i in 0..1200 {
            f.put(&format!("wp-content/plugins/x/{i:04}.php"), vec![b'x']);
        }
        f.calls.clear();
    });
    let b = made(&core, s.id).await;
    let files = list_of(&core, &b).1.files;
    let want = files.into_iter().map(|f| run::Want::new(f, 0)).collect();
    let (answers, small, large) = run::requests(want, 4000);
    s.fake(|f| assert_eq!(answers as usize, f.count("backup-read-files")));
    assert_eq!(small["items"].as_array().unwrap().len(), 500);
    assert_eq!(large["items"][0]["length"], 4000);
}

/// Not before there is enough to tell, not of the time before a pause, and with something in it for the end.
#[tokio::test(flavor = "multi_thread")]
async fn a_backup_says_how_long_it_still_takes() {
    let (s, core) = Setup::new().await;
    let (c, site) = (Arc::downgrade(&core), s.id);
    type Said = Vec<(&'static str, Option<u64>)>;
    let said: Arc<Mutex<Said>> = Default::default();
    let (note, mut n) = (said.clone(), 0);
    s.before(move |_, tool, _| {
        let c = c.upgrade().unwrap();
        let busy = c.backups.busy.lock().unwrap();
        let left = busy
            .values()
            .find(|b| b.site_id == Some(site))
            .unwrap()
            .left;
        drop(busy);
        if tool == "backup-read-files" {
            n += 1;
            if n == 12 {
                return Trick::HangUp;
            }
            note.lock().unwrap().push(("files", left));
        } else if tool == "backup-read-rows" {
            note.lock().unwrap().push(("rows", left));
        }
        Trick::None
    });
    let b = made(&core, s.id).await;
    assert_eq!(b.state, "complete", "{}", b.message);
    let said = said.lock().unwrap().clone();
    let files: Vec<bool> = (said.iter().filter(|s| s.0 == "files"))
        .map(|s| s.1.is_some())
        .collect();
    // Eight answers; the twelfth never came, so it counts eight again.
    assert!(!files[..8].contains(&true), "{files:?}");
    assert!(files[8] && files[10], "{files:?}");
    assert!(!files[11..19].contains(&true), "{files:?}");
    assert!(said.last().unwrap().1.is_some(), "{said:?}");
}

/// Pressed before the look is done, a backup starts, and the look ends and asks nothing beside it.
#[tokio::test(flavor = "multi_thread")]
async fn a_backup_starts_before_the_look_is_done() {
    let (s, core) = Setup::new().await;
    let hold = s.site.hold("backup-list-files");
    let look = || {
        let (c, id) = (core.clone(), s.id);
        tokio::spawn(async move { c.look_at_backup(id).await })
    };
    let held = async || {
        let since = Instant::now();
        while s.site.state().held == 0 {
            assert!(since.elapsed() < PATIENCE);
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    let one = look();
    held().await;
    assert_eq!(core.backups().unwrap().looks.get(&s.id), Some(&0));
    let id = core.back_up(s.id).unwrap();
    // The site hasn't answered it yet.
    let over = tokio::time::timeout(PATIENCE, one).await.unwrap().unwrap();
    assert_eq!(over.unwrap_err().to_string(), "Stopped.");
    assert!(core.backups().unwrap().looks.is_empty());
    hold.send_replace(true);
    idle(&core).await;
    assert_eq!(core.backup_row(id).unwrap().state, "complete");

    // And what the look would have warned of, the backup finds itself.
    s.fake(|f| {
        f.claims = 1 << 60;
        f.table("later", 3);
    });
    s.later(2);
    let hold = s.site.hold("backup-list-files");
    let two = look();
    held().await;
    let id = core.back_up(s.id).unwrap();
    assert!(two.await.unwrap().is_err());
    hold.send_replace(true);
    idle(&core).await;
    let b = core.backup_row(id).unwrap();
    assert_eq!(b.state, "failed");
    assert!(
        b.message.contains("This backup needs up to"),
        "{}",
        b.message
    );

    // Stopped by a person, too.
    let hold = s.site.hold("backup-list-files");
    let three = look();
    held().await;
    core.stop_backup_look(s.id);
    let over = tokio::time::timeout(PATIENCE, three).await.unwrap();
    assert!(over.unwrap().is_err());
    drop(hold);
}

/// The backup goes by the list of the look before it, and still holds the site as it is at its end.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_look_listed_is_used_and_what_changed_since_is_found() {
    let (s, core) = Setup::new().await;
    // One list is three pages. With and without a backup before it.
    for round in 0..2u8 {
        core.look_at_backup(s.id).await.unwrap();
        s.fake(|f| {
            f.calls.clear();
            f.now += 60;
            // As long as before.
            let long = f.files["wp-content/themes/x/style.css"].data.len();
            f.write("wp-content/themes/x/style.css", vec![b'a' + round; long]);
            f.write(
                &format!("wp-content/uploads/after-{round}.jpg"),
                vec![round; 90],
            );
            f.files.remove(&format!("wp-content/uploads/00{round}.jpg"));
        });
        let b = made(&core, s.id).await;
        assert_eq!((b.state.as_str(), b.message.as_str()), ("complete", ""));
        assert_eq!(contents(&core, &b), on_site(&s));
        assert!(b.notes.iter().all(|n| n.title == "Caches"), "{:?}", b.notes);
        s.fake(|f| assert_eq!(f.count("backup-list-files"), 3, "only the list at its end"));
        s.later(2);
    }
    // Too old, and of another sign-in.
    for old in [true, false] {
        core.look_at_backup(s.id).await.unwrap();
        s.fake(|f| f.calls.clear());
        if old {
            s.pass(run::LISTED_FOR + 1);
        } else {
            let sql = "UPDATE sites SET oauth = json_set(oauth, '$.issuer', 'x')";
            core.db(|c| c.execute(sql, [])).unwrap();
        }
        let b = made(&core, s.id).await;
        assert_eq!(b.state, "complete", "{}", b.message);
        s.fake(|f| assert_eq!(f.count("backup-list-files"), 6));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_with_a_persons_files_gets_one_of_its_own() {
    let (s, core) = Setup::new().await;
    let picked = tempfile::tempdir().unwrap();
    std::fs::write(picked.path().join("holiday.jpg"), b"x").unwrap();
    core.set_backup_folder(picked.path()).unwrap();
    let own = picked.path().join("WP Sites HQ backups");
    assert_eq!(core.backups().unwrap().folder, own.display().to_string());
    let b = made(&core, s.id).await;
    assert_eq!(std::path::Path::new(&b.folder).parent(), Some(&*own));
    // There are backups in it now.
    assert!(core.set_backup_folder(&core.home.join("nowhere")).is_err());
    let other = tempfile::tempdir().unwrap();
    // Gone, it can be another one; the old backups are remembered.
    std::fs::rename(&own, picked.path().join("away")).unwrap();
    core.set_backup_folder(other.path()).unwrap();
    assert_eq!(made(&core, s.id).await.state, "complete");
    assert_eq!(core.backups().unwrap().backups.len(), 2);
}

/// A site's panel gets its own backups and their size, not those of every site.
#[tokio::test]
async fn one_sites_backups_are_only_its_own() {
    let (s, core) = Setup::new().await;
    let mine = made(&core, s.id).await;
    core.db(|c| {
        c.execute(
            "INSERT INTO sites (id, name, url, api_url, mode) VALUES (77, 'Other', 'https://other.test', '', 'basic')",
            [],
        )?;
        c.execute(
            "INSERT INTO backups (site_id, site_name, site_url, folder, list, why, state, started_at)
             VALUES (77, 'Other', 'https://other.test', '/nowhere/other', 'l', 'you', 'complete', 1)",
            [],
        )
    })
    .unwrap();
    *core.backups.used.lock().unwrap() = None;
    let of = core.backups_of(s.id).unwrap();
    assert_eq!(
        of.backups.iter().map(|b| b.id).collect::<Vec<_>>(),
        [mine.id]
    );
    assert!(
        of.used[&mine.folder] > 0 && of.used.len() == 1,
        "{:?}",
        of.used
    );
    // What it counted for one site isn't taken for every site's.
    let all = core.backups().unwrap();
    assert!(
        all.backups.len() == 2 && all.used.len() == 2,
        "{:?}",
        all.used
    );
}
