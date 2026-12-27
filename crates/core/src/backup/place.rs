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

use super::store::{Res, StoreError, plain_file, random_name, remove, root_ready};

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
            if let Some(p) = Self::once(dir, me)? {
                return Ok(p);
            }
            if began.elapsed() > PATIENCE {
                return Err(StoreError::InUse);
            }
            // Two who keep seeing each other must not go on in step.
            let more = random_name().bytes().next().unwrap_or(0) % 50;
            std::thread::sleep(Duration::from_millis(50 + u64::from(more)));
        }
    }

    fn once(dir: &Path, me: &str) -> Res<Option<Self>> {
        let sign = dir.join(format!("{SIGN}{me}"));
        let path = dir.join(LOCK);
        if path.symlink_metadata().is_ok() {
            plain_file(&path)?;
        }
        let mut o = OpenOptions::new();
        let lock = o.write(true).create(true).truncate(false).open(path)?;
        #[cfg(test)]
        let lockless = NO_LOCKS.lock().unwrap().contains(dir);
        #[cfg(not(test))]
        let lockless = false;
        if !lockless {
            match lock.try_lock() {
                Ok(()) => {}
                Err(TryLockError::WouldBlock) => return Ok(None),
                // Some network folders have none. The signs do without.
                Err(TryLockError::Error(e)) if e.kind() == ErrorKind::Unsupported => {}
                Err(TryLockError::Error(e)) => return Err(e.into()),
            }
        }
        if !HELD.lock().unwrap().insert(sign.clone()) {
            return Ok(None);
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
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&sign)?;
        f.write_all(says(&place.mark, 0).as_bytes())?;
        f.sync_all()?;
        drop(f);
        if !place.alone()? {
            return Ok(None);
        }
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
        Ok(Some(place))
    }

    /// Nobody else is here. Signs of those who are gone are deleted.
    fn alone(&self) -> Res<bool> {
        let mut alone = true;
        for e in std::fs::read_dir(&self.dir)? {
            let e = e?;
            let path = e.path();
            if !e.file_name().to_string_lossy().starts_with(SIGN) || path == self.sign {
                continue;
            }
            let now = match std::fs::symlink_metadata(&path) {
                Ok(m) if m.is_file() && m.len() < 1000 => std::fs::read(&path),
                Ok(_) => Ok(vec![]),
                Err(e) => Err(e),
            };
            let now = match now {
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                r => r?,
            };
            let mut seen = SEEN.lock().unwrap();
            let silent = match seen.get(&path) {
                Some((was, since)) if *was == now => since.elapsed() >= SILENT,
                _ => {
                    seen.insert(path.clone(), (now, Instant::now()));
                    false
                }
            };
            if silent {
                remove(&path)?;
                seen.remove(&path);
            } else {
                alone = false;
            }
        }
        Ok(alone)
    }

    /// Asked right before anything is deleted, and before and after a list is written: its own sign is still there.
    /// Nobody goes in while it is. Who else tries just now, and has a sign there for a moment, doesn't matter.
    pub fn sure(&self) -> Res<()> {
        match std::fs::read(&self.sign) {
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
        if std::fs::read(&self.sign).is_ok_and(|b| b.starts_with(self.mark.as_bytes())) {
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
