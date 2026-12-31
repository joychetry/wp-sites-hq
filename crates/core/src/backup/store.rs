// SPDX-License-Identifier: GPL-3.0-or-later
//! One folder per site: `packs/` holds sealed pieces of content, `backups/` a sealed list per backup that says which
//! piece belongs to which file and table. The same content is kept once. What a run has so far is in a `.progress`
//! file next to the lists, so a killed one goes on.
//!
//! A pack is on the disk before the note about it, and a list before the database says there is a backup. Whatever no
//! list and no run names is left over from a crash.
//!
//! A folder may come from another computer or a disk that was in other hands. Without the key nobody can make a list, so
//! what is in one is as true as the site it came from; everything beside it (names, sizes, `about.json`, links in place
//! of files) is anybody's word.

use std::collections::{HashMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD_NO_PAD as B64;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

use super::keys::{BackupKey, Kind, SEAL_LEN, hex};
use super::place::{LOCK, Place};

/// The most bytes of content in one piece.
pub const PIECE: usize = 4 * 1024 * 1024;
/// A pack is closed before it gets bigger than this.
const PACK: u64 = 64 * 1024 * 1024;
/// Room a backup leaves on the disk, on top of the pack it is about to begin.
pub const RESERVE: u64 = 100 * 1024 * 1024;
const FORMAT: u64 = 1;
/// Lists and notes are only ever as big as this app made them.
const LIST_MAX: usize = 4 * 1024 * 1024 * 1024 - 1;
/// The biggest list that is read in a folder of another computer: some millions of files.
const LOOK_MAX: u64 = 1024 * 1024 * 1024;
/// Says a folder is the backup folder: an empty one may be where its disk belongs.
const MARK: &str = "wp-sites-hq-backups.json";
pub(super) const ABOUT: &str = "about.json";
/// `about.json` says a few words.
pub(super) const ABOUT_MAX: u64 = 64 * 1024;
/// More backups of one site than anybody has.
const LISTS_MAX: usize = 5000;

pub type Res<T> = Result<T, StoreError>;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error(
        "The backup folder isn't there: {0}. Connect the disk or choose another folder. Nothing was deleted."
    )]
    Gone(String),
    #[error("The disk with the backup folder is full.")]
    Full,
    #[error(
        "Another WP Sites HQ is using these backups, or was until a moment ago. Wait until it is done, or try again in ten minutes."
    )]
    InUse,
    #[error("These backups were made with another key, so they can't be opened here.")]
    OtherKey,
    #[error("These backups were made by a newer WP Sites HQ. Update the app.")]
    Newer,
    #[error("A part of the backup can't be read back from the disk. The disk may be failing.")]
    Damaged,
    #[error("Stopped.")]
    Stopped,
    /// Tests end the app here.
    #[cfg(test)]
    #[error("killed")]
    Killed,
    #[error("This folder has more in it than backups ever need, so it wasn't opened.")]
    TooMany,
    #[error(
        "Another program is using a file in the backup folder, for example a virus scanner or a sync program, or this app may not change it. Try again in a few minutes."
    )]
    Held,
    #[error("The backup folder couldn't be read or written: {0}")]
    Io(io::Error),
}

impl From<io::Error> for StoreError {
    fn from(e: io::Error) -> Self {
        match e.kind() {
            _ if is_held(&e) => Self::Held,
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => Self::Full,
            _ => Self::Io(e),
        }
    }
}

/// Where a piece of content is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "PieceRow", try_from = "PieceRow")]
pub struct Piece {
    /// SHA-256 of the content.
    pub hash: [u8; 32],
    /// Its place in the list's `packs`.
    pub pack: u32,
    pub at: u64,
    /// Sealed.
    pub len: u32,
    /// Opened.
    pub size: u32,
}

type PieceRow = (String, u32, u64, u32, u32);

impl From<Piece> for PieceRow {
    fn from(p: Piece) -> Self {
        (B64.encode(p.hash), p.pack, p.at, p.len, p.size)
    }
}

impl TryFrom<PieceRow> for Piece {
    type Error = &'static str;
    fn try_from((hash, pack, at, len, size): PieceRow) -> Result<Self, Self::Error> {
        let hash = B64.decode(hash).ok().and_then(|h| h.try_into().ok());
        Ok(Self {
            hash: hash.ok_or("not a SHA-256")?,
            pack,
            at,
            len,
            size,
        })
    }
}

fn no(b: &bool) -> bool {
    !b
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FileEntry {
    #[serde(rename = "r")]
    pub root: String,
    /// As the site names it: below the root, `b64:…` when it isn't UTF-8. Never a path on this computer.
    #[serde(rename = "p")]
    pub path: String,
    #[serde(rename = "s")]
    pub size: u64,
    #[serde(rename = "m")]
    pub mtime: i64,
    #[serde(rename = "c")]
    pub ctime: i64,
    #[serde(rename = "o")]
    pub mode: u32,
    #[serde(rename = "x")]
    pub pieces: Vec<Piece>,
    /// Changed in the second it was read, or about: its times can't show a later change.
    #[serde(rename = "f", skip_serializing_if = "no")]
    pub fresh: bool,
    /// It changed every time it was read, so its parts may be of different moments.
    #[serde(rename = "v", skip_serializing_if = "no")]
    pub moving: bool,
    /// All of it is here.
    #[serde(skip)]
    pub done: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FolderEntry {
    pub root: String,
    pub path: String,
    pub mode: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TableEntry {
    pub name: String,
    pub engine: String,
    /// `key`, or `count` when rows can only be counted through.
    pub paged: String,
    pub snapshot: bool,
    pub structure: String,
    pub structure_hash: String,
    pub rows: u64,
    pub bytes: u64,
    /// Answers it came in, and the site's clock at the first and the last.
    pub parts: u32,
    pub from: i64,
    pub to: i64,
    pub pieces: Vec<Piece>,
    /// Where to go on.
    pub next: Option<String>,
    pub done: bool,
    /// Why the rest is missing.
    pub error: Option<String>,
}

/// Something of the site that isn't in the backup, in the site's own words.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Missing {
    pub what: String,
    pub root: Option<String>,
    pub path: String,
    pub why: String,
}

/// A file the lists of a person left out. There is nothing of it in the backup but this.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LeftFile {
    #[serde(rename = "r")]
    pub root: String,
    #[serde(rename = "p")]
    pub path: String,
    #[serde(rename = "s")]
    pub size: u64,
}

/// Everything about one backup. Sealed: names are only in here.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct List {
    pub format: u64,
    pub site: String,
    pub url: String,
    pub started_at: i64,
    pub ended_at: i64,
    pub wordpress: String,
    pub php: String,
    pub prefix: String,
    pub multisite: bool,
    /// The site's `database`: server, version, charset, and `session`, the statements that set up a session to load it.
    pub database: serde_json::Value,
    pub roots: serde_json::Value,
    /// The site's `people` when the backup began: its administrators and the last user id.
    pub people: serde_json::Value,
    /// The site's `layout`: what a restore has to know when the site is down. Null in a backup of an older plugin.
    pub layout: serde_json::Value,
    pub packs: Vec<String>,
    pub files: Vec<FileEntry>,
    pub folders: Vec<FolderEntry>,
    pub tables: Vec<TableEntry>,
    pub missing: Vec<Missing>,
    /// What it was to leave out, and what that left out. Nothing in a backup from before there were such lists.
    pub leave_out: super::leave::LeaveOut,
    pub left: Vec<LeftFile>,
    /// Why it was made: you, schedule or update.
    pub why: String,
    /// Bytes it added to the folder.
    pub written: u64,
    /// The site's clock and the computer's were more than a day apart.
    pub odd_clock: bool,
}

