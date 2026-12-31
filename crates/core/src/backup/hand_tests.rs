// SPDX-License-Identifier: GPL-3.0-or-later
use std::path::Path;

use serde_json::{Value, json};

use super::fake::{self, Knock};
use super::restore::{IN_THE_WAY, What};
use super::restore_tests::{Now, Shop, now};
use super::run_tests::{PATIENCE, Setup, idle, made};
use super::*;
use crate::sites::Health;

const PASSWORD: &str = "right";

fn typed(password: &str) -> Option<Typed> {
    let word = String::from;
    // As a person types: with a space too many, and no server.
    Some(Typed::new(
        word(" wp"),
        word("somebody"),
        word(password),
        word(""),
    ))
}

/// WordPress answers with an error, or not at all.
pub(super) fn down(s: &Setup) {
    s.site.state().home_status = 500;
    s.before(|_, _, _| fake::Trick::Status(500));
}

/// A site that was damaged and then went down.
async fn shop() -> Shop {
    let t = Shop::new().await;
    down(&t.s);
    t
}

pub(super) struct Hand<'a> {
    pub(super) s: &'a Setup,
    pub(super) core: Arc<Core>,
    pub(super) id: i64,
    /// Where the person saves files.
    folder: tempfile::TempDir,
}

impl<'a> Hand<'a> {
    pub(super) async fn start(s: &'a Setup, core: &Arc<Core>, backup: i64, what: What) -> Self {
        let name = core.backup_row(backup).unwrap().site_name;
        let id = core.start_restore_by_hand(backup, what, false, &name);
        Self {
            s,
            core: core.clone(),
            id: id.await.unwrap(),
            folder: tempfile::tempdir().unwrap(),
        }
    }

    async fn new(t: &'a Shop) -> Self {
        Self::start(&t.s, &t.core, t.backup, What::Everything).await
    }

    pub(super) fn row(&self) -> Restore {
        self.core.restore_row(self.id).unwrap()
    }

    /// Its step, its state and what it waits for.
    #[track_caller]
    fn is(&self, step: &str, state: &str, waits: &str) {
        let r = self.row();
        let got = (&*r.step, &*r.state, &*r.waits);
        assert_eq!(got, (step, state, waits), "{}", r.message);
    }

    fn save(&self) -> Saved {
        let file = self.core.new_restore_file(self.id).unwrap();
        self.core
            .save_restore_file(self.id, &file, self.folder.path())
            .unwrap();
        let hand = self.row().hand.unwrap();
        Saved {
            text: std::fs::read_to_string(&hand.path).unwrap(),
            name: hand.file,
            path: hand.path,
        }
    }

    /// Save it, upload it, and say so.
    pub(super) async fn upload(&self) {
        let f = self.save();
        self.s.fake(|s| s.upload(&f.name, &f.text));
        self.uploaded().await;
    }

    async fn uploaded(&self) {
        self.core.restore_uploaded(self.id).unwrap();
        idle(&self.core).await;
    }

    async fn agree(&self) {
        let look = self.core.look_at_hand(self.id, None, None).await.unwrap();
        self.agree_to(look).await;
    }

    pub(super) async fn agree_to(&self, look: HandLook) {
        let d = look.database.expect(&look.error);
        self.core
            .confirm_restore(self.id, &d.name, &d.host)
            .unwrap();
        idle(&self.core).await;
    }

    pub(super) async fn done(&self, press: impl FnOnce(&Arc<Core>, i64) -> Result<(), SiteError>) {
        press(&self.core, self.id).unwrap();
        idle(&self.core).await;
    }
}

struct Saved {
    name: String,
    text: String,
    path: String,
}

