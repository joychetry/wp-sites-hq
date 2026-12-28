// SPDX-License-Identifier: GPL-3.0-or-later
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::keys::{BackupKey, Kind};
use super::store::*;

struct Place {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    key: Arc<BackupKey>,
}

fn place() -> Place {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("backups");
    make_root(&root).unwrap();
    Place {
        _tmp: tmp,
        root,
        key: Arc::new(BackupKey::new()),
    }
}

/// Bytes that don't pack, the same for the same seed.
fn noise(seed: u64, len: usize) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect()
}

fn file(path: &str, size: usize) -> FileEntry {
    FileEntry {
        root: "wordpress".into(),
        path: path.into(),
        size: size as u64,
        mtime: 100,
        ctime: 100,
        mode: 0o644,
        ..Default::default()
    }
}

/// Stores a file in pieces of up to `step`.
fn add(w: &mut Writer, path: &str, data: &[u8], step: usize) -> Res<()> {
    let mut at = 0;
    loop {
        let part = &data[at..(at + step).min(data.len())];
        let mut f = file(path, data.len());
        f.pieces = if part.is_empty() {
            vec![]
        } else {
            vec![w.put(Kind::File, part)?]
        };
        let last = at + part.len() == data.len();
        w.save(vec![Record::Part {
            file: f,
            at: at as u64,
            last,
        }])?;
        at += part.len();
        if last {
            return Ok(());
        }
    }
}

fn list_of(w: &Writer) -> List {
    let mut files: Vec<FileEntry> = w.files.values().cloned().collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    List {
        files,
        tables: w.tables.values().cloned().collect(),
        ..Default::default()
    }
}

fn all(_: u64) -> bool {
    true
}

/// A finished backup of these files.
fn backup(p: &Place, dir: &Path, name: &str, files: &[(&str, Vec<u8>)]) -> Finished {
    let mut w = Writer::begin(
        SiteStore::open(dir, p.key.clone(), "me").unwrap(),
        name,
        None,
        false,
        &unread(),
    )
    .unwrap();
    for (path, data) in files {
        add(&mut w, path, data, PIECE).unwrap();
    }
    let done = w.finish(list_of(&w), true, &all).unwrap();
    w.settle().unwrap();
    done
}

fn made(p: &Place) -> PathBuf {
    make_site(&p.root, "Corner Bakery", 7, "https://a.test", &p.key).unwrap()
}

fn contents(p: &Place, dir: &Path, name: &str) -> Res<Vec<(String, Vec<u8>)>> {
    let mut s = SiteStore::open(dir, p.key.clone(), "me")?;
    let list = s.read_list(name)?;
    let mut out = vec![];
    for f in &list.files {
        let mut data = vec![];
        for x in &f.pieces {
            data.extend(s.piece(&list.packs, Kind::File, x)?);
        }
        out.push((f.path.clone(), data));
    }
    Ok(out)
}

fn packs(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir.join("packs"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    v.sort();
    v
}

/// Nobody says when anything was read back.
fn unread() -> std::collections::HashMap<String, i64> {
    Default::default()
}

const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

#[test]
fn any_flipped_byte_is_found() {
    let p = place();
    let dir = made(&p);
    let files = [
        ("wp-config.php", b"<?php // the first".to_vec()),
        ("a.bin", noise(1, 300)),
        ("empty", vec![]),
    ];
    backup(&p, &dir, A, &files);
    let back = contents(&p, &dir, A).unwrap();
    assert_eq!(back.len(), 3);
    assert_eq!(back[0], ("a.bin".into(), noise(1, 300)));
    assert_eq!(back[1], ("empty".into(), vec![]));
    let pack = packs(&dir).remove(0);
    for path in [pack, dir.join("backups").join(format!("{A}.list"))] {
        let good = std::fs::read(&path).unwrap();
        for i in 0..good.len() {
            let mut bad = good.clone();
            bad[i] ^= 0x10;
            std::fs::write(&path, &bad).unwrap();
            assert!(
                contents(&p, &dir, A).is_err(),
                "{} byte {i}",
                path.display()
            );
            // Checking says so too, and stops at nothing.
            let mut s = SiteStore::open(&dir, p.key.clone(), "me").unwrap();
            assert!(
                s.check(A, None, &all).map_or(true, |bad| !bad.is_empty()),
                "{} byte {i}",
                path.display()
            );
        }
        std::fs::write(&path, &good).unwrap();
        assert!(contents(&p, &dir, A).is_ok());
    }
    // Nothing that can be read names a file or what is in it.
    for path in walk(&dir) {
        let bytes = std::fs::read(&path).unwrap();
        for word in ["wp-config", "<?php", "a.bin"] {
            assert!(
                !bytes.windows(word.len()).any(|w| w == word.as_bytes()),
                "{word} in {}",
                path.display()
            );
        }
    }
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        if path.is_dir() {
            out.extend(walk(&path));
        } else {
            out.push(path);
        }
    }
    out
}

