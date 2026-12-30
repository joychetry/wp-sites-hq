// SPDX-License-Identifier: GPL-3.0-or-later
//! What a person has backups leave out: in backups, and in the restores of those.
use super::fake::{Knock, Trick};
use super::hand_tests::{Hand, down};
use super::leave::LeaveOut;
use super::notes::Level;
use super::plan::{Every, Plan};
use super::restore::{LeftOut, What};
use super::restore_tests::{Now, Shop, now};
use super::run_tests::{Setup, idle, list_of, made};
use super::*;

pub(super) fn lists(types: &[&str], folders: &[&str]) -> LeaveOut {
    let all = |w: &[&str]| w.iter().map(|w| (*w).to_owned()).collect();
    LeaveOut {
        types: all(types),
        folders: all(folders),
    }
}

/// Files of the kinds that are left out, in all the places they can be.
fn fill(s: &Setup) {
    s.fake(|f| {
        f.put("wp-content/uploads/export.zip", vec![1; 5000]);
        f.put("wp-content/uploads/OLD.ZIP", vec![2; 300]);
        f.put("wp-content/plugins/shop/demo.zip", vec![3; 40]);
        f.put("wp-content/plugins/shop/shop.php", vec![4; 40]);
        f.put("wp-content/uploads/old/film.mov", vec![5; 9000]);
        f.put("wp-content/uploads/old/deep/note.php", vec![6; 90]);
        f.put("wp-content/uploads/old-2/kept.jpg", vec![7; 90]);
        // caf\xe9.zip
        f.put("b64:Y2Fm6S56aXA=", vec![8; 7]);
        f.folders = vec![
            "wp-content/uploads/old/deep",
            "wp-content/uploads/old",
            "wp-content/uploads/old-2",
            "wp-content/uploads",
        ];
    });
}

fn left_of(core: &Core, b: &Backup) -> Vec<String> {
    let mut all: Vec<_> = (list_of(core, b).1.left.into_iter())
        .map(|f| f.path)
        .collect();
    all.sort();
    all
}

const ZIPS: [&str; 4] = [
    "b64:Y2Fm6S56aXA=",
    "wp-content/plugins/shop/demo.zip",
    "wp-content/uploads/OLD.ZIP",
    "wp-content/uploads/export.zip",
];