impl List {
    pub fn pieces(&self) -> impl Iterator<Item = (Kind, &Piece)> {
        let files = self.files.iter().flat_map(|f| &f.pieces);
        let rows = self.tables.iter().flat_map(|t| &t.pieces);
        files
            .map(|p| (Kind::File, p))
            .chain(rows.map(|p| (Kind::Rows, p)))
    }
}

/// What a run notes down as it goes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Record {
    /// The next number in this run's packs: one it writes.
    Pack(String),
    /// The next number too: one an older backup wrote, with something in it that is used again.
    Use(String),
    /// Part of a file: `file` with that part's pieces only. One at 0 begins the file anew.
    Part {
        file: FileEntry,
        at: u64,
        last: bool,
    },
    /// Rows of a table: `table` with this answer's rows, bytes and pieces only. `first` begins the table anew.
    Rows { table: TableEntry, first: bool },
    /// The table isn't on the site any more, or everything read of the database is too old.
    NoTable(Option<String>),
}

// --- Folders and files

/// How often a file that is held is tried again, and after how long.
const PATIENCE: (u32, Duration) = if cfg!(all(test, not(windows))) {
    (5, Duration::from_millis(5))
} else {
    (25, Duration::from_millis(200))
};

/// Files in tests that are held: so many tries go well first, and then so many don't.
#[cfg(test)]
pub(super) static HELD: std::sync::Mutex<std::collections::BTreeMap<PathBuf, (u32, u32)>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());
#[cfg(test)]
#[derive(Debug, thiserror::Error)]
#[error("held by a test")]
struct HeldByTest;

/// What a test does right before each thing this thread does with a file: an error in place of it, or a panic, which
/// ends it there as a crash would.
#[cfg(test)]
type OnAct = Box<dyn FnMut(&Path) -> io::Result<()>>;
#[cfg(test)]
thread_local! {
    pub(super) static ON_ACT: std::cell::RefCell<Option<OnAct>> = const { std::cell::RefCell::new(None) };
}

/// Another program (a virus scanner, a sync client) has the file open on Windows. One that is deleted while somebody
/// has it open says so too, until they let go. Missing rights look the same.
pub(super) fn is_held(e: &io::Error) -> bool {
    #[cfg(test)]
    if e.get_ref().is_some_and(|e| e.is::<HeldByTest>()) {
        return true;
    }
    // Access denied, sharing violation, lock violation.
    cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 33))
}

/// Do something with a file or folder once. Only here can tests hold it.
pub(super) fn act_on<T>(path: &Path, act: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    #[cfg(test)]
    if let Some(mut on) = ON_ACT.take() {
        let r = on(path);
        ON_ACT.set(Some(on));
        r?;
    }
    #[cfg(test)]
    match HELD.lock().unwrap().get_mut(path) {
        Some((well @ 1.., _)) => *well -= 1,
        Some((_, n @ 1..)) => {
            *n -= 1;
            return Err(io::Error::other(HeldByTest));
        }
        _ => {}
    }
    let _ = path;
    act()
}

/// Do something with a file or folder that may be held for a moment. No other error is waited for.
pub(crate) fn patiently<T>(path: &Path, mut act: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut tries = 0;
    loop {
        match act_on(path, &mut act) {
            Err(e) if is_held(&e) && tries < PATIENCE.0 => {
                tries += 1;
                std::thread::sleep(PATIENCE.1);
            }
            r => return r,
        }
    }
}

/// `None` for what isn't there or can't be used. One that is held may well be good, so that stays an error.
pub(super) fn unless_held<T>(r: io::Result<T>) -> io::Result<Option<T>> {
    match r {
        Err(e) if is_held(&e) => Err(e),
        r => Ok(r.ok()),
    }
}

/// Whether there is a file, asked often, so without waiting. One that is held is there.
pub(super) fn is_there(path: &Path) -> bool {
    act_on(path, || std::fs::symlink_metadata(path)).map_or_else(|e| is_held(&e), |m| m.is_file())
}

/// A new name is only safe on the disk once its folder is.
pub(super) fn sync_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    match File::open(dir)?.sync_all() {
        // Some network folders can't.
        Err(e) if matches!(e.kind(), ErrorKind::InvalidInput | ErrorKind::Unsupported) => {}
        r => return r,
    }
    let _ = dir;
    Ok(())
}

fn beside(path: &Path) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(".part");
    p.into()
}

/// How long a file is, if it is one: a link could lead anywhere, and reading a pipe never ends.
pub(super) fn plain_file(path: &Path) -> io::Result<u64> {
    let m = patiently(path, || std::fs::symlink_metadata(path))?;
    if m.is_file() {
        Ok(m.len())
    } else {
        Err(io::Error::new(ErrorKind::InvalidData, "not a file"))
    }
}

fn read_plain(path: &Path, most: u64) -> io::Result<Vec<u8>> {
    if plain_file(path)? > most {
        return Err(io::Error::new(ErrorKind::InvalidData, "too big"));
    }
    patiently(path, || std::fs::read(path))
}