#[test]
fn swapped_cut_and_missing_files_are_found() {
    let p = place();
    let dir = made(&p);
    backup(&p, &dir, A, &[("one", noise(1, 5000))]);
    backup(&p, &dir, B, &[("two", noise(2, 5000))]);
    let (x, y) = (packs(&dir)[0].clone(), packs(&dir)[1].clone());
    let swap = |x: &Path, y: &Path| {
        let t = dir.join("t");
        std::fs::rename(x, &t).unwrap();
        std::fs::rename(y, x).unwrap();
        std::fs::rename(&t, y).unwrap();
    };
    swap(&x, &y);
    assert!(contents(&p, &dir, A).is_err() && contents(&p, &dir, B).is_err());
    swap(&x, &y);
    assert!(contents(&p, &dir, A).is_ok() && contents(&p, &dir, B).is_ok());
    // A list in the place of another.
    let list = |n: &str| dir.join("backups").join(format!("{n}.list"));
    swap(&list(A), &list(B));
    assert!(contents(&p, &dir, A).is_err() && contents(&p, &dir, B).is_err());
    swap(&list(A), &list(B));
    for path in [x.clone(), y.clone(), list(A), list(B)] {
        let good = std::fs::read(&path).unwrap();
        for len in [0, 1, 30, good.len() / 2, good.len() - 1] {
            std::fs::write(&path, &good[..len]).unwrap();
            assert!(
                contents(&p, &dir, A).is_err() || contents(&p, &dir, B).is_err(),
                "{} cut at {len}",
                path.display()
            );
        }
        std::fs::remove_file(&path).unwrap();
        assert!(contents(&p, &dir, A).is_err() || contents(&p, &dir, B).is_err());
        std::fs::write(&path, &good).unwrap();
    }
}

#[test]
fn another_key_opens_nothing_and_deletes_nothing() {
    let mut p = place();
    let dir = made(&p);
    backup(&p, &dir, A, &[("one", noise(1, 500))]);
    let before = walk(&dir).len();
    p.key = Arc::new(BackupKey::new());
    assert!(matches!(
        SiteStore::open(&dir, p.key.clone(), "me"),
        Err(StoreError::OtherKey)
    ));
    // Even if somebody makes the plain file say it is the right one.
    let about = std::fs::read_to_string(dir.join("about.json")).unwrap();
    let old: serde_json::Value = serde_json::from_str(&about).unwrap();
    std::fs::write(
        dir.join("about.json"),
        about.replace(old["key"].as_str().unwrap(), &p.key.id()),
    )
    .unwrap();
    assert!(contents(&p, &dir, A).is_err());
    SiteStore::open(&dir, p.key.clone(), "me")
        .unwrap()
        .tidy()
        .unwrap();
    assert_eq!(
        walk(&dir).len(),
        before,
        "a list that doesn't open keeps every pack"
    );
    // The next backup of a site with that name goes into a folder of its own.
    std::fs::write(dir.join("about.json"), about).unwrap();
    assert_ne!(made(&p), dir);
}

#[test]
fn the_same_content_is_kept_once_and_deleting_keeps_what_is_used() {
    let p = place();
    let dir = made(&p);
    let big = noise(3, 300_000);
    let first = backup(
        &p,
        &dir,
        A,
        &[
            ("one", big.clone()),
            ("copy", big.clone()),
            ("old", noise(4, 90_000)),
        ],
    );
    assert!(
        (390_000..400_000).contains(&first.written),
        "{}",
        first.written
    );
    let second = backup(
        &p,
        &dir,
        B,
        &[("one", big.clone()), ("new", noise(5, 1000))],
    );
    assert!(second.written < 1500, "{}", second.written);
    assert_eq!(packs(&dir).len(), 2);
    SiteStore::open(&dir, p.key.clone(), "me")
        .unwrap()
        .delete(A)
        .unwrap();
    assert_eq!(
        packs(&dir).len(),
        2,
        "the first pack still holds what the second backup uses"
    );
    assert_eq!(contents(&p, &dir, B).unwrap()[1].1, big);
    SiteStore::open(&dir, p.key.clone(), "me")
        .unwrap()
        .delete(B)
        .unwrap();
    assert!(!dir.exists(), "nothing is left of a site without backups");
}

