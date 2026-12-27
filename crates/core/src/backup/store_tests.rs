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
        SiteStore::open(dir, p.key.clone()).unwrap(),
        name,
        None,
        false,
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
    let mut s = SiteStore::open(dir, p.key.clone())?;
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
            let mut s = SiteStore::open(&dir, p.key.clone()).unwrap();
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
        SiteStore::open(&dir, p.key.clone()),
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
    SiteStore::open(&dir, p.key.clone())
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
    SiteStore::open(&dir, p.key.clone())
        .unwrap()
        .delete(A)
        .unwrap();
    assert_eq!(
        packs(&dir).len(),
        2,
        "the first pack still holds what the second backup uses"
    );
    assert_eq!(contents(&p, &dir, B).unwrap()[1].1, big);
    SiteStore::open(&dir, p.key.clone())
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
    let open = || SiteStore::open(&dir, p.key.clone()).unwrap();
    let mut w = Writer::begin(open(), A, None, false).unwrap();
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
        let mut w = Writer::begin(open(), A, None, false).unwrap();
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
    let w = Writer::begin(open(), A, None, false).unwrap();
    assert!(w.files.is_empty());
}

#[test]
fn a_full_disk_stops_it_and_the_older_backup_stays_good() {
    let p = place();
    let dir = made(&p);
    backup(&p, &dir, A, &[("one", noise(1, 5000))]);
    for room in [0, 10, 3000, 60_000] {
        let mut w = Writer::begin(
            SiteStore::open(&dir, p.key.clone()).unwrap(),
            B,
            None,
            false,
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
        SiteStore::open(&dir, p.key.clone()).unwrap(),
        B,
        None,
        false,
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
        SiteStore::open(&dir, p.key.clone()).unwrap(),
        A,
        None,
        false,
    )
    .unwrap();
    add(&mut w, "one", &noise(1, 100), PIECE).unwrap();
    drop(w);
    let away = p.root.with_extension("away");
    std::fs::rename(&p.root, &away).unwrap();
    for _ in 0..2 {
        assert!(matches!(
            SiteStore::open(&dir, p.key.clone()),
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
        SiteStore::open(&dir, p.key.clone()).unwrap(),
        A,
        None,
        false,
    )
    .unwrap();
    assert_eq!(w.files.len(), 1);
}

#[test]
fn one_folder_has_one_writer() {
    let p = place();
    let dir = made(&p);
    let first = SiteStore::open(&dir, p.key.clone()).unwrap();
    assert!(matches!(
        SiteStore::open(&dir, p.key.clone()),
        Err(StoreError::InUse)
    ));
    drop(first);
    SiteStore::open(&dir, p.key.clone()).unwrap();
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
    SiteStore::open(&dir, p.key.clone())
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
