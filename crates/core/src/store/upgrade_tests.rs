// SPDX-License-Identifier: GPL-3.0-or-later
//! Data folders that released versions filled themselves (tests/fixtures/upgrade), opened by this one.

use std::collections::BTreeMap;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use rusqlite::types::Value;
use serde_json::json;

use super::*;
use crate::fleet::{Action, ItemState};
use crate::onboarding::Step;
use crate::testsite::TestSite;
use crate::{Core, CoreError, CredentialStore, Options, oauth, paths, vault};

const MADE: [(&str, &str); 3] = [
    (
        "0.7.0",
        include_str!("../../tests/fixtures/upgrade/0.7.0.sql"),
    ),
    (
        "0.7.1",
        include_str!("../../tests/fixtures/upgrade/0.7.1.sql"),
    ),
    (
        "0.7.2",
        include_str!("../../tests/fixtures/upgrade/0.7.2.sql"),
    ),
];
/// The addresses of the four sites in those files.
const URLS: [&str; 4] = [
    "http://127.0.0.1:10001",
    "http://127.0.0.1:10002",
    "http://127.0.0.1:10003",
    "http://127.0.0.1:10004",
];
const DIE: &str = "MONKS_TEST_END_AT";
const DIE_HOME: &str = "MONKS_TEST_END_HOME";

/// The app is killed here: its process is gone, with what it wrote so far on the disk.
pub(super) fn end_here(place: &str, conn: &Connection) {
    if std::env::var(DIE).is_ok_and(|p| p == place) {
        conn.cache_flush().unwrap();
        std::process::exit(9);
    }
}

fn number(c: &Connection, sql: &str) -> i64 {
    c.query_row(sql, [], |r| r.get(0)).unwrap()
}

fn list(c: &Connection, sql: &str) -> Vec<String> {
    let mut stmt = c.prepare(sql).unwrap();
    let rows = stmt.query_map([], |r| r.get(0)).unwrap();
    rows.collect::<Result<_, _>>().unwrap()
}

fn tables(c: &Connection) -> Vec<String> {
    list(
        c,
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name",
    )
}

fn columns(c: &Connection, table: &str) -> Vec<String> {
    list(c, &format!("SELECT name FROM pragma_table_info('{table}')"))
}

/// The folder as that version left it, with its last check five minutes ago and its sites at `urls`.
fn made(home: &Path, sql: &str, urls: [&str; 4]) {
    let sql = URLS
        .iter()
        .zip(urls)
        .fold(sql.to_string(), |s, (was, is)| s.replace(was, is));
    let c = Connection::open(paths::database(home)).unwrap();
    c.execute_batch(&sql).unwrap();
    c.pragma_update(None, "foreign_keys", false).unwrap();
    let by = number(&c, "SELECT unixepoch() - 300 - max(at) FROM uptime");
    for table in tables(&c) {
        for col in columns(&c, &table) {
            if col == "at" || col.ends_with("_at") || col.ends_with("_expires") {
                c.execute(&format!("UPDATE {table} SET {col} = {col} + ?1"), [by])
                    .unwrap();
            }
        }
    }
    c.pragma_update(None, "journal_mode", "WAL").unwrap();
}

type Rows = BTreeMap<String, (Vec<String>, Vec<Vec<Value>>)>;

