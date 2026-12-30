// SPDX-License-Identifier: GPL-3.0-or-later
//! Backups of a site's files and database, kept encrypted on this computer.
//!
//! Only the window may start, list, read or delete one. Nothing here is reachable from the socket, the CLI or an AI app.

#[cfg(test)]
pub(crate) mod fake;
#[cfg(test)]
mod folder_tests;
mod guess;
#[cfg(test)]
mod hand_tests;
pub mod keys;
pub mod leave;
#[cfg(test)]
mod leave_tests;
mod moved;
pub mod notes;
mod opened;
pub mod place;
pub mod plan;
#[cfg(test)]
mod plan_tests;
pub(crate) mod restore;
#[cfg(test)]
mod restore_tests;
mod run;
#[cfg(test)]
mod run_tests;
pub mod store;
#[cfg(test)]
mod store_tests;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use tokio::sync::{Semaphore, watch};
use zeroize::Zeroizing;

use crate::activity::{Actor, Outcome};
use crate::connect::{SiteError, plain};
use crate::sites::Mode;
use crate::{Changed, Core};
use keys::BackupKey;
use leave::LeaveOut;
use notes::Note;
use store::{SiteStore, StoreError};

pub use leave::{BigFolder, Left, LeftBy, Zips};
pub use opened::Opened;
pub use plan::{Every, Keep, Plan, SitePlan};
pub use restore::hand::{Chosen, Hand, HandLook, NewFile, Typed};
pub use restore::{Gained, LeftOut, Restore, RestoreLook, UndoLook, What};
pub use run::Look;

/// A file that lists left out of a backup, for a person to read.
#[derive(Debug, Serialize)]
pub struct LeftName {
    pub path: String,
    pub bytes: u64,
}

/// What a person can pick a folder to leave out from.
#[derive(Debug, Clone, Serialize)]
pub struct BigFolders {
    /// When the backup that they were counted in was begun.
    pub started_at: i64,
    pub folders: Vec<leave::BigFolder>,
}

#[derive(Debug, Serialize)]
pub struct LeftPage {
    /// Of all pages.
    pub total: usize,
    pub files: Vec<LeftName>,
}

/// The vault's name of the one key. Not `site:<id>:…`: a removed site's backups stay readable.
const KEY: &str = "backup:key";
const SETTINGS: &str = "backups";
const DAY: i64 = 86_400;
/// Everything in a site's newest backup is read back this often.
const READ_ALL_EVERY: i64 = 30 * DAY;
/// An unfinished backup older than this counts as one of the day it goes on.
const GOES_ON_FOR: i64 = DAY;
/// Going on after a stop, the database starts over when its first table was begun longer ago than this.
const TABLES_GO_ON_FOR: i64 = 15 * 60;
/// So many names of files the lists left out are shown at once.
const LEFT_PAGE: usize = 100;
const MOVES: &str = "The backup folder is being moved. Wait until that is done.";
const NO_BACKUP: &str = "Not run: the backup before it ";
const NEEDS_PLUGIN: &str = "Backups need the WP Sites HQ plugin on the site.";
const KEY_UNREADABLE: &str = "The key of your backups can't be read from this computer's keychain. Unlock it and try again. Nothing was changed.";

impl From<StoreError> for SiteError {
    fn from(e: StoreError) -> Self {
        plain(e.to_string())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    /// `None`: in the data folder.
    folder: Option<PathBuf>,
    /// When a person said the recovery key is somewhere safe.
    key_saved_at: Option<i64>,
    /// Tells this app from others on the same folder. Made with the first store it opens.
    app: String,
    keep: Keep,
    /// Before an update, unless a person says otherwise for a job.
    first: First,
    /// A backup was due and the folder wasn't there.
    gone: bool,
    /// The backups are being copied there.
    moving: Option<moved::Moving>,
    /// They were copied from there, and it is being cleared.
    leaving: Option<PathBuf>,
    /// What backups of all sites leave out. `None`: nobody chose.
    leave_out: Option<LeaveOut>,
}

impl Settings {
    fn leaves_out(&self) -> LeaveOut {
        self.leave_out.clone().unwrap_or_else(LeaveOut::usual)
    }
}

/// Whether a site is backed up before it is updated.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum First {
    /// When it has no complete backup of the last 24 hours.
    #[default]
    Day,
    Always,
    Never,
}

impl First {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            First::Day => "day",
            First::Always => "always",
            First::Never => "never",
        }
    }

    pub(crate) fn parse(s: &str) -> Self {
        match s {
            "always" => First::Always,
            "never" => First::Never,
            _ => First::Day,
        }
    }
}

/// Why a backup is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Why {
    You,
    Schedule,
    Update,
}

