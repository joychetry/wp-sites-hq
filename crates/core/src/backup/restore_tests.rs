// SPDX-License-Identifier: GPL-3.0-or-later
use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::fake::{self, Knock};
use super::restore::{IN_THE_WAY, Restore, What};
use super::run_tests::{PATIENCE, Setup, idle, made};
use super::*;

pub(super) type Now = (
    BTreeMap<String, (Vec<u8>, i64)>,
    BTreeMap<String, Vec<String>>,
);

/// Every file and row the site has now.
pub(super) fn now(s: &Setup) -> Now {
    let mut out = Now::default();
    s.fake(|f| {
        let files = f.files.iter();
        out.0 = files
            .map(|(p, f)| (p.clone(), (f.data.clone(), f.mtime)))
            .collect();
        out.1 = f
            .tables
            .iter()
            .map(|(n, t)| (n.clone(), t.rows.clone()))
            .collect();
    });
    out
}

/// Somebody was at the site.
pub(super) fn damage(s: &Setup) {
    s.fake(|f| {
        f.now += 100;
        f.write("wp-content/uploads/shell.php", b"<?php evil();".to_vec());
        f.write("wp-content/themes/x/style.css", b"/* Thema */".to_vec());
        let film = f.files.get_mut("wp-content/uploads/film.mp4").unwrap();
        film.data[20_000] ^= 1;
        f.files.remove("wp-content/uploads/003.jpg");
        f.files.remove("empty.txt");
        f.write("wp-config.php", b"<?php // other".to_vec());
        f.of("wp_big").rows.truncate(100);
        f.of("wp_posts")
            .rows
            .push("INSERT INTO `wp_posts` VALUES (8,'spam');\n".into());
        f.table("evil", 3);
        f.tables.retain(|(n, _)| n != "wp_terms");
    });
}

pub(super) struct Shop {
    pub(super) s: Setup,
    pub(super) core: Arc<Core>,
    pub(super) backup: i64,
    pub(super) good: Now,
    pub(super) bad: Now,
}

impl Shop {
    /// A site with a backup, which was damaged since.
    pub(super) async fn new() -> Self {
        let (s, core) = Setup::new().await;
        // One row that is longer than a request takes.
        s.fake(|f| {
            let long = format!(
                "INSERT INTO `wp_big` VALUES (400,'{}');\n",
                "x".repeat(90_000)
            );
            f.of("wp_big").rows.push(long);
            f.chunk = 100_000;
        });
        let backup = made(&core, s.id).await.id;
        let mut good = now(&s);
        damage(&s);
        let bad = now(&s);
        // It stays unless a person asks for the old one.
        good.0
            .insert("wp-config.php".into(), bad.0["wp-config.php"].clone());
        Self {
            s,
            core,
            backup,
            good,
            bad,
        }
    }

    pub(super) fn name(&self) -> String {
        self.core.site(self.s.id).unwrap().name
    }

    pub(super) fn start(&self) -> i64 {
        self.core
            .start_restore(self.backup, What::Everything, false, &self.name())
            .unwrap()
    }

    pub(super) async fn begun(&self) -> i64 {
        let id = self.start();
        idle(&self.core).await;
        id
    }

    pub(super) fn row(&self, id: i64) -> Restore {
        let all = self.core.restores().unwrap();
        all.into_iter()
            .find(|r| r.id == id)
            .expect("a restore of today")
    }

    pub(super) fn state(&self, id: i64) -> (String, String) {
        let r = self.row(id);
        (r.step, r.state)
    }

    #[track_caller]
    pub(super) fn is(&self, want: &Now, when: &str) {
        let got = now(&self.s);
        let names = |a: &Now, b: &Now| {
            let files =
                a.0.iter()
                    .filter(|(k, v)| b.0.get(*k) != Some(v))
                    .map(|(k, _)| k.clone());
            let rows =
                a.1.iter()
                    .filter(|(k, v)| b.1.get(*k) != Some(v))
                    .map(|(k, _)| k.clone());
            files.chain(rows).collect::<Vec<_>>()
        };
        assert!(
            got == *want,
            "{when}: {:?} {:?}",
            names(&got, want),
            names(want, &got)
        );
    }