#[test]
fn a_run_cut_anywhere_goes_on_with_what_is_whole() {
    let p = place();
    let dir = made(&p);
    let files: Vec<(String, Vec<u8>)> = (0..12)
        .map(|i| (format!("f{i:02}"), noise(i, 700 * i as usize)))
        .collect();
    let open = || SiteStore::open(&dir, p.key.clone(), "me").unwrap();
    let mut w = Writer::begin(open(), A, None, false, &unread()).unwrap();
    for (path, data) in &files[..8] {
        add(&mut w, path, data, 1000).unwrap();
    }
    drop(w); // No finish: as a killed app leaves it.
    let journal = dir.join("backups").join(format!("{A}.progress"));
    let pack = packs(&dir).remove(0);
    let (j, k) = (
        std::fs::read(&journal).unwrap(),
        std::fs::read(&pack).unwrap(),
    );
    let mut seen = std::collections::BTreeSet::new();
    for cut in (0..=j.len()).step_by(97).chain([j.len()]) {
        for old in packs(&dir) {
            std::fs::remove_file(old).unwrap();
        }
        std::fs::write(&journal, &j[..cut]).unwrap();
        // The pack may be longer than what was noted, never shorter: it is written first.
        std::fs::write(&pack, &k).unwrap();
        let mut w = Writer::begin(open(), A, None, false, &unread()).unwrap();
        let have = w.files.values().filter(|f| f.done).count();
        seen.insert(have);
        for (path, data) in &files {
            if !w
                .files
                .get(&("wordpress".into(), path.clone()))
                .is_some_and(|f| f.done)
            {
                add(&mut w, path, data, 1000).unwrap();
            }
        }
        w.finish(list_of(&w), true, &all).unwrap();
        w.settle().unwrap();
        assert_eq!(contents(&p, &dir, A).unwrap(), files, "cut at {cut}");
        std::fs::remove_file(dir.join("backups").join(format!("{A}.list"))).unwrap();
    }
    assert!(
        seen.contains(&0) && seen.contains(&8) && seen.len() > 5,
        "{seen:?}"
    );
    // A pack shorter than noted: that disk lost something, so nothing of it is trusted.
    for old in packs(&dir) {
        std::fs::remove_file(old).unwrap();
    }
    std::fs::write(&journal, &j).unwrap();
    std::fs::write(&pack, &k[..k.len() - 1]).unwrap();
    let w = Writer::begin(open(), A, None, false, &unread()).unwrap();
    assert!(w.files.is_empty());
}

#[test]
fn a_full_disk_stops_it_and_the_older_backup_stays_good() {
    let p = place();
    let dir = made(&p);
    backup(&p, &dir, A, &[("one", noise(1, 5000))]);
    for room in [0, 10, 3000, 60_000] {
        let mut w = Writer::begin(
            SiteStore::open(&dir, p.key.clone(), "me").unwrap(),
            B,
            None,
            false,
            &unread(),
        )
        .unwrap();
        w.room = Some(room);
        let r =
            (0..40).try_for_each(|i| add(&mut w, &format!("n{i}"), &noise(50 + i, 4000), PIECE));
        assert!(matches!(r, Err(StoreError::Full)), "{room}: {r:?}");
        drop(w);
        assert_eq!(contents(&p, &dir, A).unwrap()[0].1, noise(1, 5000));
    }
    // With room again it goes on.
    let mut w = Writer::begin(
        SiteStore::open(&dir, p.key.clone(), "me").unwrap(),
        B,
        None,
        false,
        &unread(),
    )
    .unwrap();
    assert!(!w.files.is_empty());
    for i in 0..40 {
        add(&mut w, &format!("n{i}"), &noise(50 + i, 4000), PIECE).unwrap();
    }
    w.finish(list_of(&w), true, &all).unwrap();
    w.settle().unwrap();
    assert_eq!(contents(&p, &dir, B).unwrap().len(), 40);
}