#[tokio::test(flavor = "multi_thread")]
async fn a_backup_leaves_out_what_the_lists_say_and_says_so() {
    let (s, core) = Setup::new().await;
    let plain = made(&core, s.id).await;
    assert!(plain.notes.iter().all(|n| n.level != Level::Miss));
    fill(&s);
    s.fake(|f| {
        f.calls.clear();
        f.problems = vec![
            serde_json::json!({ "path": "wp-content/uploads/old/deep/elsewhere", "why": "link" }),
        ];
    });
    // Nobody chose anything: .zip files stay out, wherever they are and however they are written.
    let b = made(&core, s.id).await;
    assert_eq!((b.state.as_str(), b.files), ("complete", 35 + 4));
    assert_eq!(b.leave_out, lists(&[".zip"], &[]));
    assert_eq!(left_of(&core, &b), ZIPS);
    assert_eq!(b.bytes - plain.bytes, 40 + 9000 + 90 + 90);
    s.fake(|f| {
        let read = f.calls.iter().filter(|c| c.0 == "backup-read-files");
        let read: String = read.map(|c| c.1.to_string()).collect();
        assert!(!read.to_lowercase().contains(".zip") && !read.contains(ZIPS[0]));
    });
    let note = b
        .notes
        .iter()
        .find(|n| n.level == Level::Miss && n.title.contains("your lists"));
    let note = note.expect("never plain complete");
    assert_eq!(note.title, "Left out by your lists: 4 files, 5.2 KB");
    assert_eq!(note.names, [".zip: 4 files, 5.2 KB"]);
    // Of what is in it.
    core.check_backup(b.id).unwrap();
    idle(&core).await;
    assert!(!core.backup_row(b.id).unwrap().damaged);

    // A site's own lists count instead, not on top.
    let own = lists(&["MOV"], &["/wp-content/uploads/old/"]);
    let kept = core.set_leave_out_of(s.id, Some(&own)).unwrap();
    assert_eq!(kept, lists(&[".mov"], &["wp-content/uploads/old"]));
    s.later(1);
    let b = made(&core, s.id).await;
    let left = left_of(&core, &b);
    assert_eq!(
        left,
        [
            "wp-content/uploads/old/deep/note.php",
            "wp-content/uploads/old/film.mov"
        ]
    );
    let (_, list) = list_of(&core, &b);
    let folders: Vec<_> = list.folders.iter().map(|f| f.path.as_str()).collect();
    let want = [
        "wp-content",
        "nothing in it",
        "wp-content/uploads/old-2",
        "wp-content/uploads",
    ];
    assert_eq!(
        folders, want,
        "a folder that is left out isn't made again either"
    );
    assert!(
        list.missing.iter().all(|m| m.why != "link"),
        "nor is what is in it named twice"
    );
    assert!(
        b.notes
            .iter()
            .any(|n| n.names == ["wp-content/uploads/old: 2 files, 8.9 KB"])
    );
    let all = core.backups().unwrap();
    assert_eq!(all.leave_out, lists(&[".zip"], &[]));
    assert_eq!(all.leave_out_of[&s.id], kept);

    // And without them it goes by those of all sites again.
    core.set_leave_out(&lists(&[], &[])).unwrap();
    assert_eq!(core.set_leave_out_of(s.id, None).unwrap(), lists(&[], &[]));
    s.later(1);
    let b = made(&core, s.id).await;
    assert_eq!((b.files, left_of(&core, &b).len()), (35 + 8, 0));
    assert!(b.notes.iter().all(|n| !n.title.contains("your lists")));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_list_with_something_every_site_needs_is_not_taken() {
    let (s, core) = Setup::new().await;
    for bad in [
        lists(&["php"], &[]),
        lists(&["zip"], &["wp-content/plugins"]),
    ] {
        let said = core.set_leave_out(&bad).unwrap_err().to_string();
        assert!(said.contains("backups always have"), "{said}");
        assert!(core.set_leave_out_of(s.id, Some(&bad)).is_err());
    }
    let all = core.backups().unwrap();
    assert!(all.leave_out == lists(&[".zip"], &[]) && all.leave_out_of.is_empty());
    assert!(core.set_leave_out_of(99, Some(&lists(&[], &[]))).is_err());
}

/// A harmless name that is the site's own plugins folder there.
#[tokio::test(flavor = "multi_thread")]
async fn a_list_never_takes_a_needed_folder_from_a_site_that_has_it_elsewhere() {
    let (s, core) = Setup::new().await;
    s.fake(|f| {
        f.layout["folders"]["plugins"] = "add-ons".into();
        f.put("add-ons/one/one.php", vec![1; 9]);
        f.put("wp-content/uploads/a.zip", vec![1; 9]);
    });
    core.set_leave_out(&lists(&["zip"], &["add-ons"])).unwrap();
    let b = made(&core, s.id).await;
    assert_eq!(left_of(&core, &b), ["wp-content/uploads/a.zip"]);
    let note = b.notes.iter().find(|n| n.title.contains("in every backup"));
    assert_eq!(note.unwrap().names, ["add-ons"]);
}

/// By hand, on a schedule and before an update, stopped, continued and taken up at a start: always the lists of its beginning.
#[tokio::test(flavor = "multi_thread")]
async fn every_backup_keeps_the_lists_it_was_begun_with() {
    let (s, core) = Setup::new().await;
    fill(&s);
    s.stop_at(&core, 3, 0);
    let b = made(&core, s.id).await;
    assert_eq!(b.state, "stopped");
    core.set_leave_out(&lists(&["mov"], &[])).unwrap();
    core.set_leave_out_of(s.id, Some(&lists(&[], &["wp-content/uploads"])))
        .unwrap();
    s.before(|_, _, _| Trick::None);
    let look = core.look_at_backup(s.id).await.unwrap();
    assert!(look.goes_on && look.leave_out == lists(&[".zip"], &[]));
    // The next day it counts as that day's, and is still the same backup.
    s.later(2);
    let again = made(&core, s.id).await;
    assert_eq!((again.id, again.state.as_str()), (b.id, "complete"));
    assert_eq!(left_of(&core, &again), ZIPS);

    // Taken up at a start of the app.
    core.set_leave_out_of(s.id, None).unwrap();
    s.stop_at(&core, 3, 0);
    let b = made(&core, s.id).await;
    core.db(|c| c.execute("UPDATE backups SET state = 'running' WHERE id = ?1", [b.id]))
        .unwrap();
    core.set_leave_out(&lists(&["jpg"], &[])).unwrap();
    s.before(|_, _, _| Trick::None);
    core.resume_backups();
    idle(&core).await;
    let b = core.backup_row(b.id).unwrap();
    assert_eq!(b.state, "complete");
    assert_eq!(left_of(&core, &b), ["wp-content/uploads/old/film.mov"]);

    core.set_leave_out(&lists(&["zip"], &[])).unwrap();
    s.later(2);
    core.backup_before(s.id).await.unwrap();
    let newest = |core: &Core| core.db(|c| select(c, "1", [])).unwrap().remove(0);
    let b = newest(&core);
    assert_eq!(
        (b.why.as_str(), left_of(&core, &b)),
        ("update", ZIPS.map(String::from).to_vec())
    );

    let nightly = Plan {
        every: Every::Day,
        hour: 2,
        weekday: 1,
    };
    core.set_backup_plan(s.id, nightly, 0).unwrap();
    core.set_leave_out_of(s.id, Some(&lists(&["mov"], &[])))
        .unwrap();
    s.later(1);
    core.run_backup_schedule();
    idle(&core).await;
    let b = newest(&core);
    assert_eq!((b.why.as_str(), left_of(&core, &b).len()), ("schedule", 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_look_answers_for_other_lists_without_asking_the_site() {
    let (s, core) = Setup::new().await;
    fill(&s);
    let e = core.look_again(s.id).unwrap_err().to_string();
    assert!(e.contains("too old"), "{e}");
    let look = core.look_at_backup(s.id).await.unwrap();
    assert!(!look.goes_on);
    assert_eq!(
        (look.files, look.left.files, look.left.bytes),
        (39, 4, 5347)
    );
    assert_eq!((look.zips, look.zip_bytes), (2, 5300));
    let first = &look.biggest[0];
    assert_eq!((&*first.entry, first.files), ("wp-content/uploads", 31 + 3));
    assert!(
        look.biggest
            .iter()
            .any(|b| b.entry == "wp-content/uploads/old")
    );

    s.fake(|f| f.calls.clear());
    core.set_leave_out_of(s.id, Some(&lists(&[], &["wp-content/uploads/old"])))
        .unwrap();
    let other = core.look_again(s.id).unwrap();
    assert_eq!(
        (other.files, other.left.files, other.left.bytes),
        (41, 2, 9090)
    );
    assert_eq!(other.left.by[0].entry, "wp-content/uploads/old");
    assert_eq!((other.zips, other.bytes), (2, look.bytes + 5347 - 9090));
    assert!(
        other
            .biggest
            .iter()
            .all(|b| b.entry != "wp-content/uploads/old")
    );
    assert!(other.least <= other.most);
    s.fake(|f| assert!(f.calls.is_empty(), "nothing was asked"));
    // What it listed is still good for the backup, by the lists of now.
    let b = made(&core, s.id).await;
    assert_eq!((b.files, left_of(&core, &b).len()), (41, 2));
    s.fake(|f| assert_eq!(f.count("backup-list-files"), 3, "only the list at its end"));

    core.look_at_backup(s.id).await.unwrap();
    s.pass(run::LISTED_FOR + 1);
    assert!(core.look_again(s.id).is_err());
}

/// Said once for each site, of its first backup: before it or, if nobody was told then, after it.
#[tokio::test(flavor = "multi_thread")]
async fn zips_in_the_uploads_are_named_once() {
    let hint = |core: &Core, id| {
        let all = core.backups().unwrap().zip_hints;
        all.get(&id).map(|z| (z.files, z.bytes))
    };
    let (s, core) = Setup::new().await;
    fill(&s);
    assert_eq!(hint(&core, s.id), None);
    made(&core, s.id).await;
    // Not the one of a plugin.
    assert_eq!(hint(&core, s.id), Some((2, 5300)));
    core.zips_said(s.id).unwrap();
    assert_eq!(hint(&core, s.id), Some((0, 0)));
    s.fake(|f| f.put("wp-content/uploads/more.zip", vec![1; 9]));
    s.later(1);
    made(&core, s.id).await;
    assert_eq!(hint(&core, s.id), Some((0, 0)));

    // Told before it began, .zip files taken in, or their folder left out by the person: then there is nothing to say after it.
    for case in 0..3 {
        let (s, core) = Setup::new().await;
        fill(&s);
        match case {
            0 => core.zips_said(s.id).unwrap(),
            1 => _ = core.set_leave_out(&lists(&["mov"], &[])).unwrap(),
            _ => {
                _ = core
                    .set_leave_out(&lists(&["zip"], &["wp-content/uploads"]))
                    .unwrap()
            }
        }
        made(&core, s.id).await;
        assert_eq!(hint(&core, s.id), Some((0, 0)), "{case}");
    }
}

/// Picked from the newest finished backup on the disk, by the lists of today.
#[tokio::test(flavor = "multi_thread")]
async fn folders_are_picked_from_the_newest_backup_without_asking_the_site() {
    let (s, core) = Setup::new().await;
    fill(&s);
    let of = |core: &Core| {
        let big = core.big_folders(s.id).unwrap();
        let all = big.folders.into_iter().map(|f| (f.entry, f.files, f.bytes));
        (big.started_at, all.collect::<Vec<_>>())
    };
    let none = core.big_folders(s.id).unwrap_err().to_string();
    assert_eq!(none, "This site has no finished backup yet.");
    let first = made(&core, s.id).await;
    // What a later one that didn't finish has seen doesn't count.
    s.later(1);
    s.stop_at(&core, 3, 0);
    let second = made(&core, s.id).await;
    assert_eq!(second.state, "stopped");
    s.before(|_, _, _| Trick::None);
    let (at, all) = of(&core);
    assert_eq!(at, first.started_at);
    let old = ("wp-content/uploads/old".to_owned(), 2, 9090);
    assert!(all.contains(&old), "{all:?}");
    let uploads = |all: &[(String, u64, u64)]| {
        let one = all.iter().find(|f| f.0 == "wp-content/uploads");
        one.map(|f| f.2)
    };
    let before = uploads(&all).unwrap();

    // One on the list isn't offered, nor what is in it, and it is off the size of the one it is in.
    let own = lists(&["zip"], &["wp-content/uploads/old"]);
    core.set_leave_out_of(s.id, Some(&own)).unwrap();
    let (_, all) = of(&core);
    assert!(
        !all.iter()
            .any(|f| f.0.starts_with(&old.0) && f.0 != "wp-content/uploads/old-2"),
        "{all:?}"
    );
    assert_eq!(uploads(&all), Some(before - 9090));
    // Off the list again, what the backup left out counts too.
    core.set_leave_out_of(s.id, Some(&lists(&[], &[]))).unwrap();
    assert_eq!(uploads(&of(&core).1), Some(before + 5300));

    s.fake(|f| assert!(f.calls.is_empty(), "the site was asked"));
    // Its disk isn't there.
    let folder = core.backup_row(first.id).unwrap().folder;
    std::fs::rename(&folder, format!("{folder}-away")).unwrap();
    assert!(core.big_folders(s.id).is_err());
}

/// Only the window gets at them: no request of an agent, the CLI or another program changes or shows them.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_but_the_window_gets_at_the_lists() {
    let (s, core) = Setup::new().await;
    core.set_leave_out(&lists(&["zebra"], &[])).unwrap();
    core.set_leave_out_of(
        s.id,
        Some(&lists(&["zebra"], &["wp-content/uploads/zebras"])),
    )
    .unwrap();
    let kept = core.backups().unwrap();
    let mut said = vec![serde_json::to_string(&core.activity_log(None).unwrap()).unwrap()];
    assert!(said[0].contains("Changed what backups leave out"));
    said.push(core.export(false).unwrap());
    for method in crate::ipc::SOCKET_METHODS.iter().chain(&[
        "backups_leave_out",
        "backup_leave_out",
        "backup.leave_out",
        "backups.leave_out",
        "backup_look_again",
        "backup_zips_said",
        "backup_big_folders",
        "backup_left",
        "backup_left_save",
        "settings.set",
    ]) {
        if method.contains("shutdown") {
            continue;
        }
        let site = &s.site.url;
        for params in [
            serde_json::json!({ "id": s.id, "lists": { "types": [], "folders": [] } }),
            serde_json::json!({ "site": site, "tool": "backup-leave-out", "args": { "types": ["jpg"] } }),
        ] {
            let got = crate::ipc::call(&core.home, method, params).await;
            assert!(got.is_err() || !method.contains("backup"), "{method}");
            said.push(got.map_or_else(|e| e.to_string(), |v| v.to_string()));
        }
    }
    for tool in ["backup-leave-out", "backup leave out", "backups-leave-out"] {
        let args = serde_json::json!({ "types": ["jpg"] });
        let e = core.agent_call(&s.site.url, tool, args).await.unwrap_err();
        said.push(e.to_string());
    }
    for text in said {
        assert!(!text.contains("zebra"), "{text}");
    }
    let now = core.backups().unwrap();
    assert_eq!(
        (now.leave_out, now.leave_out_of),
        (kept.leave_out, kept.leave_out_of)
    );
}

/// A backup that was stopped before there were lists goes on without any, and a new one has the usual ones.
#[tokio::test(flavor = "multi_thread")]
async fn a_backup_stopped_by_an_older_app_goes_on_without_lists() {
    let (s, core) = Setup::new().await;
    fill(&s);
    s.stop_at(&core, 3, 0);
    let id = made(&core, s.id).await.id;
    core.finish().await;
    drop(core);
    // As the app before this one left it.
    let c = Connection::open(crate::paths::database(s.home.path())).unwrap();
    c.execute_batch(
        "DROP TABLE backup_leave_out; DROP TABLE backup_zip_hints; DROP TABLE backup_gone; ALTER TABLE backups DROP COLUMN leave_out; ALTER TABLE restores DROP COLUMN left_out; ALTER TABLE restores DROP COLUMN open_folders;
         UPDATE settings SET value = json_remove(value, '$.leave_out') WHERE key = 'backups'; PRAGMA user_version = 26;",
    )
    .unwrap();
    drop(c);
    s.before(|_, _, _| Trick::None);
    let core = s.start().await;
    let b = core.backup_row(id).unwrap();
    assert!(b.state == "stopped" && b.leave_out == LeaveOut::default());
    let b = made(&core, s.id).await;
    assert_eq!((b.id, b.state.as_str(), b.files), (id, "complete", 43));
    assert!(left_of(&core, &b).is_empty());
    s.later(1);
    let b = made(&core, s.id).await;
    assert_eq!(
        (b.files, left_of(&core, &b)),
        (39, ZIPS.map(String::from).to_vec())
    );
}

/// The lists are in the backup itself, so another computer knows them too. Another app's list without them is an old one.
#[tokio::test(flavor = "multi_thread")]
async fn the_lists_go_with_the_backup_folder() {
    let (s, core) = Setup::new().await;
    fill(&s);
    let b = made(&core, s.id).await;
    core.db(|c| c.execute("UPDATE backups SET leave_out = '{}'", []))
        .unwrap();
    let key = core.recovery_key().unwrap();
    let root = core.backup_root().unwrap().0;
    core.db(|c| c.execute("DELETE FROM backups", [])).unwrap();
    core.open_backup_folder(&root, Some(&key)).unwrap();
    core.take_over_backups().unwrap();
    let all: Vec<Backup> = core.backups().unwrap().backups;
    assert_eq!(all[0].leave_out, b.leave_out);
    assert!(all[0].notes.iter().any(|n| n.title.contains("your lists")));
    let mut old = serde_json::to_value(list_of(&core, &b).1).unwrap();
    for new in ["leave_out", "left"] {
        old.as_object_mut().unwrap().remove(new).unwrap();
    }
    let old: store::List = serde_json::from_value(old).unwrap();
    assert!(old.left.is_empty() && old.leave_out == LeaveOut::default());
}

// --- Restores

/// A backup by these lists of a site that got and lost files since, some of which the backup left out.
async fn shop() -> Shop {
    let (s, core) = Setup::new().await;
    fill(&s);
    core.set_leave_out(&lists(&["zip"], &["wp-content/uploads/old"]))
        .unwrap();
    let backup = made(&core, s.id).await.id;
    let good = now(&s);
    s.fake(|f| {
        f.now += 100;
        f.files.remove("wp-content/uploads/export.zip");
        f.write("wp-content/uploads/OLD.ZIP", b"another one".to_vec());
        f.write(
            "wp-content/uploads/old/deep/more.php",
            b"since then".to_vec(),
        );
        f.write(
            "wp-content/plugins/shop/shop.php",
            b"<?php broken();".to_vec(),
        );
        f.write("wp-content/plugins/new/new.php", b"<?php".to_vec());
        f.write(
            "wp-content/plugins/new/data/Dump.Zip",
            b"months of work".to_vec(),
        );
        f.write("wp-content/plugins/evil/evil.php", b"<?php".to_vec());
        f.files.remove("wp-content/uploads/old-2/kept.jpg");
        f.folders.extend([
            "wp-content/plugins/new",
            "wp-content/plugins/new/data",
            "wp-content/plugins/evil",
        ]);
    });
    let bad = now(&s);
    // What the backup has as it was, what the lists leave out as it is.
    let mut want = good;
    want.0.remove("wp-content/uploads/export.zip").unwrap();
    for path in [
        "wp-content/uploads/OLD.ZIP",
        "wp-content/uploads/old/deep/more.php",
        "wp-content/plugins/new/data/Dump.Zip",
    ] {
        want.0.insert(path.into(), bad.0[path].clone());
    }
    Shop {
        s,
        core,
        backup,
        good: want,
        bad,
    }
}

/// So many were left out, one of them isn't on the site any more.
const LEFT: LeftOut = LeftOut {
    files: 6,
    bytes: 5000 + 300 + 40 + 7 + 9000 + 90,
    gone: Some(1),
    gone_bytes: Some(5000),
};

#[tokio::test(flavor = "multi_thread")]
async fn a_restore_leaves_what_the_lists_left_out_where_it_is() {
    let t = shop().await;
    let look = t.core.look_at_restore(t.backup).await.unwrap();
    assert_eq!(look.left_out, Some(LEFT));
    // Whatever the lists say today: none, or one that names what is in the backup.
    for today in [
        lists(&[], &[]),
        lists(&["jpg"], &["wp-content/plugins/shop"]),
    ] {
        t.core.set_leave_out(&today).unwrap();
        let id = t.begun().await;
        assert_eq!(t.row(id).state, "ready", "{}", t.row(id).message);
        t.is(&t.good, "restored");
        assert_eq!(t.row(id).left_out, Some(LEFT));
        t.core.undo_restore(id).unwrap();
        idle(&t.core).await;
        t.is(&t.bad, "undone");
        t.nothing_left();
    }
    let id = t.begun().await;
    t.core.keep_restore(id).unwrap();
    idle(&t.core).await;
    t.is(&t.good, "kept");

    // Only the database: nothing of it is about files.
    let id = t
        .core
        .start_restore(t.backup, What::Database, false, &t.name())
        .unwrap();
    idle(&t.core).await;
    assert_eq!(
        (t.row(id).state.as_str(), t.row(id).left_out.clone()),
        ("ready", None)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn by_hand_too_and_on_an_emptied_site() {
    let t = shop().await;
    t.core.set_leave_out(&lists(&[], &[])).unwrap();
    down(&t.s);
    assert_eq!(
        t.core
            .look_at_restore(t.backup)
            .await
            .unwrap()
            .left_out
            .unwrap()
            .gone,
        None
    );
    let h = Hand::start(&t.s, &t.core, t.backup, What::Everything).await;
    h.upload().await;
    let look = t.core.look_at_hand(h.id, None, None).await.unwrap();
    assert_eq!(look.left_out, Some(LEFT));
    h.agree_to(look).await;
    assert_eq!(h.row().step, "check", "{}", h.row().message);
    t.is(&t.good, "restored");
    assert_eq!(h.row().left_out, Some(LEFT));
    h.done(Core::undo_restore).await;
    t.is(&t.bad, "undone");

    t.s.fake(|f| {
        f.files.clear();
        f.folders.clear();
    });
    let h = Hand::start(&t.s, &t.core, t.backup, What::Files).await;
    h.upload().await;
    let look = t.core.look_at_hand(h.id, None, None).await.unwrap();
    let all = LeftOut {
        gone: Some(LEFT.files),
        gone_bytes: Some(LEFT.bytes),
        ..LEFT
    };
    assert_eq!(look.left_out, Some(all.clone()));
    let gone = t.core.left_out_of_backup(t.backup, 0, true).unwrap();
    assert_eq!(gone.total as u64, LEFT.files);
    h.agree_to(look).await;
    h.done(Core::keep_restore).await;
    assert_eq!(
        (h.row().state.as_str(), h.row().left_out.clone()),
        ("kept", Some(all))
    );
    let there = now(&t.s).0;
    assert!(there.contains_key("wp-content/plugins/shop/shop.php"));
    assert!(
        there
            .keys()
            .all(|p| !p.ends_with(".zip") && !p.contains("/old/"))
    );
}

const DENY: &str = "deny from all";
const EVIL: &str = "deny from all\nAddType application/x-httpd-php .zip";

/// Files that keep visitors out, in folders that stay only for a .zip, and in one that the backup has. What is there after a
/// restore is in `good`.
async fn guarded() -> Shop {
    let mut t = shop().await;
    let new = "wp-content/plugins/new";
    let all = [
        (format!("{new}/data/.htaccess"), DENY, true),
        (
            format!("{new}/data/index.php"),
            "<?php\n// Silence is golden.\n",
            true,
        ),
        (format!("{new}/data/index.html"), "", true),
        (format!("{new}/data/.user.ini"), "", false),
        // Above it, up to the first folder that the backup has.
        (
            format!("{new}/.htaccess"),
            "Order deny,allow\nDeny from all\n",
            true,
        ),
        // Only a list of the folder is what this one could have kept from anybody.
        (format!("{new}/index.php"), "<?php // mine", false),
        (format!("{new}/evil/.htaccess"), EVIL, false),
        (
            format!("{new}/evil/index.php"),
            "<?php // Silence is golden?",
            false,
        ),
        (format!("{new}/byte/.htaccess"), "deny from al1", false),
        (format!("{new}/byte/Web.config"), "<configuration/>", false),
        (format!("{new}/goes/.htaccess"), EVIL, false),
        ("wp-content/plugins/.htaccess".into(), DENY, false),
    ];
    let zips = [format!("{new}/evil/a.zip"), format!("{new}/byte/a.zip")];
    t.s.fake(|f| {
        for (path, text, _) in &all {
            f.write(path, text.as_bytes().to_vec());
        }
        for path in &zips {
            f.write(path, b"zip".to_vec());
        }
        f.folders.extend([
            "wp-content/plugins/new/evil",
            "wp-content/plugins/new/byte",
            "wp-content/plugins/new/goes",
        ]);
    });
    t.bad = now(&t.s);
    let stays = all.iter().filter(|(_, _, stays)| *stays).map(|a| &a.0);
    for path in stays.chain(&zips) {
        t.good.0.insert(path.clone(), t.bad.0[path].clone());
    }
    t
}

/// The first one is in the backup, without a guard, and got .zip files since.
const OPEN: [&str; 3] = [
    "wp-content/plugins",
    "wp-content/plugins/new/byte",
    "wp-content/plugins/new/evil",
];

#[tokio::test(flavor = "multi_thread")]
async fn what_only_refuses_everybody_stays_with_what_the_lists_left_out() {
    let t = guarded().await;
    let id = t.begun().await;
    assert_eq!(t.row(id).state, "ready", "{}", t.row(id).message);
    t.is(&t.good, "restored");
    assert_eq!(t.row(id).open_folders, OPEN);
    t.core.undo_restore(id).unwrap();
    idle(&t.core).await;
    t.is(&t.bad, "undone");
    assert!(t.row(id).open_folders.is_empty(), "they are back");

    // Through a file it is the same.
    down(&t.s);
    let h = Hand::start(&t.s, &t.core, t.backup, What::Files).await;
    h.upload().await;
    let look = t.core.look_at_hand(h.id, None, None).await.unwrap();
    assert!(h.row().open_folders.is_empty(), "nothing is gone yet");
    h.agree_to(look).await;
    t.is(&t.good, "by hand");
    h.done(Core::keep_restore).await;
    assert_eq!(h.row().open_folders, OPEN);
}

/// The site has nothing else to change: only then it isn't listed again for another reason.
#[tokio::test(flavor = "multi_thread")]
async fn one_that_is_changed_while_a_restore_is_sent_goes() {
    let t = shop().await;
    let id = t.begun().await;
    t.core.keep_restore(id).unwrap();
    idle(&t.core).await;
    let path = "wp-content/plugins/new/data/.htaccess";
    let clean = now(&t.s);
    t.s.fake(|f| {
        f.folders.retain(|p| !p.ends_with("/evil"));
        f.write(path, DENY.into());
        let mut once = true;
        f.on_knock = Some(Box::new(move |f, ask| {
            let now = ask["do"] == "put" && ask["items"][0]["id"] == "tables";
            if now && std::mem::take(&mut once) {
                f.write(path, EVIL.into());
            }
            Knock::None
        }));
    });
    let id = t.begun().await;
    assert_eq!(t.row(id).state, "ready", "{}", t.row(id).message);
    assert_eq!(t.row(id).open_folders, ["wp-content/plugins/new/data"]);
    t.is(&clean, "it is gone");
}

/// Put there while the restore is sent, or while it waits at the last step before the switch.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_comes_while_a_restore_is_sent_stays() {
    for wait in [false, true] {
        let t = shop().await;
        let came = |mut n: Now| {
            n.0.insert(
                "wp-content/plugins/evil/a/late.zip".into(),
                (b"late".to_vec(), super::fake::NOW + 100),
            );
            n
        };
        t.s.fake(|f| {
            let mut once = true;
            f.on_knock = Some(Box::new(move |f, ask| {
                let now = match wait {
                    true => ask["do"] == "switch",
                    false => ask["do"] == "put" && ask["items"][0]["id"] == "tables",
                };
                if !(now && std::mem::take(&mut once)) {
                    return Knock::None;
                }
                f.write("wp-content/plugins/evil/a/late.zip", b"late".to_vec());
                f.folders.push("wp-content/plugins/evil/a");
                match wait {
                    true => Knock::Error("updating", ""),
                    false => Knock::None,
                }
            }));
        });
        let id = t.begun().await;
        if wait {
            assert_eq!(t.state(id), ("load".into(), "stopped".into()));
            t.is(&came(t.bad.clone()), "not yet");
            // As if it ended right after it was written down that it switches now.
            t.core
                .db(|c| c.execute("UPDATE restores SET step = 'switch'", []))
                .unwrap();
            t.core.continue_restore(id).unwrap();
            idle(&t.core).await;
        }
        assert_eq!(t.row(id).state, "ready", "{}", t.row(id).message);
        t.is(&came(t.good.clone()), "restored");
        t.core.undo_restore(id).unwrap();
        idle(&t.core).await;
        t.is(&came(t.bad.clone()), "undone");
    }
}

/// The site only lacks a file of the backup, so nothing was going to be taken away.
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_that_comes_in_the_place_of_a_file_is_seen_before_the_switch() {
    let (s, core) = Setup::new().await;
    let backup = made(&core, s.id).await.id;
    let good = now(&s);
    s.fake(|f| {
        f.files.remove("empty.txt");
        let mut once = true;
        f.on_knock = Some(Box::new(move |f, ask| {
            let now = ask["do"] == "put" && ask["items"][0]["id"] == "tables";
            if now && std::mem::take(&mut once) {
                f.write("empty.txt/late.zip", b"late".to_vec());
                f.folders.push("empty.txt");
            }
            Knock::None
        }));
    });
    let bad = now(&s);
    let t = Shop {
        s,
        core,
        backup,
        good,
        bad,
    };
    let id = t.begun().await;
    let r = t.row(id);
    assert_eq!(r.state, "failed", "{}", r.message);
    assert!(r.message.contains("empty.txt/late.zip"), "{}", r.message);
    t.s.fake(|f| assert_eq!(f.files["empty.txt/late.zip"].data, b"late"));
}

/// Its files would be on the server still, but not on the site.
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_that_was_moved_away_is_not_put_back_without_what_was_left_out() {
    let (s, core) = Setup::new().await;
    fill(&s);
    s.fake(|f| f.folders.push("wp-content/plugins"));
    let backup = made(&core, s.id).await.id;
    core.set_leave_out(&lists(&[], &[])).unwrap();
    let whole = made(&core, s.id).await.id;
    let good = now(&s);
    s.fake(|f| {
        f.linked = Some("plugins");
        f.folders.retain(|p| !p.starts_with("wp-content/plugins"));
        f.files.retain(|p, _| !p.starts_with("wp-content/plugins"));
    });
    let bad = now(&s);
    let t = Shop {
        s,
        core,
        backup,
        good,
        bad,
    };
    let id = t.begun().await;
    let r = t.row(id);
    assert_eq!(r.state, "failed", "{}", r.message);
    let said = "wp-content/plugins is in another place on the server now";
    assert!(r.message.contains(said), "{}", r.message);
    t.is(&t.bad, "refused");
    // Nothing is missing in a backup without lists.
    let t = Shop { backup: whole, ..t };
    let id = t.begun().await;
    assert_eq!(t.row(id).state, "ready", "{}", t.row(id).message);
    t.is(&t.good, "restored");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restore_that_would_take_what_was_left_out_changes_nothing() {
    let t = shop().await;
    t.s.fake(|f| {
        f.files.remove("wp-content/plugins/shop/shop.php");
        f.write("wp-content/plugins/shop/shop.php/export.zip", b"x".to_vec());
        f.folders.push("wp-content/plugins/shop/shop.php");
    });
    let bad = now(&t.s);
    let id = t.begun().await;
    let r = t.row(id);
    assert_eq!(r.state, "failed");
    for part in [
        "wp-content/plugins/shop/shop.php is a file in the backup",
        "export.zip",
        "Nothing was changed",
    ] {
        assert!(r.message.contains(part), "{}", r.message);
    }
    t.is(&bad, "refused");
    t.nothing_left();
    t.s.fake(|f| {
        assert!(
            f.knocks.iter().all(|k| k != "put"),
            "said before anything is sent"
        )
    });
    // It has nothing to do with the database.
    let id = t
        .core
        .start_restore(t.backup, What::Database, false, &t.name())
        .unwrap();
    idle(&t.core).await;
    assert_eq!(t.row(id).state, "ready", "{}", t.row(id).message);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_names_of_what_was_left_out_can_be_read_and_saved() {
    let t = shop().await;
    let page = t.core.left_out_of_backup(t.backup, 0, false).unwrap();
    let names: Vec<_> = page
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.bytes))
        .collect();
    assert_eq!((page.total, names.len()), (6, 6));
    assert!(
        names.contains(&("wp-content/uploads/export.zip", 5000))
            && names.contains(&("caf\u{fffd}.zip", 7))
    );
    let rest = t.core.left_out_of_backup(t.backup, 5, false).unwrap();
    assert_eq!((rest.total, rest.files.len()), (6, 1));
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("names.txt");
    t.core.save_left_out(t.backup, false, &file).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert_eq!(text.lines().count(), 6);
    assert!(
        text.contains("wp-content/uploads/export.zip (4.9 KB)\n"),
        "{text}"
    );
    assert!(
        t.core
            .save_left_out(t.backup, false, folder.path())
            .is_err()
    );

    // Those that won't come back have a list of their own, once somebody counted them.
    assert!(t.core.left_out_of_backup(t.backup, 0, true).is_err());
    t.core.look_at_restore(t.backup).await.unwrap();
    let gone = t.core.left_out_of_backup(t.backup, 0, true).unwrap();
    assert_eq!(gone.total, 1);
    assert_eq!(gone.files[0].path, "wp-content/uploads/export.zip");
    t.core.save_left_out(t.backup, true, &file).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert_eq!(text, "wp-content/uploads/export.zip (4.9 KB)\n");
    // The restore counts again, by what is on the site then.
    t.s.fake(|f| {
        f.files.remove("wp-content/uploads/OLD.ZIP");
    });
    let id = t.begun().await;
    let gone = t.core.left_out_of_backup(t.backup, 0, true).unwrap();
    assert_eq!(gone.total, 2);
    t.core.keep_restore(id).unwrap();
    idle(&t.core).await;

    // Too many to ask for each: the restore finds out.
    t.s.fake(|f| {
        for n in 0..2001 {
            f.put(&format!("wp-content/uploads/{n}.zip"), vec![0; 2]);
        }
    });
    t.s.later(1);
    let many = made(&t.core, t.s.id).await.id;
    let left = t
        .core
        .look_at_restore(many)
        .await
        .unwrap()
        .left_out
        .unwrap();
    assert_eq!((left.files, left.gone), (2001 + 6, None));
}