/// Open a file that isn't there yet for writing.
pub(super) fn make_new(path: &Path) -> io::Result<File> {
    patiently(path, || {
        let mut o = OpenOptions::new();
        o.write(true).create_new(true).open(path)
    })
}

/// Make a folder and the ones above it. One that was just deleted may be held.
pub(super) fn make_dir(path: &Path) -> io::Result<()> {
    patiently(path, || std::fs::create_dir_all(path))
}

/// Whole or not at all.
pub(super) fn write_whole(path: &Path, bytes: &[u8]) -> Res<()> {
    let part = beside(path);
    // Left by a crash, or a link somebody put there.
    remove(&part)?;
    let mut f = make_new(&part)?;
    if let Err(e) = f.write_all(bytes).and_then(|()| f.sync_all()) {
        drop(f);
        let _ = std::fs::remove_file(&part);
        return Err(e.into());
    }
    drop(f);
    put_in_place(&part, path)
}

fn put_in_place(part: &Path, path: &Path) -> Res<()> {
    patiently(path, || std::fs::rename(part, path))?;
    Ok(sync_dir(path.parent().expect("a file in a folder"))?)
}

pub(super) fn remove(path: &Path) -> io::Result<()> {
    match patiently(path, || std::fs::remove_file(path)) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        r => r,
    }
}

/// A file that says something by being there, in a folder others are in too: whoever was first, it is there.
fn put_mark(path: &Path, text: &[u8]) -> Res<()> {
    let mut f = match make_new(path) {
        Err(e) if e.kind() == ErrorKind::AlreadyExists && is_there(path) => return Ok(()),
        r => r?,
    };
    f.write_all(text)?;
    f.sync_all()?;
    Ok(sync_dir(path.parent().expect("a file in a folder"))?)
}

/// Make a folder the backup folder.
pub fn make_root(root: &Path) -> Res<()> {
    make_dir(root)?;
    if !root_ready(root) {
        mark_root(root)?;
    }
    Ok(())
}

/// Whether the backup folder is there, and not just the place where its disk belongs.
pub fn root_ready(root: &Path) -> bool {
    is_there(&root.join(MARK))
}

/// Its first file: with it the folder is the backup folder.
pub(super) fn mark_root(root: &Path) -> Res<()> {
    let text = json!({ "format": FORMAT, "about": "Encrypted backups made by WP Sites HQ. Keep this file." });
    put_mark(&root.join(MARK), text.to_string().as_bytes())
}

/// This app has nothing in there any more. It stays the backup folder, and `false`, while others have.
pub(super) fn unmark_root(root: &Path) -> Res<bool> {
    let others = || -> io::Result<bool> {
        let mut all = std::fs::read_dir(root)?.flatten();
        Ok(all.any(|e| is_there(&e.path().join(ABOUT))))
    };
    if !others()? {
        remove(&root.join(MARK))?;
        // Whoever makes a folder looks for the mark after its label, so one of the two sees the other.
        if !others()? {
            return Ok(true);
        }
    }
    mark_root(root)?;
    Ok(false)
}

fn ready(root: &Path) -> Res<()> {
    if root_ready(root) {
        return Ok(());
    }
    Err(StoreError::Gone(root.display().to_string()))
}

/// Room on the disk a folder is on, for this user. `None` when the system doesn't say.
pub fn free(dir: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        let s = rustix::fs::statvfs(dir).ok()?;
        Some(s.f_bavail.saturating_mul(s.f_frsize))
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let wide: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
        let mut free = 0u64;
        // SAFETY: the path ends with a NUL and outlives the call; the two other results may be null.
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut free,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some(free)
    }
}

/// Bytes the files in a folder take.
pub fn used(dir: &Path) -> u64 {
    let Ok(all) = std::fs::read_dir(dir) else {
        return 0;
    };
    all.flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => used(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

/// A new name for a pack or a list: says nothing about what is in it.
pub fn random_name() -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("the system has random numbers");
    hex(&b)
}

fn is_name(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The folder for a site's backups: `corner-bakery-7`. It is whose `create_dir` made it, from then on and for good: that
/// is the one step only one can do, on every disk. All others go by one that doesn't say it is theirs, also an empty
/// one: somebody may be making it just now. What a crash leaves of one stays.
pub fn make_site(root: &Path, name: &str, id: i64, url: &str, key: &BackupKey) -> Res<PathBuf> {
    ready(root)?;
    let words: String = name
        .chars()
        .map(|c| match c {
            c if c.is_ascii_alphanumeric() => c.to_ascii_lowercase(),
            _ => ' ',
        })
        .take(40)
        .collect();
    let words: Vec<&str> = words.split_whitespace().collect();
    let base = match words.join("-") {
        w if w.is_empty() => format!("site-{id}"),
        w => format!("{w}-{id}"),
    };
    let about = json!({ "format": FORMAT, "app": "WP Sites HQ", "key": key.id(), "site": name, "url": url });
    for n in 1..1000 {
        let dir = root.join(if n == 1 {
            base.clone()
        } else {
            format!("{base}-{n}")
        });
        match patiently(&dir, || std::fs::create_dir(&dir)) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                // Held, it may be this site's own: then a second one would begin with everything.
                if is_of(&dir, url, key)? {
                    return Ok(dir);
                }
                continue;
            }
            Err(e) => return Err(e.into()),
        }
        let label = dir.join(ABOUT);
        let fill = || {
            crate::paths::ensure_private_dir(&dir)?;
            make_dir(&dir.join("packs"))?;
            make_dir(&dir.join("backups"))?;
            write_whole(&label, about.to_string().as_bytes())
        };
        if let Err(e) = fill() {
            // Its own, and only what is empty. With its label it is whole, and found again.
            let _ = remove(&beside(&label));
            if !is_there(&label) {
                for d in [dir.join("packs"), dir.join("backups"), dir] {
                    let _ = patiently(&d, || std::fs::remove_dir(&d));
                }
            }
            return Err(e);
        }
        // An app that left the folder just now may have taken the mark along.
        ready(root)?;
        return Ok(dir);
    }
    Err(io::Error::other("too many folders with that name").into())
}

/// What a site's folder says it is. `None`: it isn't one. An error only when it is held, so nobody knows.
pub(super) fn read_about(dir: &Path) -> io::Result<Option<serde_json::Value>> {
    let m = unless_held(patiently(dir, || std::fs::symlink_metadata(dir)))?;
    if !m.is_some_and(|m| m.is_dir()) {
        return Ok(None);
    }
    let about = unless_held(read_plain(&dir.join(ABOUT), ABOUT_MAX))?;
    Ok(about.and_then(|b| serde_json::from_slice(&b).ok()))
}

