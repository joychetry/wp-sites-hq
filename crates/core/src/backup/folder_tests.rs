// SPDX-License-Identifier: GPL-3.0-or-later
//! The backup folder: moved, away, and opened on another computer.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::run_tests::{Setup, contents, idle, made, on_site};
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