impl Why {
    fn as_str(self) -> &'static str {
        match self {
            Why::You => "you",
            Why::Schedule => "schedule",
            Why::Update => "update",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Backup {
    pub id: i64,
    pub site_id: Option<i64>,
    pub site_name: String,
    pub site_url: String,
    pub folder: String,
    #[serde(skip)]
    list: String,
    pub why: String,
    pub state: String,
    pub files: i64,
    pub tables: i64,
    pub rows: i64,
    pub bytes: i64,
    pub new_bytes: i64,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    /// Every part of it was read back from the disk then or later. When that is before `ended_at`, only its new part was
    /// read when it was made. `None`: not known, as with one that was taken over from another computer.
    pub checked_at: Option<i64>,
    pub damaged: bool,
    /// A person marked it to stay.
    pub keep: bool,
    /// Its date can't be trusted, so it is never deleted by itself.
    pub odd_clock: bool,
    pub notes: Vec<Note>,
    pub message: String,
    /// The lists it was begun with. One that goes on goes on with them.
    pub leave_out: LeaveOut,
}

impl Backup {
    /// It has a list, so there is something to open.
    fn finished(&self) -> bool {
        matches!(self.state.as_str(), "complete" | "incomplete")
    }

    /// It would bring the site back whole.
    fn good(&self) -> bool {
        self.state == "complete" && !self.damaged
    }
}

/// What is going on with a backup now.
#[derive(Debug, Clone, Serialize)]
pub struct Busy {
    pub id: i64,
    pub site_id: Option<i64>,
    /// waiting, start, list, files, rows, again, save, check; for a restore its step
    pub doing: &'static str,
    pub done: u64,
    pub total: u64,
    /// Why it waits.
    pub message: String,
    pub stopping: bool,
    /// About so many seconds more, once there is enough to tell.
    pub left: Option<u64>,
    /// It runs because it was time.
    pub scheduled: bool,
    #[serde(skip)]
    folder: String,
    #[serde(skip)]
    stop: watch::Sender<bool>,
    /// A restore that looks at the site after the switch: a person doesn't want to wait for that and undoes it.
    #[serde(skip)]
    undo: watch::Sender<bool>,
}

#[derive(Debug, Serialize)]
pub struct SiteBackups {
    pub backups: Vec<Backup>,
    /// Bytes on the disk by site folder.
    pub used: HashMap<String, u64>,
}

#[derive(Debug, Serialize)]
pub struct Overview {
    pub folder: String,
    /// The folder is there. False: nothing can be made, checked or deleted.
    pub ready: bool,
    /// Another folder may be chosen: nothing is in this one, or it is gone.
    pub can_choose: bool,
    pub free: Option<u64>,
    /// There is a key, so there may be something it opens.
    pub has_key: bool,
    pub key_saved_at: Option<i64>,
    pub backups: Vec<Backup>,
    pub busy: Vec<Busy>,
    /// How many files a look before a backup has listed so far, by site.
    pub looks: HashMap<i64, u64>,
    /// The sites that are backed up by themselves.
    pub plans: Vec<SitePlan>,
    pub keep: Keep,
    pub first: First,
    /// What the backups of all sites leave out, and of the sites with lists of their own.
    pub leave_out: LeaveOut,
    pub leave_out_of: HashMap<i64, LeaveOut>,
    /// `.zip` files in the uploads of a site that its first backup left out and nobody was told of. 0 files: never say it.
    pub zip_hints: HashMap<i64, Zips>,
    /// Why the folder wasn't moved the last time.
    pub message: String,
    /// Bytes on the disk by site folder.
    pub used: HashMap<String, u64>,
}

/// What of backups lives only while the app runs.
pub(crate) struct Backups {
    busy: Mutex<HashMap<i64, Busy>>,
    told: Mutex<Option<Instant>>,
    /// Bytes by folder, and when they were counted: the window asks twice a second while one runs.
    used: Mutex<Option<(Instant, HashMap<String, u64>)>>,
    /// Two sites at a time.
    turns: Semaphore,
    /// Made once, also when two sites want the first backup at the same moment.
    making: Mutex<()>,
    /// Marking one to stay and choosing which ones go never happen at once.
    choosing: Mutex<()>,
    /// Why the folder didn't move.
    said: Mutex<String>,
    /// A folder of another computer a person looks at.
    opened: Mutex<Option<opened::Found>>,
    /// Looks at a site that a person waits for: by the site, or by the place its restore has among what is busy.
    looks: Mutex<HashMap<i64, Looking>>,
    /// The files the last look before a backup found.
    listed: Mutex<Option<run::Listed>>,
    /// Logins of databases that were typed in, by restore. Nowhere else.
    typed: Mutex<HashMap<i64, restore::hand::Typed>>,
    #[cfg(test)]
    test: Mutex<Hooks>,
}

/// What ends a look, and how many files it listed.
struct Looking {
    stop: watch::Sender<bool>,
    files: u64,
}

/// How tests break things.
#[cfg(test)]
#[derive(Default, Clone)]
struct Hooks {
    /// The app is killed when this many more notes are saved.
    die_after: Option<u32>,
    /// How long a person waits for a site that may be broken.
    asked_for: Option<std::time::Duration>,
    /// The disk is full after so many more bytes.
    room: Option<u64>,
}

impl Default for Backups {
    fn default() -> Self {
        Self {
            busy: Default::default(),
            told: Default::default(),
            used: Default::default(),
            turns: Semaphore::new(2),
            making: Default::default(),
            choosing: Default::default(),
            said: Default::default(),
            opened: Default::default(),
            looks: Default::default(),
            listed: Default::default(),
            typed: Default::default(),
            #[cfg(test)]
            test: Default::default(),
        }
    }
}

const COLUMNS: &str = "id, site_id, site_name, site_url, folder, list, why, state, files, tables, rows, bytes, new_bytes, \
     started_at, ended_at, checked_at, damaged, notes, message, keep, odd_clock, leave_out";

fn backup(r: &Row) -> rusqlite::Result<Backup> {
    Ok(Backup {
        id: r.get(0)?,
        site_id: r.get(1)?,
        site_name: r.get(2)?,
        site_url: r.get(3)?,
        folder: r.get(4)?,
        list: r.get(5)?,
        why: r.get(6)?,
        state: r.get(7)?,
        files: r.get(8)?,
        tables: r.get(9)?,
        rows: r.get(10)?,
        bytes: r.get(11)?,
        new_bytes: r.get(12)?,
        started_at: r.get(13)?,
        ended_at: r.get(14)?,
        checked_at: r.get(15)?,
        damaged: r.get(16)?,
        notes: serde_json::from_str(&r.get::<_, String>(17)?).unwrap_or_default(),
        message: r.get(18)?,
        keep: r.get(19)?,
        odd_clock: r.get(20)?,
        leave_out: serde_json::from_str(&r.get::<_, String>(21)?).unwrap_or_default(),
    })
}

/// Newest first.
fn select(c: &Connection, which: &str, p: impl rusqlite::Params) -> rusqlite::Result<Vec<Backup>> {
    c.prepare(&format!(
        "SELECT {COLUMNS} FROM backups WHERE {which} ORDER BY started_at DESC, id DESC"
    ))?
    .query_map(p, backup)?
    .collect()
}

fn used_by(backups: &[Backup]) -> HashMap<String, u64> {
    let mut used = HashMap::new();
    for b in backups.iter().filter(|b| !b.folder.is_empty()) {
        used.entry(b.folder.clone())
            .or_insert_with(|| store::used(Path::new(&b.folder)));
    }
    used
}

fn settings(c: &Connection) -> rusqlite::Result<Settings> {
    let json: Option<String> = c
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            [SETTINGS],
            |r| r.get(0),
        )
        .optional()?;
    Ok(json
        .and_then(|j| serde_json::from_str(&j).ok())
        .unwrap_or_default())
}

/// The sites that have lists of their own.
fn own_lists(c: &Connection) -> rusqlite::Result<HashMap<i64, LeaveOut>> {
    c.prepare("SELECT site_id, lists FROM backup_leave_out")?
        .query_map([], |r| {
            let lists = serde_json::from_str(&r.get::<_, String>(1)?);
            Ok((r.get(0)?, lists.unwrap_or_default()))
        })?
        .collect()
}

fn zip_hints(c: &Connection) -> rusqlite::Result<HashMap<i64, Zips>> {
    c.prepare("SELECT site_id, files, bytes FROM backup_zip_hints")?
        .query_map([], |r| {
            let (files, bytes): (i64, i64) = (r.get(1)?, r.get(2)?);
            Ok((
                r.get(0)?,
                Zips {
                    files: files as u64,
                    bytes: bytes as u64,
                },
            ))
        })?
        .collect()
}

/// What a backup of this site leaves out that begins now.
fn lists_of(c: &Connection, site: i64) -> rusqlite::Result<LeaveOut> {
    match own_lists(c)?.remove(&site) {
        Some(own) => Ok(own),
        None => Ok(settings(c)?.leaves_out()),
    }
}

fn save_settings(c: &Connection, s: &Settings) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        params![SETTINGS, serde_json::to_string(s).expect("plain struct")],
    )?;
    Ok(())
}