/// A site's folder that was used for this address before, wherever its name comes from.
pub(super) fn is_of(dir: &Path, url: &str, key: &BackupKey) -> Res<bool> {
    Ok(read_about(dir)?.is_some_and(|a| a["key"] == key.id() && a["url"] == url))
}

// --- Reading

/// A site's folder. Whoever changes something in it holds it alone.
pub struct SiteStore {
    dir: PathBuf,
    key: Arc<BackupKey>,
    open: Option<(String, File)>,
    /// `None`: only to look, and nothing at all is written.
    place: Option<Place>,
}

fn keep_path(dir: &Path, name: &str) -> PathBuf {
    dir.join("backups").join(format!("{name}.keep"))
}

/// Mark a backup to stay, or take that back. Needs nobody out of the folder: the mark is a file of its own.
pub fn keep_mark(dir: &Path, name: &str, on: bool) -> Res<()> {
    if !root_ready(dir.parent().unwrap_or(dir)) || !dir.is_dir() {
        return Err(StoreError::Gone(dir.display().to_string()));
    }
    if on {
        put_mark(&keep_path(dir, name), b"")
    } else {
        Ok(remove(&keep_path(dir, name))?)
    }
}

/// The lists in a site's folder, each of which was opened.
pub struct Lists {
    pub names: HashSet<String>,
    /// Marked by a person to stay.
    pub kept: HashSet<String>,
    /// Deleted, by this app or another one on this folder.
    pub gone: HashSet<String>,
}

/// Each piece of a list once, as they lie on the disk.
fn in_order(list: &List) -> Vec<(Kind, &Piece)> {
    let mut all: Vec<(Kind, &Piece)> = list.pieces().collect();
    all.sort_by_key(|(_, p)| (p.pack, p.at));
    all.dedup_by_key(|(_, p)| (p.pack, p.at));
    all
}

impl SiteStore {
    /// `me` is `place::name_of` this app.
    pub fn open(dir: &Path, key: Arc<BackupKey>, me: &str) -> Res<Self> {
        let mut s = Self::look(dir, key)?;
        s.place = Some(Place::take(dir, me)?);
        Ok(s)
    }

    /// Only to read, also from a folder that isn't this computer's.
    pub fn look(dir: &Path, key: Arc<BackupKey>) -> Res<Self> {
        ready(dir.parent().unwrap_or(dir))?;
        let Some(about) = read_about(dir)? else {
            return Err(StoreError::Gone(dir.display().to_string()));
        };
        if about["format"].as_u64().is_none_or(|f| f > FORMAT) {
            return Err(StoreError::Newer);
        }
        if about["key"] != key.id() {
            return Err(StoreError::OtherKey);
        }
        Ok(Self {
            dir: dir.to_owned(),
            key,
            open: None,
            place: None,
        })
    }

    fn sure(&self) -> Res<()> {
        self.place.as_ref().ok_or(StoreError::InUse)?.sure()
    }

    fn list_path(&self, name: &str) -> PathBuf {
        self.dir.join("backups").join(format!("{name}.list"))
    }

    fn progress_path(&self, name: &str) -> PathBuf {
        self.dir.join("backups").join(format!("{name}.progress"))
    }

    /// Beside a list: a person wants to keep this backup.
    fn keep_path(&self, name: &str) -> PathBuf {
        keep_path(&self.dir, name)
    }

    /// In place of a list: it was deleted on purpose, for another app that still knows of it.
    fn gone_path(&self, name: &str) -> PathBuf {
        self.dir.join("backups").join(format!("{name}.gone"))
    }

    fn pack_path(&self, name: &str) -> PathBuf {
        self.dir.join("packs").join(format!("{name}.pack"))
    }

