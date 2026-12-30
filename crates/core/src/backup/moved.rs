// SPDX-License-Identifier: GPL-3.0-or-later
//! Moving the backups to another folder: copy, read back, switch, then delete the old ones.
//!
//! The switch is one write to the database. Before it the old folder is the backup folder and what is in the new one is
//! rubbish; after it the new one is, and the old one is. The database also knows which of the two is being cleared, so
//! wherever the app stops, the next start puts it right.

use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::watch;

use super::keys::BackupKey;
use super::place::{self, Place};
use super::store::{
    self, RESERVE, Res, StoreError, make_dir, patiently, plain_file, remove, sync_dir, unless_held,
};
use super::{Settings, new_busy, save_settings, select, settings};
use crate::Core;
use crate::activity::{Actor, Outcome};
use crate::connect::{SiteError, plain};

/// The folder the app makes when the picked one has something in it.
pub(super) const OWN: &str = "WP Sites HQ backups";
/// Says that a folder is only half a copy, and whose.
const HALF: &str = "wp-sites-hq-moving.json";
/// The move among what runs. Backups count from 1.
pub(super) const MOVE: i64 = 0;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Moving {
    to: PathBuf,
    token: String,
    /// The app made the folder, so it goes too.
    made: bool,
}

/// The sites' folders this key opens.
fn ours(root: &Path, key: &BackupKey) -> Res<Vec<PathBuf>> {
    let mut out = vec![];
    for e in std::fs::read_dir(root)? {
        let dir = e?.path();
        if store::read_about(&dir)?.is_some_and(|a| a["key"] == key.id()) {
            out.push(dir);
        }
    }
    out.sort();
    Ok(out)
}

/// The files in a site's folder, by their place in it, `about.json` first. Links stay where they are.
fn files(dir: &Path) -> Res<Vec<PathBuf>> {
    let (mut out, mut dirs) = (vec![], vec![PathBuf::new()]);
    while let Some(at) = dirs.pop() {
        for e in std::fs::read_dir(dir.join(&at))? {
            let e = e?;
            let (name, kind) = (at.join(e.file_name()), e.file_type()?);
            if kind.is_dir() {
                dirs.push(name);
            } else if kind.is_file() && !place::is_sign(&e.file_name().to_string_lossy()) {
                out.push(name);
            }
        }
    }
    out.sort_by_key(|p| (p.as_os_str() != store::ABOUT, p.clone()));
    Ok(out)
}

/// Copy a file and read the copy back. `go` hears of every byte twice.
fn copy(from: &Path, to: &Path, go: &dyn Fn(u64) -> bool) -> Res<()> {
    plain_file(from)?;
    let hash = |f: &mut dyn Read, w: Option<&mut File>| -> Res<[u8; 32]> {
        let (mut h, mut w, mut buf) = (Sha256::new(), w, vec![0; 1 << 20]);
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                return Ok(h.finalize().into());
            }
            h.update(&buf[..n]);
            if let Some(w) = &mut w {
                w.write_all(&buf[..n])?;
            }
            if !go(n as u64) {
                return Err(StoreError::Stopped);
            }
        }
    };
    let open = |p: &Path| patiently(p, || File::open(p));
    let mut new = store::make_new(to)?;
    let was = hash(&mut open(from)?, Some(&mut new))?;
    new.sync_all()?;
    drop(new);
    if hash(&mut open(to)?, None)? != was {
        return Err(StoreError::Damaged);
    }
    Ok(())
}

/// Delete a site's files, but only those that `there` has too, and the folders when nothing is left in them.
fn clear(dir: &Path, there: Option<&Path>) -> Res<()> {
    let mut last = files(dir)?;
    // `about.json` goes last: what stays can still be opened.
    last.reverse();
    let mut all = true;
    for f in &last {
        let size = plain_file(&dir.join(f))?;
        let there = match there {
            Some(t) => unless_held(plain_file(&t.join(f)))?,
            None => None,
        };
        if there.is_some_and(|n| n >= size) {
            if f.as_os_str() != store::ABOUT || all {
                remove(&dir.join(f))?;
            }
        } else {
            all = false;
        }
    }
    if all {
        for d in ["packs", "backups"] {
            let _ = std::fs::remove_dir(dir.join(d));
        }
    }
    Ok(())
}