impl Core {
    fn now(&self) -> i64 {
        self.clock.now().timestamp().as_second()
    }

    pub(crate) fn backups_changed(&self) {
        let _ = self.changed.send(Changed::Backups);
    }

    fn backup_root(&self) -> Result<(PathBuf, bool), SiteError> {
        let s = self.db(settings)?;
        let own = s.folder.is_none();
        Ok((s.folder.unwrap_or_else(|| self.home.join("backups")), own))
    }

    /// The backup folder is there, or it is the app's own and the first backup makes it.
    fn folder_there(&self) -> Result<bool, SiteError> {
        let (root, own) = self.backup_root()?;
        Ok(store::root_ready(&root) || (own && self.db(|c| select(c, "1", []))?.is_empty()))
    }

    /// This app's name in the folders it shares with others.
    fn backup_me(&self) -> Result<String, SiteError> {
        let app = self.db(|c| {
            let mut s = settings(c)?;
            if s.app.is_empty() {
                s.app = store::random_name();
                save_settings(c, &s)?;
            }
            Ok(s.app)
        })?;
        Ok(place::name_of(&app, &self.home))
    }

    fn backup_row(&self, id: i64) -> Result<Backup, SiteError> {
        self.db(|c| select(c, "id = ?1", [id]))?
            .pop()
            .ok_or_else(|| plain("This backup is gone."))
    }

    /// The one key, made for the first backup and never again while there is one.
    fn backup_key(&self, make: bool) -> Result<Option<Arc<BackupKey>>, SiteError> {
        let _one = self.backups.making.lock().unwrap();
        let vault = self.vault()?;
        let got = self.db(|c| Ok(vault.get(c, KEY)))?;
        if let Some(bytes) = got.map_err(|_| plain(KEY_UNREADABLE))? {
            let key = BackupKey::from_bytes(&bytes).ok_or_else(|| plain(KEY_UNREADABLE))?;
            return Ok(Some(Arc::new(key)));
        }
        if !make {
            return Ok(None);
        }
        let key = BackupKey::new();
        self.db(|c| {
            // A new key has not been saved by anybody.
            let s = Settings {
                key_saved_at: None,
                ..settings(c)?
            };
            save_settings(c, &s)?;
            Ok(vault.put(c, KEY, key.bytes()))
        })?
        .map_err(|e| plain(e.to_string()))?;
        Ok(Some(Arc::new(key)))
    }