/// Every row of every table; with `like`, only its tables and columns.
fn rows(c: &Connection, like: Option<&Rows>) -> Rows {
    let all = match like {
        Some(l) => l
            .iter()
            .map(|(t, (cols, _))| (t.clone(), cols.clone()))
            .collect(),
        None => tables(c)
            .into_iter()
            .map(|t| (t.clone(), columns(c, &t)))
            .collect::<Vec<_>>(),
    };
    let read = |(table, cols): (String, Vec<String>)| {
        let sql = format!("SELECT {} FROM {table} ORDER BY rowid", cols.join(", "));
        let mut stmt = c.prepare(&sql).unwrap();
        let n = cols.len();
        let rows = stmt
            .query_map([], |r| {
                (0..n).map(|i| r.get(i)).collect::<Result<Vec<Value>, _>>()
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        (table, (cols, rows))
    };
    all.into_iter().map(read).collect()
}

/// What was there is there. The first steps add their own row to the settings.
fn assert_kept(c: &Connection, before: &Rows, version: &str) {
    let mut after = rows(c, Some(before));
    let first_steps = Value::Text("onboarding".into());
    let settings = &mut after.get_mut("settings").unwrap().1;
    settings.retain(|r| r[0] != first_steps);
    for (table, was) in before {
        assert_eq!(&after[table], was, "{table} of {version}");
    }
}

#[test]
fn every_row_of_a_released_version_is_kept_and_nothing_new_is_turned_on() {
    for (version, sql) in MADE {
        let dir = tempfile::tempdir().unwrap();
        made(dir.path(), sql, URLS);
        let path = paths::database(dir.path());
        let before = rows(&Connection::open(&path).unwrap(), None);
        for table in [
            "credentials",
            "site_notes",
            "job_items",
            "uptime",
            "settings",
            "lookups",
        ] {
            assert!(!before[table].1.is_empty(), "{table} of {version} is empty");
        }
        let store = Store::open(&path).unwrap();
        let c = store.conn();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        assert_kept(c, &before, version);
        assert_eq!(list(c, "PRAGMA integrity_check"), ["ok"]);
        assert!(list(c, "SELECT \"table\" FROM pragma_foreign_key_check").is_empty());

        // Only what the old rows say themselves is in a new table: no schedule, channel, rule or backup.
        let filled: Vec<String> = tables(c)
            .into_iter()
            .filter(|t| !before.contains_key(t))
            .filter(|t| number(c, &format!("SELECT count(*) FROM {t}")) > 0)
            .collect();
        assert_eq!(filled, ["downtime", "security_found"], "{version}");
        assert_eq!(
            number(
                c,
                "SELECT count(*) FROM jobs WHERE run_now != 0 OR backup NOTNULL OR pictures NOTNULL"
            ),
            0
        );
        assert_eq!(
            number(c, "SELECT count(*) FROM job_items WHERE queued_for NOTNULL"),
            0
        );
        assert_eq!(
            number(
                c,
                "SELECT count(*) FROM sites WHERE update_wait NOTNULL OR update_window NOTNULL"
            ),
            0
        );

        // The copy is what an older version can go back to.
        let copy = copy_of(&path);
        let old = Connection::open(&copy).unwrap();
        assert_eq!(user_version(&old).unwrap(), 11);
        assert_eq!(rows(&old, None), before);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&copy).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // Opening it again is no update, so the copy stays.
        drop((store, old));
        std::fs::write(&copy, "kept").unwrap();
        Store::open(&path).unwrap();
        assert_eq!(std::fs::read(&copy).unwrap(), b"kept");
    }
}

#[test]
fn a_new_folder_has_no_copy() {
    let dir = tempfile::tempdir().unwrap();
    let path = paths::database(dir.path());
    Store::open(&path).unwrap();
    assert!(!copy_of(&path).exists());
}

#[test]
fn without_room_for_the_copy_nothing_is_changed() {
    let dir = tempfile::tempdir().unwrap();
    made(dir.path(), MADE[2].1, URLS);
    let path = paths::database(dir.path());
    // A folder has its name, so it can't be made.
    let part = dir.path().join("monks-before-update.part");
    std::fs::create_dir(&part).unwrap();
    let e = Store::open(&path).err().unwrap();
    assert!(e.to_string().contains("needs 1 MB"), "{e}");
    assert_eq!(user_version(&Connection::open(&path).unwrap()).unwrap(), 11);
    std::fs::remove_dir(&part).unwrap();
    Store::open(&path).unwrap();
}

#[test]
fn who_only_looks_leaves_the_update_to_the_app() {
    let dir = tempfile::tempdir().unwrap();
    made(dir.path(), MADE[2].1, URLS);
    let path = paths::database(dir.path());
    // The older app is still running on it.
    let running = Connection::open(&path).unwrap();
    let before = rows(&running, None);
    assert_eq!(
        Store::open_beside(&path).unwrap().schema_version().unwrap(),
        11
    );
    assert_eq!(
        (user_version(&running).unwrap(), rows(&running, None)),
        (11, before)
    );
    assert!(!copy_of(&path).exists());
}

/// Not a test of its own: `killed_anywhere…` starts it in a process that ends in the middle.
#[test]
fn the_process_that_is_killed() {
    if let Some(home) = std::env::var_os(DIE_HOME) {
        let _ = Store::open(&paths::database(Path::new(&home)));
        panic!("it wasn't killed");
    }
}

#[test]
fn killed_anywhere_in_the_update_it_opens_again_with_everything() {
    let places =
        std::iter::once("copy".to_string()).chain((12..=SCHEMA_VERSION).map(|n| n.to_string()));
    for place in places {
        let dir = tempfile::tempdir().unwrap();
        made(dir.path(), MADE[2].1, URLS);
        let path = paths::database(dir.path());
        let before = rows(&Connection::open(&path).unwrap(), None);
        let out = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "store::upgrade_tests::the_process_that_is_killed",
            ])
            .env(DIE, &place)
            .env(DIE_HOME, dir.path())
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(9),
            "{place}: {}",
            String::from_utf8_lossy(&out.stdout)
        );
        // Nothing half done is seen, by the older version either.
        let c = Connection::open(&path).unwrap();
        assert_eq!(
            (user_version(&c).unwrap(), rows(&c, None)),
            (11, before.clone()),
            "{place}"
        );
        drop(c);
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        assert_kept(store.conn(), &before, &place);
        assert!(!dir.path().join("monks-before-update.part").exists());
    }
}

