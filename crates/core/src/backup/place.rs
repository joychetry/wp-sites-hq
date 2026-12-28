// SPDX-License-Identifier: GPL-3.0-or-later
//! One app at a time in a site's folder, also where a disk on the network has no file locks, or has some that only hold
//! on one computer.
//!
//! Each app that is in the folder has a small file there, its sign, and writes a new number into it every few seconds.
//! Whoever comes writes a sign first and looks for others after that, so of two who come at once at least one sees the
//! other. No clocks are compared: a sign is only taken for dead once this computer has seen the same number in it for
//! ten minutes, and it is deleted before anything else is. So an app that was asleep finds its sign gone, and stops
//! before it says there is a backup.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::store::{
    self, Res, StoreError, is_held, make_new, patiently, plain_file, random_name, remove,
    root_ready,
};

pub(super) const LOCK: &str = "in-use.lock";
const SIGN: &str = "here-";
const RENEW: Duration = Duration::from_millis(if cfg!(test) { 20 } else { 15_000 });
/// A sign that doesn't change for so long is from an app that is gone.
const SILENT: Duration = Duration::from_millis(if cfg!(test) { 1500 } else { 600_000 });
/// How long it waits for another one to be done.
const PATIENCE: Duration = Duration::from_millis(if cfg!(test) { 1000 } else { 5000 });

/// What others' signs said, and since when. This computer's own time, which stands still while it sleeps.
static SEEN: Mutex<BTreeMap<PathBuf, (Vec<u8>, Instant)>> = Mutex::new(BTreeMap::new());
/// The signs of this process.
static HELD: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

/// Folders in tests that are on a disk without file locks.
#[cfg(test)]
pub(super) static NO_LOCKS: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

pub struct Place {
    dir: PathBuf,
    sign: PathBuf,
    /// Only this one's own sign begins with it.
    mark: String,
    stop: Option<mpsc::Sender<()>>,
    renews: Option<JoinHandle<()>>,
    _lock: File,
}

/// The same length each time, so it is written over the one before without a moment of being empty.
fn says(mark: &str, n: u64) -> String {
    format!("{mark} {n:020}\n")
}

impl Place {
    /// `me`: this app on this computer, the same after a crash, so what it left is known as its own.
    pub fn take(dir: &Path, me: &str) -> Res<Self> {
        let began = Instant::now();
        loop {
            match Self::once(dir, me) {
                Err(StoreError::InUse | StoreError::Held) if began.elapsed() <= PATIENCE => {}
                r => return r,
            }
            // Two who keep seeing each other must not go on in step.
            let more = random_name().bytes().next().unwrap_or(0) % 50;
            std::thread::sleep(Duration::from_millis(50 + u64::from(more)));
        }
    }

    /// `InUse`: somebody is here. `Held`: somebody may be.
    fn once(dir: &Path, me: &str) -> Res<Self> {
        let sign = dir.join(format!("{SIGN}{me}"));
        let path = dir.join(LOCK);
        match plain_file(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            r => drop(r?),
        }
        let lock = patiently(&path, || {
            let mut o = OpenOptions::new();
            o.write(true).create(true).truncate(false).open(&path)
        })?;
        #[cfg(test)]
        let lockless = NO_LOCKS.lock().unwrap().contains(dir);
        #[cfg(not(test))]
        let lockless = false;
        if !lockless {
            match lock.try_lock() {
                Ok(()) => {}
                Err(TryLockError::WouldBlock) => return Err(StoreError::InUse),
                // Some network folders have none. The signs do without.
                Err(TryLockError::Error(e)) if e.kind() == ErrorKind::Unsupported => {}
                Err(TryLockError::Error(e)) => return Err(e.into()),
            }
        }
        if !HELD.lock().unwrap().insert(sign.clone()) {
            return Err(StoreError::InUse);
        }
        // From here on dropping it takes the sign away again.
        let mut place = Self {
            dir: dir.to_owned(),
            sign: sign.clone(),
            mark: random_name(),
            stop: None,
            renews: None,
            _lock: lock,
        };
        // Left by a crash of this app: one app has one data folder to itself.
        remove(&sign)?;
        // One that was just deleted is held for as long as somebody still reads it.
        let mut f = make_new(&sign)?;
        f.write_all(says(&place.mark, 0).as_bytes())?;
        f.sync_all()?;
        drop(f);
        place.alone()?;
        let (stop, stopped) = mpsc::channel::<()>();
        let mark = place.mark.clone();
        place.renews = Some(std::thread::spawn(move || {
            let mut n = 0;
            while let Err(mpsc::RecvTimeoutError::Timeout) = stopped.recv_timeout(RENEW) {
                n += 1;
                // Never made again: when it is gone, somebody else took over.
                if let Ok(mut f) = OpenOptions::new().write(true).open(&sign) {
                    let _ = f.write_all(says(&mark, n).as_bytes());
                }
            }
        }));
        place.stop = Some(stop);
        Ok(place)
    }