    /// Everything the Backups page shows. Reads the disk.
    pub fn backups(&self) -> Result<Overview, SiteError> {
        let (root, _) = self.backup_root()?;
        let backups = self.db(|c| select(c, "1", []))?;
        let set = self.db(settings)?;
        let ready = self.folder_there()?;
        let (has_key, key_saved_at) = self.db(|c| {
            let sql = "SELECT EXISTS (SELECT 1 FROM credentials WHERE name = ?1)";
            Ok((
                c.query_row(sql, [KEY], |r| r.get(0))?,
                settings(c)?.key_saved_at,
            ))
        })?;
        let used = self.used_now().unwrap_or_else(|| {
            let used = used_by(&backups);
            *self.backups.used.lock().unwrap() = Some((Instant::now(), used.clone()));
            used
        });
        let mut busy: Vec<Busy> = self
            .backups
            .busy
            .lock()
            .unwrap()
            .values()
            // Restores have their own.
            .filter(|b| b.id >= 0)
            .cloned()
            .collect();
        busy.sort_by_key(|b| b.id);
        let looks = self.backups.looks.lock().unwrap();
        let looks = looks.iter().filter(|l| *l.0 > 0 && !l.1.stop.is_closed());
        let looks = looks.map(|(site, l)| (*site, l.files)).collect();
        Ok(Overview {
            looks,
            ready,
            can_choose: !ready || backups.is_empty(),
            free: store::free(if root.exists() { &root } else { &self.home }),
            folder: root.display().to_string(),
            has_key,
            key_saved_at,
            backups,
            busy,
            plans: self.backup_plans()?,
            keep: set.keep,
            first: set.first,
            leave_out: set.leaves_out(),
            leave_out_of: self.db(own_lists)?,
            zip_hints: self.db(zip_hints)?,
            message: self.backups.said.lock().unwrap().clone(),
            used,
        })
    }

    /// One site's backups: with hundreds of sites every site's are thousands.
    pub fn backups_of(&self, site: i64) -> Result<SiteBackups, SiteError> {
        let backups = self.db(|c| select(c, "site_id = ?1", [site]))?;
        let used = self.used_now().unwrap_or_else(|| used_by(&backups));
        Ok(SiteBackups { backups, used })
    }

    /// Bytes on the disk by site folder, when they were counted a moment ago.
    fn used_now(&self) -> Option<HashMap<String, u64>> {
        let kept = self.backups.used.lock().unwrap();
        let (at, used) = kept.as_ref()?;
        (at.elapsed().as_secs() < 30).then(|| used.clone())
    }

    /// Use another folder for backups. The ones there are move to it, unless their folder is gone.
    pub fn set_backup_folder(self: &Arc<Self>, picked: &Path) -> Result<(), SiteError> {
        if self.backups.busy.lock().unwrap().contains_key(&moved::MOVE) {
            return Err(plain(MOVES));
        }
        let (root, own) = self.backup_root()?;
        let empty = self.db(|c| select(c, "1", []))?.is_empty();
        if !empty && store::root_ready(&root) {
            return self.move_backups(picked);
        }
        if !picked.is_dir() {
            return Err(plain("That folder isn't there."));
        }
        if !empty && self.same_backups(picked)? {
            self.backups_changed();
            return Ok(());
        }
        let to = if store::root_ready(picked) {
            picked.to_owned()
        } else if store::root_ready(&picked.join(moved::OWN)) {
            picked.join(moved::OWN)
        } else {
            self.backup_target(picked)?
        };
        store::make_root(&to)?;
        if !own || to != root {
            self.db(|c| {
                let folder = (to != self.home.join("backups")).then_some(to);
                let s = Settings {
                    folder,
                    ..settings(c)?
                };
                save_settings(c, &s)
            })?;
        }
        self.backups_changed();
        Ok(())
    }

    /// The backups are being copied to another folder: not a moment to restart the app by itself.
    pub(crate) fn backups_move(&self) -> bool {
        self.backups.busy.lock().unwrap().contains_key(&moved::MOVE)
    }

    /// The recovery key, for the window alone.
    pub fn recovery_key(&self) -> Result<Zeroizing<String>, SiteError> {
        let key = self.backup_key(false)?;
        let key =
            key.ok_or_else(|| plain("There is no recovery key yet. The first backup makes it."))?;
        self.record(
            Actor::Human,
            None,
            "Showed the recovery key",
            Outcome::Done,
            "",
        );
        Ok(key.recovery())
    }

    /// The person has the recovery key somewhere outside this computer.
    pub fn recovery_key_saved(&self) -> Result<(), SiteError> {
        if self.backup_key(false)?.is_none() {
            return Err(plain(
                "There is no recovery key yet. The first backup makes it.",
            ));
        }
        let now = self.now();
        self.db(|c| {
            let s = Settings {
                key_saved_at: Some(now),
                ..settings(c)?
            };
            save_settings(c, &s)
        })?;
        self.backups_changed();
        Ok(())
    }

    // --- Starting and stopping

    /// Back up a site now, or go on with what an unfinished backup has. Answers as soon as it is under way.
    pub fn back_up(self: &Arc<Self>, site_id: i64) -> Result<i64, SiteError> {
        self.begin_backup(site_id, Some(Why::You))
    }

    /// The backup of a site that the next one goes on with.
    fn unfinished(&self, site_id: i64, root: &Path) -> Result<Option<Backup>, SiteError> {
        let old = self.db(|c| {
            let sql = "site_id = ?1 AND state IN ('running', 'stopped', 'failed')";
            select(c, sql, [site_id])
        })?;
        // One in a folder that isn't used any more can't go on.
        let here = |b: &Backup| b.folder.is_empty() || Path::new(&b.folder).parent() == Some(root);
        Ok(old.into_iter().find(here))
    }