    pub(super) fn nothing_left(&self) {
        self.s.fake(|f| {
            assert!(f.door.is_none() && f.work.is_none() && !f.maintenance);
        });
        let n: i64 = self
            .core
            .db(|c| {
                c.query_row(
                    "SELECT count(*) FROM credentials WHERE name LIKE 'restore:%'",
                    [],
                    |r| r.get(0),
                )
            })
            .unwrap();
        assert_eq!(n, 0, "the secret is gone");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restore_brings_the_site_back_and_undo_takes_it_away_again() {
    let t = Shop::new().await;
    let look = t.core.look_at_restore(t.backup).await.unwrap();
    assert_eq!((look.files, look.tables), (35, 11));
    let g = look.gained.unwrap();
    assert_eq!(
        (g.orders, g.comments, g.users, g.media, g.changed),
        (Some(3), 12, 1, 2, 4)
    );
    assert_eq!(g.admins, ["new"]);
    let mut since = None;
    t.s.fake(|f| {
        since = f
            .calls
            .iter()
            .rfind(|c| c.0 == "backup-start")
            .map(|c| c.1["since"].clone())
    });
    assert_eq!(
        since.unwrap(),
        fake::NOW,
        "counted from the backup's moment, by the site's clock"
    );
    t.is(&t.bad, "after looking");

    let id = t.begun().await;
    assert_eq!(
        t.state(id),
        ("check".into(), "ready".into()),
        "{}",
        t.row(id).message
    );
    t.is(&t.good, "restored");
    let r = t.row(id);
    assert!(r.until > t.core.now() + 23 * 3600 && r.until <= t.core.now() + DAY);
    let g = t.core.look_at_undo(id).await.unwrap().gained.unwrap();
    assert_eq!(
        (g.posts, g.comments, g.orders, g.media, g.changed),
        (1, 2, None, 1, 3)
    );

    t.core.undo_restore(id).unwrap();
    // Twice, as people press.
    t.core.undo_restore(id).unwrap();
    idle(&t.core).await;
    assert_eq!(t.row(id).state, "undone");
    t.is(&t.bad, "undone");
    t.nothing_left();
    t.core.undo_restore(id).unwrap();
    t.core.continue_restore(id).unwrap();
    assert!(!t.core.restore_runs());

    // And once more, to keep it.
    let id = t.begun().await;
    t.core.keep_restore(id).unwrap();
    idle(&t.core).await;
    t.core.keep_restore(id).unwrap();
    assert_eq!(t.row(id).state, "kept");
    t.is(&t.good, "kept");
    t.nothing_left();
    let log = t.core.activity_log(None).unwrap();
    let log = serde_json::to_string(&log).unwrap();
    for what in ["Restored a backup", "Undid a restore", "Kept a restore"] {
        assert!(log.contains(what), "{what}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn only_files_or_only_the_database_and_wp_config_if_asked() {
    let t = Shop::new().await;
    let start = |what, config| {
        t.core
            .start_restore(t.backup, what, config, &t.name())
            .unwrap()
    };
    let id = start(What::Files, false);
    idle(&t.core).await;
    t.is(&(t.good.0.clone(), t.bad.1.clone()), "only files");
    t.core.undo_restore(id).unwrap();
    idle(&t.core).await;
    let id = start(What::Database, true);
    idle(&t.core).await;
    t.is(&(t.bad.0.clone(), t.good.1.clone()), "only the database");
    t.core.undo_restore(id).unwrap();
    idle(&t.core).await;
    let _ = start(What::Everything, true);
    idle(&t.core).await;
    assert_eq!(now(&t.s).0["wp-config.php"].0, b"<?php // DB_PASSWORD");
}

/// The app is killed at every request and every note, both before it is sent and before its answer is used.
/// `way`: what is under way when the app dies. `press`: what is pressed then.
async fn killed_anywhere(way: &str, press: &str, first: u32, every: u32) {
    let t = Shop::new().await;
    let Shop {
        s,
        core,
        backup,
        good,
        bad,
    } = t;
    let name = core.site(s.id).unwrap().name;
    let mut core = Some(core);
    let mut at = first;
    let mut steps = HashMap::<String, u32>::new();
    loop {
        let c = core.take().unwrap();
        let id = c
            .start_restore(backup, What::Everything, false, &name)
            .unwrap();
        if way == "there" {
            c.backups.test.lock().unwrap().die_after = Some(at);
        }
        idle(&c).await;
        if way != "there" {
            c.backups.test.lock().unwrap().die_after = Some(at);
            if way == "back" {
                c.undo_restore(id)
            } else {
                c.keep_restore(id)
            }
            .unwrap();
            idle(&c).await;
        }
        let died = c.backups.test.lock().unwrap().die_after == Some(0);
        c.backups.test.lock().unwrap().die_after = None;
        drop(c);
        let c = s.start().await;
        c.restores_at_start();
        let r = c.restore_row(id).unwrap();
        let when = format!("{way} killed at {at} in {}, then {press}", r.step);
        if died {
            *steps.entry(r.step.clone()).or_default() += 1;
            let want = if r.step == "check" {
                "ready"
            } else {
                "stopped"
            };
            assert!(
                r.ended_at.is_some() || r.state == want,
                "{when}: {}",
                r.state
            );
        }
        let before = matches!(
            &*r.step,
            "begin" | "look" | "compare" | "send" | "load" | "discard"
        );
        match press {
            "on" => c.continue_restore(id),
            _ if before => c.discard_restore(id),
            _ => c.undo_restore(id),
        }
        .unwrap();
        idle(&c).await;
        let r = c.restore_row(id).unwrap();
        let got = now(&s);
        match (way, press) {
            ("there", "on") => {
                assert_eq!(r.state, "ready", "{when}: {}", r.message);
                assert!(got == good, "{when}");
                c.undo_restore(id).unwrap();
                idle(&c).await;
                assert!(now(&s) == bad, "{when}, and undone");
            }
            ("keep", _) => {
                assert_eq!(
                    r.state,
                    if r.ended_at.is_some() {
                        "kept"
                    } else {
                        "ready"
                    },
                    "{when}"
                );
                assert!(got == good, "{when}");
                s.fake(|f| (f.work, f.door) = (None, None));
                damage_again(&s, &bad);
            }
            _ => {
                assert!(r.ended_at.is_some(), "{when}: {} {}", r.state, r.message);
                assert!(got == bad, "{when}");
            }
        }
        let open = c.restore_open(s.id);
        if open {
            c.keep_restore(id).unwrap();
            idle(&c).await;
        }
        s.fake(|f| assert!(f.work.is_none() && !f.maintenance, "{when}"));
        core = Some(c);
        if !died {
            break;
        }
        at += every;
    }
    println!(
        "{way}, {press}: {} kills {steps:?}",
        steps.values().sum::<u32>()
    );
    let least = match way {
        "there" => 60,
        "back" => 8,
        _ => 3,
    };
    assert!(at > least, "{at}");
}

// Every moment is in one of these: they run beside each other.
#[tokio::test(flavor = "multi_thread")]
async fn killed_anywhere_it_goes_on_to_the_whole_backup_1_of_4() {
    killed_anywhere("there", "on", 1, 4).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn killed_anywhere_it_goes_on_to_the_whole_backup_2_of_4() {
    killed_anywhere("there", "on", 2, 4).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn killed_anywhere_it_goes_on_to_the_whole_backup_3_of_4() {
    killed_anywhere("there", "on", 3, 4).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn killed_anywhere_it_goes_on_to_the_whole_backup_4_of_4() {
    killed_anywhere("there", "on", 4, 4).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn killed_anywhere_it_goes_back_to_the_site_as_it_was_1_of_4() {
    killed_anywhere("there", "back", 1, 4).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn killed_anywhere_it_goes_back_to_the_site_as_it_was_2_of_4() {
    killed_anywhere("there", "back", 2, 4).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn killed_anywhere_it_goes_back_to_the_site_as_it_was_3_of_4() {
    killed_anywhere("there", "back", 3, 4).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn killed_anywhere_it_goes_back_to_the_site_as_it_was_4_of_4() {
    killed_anywhere("there", "back", 4, 4).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn killed_while_undoing_it_goes_on_with_that() {
    killed_anywhere("back", "on", 1, 1).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn killed_while_keeping_it_goes_on_with_that() {
    killed_anywhere("keep", "on", 1, 1).await;
}

pub(super) fn damage_again(s: &Setup, bad: &Now) {
    s.fake(|f| {
        f.files.clear();
        for (p, (data, mtime)) in &bad.0 {
            let (data, mtime) = (data.clone(), *mtime);
            f.files.insert(
                p.clone(),
                fake::File {
                    data,
                    mtime,
                    ctime: mtime,
                },
            );
        }
        f.tables.clear();
        for (n, rows) in &bad.1 {
            f.table(n.strip_prefix("wp_").unwrap(), 0);
            f.of(n).rows = rows.clone();
        }
    });
}

#[tokio::test(flavor = "multi_thread")]
async fn every_answer_may_get_lost_and_every_request_may_fail_once() {
    for lost in [true, false] {
        let t = Shop::new().await;
        let mut asked = std::collections::HashSet::new();
        t.s.fake(|f| {
            f.on_knock = Some(Box::new(move |_, ask| {
                if !asked.insert(ask.to_string()) {
                    return Knock::None;
                }
                if lost {
                    Knock::Lost
                } else {
                    Knock::Status(502)
                }
            }));
        });
        let id = t.begun().await;
        assert_eq!(t.row(id).state, "ready", "{}", t.row(id).message);
        t.is(&t.good, "restored");
        t.core.undo_restore(id).unwrap();
        idle(&t.core).await;
        assert_eq!(
            (t.row(id).state.as_str(), &*t.row(id).message),
            ("undone", "")
        );
        t.is(&t.bad, "undone");
        t.nothing_left();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_no_before_the_switch_leaves_the_site_as_it_was() {
    let t = Shop::new().await;
    for (when, error, at, says) in [
        ("put", "disk_full", "3", "disk is full"),
        ("rows", "disk_full", "", "disk is full"),
        (
            "rows",
            "unknown_collation",
            "wp_posts",
            "collation of the table wp_posts",
        ),
        (
            "rows",
            "row_format",
            "wp_posts",
            "row format of the table wp_posts",
        ),
        (
            "switch",
            "other_config",
            "wp-config.php",
            "another database",
        ),
        (
            "switch",
            "not_writable",
            "wp-content/x",
            "can't write to wp-content/x",
        ),
    ] {
        t.s.fake(|f| {
            f.on_knock = Some(Box::new(move |_, ask| {
                if ask["do"] == when {
                    Knock::Error(error, at)
                } else {
                    Knock::None
                }
            }));
        });
        let id = t.begun().await;
        let r = t.row(id);
        assert_eq!(r.state, "failed", "{when} {error}: {}", r.message);
        assert!(
            r.message.contains(says) && r.message.contains("Nothing was changed"),
            "{}",
            r.message
        );
        t.is(&t.bad, error);
        t.nothing_left();
    }
    // Somebody updates the site: that ends, so it can go on.
    t.s.fake(|f| {
        f.on_knock = Some(Box::new(|_, ask| {
            if ask["do"] == "switch" {
                Knock::Error("updating", "")
            } else {
                Knock::None
            }
        }));
    });
    let id = t.begun().await;
    assert_eq!(t.state(id), ("load".into(), "stopped".into()));
    t.s.fake(|f| f.on_knock = None);
    t.s.fake(|f| f.knocks.clear());
    t.core.continue_restore(id).unwrap();
    idle(&t.core).await;
    assert_eq!(t.row(id).state, "ready", "{}", t.row(id).message);
    let mut puts = 0;
    t.s.fake(|f| puts = f.knocks.iter().filter(|k| *k == "put").count());
    // Only the plan and one long row: the files were there already.
    assert!(puts <= 4, "{puts}");
    t.core.undo_restore(id).unwrap();
    idle(&t.core).await;

    t.s.fake(|f| f.free = 70 * 1024 * 1024);
    let id = t.begun().await;
    assert!(t.row(id).message.is_empty() && t.row(id).state == "ready");
    t.core.undo_restore(id).unwrap();
    idle(&t.core).await;
    t.s.fake(|f| f.free = 1024 * 1024);
    let id = t.begun().await;
    let m = t.row(id).message;
    assert!(
        m.starts_with("The site's disk has 1.0 MB free. This restore needs up to 64 MB."),
        "{m}"
    );
    t.nothing_left();
    t.is(&t.bad, "no room");
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_right_backup_goes_to_the_right_site() {
    let t = Shop::new().await;
    let start = |name: &str| {
        t.core
            .start_restore(t.backup, What::Everything, false, name)
    };
    let no = |r: Result<i64, SiteError>, says: &str| {
        let e = r.unwrap_err().to_string();
        assert!(e.contains(says), "{e}");
    };
    no(start("Another site"), "isn't the name");
    no(start(""), "isn't the name");
    let set = |sql: &str| {
        t.core.db(|c| c.execute(sql, [])).unwrap();
    };
    for (sql, back, says) in [
        (
            "UPDATE backups SET state = 'incomplete'",
            "UPDATE backups SET state = 'complete'",
            "Only a complete backup",
        ),
        (
            "UPDATE backups SET damaged = 1",
            "UPDATE backups SET damaged = 0",
            "Only a complete backup",
        ),
        (
            "UPDATE sites SET url = 'https://other.example'",
            "",
            "only be restored to that address",
        ),
    ] {
        let url = t.core.site(t.s.id).unwrap().url;
        set(sql);
        no(start(&t.name()), says);
        assert!(t.core.look_at_restore(t.backup).await.is_err());
        if back.is_empty() {
            t.core
                .db(|c| c.execute("UPDATE sites SET url = ?1", [&url]))
                .unwrap();
        } else {
            set(back);
        }
    }
    // The backup says it is of another site than its row.
    t.core
        .db(|c| c.execute("UPDATE sites SET url = 'http://127.0.0.1:1'", []))
        .unwrap();
    set("UPDATE backups SET site_url = 'http://127.0.0.1:1'");
    no(start(&t.name()), "only be restored to that address");
    let url = t.s.site.url.clone();
    t.core
        .db(|c| c.execute("UPDATE sites SET url = ?1", [&url]))
        .unwrap();
    t.core
        .db(|c| c.execute("UPDATE backups SET site_url = ?1", [&url]))
        .unwrap();

    // The site wants the secret sent somewhere else.
    for other in ["https://evil.example", "http://127.0.0.1:9"] {
        t.s.fake(|f| f.other_address = Some(other));
        let id = t.begun().await;
        let r = t.row(id);
        assert!(
            r.state == "failed" && r.message.contains("another address than its own"),
            "{}",
            r.message
        );
        t.s.fake(|f| {
            assert!(f.knocks.is_empty());
            (f.other_address, f.work, f.door) = (None, None, None);
        });
    }
    // Its file never answers.
    t.s.before(|f, tool, _| {
        if tool == "backup-start" {
            f.door = None;
        }
        fake::Trick::None
    });
    let id = t.begun().await;
    assert!(
        t.row(id).message.contains("may block new PHP files"),
        "{}",
        t.row(id).message
    );
    t.is(&t.bad, "blocked");
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_else_runs_on_a_site_until_its_restore_is_finished() {
    let t = Shop::new().await;
    let id = t.begun().await;
    let e = t.core.back_up(t.s.id).unwrap_err().to_string();
    assert_eq!(e, IN_THE_WAY);
    assert_eq!(
        t.core.delete_backup(t.backup).unwrap_err().to_string(),
        IN_THE_WAY
    );
    assert_eq!(
        t.core.remove_site(t.s.id).await.unwrap_err().to_string(),
        IN_THE_WAY
    );
    let again = t
        .core
        .start_restore(t.backup, What::Everything, false, &t.name());
    assert_eq!(again.unwrap_err().to_string(), IN_THE_WAY);
    // One that was looked at before the other began, as with two clicks at once.
    let b = t.core.backup_row(t.backup).unwrap();
    let again = t
        .core
        .begin_restore(&b, &t.core.site(t.s.id).unwrap(), What::Everything, false);
    assert_eq!(again.unwrap_err().to_string(), IN_THE_WAY);
    // Updates a person starts say why they don't run.
    let action = crate::fleet::Action::UpdatePlugin {
        plugin: "akismet/akismet.php".into(),
    };
    let change = crate::fleet::Change {
        site_id: t.s.id,
        action,
    };
    let job = t.core.start_job("Update", vec![change]).await.unwrap().id;
    let since = Instant::now();
    let item = loop {
        let item = t.core.job(job).unwrap().items.remove(0);
        if item.state != crate::fleet::ItemState::Waiting || since.elapsed() > PATIENCE {
            break item;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    };
    assert_eq!(
        (item.state, &*item.message),
        (crate::fleet::ItemState::Skipped, IN_THE_WAY)
    );

    // Agents still read it, and change nothing an undo would lose.
    assert!(!t.core.restore_at_work(t.s.id));
    let agent = async |tool| {
        let said = t.core.agent_call(&t.s.site.url, tool, json!({})).await;
        said.map_or_else(|e| e.to_string(), |_| String::new())
    };
    assert_ne!(agent("get-posts").await, super::restore::AGENTS_WAIT);
    assert_eq!(agent("create-post").await, super::restore::AGENTS_WAIT);

    // Halfway nothing tells of a site that is down, and agents keep off it.
    t.s.fake(|f| {
        f.on_knock = Some(Box::new(|f, ask| {
            if ask["do"] == "undo" && f.work.as_ref().unwrap().phase == 'R' {
                Knock::Error("database", "")
            } else {
                Knock::None
            }
        }));
    });
    t.core.undo_restore(id).unwrap();
    idle(&t.core).await;
    assert_eq!(t.state(id), ("undo".into(), "stopped".into()));
    t.s.fake(|f| assert!(f.maintenance));
    t.core.check_site(t.s.id).await;
    assert_ne!(
        t.core.site(t.s.id).unwrap().health,
        crate::sites::Health::Down
    );
    let e = t
        .core
        .agent_call(&t.s.site.url, "get-posts", json!({}))
        .await;
    assert_eq!(e.unwrap_err().to_string(), super::restore::AGENTS_WAIT);
    t.s.fake(|f| f.on_knock = None);
    t.core.continue_restore(id).unwrap();
    idle(&t.core).await;
    assert_eq!(t.row(id).state, "undone");
    t.is(&t.bad, "undone after a stop");
    t.core.back_up(t.s.id).unwrap();
    idle(&t.core).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_day_later_it_is_kept_by_itself() {
    let t = Shop::new().await;
    let id = t.begun().await;
    assert!(t.row(id).well && t.row(id).reach);
    t.s.fake(|f| assert!(f.work.as_ref().unwrap().good));
    // The app was closed over the end, and the site is asked all the same.
    t.s.later(3);
    t.core.end_old_restores();
    idle(&t.core).await;
    assert_eq!(t.row(id).state, "kept");
    t.nothing_left();
    // A little before, the app tells the site.
    damage_again(&t.s, &t.bad);
    let id = t.begun().await;
    t.core.end_old_restores();
    assert_eq!(t.row(id).state, "ready", "not before its time");
    t.core
        .db(|c| {
            c.execute(
                "UPDATE restores SET expires_at = ?2 WHERE id = ?1",
                params![id, t.core.now() + 60],
            )
        })
        .unwrap();
    t.core.end_old_restores();
    idle(&t.core).await;
    assert_eq!(t.row(id).state, "kept");
    t.nothing_left();

    // The site cleaned up while the app was away: it says so instead of doing anything.
    damage_again(&t.s, &t.bad);
    let id = t.begun().await;
    t.s.fake(|f| (f.work, f.door) = (None, None));
    let was = now(&t.s);
    t.core.undo_restore(id).unwrap();
    idle(&t.core).await;
    let r = t.row(id);
    assert!(
        r.state == "failed" && r.message.contains("by itself after 24 hours"),
        "{} {}",
        r.state,
        r.message
    );
    t.is(&was, "nothing was done");
    t.nothing_left();
}

/// A door closes itself after wrong secrets: the app has a new one made for the same restore.
#[tokio::test(flavor = "multi_thread")]
async fn a_closed_door_is_replaced() {
    let t = Shop::new().await;
    let mut n = 0;
    t.s.fake(|f| {
        f.on_knock = Some(Box::new(move |f, ask| {
            n += 1;
            if n % 7 == 0 && !matches!(ask["do"].as_str(), Some("undo" | "discard")) {
                f.door = None;
            }
            Knock::None
        }));
    });
    let id = t.begun().await;
    assert_eq!(t.row(id).state, "ready", "{}", t.row(id).message);
    t.is(&t.good, "restored");
    t.core.undo_restore(id).unwrap();
    idle(&t.core).await;
    t.is(&t.bad, "undone");
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_works_until_the_switch() {
    let t = Shop::new().await;
    let c = Arc::downgrade(&t.core);
    t.s.fake(|f| {
        f.on_knock = Some(Box::new(move |_, ask| {
            if ask["do"] == "rows" || ask["do"] == "switch" {
                let core = c.upgrade().unwrap();
                std::thread::spawn(move || {
                    let id = core.restores().unwrap()[0].id;
                    core.stop_restore(id).unwrap();
                })
                .join()
                .unwrap();
            }
            Knock::None
        }));
    });
    let id = t.begun().await;
    assert_eq!(t.state(id), ("load".into(), "stopped".into()));
    t.is(&t.bad, "stopped");
    assert!(t.core.undo_restore(id).is_err() && t.core.keep_restore(id).is_err());
    t.core.discard_restore(id).unwrap();
    idle(&t.core).await;
    assert_eq!(t.row(id).state, "discarded");
    t.nothing_left();

    // Once it switches nobody stops it.
    let c = Arc::downgrade(&t.core);
    // Looked at after it: a panic while the site is locked would leave the run waiting for an answer.
    let (say, said) = std::sync::mpsc::channel();
    t.s.fake(|f| {
        f.on_knock = Some(Box::new(move |_, ask| {
            if ask["do"] == "switch" {
                let (core, say) = (c.upgrade().unwrap(), say.clone());
                std::thread::spawn(move || {
                    let r = &core.restores().unwrap()[0];
                    let _ = say.send((core.switching(), r.site_name.clone()));
                    core.stop_backup(-r.id);
                })
                .join()
                .unwrap();
            }
            Knock::None
        }));
    });
    let id = t.begun().await;
    assert_eq!(t.row(id).state, "ready");
    let mut asked = 0;
    for (switching, name) in said.try_iter() {
        assert_eq!(switching, Some(name));
        asked += 1;
    }
    assert!(asked > 0);
    assert!(t.core.discard_restore(id).is_err());
}

/// Nothing an agent or another program can ask gives away the address or the secret, or does anything.
#[tokio::test(flavor = "multi_thread")]
async fn no_other_way_leads_to_a_restore() {
    let t = Shop::new().await;
    let id = t.begun().await;
    let secret: String = t
        .core
        .open_named(&super::restore::secret_name(id))
        .unwrap()
        .unwrap();
    let address: String = t
        .core
        .db(|c| c.query_row("SELECT address FROM restores", [], |r| r.get(0)))
        .unwrap();
    let file = address.rsplit('/').next().unwrap().to_owned();
    let url = t.s.site.url.clone();
    let mut said = vec![serde_json::to_string(&t.core.backups().unwrap()).unwrap()];
    t.s.fake(|f| f.knocks.clear());
    for method in [
        "status",
        "sites.list",
        "site.describe",
        "site.run",
        "plan.create",
        "plan.get",
        "app.show",
        "restore",
        "restore.start",
        "restore.undo",
        "restore.keep",
        "backup.list",
        "backup.restore",
        "backups",
        "restores",
        "restore.by_hand",
        "restore.file",
        "restore.uploaded",
        "restore.confirm",
        "restore.password",
        "restore.hand_look",
    ] {
        for params in [
            json!({}),
            json!({ "site": url }),
            json!({ "id": id, "site": url, "tool": "restore-begin", "args": {} }),
        ] {
            said.push(match crate::ipc::call(&t.core.home, method, params).await {
                Ok(v) => v.to_string(),
                Err(e) => e.to_string(),
            });
        }
    }
    for tool in [
        "restore-begin",
        "restore begin",
        "wp-sites-hq/restore-begin",
        "restore-undo",
        "restore-keep",
    ] {
        for args in [Value::Null, json!({ "work": "x" })] {
            said.push(
                t.core
                    .agent_call(&url, tool, args)
                    .await
                    .unwrap_err()
                    .to_string(),
            );
        }
    }
    said.push(serde_json::to_string(&t.core.activity_log(None).unwrap()).unwrap());
    assert!(said.len() > 50);
    for text in said {
        assert!(!text.contains(&secret) && !text.contains(&file), "{text}");
    }
    t.s.fake(|f| assert!(f.knocks.is_empty()));
    assert_eq!(t.row(id).state, "ready");
}

/// The home page is broken after the restore, and nobody presses anything.
#[tokio::test(flavor = "multi_thread")]
async fn a_restore_with_something_wrong_is_never_kept_by_itself() {
    let t = Shop::new().await;
    t.s.site.state().home_status = 500;
    let id = t.begun().await;
    let r = t.row(id);
    assert!(!r.well && r.reach && r.state == "ready", "{}", r.message);
    assert!(r.message.contains("doesn't load as it should"));
    t.s.later(3);
    t.core.end_old_restores();
    idle(&t.core).await;
    assert_eq!(t.row(id).state, "ready");
    t.s.fake(|f| assert!(f.work.as_ref().is_some_and(|w| !w.good)));
    let log = serde_json::to_string(&t.core.activity_log(None).unwrap()).unwrap();
    assert!(!log.contains("24 hours"), "{log}");

    // A person looks again when it is mended. Then it may.
    t.s.site.state().home_status = 200;
    t.core.continue_restore(id).unwrap();
    idle(&t.core).await;
    assert!(t.row(id).well && t.row(id).message.is_empty());
    t.s.fake(|f| assert!(f.work.as_ref().unwrap().good));

    // And one that stayed open can still be undone, days later.
    t.s.site.state().home_status = 500;
    t.core.undo_restore(id).unwrap();
    idle(&t.core).await;
    t.s.fake(|f| f.now = fake::NOW + 86_400);
    let id = t.begun().await;
    t.s.later(3);
    t.core.undo_restore(id).unwrap();
    idle(&t.core).await;
    assert_eq!(t.row(id).state, "undone", "{}", t.row(id).message);
    t.is(&t.bad, "undone after days");
}

/// The restored files can shut the file through which Undo works.
#[tokio::test(flavor = "multi_thread")]
async fn it_says_when_undo_cant_be_reached() {
    let t = Shop::new().await;
    t.s.fake(|f| {
        f.on_knock = Some(Box::new(|f, _| match &f.work {
            Some(w) if w.phase == 'S' => Knock::Status(500),
            _ => Knock::None,
        }));
    });
    let id = t.begun().await;
    let r = t.row(id);
    assert_eq!(r.state, "ready", "{}", r.message);
    assert!(!r.reach && !r.well);
    assert!(r.message.contains("Undo can't be reached"), "{}", r.message);
    assert!(r.message.contains(".htaccess") && r.message.contains("Check again"));
    let log = serde_json::to_string(&t.core.activity_log(None).unwrap()).unwrap();
    assert!(!log.contains("24 hours"), "{log}");
    assert!(t.core.look_at_undo(id).await.is_err());

    t.s.fake(|f| f.on_knock = None);
    t.core.continue_restore(id).unwrap();
    idle(&t.core).await;
    let r = t.row(id);
    assert!(r.reach && r.well && r.message.is_empty(), "{}", r.message);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_became_of_the_object_cache_is_kept_and_said() {
    let t = Shop::new().await;
    let logged = || serde_json::to_string(&t.core.activity_log(None).unwrap()).unwrap();
    // An older file on the site says nothing of it, and doesn't know "clear".
    for (says, kept) in [("cleared", "cleared"), ("nothing", "nothing"), ("", "")] {
        t.s.fake(|f| f.cache = says);
        let id = t.begun().await;
        assert_eq!((&*t.row(id).state, &*t.row(id).cache), ("ready", kept));
        t.is(&t.good, says);
        t.core.undo_restore(id).unwrap();
        idle(&t.core).await;
        assert_eq!((&*t.row(id).state, &*t.row(id).cache), ("undone", kept));
        t.is(&t.bad, says);
        t.nothing_left();
    }
    assert!(!logged().contains("object cache"));

    // The request that clears it ends in the middle, and the site opens without.
    t.s.fake(|f| (f.cache, f.maintenance) = ("dies", false));
    let id = t.begun().await;
    let r = t.row(id);
    assert_eq!((&*r.state, &*r.cache), ("ready", "failed"), "{}", r.message);
    assert!(r.well && r.reach && r.message.is_empty(), "{}", r.message);
    t.is(&t.good, "restored");
    t.s.fake(|f| assert!(!f.maintenance));
    assert!(logged().contains("couldn't be cleared"));
    // The way back is counted for itself.
    t.s.fake(|f| f.cache = "cleared");
    t.core.undo_restore(id).unwrap();
    idle(&t.core).await;
    assert_eq!(
        (&*t.row(id).state, &*t.row(id).cache),
        ("undone", "cleared")
    );
    t.is(&t.bad, "undone");
    t.nothing_left();
}

/// The rules of the backup, or a broken file of it, can be in the way of the request that opens the site.
#[tokio::test(flavor = "multi_thread")]
async fn a_site_that_is_switched_and_says_no_more_is_restored() {
    for status in [403, 404, 500] {
        let t = Shop::new().await;
        t.s.fake(|f| {
            f.on_knock = Some(Box::new(move |f, ask| match &f.work {
                Some(w) if w.phase == 'S' && ask["do"] == "settle" => Knock::Status(status),
                _ => Knock::None,
            }));
        });
        let id = t.begun().await;
        let r = t.row(id);
        assert_eq!((&*r.state, &*r.cache), ("ready", "failed"), "{}", r.message);
        assert!(
            r.switched_at.is_some() && r.well,
            "it opened by then: {}",
            r.message
        );
        t.is(&t.good, "restored");
        let mut n = 0;
        t.s.fake(|f| n = f.knocks.iter().filter(|k| *k == "settle").count());
        assert!((1..=4).contains(&n), "{n} times for {status}");
    }
}

/// The app ends right after it heard that the site is switched, and the rules that came in shut the file.
#[tokio::test(flavor = "multi_thread")]
async fn a_switch_that_only_missed_its_end_is_known_after_a_restart() {
    let t = Shop::new().await;
    let c = t.core.clone();
    t.s.fake(|f| {
        f.on_knock = Some(Box::new(move |f, ask| match &f.work {
            Some(w) if w.phase == 'S' => {
                if ask["do"] == "settle" {
                    c.backups.test.lock().unwrap().die_after = Some(1);
                }
                Knock::Status(403)
            }
            _ => Knock::None,
        }));
    });
    let id = t.begun().await;
    t.core.backups.test.lock().unwrap().die_after = None;
    let Shop { s, core, good, .. } = t;
    s.fake(|f| {
        f.on_knock = Some(Box::new(|f, _| match &f.work {
            Some(w) if w.phase == 'S' => Knock::Status(403),
            _ => Knock::None,
        }));
    });
    drop(core);
    let c = s.start().await;
    c.restores_at_start();
    let r = c.restore_row(id).unwrap();
    assert_eq!((&*r.step, &*r.state), ("switch", "stopped"));
    c.continue_restore(id).unwrap();
    idle(&c).await;
    let r = c.restore_row(id).unwrap();
    assert_eq!((&*r.state, &*r.cache), ("ready", "failed"), "{}", r.message);
    assert!(r.message.contains("Undo can't be reached"), "{}", r.message);
    assert!(now(&s) == good, "restored");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_object_cache_is_cleared_once_more_before_the_file_goes() {
    let t = Shop::new().await;
    let ends = |t: &Shop, want: &[&str]| {
        t.s.fake(|f| {
            assert!(
                f.knocks
                    .ends_with(&want.iter().map(|k| (*k).into()).collect::<Vec<_>>()),
                "{:?}",
                f.knocks
            );
            f.knocks.clear();
        });
    };
    let id = t.begun().await;
    t.core.undo_restore(id).unwrap();
    idle(&t.core).await;
    ends(&t, &["undo", "undo", "settle", "clear", "discard"]);

    // What didn't work while the site was closed can work now.
    t.s.fake(|f| f.cache = "dies");
    let id = t.begun().await;
    assert_eq!(t.row(id).cache, "failed");
    t.s.fake(|f| f.cache = "cleared");
    t.core.keep_restore(id).unwrap();
    idle(&t.core).await;
    assert_eq!((&*t.row(id).state, &*t.row(id).cache), ("kept", "cleared"));
    ends(&t, &["good", "clear", "keep"]);

    // Whatever becomes of it: the restore ends as a person wants.
    for (now, status) in [("dies", 500), ("dies", 404), ("cleared", 500)] {
        damage_again(&t.s, &t.bad);
        t.s.fake(|f| f.cache = now);
        let id = t.begun().await;
        let was = t.row(id).cache;
        assert_eq!(was, if now == "dies" { "failed" } else { "cleared" });
        t.s.fake(|f| {
            f.on_knock = Some(Box::new(move |_, ask| match ask["do"] == "clear" {
                true => Knock::Status(status),
                false => Knock::None,
            }));
        });
        t.core.keep_restore(id).unwrap();
        idle(&t.core).await;
        let r = t.row(id);
        assert_eq!((&*r.state, &*r.cache), ("kept", &*was), "{}", r.message);
        t.is(&t.good, "kept");
        t.nothing_left();
        ends(&t, &["clear", "keep"]);
        t.s.fake(|f| f.on_knock = None);
    }
    let log = serde_json::to_string(&t.core.activity_log(None).unwrap()).unwrap();
    assert_eq!(
        log.matches("couldn't be cleared").count(),
        5,
        "three restores and two that were kept"
    );

    // No database came, so there is nothing to clear.
    damage_again(&t.s, &t.bad);
    let id = t
        .core
        .start_restore(t.backup, What::Files, false, &t.name())
        .unwrap();
    idle(&t.core).await;
    t.core.keep_restore(id).unwrap();
    idle(&t.core).await;
    ends(&t, &["good", "keep"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn it_is_kept_only_when_the_site_said_so() {
    let t = Shop::new().await;
    let id = t.begun().await;
    let secret = || {
        let name = super::restore::secret_name(id);
        t.core.open_named::<String>(&name).unwrap()
    };
    t.s.later(2);
    // Neither its file nor its connector answers.
    t.s.fake(|f| f.on_knock = Some(Box::new(|_, _| Knock::Status(500))));
    t.core.end_old_restores();
    idle(&t.core).await;
    let r = t.row(id);
    assert_eq!((&*r.step, &*r.state), ("keep", "stopped"));
    assert!(r.message.contains("hasn't confirmed"), "{}", r.message);
    assert!(secret().is_some() && t.core.restore_open(t.s.id));

    // The file is gone, and the connector says no more than that it is down.
    t.s.fake(|f| (f.on_knock, f.door) = (None, None));
    t.s.before(|_, tool, _| match tool {
        "restore-begin" => fake::Trick::Status(500),
        _ => fake::Trick::None,
    });
    t.core.continue_restore(id).unwrap();
    idle(&t.core).await;
    assert_eq!(t.state(id), ("keep".into(), "stopped".into()));
    assert!(secret().is_some());

    // The old copy is still there, and PHP needs a while to forget one of its files.
    t.s.fake(|f| (f.before, f.waits) = (None, 2));
    t.core.continue_restore(id).unwrap();
    idle(&t.core).await;
    assert_eq!(t.row(id).state, "kept", "{}", t.row(id).message);
    t.nothing_left();
    t.is(&t.good, "kept");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_database_cant_keep_stops_it_and_files_alone_go() {
    for (ties, says) in [
        (
            json!({ "tables": ["crm_orders"], "triggers": [] }),
            "point into this site's: crm_orders.",
        ),
        (
            json!({ "tables": [], "triggers": [{ "name": "stock", "table": "wp_big" }] }),
            "have triggers: stock on wp_big.",
        ),
    ] {
        let t = Shop::new().await;
        t.s.fake(|f| f.ties = ties);
        let look = t.core.look_at_restore(t.backup).await.unwrap();
        assert!(look.files_only.contains(says), "{}", look.files_only);
        for what in [What::Everything, What::Database] {
            let id = t
                .core
                .start_restore(t.backup, what, false, &t.name())
                .unwrap();
            idle(&t.core).await;
            let m = t.row(id).message;
            assert!(m.contains(says) && m.contains("Nothing was changed"), "{m}");
            t.s.fake(|f| assert!(!f.knocks.iter().any(|k| k == "put" || k == "rows")));
        }
        t.is(&t.bad, "refused");
        let id = t
            .core
            .start_restore(t.backup, What::Files, false, &t.name());
        idle(&t.core).await;
        assert_eq!(t.row(id.unwrap()).state, "ready");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn it_names_the_administrators_who_come_back() {
    let t = Shop::new().await;
    let none: Option<Vec<String>> = Some(vec![]);
    let returning = async || t.core.look_at_restore(t.backup).await.unwrap().returning;
    assert_eq!(returning().await, none);
    // Demoted or deleted since, and somebody else has the number now.
    t.s.fake(|f| f.people = json!({ "last": 9, "admins": [{ "id": 1, "login": "eve" }] }));
    assert_eq!(returning().await, Some(vec!["ada".into()]));
    let mut asked = Value::Null;
    t.s.fake(|f| {
        asked = f.calls.iter().rfind(|c| c.0 == "backup-start").unwrap().1["last_user"].clone()
    });
    assert_eq!(asked, 7, "users since are counted by number");
    // A backup from before the site told, or of a site that can't.
    let (s, core) = Setup::new().await;
    s.fake(|f| f.people = Value::Null);
    let older = made(&core, s.id).await.id;
    let look = core.look_at_restore(older).await.unwrap();
    assert_eq!(look.returning, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn undo_names_what_it_leaves_and_waits_for_an_update() {
    let t = Shop::new().await;
    let id = t.begun().await;
    let changed = async || {
        let since = t.core.look_at_undo(id).await.unwrap().since;
        t.core.look_at_undo_files(id, since).await.unwrap()
    };
    assert!(changed().await.is_empty(), "{:?}", changed().await);
    t.s.fake(|f| {
        f.now += 60;
        f.write("wp-content/plugins/shop/shop.php", b"2".to_vec());
        f.write("wp-content/plugins/shop/a.php", b"2".to_vec());
        f.write("wp-content/uploads/new.jpg", b"2".to_vec());
        f.write("wp-includes/version.php", b"2".to_vec());
        f.write("notes.txt", b"2".to_vec());
        // The restore put it there, so the undo takes it back.
        f.write("wp-content/themes/x/style.css", b"2".to_vec());
    });
    assert_eq!(
        changed().await,
        [
            "WordPress itself",
            "files in uploads",
            "notes.txt",
            "the plugin shop"
        ]
    );
    t.s.fake(|f| {
        f.on_knock = Some(Box::new(|_, ask| match ask["do"] == "undo" {
            true => Knock::Error("updating", ""),
            false => Knock::None,
        }));
    });
    t.core.undo_restore(id).unwrap();
    idle(&t.core).await;
    let r = t.row(id);
    assert_eq!((&*r.step, &*r.state), ("check", "ready"));
    assert!(r.message.contains("being updated"), "{}", r.message);
    t.s.fake(|f| f.on_knock = None);
    t.core.undo_restore(id).unwrap();
    idle(&t.core).await;
    assert_eq!(t.row(id).state, "undone");
}

async fn until(what: impl Fn() -> bool) {
    let since = Instant::now();
    while !what() {
        assert!(since.elapsed() < PATIENCE, "it never came to that");
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
}

/// Undo is pressed while the site is at `what` for somebody who looks at what the undo would lose.
pub(super) async fn undone_while_it_looks(
    s: &Setup,
    core: &Arc<Core>,
    id: i64,
    what: &'static str,
) {
    let go = s.site.hold(what);
    // Twice, as when the dialog is opened again: what was given up holds no place.
    let looks = [0, 1].map(|_| {
        let c = core.clone();
        tokio::spawn(async move {
            let look = c.look_at_undo(id).await?;
            c.look_at_undo_files(id, look.since).await
        })
    });
    until(|| s.site.state().held > 0).await;
    s.fake(|f| f.calls.clear());
    core.undo_restore(id).unwrap();
    for l in looks {
        let said = tokio::time::timeout(PATIENCE, l).await;
        let said = said.expect("the look ends though the site hasn't answered");
        assert_eq!(said.unwrap().unwrap_err().to_string(), "Stopped.", "{what}");
    }
    if !what.starts_with("backup-") {
        // The file does one thing at a time. The undo waits that out and says nothing of it.
        until(|| s.site.state().said_busy > 3).await;
        assert_eq!(core.restore_row(id).unwrap().state, "running");
        go.send_replace(true);
    }
    idle(core).await;
    let r = core.restore_row(id).unwrap();
    assert_eq!((&*r.state, &*r.message), ("undone", ""), "{what}");
    s.fake(|f| assert_eq!(f.count("backup-list-files"), 0, "{what}: it still looks"));
}

#[tokio::test(flavor = "multi_thread")]
async fn undo_ends_the_look_and_waits_for_nothing_else() {
    let t = Shop::new().await;
    for what in ["state", "backup-list-files", "stays"] {
        let id = t.begun().await;
        t.s.fake(|f| {
            f.now += 60;
            f.write("notes.txt", b"2".to_vec());
        });
        undone_while_it_looks(&t.s, &t.core, id, what).await;
        t.nothing_left();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_look_that_is_closed_ends_and_opens_no_new_file() {
    let t = Shop::new().await;
    let id = t.begun().await;
    let go = t.s.site.hold("state");
    let c = t.core.clone();
    let look = tokio::spawn(async move { c.look_at_undo(id).await });
    until(|| t.s.site.state().held > 0).await;
    t.core.stop_undo_look(id);
    let said = tokio::time::timeout(PATIENCE, look).await.expect("it ends");
    assert_eq!(said.unwrap().unwrap_err().to_string(), "Stopped.");
    assert_eq!(t.state(id), ("check".into(), "ready".into()));
    drop(go);

    // A new one could come after the one an undo made meanwhile, and take its place.
    t.s.fake(|f| f.door = None);
    let begun = |t: &Shop| {
        let mut n = 0;
        t.s.fake(|f| n = f.count("restore-begin"));
        n
    };
    let before = begun(&t);
    assert!(t.core.look_at_undo(id).await.is_err());
    assert_eq!(begun(&t), before);
    t.core.undo_restore(id).unwrap();
    idle(&t.core).await;
    assert_eq!(t.row(id).state, "undone");
}

#[tokio::test(flavor = "multi_thread")]
async fn undo_does_not_wait_for_the_check_of_a_broken_site() {
    let t = Shop::new().await;
    for what in ["home", "get-site-snapshot", "state"] {
        // Steps before it ask for the state too.
        let home = t.s.site.hold("home");
        let id = t.start();
        until(|| t.s.site.state().held > 0).await;
        assert_eq!(t.state(id).0, "check", "{what}");
        let go = match what {
            "home" => home,
            _ => {
                let go = t.s.site.hold(what);
                home.send_replace(true);
                until(|| t.s.site.state().held > 0).await;
                go
            }
        };
        t.core.undo_restore(id).unwrap();
        // Everything is back while the site still doesn't answer, but for the one thing the file is at.
        until(|| {
            let mut back = 0;
            let busy = t.s.site.state().said_busy > 3;
            t.s.fake(|f| back = f.knocks.iter().filter(|k| *k == "undo").count());
            back > 1 || busy
        })
        .await;
        go.send_replace(true);
        idle(&t.core).await;
        assert_eq!(t.row(id).state, "undone", "{what}: {}", t.row(id).message);
        t.is(&t.bad, what);
        t.nothing_left();
        t.s.fake(|f| f.knocks.clear());
        t.s.site.state().said_busy = 0;
    }
}