    pub fn read_list(&self, name: &str) -> Res<List> {
        let most = match self.place {
            Some(_) => LIST_MAX as u64,
            None => LOOK_MAX,
        };
        let sealed = match read_plain(&self.list_path(name), most) {
            Ok(b) => b,
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::InvalidData) => {
                return Err(StoreError::Damaged);
            }
            Err(e) => return Err(e.into()),
        };
        let plain = self
            .key
            .open(Kind::List, name.as_bytes(), &sealed, LIST_MAX);
        let list: List = serde_json::from_slice(&plain.ok_or(StoreError::Damaged)?)
            .map_err(|_| StoreError::Damaged)?;
        if list.format > FORMAT {
            return Err(StoreError::Newer);
        }
        // They become paths.
        if !list.packs.iter().all(|p| is_name(p)) {
            return Err(StoreError::Damaged);
        }
        Ok(list)
    }

    /// The content of a piece, which is certain to be what was stored.
    pub fn piece(&mut self, packs: &[String], kind: Kind, p: &Piece) -> Res<Vec<u8>> {
        let name = packs.get(p.pack as usize).ok_or(StoreError::Damaged)?;
        if p.size as usize > PIECE || p.len as usize > PIECE + SEAL_LEN {
            return Err(StoreError::Damaged);
        }
        if self.open.as_ref().is_none_or(|(n, _)| n != name) {
            let path = self.pack_path(name);
            let open = |p: &Path| plain_file(p).and_then(|_| patiently(p, || File::open(p)));
            let file = match open(&path) {
                Err(e) if e.kind() == ErrorKind::NotFound => open(&beside(&path)),
                r => r,
            };
            let file = file.map_err(|e| match e.kind() {
                ErrorKind::NotFound | ErrorKind::InvalidData => StoreError::Damaged,
                _ => e.into(),
            })?;
            self.open = Some((name.clone(), file));
        }
        let (_, file) = self.open.as_mut().expect("just opened");
        let mut sealed = vec![0; p.len as usize];
        file.seek(SeekFrom::Start(p.at))?;
        file.read_exact(&mut sealed).map_err(|e| match e.kind() {
            ErrorKind::UnexpectedEof => StoreError::Damaged,
            _ => e.into(),
        })?;
        let plain = self.key.open(kind, &p.hash, &sealed, p.size as usize);
        plain
            .filter(|d| d.len() == p.size as usize && <[u8; 32]>::from(Sha256::digest(d)) == p.hash)
            .ok_or(StoreError::Damaged)
    }

    /// Read back a backup's pieces, or only those in the packs `only` names: the ones that don't open. `go` hears how
    /// many bytes were read and can stop it.
    pub fn check(
        &mut self,
        name: &str,
        only: Option<&HashSet<String>>,
        go: &dyn Fn(u64) -> bool,
    ) -> Res<HashSet<[u8; 32]>> {
        let list = self.read_list(name)?;
        self.check_list(&list, only, go)
    }

    fn check_list(
        &mut self,
        list: &List,
        only: Option<&HashSet<String>>,
        go: &dyn Fn(u64) -> bool,
    ) -> Res<HashSet<[u8; 32]>> {
        let all = in_order(list);
        let mut bad = HashSet::new();
        let mut sizes = HashMap::new();
        for (kind, p) in all {
            if let Some(name) = list.packs.get(p.pack as usize)
                && only.is_some_and(|o| !o.contains(name))
            {
                // Not read now, but it has to be there.
                let size = match sizes.get(&p.pack) {
                    Some(size) => *size,
                    None => {
                        let size = self.pack_size(name)?.unwrap_or(0);
                        sizes.insert(p.pack, size);
                        size
                    }
                };
                if size < p.at.saturating_add(u64::from(p.len)) {
                    bad.insert(p.hash);
                }
                continue;
            }
            match self.piece(&list.packs, kind, p) {
                Ok(_) => {}
                Err(StoreError::Damaged) => {
                    bad.insert(p.hash);
                }
                // A bad place on a disk is an error of its own, unless the whole folder went.
                Err(StoreError::Io(_)) if self.there() => {
                    bad.insert(p.hash);
                    self.open = None;
                }
                Err(e) => return Err(e),
            }
            if !go(u64::from(p.size)) {
                return Err(StoreError::Stopped);
            }
        }
        Ok(bad)
    }

    fn there(&self) -> bool {
        root_ready(self.dir.parent().unwrap_or(&self.dir)) && is_there(&self.dir.join(ABOUT))
    }

    /// `None`: it isn't there. One that is held is an error, and not a pack that is lost.
    fn pack_size(&self, name: &str) -> io::Result<Option<u64>> {
        let path = self.pack_path(name);
        match unless_held(plain_file(&path))? {
            None => unless_held(plain_file(&beside(&path))),
            size => Ok(size),
        }
    }

    /// The names of all lists there are, opened or not.
    pub fn lists(&self) -> Res<Vec<String>> {
        let all = self.names(".list")?;
        if all.len() > LISTS_MAX {
            return Err(StoreError::TooMany);
        }
        Ok(all)
    }

    pub fn is_kept(&self, name: &str) -> bool {
        self.keep_path(name).exists()
    }

    /// It was deleted, by another app on this folder.
    pub fn is_gone(&self, name: &str) -> bool {
        self.gone_path(name).exists() && !self.list_path(name).exists()
    }

    /// The names in `backups/` that end with this.
    fn names(&self, end: &str) -> Res<Vec<String>> {
        let mut out = vec![];
        for e in std::fs::read_dir(self.dir.join("backups"))? {
            let name = e?.file_name();
            if let Some(n) = name.to_str().and_then(|n| n.strip_suffix(end))
                && is_name(n)
            {
                out.push(n.to_owned());
            }
        }
        Ok(out)
    }

    /// A run's notes that are whole, and where they end.
    fn read_progress(&self, name: &str) -> Res<(Vec<Vec<Record>>, u64)> {
        let bytes = match read_plain(&self.progress_path(name), u64::MAX) {
            Ok(b) => b,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok((vec![], 0)),
            Err(e) => return Err(e.into()),
        };
        let (mut out, mut at) = (vec![], 0usize);
        while let Some(len) = bytes.get(at..at + 4) {
            let len = u32::from_le_bytes(len.try_into().expect("4 bytes")) as usize;
            let Some(sealed) = bytes.get(at + 4..at + 4 + len) else {
                break;
            };
            let label = frame_name(name, out.len());
            let plain = self.key.open(Kind::Progress, &label, sealed, LIST_MAX);
            let Some(records) = plain.and_then(|p| serde_json::from_slice(&p).ok()) else {
                break;
            };
            out.push(records);
            at += 4 + len;
        }
        Ok((out, at as u64))
    }

    /// Show every list to `each`, delete the ones `go` picks, then clear what a crash left: unfinished files, and packs no
    /// list and no run names. Returns what `go` picked. One list that doesn't open, and nothing is deleted at all:
    /// nobody knows which packs are its, nor whether it is the last good one.
    fn survey(
        &self,
        mut each: impl FnMut(&str, List),
        go: impl FnOnce(&Lists) -> Vec<String>,
    ) -> Res<Vec<String>> {
        let mut packs: HashMap<String, Vec<String>> = HashMap::new();
        let mut sure = true;
        for name in self.names(".list")? {
            match self.read_list(&name) {
                Ok(list) => {
                    packs.insert(name.clone(), list.packs.clone());
                    each(&name, list);
                }
                Err(StoreError::Damaged | StoreError::Newer) => sure = false,
                Err(e) => return Err(e),
            }
        }
        if !sure {
            return Ok(vec![]);
        }
        let some = |end| Ok::<_, StoreError>(self.names(end)?.into_iter().collect());
        let lists = Lists {
            names: packs.keys().cloned().collect(),
            kept: some(".keep")?,
            gone: some(".gone")?,
        };
        let picked = go(&lists);
        // Another one may have come while this one slept, so this is asked before each.
        self.sure()?;
        for name in &picked {
            self.sure()?;
            self.forget(name)?;
            packs.remove(name);
        }
        let mut used: HashSet<String> = packs.into_values().flatten().collect();
        for name in self.names(".progress")? {
            for r in self.read_progress(&name)?.0.into_iter().flatten() {
                if let Record::Pack(p) | Record::Use(p) = r {
                    used.insert(p);
                }
            }
        }
        for name in self.names(".list.part")? {
            let _ = remove(&beside(&self.list_path(&name)));
        }
        for e in std::fs::read_dir(self.dir.join("packs"))? {
            let e = e?;
            let name = e.file_name();
            let name = name.to_str().unwrap_or_default();
            let pack = name
                .strip_suffix(".pack")
                .or_else(|| name.strip_suffix(".pack.part"));
            // One that can't go now goes next time.
            if pack.is_some_and(|p| is_name(p) && !used.contains(p)) {
                self.sure()?;
                let _ = remove(&e.path());
            }
        }
        Ok(picked)
    }

    pub fn tidy(&self) -> Res<()> {
        self.survey(|_, _| {}, |_| vec![]).map(drop)
    }

    /// Delete the backups `go` picks from all there are, and the packs nothing else uses.
    pub fn thin(&self, go: impl FnOnce(&Lists) -> Vec<String>) -> Res<Vec<String>> {
        self.survey(|_, _| {}, go)
    }

    /// Take a list away. The mark in its place comes first: a list that is only missing means something is wrong.
    fn forget(&self, name: &str) -> Res<()> {
        // Without room even for that the list goes all the same: then another app deletes nothing.
        let _ = write_whole(&self.gone_path(name), b"");
        remove(&self.list_path(name))?;
        Ok(remove(&self.keep_path(name))?)
    }

    /// Delete a backup, or what an unfinished one has, then the packs nothing else uses.
    pub fn delete(self, name: &str) -> Res<()> {
        self.sure()?;
        if self.list_path(name).exists() {
            self.forget(name)?;
        }
        remove(&self.progress_path(name))?;
        self.tidy()?;
        if self.names(".list")?.is_empty() && self.names(".progress")?.is_empty() {
            self.sure()?;
            for end in ["gone", "keep"] {
                for name in self.names(&format!(".{end}"))? {
                    remove(&self.dir.join("backups").join(format!("{name}.{end}")))?;
                }
            }
            let Self { dir, place, .. } = self;
            // Nothing of the site is left, unless somebody put a file of their own in here.
            let _ = std::fs::remove_dir(dir.join("packs"));
            if std::fs::remove_dir(dir.join("backups")).is_ok() {
                let _ = remove(&dir.join(ABOUT));
            }
            drop(place);
            let _ = remove(&dir.join(LOCK));
            let _ = std::fs::remove_dir(&dir);
        }
        Ok(())
    }

    /// The unfinished backups of an app that isn't coming back.
    pub fn drop_unfinished(&self) -> Res<()> {
        self.sure()?;
        for name in self.names(".progress")? {
            remove(&self.progress_path(&name))?;
        }
        self.tidy()
    }
}