#[test]
fn a_folder_that_is_gone_is_never_made_again() {
    let p = place();
    let dir = made(&p);
    let mut w = Writer::begin(
        SiteStore::open(&dir, p.key.clone(), "me").unwrap(),
        A,
        None,
        false,
        &unread(),
    )
    .unwrap();
    add(&mut w, "one", &noise(1, 100), PIECE).unwrap();
    drop(w);
    let away = p.root.with_extension("away");
    std::fs::rename(&p.root, &away).unwrap();
    for _ in 0..2 {
        assert!(matches!(
            SiteStore::open(&dir, p.key.clone(), "me"),
            Err(StoreError::Gone(_))
        ));
        assert!(matches!(
            make_site(&p.root, "x", 1, "https://x.test", &p.key),
            Err(StoreError::Gone(_))
        ));
        assert!(!p.root.join("x-1").exists());
        // An empty folder where a disk is mounted isn't the backup folder either.
        let _ = std::fs::create_dir(&p.root);
    }
    std::fs::remove_dir(&p.root).unwrap();
    std::fs::rename(&away, &p.root).unwrap();
    let w = Writer::begin(
        SiteStore::open(&dir, p.key.clone(), "me").unwrap(),
        A,
        None,
        false,
        &unread(),
    )
    .unwrap();
    assert_eq!(w.files.len(), 1);
}

#[test]
fn one_folder_has_one_writer() {
    let p = place();
    let dir = made(&p);
    let first = SiteStore::open(&dir, p.key.clone(), "me").unwrap();
    assert!(matches!(
        SiteStore::open(&dir, p.key.clone(), "me"),
        Err(StoreError::InUse)
    ));
    drop(first);
    SiteStore::open(&dir, p.key.clone(), "me").unwrap();
}

#[test]
fn leftovers_go_and_nothing_else() {
    let p = place();
    let dir = made(&p);
    backup(&p, &dir, A, &[("one", noise(1, 500))]);
    let junk = [
        dir.join("packs").join(format!("{B}.pack")),
        dir.join("packs").join(format!("{B}.pack.part")),
        dir.join("backups").join(format!("{B}.list.part")),
    ];
    for j in &junk {
        std::fs::write(j, b"x").unwrap();
    }
    let theirs = dir.join("packs").join("my notes.txt");
    std::fs::write(&theirs, b"x").unwrap();
    SiteStore::open(&dir, p.key.clone(), "me")
        .unwrap()
        .tidy()
        .unwrap();
    assert!(junk.iter().all(|j| !j.exists()));
    assert!(theirs.exists(), "not ours");
    assert!(contents(&p, &dir, A).is_ok());
}

#[test]
fn folder_names_are_plain_words() {
    let p = place();
    for (name, want) in [
        ("Corner Bakery", "corner-bakery-1"),
        ("../../etc", "etc-1"),
        ("C:\\x|y?", "c-x-y-1"),
        ("日本", "site-1"),
        ("", "site-1"),
    ] {
        let dir = make_site(&p.root, name, 1, "https://a.test", &p.key).unwrap();
        assert_eq!(dir.parent(), Some(&*p.root));
        assert_eq!(dir.file_name().unwrap().to_str(), Some(want));
        std::fs::remove_dir_all(dir).unwrap();
    }
    let dir = make_site(&p.root, &"long ".repeat(60), 1, "https://a.test", &p.key).unwrap();
    assert!(dir.file_name().unwrap().len() < 50);
}

/// Windows allows 260 characters unless a path is asked for the long way, which std does.
#[test]
fn a_very_long_folder_works() {
    let mut p = place();
    for _ in 0..4 {
        p.root = p.root.join("a-folder-with-quite-a-long-name-".repeat(3));
    }
    std::fs::create_dir_all(&p.root).unwrap();
    make_root(&p.root).unwrap();
    let dir = made(&p);
    assert!(dir.as_os_str().len() > 400);
    backup(&p, &dir, A, &[("one", noise(1, 500))]);
    assert!(contents(&p, &dir, A).is_ok());
}