    /// `why`: `None` goes on with one for the reason it has.
    fn begin_backup(self: &Arc<Self>, site_id: i64, why: Option<Why>) -> Result<i64, SiteError> {
        let site = self.site(site_id)?;
        if site.mode != Mode::ClassicMonks {
            return Err(plain(NEEDS_PLUGIN));
        }
        if site.sign_in_again {
            return Err(SiteError::SignInAgain);
        }
        let (root, _) = self.backup_root()?;
        if !self.folder_there()? {
            return Err(StoreError::Gone(root.display().to_string()).into());
        }
        store::make_root(&root)?;
        let key = self.backup_key(true)?.expect("made when there is none");
        let mut busy = self.backups.busy.lock().unwrap();
        if busy.contains_key(&moved::MOVE) {
            return Err(plain(MOVES));
        }
        if self.restore_open(site_id) {
            return Err(plain(restore::IN_THE_WAY));
        }
        if busy.values().any(|b| b.site_id == Some(site_id)) {
            return Err(plain(format!(
                "A backup of {} is running already.",
                site.name
            )));
        }
        // The site is back, or its folder came from another computer.
        self.db(|c| {
            c.execute(
                "UPDATE backups SET site_id = ?1 WHERE site_id IS NULL AND site_url = ?2",
                params![site_id, site.url],
            )
        })?;
        let now = self.now();
        let why = why.map(Why::as_str);
        let (id, name) = match self.unfinished(site_id, &root)? {
            Some(b) => {
                // Also when the clock was set back since.
                let over = !(0..=GOES_ON_FOR).contains(&(now - b.started_at));
                self.db(|c| {
                    c.execute(
                        "UPDATE backups SET state = 'running', message = '', ended_at = NULL, site_name = ?2, site_url = ?3,
                                started_at = CASE WHEN ?4 THEN ?5 ELSE started_at END, why = coalesce(?6, why)
                         WHERE id = ?1",
                        params![b.id, site.name, site.url, over, now, why],
                    )
                })?;
                (b.id, b.list)
            }
            None => {
                let name = store::random_name();
                let id = self.db(|c| {
                    c.execute(
                        "INSERT INTO backups (site_id, site_name, site_url, list, why, state, started_at, leave_out)
                         VALUES (?1, ?2, ?3, ?4, ?6, 'running', ?5, ?7)",
                        params![
                            site_id,
                            site.name,
                            site.url,
                            name,
                            now,
                            why.unwrap_or("you"),
                            serde_json::to_string(&lists_of(c, site_id)?).expect("plain struct")
                        ],
                    )?;
                    Ok(c.last_insert_rowid())
                })?;
                (id, name)
            }
        };
        let (stop, stopped) = watch::channel(false);
        let mut entry = new_busy(id, Some(site_id), "waiting", String::new(), stop);
        entry.scheduled = self.backup_row(id)?.why == "schedule";
        busy.insert(id, entry);
        drop(busy);
        // It must not ask the site beside the backup, which can use what it found.
        self.end_look(site_id);
        let listed = {
            let mut listed = self.backups.listed.lock().unwrap();
            listed.take_if(|l| l.site_id == site_id)
        };
        self.backups_changed();
        let core = self.clone();
        self.on_its_own_thread(id, async move {
            let mut run = run::Run::new(core, id, site_id, name, key, root, stopped);
            run.listed = listed;
            run.go().await;
        });
        Ok(id)
    }

    /// Reading, sealing and writing block, for hours all told, so each run has a thread. The process may end under it at
    /// any point: that is what the notes are for.
    fn on_its_own_thread(
        self: &Arc<Self>,
        id: i64,
        work: impl Future<Output = ()> + Send + 'static,
    ) {
        let (core, runtime) = (self.clone(), tokio::runtime::Handle::current());
        std::thread::spawn(move || {
            /// Also when it panics.
            struct Over(Arc<Core>, i64);
            impl Drop for Over {
                fn drop(&mut self) {
                    let was = self.0.backups.busy.lock().unwrap().remove(&self.1);
                    *self.0.backups.used.lock().unwrap() = None;
                    self.0.backups_changed();
                    // Pressed in the moment the check was over.
                    if was.is_some_and(|b| *b.undo.borrow()) {
                        let _ = self.0.undo_restore(-self.1);
                    }
                }
            }
            let _in = runtime.enter();
            let _over = Over(core, id);
            runtime.block_on(work);
        });
    }

    /// Say where a run or a check is. The window hears it twice a second at most.
    fn backup_at(&self, id: i64, change: impl FnOnce(&mut Busy)) {
        let mut now = false;
        if let Some(b) = self.backups.busy.lock().unwrap().get_mut(&id) {
            let was = (b.doing, b.message.clone());
            change(b);
            now = was != (b.doing, b.message.clone());
        }
        let mut told = self.backups.told.lock().unwrap();
        if now || told.is_none_or(|t| t.elapsed().as_millis() >= 500) {
            *told = Some(Instant::now());
            self.backups_changed();
        }
    }

    /// Begin to look at something. A look at the same that still goes on ends.
    fn begin_look(&self, id: i64) -> watch::Receiver<bool> {
        let (stop, stopped) = watch::channel(false);
        let mut looks = self.backups.looks.lock().unwrap();
        looks.retain(|_, l| !l.stop.is_closed());
        if let Some(old) = looks.insert(id, Looking { stop, files: 0 }) {
            old.stop.send_replace(true);
        }
        stopped
    }

    /// Nobody waits for this look any more.
    fn end_look(&self, id: i64) {
        if let Some(l) = self.backups.looks.lock().unwrap().remove(&id) {
            l.stop.send_replace(true);
        }
    }

    /// Nobody waits for the look before a backup of this site any more, nor needs what it found.
    pub fn stop_backup_look(&self, site_id: i64) {
        self.end_look(site_id);
        let mut listed = self.backups.listed.lock().unwrap();
        listed.take_if(|l| l.site_id == site_id);
    }

