// SPDX-License-Identifier: GPL-3.0-or-later
//! The backup folder: moved, away, and opened on another computer.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::keys::BackupKey;
use super::run_tests::{Setup, contents, idle, made, on_site};
use super::store::{List, SiteStore};
use super::*;

fn site_folders(root: &Path) -> Vec<PathBuf> {
    let all = std::fs::read_dir(root).into_iter().flatten().flatten();
    all.map(|e| e.path())
        .filter(|p| p.join("about.json").exists())
        .collect()
}

/// A start after the app was killed: what a move left is put right first.
async fn again(s: &Setup) -> Arc<Core> {
    let core = s.start().await;
    core.after_a_move();
    idle(&core).await;
    core
}

#[tokio::test(flavor = "multi_thread")]
async fn killed_anywhere_a_move_leaves_one_whole_folder() {
    let (s, mut core) = Setup::small().await;
    let want = on_site(&s);
    let first = made(&core, s.id).await;
    let second = made(&core, s.id).await;
    core.keep_backup(first.id, true).unwrap();
    let disk = tempfile::tempdir().unwrap();
    let places = [disk.path().join("one"), disk.path().join("two")];
    let (mut kills, mut undone, mut finished) = (0, 0, 0);
    for step in 1.. {
        let was = core.backup_root().unwrap().0;
        // To and fro: a folder it left must take the backups again.
        let picked = places.iter().find(|p| **p != was).unwrap();
        std::fs::create_dir_all(picked).unwrap();
        core.backups.test.lock().unwrap().die_after = Some(step);
        core.set_backup_folder(picked).unwrap();
        idle(&core).await;
        let left = core.backups.test.lock().unwrap().die_after;
        // Its thread lets go of the app a moment after it says so.
        while Arc::strong_count(&core) > 1 {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        drop(core);
        core = again(&s).await;
        let now = core.backup_root().unwrap().0;
        let other = if now == was { picked } else { &was };
        assert!(store::root_ready(&now), "step {step}");
        assert_eq!(site_folders(&now).len(), 1, "step {step}");
        assert!(
            site_folders(other).is_empty() && !store::root_ready(other),
            "step {step}: {other:?}"
        );
        let set = core.db(settings).unwrap();
        assert!(set.moving.is_none() && set.leaving.is_none(), "step {step}");
        for id in [first.id, second.id] {
            let b = core.backup_row(id).unwrap();
            assert_eq!(Path::new(&b.folder).parent(), Some(&*now));
            assert_eq!(contents(&core, &b), want, "step {step}");
        }
        if left != Some(0) {
            break;
        }
        kills += 1;
        if now == was {
            undone += 1
        } else {
            finished += 1
        }
    }
    assert!(
        kills > 10 && undone > 5 && finished > 1,
        "{kills} {undone} {finished}"
    );
    // It goes on there, and the mark went along.
    let third = made(&core, s.id).await;
    assert_eq!(
        (third.state.as_str(), &third.folder),
        ("complete", &core.backup_row(1).unwrap().folder)
    );
    assert!(core.open_store(&third).unwrap().is_kept(&first.list));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_move_goes_nowhere_it_should_not() {
    let (s, core) = Setup::small().await;
    let b = made(&core, s.id).await;
    let root = core.backup_root().unwrap().0;
    let no = |p: &Path| core.set_backup_folder(p).unwrap_err().to_string();
    assert!(no(&root).contains("already"));
    let inside = Path::new(&b.folder).join("new");
    std::fs::create_dir(&inside).unwrap();
    assert!(no(&inside).contains("inside the backup folder"));
    #[cfg(unix)]
    {
        let link = core.home.join("link");
        std::os::unix::fs::symlink(&inside, &link).unwrap();
        assert!(no(&link).contains("inside the backup folder"));
    }
    std::fs::remove_dir(&inside).unwrap();
    assert!(
        no(&core.home.join("nowhere")).contains("isn't there")
            || !core.home.join("nowhere").exists()
    );
    // A person's folder gets one inside it, and nothing of theirs is touched.
    let theirs = tempfile::tempdir().unwrap();
    std::fs::write(theirs.path().join("photo.jpg"), "x").unwrap();
    let full = theirs.path().join(super::moved::OWN);
    std::fs::create_dir(&full).unwrap();
    std::fs::write(full.join("mine.txt"), "x").unwrap();
    assert!(no(theirs.path()).contains("something in it"));
    std::fs::remove_file(full.join("mine.txt")).unwrap();
    // A file of their own in a site's folder goes along and is still there.
    std::fs::write(Path::new(&b.folder).join("note.txt"), "x").unwrap();
    core.set_backup_folder(theirs.path()).unwrap();
    // While it moves nothing else is done with backups.
    if core.backups_move() {
        assert!(core.try_finish().is_none());
        for r in [
            core.back_up(s.id).map(drop),
            core.delete_backup(b.id),
            core.keep_backup(b.id, true),
        ] {
            if core.backups_move() {
                assert!(r.is_err());
            }
        }
    }
    idle(&core).await;
    assert_eq!(core.backups().unwrap().message, "");
    let row = core.db(|c| select(c, "1", [])).unwrap().remove(0);
    assert_eq!(Path::new(&row.folder).parent(), Some(&*full));
    assert!(Path::new(&row.folder).join("note.txt").exists());
    assert!(theirs.path().join("photo.jpg").exists() && !root.exists());
}

/// A copy that doesn't read back, or a person who stops it: the old folder is the one.
#[tokio::test(flavor = "multi_thread")]
async fn a_move_that_is_stopped_changes_nothing() {
    let (s, core) = Setup::new().await;
    let b = made(&core, s.id).await;
    let to = tempfile::tempdir().unwrap();
    // Another app is in there.
    let held = SiteStore::open(
        Path::new(&b.folder),
        core.backup_key(false).unwrap().unwrap(),
        "other",
    )
    .unwrap();
    core.set_backup_folder(to.path()).unwrap();
    idle(&core).await;
    drop(held);
    let said = core.backups().unwrap().message;
    assert!(
        said.contains("Another WP Sites HQ") && said.ends_with("still in the old folder."),
        "{said}"
    );
    core.set_backup_folder(to.path()).unwrap();
    core.stop_backup(super::moved::MOVE);
    idle(&core).await;
    let row = core.backup_row(b.id).unwrap();
    assert_eq!(contents(&core, &row), on_site(&s));
    if row.folder == b.folder {
        assert_eq!(std::fs::read_dir(to.path()).unwrap().count(), 0);
    }
}

/// Another program holds the file that says whose folder it is.
#[tokio::test(flavor = "multi_thread")]
async fn a_site_folder_that_is_held_is_never_passed_over() {
    let (s, core) = Setup::small().await;
    let b = made(&core, s.id).await;
    let root = core.backup_root().unwrap().0;
    let about = Path::new(&b.folder).join("about.json");
    // With another name it would get another folder, too.
    core.db(|c| c.execute("UPDATE sites SET name = 'Renamed'", []))
        .unwrap();
    super::store_tests::hold(&about, 0, u32::MAX);
    let held = |m: &str| assert!(m.contains("Another program is using a file"), "{m}");
    held(&made(&core, s.id).await.message);
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 2, "and its mark");
    held(
        &core
            .open_backup_folder(&root, None)
            .unwrap_err()
            .to_string(),
    );
    let key = core.recovery_key().unwrap();
    let typed = core.open_backup_folder(&root, Some(&key));
    held(&typed.unwrap_err().to_string());
    let to = tempfile::tempdir().unwrap();
    core.set_backup_folder(to.path()).unwrap();
    idle(&core).await;
    held(&core.backups().unwrap().message);
    assert_eq!(core.backup_root().unwrap().0, root);
    super::store_tests::hold(&about, 0, 2);
    let next = made(&core, s.id).await;
    assert_eq!((next.state.as_str(), next.folder), ("complete", b.folder));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_disk_with_another_name_is_the_same_folder() {
    let (s, core) = Setup::small().await;
    let disk = tempfile::tempdir().unwrap();
    let (e, f) = (disk.path().join("E"), disk.path().join("F"));
    std::fs::create_dir(&e).unwrap();
    std::fs::write(e.join("theirs"), "x").unwrap();
    core.set_backup_folder(&e).unwrap();
    let b = made(&core, s.id).await;
    std::fs::rename(&e, &f).unwrap();
    assert!(!core.backups().unwrap().ready);
    core.set_backup_folder(&f).unwrap();
    let row = core.backup_row(b.id).unwrap();
    assert!(Path::new(&row.folder).starts_with(&f));
    assert_eq!(contents(&core, &row), on_site(&s));
}

// --- With another app in the same folder

/// Folders that crashes of another app left, one for each step of making one, all with names this site's could have.
fn crashed_ones(root: &Path, name: &str, id: i64) -> Vec<PathBuf> {
    let mut left: Vec<PathBuf> = vec![];
    for step in 1.. {
        let fresh = tempfile::tempdir().unwrap();
        store::make_root(fresh.path()).unwrap();
        let crash = move |n| match n == step {
            true => panic!("a crash, as it should be"),
            false => Ok(()),
        };
        let make = || store::make_site(fresh.path(), name, id, "https://b.test", &BackupKey::new());
        if super::store_tests::stepwise(crash, make).is_some() {
            break;
        }
        for e in std::fs::read_dir(fresh.path()).unwrap().flatten() {
            if e.path().is_dir() && !e.path().join("about.json").exists() {
                let mut to = e.file_name();
                if !left.is_empty() {
                    to.push(format!("-{}", left.len() + 1));
                }
                std::fs::rename(e.path(), root.join(&to)).unwrap();
                left.push(root.join(to));
            }
        }
    }
    left
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_crash_left_in_the_folder_is_in_nobodys_way() {
    let (s, core) = Setup::small().await;
    let disk = tempfile::tempdir().unwrap();
    let (root, next) = (disk.path().join("one"), disk.path().join("two"));
    std::fs::create_dir(&root).unwrap();
    std::fs::create_dir(&next).unwrap();
    core.set_backup_folder(&root).unwrap();
    let left = crashed_ones(&root, &core.site(s.id).unwrap().name, s.id);
    assert!(left.len() > 3, "{left:?}");
    // Beside a whole one of another app.
    store::make_site(&root, "Shop", 1, "https://b.test", &BackupKey::new()).unwrap();
    let a = made(&core, s.id).await;
    let b = made(&core, s.id).await;
    assert_eq!(
        (b.state.as_str(), &b.folder),
        ("complete", &a.folder),
        "{}",
        b.message
    );
    assert!(!left.contains(&PathBuf::from(&b.folder)));
    let seen = core.backups().unwrap();
    assert!(seen.ready && seen.backups.len() == 2 && seen.used.len() == 1);
    // Looked into: by its own key, by the one a person types, and when they pick such a folder itself.
    let key = core.recovery_key().unwrap();
    for typed in [None, Some(key.as_str())] {
        let o = core.open_backup_folder(&root, typed).unwrap();
        let sites: Vec<_> = o.sites.iter().map(|s| (s.opens, s.backups.len())).collect();
        assert_eq!((sites, o.unreadable), (vec![(true, 2), (false, 0)], 0));
    }
    for l in &left {
        let e = core.open_backup_folder(l, None).unwrap_err().to_string();
        assert!(e.contains("no backups of WP Sites HQ"), "{e}");
    }
    core.check_backup(b.id).unwrap();
    idle(&core).await;
    core.delete_backup(a.id).unwrap();
    // Moved: they stay behind, and the folder stays the other app's.
    core.set_backup_folder(&next).unwrap();
    idle(&core).await;
    assert_eq!(core.backups().unwrap().message, "");
    let b = core.backup_row(b.id).unwrap();
    assert_eq!(contents(&core, &b), on_site(&s));
    assert_eq!(
        std::fs::read_dir(&next).unwrap().count(),
        2,
        "its mark and the site"
    );
    assert!(left.iter().all(|l| l.is_dir()) && store::root_ready(&root));
    core.delete_backup(b.id).unwrap();
    assert_eq!(std::fs::read_dir(&next).unwrap().count(), 1, "its mark");
}

/// The copy of a move is taken back, but not what another app has there by now.
#[tokio::test(flavor = "multi_thread")]
async fn a_move_taken_back_leaves_the_other_apps_backups() {
    for with_label in [true, false] {
        let (s, core) = Setup::small().await;
        let b = made(&core, s.id).await;
        let disk = tempfile::tempdir().unwrap();
        // Ends when it has said that it moves in there.
        core.backups.test.lock().unwrap().die_after = Some(2);
        core.set_backup_folder(disk.path()).unwrap();
        idle(&core).await;
        while Arc::strong_count(&core) > 1 {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        drop(core);
        store::make_root(disk.path()).unwrap();
        let name = Path::new(&b.folder).file_name().unwrap();
        let theirs = disk.path().join(name);
        std::fs::create_dir(&theirs).unwrap();
        if with_label {
            let about = r#"{"format":1,"key":"another","url":"https://b.test"}"#;
            std::fs::write(theirs.join("about.json"), about).unwrap();
        }
        let core = again(&s).await;
        assert!(theirs.is_dir(), "{with_label}");
        assert_eq!(theirs.join("about.json").exists(), with_label);
        assert_eq!(store::root_ready(disk.path()), with_label);
        assert!(core.db(settings).unwrap().moving.is_none());
        let b = core.backup_row(b.id).unwrap();
        assert_eq!(contents(&core, &b), on_site(&s));
    }
}

/// Another app comes into the new folder in the moment before the move does.
#[tokio::test(flavor = "multi_thread")]
async fn a_move_goes_into_nothing_another_app_made() {
    let (s, core) = Setup::small().await;
    let b = made(&core, s.id).await;
    let root = core.backup_root().unwrap().0;
    let key = core.backup_key(false).unwrap().unwrap();
    let name = Path::new(&b.folder).file_name().unwrap().to_owned();
    for (theirs, says) in [
        (
            PathBuf::from("wp-sites-hq-moving.json"),
            "Another WP Sites HQ",
        ),
        (PathBuf::from(name), "exists"),
    ] {
        let disk = tempfile::tempdir().unwrap();
        let to = disk.path().to_owned();
        let at = to.join(&theirs);
        let there = at.clone();
        let on = move |n| {
            if n == 1 {
                if there.extension().is_some() {
                    std::fs::write(&there, "theirs").unwrap();
                } else {
                    std::fs::create_dir(&there).unwrap();
                }
            }
            Ok(())
        };
        let (_stop, stopped) = tokio::sync::watch::channel(false);
        let r = tokio::task::block_in_place(|| {
            super::store_tests::stepwise(on, || core.do_move(&root, to, &key, &stopped)).unwrap()
        });
        let e = r.unwrap_err().to_string();
        assert!(e.contains(says), "{e}");
        if at.is_dir() {
            assert_eq!(std::fs::read_dir(&at).unwrap().count(), 0);
        } else {
            assert_eq!(std::fs::read_to_string(&at).unwrap(), "theirs");
        }
        assert_eq!(core.backup_root().unwrap().0, root);
        assert_eq!(contents(&core, &b), on_site(&s));
    }
}

// --- On another computer

/// Every file with its bytes and the time it was written.
fn tree(root: &Path) -> Vec<(PathBuf, Vec<u8>, std::time::SystemTime)> {
    let (mut out, mut dirs) = (vec![], vec![root.to_owned()]);
    while let Some(d) = dirs.pop() {
        out.push((d.clone(), vec![], d.metadata().unwrap().modified().unwrap()));
        for e in std::fs::read_dir(d).unwrap().flatten() {
            match e.file_type().unwrap().is_dir() {
                true => dirs.push(e.path()),
                false => out.push((
                    e.path(),
                    std::fs::read(e.path()).unwrap(),
                    e.metadata().unwrap().modified().unwrap(),
                )),
            }
        }
    }
    out.sort();
    out
}

fn browser(url: &str) -> std::io::Result<()> {
    let url = url.to_string();
    tokio::spawn(async move { reqwest::get(url).await });
    Ok(())
}

const WRONG: &str = "This key doesn't open these backups. Compare it with what you saved.";

#[tokio::test(flavor = "multi_thread")]
async fn another_computer_only_looks_until_it_takes_over() {
    let (a, core_a) = Setup::small().await;
    let disk = tempfile::tempdir().unwrap();
    core_a.set_backup_folder(disk.path()).unwrap();
    let first = made(&core_a, a.id).await;
    core_a.keep_backup(first.id, true).unwrap();
    a.later(1);
    made(&core_a, a.id).await;
    // One it was in the middle of.
    let c = Arc::downgrade(&core_a);
    a.before(move |f, tool, _| {
        if tool == "backup-read-rows" && f.count(tool) == 1 {
            c.upgrade().unwrap().stop_backup(3);
        }
        super::fake::Trick::None
    });
    a.fake(|f| f.put("new.txt", vec![5; 3000]));
    assert_eq!(made(&core_a, a.id).await.state, "stopped");
    a.before(|_, _, _| super::fake::Trick::None);
    let key = core_a.recovery_key().unwrap().to_string();
    let before = tree(disk.path());

    let (_b, core_b) = Setup::small().await;
    let open = |key: Option<&str>| core_b.open_backup_folder(disk.path(), key);
    let seen = open(None).unwrap();
    assert!(!seen.sites[0].opens && seen.sites[0].backups.is_empty() && !seen.mine);
    assert!(core_b.take_over_backups().is_err(), "nothing opened it");
    // A slip, and a right key of something else.
    let slip = key.replacen(
        key.chars().next().unwrap(),
        if key.starts_with('7') { "8" } else { "7" },
        1,
    );
    let other = BackupKey::new().recovery().to_string();
    for wrong in [&*slip, &*other, "", "hello"] {
        assert_eq!(open(Some(wrong)).unwrap_err().to_string(), WRONG, "{wrong}");
        assert!(core_b.take_over_backups().is_err());
    }
    let seen = open(Some(&key.to_lowercase())).unwrap();
    let site = &seen.sites[0];
    assert!(site.opens && site.url == a.site.url);
    assert_eq!(site.backups.len(), 2);
    assert!(
        site.backups
            .iter()
            .all(|b| b.complete && b.files == first.files)
    );
    assert!(site.backups[1].keep && !site.backups[0].keep);
    assert!(core_b.backups().unwrap().backups.is_empty() && !core_b.backups().unwrap().has_key);
    assert!(tree(disk.path()) == before, "looking wrote something");

    core_b.take_over_backups().unwrap();
    let o = core_b.backups().unwrap();
    assert_eq!((o.backups.len(), o.key_saved_at.is_some()), (2, true));
    assert_eq!(*core_b.recovery_key().unwrap(), *key);
    assert_eq!(contents(&core_b, &o.backups[1]), contents(&core_a, &first));
    let left = tree(disk.path());
    assert!(
        !left
            .iter()
            .any(|f| f.0.extension().is_some_and(|e| e == "progress"))
    );
    // The site is added here too: it goes on in the same folder, with what is there.
    let id = core_b
        .add_site_oauth(&a.site.url, browser)
        .await
        .unwrap()
        .id;
    let next = made(&core_b, id).await;
    assert_eq!(
        (next.state.as_str(), &next.folder),
        ("complete", &first.folder)
    );
    // Its list, and the one new file.
    assert!(
        next.new_bytes < first.new_bytes / 2 + 3000,
        "{} of {}",
        next.new_bytes,
        first.new_bytes
    );
    assert_eq!(contents(&core_b, &next), on_site(&a));
    // What the other computer still knows of isn't damaged by any of this.
    assert_eq!(made(&core_a, a.id).await.state, "complete");
}

/// Two apps with one key back up one site into one folder on a disk without file locks, over and over, and each deletes
/// what is too old. Every backup either of them says is complete stays whole.
#[tokio::test(flavor = "multi_thread")]
async fn two_apps_with_one_key_never_take_the_others_packs() {
    use super::plan::{Every, Keep, Plan};
    let (a, core_a) = Setup::small().await;
    let disk = tempfile::tempdir().unwrap();
    core_a.set_backup_folder(disk.path()).unwrap();
    let first = made(&core_a, a.id).await;
    super::place::NO_LOCKS
        .lock()
        .unwrap()
        .insert(PathBuf::from(&first.folder));
    let key = core_a.recovery_key().unwrap().to_string();
    let (_b, core_b) = Setup::small().await;
    core_b.open_backup_folder(disk.path(), Some(&key)).unwrap();
    core_b.take_over_backups().unwrap();
    let id = core_b
        .add_site_oauth(&a.site.url, browser)
        .await
        .unwrap()
        .id;
    let few = Keep {
        days: 1,
        weeks: 0,
        months: 0,
        updates: 1,
    };
    let nightly = Plan {
        every: Every::Day,
        hour: 2,
        weekday: 1,
    };
    for (core, site) in [(&core_a, a.id), (&core_b, id)] {
        core.set_backup_keep(few, 9).unwrap();
        core.set_backup_plan(site, nightly, 9).unwrap();
    }
    let mut whole = 0;
    for round in 0..8 {
        a.fake(|f| f.put(&format!("wp-content/{round}.txt"), vec![round as u8; 4000]));
        a.later(1);
        let (x, y) = tokio::join!(made(&core_a, a.id), made(&core_b, id));
        for (core, b) in [(&core_a, x), (&core_b, y)] {
            match b.state.as_str() {
                "complete" => whole += 1,
                s => assert!(
                    b.message.contains("Another WP Sites HQ"),
                    "{s}: {}",
                    b.message
                ),
            }
            for b in core.db(|c| select(c, "state = 'complete'", [])).unwrap() {
                let store = SiteStore::look(
                    Path::new(&b.folder),
                    core.backup_key(false).unwrap().unwrap(),
                )
                .unwrap();
                if store.is_gone(&b.list) {
                    continue; // The other one deleted it, and says so.
                }
                let bad = {
                    let mut s = store;
                    s.check(&b.list, None, &|_| true).unwrap()
                };
                assert!(bad.is_empty(), "round {round}");
            }
        }
    }
    assert!(whole >= 8, "{whole}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_with_several_keys_says_which_sites_open() {
    let (a, core_a) = Setup::small().await;
    let (b, core_b) = Setup::small().await;
    let disk = tempfile::tempdir().unwrap();
    for (core, id) in [(&core_a, a.id), (&core_b, b.id)] {
        core.set_backup_folder(disk.path()).unwrap();
        assert_eq!(made(core, id).await.state, "complete");
    }
    let (c, core_c) = Setup::small().await;
    let key = core_a.recovery_key().unwrap().to_string();
    let seen = core_c.open_backup_folder(disk.path(), Some(&key)).unwrap();
    let opens: Vec<bool> = seen.sites.iter().map(|s| s.opens).collect();
    assert_eq!(opens, [true, false]);
    assert_eq!(seen.sites[0].url, a.site.url);
    // It has backups of its own: their key isn't thrown away.
    made(&core_c, c.id).await;
    let e = core_c.take_over_backups().unwrap_err().to_string();
    assert!(e.contains("another recovery key"), "{e}");
    assert_eq!(core_c.backups().unwrap().backups.len(), 1);
}

/// Whoever had the disk wrote what they liked.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_in_a_folder_is_believed() {
    let (_s, core) = Setup::small().await;
    let disk = tempfile::tempdir().unwrap();
    let root = disk.path().join("backups");
    store::make_root(&root).unwrap();
    let key = Arc::new(BackupKey::new());
    let text = key.recovery().to_string();
    let dir = store::make_site(&root, "Shop", 1, "https://a.test", &key).unwrap();
    let name = "c".repeat(32);
    let put = |list: &List| {
        let sealed = key.seal(
            super::keys::Kind::List,
            name.as_bytes(),
            &serde_json::to_vec(list).unwrap(),
        );
        std::fs::write(dir.join("backups").join(format!("{name}.list")), sealed).unwrap();
    };
    // A million entries, and numbers that don't add up to anything.
    let file = store::FileEntry {
        path: "a\u{202e}gpj.exe".into(),
        size: u64::MAX,
        ..Default::default()
    };
    let mut list = List {
        format: 1,
        site: "Shop\n\u{202e}<b>".into(),
        url: "https://a.test".into(),
        started_at: i64::MAX,
        ended_at: i64::MIN,
        why: "'; DROP TABLE backups; --".into(),
        written: u64::MAX,
        files: vec![file; 1_000_000],
        ..Default::default()
    };
    put(&list);
    let seen = core.open_backup_folder(&root, Some(&text)).unwrap();
    let b = &seen.sites[0].backups[0];
    assert_eq!(
        (b.files, b.bytes, b.why.as_str()),
        (1_000_000, 1 << 53, "you")
    );
    assert!(b.odd_clock && !b.complete && b.started_at < 2_000_000_000);
    core.take_over_backups().unwrap();
    let row = core.backups().unwrap().backups.remove(0);
    assert_eq!(row.site_name, "Shop <b>");
    // A pack that is a way out of the folder, which the list names.
    list.files.truncate(1);
    list.packs = vec!["../../../../etc/passwd".into()];
    put(&list);
    let seen = core.open_backup_folder(&root, Some(&text));
    assert_eq!(seen.unwrap_err().to_string(), WRONG, "nothing in it opens");
    // A site that is a link to somewhere, a name with a line break, an `about.json` that is too big.
    #[cfg(unix)]
    std::os::unix::fs::symlink(&dir, root.join("linked")).unwrap();
    let odd = root.join("odd");
    std::fs::create_dir(&odd).unwrap();
    let about = serde_json::json!({ "format": 1, "key": key.id(), "site": "a\nb\u{202e}", "url": { "x": 1 } });
    std::fs::write(odd.join("about.json"), about.to_string()).unwrap();
    std::fs::create_dir(odd.join("backups")).unwrap();
    // Nothing is wrong with it but its size.
    let big = root.join("big");
    std::fs::create_dir_all(big.join("backups")).unwrap();
    let mut about =
        serde_json::json!({ "format": 1, "key": key.id(), "site": "Big", "url": "" }).to_string();
    about += &" ".repeat(store::ABOUT_MAX as usize + 1 - about.len());
    std::fs::write(big.join("about.json"), about).unwrap();
    // A terabyte that takes no room, which Windows has no short way to make.
    #[cfg(unix)]
    {
        let huge = root.join("huge");
        std::fs::create_dir(&huge).unwrap();
        let f = std::fs::File::create(huge.join("about.json")).unwrap();
        f.set_len(1 << 40).unwrap();
    }
    let seen = core.open_backup_folder(&root, Some(&text)).unwrap();
    let names: Vec<&str> = seen.sites.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["a b", "Shop"]);
    assert!(core.open_backup_folder(disk.path(), None).is_err());
}