/// Only the signs keep them apart, as on a network folder without file locks.
#[test]
fn without_file_locks_there_is_still_one_at_a_time() {
    use std::sync::atomic::{AtomicU32, Ordering};
    let p = place();
    let dir = made(&p);
    super::place::NO_LOCKS.lock().unwrap().insert(dir.clone());
    let first = SiteStore::open(&dir, p.key.clone(), "one").unwrap();
    let second = SiteStore::open(&dir, p.key.clone(), "two");
    assert!(matches!(second, Err(StoreError::InUse)));
    // The one that waited didn't get in the way of the one that is there.
    first.tidy().unwrap();
    drop(first);
    let (inside, turns) = (AtomicU32::new(0), AtomicU32::new(0));
    std::thread::scope(|s| {
        for me in ["one", "two", "three"] {
            let (p, dir, inside, turns) = (&p, &dir, &inside, &turns);
            s.spawn(move || {
                for _ in 0..15 {
                    let Ok(held) = SiteStore::open(dir, p.key.clone(), me) else {
                        continue;
                    };
                    assert_eq!(inside.fetch_add(1, Ordering::SeqCst), 0, "two at once");
                    std::thread::sleep(std::time::Duration::from_millis(3));
                    inside.fetch_sub(1, Ordering::SeqCst);
                    turns.fetch_add(1, Ordering::SeqCst);
                    drop(held);
                }
            });
        }
    });
    assert!(turns.into_inner() > 10);
    let left = std::fs::read_dir(&dir).unwrap().flatten();
    let signs = left.filter(|e| e.file_name().to_string_lossy().starts_with("here-"));
    assert_eq!(signs.count(), 0);
}

#[test]
fn a_sign_of_an_app_that_is_gone_is_waited_out() {
    let p = place();
    let dir = made(&p);
    std::fs::write(dir.join("here-crashed"), "x 7").unwrap();
    let open = |me| SiteStore::open(&dir, p.key.clone(), me);
    assert!(matches!(open("me"), Err(StoreError::InUse)));
    std::thread::sleep(std::time::Duration::from_millis(4200));
    // Held for a moment just then.
    hold(&dir.join("here-crashed"), 0, 2);
    open("me").unwrap();
    assert!(!dir.join("here-crashed").exists());
    // Its own is known at once.
    std::fs::write(dir.join("here-me"), "x 7").unwrap();
    open("me").unwrap();
}

/// So many tries with this file go well, and then so many find that another program holds it.
pub(super) fn hold(path: &Path, after: u32, times: u32) {
    super::store::HELD
        .lock()
        .unwrap()
        .insert(path.to_owned(), (after, times));
}

const FOR_GOOD: u32 = u32::MAX;

#[test]
fn a_sign_that_is_held_is_somebody() {
    let p = place();
    let dir = made(&p);
    let sign = dir.join("here-other");
    std::fs::write(&sign, "x 7").unwrap();
    let open = || SiteStore::open(&dir, p.key.clone(), "me");
    hold(&sign, 0, FOR_GOOD);
    assert!(matches!(open(), Err(StoreError::Held)));
    assert!(sign.exists(), "nobody knows whether it is a dead one");
    // One that can be read says more.
    std::fs::write(dir.join("here-third"), "x 7").unwrap();
    assert!(matches!(open(), Err(StoreError::InUse)));
    std::fs::remove_file(dir.join("here-third")).unwrap();
    // The other one leaves meanwhile.
    std::thread::scope(|s| {
        s.spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(100));
            std::fs::remove_file(&sign).unwrap();
            hold(&sign, 0, 0);
        });
        open().unwrap();
    });
}

#[test]
fn its_own_sign_is_made_and_read_again_when_it_is_held() {
    let p = place();
    let dir = made(&p);
    let sign = dir.join("here-me");
    let open = || SiteStore::open(&dir, p.key.clone(), "me");
    // Deleting an old one goes well, and making the new one doesn't.
    hold(&sign, 1, 2);
    drop(open().unwrap());
    hold(&dir.join("in-use.lock"), 0, 2);
    drop(open().unwrap());

    backup(&p, &dir, A, &[("one", noise(1, 500))]);
    let junk = dir.join("packs").join(format!("{B}.pack"));
    std::fs::write(&junk, b"x").unwrap();
    let s = open().unwrap();
    hold(&sign, 0, FOR_GOOD);
    assert!(matches!(s.tidy(), Err(StoreError::Held)));
    assert!(matches!(s.thin(|_| vec![A.into()]), Err(StoreError::Held)));
    assert!(junk.exists() && contents_are_there(&dir, A));
    hold(&sign, 0, 2);
    s.tidy().unwrap();
    assert!(!junk.exists());
    // Leaving, it takes its sign along.
    hold(&sign, 0, 2);
    drop(s);
    assert!(!sign.exists());
}