    /// Nobody else is here, or it is an error. Signs of those who are gone are deleted.
    fn alone(&self) -> Res<()> {
        let mut there = None;
        for e in std::fs::read_dir(&self.dir)? {
            let e = e?;
            let path = e.path();
            if !e.file_name().to_string_lossy().starts_with(SIGN) || path == self.sign {
                continue;
            }
            let now = store::act_on(&path, || match std::fs::symlink_metadata(&path)? {
                m if m.is_file() && m.len() < 1000 => std::fs::read(&path),
                _ => Ok(vec![]),
            });
            let now = match now {
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                // It can't be read, so it can't be taken for a dead one either.
                Err(e) if is_held(&e) => {
                    there.get_or_insert(StoreError::Held);
                    continue;
                }
                r => r?,
            };
            let silent = {
                let mut seen = SEEN.lock().unwrap();
                match seen.get(&path) {
                    Some((was, since)) if *was == now => since.elapsed() >= SILENT,
                    _ => {
                        seen.insert(path.clone(), (now, Instant::now()));
                        false
                    }
                }
            };
            if silent {
                // May take a while, which nobody else's folder has to wait for.
                remove(&path)?;
                SEEN.lock().unwrap().remove(&path);
            } else {
                there = Some(StoreError::InUse);
            }
        }
        there.map_or(Ok(()), Err)
    }

    /// Asked right before anything is deleted, and before and after a list is written: its own sign is still there.
    /// Nobody goes in while it is. Who else tries just now, and has a sign there for a moment, doesn't matter.
    pub fn sure(&self) -> Res<()> {
        match patiently(&self.sign, || std::fs::read(&self.sign)) {
            Ok(b) if b.starts_with(self.mark.as_bytes()) => Ok(()),
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e.into()),
            Err(e) if !root_ready(self.dir.parent().unwrap_or(&self.dir)) => Err(e.into()),
            _ => Err(StoreError::InUse),
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(t) = self.renews.take() {
            let _ = t.join();
        }
        // Only its own: one that took over may have the same name after a copy of the data folder.
        let sign = patiently(&self.sign, || std::fs::read(&self.sign));
        if sign.is_ok_and(|b| b.starts_with(self.mark.as_bytes())) {
            let _ = remove(&self.sign);
        }
        HELD.lock().unwrap().remove(&self.sign);
    }
}

/// A name for this app on this computer. A copy of the data folder on another computer has another one.
pub fn name_of(app: &str, home: &Path) -> String {
    #[cfg(unix)]
    let computer = rustix::system::uname()
        .nodename()
        .to_string_lossy()
        .into_owned();
    #[cfg(not(unix))]
    let computer = std::env::var("COMPUTERNAME").unwrap_or_default();
    use sha2::{Digest, Sha256};
    let all = format!("{app}\0{computer}\0{}", home.display());
    super::keys::hex(&Sha256::digest(all)[..12])
}

/// Whether a file in a site's folder only says who is there.
pub(super) fn is_sign(name: &str) -> bool {
    name == LOCK || name.starts_with(SIGN)
}