impl Core {
    /// Where the backups go when a person picks this folder: never between their own files.
    pub(super) fn backup_target(&self, picked: &Path) -> Result<PathBuf, SiteError> {
        let gone = |_| plain("That folder isn't there.");
        let bare = |d: &Path| std::fs::read_dir(d).map(|mut d| d.next().is_none());
        if bare(picked).map_err(gone)? {
            return Ok(picked.to_owned());
        }
        let to = picked.join(OWN);
        match bare(&to) {
            Ok(false) => Err(plain(format!(
                "There is a folder \"{OWN}\" with something in it there already. Pick another place."
            ))),
            _ => Ok(to),
        }
    }

    /// Begin to move the backups. Answers as soon as it is under way.
    pub(super) fn move_backups(self: &Arc<Self>, picked: &Path) -> Result<(), SiteError> {
        let (root, _) = self.backup_root()?;
        let key = self.backup_key(false)?;
        let key = key.ok_or_else(|| plain("There is no recovery key yet."))?;
        let real = |p: &Path| p.canonicalize().map_err(StoreError::from);
        let (old, new) = (real(&root)?, real(picked)?);
        if new == old || new.join(OWN) == old {
            return Err(plain("The backups are in that folder already."));
        }
        if new.starts_with(&old) {
            return Err(plain(
                "That folder is inside the backup folder. Pick one outside it.",
            ));
        }
        let to = self.backup_target(picked)?;
        let (stop, stopped) = watch::channel(false);
        {
            // Nobody marks one to stay in the folder that goes.
            let _one = self.backups.choosing.lock().unwrap();
            let mut busy = self.backups.busy.lock().unwrap();
            if !busy.is_empty() {
                return Err(plain(
                    "Something is being done with the backups now. Stop it or wait until it is done, then move them.",
                ));
            }
            busy.insert(MOVE, new_busy(MOVE, None, "move", String::new(), stop));
        }
        self.backups.said.lock().unwrap().clear();
        self.backups_changed();
        let core = self.clone();
        self.on_its_own_thread(MOVE, async move {
            let r = core.do_move(&root, to, &key, &stopped);
            let (outcome, detail) = match r {
                Ok(()) => (Outcome::Done, String::new()),
                #[cfg(test)]
                Err(StoreError::Killed) => return,
                Err(e) => {
                    core.undo_move();
                    let e = match e {
                        StoreError::Full => "There isn't enough room in the new folder.".into(),
                        e => e.to_string(),
                    };
                    (
                        Outcome::Failed,
                        format!("{e} Everything is still in the old folder."),
                    )
                }
            };
            *core.backups.said.lock().unwrap() = detail.clone();
            core.record(
                Actor::Human,
                None,
                "Moved the backup folder",
                outcome,
                &detail,
            );
        });
        Ok(())
    }