fn frame_name(name: &str, n: usize) -> Vec<u8> {
    format!("{name}#{n}").into_bytes()
}

// --- Writing

/// What a finished backup took.
#[derive(Debug)]
pub struct Finished {
    /// Bytes it added to the disk.
    pub written: u64,
}

struct OpenPack {
    name: String,
    file: File,
    len: u64,
}

/// Where the site's folder has some content.
#[derive(Clone)]
struct Known {
    pack: Arc<str>,
    at: u64,
    len: u32,
    size: u32,
    /// When it was read back there the last time, as far as a backup that isn't damaged says. 0: not known.
    read: i64,
}

/// One backup being made. Any error ends it: what is noted by then is what the next one goes on with.
pub struct Writer {
    store: SiteStore,
    name: String,
    /// The packs this backup uses. A piece's `pack` is a place in here.
    packs: Vec<String>,
    numbers: HashMap<String, u32>,
    /// The ones it wrote itself.
    own: HashSet<String>,
    pack: Option<OpenPack>,
    notes: File,
    frames: usize,
    unsaved: Vec<Record>,
    known: HashMap<(Kind, [u8; 32]), Known>,
    /// Pieces of older backups are read before they are used again, as some of them are damaged.
    careful: bool,
    /// The files of the last complete backup, and its packs.
    before: HashMap<(String, String), FileEntry>,
    before_packs: Vec<String>,
    pub files: HashMap<(String, String), FileEntry>,
    pub tables: HashMap<String, TableEntry>,
    /// The disk is full after so many more bytes.
    #[cfg(test)]
    pub room: Option<u64>,
}

/// How far the notes say each pack goes.
fn pack_ends(frames: &[Vec<Record>]) -> Vec<(String, bool, u64)> {
    let mut out: Vec<(String, bool, u64)> = vec![];
    for r in frames.iter().flatten() {
        let pieces = match r {
            Record::Pack(p) | Record::Use(p) => {
                out.push((p.clone(), matches!(r, Record::Pack(_)), 0));
                continue;
            }
            Record::Part { file, .. } => &file.pieces,
            Record::Rows { table, .. } => &table.pieces,
            Record::NoTable(_) => continue,
        };
        for p in pieces {
            if let Some((_, _, end)) = out.get_mut(p.pack as usize) {
                *end = (*end).max(p.at + u64::from(p.len));
            }
        }
    }
    out
}

