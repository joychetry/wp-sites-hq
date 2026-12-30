// SPDX-License-Identifier: GPL-3.0-or-later
//! A backup folder of another computer: shown, and nothing written in it until a person says this computer takes over.
//!
//! Whoever had the disk could have put anything in the folder. Names are cleaned, links and huge files aren't followed,
//! numbers are only shown, and a list counts only once the key opened it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rusqlite::params;
use serde::Serialize;

use super::keys::BackupKey;
use super::leave::LeaveOut;
use super::notes::{self, Level, Note};
use super::store::{self, List, Res, SiteStore, StoreError};
use super::{DAY, KEY, Settings, moved, save_settings, select, settings};
use crate::Core;
use crate::activity::{Actor, Outcome};
use crate::alerts::{count, tidy};
use crate::connect::{SiteError, plain};

const WRONG_KEY: &str = "This key doesn't open these backups. Compare it with what you saved.";
/// More sites than one folder ever has.
const SITES_MAX: usize = 2000;
const BACKUPS_MAX: usize = 20_000;

/// What the window shows of the folder a person opened.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Opened {
    pub folder: String,
    pub sites: Vec<FoundSite>,
    /// Backups that don't open, though their site does.
    pub unreadable: usize,
    /// It is the folder this app uses already, so there is nothing to take over.
    pub mine: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct FoundSite {
    pub name: String,
    pub url: String,
    /// The key opens it. False: it was made with another one.
    pub opens: bool,
    /// Newest first.
    pub backups: Vec<FoundBackup>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct FoundBackup {
    pub started_at: i64,
    pub ended_at: i64,
    pub complete: bool,
    pub files: i64,
    pub tables: i64,
    pub rows: i64,
    pub bytes: i64,
    pub new_bytes: i64,
    pub why: String,
    pub keep: bool,
    pub odd_clock: bool,
    pub notes: Vec<Note>,
    #[serde(skip)]
    leave_out: LeaveOut,
    #[serde(skip)]
    list: String,
    #[serde(skip)]
    folder: String,
    #[serde(skip)]
    url: String,
    #[serde(skip)]
    site: String,
}

/// What `take_over_backups` goes by: exactly what the person was shown.
pub(crate) struct Found {
    root: PathBuf,
    key: Arc<BackupKey>,
    opened: Opened,
}

/// A number of the folder's that has to fit in the database.
fn number(n: impl Iterator<Item = u64>) -> i64 {
    let n = n.fold(0u64, u64::saturating_add);
    n.min(1 << 53) as i64
}

fn found(list: &List, name: String, dir: &Path, keep: bool, now: i64) -> FoundBackup {
    let notes = notes::of_list(list);
    let day = |t: i64| t.clamp(0, now + DAY);
    // One from the future, or from before there were any: its date says nothing.
    let odd = list.odd_clock || !(1_700_000_000..=now + DAY).contains(&list.started_at);
    FoundBackup {
        started_at: day(list.started_at),
        ended_at: day(list.ended_at),
        complete: notes.first().is_none_or(|n| n.level != Level::Bad),
        files: number([list.files.len() as u64].into_iter()),
        tables: number([list.tables.len() as u64].into_iter()),
        rows: number(list.tables.iter().map(|t| t.rows)),
        bytes: number(
            (list.files.iter().map(|f| f.size)).chain(list.tables.iter().map(|t| t.bytes)),
        ),
        new_bytes: number([list.written].into_iter()),
        why: match list.why.as_str() {
            w @ ("schedule" | "update") => w.into(),
            _ => "you".into(),
        },
        keep,
        odd_clock: odd,
        notes,
        leave_out: list.leave_out.clone(),
        list: name,
        folder: dir.display().to_string(),
        url: tidy(&list.url, 500),
        site: tidy(&list.site, 200),
    }
}

/// The backup folder in what a person picked: it, one in it, or the one a site's folder is in.
fn root_of(picked: &Path) -> Option<PathBuf> {
    let up = picked.parent().map(Path::to_owned);
    let all = [Some(picked.to_owned()), Some(picked.join(moved::OWN)), up];
    let is = |p: &PathBuf| store::root_ready(p);
    let [here, below, up] = all;
    here.filter(is)
        .or_else(|| below.filter(is))
        // One that is held is said to be so when it is read.
        .or_else(|| up.filter(|p| is(p) && !matches!(store::read_about(picked), Ok(None))))
}

/// Only reads. `None` for the key shows which sites there are.
fn read(root: &Path, key: Option<&Arc<BackupKey>>, now: i64) -> Res<Opened> {
    let mut out = Opened {
        folder: root.display().to_string(),
        ..Default::default()
    };
    let mut lists = 0;
    for (n, e) in std::fs::read_dir(root)?.enumerate() {
        if n >= SITES_MAX {
            return Err(StoreError::TooMany);
        }
        let dir = e?.path();
        let Some(about) = store::read_about(&dir)? else {
            continue;
        };
        let word = |k: &str, most| tidy(about[k].as_str().unwrap_or_default(), most);
        let mut site = FoundSite {
            name: word("site", 200),
            url: word("url", 500),
            ..Default::default()
        };
        let store = match key.map(|k| SiteStore::look(&dir, k.clone())) {
            Some(Err(StoreError::Held)) => return Err(StoreError::Held),
            s => s.and_then(Result::ok),
        };
        if let Some(store) = store {
            let names = store.lists()?;
            let all = names.len();
            lists += all;
            if lists > BACKUPS_MAX {
                return Err(StoreError::TooMany);
            }
            for name in names {
                match store.read_list(&name) {
                    Ok(l) => {
                        let keep = store.is_kept(&name);
                        site.backups.push(found(&l, name, &dir, keep, now));
                    }
                    Err(StoreError::Damaged | StoreError::Newer) => {}
                    Err(e) => return Err(e),
                }
            }
            // `about.json` is only a claim; what the key opened is what counts.
            site.opens = all == 0 || !site.backups.is_empty();
            if site.opens {
                out.unreadable += all - site.backups.len();
            }
            site.backups
                .sort_by_key(|b| std::cmp::Reverse((b.started_at, b.list.clone())));
        }
        out.sites.push(site);
    }
    out.sites
        .sort_by_cached_key(|s| (!s.opens, s.name.to_lowercase()));
    Ok(out)
}

impl Core {
    /// Look into a backup folder, with this computer's key or the one a person typed. Reads for as long as the lists are.
    pub fn open_backup_folder(
        &self,
        picked: &Path,
        typed: Option<&str>,
    ) -> Result<Opened, SiteError> {
        *self.backups.opened.lock().unwrap() = None;
        let root = root_of(picked)
            .ok_or_else(|| plain("There are no backups of WP Sites HQ in this folder."))?;
        let own = self.backup_key(false).unwrap_or_default();
        let key = match typed {
            // A slip and another key are the same to the person: look again at what was saved.
            Some(t) => Some(Arc::new(
                BackupKey::from_recovery(t).map_err(|_| plain(WRONG_KEY))?,
            )),
            None => own,
        };
        // Its id is in the folder, so a wrong key is known before a list is read.
        if let (Some(key), true) = (&key, typed.is_some()) {
            let mut dirs = std::fs::read_dir(&root).map_err(StoreError::from)?;
            let id = key.id();
            let fits = dirs.any(|e| {
                // One that is held may be the one. Reading it says so.
                e.is_ok_and(|e| {
                    store::read_about(&e.path()).map_or(true, |a| a.is_some_and(|a| a["key"] == id))
                })
            });
            if !fits {
                return Err(plain(WRONG_KEY));
            }
        }
        let mut opened = read(&root, key.as_ref(), self.now())?;
        if typed.is_some() && !opened.sites.iter().any(|s| s.opens) {
            return Err(plain(WRONG_KEY));
        }
        if opened.sites.is_empty() {
            return Err(plain("There are no backups in this folder yet."));
        }
        let real = |p: &Path| p.canonicalize().ok();
        opened.mine = real(&self.backup_root()?.0) == real(&root);
        if let Some(key) = key.filter(|_| opened.sites.iter().any(|s| s.opens)) {
            *self.backups.opened.lock().unwrap() = Some(Found {
                root,
                key,
                opened: opened.clone(),
            });
        }
        Ok(opened)
    }

    /// What this app has unfinished is in a folder it leaves, or of a key it leaves.
    fn drop_own_unfinished(&self) -> Result<(), SiteError> {
        let unfinished = "state IN ('running', 'stopped', 'failed')";
        for b in self.db(|c| select(c, unfinished, []))? {
            // Its disk may be gone for good. Then only the row goes.
            let _ = self.delete_backup(b.id);
        }
        self.db(|c| c.execute(&format!("DELETE FROM backups WHERE {unfinished}"), []))?;
        Ok(())
    }

    /// This computer goes on with the folder that was opened: its key and its backups are this app's from now on.
    pub fn take_over_backups(&self) -> Result<(), SiteError> {
        let mut held = self.backups.opened.lock().unwrap();
        let Some(f) = held.as_ref() else {
            return Err(plain("Open the backup folder again first."));
        };
        if !store::root_ready(&f.root) {
            return Err(StoreError::Gone(f.root.display().to_string()).into());
        }
        // A backup that begins now would be made with the key that goes.
        if !self.backups.busy.lock().unwrap().is_empty() {
            return Err(plain(
                "Something is being done with the backups of this computer now. Wait until it is done, or stop it.",
            ));
        }
        let own = self.backup_key(false)?;
        let have = self.db(|c| select(c, "state IN ('complete', 'incomplete')", []))?;
        if own.is_some_and(|k| k.id() != f.key.id()) && !have.is_empty() {
            return Err(plain(
                "This computer has backups of its own, made with another recovery key. Delete them first, or look at this folder without taking over.",
            ));
        }
        self.drop_own_unfinished()?;
        let busy = self.backups.busy.lock().unwrap();
        if !busy.is_empty() {
            return Err(plain("A backup began just now. Try again when it is done."));
        }
        let vault = self.vault()?;
        let now = self.now();
        let sites = self.sites()?;
        let _key = self.backups.making.lock().unwrap();
        self.db(|c| {
            let tx = c.unchecked_transaction()?;
            if let Err(e) = vault.put(&tx, KEY, f.key.bytes()) {
                return Ok(Err(e));
            }
            for b in f.opened.sites.iter().flat_map(|s| &s.backups) {
                let site = sites.iter().find(|s| s.url == b.url).map(|s| s.id);
                tx.execute(
                    "INSERT INTO backups (site_id, site_name, site_url, folder, list, why, state, files, tables, rows, bytes, new_bytes,
                                          started_at, ended_at, notes, keep, odd_clock, leave_out)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)
                     ON CONFLICT (list) DO UPDATE SET folder = excluded.folder, keep = excluded.keep",
                    params![
                        site,
                        b.site,
                        b.url,
                        b.folder,
                        b.list,
                        b.why,
                        if b.complete { "complete" } else { "incomplete" },
                        b.files,
                        b.tables,
                        b.rows,
                        b.bytes,
                        b.new_bytes,
                        b.started_at,
                        b.ended_at,
                        serde_json::to_string(&b.notes).expect("plain data"),
                        b.keep,
                        b.odd_clock,
                        serde_json::to_string(&b.leave_out).expect("plain struct")
                    ],
                )?;
            }
            let own = self.home.join("backups");
            let s = Settings {
                folder: (f.root != own).then(|| f.root.clone()),
                // It was typed from where it is saved, or it was this computer's before.
                key_saved_at: Some(settings(&tx)?.key_saved_at.unwrap_or(now)),
                ..settings(&tx)?
            };
            save_settings(&tx, &s)?;
            tx.commit()?;
            Ok(Ok(()))
        })?
        .map_err(|e| plain(e.to_string()))?;
        drop(busy);
        // What the other computer had begun is for nobody now, unless it is at it this minute.
        let me = self.backup_me()?;
        let mut dirs: Vec<&str> = (f.opened.sites.iter().flat_map(|s| &s.backups))
            .map(|b| b.folder.as_str())
            .collect();
        dirs.dedup();
        for dir in dirs {
            let _ = SiteStore::open(Path::new(dir), f.key.clone(), &me)
                .and_then(|s| s.drop_unfinished());
        }
        let n = f.opened.sites.iter().map(|s| s.backups.len()).sum();
        self.record(
            Actor::Human,
            None,
            "Took over a backup folder",
            Outcome::Done,
            &format!("{} in it.", count(n, "backup")),
        );
        *held = None;
        self.backups_changed();
        self.problems_changed();
        Ok(())
    }
}