#[test]
fn a_disk_that_fills_up_anywhere_in_the_update_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    made(dir.path(), MADE[2].1, URLS);
    let path = paths::database(dir.path());
    let mut c = Connection::open(&path).unwrap();
    let before = rows(&c, None);
    let has = number(&c, "PRAGMA page_count");
    let mut full = 0;
    for room in 0.. {
        c.query_row(
            &format!("PRAGMA max_page_count = {}", has + room),
            [],
            |_| Ok(()),
        )
        .unwrap();
        match migrate(&mut c) {
            Ok(()) => break,
            Err(e) => assert!(e.to_string().contains("full"), "{e}"),
        }
        full += 1;
        assert_eq!(
            (user_version(&c).unwrap(), rows(&c, None)),
            (11, before.clone())
        );
    }
    assert!(full > 10, "it only filled up {full} times");
    assert_kept(&c, &before, "a full disk");
}

fn keychain(home: &Path) -> Arc<CredentialStore> {
    let kc: Arc<CredentialStore> = keyring_core::mock::Store::new().unwrap();
    let account = vault::keychain_account(&home.canonicalize().unwrap());
    let entry = kc.build(vault::KEYCHAIN_SERVICE, &account, None).unwrap();
    // The key those versions were given when they filled the folders.
    entry.set_secret(&[7; 32]).unwrap();
    kc
}

async fn until(what: &str, mut done: impl FnMut() -> bool) {
    for _ in 0..500 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("never: {what}");
}