impl Writer {
    /// Begin the backup `name`, or go on with it. `previous` is the last complete one: files that didn't change since
    /// are taken from it. `read`: by list, since when all of it is known to have been read back.
    pub fn begin(
        store: SiteStore,
        name: &str,
        previous: Option<&str>,
        careful: bool,
        read: &HashMap<String, i64>,
    ) -> Res<Self> {
        // Deleting the last backup takes them away before the label, and may have been cut short there.
        for d in ["packs", "backups"] {
            let _ = std::fs::create_dir(store.dir.join(d));
        }
        let (mut frames, mut end) = store.read_progress(name)?;
        let mut ends = pack_ends(&frames);
        // The notes come after what they are about, so a pack that is shorter lost something.
        let mut short = false;
        for (p, _, end) in &ends {
            short |= store.pack_size(p)?.unwrap_or(0) < *end;
        }
        if short {
            (frames, ends, end) = (vec![], vec![], 0);
        }
        let path = store.progress_path(name);
        let mut notes = patiently(&path, || {
            let mut o = OpenOptions::new();
            o.write(true).create(true).truncate(false).open(&path)
        })?;
        notes.set_len(end)?;
        notes.seek(SeekFrom::Start(end))?;
        notes.sync_all()?;
        sync_dir(&store.dir.join("backups"))?;
        for (pack, _, end) in &ends {
            let path = store.pack_path(pack);
            let part = beside(&path);
            if part.exists() {
                let f = patiently(&part, || OpenOptions::new().write(true).open(&part))?;
                f.set_len(*end)?;
                f.sync_all()?;
                drop(f);
                put_in_place(&part, &path)?;
            }
        }
        let mut w = Self {
            store,
            name: name.to_owned(),
            packs: vec![],
            numbers: HashMap::new(),
            own: ends.into_iter().filter(|e| e.1).map(|e| e.0).collect(),
            pack: None,
            notes,
            frames: frames.len(),
            unsaved: vec![],
            known: HashMap::new(),
            careful,
            before: HashMap::new(),
            before_packs: vec![],
            files: HashMap::new(),
            tables: HashMap::new(),
            #[cfg(test)]
            room: None,
        };
        // Also of tables that were started over since: the same rows aren't stored twice.
        let mut rows: Vec<Piece> = vec![];
        for r in frames.into_iter().flatten() {
            if let Record::Rows { table, .. } = &r {
                rows.extend(&table.pieces);
            }
            w.apply(r);
        }
        let mut known: HashMap<(Kind, [u8; 32]), Known> = HashMap::new();
        let mut learn = |kind: Kind, p: &Piece, names: &[Arc<str>], read: i64| {
            let Some(pack) = names.get(p.pack as usize) else {
                return;
            };
            let here = Known {
                pack: pack.clone(),
                at: p.at,
                len: p.len,
                size: p.size,
                read,
            };
            let k = known.entry((kind, p.hash)).or_insert_with(|| here.clone());
            if (&k.pack, k.at) == (pack, p.at) {
                k.read = k.read.max(read);
            } else if read > k.read && !w.numbers.contains_key(&*k.pack) {
                // The place that was read last, unless this backup has noted the other one already.
                *k = here;
            }
        };
        let shared = |packs: &[String]| {
            packs
                .iter()
                .map(|p| p.as_str().into())
                .collect::<Vec<Arc<str>>>()
        };
        let names = shared(&w.packs);
        for p in w.files.values().flat_map(|f| &f.pieces) {
            learn(Kind::File, p, &names, 0);
        }
        for p in &rows {
            learn(Kind::Rows, p, &names, 0);
        }
        let (mut before, mut before_packs) = (HashMap::new(), vec![]);
        let learn_all = |list_name: &str, list: List| {
            let names = shared(&list.packs);
            let read = read.get(list_name).copied().unwrap_or(0);
            for (kind, p) in list.pieces() {
                learn(kind, p, &names, read);
            }
            if previous == Some(list_name) {
                let named = |f: FileEntry| ((f.root.clone(), f.path.clone()), f);
                before = list.files.into_iter().map(named).collect();
                before_packs = list.packs;
            }
        };
        w.store.survey(learn_all, |_| vec![])?;
        (w.known, w.before, w.before_packs) = (known, before, before_packs);
        Ok(w)
    }

    fn apply(&mut self, r: Record) {
        match r {
            Record::Pack(p) | Record::Use(p) => {
                self.numbers.insert(p.clone(), self.packs.len() as u32);
                self.packs.push(p);
            }
            Record::Part { file, at, last } => {
                let f = self.files.entry((file.root.clone(), file.path.clone()));
                let f = f.or_default();
                let mut pieces = std::mem::take(&mut f.pieces);
                if at == 0 {
                    pieces.clear();
                }
                pieces.extend(&file.pieces);
                *f = FileEntry {
                    pieces,
                    done: last,
                    ..file
                };
            }
            Record::Rows { table, first } => {
                let t = self.tables.entry(table.name.clone()).or_default();
                if first {
                    *t = table;
                    return;
                }
                t.pieces.extend(&table.pieces);
                t.rows += table.rows;
                t.bytes += table.bytes;
                t.parts += table.parts;
                (t.to, t.next, t.done, t.error) = (table.to, table.next, table.done, table.error);
            }
            Record::NoTable(Some(name)) => drop(self.tables.remove(&name)),
            Record::NoTable(None) => self.tables.clear(),
        }
    }

    /// The number of a pack in this backup.
    fn number(&mut self, pack: &str) -> u32 {
        if let Some(n) = self.numbers.get(pack) {
            return *n;
        }
        self.unsaved.push(Record::Use(pack.to_owned()));
        self.apply(Record::Use(pack.to_owned()));
        self.packs.len() as u32 - 1
    }

    /// The older piece with this content, if it can be used again.
    fn again(&mut self, kind: Kind, hash: [u8; 32], size: u32) -> Res<Option<Piece>> {
        let k = self.known.get(&(kind, hash)).filter(|k| k.size == size);
        let Some(k) = k.cloned() else {
            return Ok(None);
        };
        let mut p = Piece {
            hash,
            pack: 0,
            at: k.at,
            len: k.len,
            size,
        };
        if !self.own.contains(&*k.pack) {
            let there = if self.careful {
                let packs = [k.pack.to_string()];
                match self.store.piece(&packs, kind, &p) {
                    // Waiting for it again with each of its pieces would take hours.
                    Err(StoreError::Held) => return Err(StoreError::Held),
                    r => r.is_ok(),
                }
            } else {
                self.store.pack_size(&k.pack)?.unwrap_or(0) >= p.at + u64::from(p.len)
            };
            if !there {
                return Ok(None);
            }
        }
        p.pack = self.number(&k.pack);
        Ok(Some(p))
    }

    /// Take a file from the backup before, or from what this one has, if the site still has it with the same size and
    /// times.
    pub fn unchanged(&mut self, file: &FileEntry) -> Res<bool> {
        let key = (file.root.clone(), file.path.clone());
        let same = |f: &FileEntry| {
            !f.fresh && (f.size, f.mtime, f.ctime) == (file.size, file.mtime, file.ctime)
        };
        if let Some(f) = self.files.get_mut(&key).filter(|f| f.done && same(f)) {
            f.mode = file.mode;
            return Ok(true);
        }
        let Some(old) = self.before.get(&key).filter(|f| same(f) && !f.moving) else {
            return Ok(false);
        };
        let old = old.clone();
        let mut pieces = Vec::with_capacity(old.pieces.len());
        for p in &old.pieces {
            match self.again(Kind::File, p.hash, p.size)? {
                Some(p) => pieces.push(p),
                None => return Ok(false),
            }
        }
        let f = FileEntry {
            mode: file.mode,
            done: true,
            pieces,
            ..old
        };
        self.files.insert(key, f);
        Ok(true)
    }

    /// How much of a file is here from before a stop, if the site still has it with the same size and times.
    pub fn begun(&self, file: &FileEntry) -> u64 {
        self.files
            .get(&(file.root.clone(), file.path.clone()))
            .filter(|f| !f.done && !f.fresh && !f.moving)
            .filter(|f| (f.size, f.mtime, f.ctime) == (file.size, file.mtime, file.ctime))
            .map_or(0, |f| f.pieces.iter().map(|p| u64::from(p.size)).sum())
    }