    pub(super) fn do_move(
        &self,
        root: &Path,
        to: PathBuf,
        key: &BackupKey,
        stopped: &watch::Receiver<bool>,
    ) -> Res<()> {
        let broke = |e: SiteError| StoreError::Io(std::io::Error::other(e.to_string()));
        let me = self.backup_me().map_err(broke)?;
        let dirs = ours(root, key)?;
        // Nobody else writes in any of them until it is done.
        let places: Vec<Place> = dirs
            .iter()
            .map(|d| Place::take(d, &me))
            .collect::<Res<_>>()?;
        let mut all = vec![];
        for dir in &dirs {
            for f in files(dir)? {
                let size = plain_file(&dir.join(&f))?;
                all.push((dir, f, size));
            }
        }
        let bytes: u64 = all.iter().map(|f| f.2).sum();
        let near = if to.exists() { Some(&*to) } else { to.parent() };
        if near
            .and_then(store::free)
            .is_some_and(|f| f < bytes.saturating_add(RESERVE))
        {
            return Err(StoreError::Full);
        }
        self.backup_at(MOVE, |b| b.total = bytes.saturating_mul(2));
        let half = Moving {
            made: !to.exists(),
            token: store::random_name(),
            to: to.clone(),
        };
        // Known before there is anything, so a crash leaves nothing nobody knows of.
        self.db(|c| {
            let s = Settings {
                moving: Some(half.clone()),
                ..settings(c)?
            };
            save_settings(c, &s)
        })
        .map_err(broke)?;
        self.may_die()?;
        make_dir(&to)?;
        // Another app that moves in here at the same moment has its own there.
        let mark = to.join(HALF);
        let mut f = store::make_new(&mark).map_err(|e| match e.kind() {
            ErrorKind::AlreadyExists => StoreError::InUse,
            _ => e.into(),
        })?;
        if let Err(e) = f
            .write_all(half.token.as_bytes())
            .and_then(|()| f.sync_all())
        {
            drop(f);
            let _ = remove(&mark);
            return Err(e.into());
        }
        drop(f);
        sync_dir(&to)?;
        self.may_die()?;
        let go = |n: u64| {
            self.backup_at(MOVE, |b| b.done += n);
            !*stopped.borrow()
        };
        let mut last = None;
        for (dir, f, _) in &all {
            let site = to.join(dir.file_name().expect("a folder in the backup folder"));
            let at = site.join(f);
            // One that is there already is somebody else's.
            if last.replace(dir) != Some(dir) {
                patiently(&site, || std::fs::create_dir(&site))?;
                crate::paths::ensure_private_dir(&site)
                    .map_err(|e| StoreError::Io(std::io::Error::other(e.to_string())))?;
                self.may_die()?;
            }
            make_dir(at.parent().expect("below the site's folder"))?;
            copy(&dir.join(f), &at, &go)?;
            self.may_die()?;
        }
        for dir in &dirs {
            let site = to.join(dir.file_name().expect("as above"));
            for d in ["packs", "backups"] {
                make_dir(&site.join(d))?;
                sync_dir(&site.join(d))?;
            }
            sync_dir(&site)?;
        }
        for p in &places {
            p.sure()?;
        }
        store::mark_root(&to)?;
        self.may_die()?;
        self.db(|c| {
            let tx = c.unchecked_transaction()?;
            for dir in &dirs {
                let new = to.join(dir.file_name().expect("as above"));
                tx.execute(
                    "UPDATE backups SET folder = ?2 WHERE folder = ?1",
                    params![dir.display().to_string(), new.display().to_string()],
                )?;
            }
            let own = self.home.join("backups");
            let s = Settings {
                folder: (to != own).then(|| to.clone()),
                moving: None,
                leaving: Some(root.to_owned()),
                ..settings(&tx)?
            };
            save_settings(&tx, &s)?;
            tx.commit()
        })
        .map_err(broke)?;
        self.may_die()?;
        // From here on it is moved. What can't be deleted now goes at the next start.
        drop(places);
        let _ = self.leave(root, &to, key);
        Ok(())
    }

    /// Clear the folder the backups were in. Nothing goes that the new one doesn't have.
    fn leave(&self, old: &Path, new: &Path, key: &BackupKey) -> Res<()> {
        remove(&new.join(HALF))?;
        if old.exists() {
            let me = self.backup_me().map_err(|_| StoreError::InUse)?;
            for dir in ours(old, key)? {
                let place = Place::take(&dir, &me)?;
                clear(&dir, dir.file_name().map(|n| new.join(n)).as_deref())?;
                drop(place);
                self.may_die()?;
                if !dir.join(store::ABOUT).exists() {
                    remove(&dir.join(place::LOCK))?;
                    let _ = std::fs::remove_dir(&dir);
                }
            }
            if store::unmark_root(old)? && (old.ends_with(OWN) || old == self.home.join("backups"))
            {
                let _ = std::fs::remove_dir(old);
            }
        }
        let _ = self.db(|c| {
            let s = Settings {
                leaving: None,
                ..settings(c)?
            };
            save_settings(c, &s)
        });
        Ok(())
    }