fn contents_are_there(dir: &Path, name: &str) -> bool {
    dir.join("backups").join(format!("{name}.list")).exists()
}

#[test]
fn a_site_whose_folder_is_held_gets_no_second_one() {
    let p = place();
    let dir = made(&p);
    let make = || make_site(&p.root, "Corner Bakery", 7, "https://a.test", &p.key);
    for path in [dir.join("about.json"), dir.clone()] {
        hold(&path, 0, 3);
        assert_eq!(make().unwrap(), dir);
        hold(&path, 0, FOR_GOOD);
        assert!(matches!(make(), Err(StoreError::Held)));
        assert!(matches!(
            SiteStore::look(&dir, p.key.clone()),
            Err(StoreError::Held)
        ));
        hold(&path, 0, 0);
    }
    let folders = std::fs::read_dir(&p.root).unwrap().flatten();
    assert_eq!(folders.filter(|e| e.path().is_dir()).count(), 1);
}

/// Not a disk that lost something: nothing is marked, and nothing that was read is thrown away.
#[test]
fn a_pack_that_is_held_is_not_a_damaged_one() {
    let p = place();
    let dir = made(&p);
    backup(&p, &dir, A, &[("one", noise(1, 500))]);
    let pack = packs(&dir).remove(0);
    let open = || SiteStore::open(&dir, p.key.clone(), "me").unwrap();
    let none = Default::default();
    for only in [None, Some(&none)] {
        hold(&pack, 0, FOR_GOOD);
        let r = open().check(A, only, &all);
        assert!(matches!(r, Err(StoreError::Held)), "{r:?}");
        hold(&pack, 0, 2);
        assert!(open().check(A, only, &all).unwrap().is_empty());
    }
    let mut w = Writer::begin(open(), B, None, false, &unread()).unwrap();
    add(&mut w, "two", &noise(2, 500), PIECE).unwrap();
    drop(w);
    let begun = packs(&dir)
        .into_iter()
        .find(|p| p.extension().unwrap() == "part");
    let begun = begun.unwrap();
    hold(&begun, 0, FOR_GOOD);
    let r = Writer::begin(open(), B, None, false, &unread());
    assert!(matches!(r, Err(StoreError::Held)));
    hold(&begun, 0, 0);
    let w = Writer::begin(open(), B, None, false, &unread()).unwrap();
    assert_eq!(w.files.len(), 1);
}

/// It slept so long that the other one took its place: its packs may be gone, so it must not say there is a backup.
#[test]
fn one_that_was_asleep_finds_out_and_leaves_the_others_alone() {
    let p = place();
    let dir = made(&p);
    super::place::NO_LOCKS.lock().unwrap().insert(dir.clone());
    let open = |me| SiteStore::open(&dir, p.key.clone(), me).unwrap();
    let mut slept = Writer::begin(open("one"), A, None, false, &unread()).unwrap();
    // A pack begun and not noted: the other one can't know whose it is.
    slept.put(Kind::File, &noise(1, 5000)).unwrap();
    std::fs::remove_file(dir.join("here-one")).unwrap();
    let mut w = Writer::begin(open("two"), B, None, false, &unread()).unwrap();
    add(&mut w, "two", &noise(2, 5000), PIECE).unwrap();
    let r = slept.finish(list_of(&slept), true, &all);
    assert!(r.is_err(), "{r:?}");
    assert!(!dir.join("backups").join(format!("{A}.list")).exists());
    assert!(slept.settle().unwrap().tidy().is_err(), "deletes nothing");
    w.finish(list_of(&w), true, &all).unwrap();
    drop(w.settle().unwrap());
    assert_eq!(contents(&p, &dir, B).unwrap()[0].1, noise(2, 5000));
}