    /// Stop a backup or a check. What a backup has stays, and the next one goes on with it.
    pub fn stop_backup(&self, id: i64) {
        if let Some(b) = self.backups.busy.lock().unwrap().get_mut(&id) {
            b.stopping = true;
            b.stop.send_replace(true);
        }
        self.backups_changed();
    }

    /// Stop what runs for a site and wait until it has let go.
    pub(crate) async fn end_backups_of(&self, site_id: i64) {
        loop {
            let id = {
                let busy = self.backups.busy.lock().unwrap();
                busy.values()
                    .find(|b| b.site_id == Some(site_id))
                    .map(|b| b.id)
            };
            let Some(id) = id else { return };
            self.stop_backup(id);
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    }

    /// At start: go on with the backups that ran when the app was closed.
    pub(crate) fn resume_backups(self: &Arc<Self>) {
        let Ok(all) = self.db(|c| select(c, "state = 'running'", [])) else {
            return;
        };
        let busy: Vec<i64> = self.backups.busy.lock().unwrap().keys().copied().collect();
        for b in all.into_iter().filter(|b| !busy.contains(&b.id)) {
            let r = match b.site_id {
                Some(site) => self.begin_backup(site, None).map(drop),
                None => Err(plain("The site was removed while its backup ran.")),
            };
            if let Err(e) = r {
                let _ = self.backup_ended(b.id, "failed", &e.to_string());
            }
        }
    }

    // --- Before an update

    pub(crate) fn backup_first(&self) -> Result<First, SiteError> {
        Ok(self.db(settings)?.first)
    }

    /// Whether sites are backed up before their updates, unless a person says otherwise for a job.
    pub fn set_backup_first(&self, first: First) -> Result<(), SiteError> {
        self.db(|c| {
            let s = Settings {
                first,
                ..settings(c)?
            };
            save_settings(c, &s)
        })?;
        self.record(
            Actor::Human,
            None,
            "Changed when sites are backed up before an update",
            Outcome::Done,
            match first {
                First::Day => "Without a complete backup of the last 24 hours.",
                First::Always => "Before every update.",
                First::Never => "Never.",
            },
        );
        self.backups_changed();
        Ok(())
    }

    /// What backups leave out from now on, of all sites that have no lists of their own. Answers as it is kept.
    pub fn set_leave_out(&self, lists: &LeaveOut) -> Result<LeaveOut, SiteError> {
        let lists = lists.cleaned()?;
        self.db(|c| {
            let s = Settings {
                leave_out: Some(lists.clone()),
                ..settings(c)?
            };
            save_settings(c, &s)
        })?;
        self.leave_out_changed(None);
        Ok(lists)
    }

    /// The largest folders in this site's newest finished backup that could be left out, by the lists that count for it now. Read
    /// from this computer: the site isn't asked.
    pub fn big_folders(&self, site_id: i64) -> Result<BigFolders, SiteError> {
        let (all, lists) = self.db(|c| {
            let all = select(c, "site_id = ?1", [site_id])?;
            Ok((all, lists_of(c, site_id)?))
        })?;
        let newest = all.into_iter().find(Backup::finished);
        let b = newest.ok_or_else(|| plain("This site has no finished backup yet."))?;
        let list = self.open_store(&b)?.read_list(&b.list)?;
        let rules = leave::Rules::of(&lists, &[&list.layout], &list.roots);
        // Also what that backup left out: it is on the site, and the lists may have changed since.
        let left = list.left.iter().map(|f| (&*f.root, &*f.path, f.size));
        let files = list.files.iter().map(|f| (&*f.root, &*f.path, f.size));
        let have = files
            .chain(left)
            .filter(|(root, path, _)| rules.why(root, &leave::raw(path)).is_none());
        Ok(BigFolders {
            started_at: b.started_at,
            folders: rules.biggest(have),
        })
    }

    /// The files that lists left out of a backup. `gone`: only those that weren't on the site when a restore last counted.
    fn left_files(&self, id: i64, gone: bool) -> Result<Vec<store::LeftFile>, SiteError> {
        let b = self.backup_row(id)?;
        let left = self.open_store(&b)?.read_list(&b.list)?.left;
        if !gone {
            return Ok(left);
        }
        let sql = "SELECT files FROM backup_gone WHERE backup_id = ?1";
        let places: Option<String> =
            self.db(|c| c.query_row(sql, [id], |r| r.get(0)).optional())?;
        let places: HashSet<usize> = places
            .and_then(|p| serde_json::from_str(&p).ok())
            .ok_or_else(|| plain("It isn't known which of them are missing."))?;
        let left = left.into_iter().enumerate();
        Ok(left
            .filter(|(i, _)| places.contains(i))
            .map(|(_, f)| f)
            .collect())
    }

    /// A page of them, as a person knows them.
    pub fn left_out_of_backup(
        &self,
        id: i64,
        from: usize,
        gone: bool,
    ) -> Result<LeftPage, SiteError> {
        let left = self.left_files(id, gone)?;
        let page = left.iter().skip(from).take(LEFT_PAGE);
        let page = page.map(|f| LeftName {
            path: f.seen(),
            bytes: f.size,
        });
        Ok(LeftPage {
            total: left.len(),
            files: page.collect(),
        })
    }

    /// All of them, one in each line, in a file the person chose.
    pub fn save_left_out(&self, id: i64, gone: bool, file: &Path) -> Result<(), SiteError> {
        let left = self.left_files(id, gone)?;
        let lines = left.iter();
        let lines = lines.map(|f| format!("{} ({})\n", f.seen(), run::bytes_text(f.size)));
        std::fs::write(file, lines.collect::<String>())
            .map_err(|e| plain(format!("The list couldn't be saved: {e}")))
    }

    /// Lists of a site's own, which count instead of those for all sites. `None`: it has none from now on.
    pub fn set_leave_out_of(
        &self,
        site_id: i64,
        lists: Option<&LeaveOut>,
    ) -> Result<LeaveOut, SiteError> {
        self.site(site_id)?;
        let lists = lists.map(LeaveOut::cleaned).transpose()?;
        let now = self.db(|c| {
            match &lists {
                Some(l) => c.execute(
                    "INSERT INTO backup_leave_out (site_id, lists) VALUES (?1, ?2) ON CONFLICT (site_id) DO UPDATE SET lists = excluded.lists",
                    params![site_id, serde_json::to_string(l).expect("plain struct")],
                )?,
                None => c.execute("DELETE FROM backup_leave_out WHERE site_id = ?1", [site_id])?,
            };
            lists_of(c, site_id)
        })?;
        self.leave_out_changed(Some(site_id));
        Ok(now)
    }

    /// A person was told that the `.zip` files in this site's uploads aren't in its backups. It isn't said again.
    pub fn zips_said(&self, site_id: i64) -> Result<(), SiteError> {
        self.site(site_id)?;
        self.db(|c| {
            c.execute(
                "INSERT INTO backup_zip_hints (site_id, files, bytes) VALUES (?1, 0, 0) ON CONFLICT (site_id) DO UPDATE SET files = 0, bytes = 0",
                [site_id],
            )
        })?;
        self.backups_changed();
        Ok(())
    }

    fn leave_out_changed(&self, site: Option<i64>) {
        // The log goes to more places than the lists do, so it doesn't say what is on them.
        let what = "Changed what backups leave out";
        self.record(Actor::Human, site, what, Outcome::Done, "");
        self.backups_changed();
    }

    /// Whether an update of this site has to wait for a backup. A site nobody ever backed up doesn't get its first one,
    /// which can take hours, unless a person said always.
    pub(crate) fn backup_needed(&self, site_id: i64, first: First) -> bool {
        let plugin = self
            .site(site_id)
            .is_ok_and(|s| s.mode == Mode::ClassicMonks);
        if first == First::Never || !plugin {
            return false;
        }
        if first == First::Always {
            return true;
        }
        let now = self.now();
        let made = self.db(|c| {
            let sql = "site_id = ?1 AND state IN ('complete', 'incomplete')";
            select(c, sql, [site_id])
        });
        let planned = || {
            let plans = self.backup_plans().unwrap_or_default();
            plans.iter().any(|p| p.site_id == site_id)
        };
        // Not known whether there is one: then one is made.
        made.is_ok_and(|all| {
            let fresh =
                |b: &Backup| b.good() && !b.odd_clock && (now - DAY..=now).contains(&b.started_at);
            (!all.is_empty() || planned()) && !all.iter().any(fresh)
        })
    }

    pub(crate) fn backup_runs(&self, site_id: i64) -> bool {
        let busy = self.backups.busy.lock().unwrap();
        busy.values().any(|b| b.site_id == Some(site_id))
    }

    /// Make one now, or wait for the one that runs. Says why the update can't go on.
    pub(crate) async fn backup_before(self: &Arc<Self>, site_id: i64) -> Result<(), String> {
        let running = {
            let busy = self.backups.busy.lock().unwrap();
            let mine = |b: &&Busy| b.site_id == Some(site_id) && b.doing != "check";
            busy.values().find(mine).map(|b| b.id)
        };
        let id = match running {
            Some(id) => id,
            None => {
                // One that is being read back is done soon.
                while self.backup_runs(site_id) {
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
                self.begin_backup(site_id, Some(Why::Update))
                    .map_err(|e| format!("{NO_BACKUP}failed. {e}"))?
            }
        };
        while self.backups.busy.lock().unwrap().contains_key(&id) {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        let b = self
            .backup_row(id)
            .map_err(|e| format!("{NO_BACKUP}failed. {e}"))?;
        match b.state.as_str() {
            "complete" if !b.damaged => Ok(()),
            "stopped" => Err(format!("{NO_BACKUP}was stopped.")),
            "failed" => Err(format!("{NO_BACKUP}failed. {}", b.message)),
            _ => Err(format!(
                "{NO_BACKUP}isn't complete: Backups says what is missing."
            )),
        }
    }

    fn backup_ended(&self, id: i64, state: &str, message: &str) -> Result<(), SiteError> {
        let now = self.now();
        self.db(|c| {
            c.execute(
                "UPDATE backups SET state = ?2, message = ?3, ended_at = ?4 WHERE id = ?1",
                params![id, state, message, now],
            )
        })?;
        self.backups_changed();
        Ok(())
    }

    // --- One backup

    /// Nothing else may use a backup's folder meanwhile.
    fn folder_in_use(&self, b: &Backup) -> Result<(), SiteError> {
        let busy = self.backups.busy.lock().unwrap();
        let same = |x: &&Busy| {
            x.id == b.id
                || (x.site_id.is_some() && x.site_id == b.site_id)
                || (!x.folder.is_empty() && x.folder == b.folder)
        };
        if busy.contains_key(&moved::MOVE) {
            return Err(plain(MOVES));
        }
        match busy.values().find(same) {
            Some(x) if x.id < 0 => Err(plain(restore::IN_THE_WAY)),
            Some(x) if x.doing == "check" => Err(plain(
                "A backup of this site is being checked. Wait until that is done.",
            )),
            Some(_) => Err(plain(
                "A backup of this site is running. Stop it first, or wait until it is done.",
            )),
            None => Ok(()),
        }
    }

    fn open_store(&self, b: &Backup) -> Result<SiteStore, SiteError> {
        let key = self.backup_key(false)?;
        let key =
            key.ok_or_else(|| plain("The key of this backup isn't on this computer any more."))?;
        Ok(SiteStore::open(
            Path::new(&b.folder),
            key,
            &self.backup_me()?,
        )?)
    }

    /// Read everything of a backup back from the disk. Answers as soon as it is under way.
    pub fn check_backup(self: &Arc<Self>, id: i64) -> Result<(), SiteError> {
        let b = self.backup_row(id)?;
        if !b.finished() {
            return Err(plain("Only a finished backup can be checked."));
        }
        self.folder_in_use(&b)?;
        let store = self.open_store(&b)?;
        let (stop, stopped) = watch::channel(false);
        let entry = new_busy(id, b.site_id, "check", b.folder.clone(), stop);
        self.backups.busy.lock().unwrap().insert(id, entry);
        self.backups_changed();
        let core = self.clone();
        self.on_its_own_thread(id, async move {
            let r = core.read_back(store, &b, &stopped);
            let (outcome, detail) = match &r {
                Ok(true) => (Outcome::Done, "Everything reads back.".to_owned()),
                Ok(false) => (Outcome::Failed, "Parts of it don't read back.".to_owned()),
                Err(StoreError::Stopped) => return,
                Err(e) => (Outcome::Failed, e.to_string()),
            };
            if r.is_err() {
                let _ = core.db(|c| {
                    c.execute(
                        "UPDATE backups SET message = ?2 WHERE id = ?1",
                        params![b.id, detail],
                    )
                });
            }
            core.record(
                Actor::Human,
                b.site_id,
                "Checked a backup",
                outcome,
                &detail,
            );
        });
        Ok(())
    }

    /// Whether all of it reads back. If not, every backup with a bad part in it is marked.
    fn read_back(
        &self,
        mut store: SiteStore,
        b: &Backup,
        stopped: &watch::Receiver<bool>,
    ) -> Result<bool, StoreError> {
        let total = u64::try_from(b.bytes).unwrap_or(0);
        let done = std::cell::Cell::new(0);
        let go = |n: u64| {
            done.set(done.get() + n);
            self.backup_at(b.id, |x| {
                (x.done, x.total) = (done.get(), total.max(done.get()))
            });
            !*stopped.borrow()
        };
        let bad = match store.check(&b.list, None, &go) {
            Ok(bad) => Some(bad),
            Err(StoreError::Damaged) => None,
            Err(e) => return Err(e),
        };
        let now = self.now();
        let good = bad.as_ref().is_some_and(|b| b.is_empty());
        let mut damaged = vec![];
        if !good {
            damaged.push(b.id);
        }
        if let Some(bad) = bad.filter(|b| !b.is_empty()) {
            let rows = self.db(|c| select(c, "folder = ?1 AND id != ?2", params![b.folder, b.id]));
            for other in rows
                .unwrap_or_default()
                .into_iter()
                .filter(|b| b.finished())
            {
                if let Ok(list) = store.read_list(&other.list)
                    && list.pieces().any(|(_, p)| bad.contains(&p.hash))
                {
                    damaged.push(other.id);
                }
            }
        }
        let _ = self.db(|c| {
            if good {
                let sql =
                    "UPDATE backups SET checked_at = ?2, damaged = 0, message = '' WHERE id = ?1";
                c.execute(sql, params![b.id, now])?;
            }
            for id in &damaged {
                c.execute("UPDATE backups SET damaged = 1 WHERE id = ?1", [id])?;
            }
            Ok(())
        });
        Ok(good)
    }

    /// Delete a backup and what only it uses.
    pub fn delete_backup(&self, id: i64) -> Result<(), SiteError> {
        let b = self.backup_row(id)?;
        self.folder_in_use(&b)?;
        if self.db(Self::restores_use)?.contains(&id) {
            return Err(plain(restore::IN_THE_WAY));
        }
        let dir = Path::new(&b.folder);
        // A person may have deleted the site's folder by hand; the list of backups can follow. Not when the disk is away.
        let by_hand =
            dir.parent().is_some_and(store::root_ready) && matches!(dir.try_exists(), Ok(false));
        if !b.folder.is_empty() && !by_hand {
            self.open_store(&b)?.delete(&b.list)?;
        }
        self.db(|c| c.execute("DELETE FROM backups WHERE id = ?1", [id]))?;
        *self.backups.used.lock().unwrap() = None;
        self.record(
            Actor::Human,
            b.site_id,
            "Deleted a backup",
            Outcome::Done,
            &b.site_name,
        );
        self.backups_changed();
        Ok(())
    }

    /// Delete all backups of a removed site: their ids are read before the site goes.
    pub fn delete_backups(&self, ids: &[i64]) -> Result<(), SiteError> {
        ids.iter().try_for_each(|id| self.delete_backup(*id))
    }

    pub fn backup_ids(&self, site_id: i64) -> Result<Vec<i64>, SiteError> {
        Ok(self
            .db(|c| select(c, "site_id = ?1", [site_id]))?
            .iter()
            .map(|b| b.id)
            .collect())
    }
}

fn new_busy(
    id: i64,
    site_id: Option<i64>,
    doing: &'static str,
    folder: String,
    stop: watch::Sender<bool>,
) -> Busy {
    Busy {
        id,
        site_id,
        doing,
        done: 0,
        total: 0,
        message: String::new(),
        stopping: false,
        left: None,
        scheduled: false,
        folder,
        stop,
        undo: watch::channel(false).0,
    }
}