    /// The switch never came: what was copied goes again. Only in a folder that says it is this half.
    fn undo_move(&self) {
        let Ok(Some(half)) = self.db(|c| Ok(settings(c)?.moving)) else {
            return;
        };
        let undo = || -> Res<()> {
            let to = &half.to;
            let mark = to.join(HALF);
            let token = match patiently(&mark, || std::fs::read(&mark)) {
                // Not that far yet, or its disk is away: nothing says it is ours, so nothing is deleted.
                Err(e) if e.kind() == ErrorKind::NotFound => vec![],
                r => r?,
            };
            if token == half.token.as_bytes() {
                // Only what has its original where it came from.
                let (Ok((old, _)), Ok(Some(key))) = (self.backup_root(), self.backup_key(false))
                else {
                    return Err(StoreError::InUse);
                };
                for dir in ours(&old, &key)? {
                    let copy = to.join(dir.file_name().expect("a folder in the backup folder"));
                    // Others only come once there is the mark, and by then all of its own have their label.
                    let theirs = match store::read_about(&copy)? {
                        Some(a) => a["key"] != key.id(),
                        None => store::root_ready(to),
                    };
                    if !theirs && copy.symlink_metadata().is_ok_and(|m| m.is_dir()) {
                        patiently(&copy, || std::fs::remove_dir_all(&copy))?;
                    }
                }
                store::unmark_root(to)?;
                remove(&mark)?;
            }
            if half.made {
                let _ = std::fs::remove_dir(to);
            }
            Ok(())
        };
        // Its disk may be back at the next start.
        if undo().is_ok() {
            let _ = self.db(|c| {
                let s = Settings {
                    moving: None,
                    ..settings(c)?
                };
                save_settings(c, &s)
            });
        }
    }

    /// At start: put right what a move left, then go on with the backups.
    pub(crate) fn after_a_move(self: &Arc<Self>) {
        let Ok(set) = self.db(settings) else { return };
        if set.moving.is_none() && set.leaving.is_none() {
            return self.resume_backups();
        }
        let (stop, _) = watch::channel(false);
        let entry = new_busy(MOVE, None, "move", String::new(), stop);
        self.backups.busy.lock().unwrap().insert(MOVE, entry);
        let core = self.clone();
        self.on_its_own_thread(MOVE, async move {
            core.undo_move();
            if let Some(old) = set.leaving
                && let (Ok((new, _)), Ok(Some(key))) = (core.backup_root(), core.backup_key(false))
                && store::root_ready(&new)
            {
                let _ = core.leave(&old, &new, &key);
            }
            core.backups.busy.lock().unwrap().remove(&MOVE);
            core.resume_backups();
        });
    }

    /// The folder went, and a person picked one: it may be the same one with another name, as a disk has now and then.
    pub(super) fn same_backups(&self, picked: &Path) -> Result<bool, SiteError> {
        let Some(key) = self.backup_key(false)? else {
            return Ok(false);
        };
        let rows = self.db(|c| select(c, "folder <> ''", []))?;
        for root in [picked.to_owned(), picked.join(OWN)] {
            if !store::root_ready(&root) {
                continue;
            }
            let mut found = vec![];
            for b in &rows {
                let name = Path::new(&b.folder).file_name().unwrap_or_default();
                let dir = root.join(name);
                if store::is_of(&dir, &b.site_url, &key)? {
                    found.push((b.id, dir.display().to_string()));
                }
            }
            if found.is_empty() {
                continue;
            }
            self.db(|c| {
                let tx = c.unchecked_transaction()?;
                for (id, dir) in &found {
                    tx.execute(
                        "UPDATE backups SET folder = ?2 WHERE id = ?1",
                        params![id, dir],
                    )?;
                }
                let own = self.home.join("backups");
                let s = Settings {
                    folder: (root != own).then_some(root),
                    ..settings(&tx)?
                };
                save_settings(&tx, &s)?;
                tx.commit()
            })?;
            return Ok(true);
        }
        Ok(false)
    }

    /// Tests end the app at any of these places.
    fn may_die(&self) -> Res<()> {
        #[cfg(test)]
        if let Some(n) = &mut self.backups.test.lock().unwrap().die_after {
            *n = n.saturating_sub(1);
            if *n == 0 {
                return Err(StoreError::Killed);
            }
        }
        Ok(())
    }
}