#[test]
fn nothing_goes_unless_every_list_opens() {
    let p = place();
    let dir = made(&p);
    backup(&p, &dir, A, &[("one", noise(1, 5000))]);
    backup(&p, &dir, B, &[("two", noise(2, 5000))]);
    let list = dir.join("backups").join(format!("{B}.list"));
    let good = std::fs::read(&list).unwrap();
    std::fs::write(&list, &good[1..]).unwrap();
    let open = || SiteStore::open(&dir, p.key.clone(), "me").unwrap();
    let gone = open().thin(|_| panic!("nobody is asked")).unwrap();
    assert!(gone.is_empty());
    assert_eq!(packs(&dir).len(), 2);
    std::fs::write(&list, &good).unwrap();
    keep_mark(&dir, B, true).unwrap();
    let gone = open().thin(|l| {
        assert!(l.kept.contains(B) && !l.kept.contains(A) && l.names.len() == 2);
        vec![A.into()]
    });
    assert_eq!(gone.unwrap(), [A]);
    assert!(open().is_gone(A) && !open().is_gone(B));
    assert_eq!(packs(&dir).len(), 1);
    assert_eq!(contents(&p, &dir, B).unwrap()[0].1, noise(2, 5000));
}

#[cfg(unix)]
#[test]
fn links_are_not_followed() {
    use std::os::unix::fs::symlink;
    let p = place();
    let dir = made(&p);
    backup(&p, &dir, A, &[("one", noise(1, 5000))]);
    let mine = p._tmp.path().join("mine");
    std::fs::write(&mine, "my own file").unwrap();
    // Where the app writes next.
    symlink(&mine, dir.join("backups").join(format!("{A}.keep.part"))).unwrap();
    keep_mark(&dir, A, true).unwrap();
    assert_eq!(std::fs::read(&mine).unwrap(), b"my own file");
    for f in [
        packs(&dir).remove(0),
        dir.join("backups").join(format!("{A}.list")),
    ] {
        let real = p._tmp.path().join("real");
        std::fs::rename(&f, &real).unwrap();
        symlink(&real, &f).unwrap();
        assert!(matches!(contents(&p, &dir, A), Err(StoreError::Damaged)));
        std::fs::remove_file(&f).unwrap();
        std::fs::rename(&real, &f).unwrap();
    }
    assert!(contents(&p, &dir, A).is_ok());
    let linked = p.root.join("linked");
    symlink(&dir, &linked).unwrap();
    assert!(SiteStore::look(&linked, p.key.clone()).is_err());
}

/// A part that is in two places is taken from where it was read last, and one nobody says it of is not known.
#[test]
fn a_backup_knows_since_when_its_older_parts_were_read() {
    let p = place();
    let dir = made(&p);
    let (x, y) = (noise(1, 500), noise(2, 500));
    backup(&p, &dir, A, &[("x", x.clone())]);
    // The disk lost it, so it is stored a second time.
    let first = packs(&dir).remove(0);
    let away = dir.join("away");
    std::fs::rename(&first, &away).unwrap();
    backup(&p, &dir, B, &[("x", x.clone()), ("y", y.clone())]);
    std::fs::rename(&away, &first).unwrap();
    assert_eq!(packs(&dir).len(), 2);
    let since = |read: &[(&str, i64)], files: &[&[u8]]| {
        let read = read.iter().map(|(n, at)| (n.to_string(), *at)).collect();
        let store = SiteStore::open(&dir, p.key.clone(), "me").unwrap();
        let mut w = Writer::begin(store, &"c".repeat(32), None, false, &read).unwrap();
        for (i, data) in files.iter().enumerate() {
            add(&mut w, &i.to_string(), data, PIECE).unwrap();
        }
        let since = w.read_since(&list_of(&w));
        w.settle().unwrap();
        since
    };
    let new = noise(3, 500);
    assert_eq!(since(&[(A, 5), (B, 7)], &[&new]), Some(i64::MAX));
    assert_eq!(since(&[(A, 5), (B, 7)], &[&x, &new]), Some(7));
    assert_eq!(since(&[(A, 9), (B, 7)], &[&x]), Some(9));
    assert_eq!(since(&[(A, 9), (B, 7)], &[&x, &y]), Some(7));
    assert_eq!(since(&[(A, 9)], &[&x]), Some(9));
    assert_eq!(since(&[(A, 9)], &[&x, &y]), None);
}