#[tokio::test(flavor = "multi_thread")]
async fn a_site_that_is_down_comes_back_through_a_file() {
    let t = shop().await;
    let look = t.core.look_at_restore(t.backup).await.unwrap();
    assert!(look.by_hand && !look.sign_in && !look.older);
    assert!(
        look.reason.contains("an error of its own (500)"),
        "{}",
        look.reason
    );
    assert_eq!((look.files, look.tables, look.network), (35, 11, 0));

    let h = Hand::new(&t).await;
    h.is("begin", "waiting", "upload");
    // Nothing else on this site until then, and nobody reads it.
    assert!(t.core.restore_open(t.s.id) && t.core.restore_at_work(t.s.id));
    assert_eq!(t.core.back_up(t.s.id).unwrap_err().to_string(), IN_THE_WAY);
    let name = t.name();
    let again = t
        .core
        .start_restore_by_hand(t.backup, What::Files, false, &name);
    assert_eq!(again.await.unwrap_err().to_string(), IN_THE_WAY);
    let e = t.core.restore_uploaded(h.id).unwrap_err().to_string();
    assert!(e.contains("Save the restore file first"), "{e}");

    // The file saved last is the one that counts, and only that one lies around.
    let first = h.save();
    let second = h.save();
    assert!(first.name != second.name && !Path::new(&first.path).exists());
    assert!(second.name.starts_with("wpshq-restore-") && second.path.ends_with(&second.name));
    t.s.fake(|s| s.upload(&second.name, &second.text));
    h.uploaded().await;
    h.is("look", "waiting", "confirm");
    assert!(
        Path::new(&second.path).exists(),
        "it may be the file on the site itself"
    );
    t.is(&t.bad, "before a person agreed");
    t.s.fake(|f| assert_eq!(f.knocks, ["open"]));

    // Pressing on doesn't lead past the question.
    h.done(Core::continue_restore).await;
    h.is("look", "waiting", "confirm");
    let e = t.core.confirm_restore(h.id, "wp", "localhost").unwrap_err();
    assert!(e.to_string().contains("Choose the database first"));

    let look = t.core.look_at_hand(h.id, None, None).await.unwrap();
    let d = look.database.clone().unwrap();
    assert_eq!((&*d.which, &*d.name, &*d.config), ("site", "wp", "keep"));
    assert_eq!(
        (look.tables, look.gained.as_ref().unwrap().comments),
        (11, 12)
    );
    assert_eq!(look.others, ["new_posts"]);
    // Another one than was shown.
    assert!(t.core.confirm_restore(h.id, "wp", "elsewhere").is_err());
    h.agree_to(look).await;
    h.is("check", "ready", "");
    t.is(&t.good, "restored");
    let r = h.row();
    assert!(
        r.reach && !r.well,
        "its home page still fails: {}",
        r.message
    );
    assert!(t.core.site(t.s.id).unwrap().sign_in_again);
    assert!(r.until > t.core.now() + 23 * 3600);
    let undo = t.core.look_at_undo(h.id).await.unwrap();
    assert_eq!(undo.gained.unwrap().posts, 1);
    let files = t.core.look_at_undo_files(h.id, undo.since).await.unwrap();
    assert_eq!(files, Vec::<String>::new());
    t.s.fake(|f| assert!(f.calls.iter().all(|c| c.0 == "backup-start")));

    h.done(Core::undo_restore).await;
    h.is("discard", "undone", "");
    t.is(&t.bad, "undone");
    t.nothing_left();
    assert_eq!(h.row().message, "");
    assert!(!Path::new(&second.path).exists(), "of no use any more");

    // Again, to keep it.
    let h = Hand::new(&t).await;
    h.upload().await;
    t.s.fake(|f| f.cache = "dies");
    h.agree().await;
    assert_eq!(h.row().cache, "failed");
    t.s.fake(|f| f.cache = "cleared");
    h.done(Core::keep_restore).await;
    h.is("keep", "kept", "");
    assert_eq!(h.row().cache, "cleared");
    t.is(&t.good, "kept");
    t.nothing_left();
    t.s.fake(|f| assert!(f.knocks.ends_with(&["clear".into(), "keep".into()])));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_site_that_can_be_asked_is_never_restored_by_hand() {
    let t = Shop::new().await;
    let look = t.core.look_at_restore(t.backup).await.unwrap();
    assert!(!look.by_hand);
    let wrong = t
        .core
        .start_restore_by_hand(t.backup, What::Everything, false, "Another");
    assert!(wrong.await.unwrap_err().to_string().contains("name"));
    let name = t.name();
    let named = t
        .core
        .start_restore_by_hand(t.backup, What::Everything, false, &name);
    let e = named.await.unwrap_err().to_string();
    assert!(e.contains("The site answers again"), "{e}");
    assert!(!t.core.restore_open(t.s.id));

    // Its plugin says no: that is an answer too.
    t.s.before(|_, _, _| fake::Trick::Refuse("cm_restore_open", "Another restore is open."));
    let e = t.core.look_at_restore(t.backup).await.unwrap_err();
    assert_eq!(e.to_string(), "Another restore is open.");

    // Only the sign-in is lost: that comes first.
    t.s.fake(|f| f.before = None);
    t.core.mark_sign_in_again(t.s.id).unwrap();
    let look = t.core.look_at_restore(t.backup).await.unwrap();
    assert!(look.by_hand && look.sign_in, "{}", look.reason);
    assert!(look.reason.contains("Sign in again"), "{}", look.reason);
    // The test's clock is months ahead of the site's.
    assert!(look.clock < -3600);
    t.s.site.state().home_status = 500;
    let look = t.core.look_at_restore(t.backup).await.unwrap();
    assert!(look.by_hand && !look.sign_in, "{}", look.reason);
    assert!(!look.reason.is_empty() && !look.reason.contains("Sign in"));
}

#[tokio::test(flavor = "multi_thread")]
async fn it_says_what_is_in_the_way_and_stays_open() {
    let t = shop().await;
    let h = Hand::new(&t).await;
    let f = h.save();
    // Somewhere else, or not at all.
    h.uploaded().await;
    h.is("begin", "waiting", "upload");
    let m = h.row().message;
    assert!(
        m.contains("isn't at http://127.0.0.1") && m.contains(&f.name),
        "{m}"
    );
    assert!(
        Path::new(&f.path).exists(),
        "the copy stays until it worked"
    );
    t.s.fake(|s| s.upload(&f.name, &f.text));
    for (knock, says) in [
        (Knock::Status(500), "PHP 8.0 or newer"),
        (Knock::Status(403), "refuses the file"),
        (Knock::Error("bad_file", ""), "arrived damaged"),
        (Knock::Error("not_writable", ""), "may not write"),
        (
            Knock::Error("outside", "/srv/other"),
            "/srv/other, and that belongs to another WordPress",
        ),
        (
            Knock::Error("outside", ""),
            "in the WordPress folder itself",
        ),
        (
            Knock::Error("other_restore", ""),
            "the guide to restoring by hand",
        ),
    ] {
        let mut knock = Some(knock);
        t.s.fake(|s| {
            s.on_knock = Some(Box::new(move |_, _| match &knock {
                Some(Knock::Status(n)) => Knock::Status(*n),
                _ => knock.take().unwrap_or(Knock::None),
            }));
        });
        h.uploaded().await;
        h.is("begin", "waiting", "upload");
        assert!(h.row().message.contains(says), "{}", h.row().message);
    }
    t.s.fake(|s| s.on_knock = None);
    h.uploaded().await;
    h.is("look", "waiting", "confirm");
    t.is(&t.bad, "nothing was changed");
}

/// Every request is cut off once, before or after it did its work.
#[tokio::test(flavor = "multi_thread")]
async fn by_hand_every_answer_may_get_lost_and_every_request_may_fail_once() {
    for lost in [true, false] {
        let t = shop().await;
        let mut asked = std::collections::HashSet::new();
        t.s.fake(|f| {
            f.on_knock = Some(Box::new(move |_, ask| {
                match (asked.insert(ask.to_string()), lost) {
                    (false, _) => Knock::None,
                    (_, true) => Knock::Lost,
                    (_, false) => Knock::Status(502),
                }
            }));
        });
        let h = Hand::new(&t).await;
        h.upload().await;
        // A person looks again when it didn't work.
        let mut looks = 0;
        let look = loop {
            looks += 1;
            match t.core.look_at_hand(h.id, None, None).await {
                Ok(look) => break look,
                Err(e) => assert!(looks < 9, "{e}"),
            }
        };
        h.agree_to(look).await;
        h.is("check", "ready", "");
        t.is(&t.good, "restored");
        h.done(Core::undo_restore).await;
        h.is("discard", "undone", "");
        t.is(&t.bad, "undone");
        t.nothing_left();
    }
}

/// The app is killed anywhere between the upload and the end, and started again.
async fn killed(press: &str, first: u32) {
    let t = shop().await;
    let Shop {
        s,
        core,
        backup,
        good,
        bad,
    } = t;
    let mut core = Some(core);
    let mut kills = 0;
    // Each request of a restore by hand comes up, in steps that all four tests share.
    for at in (first..).step_by(4) {
        let c = core.take().unwrap();
        let h = Hand::start(&s, &c, backup, What::Everything).await;
        h.upload().await;
        let look = c.look_at_hand(h.id, None, None).await.unwrap();
        c.backups.test.lock().unwrap().die_after = Some(at);
        h.agree_to(look).await;
        let died = c.backups.test.lock().unwrap().die_after == Some(0);
        c.backups.test.lock().unwrap().die_after = None;
        let Hand {
            id,
            folder,
            core: old,
            ..
        } = h;
        drop((c, old));
        let h = Hand {
            s: &s,
            core: s.start().await,
            id,
            folder,
        };
        h.core.restores_at_start();
        let when = format!("killed at {at} in {}, then {press}", h.row().step);
        if press == "on" {
            h.done(Core::continue_restore).await;
            assert_eq!(h.row().state, "ready", "{when}: {}", h.row().message);
            assert!(now(&s) == good, "{when}");
            h.done(Core::undo_restore).await;
        } else if matches!(&*h.row().step, "switch" | "check") {
            h.done(Core::undo_restore).await;
        } else {
            h.done(Core::discard_restore).await;
        }
        assert!(h.row().ended_at.is_some(), "{when}: {}", h.row().message);
        assert!(now(&s) == bad, "{when}");
        s.fake(|f| assert!(f.work.is_none() && f.door.is_none(), "{when}"));
        core = Some(h.core.clone());
        drop(h);
        if !died {
            break;
        }
        kills += 1;
    }
    assert!(kills > 8, "{kills}");
}

#[tokio::test(flavor = "multi_thread")]
async fn by_hand_killed_anywhere_it_goes_on_1_of_4() {
    killed("on", 1).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn by_hand_killed_anywhere_it_goes_on_2_of_4() {
    killed("on", 2).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn by_hand_killed_anywhere_it_goes_back_3_of_4() {
    killed("back", 3).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn by_hand_killed_anywhere_it_goes_back_4_of_4() {
    killed("back", 4).await;
}

/// Somebody deletes the file in the middle of it. The app can't put a new one there, so it waits for one.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_is_gone_in_the_middle_is_uploaded_again() {
    let t = shop().await;
    let h = Hand::new(&t).await;
    h.upload().await;
    let mut once = true;
    t.s.fake(|f| {
        f.on_knock = Some(Box::new(move |f, ask| {
            if ask["do"] == "rows" && std::mem::take(&mut once) {
                f.door = None;
                return Knock::Status(404);
            }
            Knock::None
        }));
    });
    h.agree().await;
    h.is("load", "waiting", "upload");
    assert!(h.row().message.contains("isn't on the site any more"));
    t.is(&t.bad, "in the middle");
    t.s.fake(|f| f.knocks.clear());
    h.upload().await;
    h.is("check", "ready", "");
    t.is(&t.good, "gone on");
    let mut puts = 0;
    t.s.fake(|f| puts = f.knocks.iter().filter(|k| *k == "put").count());
    assert!(puts <= 4, "what was there wasn't sent again: {puts}");

    // The same when it is to be undone.
    t.s.fake(|f| f.door = None);
    h.done(Core::undo_restore).await;
    h.is("undo", "waiting", "upload");
    t.is(&t.good, "not undone yet");
    h.upload().await;
    h.is("discard", "undone", "");
    t.is(&t.bad, "undone");

    // Everything of it is gone from the site: that is said, and nothing is taken for an undo.
    let h = Hand::new(&t).await;
    h.upload().await;
    h.agree().await;
    t.s.fake(|f| (f.door, f.work) = (None, None));
    h.done(Core::undo_restore).await;
    h.upload().await;
    h.is("undo", "failed", "");
    assert!(
        h.row().message.contains("isn't there any more"),
        "{}",
        h.row().message
    );
    t.is(&t.good, "it stays restored");
    t.nothing_left();
}

/// The site as it was, with a wp-config.php for the other database.
fn with_login(good: &Now) -> Now {
    let mut good = good.clone();
    let config = (b"<?php // DB_PASSWORD".to_vec(), fake::NOW - 5000);
    good.0.insert("wp-config.php".into(), config);
    good
}

/// Every byte in the data folder, and what the app says of itself.
fn holds(t: &Shop, home: &Path, word: &str) -> Vec<String> {
    let mut out = vec![];
    let mut todo = vec![home.to_owned()];
    while let Some(dir) = todo.pop() {
        for e in std::fs::read_dir(dir).unwrap() {
            let path = e.unwrap().path();
            if path.is_dir() {
                todo.push(path);
            } else if let Ok(b) = std::fs::read(&path)
                && b.windows(word.len()).any(|w| w == word.as_bytes())
            {
                out.push(path.display().to_string());
            }
        }
    }
    for said in [
        serde_json::to_string(&t.core.restores().unwrap()).unwrap(),
        serde_json::to_string(&t.core.backups().unwrap()).unwrap(),
        serde_json::to_string(&t.core.activity_log(None).unwrap()).unwrap(),
    ] {
        if said.contains(word) {
            out.push(said);
        }
    }
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn a_typed_password_is_only_in_memory_and_goes_with_every_request() {
    // Long, so that it isn't found by chance.
    let t = shop().await;
    t.s.fake(|f| {
        f.names = ["old", "old"];
        f.opens = vec!["wp"];
    });
    let h = Hand::new(&t).await;
    h.upload().await;
    let look = t.core.look_at_hand(h.id, None, None).await.unwrap();
    assert!(look.database.is_none());
    assert!(look.site.unwrap().why.contains("no database old"));
    let look = t
        .core
        .look_at_hand(h.id, None, typed("wrong-7f3a19"))
        .await
        .unwrap();
    assert!(look.database.is_none());
    assert!(
        look.typed
            .unwrap()
            .why
            .contains("refused this user or password")
    );
    let look = t
        .core
        .look_at_hand(h.id, None, typed(PASSWORD))
        .await
        .unwrap();
    let d = look.database.clone().unwrap();
    assert_eq!(
        (&*d.which, &*d.config, &*d.user),
        ("typed", "changed", "somebody")
    );
    t.s.fake(|f| f.bodies.clear());
    h.agree_to(look).await;
    h.is("check", "ready", "");
    t.is(&with_login(&t.good), "restored");
    // Its look lists the files through the restore file too.
    super::restore_tests::undone_while_it_looks(&t.s, &t.core, h.id, "files").await;
    t.is(&t.bad, "undone");
    t.s.fake(|f| {
        assert!(f.bodies.len() > 20);
        // Not with those that run code of the site: it could read it there.
        let bare = |b: &str| b.contains("\"settle\"") || b.contains("\"clear\"");
        assert_eq!(f.bodies.iter().filter(|b| bare(b)).count(), 3);
        for b in f.bodies.iter().filter(|b| !b.contains("\"open\"")) {
            assert_eq!(
                b.contains("\"DB_PASSWORD\":\"right\""),
                !bare(b),
                "{}",
                &b[..b.len().min(200)]
            );
        }
    });

    // Nowhere on this computer, while it is in use and after.
    t.s.fake(|f| f.opens = vec!["wp"]);
    assert_eq!(
        holds(&t, t.s.home.path(), "wrong-7f3a19"),
        Vec::<String>::new()
    );
    assert_eq!(
        holds(&t, t.s.home.path(), "DB_PASSWORD\":"),
        Vec::<String>::new()
    );
    let h = Hand::new(&t).await;
    h.upload().await;
    let look = t
        .core
        .look_at_hand(h.id, None, typed(PASSWORD))
        .await
        .unwrap();
    h.agree_to(look).await;
    assert!(
        !holds(&t, t.s.home.path(), "somebody").is_empty(),
        "the search finds what is there"
    );
    assert!(t.core.backups.typed.lock().unwrap().contains_key(&h.id));

    // The app was closed: it asks again, also for what only cleans up, and a wrong one changes nothing.
    let forget = || t.core.backups.typed.lock().unwrap().clear();
    let give = |p: &str| t.core.restore_password(h.id, p.into());
    forget();
    assert_eq!(h.row().state, "ready");
    h.done(Core::keep_restore).await;
    h.is("keep", "waiting", "login");
    assert!(h.row().message.contains("doesn't save the password"));
    give("wrong").unwrap();
    idle(&t.core).await;
    h.is("keep", "waiting", "login");
    assert!(
        h.row().message.contains("doesn't open"),
        "{}",
        h.row().message
    );
    give(PASSWORD).unwrap();
    idle(&t.core).await;
    h.is("keep", "kept", "");
    assert!(t.core.backups.typed.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn after_a_restart_it_asks_for_the_password_and_can_be_thrown_away_without() {
    let t = shop().await;
    let begin = async || {
        let h = Hand::new(&t).await;
        h.upload().await;
        let look = t
            .core
            .look_at_hand(h.id, Some("typed".into()), typed(PASSWORD));
        let look = look.await.unwrap();
        // It stops while it sends.
        t.s.fake(|f| {
            f.on_knock = Some(Box::new(|_, ask| match ask["do"] == "rows" {
                true => Knock::Error("database", "wp_posts"),
                false => Knock::None,
            }));
        });
        h.agree_to(look).await;
        h.is("load", "stopped", "");
        t.s.fake(|f| f.on_knock = None);
        t.core.backups.typed.lock().unwrap().clear();
        h
    };
    let h = begin().await;
    h.done(Core::continue_restore).await;
    assert_eq!((&*h.row().state, &*h.row().waits), ("waiting", "login"));
    t.core.restores_at_start();
    h.is("look", "waiting", "login");
    t.core.restore_password(h.id, PASSWORD.into()).unwrap();
    idle(&t.core).await;
    h.is("check", "ready", "");
    t.is(&with_login(&t.good), "gone on");
    h.done(Core::undo_restore).await;
    t.is(&t.bad, "undone");

    let h = begin().await;
    h.done(Core::discard_restore).await;
    h.is("discard", "waiting", "login");
    // Nobody knows it any more.
    h.done(Core::discard_restore).await;
    h.is("discard", "discarded", "");
    let (m, file) = (h.row().message, h.row().hand.unwrap().file);
    assert!(
        m.contains("Without the password") && m.contains(&file),
        "{m}"
    );
    assert!(m.contains("wpshqn_"), "{m}");
    t.is(&t.bad, "thrown away");
}

#[tokio::test(flavor = "multi_thread")]
async fn two_databases_that_open_are_a_persons_choice() {
    let t = shop().await;
    t.s.fake(|f| {
        f.names = ["theirs", "wp"];
        f.opens = vec!["theirs", "wp"];
        f.outside = vec!["/srv/app"];
    });
    let h = Hand::new(&t).await;
    let name = t.core.backup_row(t.backup).unwrap().site_name;
    let second = t
        .core
        .start_restore_by_hand(t.backup, What::Everything, false, &name);
    assert_eq!(second.await.unwrap_err().to_string(), IN_THE_WAY);
    h.upload().await;
    let look = t.core.look_at_hand(h.id, None, None).await.unwrap();
    assert!(look.database.is_none() && look.error.is_empty());
    assert!(look.site.unwrap().opens && look.backup.unwrap().opens);
    assert_eq!(look.outside, ["/srv/app"]);
    assert!(t.core.confirm_restore(h.id, "theirs", "localhost").is_err());
    let which = Some("backup".to_owned());
    let look = t.core.look_at_hand(h.id, which, None).await.unwrap();
    assert_eq!(look.database.as_ref().unwrap().config, "backup");

    // It would go on, but nobody agreed.
    let going = "UPDATE restores SET state = 'stopped', waits = '' WHERE id = ?1";
    t.core.db(|c| c.execute(going, [h.id])).unwrap();
    h.done(Core::continue_restore).await;
    h.is("look", "waiting", "confirm");
    assert_eq!(h.row().message, "");

    // The password of one that isn't used is forgotten at once.
    let which = Some("typed".to_owned());
    let look = t.core.look_at_hand(h.id, which, typed(PASSWORD));
    look.await.unwrap();
    assert!(!t.core.backups.typed.lock().unwrap().is_empty());
    let which = Some("backup".to_owned());
    let look = t.core.look_at_hand(h.id, which, None).await.unwrap();
    assert!(t.core.backups.typed.lock().unwrap().is_empty());

    // Between the question and the answer the site names yet another one.
    t.s.fake(|f| f.names = ["theirs", "wp2"]);
    t.s.fake(|f| f.opens.push("wp2"));
    h.agree_to(look).await;
    h.is("look", "waiting", "confirm");
    assert!(
        h.row().message.contains("since you looked"),
        "{}",
        h.row().message
    );
    t.is(&t.bad, "not into another one");
    t.s.fake(|f| f.names = ["theirs", "wp"]);
    let which = Some("backup".to_owned());
    let look = t.core.look_at_hand(h.id, which, None).await.unwrap();
    h.agree_to(look).await;
    h.is("check", "ready", "");
    assert_eq!(now(&t.s).0["wp-config.php"].0, b"<?php // DB_PASSWORD");
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_database_brings_the_wp_config_it_needs() {
    let t = shop().await;
    t.s.fake(|f| f.config = Some("elsewhere"));
    let h = Hand::start(&t.s, &t.core, t.backup, What::Database).await;
    h.upload().await;
    h.agree().await;
    h.is("check", "ready", "");
    let mut want: Now = (t.bad.0.clone(), t.good.1.clone());
    want.0.insert(
        "wp-config.php".into(),
        (b"<?php // DB_PASSWORD".to_vec(), fake::NOW - 5000),
    );
    t.is(&want, "the database and its wp-config.php");
}

#[tokio::test(flavor = "multi_thread")]
async fn of_two_clicks_at_once_one_restore_begins() {
    let t = shop().await;
    let name = t.name();
    let start = || {
        t.core
            .start_restore_by_hand(t.backup, What::Files, false, &name)
    };
    // Both ask the site before either of them begins.
    let (one, two) = tokio::join!(start(), start());
    assert!(one.is_ok() != two.is_ok());
    let e = one.err().or(two.err()).unwrap().to_string();
    assert_eq!(e, IN_THE_WAY);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_backup_whose_site_is_gone_from_the_app_adds_it() {
    let t = shop().await;
    t.core.remove_site(t.s.id).await.unwrap();
    let look = t.core.look_at_restore(t.backup).await.unwrap();
    assert!(look.by_hand && look.reason.contains("isn't in WP Sites HQ"));
    let wrong = t
        .core
        .start_restore_by_hand(t.backup, What::Everything, false, "Another");
    assert!(wrong.await.is_err());
    assert!(t.core.sites().unwrap().is_empty(), "not before it is sure");
    let h = Hand::new(&t).await;
    let site = t.core.sites().unwrap().remove(0);
    assert!(site.never_signed_in() && site.sign_in_again && site.health == Health::Unknown);
    let b = t.core.backup_row(t.backup).unwrap();
    assert_eq!((b.site_id, &b.site_name), (Some(site.id), &site.name));
    h.upload().await;
    h.agree().await;
    h.is("check", "ready", "");
    t.is(&t.good, "restored");
}

#[tokio::test(flavor = "multi_thread")]
async fn older_backups_and_other_addresses_are_refused() {
    let (s, core) = Setup::new().await;
    s.fake(|f| f.layout = Value::Null);
    let older = made(&core, s.id).await;
    s.fake(|f| {
        f.layout = json!({ "address": "https://evil.example", "folders": { "config": "" } })
    });
    let other = made(&core, s.id).await;
    down(&s);
    let start = async |b: &Backup| {
        let name = b.site_name.clone();
        let r = core.start_restore_by_hand(b.id, What::Everything, false, &name);
        r.await.unwrap_err().to_string()
    };
    let look = core.look_at_restore(older.id).await.unwrap();
    assert!(look.by_hand && look.older);
    assert!(start(&older).await.contains("older plugin"));
    let e = core
        .look_at_restore(other.id)
        .await
        .unwrap_err()
        .to_string();
    assert!(e.contains("another address") && start(&other).await.contains("another address"));
    // Neither can a site that works be restored to it through this way.
    assert!(!core.restore_open(s.id));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_clock_a_day_ahead_would_end_the_file_at_once() {
    let t = shop().await;
    let real = jiff::Timestamp::now().as_second() - t.core.now();
    // This computer's clock is two hours, then two days behind the site's.
    t.s.pass(real - 2 * 3600);
    let look = t.core.look_at_restore(t.backup).await.unwrap();
    assert!((7100..7300).contains(&look.clock), "{}", look.clock);
    t.s.pass(2 * 3600);
    assert_eq!(t.core.look_at_restore(t.backup).await.unwrap().clock, 0);
    t.s.later(-2);
    let name = t.name();
    let start = t
        .core
        .start_restore_by_hand(t.backup, What::Everything, false, &name);
    let e = start.await.unwrap_err().to_string();
    assert!(e.contains("a day ahead"), "{e}");
}

/// Nobody comes back to it. Its file is called once more, so that it goes.
#[tokio::test(flavor = "multi_thread")]
async fn one_that_nobody_finishes_ends_with_its_day() {
    let t = shop().await;
    let saved = Hand::new(&t).await;
    saved.upload().await;
    let look = t.core.look_at_hand(saved.id, None, typed(PASSWORD));
    look.await.unwrap();
    t.core.backups.typed.lock().unwrap().clear();
    t.core.end_old_restores();
    idle(&t.core).await;
    saved.is("look", "waiting", "confirm");
    t.s.pass(86_400 - 200);
    t.core.end_old_restores();
    idle(&t.core).await;
    saved.is("look", "waiting", "confirm"); // Its password is gone: only its own end ends the file.
    t.s.pass(3600 + 200);
    t.core.end_old_restores();
    idle(&t.core).await;
    saved.is("discard", "discarded", "");
    assert!(saved.row().message.contains("only good for a day"));
    t.s.fake(|f| f.work = None);
    t.nothing_left();
    t.is(&t.bad, "never touched");

    // Its file was never uploaded, or not even saved.
    for save in [true, false] {
        let h = Hand::new(&t).await;
        let path = save.then(|| h.save().path);
        t.s.later(1);
        t.core.end_old_restores();
        idle(&t.core).await;
        h.is("discard", "discarded", "");
        assert!(path.is_none_or(|p| !Path::new(&p).exists()));
        assert!(!t.core.restore_open(t.s.id));
    }

    // One that is switched stays until a person decides, unless the site was well.
    let h = Hand::new(&t).await;
    h.upload().await;
    h.agree().await;
    t.s.later(3);
    t.core.end_old_restores();
    idle(&t.core).await;
    h.is("check", "ready", "");
    h.done(Core::undo_restore).await;
    h.is("discard", "undone", "");
    t.is(&t.bad, "days later");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_cant_delete_itself_is_named() {
    let t = shop().await;
    t.s.fake(|f| f.stuck = true);
    let h = Hand::new(&t).await;
    h.upload().await;
    let file = h.row().hand.unwrap().file;
    h.agree().await;
    h.done(Core::undo_restore).await;
    h.is("discard", "undone", "");
    let m = h.row().message;
    assert!(m.starts_with(&format!("Delete the file {file} ")), "{m}");
    t.is(&t.bad, "undone");

    // Somebody deleted it before: then nobody knows whether the rest is gone, and that is said.
    let h = Hand::new(&t).await;
    h.upload().await;
    h.agree().await;
    t.s.fake(|f| f.door = None);
    h.done(Core::keep_restore).await;
    h.is("keep", "kept", "");
    let r = h.row();
    assert!(
        r.message.contains("doesn't answer any more"),
        "{}",
        r.message
    );
}

/// Saved straight into the site's folder, the copy is the file the site runs: a site on this computer, or its folder as a drive.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_saved_into_the_sites_own_folder_stays_until_the_end() {
    for (press, ends) in [
        (
            Core::keep_restore as fn(&Arc<Core>, i64) -> Result<(), SiteError>,
            ("keep", "kept"),
        ),
        (Core::undo_restore, ("discard", "undone")),
    ] {
        let t = shop().await;
        let h = Hand::new(&t).await;
        let f = h.save();
        let there = f.path.clone();
        t.s.fake(|s| {
            s.upload(&f.name, &f.text);
            s.on_knock = Some(Box::new(move |_, _| match Path::new(&there).exists() {
                true => Knock::None,
                false => Knock::Status(404),
            }));
        });
        h.uploaded().await;
        h.agree().await;
        h.is("check", "ready", "");
        t.is(&t.good, "restored");
        h.done(press).await;
        h.is(ends.0, ends.1, "");
        assert_eq!(h.row().message, "");
        assert!(!Path::new(&f.path).exists());
    }

    // Thrown away before anything was sent.
    let t = shop().await;
    let h = Hand::new(&t).await;
    let f = h.save();
    t.s.fake(|s| s.upload(&f.name, &f.text));
    h.uploaded().await;
    h.done(Core::discard_restore).await;
    h.is("discard", "discarded", "");
    assert!(!Path::new(&f.path).exists());
}

/// The copy on this computer goes when the restore ends, but only while it is what the app wrote.
#[tokio::test(flavor = "multi_thread")]
async fn the_saved_copy_goes_only_if_it_is_still_ours() {
    let t = shop().await;
    let h = Hand::new(&t).await;
    let f = h.save();
    std::fs::write(&f.path, "somebody's own notes").unwrap();
    t.s.fake(|s| s.upload(&f.name, &f.text));
    h.uploaded().await;
    h.done(Core::discard_restore).await;
    h.is("discard", "discarded", "");
    assert_eq!(
        std::fs::read_to_string(&f.path).unwrap(),
        "somebody's own notes"
    );
    t.nothing_left();

    // One that is held stays, and nothing waits for it.
    let h = Hand::new(&t).await;
    let f = h.save();
    t.s.fake(|s| s.upload(&f.name, &f.text));
    store_tests::hold(Path::new(&f.path), 0, u32::MAX);
    h.uploaded().await;
    h.done(Core::discard_restore).await;
    h.is("discard", "discarded", "");
    assert!(Path::new(&f.path).exists());

    // A folder that isn't there: the one before stays good.
    let h = Hand::new(&t).await;
    let f = h.save();
    let new = t.core.new_restore_file(h.id).unwrap();
    let e = t
        .core
        .save_restore_file(h.id, &new, &h.folder.path().join("no"))
        .unwrap_err();
    assert!(e.to_string().contains("couldn't be saved"), "{e}");
    t.s.fake(|s| s.upload(&f.name, &f.text));
    h.uploaded().await;
    h.is("look", "waiting", "confirm");
}

#[tokio::test(flavor = "multi_thread")]
async fn each_question_waits_over_a_restart() {
    let t = shop().await;
    let h = Hand::new(&t).await;
    let was_at_it = |waits: &str| {
        let sql = "UPDATE restores SET state = 'running', waits = ?2 WHERE id = ?1";
        t.core.db(|c| c.execute(sql, params![h.id, waits])).unwrap();
        t.core.restores_at_start();
    };
    for waits in ["upload", "confirm", "login"] {
        was_at_it(waits);
        h.is("begin", "waiting", waits);
        assert!(t.core.restore_open(t.s.id));
    }
    was_at_it("");
    h.is("begin", "stopped", "");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_site_that_never_answers_is_not_waited_for_long() {
    let t = Shop::new().await;
    let patience = std::time::Duration::from_millis(300);
    t.core.backups.test.lock().unwrap().asked_for = Some(patience);
    let _go = t.s.site.hold("backup-start");
    let look = tokio::time::timeout(PATIENCE, t.core.look_at_restore(t.backup)).await;
    let look = look.expect("a person can go on").unwrap();
    assert!(look.by_hand, "with a file");
    assert_eq!(look.reason, "The site didn't answer within 2 minutes.");
}