#[tokio::test]
async fn an_upgraded_folder_goes_on_working() {
    for (version, sql) in MADE {
        let sites = [
            TestSite::start().await,
            TestSite::start().await,
            TestSite::start().await,
            TestSite::start().await,
        ];
        let [a, b, c, d] = &sites;
        a.state()
            .gave(None, "made-up-refresh-a", oauth::CLIENT_NAME);
        a.state().gave(
            Some("made-up-access-a-agent"),
            "made-up-refresh-a-agent",
            oauth::AGENT_CLIENT_NAME,
        );
        b.state()
            .gave(None, "made-up-refresh-b", oauth::CLIENT_NAME);
        b.state().folder_password = Some(("staging".into(), "made-up-folder".into()));
        d.state().home_status = 503;
        let home = tempfile::tempdir().unwrap();
        made(home.path(), sql, [&a.url, &b.url, &c.url, &d.url]);
        let kc = keychain(home.path());
        let start = async || {
            let mut opts = Options {
                keychain: Ok(kc.clone()),
                ..Default::default()
            };
            opts.feeds.vulnerabilities = "http://127.0.0.1:9".into();
            opts.feeds.rdap = "http://127.0.0.1:9".into();
            // The background work of the core before still holds the folder while it asks addresses where nobody
            // listens. Windows takes seconds to refuse each. In the app the process ends, and the lock with it.
            for _ in 0..3000 {
                match Core::start(home.path(), opts.clone()).await {
                    Err(CoreError::Lock(_)) => tokio::time::sleep(Duration::from_millis(20)).await,
                    r => return r.unwrap(),
                }
            }
            panic!("the folder stays in use");
        };
        let core = start().await;

        let all = core.sites().unwrap();
        let of = |s: &TestSite| all.iter().find(|x| x.url == s.url).unwrap().clone();
        let (sa, sc, sd) = (of(a), of(c), of(d));
        assert_eq!(
            (sa.tags.len(), sa.notes.len(), sa.group.as_deref()),
            (2, 1, Some("Bakeries"))
        );
        assert!(sa.agent_access && sd.sign_in_again && !sa.sign_in_again);
        let s = core.app_settings().unwrap();
        assert!(s.report_name == "Studio North" && s.white_label && s.agentedseo && s.auto_update);
        assert_eq!((s.update_wait, s.update_window.on), (0, false));
        assert_eq!(
            (core.clients().unwrap().len(), core.costs().unwrap().len()),
            (2, 4)
        );
        let o = core.onboarding().unwrap();
        assert!(o.news && o.step == Step::Done);

        // The job that was cut off is over, and what waited in it isn't sent.
        core.start_background();
        let state = |job: i64| -> Vec<ItemState> {
            core.job(job)
                .unwrap()
                .items
                .iter()
                .map(|i| i.state)
                .collect()
        };
        assert_eq!(
            state(7),
            [ItemState::Failed, ItemState::Skipped, ItemState::Failed]
        );
        assert_eq!(state(1), [ItemState::Done]);
        assert_eq!(state(2), [ItemState::Failed]);
        assert!(core.job(7).unwrap().finished_at.is_some());

        // The old sign-ins work: with the refresh tokens (the first site has one for AI agents too), the folder password, the application password.
        // Checked with nothing to complain about; the one that needs a new sign-in is left alone, and is down.
        let seen = || {
            core.db(|c| {
                Ok(list(
                    c,
                    "SELECT concat_ws(' ', id, checked_at >= unixepoch() - 60, sign_in_again,
                         (SELECT group_concat(DISTINCT up) FROM uptime WHERE site_id = sites.id AND at >= unixepoch() - 60))
                     FROM sites ORDER BY id",
                ))
            })
            .unwrap()
        };
        let well = ["1 1 0 1", "2 1 0 1", "3 1 0 1", "4 1 1 0"];
        for _ in 0..500 {
            if seen() == well {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(seen(), well, "{version}: {:#?}", core.sites().unwrap());
        assert_eq!(
            (
                a.state().refreshes,
                b.state().refreshes,
                d.state().refreshes
            ),
            (2, 1, 0)
        );
        assert!(!core.site(sa.id).unwrap().sign_in_again);
        let ran = core.agent_call(&a.url, "get-posts", json!({})).await;
        assert!(ran.is_ok(), "{ran:?}");
        assert!(
            c.state()
                .requests
                .iter()
                .any(|(_, path, own)| *own && path.contains("/users/me"))
        );

        // Nothing was changed on a site, sent, backed up or pictured by itself.
        let changes = [
            "update-",
            "activate-",
            "deactivate-",
            "install-",
            "backup-",
            "create-",
            "delete-",
        ];
        for site in &sites {
            let s = site.state();
            assert!(
                !s.calls
                    .iter()
                    .any(|(t, _)| changes.iter().any(|c| t.starts_with(c))),
                "{:?}",
                s.calls
            );
            assert!(
                !s.requests
                    .iter()
                    .any(|(m, p, _)| m != "GET" && p.contains("/wp/v2/")),
                "{:?}",
                s.requests
            );
        }
        for table in [
            "channels",
            "deliveries",
            "backups",
            "backup_plans",
            "backup_leave_out",
            "backup_zip_hints",
            "backup_gone",
            "report_schedules",
            "report_runs",
            "pictures",
            "update_rules",
        ] {
            let n = core
                .db(|c| Ok(number(c, &format!("SELECT count(*) FROM {table}"))))
                .unwrap();
            assert_eq!(n, 0, "{table} of {version}");
        }

        // From now on backups leave out .zip files, also here, and no folder.
        let lists = core.backups().unwrap().leave_out;
        assert_eq!((lists.types, lists.folders), (vec![".zip".into()], vec![]));

        // The plan that waited still waits, and runs once a person confirms it. The old one stays too old.
        let waiting = core.waiting_plans().unwrap();
        let plans: Vec<(i64, bool)> = waiting.iter().map(|j| (j.id, j.expired)).collect();
        assert_eq!(plans, [(4, false), (6, true)]);
        assert_eq!(waiting[0].items[0].action, Action::UpdateCore);
        assert!(core.confirm_plan(6).await.is_err());
        for site in &sites {
            site.state().core_update = Some("7.2".into());
        }
        core.confirm_plan(4).await.unwrap();
        until("the plan ran", || {
            core.job(4).unwrap().finished_at.is_some()
        })
        .await;
        assert_eq!(
            state(4),
            [ItemState::Done],
            "{:?}",
            core.job(4).unwrap().items
        );

        // A second start finds nothing to do again.
        let jobs = core.db(|c| Ok(rows(c, None)["job_items"].clone())).unwrap();
        core.finish().await;
        drop(core);
        let core = start().await;
        core.start_background();
        assert_eq!(
            core.db(|c| Ok(rows(c, None)["job_items"].clone())).unwrap(),
            jobs
        );
        assert!(
            !core
                .sites()
                .unwrap()
                .iter()
                .any(|s| s.id == sc.id && s.sign_in_again)
        );
    }
}