    /// Store content, unless the site's folder has it already.
    pub fn put(&mut self, kind: Kind, data: &[u8]) -> Res<Piece> {
        debug_assert!(!data.is_empty() && data.len() <= PIECE);
        let hash: [u8; 32] = Sha256::digest(data).into();
        let size = data.len() as u32;
        if let Some(p) = self.again(kind, hash, size)? {
            return Ok(p);
        }
        let sealed = self.store.key.seal(kind, &hash, data);
        let len = sealed.len() as u64;
        if self.pack.as_ref().is_some_and(|p| p.len + len > PACK) {
            self.close_pack()?;
        }
        if self.pack.is_none() {
            self.open_pack()?;
        }
        #[cfg(test)]
        self.take_room(len)?;
        let pack = self.pack.as_mut().expect("just opened");
        pack.file.write_all(&sealed)?;
        let p = Piece {
            hash,
            pack: self.numbers[&pack.name],
            at: pack.len,
            len: len as u32,
            size,
        };
        pack.len += len;
        let known = Known {
            pack: pack.name.as_str().into(),
            at: p.at,
            len: p.len,
            size,
            read: 0,
        };
        self.known.insert((kind, hash), known);
        Ok(p)
    }

    #[cfg(test)]
    fn take_room(&mut self, len: u64) -> Res<()> {
        if let Some(room) = &mut self.room {
            *room = room.checked_sub(len).ok_or(StoreError::Full)?;
        }
        Ok(())
    }

    fn open_pack(&mut self) -> Res<()> {
        // Before the disk is really full: this computer needs some of it to go on working.
        if free(&self.store.dir).is_some_and(|f| f < PACK + RESERVE) {
            return Err(StoreError::Full);
        }
        let name = random_name();
        let file = make_new(&beside(&self.store.pack_path(&name)))?;
        sync_dir(&self.store.dir.join("packs"))?;
        self.own.insert(name.clone());
        self.unsaved.push(Record::Pack(name.clone()));
        self.apply(Record::Pack(name.clone()));
        self.pack = Some(OpenPack { name, file, len: 0 });
        Ok(())
    }

    fn close_pack(&mut self) -> Res<()> {
        let Some(OpenPack { name, file, .. }) = self.pack.take() else {
            return Ok(());
        };
        file.sync_all()?;
        drop(file);
        // Windows may not rename a file that is open for reading.
        self.store.open = None;
        let path = self.store.pack_path(&name);
        put_in_place(&beside(&path), &path)
    }

    /// Note down what was stored. Once this returns, a crash loses nothing of it.
    pub fn save(&mut self, records: Vec<Record>) -> Res<()> {
        let mut notes = std::mem::take(&mut self.unsaved);
        let packs = notes.len();
        notes.extend(records);
        if let Some(p) = &self.pack {
            p.file.sync_data()?;
        }
        let plain = serde_json::to_vec(&notes).expect("plain data");
        let label = frame_name(&self.name, self.frames);
        let sealed = self.store.key.seal(Kind::Progress, &label, &plain);
        let frame = [&(sealed.len() as u32).to_le_bytes()[..], &sealed].concat();
        #[cfg(test)]
        self.take_room(frame.len() as u64)?;
        self.notes.write_all(&frame)?;
        self.notes.sync_data()?;
        self.frames += 1;
        for r in notes.into_iter().skip(packs) {
            self.apply(r);
        }
        Ok(())
    }

    /// Since when every piece in this list that an older backup wrote is known to have been read back: `i64::MAX` when
    /// there is none, `None` when it isn't known of one.
    pub fn read_since(&self, list: &List) -> Option<i64> {
        let mut since = i64::MAX;
        for (kind, p) in list.pieces() {
            let pack = self.packs.get(p.pack as usize)?;
            if self.own.contains(pack) {
                continue;
            }
            let k = self.known.get(&(kind, p.hash))?;
            if (&*k.pack, k.at) != (pack.as_str(), p.at) || k.read == 0 {
                return None;
            }
            since = since.min(k.read);
        }
        Some(since)
    }

    /// How many bytes `finish` reads back.
    pub fn to_read(&self, list: &List, full: bool) -> u64 {
        let own = |p: &Piece| {
            let pack = self.packs.get(p.pack as usize);
            full || pack.is_none_or(|p| self.own.contains(p))
        };
        let all = in_order(list).into_iter().filter(|(_, p)| own(p));
        all.map(|(_, p)| u64::from(p.size)).sum()
    }

    /// Read back what this backup wrote, or with `full` everything it uses, and only then write its list. `Damaged`:
    /// the disk gave something else back.
    pub fn finish(
        &mut self,
        mut list: List,
        full: bool,
        go: &dyn Fn(u64) -> bool,
    ) -> Res<Finished> {
        self.close_pack()?;
        if !self.unsaved.is_empty() {
            self.save(vec![])?;
        }
        list.format = FORMAT;
        list.packs = self.packs.clone();
        let own = self.own.clone();
        for p in &own {
            list.written += self.store.pack_size(p)?.unwrap_or(0);
        }
        let only = (!full).then_some(&own);
        if !self.store.check_list(&list, only, go)?.is_empty() {
            return Err(StoreError::Damaged);
        }
        let plain = serde_json::to_vec(&list).expect("plain data");
        let sealed = self
            .store
            .key
            .seal(Kind::List, self.name.as_bytes(), &plain);
        #[cfg(test)]
        self.take_room(sealed.len() as u64)?;
        let path = self.store.list_path(&self.name);
        self.store.sure()?;
        write_whole(&path, &sealed)?;
        let whole = || {
            if patiently(&path, || std::fs::read(&path))? != sealed {
                return Err(StoreError::Damaged);
            }
            // Whoever thought this one was gone took packs no list named until now.
            self.store.sure()?;
            for p in &self.packs {
                if self.store.pack_size(p)?.is_none() {
                    return Err(StoreError::Damaged);
                }
            }
            Ok(())
        };
        if let Err(e) = whole() {
            let _ = remove(&path);
            return Err(e);
        }
        Ok(Finished {
            written: list.written + sealed.len() as u64,
        })
    }

    /// The notes are done with: the database knows about the backup, or it has to begin from nothing. What they alone
    /// named is still there until the next `tidy` or `thin`.
    pub fn settle(self) -> Res<SiteStore> {
        let path = self.store.progress_path(&self.name);
        drop(self.notes);
        remove(&path)?;
        Ok(self.store)
    }
}
