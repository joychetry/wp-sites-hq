// SPDX-License-Identifier: GPL-3.0-or-later
//! Putting a site back as a backup has it.
//!
//! The connector puts a file on the site (`restore-begin`) that works without WordPress; everything after that goes
//! through it. Until the switch the site isn't touched: the files and tables wait beside it. The switch is only renames,
//! and what was there stays until a person keeps the restore. So each step can be sent again, and a restore that stopped
//! goes on or back from wherever it was: the site knows how far it is, `restores` only which way it was going.
//!
//! A site that can't be asked has no connector that would do this: see `hand`.
//!
//! Only the window may start, continue, undo or keep one. Its address and secret leave this module only towards the site.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use rusqlite::{Connection, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::sync::watch;
use zeroize::Zeroizing;

use super::keys::{Kind, hex};
use super::leave::{LeaveOut, Rules, parent, raw};
use super::run::{Asking, End, Go, Listing, Start, bytes_text, failed, give_up, rows, wait_for};
use super::store::{self, FileEntry, List, SiteStore};
use super::{Backup, Busy, DAY, NEEDS_PLUGIN, moved, new_busy};
use crate::Core;
use crate::activity::{Actor, Outcome};
use crate::connect::{Grant, SiteError, answered, plain};
use crate::fleet::has_tool;
use crate::net::{self, Retry};
use crate::sites::{Mode, Site, is_local_host};
use hand::{Asked, Hand};

pub mod hand;
mod shut;

/// Of a piece of a file, or of rows, in one request.
const FIRST: usize = 1024 * 1024;
const LEAST: usize = 64 * 1024;
const MOST: usize = 2 * 1024 * 1024;
/// Rows are cut here, at a line feed: always the same, so going on after a stop finds its number again.
const SEGMENT: usize = if cfg!(test) { 3000 } else { FIRST };
/// The site needs some room to go on working.
const RESERVE: u64 = 64 * 1024 * 1024;
/// A door with less time left is replaced before the switch, so that there is a day to undo it.
const HALF_HOUR: i64 = 1800;
/// This long before the site ends it by itself the app does, which also cleans up at once.
const BEFORE_END: i64 = 300;
/// For so many files that the lists left out the site is asked whether it still has them.
const ASKED_FOR: usize = 2000;
/// How long a step the site is still at is waited for.
const PATIENCE: u32 = if cfg!(test) { 5000 } else { 600 };

pub(crate) const IN_THE_WAY: &str =
    "A restore of this site isn't finished yet. Finish it under Backups first.";
pub(crate) const AGENTS_WAIT: &str = "This site is being restored. Agents can go on when the restore is kept or undone in WP Sites HQ.";
const OLD_PLUGIN: &str = "This site's plugin can't restore yet. Update WP Sites HQ on the site.";
const BLOCKED: &str = "The site's server doesn't let the file through which a restore works answer. A security plugin or the hosting may block new PHP files.";
const CLOSED: &str = "WP Sites HQ was closed.";
const LEFT: &str = "The site didn't answer, so what the restore put there is still on its disk. The site deletes it by itself within two days.";
const RAN_OUT: &str =
    "The site ended this restore by itself after 24 hours. Have a look at the site.";
const UNREACHED: &str = "Undo can't be reached: the file on the site through which it works doesn't answer. A restored .htaccess or .user.ini, or a security plugin, may block it. Rename that file on the server, for example over FTP, then choose Check again.";
const NOT_CONFIRMED: &str = "The site hasn't confirmed that the restore is kept, so it stays open here. What was there before the restore may still be on the site and take room.";
const UNDO_LATER: &str = "WordPress or a plugin is being updated on the site right now. Undo the restore when that is done.";
const DAMAGED: &str =
    "The backup doesn't read back from this computer's disk. Check it under Backups.";
const UNTOUCHED: &str = "Nothing was changed on the site.";
/// The restore file leaves a site closed for a minute at most once everything is in its place.
const OPENS: Duration = if cfg!(test) {
    Duration::from_millis(400)
} else {
    Duration::from_secs(65)
};
const NOT_CLEARED: &str = "The site's object cache couldn't be cleared, so people who were removed may still get in, and old settings may come back. Clear the object cache in the site's caching plugin, or ask your host to.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    Everything,
    Files,
    Database,
}

impl What {
    fn as_str(self) -> &'static str {
        match self {
            What::Everything => "everything",
            What::Files => "files",
            What::Database => "database",
        }
    }
}

/// What a site got since a moment, as its plugin counts it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gained {
    /// New ones, pages too.
    pub posts: u64,
    /// New files.
    pub media: u64,
    /// Posts, pages and media files that were there before.
    pub changed: u64,
    pub comments: u64,
    /// `None`: no shop.
    pub orders: Option<u64>,
    pub users: u64,
    /// Those of the users who are administrators.
    pub admins: Vec<String>,
}

/// What a restore of the database would break for good, so it isn't done.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ties {
    /// Tables of other programs that point into the site's.
    pub tables: Vec<String>,
    pub triggers: Vec<Trigger>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Trigger {
    pub name: String,
    pub table: String,
}

impl Ties {
    fn of(said: &Value) -> Self {
        serde_json::from_value(said["ties"].clone()).unwrap_or_default()
    }

    /// Why the database can't be restored. Empty: it can.
    fn text(&self) -> String {
        let mut out = String::new();
        if !self.tables.is_empty() {
            out = format!(
                "Tables of another program point into this site's: {}. ",
                self.tables.join(", ")
            );
        }
        if !self.triggers.is_empty() {
            let all = self.triggers.iter();
            let all = all.map(|t| format!("{} on {}", t.name, t.table));
            out += &format!(
                "The site's tables have triggers: {}. ",
                all.collect::<Vec<_>>().join(", ")
            );
        }
        if !out.is_empty() {
            out += "A restore of the database would break that, so only the files can be restored.";
        }
        out
    }
}

/// What a person's lists left out of a backup, so that a restore of it doesn't bring it back.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LeftOut {
    pub files: u64,
    pub bytes: u64,
    /// Those of them that aren't on the site now, so nothing has them. `None`: not known. The others stay as they are.
    pub gone: Option<u64>,
    pub gone_bytes: Option<u64>,
}

impl LeftOut {
    /// `gone`: the places in the list of those that aren't on the site, when that is known.
    fn of(list: &List, gone: Option<&[usize]>) -> Self {
        Self {
            files: list.left.len() as u64,
            bytes: list.left.iter().map(|f| f.size).sum(),
            gone: gone.map(|g| g.len() as u64),
            gone_bytes: gone.map(|g| g.iter().map(|&i| list.left[i].size).sum()),
        }
    }
}

/// Which of the files the lists left out aren't in this listing of the site. One that can't be read now is there, and so is
/// one in a folder the site doesn't look into: a restore leaves both.
fn gone_of(list: &List, now: &Listing) -> Vec<usize> {
    let files = now.files.iter().map(|f| (f.root.as_str(), f.path.as_str()));
    let there: HashSet<_> = files.collect();
    let mut odd: HashMap<&str, HashSet<Vec<u8>>> = HashMap::new();
    for p in &now.problems {
        let root = p.root.as_deref().unwrap_or_default();
        odd.entry(root).or_default().insert(raw(&p.path));
    }
    let all = list.left.iter().enumerate();
    let gone = all.filter(|(_, f)| {
        !there.contains(&(f.root.as_str(), f.path.as_str()))
            && !(odd.get(f.root.as_str())).is_some_and(|o| inside(&raw(&f.path), o))
    });
    gone.map(|(i, _)| i).collect()
}

/// What the site got since the switch, which an undo loses.
#[derive(Debug, Default, Serialize)]
pub struct UndoLook {
    /// `None`: the site couldn't count it.
    pub gained: Option<Gained>,
    /// When it was switched, by the site's clock. 0: not known.
    pub since: i64,
}

/// What the first screen of a restore shows.
#[derive(Debug, Default, Serialize)]
pub struct RestoreLook {
    pub backup_id: i64,
    pub site_name: String,
    /// When the backup was begun.
    pub at: i64,
    pub files: u64,
    pub tables: u64,
    /// `None`: the site couldn't count it.
    pub gained: Option<Gained>,
    /// Who gets the rights of an administrator back. `None`: the backup doesn't say who had them.
    pub returning: Option<Vec<String>>,
    /// What a person's lists left out of the backup. `None`: nothing.
    pub left_out: Option<LeftOut>,
    /// Why only the files can be restored, or empty.
    pub files_only: String,
    /// So many sites, if it is a network. Otherwise 0.
    pub network: u64,
    /// The site can't be asked, so a person has to put a file there. The two above aren't known then.
    pub by_hand: bool,
    /// Why it can't be asked.
    pub reason: String,
    /// The site works: signing in again may be all it needs.
    pub sign_in: bool,
    /// The backup is from before the plugin noted what a file has to know.
    pub older: bool,
    /// How far the site's clock is off, in seconds, if by more than an hour.
    pub clock: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Restore {
    pub id: i64,
    pub backup_id: Option<i64>,
    pub backup_at: i64,
    pub site_id: i64,
    pub site_name: String,
    pub site_url: String,
    pub what: String,
    #[serde(skip)]
    config: bool,
    #[serde(skip)]
    work: String,
    pub step: String,
    pub state: String,
    #[serde(skip)]
    address: String,
    /// Until when it can be undone.
    pub until: i64,
    pub started_at: i64,
    pub switched_at: Option<i64>,
    pub ended_at: Option<i64>,
    /// The site was found well after the switch. Otherwise it stays open until a person decides.
    pub well: bool,
    /// Undo can be reached.
    pub reach: bool,
    pub message: String,
    /// upload, confirm, login: what it waits for a person to do.
    pub waits: String,
    /// It goes through a file that a person puts on the site.
    pub hand: Option<Hand>,
    /// What became of the site's object cache: cleared, nothing (to clear), failed. Empty: not known.
    pub cache: String,
    /// What the lists left out of the backup, so it wasn't brought back. `None`: nothing, or it isn't known yet.
    pub left_out: Option<LeftOut>,
    /// Folders that stayed because of such files, and whose own .htaccess or web.config went because the app doesn't know
    /// that it only refuses everybody. So what is in them may be open to everybody. Empty before the switch and after undo.
    pub open_folders: Vec<String>,
    /// The app has to sign in to the site again.
    pub signed_out: bool,
    /// While it runs.
    pub busy: Option<Busy>,
}

impl Restore {
    /// The object cache may still hold what the other database had. Files alone change nothing of what it holds.
    fn not_cleared(&self) -> bool {
        self.cache == "failed" && self.what != "files"
    }

    fn expires_at(&self) -> i64 {
        self.until + BEFORE_END
    }

    /// The site is as it was.
    fn before_switch(&self) -> bool {
        matches!(
            self.step.as_str(),
            "begin" | "look" | "compare" | "send" | "load"
        )
    }
}

const COLUMNS: &str = "r.id, r.backup_id, r.backup_at, r.site_id, s.name, s.url, r.what, r.config, r.work, r.step, r.state, r.address, \
     r.expires_at, r.started_at, r.switched_at, r.ended_at, r.message, r.well, r.reach, r.waits, r.hand, s.sign_in_again, r.cache, r.left_out, r.open_folders";

fn restore(r: &Row) -> rusqlite::Result<Restore> {
    // They go in the switch, and an undo brings them back.
    let went = r.get::<_, Option<i64>>(14)?.is_some() && r.get::<_, String>(10)? != "undone";
    Ok(Restore {
        id: r.get(0)?,
        backup_id: r.get(1)?,
        backup_at: r.get(2)?,
        site_id: r.get(3)?,
        site_name: r.get(4)?,
        site_url: r.get(5)?,
        what: r.get(6)?,
        config: r.get(7)?,
        work: r.get(8)?,
        step: r.get(9)?,
        state: r.get(10)?,
        address: r.get(11)?,
        until: r.get::<_, i64>(12)? - BEFORE_END,
        started_at: r.get(13)?,
        switched_at: r.get(14)?,
        ended_at: r.get(15)?,
        message: r.get(16)?,
        well: r.get(17)?,
        reach: r.get(18)?,
        waits: r.get(19)?,
        hand: serde_json::from_str(&r.get::<_, String>(20)?).ok(),
        signed_out: r.get(21)?,
        cache: r.get(22)?,
        left_out: serde_json::from_str(&r.get::<_, String>(23)?).ok(),
        open_folders: match went {
            true => serde_json::from_str(&r.get::<_, String>(24)?).unwrap_or_default(),
            false => vec![],
        },
        busy: None,
    })
}

fn select(c: &Connection, which: &str, p: impl rusqlite::Params) -> rusqlite::Result<Vec<Restore>> {
    c.prepare(&format!(
        "SELECT {COLUMNS} FROM restores r JOIN sites s ON s.id = r.site_id WHERE {which} ORDER BY r.id DESC"
    ))?
    .query_map(p, restore)?
    .collect()
}

/// The vault's name of a restore's secret.
pub(crate) fn secret_name(id: i64) -> String {
    format!("restore:{id}")
}

/// Its place among what is busy. A backup's own number is above zero, a move's is zero.
fn busy_id(id: i64) -> i64 {
    -id
}

fn same_address(a: &str, b: &str) -> bool {
    a.trim_end_matches('/') == b.trim_end_matches('/')
}

impl Core {
    /// Open ones, and those that ended in the last day.
    pub fn restores(&self) -> Result<Vec<Restore>, SiteError> {
        let since = self.now() - DAY;
        let mut all = self.db(|c| select(c, "r.ended_at IS NULL OR r.ended_at > ?1", [since]))?;
        let busy = self.backups.busy.lock().unwrap();
        for r in &mut all {
            r.busy = busy.get(&busy_id(r.id)).cloned();
        }
        Ok(all)
    }

    pub(super) fn restore_row(&self, id: i64) -> Result<Restore, SiteError> {
        self.db(|c| select(c, "r.id = ?1", [id]))?
            .pop()
            .ok_or_else(|| plain("This restore is gone."))
    }

    /// Whether a restore of this site isn't finished: nothing else may change the site then.
    pub(crate) fn restore_open(&self, site: i64) -> bool {
        let sql = "SELECT EXISTS (SELECT 1 FROM restores WHERE site_id = ?1 AND ended_at IS NULL)";
        // Not known: then it is safer to wait.
        self.db(|c| c.query_row(sql, [site], |r| r.get(0)))
            .unwrap_or(true)
    }

    /// Visitors may see the maintenance page of a restore.
    pub(crate) fn restore_switches(&self, site: i64) -> bool {
        let sql = "SELECT EXISTS (SELECT 1 FROM restores WHERE site_id = ?1 AND ended_at IS NULL AND step IN ('switch', 'undo'))";
        self.db(|c| c.query_row(sql, [site], |r| r.get(0)))
            .unwrap_or(false)
    }

    /// A restore changes the site, or a site is halfway: agents don't even read it.
    pub(crate) fn restore_at_work(&self, site: i64) -> bool {
        let sql = "SELECT EXISTS (SELECT 1 FROM restores WHERE site_id = ?1 AND ended_at IS NULL AND state <> 'ready')";
        self.db(|c| c.query_row(sql, [site], |r| r.get(0)))
            .unwrap_or(true)
    }

    /// A restore runs now: not a moment to restart the app by itself.
    pub(crate) fn restore_runs(&self) -> bool {
        self.backups.busy.lock().unwrap().keys().any(|id| *id < 0)
    }

    /// The name of a site that is being switched now, for the question before the app is closed.
    pub fn switching(&self) -> Option<String> {
        let all = self.restores().ok()?;
        all.into_iter()
            .find(|r| r.busy.is_some() && matches!(r.step.as_str(), "switch" | "undo"))
            .map(|r| r.site_name)
    }

    /// Backups an open restore reads from stay.
    pub(super) fn restores_use(c: &Connection) -> rusqlite::Result<HashSet<i64>> {
        c.prepare(
            "SELECT backup_id FROM restores WHERE ended_at IS NULL AND backup_id IS NOT NULL",
        )?
        .query_map([], |r| r.get(0))?
        .collect()
    }

    /// A site can be removed unless there is still something to finish on it. After a day also one that can't be finished.
    pub(crate) fn restore_holds(&self, site: i64) -> Result<(), SiteError> {
        let open = self.db(|c| select(c, "r.site_id = ?1 AND r.ended_at IS NULL", [site]))?;
        let now = self.now();
        let busy = |r: &Restore| {
            let busy = self.backups.busy.lock().unwrap();
            busy.contains_key(&busy_id(r.id))
        };
        match open.iter().any(|r| busy(r) || now < r.expires_at()) {
            true => Err(plain(IN_THE_WAY)),
            false => Ok(()),
        }
    }

    /// Everything that speaks against restoring this backup, but for what only the site knows.
    /// `None`: its site isn't in the app.
    fn may_restore(&self, id: i64) -> Result<(Backup, Option<Site>), SiteError> {
        let b = self.backup_row(id)?;
        let site = match b.site_id {
            Some(id) => Some(self.site(id)?),
            None => self.site_at(&b.site_url)?,
        };
        if !b.good() {
            return Err(plain(
                "Only a complete backup can be restored. Something of this one is missing or doesn't read back.",
            ));
        }
        let url = site.as_ref().map_or(&b.site_url, |s| &s.url);
        if !same_address(&b.site_url, url) {
            return Err(plain(format!(
                "This backup is of {}. It can only be restored to that address.",
                b.site_url
            )));
        }
        let url = reqwest::Url::parse(url).map_err(|_| plain("The site has no address."))?;
        if url.scheme() != "https" && !is_local_host(&url) {
            return Err(plain(
                "A restore needs a site with a secure address (https).",
            ));
        }
        if site.as_ref().is_some_and(|s| self.restore_open(s.id)) {
            return Err(plain(IN_THE_WAY));
        }
        self.folder_in_use(&b)?;
        Ok((b, site))
    }

    /// Read the list of a backup, and whether it can go back at all.
    fn restorable(&self, b: &Backup) -> Result<List, SiteError> {
        let list = self.open_store(b)?.read_list(&b.list)?;
        if !same_address(&list.url, &b.site_url) {
            return Err(plain(format!(
                "This backup is of {}. It can only be restored to that address.",
                list.url
            )));
        }
        Ok(list)
    }

    /// What a person sees before a restore: which backup it is, and what the site got since, which would be gone.
    pub async fn look_at_restore(self: &Arc<Self>, backup: i64) -> Result<RestoreLook, SiteError> {
        let (b, site) = self.may_restore(backup)?;
        let list = self.restorable(&b)?;
        let look = RestoreLook {
            backup_id: b.id,
            site_name: site.as_ref().map_or(&b.site_name, |s| &s.name).clone(),
            at: b.started_at,
            files: list.files.len() as u64,
            tables: list.tables.len() as u64,
            network: hand::network(&list),
            left_out: (!list.left.is_empty()).then(|| LeftOut::of(&list, None)),
            ..Default::default()
        };
        let asked = match &site {
            Some(s) => Some(self.ask_site(s, &list, &b).await?),
            None => None,
        };
        let said = match asked {
            Some(Asked::Said(said)) => said,
            not => return self.look_by_hand(look, &list, &b.site_url, not),
        };
        if said.get("gained").is_none() || said.get("ties").is_none() {
            return Err(plain(OLD_PLUGIN));
        }
        let mut look = look;
        if let (Some(left), Some(s)) = (&mut look.left_out, &site)
            && let Some(gone) = self.left_and_gone(s.id, &list).await
        {
            self.note_gone(b.id, &gone)?;
            *left = LeftOut::of(&list, Some(&gone));
        }
        Ok(RestoreLook {
            gained: serde_json::from_value(said["gained"].clone()).ok(),
            returning: hand::returning(&list, &said["people"]),
            files_only: Ties::of(&said).text(),
            ..look
        })
    }

    /// Which of the files the lists left out aren't on the site any more. `None`: too many to ask for
    /// each, or the site didn't say. The restore itself finds out.
    async fn left_and_gone(self: &Arc<Self>, site: i64, list: &List) -> Option<Vec<usize>> {
        if list.left.len() > ASKED_FOR {
            return None;
        }
        let (_open, stop) = watch::channel(false);
        let mut ask = Asking::new(self.clone(), super::run::NOBODY, site, stop);
        ask.quick = true;
        let (mut gone, mut at) = (vec![], 0);
        while at < list.left.len() {
            let left = &list.left[at..];
            // Nothing of any of them: only whether it is there.
            let items = left.iter().take(500);
            let items =
                items.map(|f| json!({ "root": f.root, "path": f.path, "offset": 0, "length": 0 }));
            let args = json!({ "items": items.collect::<Vec<_>>() });
            let (said, _) = ask.call("backup-read-files", |_| args.clone()).await.ok()?;
            let mut n = 0;
            for (part, f) in rows(&said["parts"]).zip(left) {
                if (part["root"].as_str(), part["path"].as_str())
                    != (Some(&*f.root), Some(&*f.path))
                {
                    return None;
                }
                if part["error"] == "missing" {
                    gone.push(at + n);
                }
                n += 1;
            }
            if n == 0 {
                return None;
            }
            at += n;
        }
        Some(gone)
    }

    /// Kept, so that their names can be read. What was counted before doesn't matter any more.
    fn note_gone(&self, backup: i64, gone: &[usize]) -> Result<(), SiteError> {
        let gone = serde_json::to_string(gone).expect("numbers");
        self.db(|c| {
            c.execute(
                "INSERT OR REPLACE INTO backup_gone (backup_id, files) SELECT id, ?2 FROM backups WHERE id = ?1",
                params![backup, gone],
            )
        })?;
        Ok(())
    }

    /// Restore a backup. `name`: what the person typed, which has to be the site's name. Answers as soon as it is under way.
    pub fn start_restore(
        self: &Arc<Self>,
        backup: i64,
        what: What,
        config: bool,
        name: &str,
    ) -> Result<i64, SiteError> {
        let (b, site) = self.may_restore(backup)?;
        let site = site.ok_or_else(|| plain("Its site was removed. Add the site again first."))?;
        if site.mode != Mode::ClassicMonks {
            return Err(plain(NEEDS_PLUGIN));
        }
        if site.sign_in_again {
            return Err(SiteError::SignInAgain);
        }
        if name.trim() != site.name.trim() {
            return Err(plain("That isn't the name of the site."));
        }
        self.restorable(&b)?;
        self.begin_restore(&b, &site, what, config)
    }

    pub(super) fn begin_restore(
        self: &Arc<Self>,
        b: &Backup,
        site: &Site,
        what: What,
        config: bool,
    ) -> Result<i64, SiteError> {
        let mut busy = self.backups.busy.lock().unwrap();
        // Another one may have begun while the list of this backup was read.
        if self.restore_open(site.id) {
            return Err(plain(IN_THE_WAY));
        }
        self.nothing_else(&busy, site.id)?;
        let now = self.now();
        let id = self.db(|c| {
            c.execute(
                "INSERT INTO restores (backup_id, backup_at, site_id, what, config, work, started_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![b.id, b.started_at, site.id, what.as_str(), config && what != What::Database, store::random_name(), now],
            )?;
            Ok(c.last_insert_rowid())
        })?;
        self.run_restore(&mut busy, id, site.id, b.folder.clone());
        Ok(id)
    }

    fn nothing_else(&self, busy: &HashMap<i64, Busy>, site: i64) -> Result<(), SiteError> {
        if busy.contains_key(&moved::MOVE) {
            return Err(plain(super::MOVES));
        }
        if busy.values().any(|b| b.site_id == Some(site)) {
            return Err(plain(
                "A backup of this site is running. Stop it first, or wait until it is done.",
            ));
        }
        Ok(())
    }

    fn run_restore(
        self: &Arc<Self>,
        busy: &mut HashMap<i64, Busy>,
        id: i64,
        site: i64,
        folder: String,
    ) {
        let (stop, stopped) = watch::channel(false);
        let entry = new_busy(busy_id(id), Some(site), "waiting", folder, stop);
        busy.insert(busy_id(id), entry);
        self.backups_changed();
        let core = self.clone();
        self.on_its_own_thread(busy_id(id), async move {
            if let Ok(row) = core.restore_row(id) {
                Run::new(core, row, stopped).go().await;
            }
        });
    }

    /// One that isn't running, to press a button of. `step`: what it does from now on.
    fn press(self: &Arc<Self>, r: &Restore, step: Option<&str>) -> Result<(), SiteError> {
        let mut busy = self.backups.busy.lock().unwrap();
        if !busy.contains_key(&busy_id(r.id)) {
            self.nothing_else(&busy, r.site_id)?;
            self.db(|c| {
                c.execute(
                    "UPDATE restores SET state = 'running', message = '', step = coalesce(?2, step) WHERE id = ?1 AND ended_at IS NULL",
                    params![r.id, step],
                )
            })?;
            let folder = r.backup_id.and_then(|b| self.backup_row(b).ok());
            let folder = folder.map(|b| b.folder).unwrap_or_default();
            self.run_restore(&mut busy, r.id, r.site_id, folder);
            // Whoever began to look before this ends now, and whoever begins after it sees that this runs.
            self.end_look(busy_id(r.id));
        }
        Ok(())
    }

    /// One a button was pressed for. `None`: it has ended or runs already, as after pressing twice.
    fn pressed(&self, id: i64) -> Result<Option<Restore>, SiteError> {
        let r = self.restore_row(id)?;
        let runs = self.backups.busy.lock().unwrap().contains_key(&busy_id(id));
        Ok((r.ended_at.is_none() && !runs).then_some(r))
    }

    /// Go on where it stopped, whichever way it was going.
    pub fn continue_restore(self: &Arc<Self>, id: i64) -> Result<(), SiteError> {
        match self.pressed(id)? {
            // Of one that is done only the check can go on.
            Some(r) if r.state != "ready" || !r.well => self.press(&r, None),
            _ => Ok(()),
        }
    }

    /// Put everything back as it was before the switch.
    pub fn undo_restore(self: &Arc<Self>, id: i64) -> Result<(), SiteError> {
        // While it looks at the restored site a person who sees that it is broken needn't wait.
        if let Some(b) = self.backups.busy.lock().unwrap().get(&busy_id(id))
            && b.doing == "check"
        {
            b.undo.send_replace(true);
            return Ok(());
        }
        match self.pressed(id)? {
            Some(r) if r.before_switch() || r.step == "keep" => Err(plain(
                "There is nothing to put back at this point of the restore.",
            )),
            Some(r) if r.step == "discard" => self.press(&r, None),
            Some(r) => self.press(&r, Some("undo")),
            None => Ok(()),
        }
    }

    /// The person had a look and keeps it: what was there before is deleted.
    pub fn keep_restore(self: &Arc<Self>, id: i64) -> Result<(), SiteError> {
        match self.pressed(id)? {
            Some(r) if matches!(r.step.as_str(), "check" | "keep") => self.press(&r, Some("keep")),
            Some(_) => Err(plain("This restore isn't done yet.")),
            None => Ok(()),
        }
    }

    /// Throw away what was sent. The site was never touched.
    pub fn discard_restore(self: &Arc<Self>, id: i64) -> Result<(), SiteError> {
        match self.pressed(id)? {
            Some(r) if r.before_switch() || r.step == "discard" => self.press(&r, Some("discard")),
            Some(_) => Err(plain(
                "The site is switched already. Undo the restore instead.",
            )),
            None => Ok(()),
        }
    }

    /// Stop one before the switch. Once that began it goes on to its end.
    pub fn stop_restore(&self, id: i64) -> Result<(), SiteError> {
        if self.restore_row(id)?.before_switch() {
            self.stop_backup(busy_id(id));
        }
        Ok(())
    }

    /// A run that only looks, for one that waits to be kept or undone. It ends when a button is pressed.
    fn looking(self: &Arc<Self>, id: i64) -> Result<Run, SiteError> {
        let stop = self.begin_look(busy_id(id));
        let r = self.pressed(id)?.filter(|r| r.step == "check");
        let r = r.ok_or_else(|| plain("This restore is at another step now."))?;
        let mut run = Run::new(self.clone(), r, stop);
        run.ask.quick = true;
        Ok(run)
    }

    /// What the site got since the switch, which Undo loses. One request, so a person sees it soon.
    pub async fn look_at_undo(self: &Arc<Self>, id: i64) -> Result<UndoLook, SiteError> {
        let mut run = self.looking(id)?;
        let said = run
            .sure(json!({ "do": "state" }))
            .await
            .map_err(End::told)?;
        Ok(UndoLook {
            gained: serde_json::from_value(said["gained"].clone()).ok(),
            since: said["since"].as_i64().unwrap_or(0),
        })
    }

    /// What changed since the switch that Undo leaves as it is. Lists every file of the site, which can take minutes.
    pub async fn look_at_undo_files(
        self: &Arc<Self>,
        id: i64,
        since: i64,
    ) -> Result<Vec<String>, SiteError> {
        let mut run = self.looking(id)?;
        run.changed(since).await.map_err(End::told)
    }

    /// The person doesn't want to know any more. What the site is at it finishes.
    pub fn stop_undo_look(&self, id: i64) {
        self.end_look(busy_id(id));
    }

    /// At start: what ran when the app was closed waits for a person.
    pub(crate) fn restores_at_start(&self) {
        let _ = self.db(|c| {
            c.execute(
                "UPDATE restores SET state = CASE WHEN waits <> '' THEN 'waiting' WHEN step = 'check' THEN 'ready' ELSE 'stopped' END,
                        message = iif(step = 'check' OR waits <> '', message, ?1)
                 WHERE state = 'running'",
                [CLOSED],
            )
        });
    }

    /// Restores nobody undid in their day are kept, if the site was well after them. Whether they are, the site says.
    pub(crate) fn end_old_restores(self: &Arc<Self>) {
        let now = self.now();
        let sql = "r.state = 'ready' AND r.well AND r.expires_at <= ?1";
        let Ok(old) = self.db(|c| select(c, sql, [now + BEFORE_END])) else {
            return;
        };
        for r in old {
            let _ = self.keep_restore(r.id);
        }
        self.end_old_by_hand();
    }

    fn restore_ended(&self, r: &Restore, state: &str, message: &str) -> Result<(), SiteError> {
        let now = self.now();
        self.db(|c| {
            self.delete_named(c, &secret_name(r.id))?;
            c.execute(
                "UPDATE restores SET state = ?2, message = ?3, ended_at = ?4, address = '', waits = '' WHERE id = ?1",
                params![r.id, state, message, now],
            )
        })?;
        self.forget_hand(r);
        let (what, outcome) = match state {
            "kept" => ("Kept a restore", Outcome::Done),
            "undone" => ("Undid a restore", Outcome::Done),
            "discarded" => ("Discarded a restore", Outcome::Done),
            _ => ("Restored a backup", Outcome::Failed),
        };
        let mut said = message.to_owned();
        if r.not_cleared() && matches!(state, "kept" | "undone") {
            said = format!("{message} {NOT_CLEARED}").trim_start().into();
        }
        self.record(Actor::Human, Some(r.site_id), what, outcome, &said);
        self.backups_changed();
        Ok(())
    }
}

/// A user as both the backup and the site name one. The number alone may be somebody else's by now.
fn person(p: &Value) -> (i64, &str) {
    (
        p["id"].as_i64().unwrap_or(0),
        p["login"].as_str().unwrap_or_default(),
    )
}

/// What a file of the site belongs to, in a person's words.
fn owner(root: &str, path: &str) -> String {
    let full = match root {
        "wordpress" | "config" => path.to_owned(),
        "content" => format!("wp-content/{path}"),
        r => format!("wp-content/{r}/{path}"),
    };
    let parts: Vec<&str> = full.split('/').collect();
    match parts[..] {
        ["wp-content", "plugins", name, ..] => format!("the plugin {name}"),
        ["wp-content", "themes", name, _, ..] => format!("the theme {name}"),
        ["wp-admin" | "wp-includes", ..] => "WordPress itself".into(),
        ["wp-content", "uploads", ..] => "files in uploads".into(),
        _ => full,
    }
}

// --- The plan

/// One line of what the switch does to the files.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Line {
    /// file, dir, swap (a folder in place of all that is there) or gone
    kind: &'static str,
    root: String,
    path: String,
    mode: u32,
    /// Its place in the backup's list.
    file: usize,
}

/// Whether one of the folders is this path or above it.
fn inside(path: &[u8], folders: &HashSet<Vec<u8>>) -> bool {
    let mut p = path;
    while !p.is_empty() {
        if folders.contains(p) {
            return true;
        }
        p = parent(p);
    }
    false
}

/// All folders above these.
fn above<'a>(paths: impl Iterator<Item = &'a Vec<u8>>) -> HashSet<&'a [u8]> {
    let mut out = HashSet::new();
    for path in paths {
        let mut p = parent(path);
        while !p.is_empty() && out.insert(p) {
            p = parent(p);
        }
    }
    out
}

/// The last part of a path.
fn name(path: &[u8]) -> &[u8] {
    path.rsplit(|b| *b == b'/').next().unwrap_or(path)
}

/// What a backup leaves out and a restore leaves where it is, also when the folder around it isn't in the backup.
const STAYS: [&str; 4] = ["other_site", "other_backups", "kept_versions", "restore"];
/// Never part of a restore: the site's maintenance page is.
const NEVER: &str = ".maintenance";
const CONFIG: &str = "wp-config.php";

/// What SQLite Object Cache keeps in wp-content, in a backup from before the plugin left it out. It belongs to another database.
fn is_cache(list: &List, root: &str, path: &str) -> bool {
    let content = list.layout["folders"]["content"].as_str();
    let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
    let there = match root {
        "content" => dir.is_empty(),
        _ => dir == content.unwrap_or("wp-content"),
    };
    let rest = name.strip_prefix(".ht.object-cache").unwrap_or_default();
    // Exactly the names the plugin leaves out: ".ht.object-cache.sqlite", with a word of the site before ".sqlite" or not.
    let word = ["", "-wal", "-wal2", "-shm", "-journal"]
        .iter()
        .find_map(|end| rest.strip_suffix(end)?.strip_suffix(".sqlite"));
    let plain = |w: &str| {
        w.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
    };
    there
        && word.is_some_and(|w| {
            w.is_empty()
                || w.strip_prefix('.')
                    .is_some_and(|w| !w.is_empty() && plain(w))
        })
}

/// What becomes of the site's wp-config.php.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Config {
    Stays,
    /// Like any other file.
    Asked,
    /// The backup's comes in whatever is there, and one in another of the site's folders goes.
    Decided,
}

/// What the backup's own lists left out of it. A restore doesn't bring that back, so it never takes it from the site either.
struct Keeps<'a> {
    rules: Rules,
    left: HashSet<(&'a str, Vec<u8>)>,
}

impl<'a> Keeps<'a> {
    /// `layout`: where the site's folders are today. Null: it can't be asked.
    fn of(list: &'a List, layout: &Value) -> Self {
        let left = list.left.iter().map(|f| (f.root.as_str(), raw(&f.path)));
        Self {
            rules: Rules::of(&list.leave_out, &[&list.layout, layout], &list.roots),
            left: left.collect(),
        }
    }

    fn is_empty(&self) -> bool {
        self.rules.is_empty() && self.left.is_empty()
    }

    fn keeps(&self, root: &str, path: &[u8]) -> bool {
        self.rules.why(root, path).is_some()
            || (!self.left.is_empty() && self.left.contains(&(root, path.to_vec())))
    }

    /// Whether a folder nobody can look into may have something of it.
    fn could(&self, root: &str, path: &[u8]) -> bool {
        let inside = |l: &[u8]| l.starts_with(path) && l.get(path.len()) == Some(&b'/');
        self.rules.could(root, path) || self.left.iter().any(|(r, l)| *r == root && inside(l))
    }
}

/// What a restore does to the files of a site.
#[derive(Default)]
struct Plan {
    lines: Vec<Line>,
    /// Files that look the same and have to be compared.
    look: Vec<Line>,
    /// Of `lines`: what may be there only to refuse everybody (see `shut`), in a folder that isn't in the backup and stays
    /// because of what the lists left out. With its size.
    guards: Vec<(Line, u64)>,
    /// Folders that lose what may keep visitors out because the backup, which has the folder, doesn't have it, although
    /// something came since that the lists leave out. Root and path.
    open: Vec<(String, Vec<u8>)>,
    /// Why it can't be done without taking away what the lists left out.
    clash: Option<String>,
}

/// What has to change so that the site's files are those of the backup. What goes comes first, a folder before what is in it.
fn plan(list: &List, now: &Listing, config: Config, keeps: &Keeps) -> Plan {
    let (mut out, mut look, mut guards, mut open, mut clash) =
        (vec![], vec![], vec![], vec![], None);
    for root in rows(&list.roots).filter_map(|r| r["id"].as_str()) {
        let line = |kind, path: &str, mode, file| Line {
            kind,
            root: root.into(),
            path: path.into(),
            mode,
            file,
        };
        let had = list
            .files
            .iter()
            .enumerate()
            .filter(|(_, f)| f.root == root);
        let want: HashMap<&str, (usize, &FileEntry)> =
            had.map(|(i, f)| (f.path.as_str(), (i, f))).collect();
        let mut want_folders: Vec<_> = list.folders.iter().filter(|f| f.root == root).collect();
        // By their bytes: a folder comes before what is in it, whatever way the two are written.
        want_folders.sort_by_cached_key(|f| raw(&f.path));
        let wanted: HashSet<&str> = want_folders.iter().map(|f| f.path.as_str()).collect();
        let there: HashMap<&str, &FileEntry> = now
            .files
            .iter()
            .filter(|f| f.root == root)
            .map(|f| (f.path.as_str(), f))
            .collect();
        let folders: HashSet<&str> = now
            .folders
            .iter()
            .filter(|f| f.root == root)
            .map(|f| f.path.as_str())
            .collect();
        let odd: Vec<_> = now
            .problems
            .iter()
            .filter(|p| p.root.as_deref() == Some(root))
            .collect();
        let one = |p: &store::Missing| p.why == "link" || p.why == "not_a_file";
        // A file, and not a folder nobody can look into.
        let file = |p: &store::Missing| match p.why.as_str() {
            "log" => true,
            "unreadable" => !folders.contains(p.path.as_str()),
            "cache" => p.path.contains(".ht.object-cache"),
            _ => one(p),
        };
        // Files and links that stay, and folders of which not everything may go.
        let mut kept: HashSet<Vec<u8>> = HashSet::new();
        let mut closed: HashSet<Vec<u8>> = HashSet::new();
        for path in there.keys().filter(|p| !want.contains_key(*p)) {
            let path = raw(path);
            if keeps.keeps(root, &path) {
                kept.insert(path);
            }
        }
        for p in &odd {
            let path = raw(&p.path);
            let in_backup = want.contains_key(p.path.as_str()) || wanted.contains(p.path.as_str());
            if file(p) {
                if !in_backup && keeps.keeps(root, &path) {
                    kept.insert(path);
                }
            } else if STAYS.contains(&p.why.as_str()) || keeps.could(root, &path) {
                closed.insert(path);
            }
        }
        let left_out = |p: &&&str| keeps.rules.folder(root, &raw(p)).is_some();
        closed.extend(folders.iter().filter(left_out).map(|p| raw(p)));
        let above = above(kept.iter().chain(&closed));
        let for_lists = self::above(
            kept.iter()
                .chain(closed.iter().filter(|p| keeps.could(root, p))),
        );
        let new = |p: &&Vec<u8>| !keeps.left.contains(&(root, (*p).clone()));
        let came = self::above(kept.iter().filter(new));
        // Also one that the backup only has files in.
        let ours: Vec<Vec<u8>> = (want_folders.iter().map(|f| raw(&f.path)))
            .chain(want.keys().map(|p| parent(&raw(p)).to_vec()))
            .collect();
        let ours: HashSet<&[u8]> = (ours.iter().map(Vec::as_slice))
            .chain(self::above(ours.iter()))
            .collect();
        let known: HashSet<&str> = list
            .missing
            .iter()
            .filter(|m| m.root.as_deref() == Some(root))
            .map(|m| m.path.as_str())
            .collect();
        // It is in the backup, but by now the site would leave it out: everything in it is replaced.
        let whole: HashSet<Vec<u8>> = odd
            .iter()
            .filter(|p| wanted.contains(p.path.as_str()) && p.path.starts_with("wp-content/"))
            .map(|p| raw(&p.path))
            .collect();

        if clash.is_none() {
            clash = in_the_way(
                root,
                &want,
                &want_folders,
                &folders,
                &odd,
                &kept,
                &closed,
                keeps,
            );
        }

        // A folder goes at once, unless something in it stays.
        let mut extra: Vec<(&str, Vec<u8>)> = folders
            .iter()
            .filter(|p| !wanted.contains(*p))
            .map(|p| (*p, raw(p)))
            .filter(|(_, p)| !above.contains(p.as_slice()) && !closed.contains(p))
            .collect();
        extra.sort_by(|a, b| a.1.cmp(&b.1));
        let gone: HashSet<Vec<u8>> = extra.iter().map(|(_, p)| p.clone()).collect();
        for (path, p) in &extra {
            if !inside(parent(p), &gone) {
                out.push(line("gone", path, 0, 0));
            }
        }
        let odd_names = odd
            .iter()
            .filter(|p| one(p))
            .map(|p| p.path.as_str())
            .filter(|p| !known.contains(p) && !wanted.contains(p));
        let mut names: Vec<&str> = there.keys().copied().chain(odd_names).collect();
        names.sort_unstable();
        for p in names {
            let stays = p == NEVER || (p == CONFIG && config != Config::Decided);
            let at = raw(p);
            if !want.contains_key(p) && !stays && !inside(&at, &gone) && !kept.contains(&at) {
                out.push(line("gone", p, 0, 0));
                let folder = parent(&at);
                // A link has no size, and is none of them.
                let size = there.get(p).map_or(0, |f| f.size);
                if for_lists.contains(folder)
                    && !ours.contains(folder)
                    && shut::known(name(&at), size).is_some()
                {
                    guards.push((line("gone", p, 0, 0), size));
                }
                if came.contains(folder) && ours.contains(folder) && shut::keeps_out(name(&at)) {
                    open.push((root.into(), folder.to_vec()));
                }
            }
        }
        for f in &want_folders {
            if !folders.contains(f.path.as_str()) {
                let kind = if whole.contains(&raw(&f.path)) {
                    "swap"
                } else {
                    "dir"
                };
                out.push(line(kind, &f.path, f.mode, 0));
            }
        }
        for (i, f) in list
            .files
            .iter()
            .enumerate()
            .filter(|(_, f)| f.root == root)
        {
            if f.path == NEVER
                || (f.path == CONFIG && config == Config::Stays)
                || is_cache(list, root, &f.path)
            {
                continue;
            }
            let same = there
                .get(f.path.as_str())
                .is_some_and(|t| (t.size, t.mode) == (f.size, f.mode));
            let l = line("file", &f.path, f.mode, i);
            let decided = f.path == CONFIG && config == Config::Decided;
            if same && !decided && !inside(&raw(&f.path), &whole) {
                look.push(l);
            } else {
                out.push(l);
            }
        }
    }
    Plan {
        lines: out,
        look,
        guards,
        open,
        clash,
    }
}

/// WordPress' own folders. Nobody keeps anything there, and whoever breaks in likes to hide one.
fn is_wordpress(root: &str, path: &[u8]) -> bool {
    root == "wordpress"
        && [&b"wp-admin/"[..], b"wp-includes/"]
            .iter()
            .any(|p| path.starts_with(p))
}

/// Whether the backup has something where the site has what the lists left out, in one sentence for the person.
#[allow(clippy::too_many_arguments)]
fn in_the_way(
    root: &str,
    want: &HashMap<&str, (usize, &FileEntry)>,
    want_folders: &[&store::FolderEntry],
    folders: &HashSet<&str>,
    odd: &[&store::Missing],
    kept: &HashSet<Vec<u8>>,
    closed: &HashSet<Vec<u8>>,
    keeps: &Keeps,
) -> Option<String> {
    let say = |path: &[u8]| shown(root, path);
    let files: HashSet<Vec<u8>> = want.keys().map(|p| raw(p)).collect();
    // A folder where the backup has a file.
    let inside = |path: &Vec<u8>| {
        let mut p = path.as_slice();
        while !p.is_empty() {
            if files.contains(p) {
                return Some(p.to_vec());
            }
            p = parent(p);
        }
        None
    };
    let mut all: Vec<_> = kept.iter().chain(closed).collect();
    all.sort();
    if let Some((file, path)) = all.iter().find_map(|p| Some((inside(p)?, *p))) {
        return Some(format!(
            "{} is a file in the backup and a folder on the site now, and something in it isn't in the backup and has to stay: {}. Move or rename that folder on the server, then restore again.",
            say(&file),
            say(path)
        ));
    }
    // A file or a link where the backup has a folder.
    let mut need: HashSet<Vec<u8>> = HashSet::new();
    for path in want_folders.iter().map(|f| raw(&f.path)) {
        need.insert(path);
    }
    for path in &files {
        let mut p = parent(path);
        while !p.is_empty() && need.insert(p.to_vec()) {
            p = parent(p);
        }
    }
    if let Some(path) = all
        .iter()
        .find(|p| kept.contains(**p) && need.contains(**p))
    {
        return Some(format!(
            "{} is a folder in the backup and a file on the site now, and your lists leave such files out of backups. Move or rename that file on the server, then restore again.",
            say(path)
        ));
    }
    // It would be replaced, and the site doesn't say what is in it.
    let hidden = odd.iter().find(|p| {
        let path = raw(&p.path);
        need.contains(&path)
            && !folders.contains(p.path.as_str())
            && keeps.could(root, &path)
            && (p.why == "link" || p.why == "not_a_file" || !is_wordpress(root, &path))
    })?;
    let path = say(&raw(&hidden.path));
    Some(match hidden.why.as_str() {
        "link" | "not_a_file" => format!(
            "{path} is a folder in the backup and a link on the site now. There may be files behind it that your lists left out of the backup. Move or rename the link on the server, then restore again."
        ),
        _ => format!(
            "The site doesn't say any more what is in the folder {path}, which the backup has. There may be files in it that your lists left out of the backup. Move or rename it on the server, then restore again."
        ),
    })
}

/// A folder of the backup that the site has as a link to elsewhere now, or only elsewhere: the plugins or all of wp-content.
/// The backup's would take its place, without what the lists left out. In one sentence for the person.
fn moved_away(list: &List, start: &Start, now: &Listing) -> Option<String> {
    let had: Vec<_> = (rows(&list.roots).filter_map(|r| r["id"].as_str())).collect();
    let new = start
        .roots
        .iter()
        .filter(|r| *r != "config" && !had.contains(&r.as_str()));
    let has = |all: &[store::FolderEntry], (root, path): &(String, Vec<u8>)| {
        all.iter().any(|f| f.root == *root && raw(&f.path) == *path)
    };
    let at = new.map(|r| super::leave::place(&list.layout, &had, r));
    let (root, path) = at
        .into_iter()
        .find(|at| has(&list.folders, at) && !has(&now.folders, at))?;
    Some(format!(
        "{} is in another place on the server now than in the backup. A restore would put it back where it was, without the files that your lists left out of the backup. Move that folder back into the WordPress folder, in place of any link to it, then restore again.",
        shown(&root, &path)
    ))
}

/// A path as a person knows it.
fn shown(root: &str, path: &[u8]) -> String {
    let path = super::leave::seen(root, path);
    super::notes::readable(&String::from_utf8_lossy(&path))
}

/// Change a plan of which everything is sent already, so that what goes is what goes by a newer one. Its lines keep their
/// numbers, because what was sent has them. `Some`: it can't be, and why.
fn spare(plan: &mut Vec<Line>, new: &[Line], now: &Listing) -> Option<String> {
    let mut gone: HashMap<&str, HashSet<Vec<u8>>> = HashMap::new();
    for l in new.iter().filter(|l| l.kind == "gone") {
        gone.entry(&l.root).or_default().insert(raw(&l.path));
    }
    let files: HashSet<_> = (now.files.iter().map(|f| (f.root.as_str(), &*f.path)))
        .chain((now.problems.iter()).filter_map(|p| Some((p.root.as_deref()?, &*p.path))))
        .collect();
    let modes: HashMap<_, _> = (now
        .folders
        .iter()
        .map(|f| ((f.root.as_str(), &*f.path), f.mode)))
    .collect();
    let mut stays: HashMap<String, HashSet<Vec<u8>>> = HashMap::new();
    for l in plan.iter_mut().filter(|l| l.kind == "gone") {
        let path = raw(&l.path);
        let goes = gone.get(l.root.as_str());
        if goes.is_some_and(|g| inside(&path, g)) {
            continue;
        }
        let at = (l.root.as_str(), l.path.as_str());
        if let Some(mode) = modes.get(&at) {
            // A folder where one is: nothing happens to it.
            (l.kind, l.mode) = ("dir", *mode);
            stays.entry(l.root.clone()).or_default().insert(path);
        } else if files.contains(&at) {
            return Some(format!(
                "{} changed on the site while the restore was sent, and it has to stay now. Restore again.",
                shown(&l.root, &path)
            ));
        }
    }
    let more = new.iter().filter(|l| l.kind == "gone");
    let more = more.filter(|l| (stays.get(&l.root)).is_some_and(|s| inside(&raw(&l.path), s)));
    plan.extend(more.cloned());
    None
}

/// The parts of a file as the backup has them: where, how long, and the hash.
fn parts(f: &FileEntry) -> Vec<(u64, u64, String)> {
    let mut at = 0;
    let mut out: Vec<_> = f
        .pieces
        .iter()
        .map(|p| {
            let was = at;
            at += u64::from(p.size);
            (was, u64::from(p.size), hex(&p.hash))
        })
        .collect();
    if out.is_empty() {
        out.push((0, 0, hex(&Sha256::digest(b""))));
    }
    out
}

/// The rows of a table, cut at line feeds into segments that are always the same.
struct Segments<'a> {
    store: &'a mut SiteStore,
    list: &'a List,
    table: usize,
    piece: usize,
    rest: Vec<u8>,
}

impl Segments<'_> {
    fn next(&mut self) -> Result<Option<Vec<u8>>, store::StoreError> {
        let pieces = &self.list.tables[self.table].pieces;
        let mut seen = 0;
        loop {
            if self.rest.len() >= SEGMENT {
                let whole = self.rest[..SEGMENT].iter().rposition(|b| *b == b'\n');
                // One row can be longer than that.
                let cut = whole.or_else(|| {
                    let from = seen.max(SEGMENT);
                    let found = self.rest[from..].iter().position(|b| *b == b'\n');
                    found.map(|i| from + i)
                });
                if let Some(cut) = cut {
                    let rest = self.rest.split_off(cut + 1);
                    return Ok(Some(std::mem::replace(&mut self.rest, rest)));
                }
                seen = self.rest.len();
            }
            let Some(p) = pieces.get(self.piece) else {
                let last = std::mem::take(&mut self.rest);
                return Ok((!last.is_empty()).then_some(last));
            };
            let more = self.store.piece(&self.list.packs, Kind::Rows, p)?;
            self.rest.extend_from_slice(&more);
            self.piece += 1;
        }
    }
}

// --- The door

impl End {
    /// To a person who waits for a look.
    fn told(self) -> SiteError {
        plain(match self {
            End::Failed(m) | End::Refused(m) | End::Wait(_, m) => m,
            End::Damaged => DAMAGED.into(),
            End::Stopped | End::Killed => "Stopped.".into(),
        })
    }
}

impl From<store::StoreError> for End {
    fn from(e: store::StoreError) -> Self {
        match e {
            store::StoreError::Damaged => End::Damaged,
            e => End::Failed(e.to_string()),
        }
    }
}

/// What the restore file says instead of doing it.
#[derive(Debug)]
struct No {
    error: String,
    at: String,
}

impl No {
    fn of(said: &Value) -> Option<Self> {
        Some(No {
            error: said["error"].as_str()?.into(),
            at: said["at"].as_str().unwrap_or_default().into(),
        })
    }

    fn text(&self) -> String {
        let at = &self.at;
        let table = |what: &str| {
            format!(
                "The site's database doesn't know the {what} of the table {at}. It may be another version than when the backup was made."
            )
        };
        match self.error.as_str() {
            "not_writable" if at.is_empty() => "The site can't write to its own folders.".into(),
            "not_writable" => format!("The site can't write to {at}."),
            "disk_full" => "The site's disk is full.".into(),
            "other_disk" => format!(
                "{at} is on another disk of the server than the rest of the site, so it can't be switched at once."
            ),
            "other_config" => "The wp-config.php in the backup names another database than the site uses now. Restore without it.".into(),
            "updating" => "WordPress or a plugin is being updated on the site right now. Continue when that is done.".into(),
            "unknown_collation" => table("collation"),
            "unknown_charset" => table("character set"),
            "unknown_engine" => table("engine"),
            "row_format" => table("row format"),
            "row_count" => format!("Not all rows of the table {at} arrived."),
            "row_too_large" => format!(
                "A row of the table {at} is larger than the site's database takes. The hosting can raise max_allowed_packet."
            ),
            "in_use" => format!("The site's database is busy{}.", if at.is_empty() { String::new() } else { format!(" with the table {at}") }),
            "unknown_session" => "The plugin on the site is another version than the one that made this backup. Update WP Sites HQ on the site.".into(),
            "no_database" => "The site's database can't be reached with the login in wp-config.php.".into(),
            "tied" => format!("{at} depends on the site's tables, and a restore of the database would break it. Only the files can be restored."),
            "names_missing" => format!(
                "{at} in the backup has PHP run a file that isn't there, so no page of the site would open again. Restore only the database, or put that file on the site first."
            ),
            "cant_rename" => "The site's database user may not rename tables, which a restore needs.".into(),
            "gone" => "What was sent to the site isn't there any more.".into(),
            "busy" => "The site is still at the last step. Try again in a few minutes.".into(),
            "not_allowed" => format!("The site refused {at} of the backup."),
            "missing_part" if at == CONFIG => "There is no wp-config.php that fits: the site has none for this database, and the backup has none either.".into(),
            "config_unreadable" => "The wp-config.php of the backup doesn't fit the backup: it names other tables, or its login can't be changed. Restore the site by hand, as the guide says.".into(),
            "other_database" => "Something of this restore is in another database already, and it doesn't open now. Discard this restore and begin again.".into(),
            e if at.is_empty() => format!("The site couldn't go on with the restore ({e})."),
            e => format!("The site couldn't go on with the restore at {at} ({e})."),
        }
    }

    /// Trying again won't change it.
    fn for_good(&self) -> bool {
        !matches!(
            self.error.as_str(),
            "updating"
                | "in_use"
                | "gone"
                | "busy"
                | "broken_piece"
                | "bad_position"
                | "missing_part"
                | "other_database"
                | "database"
                | "internal"
        )
    }

    fn end<T>(self) -> Go<T> {
        let text = self.text();
        Err(if self.for_good() {
            End::Refused(text)
        } else {
            End::Failed(text)
        })
    }
}

/// Something to send: a part of a file on the site that is named by its number or its use.
struct Part {
    id: Value,
    at: u64,
    size: u64,
    data: Vec<u8>,
}

fn packed(data: &[u8], zip: bool) -> Value {
    let mut out = json!({ "sha256": hex(&Sha256::digest(data)), "gz": false });
    if zip {
        let mut gz = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast());
        if gz.write_all(data).is_ok()
            && let Ok(small) = gz.finish()
            && small.len() < data.len()
        {
            out["gz"] = true.into();
            out["data"] = B64.encode(small).into();
            return out;
        }
    }
    out["data"] = B64.encode(data).into();
    out
}

fn with(mut a: Value, b: Value) -> Value {
    if let (Some(a), Value::Object(b)) = (a.as_object_mut(), b) {
        a.extend(b);
    }
    a
}

struct Run {
    ask: Asking,
    row: Restore,
    /// How much goes in one request, and the most the site takes.
    size: usize,
    most: usize,
    zip: bool,
    /// The door is new and hasn't answered yet.
    fresh: bool,
    /// The site still had what an earlier run sent.
    ready: bool,
    busy_for: u32,
    /// An answer got lost, so the last step may have been done.
    lost: bool,
    done: u64,
    /// Keeps a run that can't be stopped any more from stopping.
    stay: watch::Sender<bool>,
    /// Folders outside the WordPress folder that a restore by hand writes to.
    outside: Vec<String>,
    /// The file on the site couldn't delete itself.
    file_left: bool,
    /// Everything is in its place and only the object cache is left: so often the site gave no answer since.
    turned: Option<u32>,
}

impl Run {
    fn new(core: Arc<Core>, row: Restore, stop: watch::Receiver<bool>) -> Self {
        Self {
            ask: Asking::new(core, busy_id(row.id), row.site_id, stop),
            row,
            size: FIRST,
            most: FIRST,
            zip: false,
            fresh: false,
            ready: false,
            busy_for: 0,
            lost: false,
            done: 0,
            stay: watch::channel(false).0,
            outside: vec![],
            file_left: false,
            turned: None,
        }
    }

    fn core(&self) -> &Arc<Core> {
        self.ask.core()
    }

    async fn go(mut self) {
        let end = self.work().await;
        let core = self.core().clone();
        let unanswered = self.ask.failing();
        let r = &self.row;
        let _ = match end {
            Err(End::Killed) => return,
            Ok(()) => return,
            // The site refused to begin, so there is nothing of it there.
            Err(End::Failed(m)) if r.address.is_empty() && !unanswered => {
                core.restore_ended(r, "failed", &format!("{m} {UNTOUCHED}"))
            }
            // Cleaned up already.
            Err(End::Refused(m)) => core.restore_ended(r, "failed", &m),
            Err(End::Wait(what, m)) => self.waits_for(what, &m),
            Err(e) => {
                let m = match e {
                    End::Failed(m) => m,
                    End::Damaged => DAMAGED.into(),
                    _ => String::new(),
                };
                if !m.is_empty() {
                    core.record(
                        Actor::Human,
                        Some(r.site_id),
                        "Restored a backup",
                        Outcome::Failed,
                        &m,
                    );
                }
                self.save("state = 'stopped', message = ?2", &m)
            }
        };
    }

    fn save(&self, set: &str, value: &str) -> Result<(), SiteError> {
        self.core().db(|c| {
            c.execute(
                &format!("UPDATE restores SET {set} WHERE id = ?1 AND ?2 = ?2"),
                params![self.row.id, value],
            )
        })?;
        self.core().backups_changed();
        Ok(())
    }

    /// Written down before anything of it is sent.
    fn step(&mut self, step: &'static str, total: u64) -> Go<()> {
        self.save("step = ?2", step)?;
        self.row.step = step.into();
        self.done = 0;
        self.core().backup_at(self.ask.id(), |b| {
            (b.doing, b.done, b.total) = (step, 0, total);
            b.message.clear();
        });
        self.ask.at("");
        self.ask.could_die()
    }

    fn add(&mut self, n: u64) {
        self.done += n;
        let done = self.done;
        self.core().backup_at(self.ask.id(), |b| {
            (b.done, b.total) = (done, b.total.max(done));
        });
    }

    async fn work(&mut self) -> Go<()> {
        let core = self.core().clone();
        core.backup_at(self.ask.id(), |b| {
            b.message =
                "Something else is changing this site. The restore goes on after it.".into();
        });
        let lock = core.site_lock(self.row.site_id);
        let _site_lock = tokio::select! {
            () = self.ask.stopped() => return Err(End::Stopped),
            l = lock.lock() => l,
        };
        if self.by_hand() && self.begin_by_hand().await? {
            match self.row.step.as_str() {
                // Nothing of it is on the site yet, so it is sent again.
                "switch" => self.step("load", 0)?,
                _ => return self.lost_by_hand().await,
            }
        }
        let again = self.row.step == "switch" && self.not_begun().await?;
        let end = match self.row.step.as_str() {
            "undo" => self.back().await,
            "keep" => self.clean("keep", "kept").await,
            "discard" => {
                let end = if self.row.switched_at.is_some() {
                    "undone"
                } else {
                    "discarded"
                };
                self.clean("discard", end).await
            }
            "switch" if again => self.forward().await,
            "switch" => self.switch().await,
            "check" => self.check().await,
            _ => self.forward().await,
        };
        match end {
            // It can't work here, however often: nothing of it stays.
            Err(End::Refused(m)) if self.row.before_switch() => {
                self.on_its_way();
                self.step("discard", 0)?;
                let left = if self.sweep("discard").await? {
                    ""
                } else {
                    LEFT
                };
                let m = format!("{m} {UNTOUCHED} {left}");
                Err(End::Refused(m.trim_end().into()))
            }
            Err(End::Refused(m)) => failed(m),
            r => r,
        }
    }

    /// From here on Stop does nothing.
    fn on_its_way(&mut self) {
        self.ask.unstoppable(&self.stay);
    }

    /// A look asks for no new file: one that is given up could come after the file an undo works with, and take its place.
    fn may_open(&self) -> Go<()> {
        match self.ask.quick && !self.by_hand() {
            true => failed("The file on the site through which a restore works doesn't answer."),
            false => Ok(()),
        }
    }

    /// Have the connector put the file on the site, or a new one for the same restore.
    async fn open_door(&mut self) -> Go<()> {
        if self.by_hand() {
            // Only a person can.
            return Err(End::Wait("upload", String::new()));
        }
        let core = self.core().clone();
        let mut bytes = Zeroizing::new([0u8; 32]);
        getrandom::fill(&mut bytes[..]).expect("the system has random numbers");
        let secret = Zeroizing::new(hex(&bytes[..]));
        core.save_named(&secret_name(self.row.id), &*secret)?;
        let expires = core.now() + DAY;
        let ask = json!({
            "name": format!("wpshq-restore-{}.php", store::random_name()),
            "secret_sha256": hex(&Sha256::digest(secret.as_bytes())),
            "expires_at": expires,
            "work": self.row.work,
        });
        self.ask.could_die()?;
        let (said, _) = self.ask.call("restore-begin", |_| ask.clone()).await?;
        self.ask.could_die()?;
        let address = said["url"].as_str().unwrap_or_default().to_owned();
        let site = core.site(self.row.site_id)?;
        let parts = |u: &str| {
            let u = reqwest::Url::parse(u).ok()?;
            let safe = u.scheme() == "https" || is_local_host(&u);
            safe.then(|| (u.host_str().map(str::to_owned), u.port_or_known_default()))
        };
        // Where the secret goes is not the site's to choose.
        if parts(&address).is_none() || parts(&address) != parts(&site.url) {
            return Err(End::Refused(
                "The site wants to be restored through another address than its own.".into(),
            ));
        }
        core.db(|c| {
            c.execute(
                "UPDATE restores SET address = ?2, expires_at = ?3 WHERE id = ?1",
                params![self.row.id, address, expires],
            )
        })?;
        self.row.address = address;
        self.row.until = expires - BEFORE_END;
        self.fresh = true;
        self.ready = said["work_ready"] == true;
        Ok(())
    }

    /// Send this to the file, at most once.
    async fn knock(
        &mut self,
        bytes: String,
    ) -> Go<(Result<net::Reply, net::NetError>, std::time::Instant)> {
        self.ask.go()?;
        self.ask.could_die()?;
        let core = self.core().clone();
        let site = core.site(self.row.site_id)?;
        let secret: Option<String> = core.open_named(&secret_name(self.row.id))?;
        let secret = Zeroizing::new(secret.unwrap_or_default());
        let turning = matches!(self.row.step.as_str(), "switch" | "undo");
        let began = std::time::Instant::now();
        let url = self.row.address.clone();
        let (id, at) = (site.id, site.url.clone());
        let task = tokio::spawn(async move {
            let _work = core.working().await;
            let locks = [Grant::Operator, Grant::Agent].map(|g| core.refresh_lock(id, g));
            // A sign-in renewed in the moment its table is switched would be lost.
            let _still = match turning {
                true => Some((locks[0].lock().await, locks[1].lock().await)),
                false => None,
            };
            net::send(&core.limits, &at, Retry::Write, || {
                core.http
                    .post(&url)
                    .header("X-WPSHQ-Restore", secret.as_str())
                    .header(reqwest::header::CONTENT_TYPE, "application/json")
                    .body(bytes.clone())
            })
            .await
        });
        let mut task = task;
        let got = tokio::select! {
            () = self.ask.stopped() => {
                // The site finishes it, and says `busy` to whoever comes meanwhile. Here it gives its place away.
                if self.ask.quick {
                    task.abort();
                }
                return Err(End::Stopped);
            }
            r = &mut task => r.map_err(|_| End::Killed)?,
        };
        self.ask.could_die()?;
        Ok((got, began))
    }

    fn written(&self, body: &Value) -> String {
        // These run code of the site, which could read what comes with them.
        let bare = body["do"] == "settle" || body["do"] == "clear";
        match self.typed() {
            Some(t) if body["typed"].is_null() && !bare => {
                with(body.clone(), json!({ "typed": t })).to_string()
            }
            _ => body.to_string(),
        }
    }

    /// One request to the file. `None`: ask again, perhaps for less.
    async fn try_door(&mut self, body: &Value) -> Go<Option<Result<Value, No>>> {
        self.ask.go()?;
        let core = self.core().clone();
        let site = core.site(self.row.site_id)?;
        let secret: Option<String> = core.open_named(&secret_name(self.row.id))?;
        if secret.map(Zeroizing::new).is_none() || self.row.address.is_empty() {
            self.may_open()?;
            self.open_door().await?;
            return Ok(None);
        }
        let cleaning = matches!(self.row.step.as_str(), "keep" | "discard");
        let (got, began) = self.knock(self.written(body)).await?;
        let why = match got {
            Err(e) => {
                // What is left there goes away by itself, so cleaning up waits for nothing.
                if !cleaning && !self.ask.is_online(&site, began).await? {
                    return Ok(None);
                }
                e.message.to_owned()
            }
            // The rules that came in shut the file. Whether Undo works is looked at next.
            Ok(reply) if self.turned.is_some() && matches!(reply.status, 403 | 404) => {
                return self.opens_itself().await;
            }
            Ok(reply) if reply.status == 404 => {
                if self.by_hand() {
                    return self.file_gone().map(Some);
                }
                if cleaning {
                    // It deletes itself last of all. But whether the old copy is gone too only the site knows.
                    if self.row.step == "keep" {
                        match self.open_door().await {
                            Ok(()) if self.ready => return Ok(None),
                            Ok(()) => {}
                            Err(End::Failed(_) | End::Refused(_)) if self.lost => {}
                            Err(e) => return Err(e),
                        }
                    }
                    return Ok(Some(Ok(json!({ "done": true }))));
                }
                if self.fresh {
                    return Err(End::Refused(BLOCKED.into()));
                }
                self.may_open()?;
                self.open_door().await?;
                return Ok(None);
            }
            Ok(reply) => match reply.json::<Value>() {
                Some(v) if v.is_object() && reply.status == 200 => {
                    self.fresh = false;
                    let Some(no) = No::of(&v) else {
                        self.busy_for = 0;
                        self.ask.answered();
                        return Ok(Some(Ok(v)));
                    };
                    if let Some(end) = self.wants_password(&no) {
                        return Err(end);
                    }
                    match no.error.as_str() {
                        // The request before it, whose answer got lost, is still at work.
                        "busy" if self.busy_for < PATIENCE => {
                            self.busy_for += 1;
                            self.ask.sleep(wait_for(0)).await?;
                            return Ok(None);
                        }
                        "in_use" | "broken_piece" => no.text(),
                        _ => return Ok(Some(Err(no))),
                    }
                }
                _ => net::why_not(&reply),
            },
        };
        self.lost = true;
        if let Some(n) = &mut self.turned {
            *n += 1;
            if *n >= 4 {
                return self.opens_itself().await;
            }
        }
        self.ask.failed(&why)?;
        self.size = (self.size / 2).max(LEAST.min(self.most));
        self.ask.wait().await?;
        Ok(None)
    }

    /// Nobody can be asked to open the site, so it is given the time after which WordPress does.
    async fn opens_itself(&mut self) -> Go<Option<Result<Value, No>>> {
        self.ask.answered();
        self.ask.sleep(OPENS).await?;
        Ok(Some(Ok(json!({ "done": true, "cache": "failed" }))))
    }

    async fn door(&mut self, body: Value) -> Go<Result<Value, No>> {
        loop {
            if let Some(a) = self.try_door(&body).await? {
                return Ok(a);
            }
        }
    }

    async fn sure(&mut self, body: Value) -> Go<Value> {
        match self.door(body).await? {
            Ok(v) => Ok(v),
            Err(no) => no.end(),
        }
    }

    // --- Before the switch

    async fn forward(&mut self) -> Go<()> {
        let core = self.core().clone();
        let b = self.row.backup_id.map(|id| core.backup_row(id));
        let b = b.ok_or_else(|| End::Failed("The backup is gone.".into()))??;
        self.step("look", 0)?;
        let list = core.restorable(&b)?;
        if self.by_hand() {
            self.agreed(&list).await?;
            self.ready = true;
        } else {
            self.open_door().await?;
        }
        let mut from = core.open_store(&b)?;
        let start = self.look(&list).await?;
        let files = self.row.what != "database";

        self.step("compare", 0)?;
        let (mut plan, guarded) = match files || self.config() == Config::Decided {
            true => self.compare(&list, &start).await?,
            false => (vec![], false),
        };
        // The database may need another wp-config.php than the site has.
        plan.retain(|l| files || l.path == CONFIG);
        let tables = match self.row.what.as_str() {
            "files" => vec![],
            _ => tables(&list, &start),
        };
        let had = self.sent_already(&list, &plan).await?;
        self.room(&list, &plan, &had, tables.is_empty()).await?;

        self.send(&list, &mut from, &plan, &had).await?;
        let names = serde_json::to_vec(&tables).expect("plain names");
        self.put_whole("tables", names).await?;
        if !tables.is_empty() {
            self.load(&list, &mut from).await?;
        }
        if files {
            self.look_again(&list, &start, &mut plan, guarded).await?;
        }
        let mut lines = vec![];
        for l in &plan {
            let mut line = json!({ "k": l.kind, "r": l.root, "p": l.path });
            if l.kind == "file" {
                let f = &list.files[l.file];
                (line["s"], line["m"]) = (f.size.into(), f.mtime.into());
            }
            if l.kind != "gone" {
                line["o"] = l.mode.into();
            }
            lines.extend(line.to_string().into_bytes());
            lines.push(b'\n');
        }
        self.put_whole("files", lines).await?;
        drop(from);
        // A day to undo it.
        if !self.by_hand() && self.row.expires_at() < core.now() + DAY - HALF_HOUR {
            self.open_door().await?;
            if !self.ready {
                return failed("What was sent to the site isn't there any more.");
            }
        }
        self.switch().await
    }

    /// Can it be done here at all?
    async fn look(&mut self, list: &List) -> Go<Start> {
        let refuse = |m: String| Err(End::Refused(m));
        let start = self.start(list).await?;
        let site = self.core().site(self.row.site_id)?;
        let known = |r: &str| start.roots.iter().any(|s| s == r);
        if !rows(&list.roots).all(|r| r["id"].as_str().is_some_and(known)) {
            return refuse(
                "The site's folders are laid out in another way than in the backup.".into(),
            );
        }
        let look = self.sure(json!({ "do": "look" })).await?;
        let url = look["url"].as_str().unwrap_or_default();
        let base = self.row.hand.as_ref().map_or("", |h| &h.base);
        if ![&list.url, &site.url, base]
            .iter()
            .any(|a| same_address(url, a))
        {
            return refuse(format!(
                "The site is at {url} now, and the backup is of {}. It can only be restored to that address.",
                list.url
            ));
        }
        let names = |v: &Value| {
            let names: Vec<_> = rows(v).filter_map(Value::as_str).collect();
            names.join(", ")
        };
        for (key, error) in [
            ("not_writable", "not_writable"),
            ("other_disk", "other_disk"),
        ] {
            let at = names(&look[key]);
            if self.row.what != "database" && !at.is_empty() {
                return No {
                    error: error.into(),
                    at: format!("the folder {at}"),
                }
                .end();
            }
        }
        let ties = Ties::of(&look).text();
        if self.row.what != "files" && !ties.is_empty() {
            return refuse(ties);
        }
        if look["rename"] != true {
            return No {
                error: "cant_rename".into(),
                at: String::new(),
            }
            .end();
        }
        if look["updating"] == true {
            return No {
                error: "updating".into(),
                at: String::new(),
            }
            .end();
        }
        self.zip = look["zlib"] == true;
        // As base64, with names around it.
        let body = look["body"].as_u64().unwrap_or(FIRST as u64) as usize;
        self.most = (body / 4 * 3).saturating_sub(4096).clamp(1024, MOST);
        self.size = self.size.min(self.most);
        Ok(start)
    }

    fn config(&self) -> Config {
        let d = self.row.hand.as_ref().and_then(|h| h.database.as_ref());
        match (d.map(|d| &*d.config), self.row.config) {
            (Some("keep"), _) | (None, false) => Config::Stays,
            (None, true) => Config::Asked,
            _ => Config::Decided,
        }
    }

    /// The whole plan, after comparing what looks the same. And whether something stays only for what is in it.
    async fn compare(&mut self, list: &List, start: &Start) -> Go<(Vec<Line>, bool)> {
        let now = self.listing(&start.roots).await?;
        let keeps = Keeps::of(list, &start.said["layout"]);
        let Plan {
            lines: mut plan,
            look,
            guards,
            open,
            clash,
        } = plan(list, &now, self.config(), &keeps);
        let mut guarded = false;
        if self.row.what != "database" {
            let moved = || moved_away(list, start, &now).filter(|_| !keeps.is_empty());
            if let Some(m) = clash.or_else(moved) {
                return Err(End::Refused(m));
            }
            self.not_back(list, &now)?;
            guarded = !guards.is_empty();
            self.guard(&mut plan, guards, open).await?;
        }
        let mut asked = vec![];
        for (i, l) in look.iter().enumerate() {
            let f = &list.files[l.file];
            for (at, len, hash) in parts(f) {
                let item = json!({ "r": l.root, "p": l.path, "at": at, "len": len, "size": f.size, "sha256": hash });
                asked.push((i, item));
            }
        }
        let total = asked.len() as u64;
        self.step("compare", total)?;
        let same = self.same(asked).await?;
        let differs = look.into_iter().enumerate();
        plan.extend(
            differs
                .filter(|(i, _)| !same.contains_key(i) || !same[i])
                .map(|(_, l)| l),
        );
        Ok((plan, guarded))
    }

    /// What does nothing but refuse everybody stays: it is taken out of the plan. Only by its content, which the site
    /// compares; without a clear yes it goes. Those that go are returned, and their folders are written down with `open`.
    async fn guard(
        &mut self,
        plan: &mut Vec<Line>,
        guards: Vec<(Line, u64)>,
        open: Vec<(String, Vec<u8>)>,
    ) -> Go<Vec<Line>> {
        let (mut asked, mut of) = (vec![], vec![]);
        for (n, (l, size)) in guards.iter().enumerate() {
            for sum in shut::known(name(&raw(&l.path)), *size).unwrap_or_default() {
                let item = json!({ "r": l.root, "p": l.path, "at": 0, "len": size, "size": size, "sha256": sum });
                asked.push((of.len(), item));
                of.push(n);
            }
        }
        let same = self.same(asked).await?;
        let stay: HashSet<usize> = (of.iter().enumerate())
            .filter(|(i, _)| same.get(i) == Some(&true))
            .map(|(_, n)| *n)
            .collect();
        let (mut stays, mut goes) = (HashSet::new(), vec![]);
        for (n, (l, _)) in guards.into_iter().enumerate() {
            match stay.contains(&n) {
                true => _ = stays.insert((l.root, l.path)),
                false => goes.push(l),
            }
        }
        if !stays.is_empty() {
            plan.retain(|l| !stays.contains(&(l.root.clone(), l.path.clone())));
        }
        let mut open: Vec<_> = (goes.iter().map(|l| (&l.root, raw(&l.path))))
            .filter(|(_, path)| shut::keeps_out(name(path)))
            .map(|(root, path)| shown(root, parent(&path)))
            .chain(open.iter().map(|(root, folder)| shown(root, folder)))
            .collect();
        open.sort();
        open.dedup();
        self.save("open_folders = ?2", &json!(open).to_string())?;
        Ok(goes)
    }

    /// Sending can take hours, and what goes as a whole takes along what somebody put there meanwhile. So the site is listed
    /// once more right before the switch, and a folder with something in it now that the lists left out stays after all.
    /// `guarded`: something is there that stays only for what is in it, so that is looked at again too.
    async fn look_again(
        &mut self,
        list: &List,
        start: &Start,
        plan: &mut Vec<Line>,
        guarded: bool,
    ) -> Go<()> {
        let keeps = Keeps::of(list, &start.said["layout"]);
        // What comes in can be in the way of something new as well.
        if keeps.is_empty() || (plan.is_empty() && !guarded) {
            return Ok(());
        }
        self.step("compare", 0)?;
        let now = self.listing(&start.roots).await?;
        let mut new = self::plan(list, &now, self.config(), &keeps);
        if let Some(m) = new.clash {
            return Err(End::Refused(m));
        }
        let goes = self.guard(&mut new.lines, new.guards, new.open).await?;
        if let Some(m) = spare(plan, &new.lines, &now) {
            return Err(End::Refused(m));
        }
        // It was one that stays, or wasn't there.
        for l in goes {
            if !plan.contains(&l) {
                plan.push(l);
            }
        }
        Ok(())
    }

    /// Written down with the restore: what it doesn't bring back.
    fn not_back(&mut self, list: &List, now: &Listing) -> Go<()> {
        if list.left.is_empty() {
            return Ok(());
        }
        let gone = gone_of(list, now);
        self.core()
            .note_gone(self.row.backup_id.unwrap_or(0), &gone)?;
        let said = serde_json::to_string(&LeftOut::of(list, Some(&gone))).expect("plain struct");
        Ok(self.save("left_out = ?2", &said)?)
    }

    /// Which of these are on the site as the backup has them: all parts of the same number.
    async fn same(&mut self, asked: Vec<(usize, Value)>) -> Go<HashMap<usize, bool>> {
        let (mut out, mut at) = (HashMap::new(), 0);
        while at < asked.len() {
            let some: Vec<_> = asked[at..].iter().take(2000).map(|(_, i)| i).collect();
            let said = self.sure(json!({ "do": "compare", "items": some })).await?;
            let known: Vec<_> = rows(&said["same"])
                .map_while(Value::as_bool)
                .take(some.len())
                .collect();
            if known.is_empty() {
                self.ask
                    .failed("The site's answer wasn't one WP Sites HQ could read.")?;
            }
            for (same, (n, _)) in known.iter().zip(&asked[at..]) {
                *out.entry(*n).or_insert(true) &= same;
            }
            at += known.len();
            self.add(known.len() as u64);
        }
        Ok(out)
    }

    /// How much of each file an earlier try has already sent. Checked by its content: the plan may be another one now.
    async fn sent_already(&mut self, list: &List, plan: &[Line]) -> Go<HashMap<usize, u64>> {
        if !self.ready {
            return Ok(HashMap::new());
        }
        let (mut asked, mut ends) = (vec![], vec![]);
        for (i, l) in plan.iter().enumerate().filter(|(_, l)| l.kind == "file") {
            let f = &list.files[l.file];
            for (at, len, hash) in parts(f) {
                let item =
                    json!({ "id": i + 1, "at": at, "len": len, "size": f.size, "sha256": hash });
                asked.push((ends.len(), item));
                ends.push((i, at, at + len));
            }
        }
        let same = self.same(asked).await?;
        let mut had: HashMap<usize, u64> = HashMap::new();
        for (n, (line, at, end)) in ends.into_iter().enumerate() {
            // Only from the start, without a gap.
            if same.get(&n) == Some(&true) && had.get(&line).copied().unwrap_or(0) == at {
                had.insert(line, end);
            }
        }
        Ok(had)
    }

    async fn room(
        &mut self,
        list: &List,
        plan: &[Line],
        had: &HashMap<usize, u64>,
        no_tables: bool,
    ) -> Go<()> {
        let files = plan.iter().enumerate().filter(|(_, l)| l.kind == "file");
        let files: u64 = files
            .map(|(i, l)| list.files[l.file].size - had.get(&i).copied().unwrap_or(0))
            .sum();
        // Tables take more room than the text they came in, and what a try before loaded isn't known.
        let rows: u64 = if no_tables {
            0
        } else {
            list.tables.iter().map(|t| t.bytes).sum()
        };
        let need = files + 2 * rows + RESERVE;
        let said = self.sure(json!({ "do": "state" })).await?;
        match said["free"].as_u64() {
            Some(free) if free < need && !(self.ready && rows > 0) => Err(End::Refused(format!(
                "The site's disk has {} free. This restore needs up to {}.",
                bytes_text(free),
                bytes_text(need)
            ))),
            _ => Ok(()),
        }
    }

    /// These parts in order, each whole or cut smaller, as much at once as the site takes.
    async fn put(&mut self, parts: Vec<Part>) -> Go<()> {
        let mut left: VecDeque<Part> = parts.into();
        while !left.is_empty() {
            let (mut room, mut items, mut sent) = (self.size, vec![], vec![]);
            for p in left.iter().take(200) {
                if !items.is_empty() && p.data.len() > room {
                    break;
                }
                let n = p.data.len().min(room);
                room -= n;
                items.push(with(
                    json!({ "id": p.id, "at": p.at, "size": p.size }),
                    packed(&p.data[..n], self.zip),
                ));
                sent.push(n);
            }
            match self
                .try_door(&json!({ "do": "put", "items": items }))
                .await?
            {
                None => continue,
                Some(Err(no)) => return no.end(),
                Some(Ok(_)) => {}
            }
            for n in sent {
                let p = left.front_mut().expect("just sent");
                if n < p.data.len() {
                    p.data.drain(..n);
                    p.at += n as u64;
                } else {
                    left.pop_front();
                }
                self.add(n as u64);
            }
        }
        Ok(())
    }

    async fn put_whole(&mut self, id: &str, data: Vec<u8>) -> Go<()> {
        let size = data.len() as u64;
        self.put(vec![Part {
            id: id.into(),
            at: 0,
            size,
            data,
        }])
        .await
    }

    async fn send(
        &mut self,
        list: &List,
        from: &mut SiteStore,
        plan: &[Line],
        had: &HashMap<usize, u64>,
    ) -> Go<()> {
        let files = || plan.iter().enumerate().filter(|(_, l)| l.kind == "file");
        let done = |i: usize| had.get(&i).copied();
        let total = files()
            .map(|(i, l)| list.files[l.file].size - done(i).unwrap_or(0))
            .sum();
        self.step("send", total)?;
        let (mut some, mut bytes) = (vec![], 0);
        for (i, l) in files() {
            let f = &list.files[l.file];
            self.ask.at(&f.path);
            for (n, (at, len, _)) in parts(f).into_iter().enumerate() {
                // An empty one too, unless it is there.
                if done(i).is_some_and(|d| at + len <= d) {
                    continue;
                }
                let data = match f.pieces.get(n) {
                    Some(p) => from.piece(&list.packs, Kind::File, p)?,
                    None => vec![],
                };
                bytes += data.len();
                some.push(Part {
                    id: (i + 1).into(),
                    at,
                    size: f.size,
                    data,
                });
                if bytes >= self.size || some.len() == 200 {
                    self.put(std::mem::take(&mut some)).await?;
                    bytes = 0;
                }
            }
        }
        self.put(some).await
    }

    async fn load(&mut self, list: &List, from: &mut SiteStore) -> Go<()> {
        self.step("load", list.tables.iter().map(|t| t.bytes).sum())?;
        let session = &list.database["session"];
        for (i, t) in list.tables.iter().enumerate() {
            self.ask.at(&t.name);
            let before = self.done;
            let mut tries = 0;
            while !self.load_table(list, from, i, session).await? {
                // A table without transactions begins again after a cut.
                tries += 1;
                if tries > 8 {
                    return failed(format!("The table {} doesn't get on.", t.name));
                }
                self.done = before;
            }
        }
        Ok(())
    }

    /// False: the site wants it from another place than it was at.
    async fn load_table(
        &mut self,
        list: &List,
        from: &mut SiteStore,
        i: usize,
        session: &Value,
    ) -> Go<bool> {
        let t = &list.tables[i];
        let begin = json!({ "do": "rows", "table": i + 1, "seq": 0, "structure": t.structure, "session": session });
        let next = |v: &Value| v["next"].as_u64().unwrap_or(0);
        // Of a table that is there in part it says where it is.
        let mut at = next(&self.sure(begin).await?);
        let mut all = Segments {
            store: from,
            list,
            table: i,
            piece: 0,
            rest: vec![],
        };
        let mut seq = 1;
        while let Some(rows) = all.next()? {
            if seq == at {
                at = next(&self.load_rows(i + 1, seq, &rows).await?);
                if at != seq + 1 {
                    return Ok(false);
                }
            }
            self.add(rows.len() as u64);
            seq += 1;
        }
        if at > seq + 1 {
            return Ok(false);
        }
        let count = json!({ "do": "rows", "table": i + 1, "seq": at, "count": t.rows });
        Ok(self.sure(count).await?["done"] == true)
    }

    async fn load_rows(&mut self, table: usize, seq: u64, rows: &[u8]) -> Go<Value> {
        let ask = json!({ "do": "rows", "table": table, "seq": seq });
        loop {
            // More than one request takes: as a file first.
            let body = if rows.len() > self.size {
                let (shown, size) = (self.done, rows.len() as u64);
                self.put(vec![Part {
                    id: "s1".into(),
                    at: 0,
                    size,
                    data: rows.to_vec(),
                }])
                .await?;
                self.done = shown;
                with(ask.clone(), json!({ "part": 1 }))
            } else {
                with(ask.clone(), packed(rows, self.zip))
            };
            match self.try_door(&body).await? {
                Some(Ok(v)) => return Ok(v),
                Some(Err(no)) => return no.end(),
                None => {}
            }
        }
    }

    // --- The switch and after it

    /// Ask for a step until it is done.
    async fn until_done(&mut self, what: &str) -> Go<Result<(), No>> {
        // Known from before: the app ended while only the object cache was left.
        self.turned = (what == "switch" && self.row.switched_at.is_some()).then_some(0);
        loop {
            let ask = if self.turned.is_some() {
                "settle"
            } else {
                what
            };
            match self.door(json!({ "do": ask })).await? {
                Err(no) => return Ok(Err(no)),
                Ok(v) if v["done"] == true => {
                    self.file_left = v["file_left"] == true;
                    if matches!(what, "switch" | "undo") {
                        self.cached(v["cache"].as_str().unwrap_or_default())?;
                    }
                    self.turned = None;
                    return Ok(Ok(()));
                }
                // PHP may still ask for a file that goes now, until it has read its settings again.
                Ok(v) if v["wait"].as_u64().is_some_and(|w| w > 0) => {
                    self.core().backup_at(self.ask.id(), |b| {
                        b.message = "The site is done. What isn't needed any more is deleted in a few minutes.".into();
                    });
                    let wait = v["wait"].as_u64().unwrap_or(0).min(30);
                    let wait = Duration::from_secs(if cfg!(test) { 0 } else { wait });
                    self.ask.sleep(wait).await?;
                }
                Ok(v) => {
                    if v["phase"] == "S" || v["phase"] == "U" {
                        self.turned.get_or_insert(0);
                        if what == "switch" {
                            self.switched()?;
                        }
                    }
                    let of = |k: &str| v[k].as_u64().unwrap_or(0);
                    self.core()
                        .backup_at(self.ask.id(), |b| (b.done, b.total) = (of("at"), of("of")));
                }
            }
        }
    }

    /// Written down with the restore. An older file on the site says nothing of it.
    fn cached(&mut self, said: &str) -> Go<()> {
        self.row.cache = match said {
            "cleared" | "nothing" | "failed" => said.into(),
            _ => String::new(),
        };
        Ok(self.save("cache = ?2", &self.row.cache)?)
    }

    /// The object cache once more before the file goes: nobody else does it on a site where our plugin isn't active. It is
    /// asked once, and nothing it says stops what a person wants.
    async fn clear(&mut self) -> Go<()> {
        if self.row.what == "files" || self.row.switched_at.is_none() || self.row.address.is_empty()
        {
            return Ok(());
        }
        let (got, _) = self.knock(self.written(&json!({ "do": "clear" }))).await?;
        let said = got.ok().and_then(|r| r.json::<Value>());
        if self.row.cache == "failed" && said.is_some_and(|v| v["cache"] == "cleared") {
            self.cached("cleared")?;
        }
        Ok(())
    }

    /// It went away under a site that was half switched, or switched and never undone: the site did that, a day later.
    async fn ran_out<T>(&mut self) -> Go<T> {
        // Asking for it made it anew, with nothing in it.
        self.row.step = "discard".into();
        self.sweep("discard").await?;
        let _ = self.core().restore_ended(&self.row, "failed", RAN_OUT);
        Err(End::Killed)
    }

    /// It stopped right before the site did the first of it, maybe long ago: what goes has to be looked at again.
    async fn not_begun(&mut self) -> Go<bool> {
        let b = self.row.backup_id.map(|id| self.core().backup_row(id));
        let lists = b
            .transpose()?
            .is_some_and(|b| b.leave_out != LeaveOut::default());
        // Once it is switched the rules that came in may shut the file, so it isn't asked.
        if self.row.what == "database" || self.row.switched_at.is_some() || !lists {
            return Ok(false);
        }
        self.ready = true;
        let said = self.sure(json!({ "do": "state" })).await?;
        if !self.ready {
            return self.ran_out().await;
        }
        Ok(said["phase"] == "0")
    }

    async fn switch(&mut self) -> Go<()> {
        self.on_its_way();
        self.step("switch", 0)?;
        self.ready = true;
        let end = self.until_done("switch").await;
        if !self.ready {
            return self.ran_out().await;
        }
        if let Err(no) = end? {
            // Anything it says before its first rename is said with the site as it was.
            let said = self.sure(json!({ "do": "state" })).await?;
            if said["phase"] == "0" {
                self.step("load", 0)?;
                return no.end();
            }
            return failed(no.text());
        }
        self.switched()?;
        self.ask.could_die()?;
        self.check().await
    }

    /// Written down as soon as it is known: the rules that came in may shut the file from now on.
    fn switched(&mut self) -> Go<()> {
        if self.row.switched_at.is_some() {
            return Ok(());
        }
        if self.by_hand() {
            self.switched_by_hand()?;
        }
        let now = self.core().now();
        self.core().db(|c| {
            c.execute(
                "UPDATE restores SET switched_at = ?2 WHERE id = ?1",
                params![self.row.id, now],
            )
        })?;
        self.row.switched_at = Some(now);
        Ok(())
    }

    /// The site is restored. Load its home page as a visitor and read what it runs now.
    async fn check(&mut self) -> Go<()> {
        self.on_its_way();
        self.step("check", 0)?;
        let core = self.core().clone();
        // From here on only an undo stops it, and at once: a broken site can take minutes to answer.
        let undo = core
            .backups
            .busy
            .lock()
            .unwrap()
            .get(&self.ask.id())
            .map(|b| b.undo.subscribe());
        if let Some(undo) = undo {
            self.ask.stopped_by(undo);
        }
        let mut look = tokio::spawn(look_at_site(core.clone(), self.row.site_id));
        let said = tokio::select! {
            () = self.ask.stopped() => {
                give_up(core, self.row.site_id, look).await;
                return self.back().await;
            }
            r = &mut look => r.map_err(|_| End::Killed)?,
        };
        self.ready = true;
        // The restored files rule this one too: only its answer shows that there is a way back.
        let reach = self.reached(json!({ "do": "state" })).await?;
        if !self.ready {
            return self.ran_out().await;
        }
        let up = said.is_none();
        let well = reach && self.reached(json!({ "do": "good", "is": up })).await? && up;
        if self.ask.go().is_err() {
            return self.back().await;
        }
        let site = core.site(self.row.site_id)?;
        let old = !site.sign_in_again && !has_tool(&site, "restore-begin");
        let mut message = match said {
            Some(m) if reach => format!(
                "The home page doesn't load as it should: {m} Undo the restore if that isn't how it was."
            ),
            Some(m) => format!("The home page doesn't load as it should: {m}"),
            None if reach && !well => "The home page is fine, but the site couldn't be told so. Choose Check again.".into(),
            None if old => "The site has an older WP Sites HQ plugin again, as in the backup. Update it on the site.".into(),
            None => String::new(),
        };
        if !reach {
            message = format!("{message} {UNREACHED}").trim_start().into();
        }
        core.db(|c| {
            c.execute(
                "UPDATE restores SET well = ?2, reach = ?3 WHERE id = ?1",
                params![self.row.id, well, reach],
            )
        })?;
        self.save("state = 'ready', message = ?2", &message)?;
        let undo = match (well, reach) {
            (true, _) => "It can be undone for 24 hours.",
            (_, true) => "It stays open until it is kept or undone.",
            _ => UNREACHED,
        };
        let not = self.row.not_cleared().then_some(NOT_CLEARED);
        core.record(
            Actor::Human,
            Some(site.id),
            "Restored a backup",
            Outcome::Done,
            &[Some(undo), not]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" "),
        );
        Ok(())
    }

    /// Whether the file does this, without waiting for it as long as the restore itself would.
    async fn reached(&mut self, body: Value) -> Go<bool> {
        for _ in 0..4 {
            match self.try_door(&body).await {
                Ok(Some(said)) => return Ok(said.is_ok()),
                Ok(None) => {}
                Err(End::Killed) => return Err(End::Killed),
                Err(_) => break,
            }
        }
        self.ask.answered();
        Ok(false)
    }

    /// What was written on the site since the switch and isn't part of the restore, by what it belongs to.
    async fn changed(&mut self, since: i64) -> Go<Vec<String>> {
        let roots = match self.by_hand() {
            false => Start::ask(&mut self.ask).await?.roots,
            true => {
                let core = self.core().clone();
                let b = core.backup_row(self.row.backup_id.unwrap_or(0))?;
                let list = core.restorable(&b)?;
                let ids = rows(&list.roots).filter_map(|r| r["id"].as_str());
                ids.map(String::from).collect()
            }
        };
        let now = self.listing(&roots).await?;
        let new: Vec<_> = now.files.iter().filter(|f| f.ctime > since).collect();
        let mut out = std::collections::BTreeSet::new();
        for some in new.chunks(2000) {
            let items: Vec<_> = some
                .iter()
                .map(|f| json!({ "r": f.root, "p": f.path }))
                .collect();
            let said = self.sure(json!({ "do": "stays", "items": items })).await?;
            let stays = rows(&said["stays"]).map(|s| s == true);
            let stays = some.iter().zip(stays).filter(|(_, s)| *s);
            out.extend(stays.map(|(f, _)| owner(&f.root, &f.path)));
        }
        Ok(out.into_iter().collect())
    }

    async fn back(&mut self) -> Go<()> {
        self.on_its_way();
        self.step("undo", 0)?;
        self.core()
            .backup_at(self.ask.id(), |b| _ = b.undo.send_replace(false));
        self.ready = true;
        let end = self.until_done("undo").await;
        if !self.ready {
            return self.ran_out().await;
        }
        if let Err(no) = end? {
            if no.error == "updating" {
                // Nothing of it was done yet.
                return Ok(self.save("step = 'check', state = 'ready', message = ?2", UNDO_LATER)?);
            }
            return failed(no.text());
        }
        let now = self.core().now();
        // Also one that never got to its end was put back.
        self.core().db(|c| {
            c.execute(
                "UPDATE restores SET switched_at = coalesce(switched_at, ?2) WHERE id = ?1",
                params![self.row.id, now],
            )
        })?;
        self.row.switched_at.get_or_insert(now);
        self.step("discard", 0)?;
        let _ = look_at_site(self.core().clone(), self.row.site_id).await;
        self.clean("discard", "undone").await
    }

    /// Whether everything the restore put on the site is gone from it.
    async fn sweep(&mut self, how: &'static str) -> Go<bool> {
        match self.until_done(how).await {
            Ok(Ok(())) => Ok(true),
            Err(e @ End::Killed) => Err(e),
            _ => Ok(false),
        }
    }

    async fn clean(&mut self, how: &'static str, end: &str) -> Go<()> {
        if self.by_hand() {
            return self.clean_by_hand(how, end).await;
        }
        self.on_its_way();
        self.step(how, 0)?;
        self.clear().await?;
        let gone = if how == "keep" {
            // It is kept when the site says so. Until then its secret stays, to ask again.
            match self.until_done(how).await {
                Ok(Ok(())) => true,
                Ok(Err(no)) => return failed(format!("{} {NOT_CONFIRMED}", no.text())),
                Err(End::Failed(m) | End::Refused(m)) => {
                    return failed(format!("{m} {NOT_CONFIRMED}"));
                }
                Err(e) => return Err(e),
            }
        } else {
            self.sweep(how).await?
        };
        if how == "keep" && self.fresh {
            // Asking made it anew, with nothing in it.
            self.row.step = "discard".into();
            self.sweep("discard").await?;
        }
        let core = self.core();
        core.restore_ended(&self.row, end, if gone { "" } else { LEFT })?;
        Ok(())
    }
}

/// What is wrong with the home page. Also reads the site's tools, plugins and versions again.
async fn look_at_site(core: Arc<Core>, site: i64) -> Option<String> {
    let site = core.site(site).ok()?;
    let load = core.load_page(&site, &site.url, 64 * 1024).await;
    let answer = load.up.then(|| answered(load.ms, ""));
    // Not check_site: that tries a home page that is broken for a minute.
    core.check_connected(site.id, answer).await;
    let _ = core.refresh_inventory(site.id).await;
    (!load.up).then_some(load.said)
}

/// The tables of the backup, and those the site got since, which go.
fn tables(list: &List, start: &Start) -> Vec<Value> {
    let had: HashSet<&str> = list.tables.iter().map(|t| t.name.as_str()).collect();
    let known: HashSet<&str> = list.missing.iter().map(|m| m.path.as_str()).collect();
    let new = start.tables.iter().filter_map(|t| t["name"].as_str());
    // The connections of apps are the site's own and always stay.
    let new = new.filter(|n| {
        !had.contains(n) && !known.contains(n) && !n.to_lowercase().ends_with("cm_mcp_oauth_tokens")
    });
    let had = list.tables.iter().map(|t| json!({ "name": t.name }));
    had.chain(new.map(|n| json!({ "name": n, "gone": true })))
        .collect()
}

/// The secret of an ended or removed restore.
pub(crate) fn forget_secrets(core: &Core, c: &Connection, site: i64) -> rusqlite::Result<()> {
    let ids: Vec<i64> = c
        .prepare("SELECT id FROM restores WHERE site_id = ?1")?
        .query_map([site], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    ids.into_iter()
        .try_for_each(|id| core.delete_named(c, &secret_name(id)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `path` or `path=size`; a folder ends in a slash.
    fn files_of(names: &[&str]) -> (Vec<FileEntry>, Vec<super::super::store::FolderEntry>) {
        let (folders, files): (Vec<&str>, Vec<_>) = names.iter().partition(|n| n.ends_with('/'));
        let files = files.into_iter().map(|n| {
            let (path, size) = n.rsplit_once(':').unwrap_or((n, "1"));
            FileEntry {
                root: "abspath".into(),
                path: path.into(),
                size: size.parse().unwrap(),
                mode: 0o644,
                ..Default::default()
            }
        });
        let folders = folders
            .into_iter()
            .map(|n| super::super::store::FolderEntry {
                root: "abspath".into(),
                path: n.trim_end_matches('/').into(),
                mode: 0o755,
            });
        (files.collect(), folders.collect())
    }

    /// What is changed, in order, then what is compared. `odd`: what the site names as `path why`.
    fn planned(had: &[&str], there: &[&str], odd: &[&str], config: bool) -> (Vec<String>, String) {
        let (files, folders) = files_of(had);
        let list = List {
            roots: json!([{ "id": "abspath" }]),
            files,
            folders,
            ..Default::default()
        };
        let (files, folders) = files_of(there);
        let problems = odd.iter().map(|o| {
            let (path, why) = o.split_once(' ').unwrap();
            store::Missing {
                root: Some("abspath".into()),
                path: path.into(),
                why: why.into(),
                ..Default::default()
            }
        });
        let mut now = Listing::default();
        (now.files, now.folders, now.problems) = (files, folders, problems.collect());
        let config = if config { Config::Asked } else { Config::Stays };
        let Plan {
            lines, look, clash, ..
        } = plan(&list, &now, config, &Keeps::of(&list, &Value::Null));
        assert_eq!(clash, None);
        let look: Vec<_> = look.into_iter().map(|l| l.path).collect();
        let out = lines.iter().map(|l| format!("{} {}", l.kind, l.path));
        (out.collect(), look.join(" "))
    }

    fn changes(had: &[&str], there: &[&str], odd: &[&str]) -> Vec<String> {
        planned(had, there, odd, false).0
    }

    #[test]
    fn what_a_site_gained_is_read_with_and_without_what_changed() {
        let mut said = json!({ "posts": 1, "media": 2, "changed": 3, "comments": 4, "orders": 5, "users": 6, "admins": ["ada"] });
        let read = |v: &Value| serde_json::from_value::<Gained>(v.clone()).unwrap();
        assert_eq!((read(&said).posts, read(&said).changed), (1, 3));
        said.as_object_mut().unwrap().remove("changed");
        assert_eq!((read(&said).posts, read(&said).changed), (1, 0));
    }

    #[test]
    fn the_plan_makes_the_site_what_the_backup_has() {
        let (out, look) = planned(
            &[
                "index.php:5",
                "a/",
                "a/new.php",
                "a/same.php",
                "a/big.php:9",
            ],
            &[
                "index.php:6",
                "a/",
                "a/same.php",
                "a/big.php:9",
                "shell.php",
            ],
            &[],
            false,
        );
        assert_eq!(out, ["gone shell.php", "file index.php", "file a/new.php"]);
        assert_eq!(look, "a/same.php a/big.php");
    }

    #[test]
    fn an_extra_folder_goes_at_once_and_a_name_beside_it_stays() {
        let there = ["x/", "x/y/", "x/y/evil.php", "x-1/", "x-1/a.php"];
        let out = changes(&["x-1/", "x-1/a.php"], &there, &[]);
        assert_eq!(out, ["gone x"]);
    }

    #[test]
    fn what_a_backup_leaves_out_stays_where_it_is() {
        let there = ["b/", "b/c/", "b/evil.php", "b/c/evil.php"];
        let out = changes(&[], &there, &["b/shop other_site"]);
        assert_eq!(out, ["gone b/c", "gone b/evil.php"]);
    }

    #[test]
    fn links_go_unless_the_backup_named_them() {
        assert_eq!(changes(&[], &[], &["evil link"]), ["gone evil"]);
        let list = List {
            roots: json!([{ "id": "abspath" }]),
            missing: vec![store::Missing {
                root: Some("abspath".into()),
                path: "uploads".into(),
                why: "link".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut now = Listing::default();
        now.problems.clone_from(&list.missing);
        let plan = plan(&list, &now, Config::Stays, &Keeps::of(&list, &Value::Null));
        assert!(plan.lines.is_empty() && plan.look.is_empty());
    }

    #[test]
    fn a_folder_the_site_no_longer_shows_is_replaced_whole() {
        let had = ["wp-content/", "wp-content/x/", "wp-content/x/a.php"];
        let odd = ["wp-content/x cache"];
        let (out, look) = planned(&had, &["wp-content/"], &odd, false);
        assert_eq!(out, ["swap wp-content/x", "file wp-content/x/a.php"]);
        assert_eq!(look, "");
    }

    fn listed(files: &[&str], odd: &[(&str, &str)]) -> Listing {
        let mut now = Listing::default();
        (now.files, now.folders) = files_of(files);
        now.problems = (odd.iter())
            .map(|(path, why)| store::Missing {
                root: Some("abspath".into()),
                path: (*path).into(),
                why: (*why).into(),
                ..Default::default()
            })
            .collect();
        now
    }

    /// A backup that left out .zip files, and x/old/film.mov by a name in its list alone. The plan, or why there is none.
    fn with_lists(
        had: &[&str],
        there: &[&str],
        odd: &[(&str, &str)],
    ) -> Result<Vec<String>, String> {
        let (files, folders) = files_of(had);
        let list = List {
            roots: json!([{ "id": "abspath" }]),
            leave_out: LeaveOut {
                types: vec![".zip".into()],
                folders: vec![],
            },
            left: vec![store::LeftFile {
                root: "abspath".into(),
                path: "x/old/film.mov".into(),
                size: 9,
            }],
            files,
            folders,
            ..Default::default()
        };
        let keeps = Keeps::of(&list, &Value::Null);
        let p = plan(&list, &listed(there, odd), Config::Stays, &keeps);
        let lines = p.lines.iter().map(|l| format!("{} {}", l.kind, l.path));
        p.clash.map_or(Ok(lines.collect()), Err)
    }

    #[test]
    fn a_folder_goes_but_for_what_the_lists_left_out() {
        let there = [
            "x/",
            "x/a.php",
            "x/old/",
            "x/old/film.mov",
            "x/old/evil.php",
            "x/no/",
            "x/no/b.php",
            "y/",
            "y/deep/",
            "y/deep/NEW.ZIP",
            "y/c.php",
            "z/",
            "z/d.php",
            "top.zip",
            "f.zip.php",
        ];
        let out = with_lists(&[], &there, &[]).unwrap();
        let want = [
            "gone x/no",
            "gone z",
            "gone f.zip.php",
            "gone x/a.php",
            "gone x/old/evil.php",
            "gone y/c.php",
        ];
        assert_eq!(out, want);
        // One in the backup comes back, whatever the lists of today say of it.
        let out = with_lists(&["x/", "x/in.zip:3"], &["x/", "x/in.zip:4"], &[]).unwrap();
        assert_eq!(out, ["file x/in.zip"]);
        // Folders nobody can look into, and links by their name.
        let odd = [
            ("y/node_modules", "node_modules"),
            ("z/a.zip", "link"),
            ("w/b", "link"),
            ("v/error.log", "log"),
        ];
        let out = with_lists(&[], &["y/", "z/", "w/", "v/"], &odd).unwrap();
        assert_eq!(out, ["gone v", "gone w"]);
    }

    #[test]
    fn what_cant_be_read_now_is_not_gone() {
        let left = |path: &str| store::LeftFile {
            root: "abspath".into(),
            path: path.into(),
            size: 1,
        };
        let list = List {
            left: ["a.zip", "b.zip", "c/d.zip", "e.zip"].map(left).into(),
            ..Default::default()
        };
        let odd = [("b.zip", "unreadable"), ("c", "unreadable")];
        assert_eq!(gone_of(&list, &listed(&["a.zip"], &odd)), [3]);
    }

    #[test]
    fn only_a_folder_that_stays_for_the_lists_can_keep_its_guard() {
        let guards = |had: &[&str], there: &[&str], odd: &[(&str, &str)], types: &[&str]| {
            let (mut files, mut folders) = files_of(had);
            let mut now = listed(there, odd);
            let all = files.iter_mut().chain(&mut now.files).map(|f| &mut f.root);
            let all = all.chain((folders.iter_mut().chain(&mut now.folders)).map(|f| &mut f.root));
            let all = all.chain(now.problems.iter_mut().filter_map(|p| p.root.as_mut()));
            all.for_each(|root| *root = "wordpress".into());
            let list = List {
                roots: json!([{ "id": "wordpress" }]),
                leave_out: LeaveOut {
                    types: types.iter().map(|t| (*t).into()).collect(),
                    folders: vec!["x/old".into()],
                },
                files,
                folders,
                ..Default::default()
            };
            let keeps = Keeps::of(&list, &Value::Null);
            let p = plan(&list, &now, Config::Stays, &keeps);
            // Whoever doesn't ask the site takes them away.
            assert!(p.guards.iter().all(|(l, _)| p.lines.contains(l)));
            let all = p.guards.into_iter().map(|(l, n)| format!("{}:{n}", l.path));
            all.collect::<Vec<_>>()
        };
        let there = [
            ".htaccess",
            "a/",
            "a/.htaccess:13",
            "a/b/",
            "a/b/.htaccess:7",
            "a/b/index.php",
            "a/b/.user.ini",
            "a/b/evil.php",
            "a/b/c.zip",
            "a/no/",
            "a/no/.htaccess",
            "g/",
            "g/.htaccess",
        ];
        let zip: &[&str] = &[".zip"];
        assert_eq!(
            guards(&[], &there, &[], zip),
            ["a/.htaccess:13", "a/b/.htaccess:7", "a/b/index.php:1"]
        );
        // The backup has the folder: it says whether there is one.
        assert_eq!(
            guards(&["a/"], &there, &[], zip),
            ["a/b/.htaccess:7", "a/b/index.php:1"]
        );
        assert_eq!(
            guards(&["a/", "a/b/", "a/b/.htaccess:7"], &there, &[], zip),
            Vec::<String>::new()
        );
        // Also when it only has files in it.
        assert!(guards(&["a/b/d/x.php"], &there, &[], zip).is_empty());
        // Nothing of the lists is in it: without them it goes, or stays for another site.
        assert!(guards(&[], &there, &[], &[]).is_empty());
        let shop = [("a/b/shop", "other_site")];
        assert!(guards(&[], &there[..10], &shop, &[]).is_empty());
        assert_eq!(guards(&[], &there[..10], &shop, zip).len(), 3);
        // Above a folder on the list, and a link, which is never known.
        assert_eq!(
            guards(
                &[],
                &["x/", "x/old/", "x/old/.htaccess"],
                &[("x/.htaccess", "link")],
                &[]
            ),
            ["x/.htaccess:0"]
        );
    }

    #[test]
    fn what_cant_be_restored_without_taking_what_was_left_out_is_said_before() {
        let no = |had: &[&str], there: &[&str], odd: &[(&str, &str)]| {
            with_lists(had, there, odd).unwrap_err()
        };
        let said = no(&["a"], &["a/", "a/deep/", "a/deep/b.zip"], &[]);
        assert!(
            said.starts_with("wp-content/abspath/a is a file in the backup")
                && said.contains("stay: wp-content/abspath/a/deep/b.zip."),
            "{said}"
        );
        let said = no(&["b.zip/", "b.zip/c.php"], &["b.zip"], &[]);
        assert!(
            said.starts_with("wp-content/abspath/b.zip is a folder in the backup and a file"),
            "{said}"
        );
        // Also when the backup doesn't name the folder.
        assert!(no(&["b.zip/c.php"], &["b.zip"], &[]).contains("a file on the site"));
        assert!(no(&["b.zip/"], &[], &[("b.zip", "link")]).contains("a link on the site"));
        assert!(no(&["c/"], &[], &[("c", "link")]).contains("a link on the site"));
        let said = no(
            &["wp-content/", "wp-content/c/"],
            &["wp-content/"],
            &[("wp-content/c", "other_site")],
        );
        assert!(
            said.contains("in the folder wp-content/abspath/wp-content/c,"),
            "{said}"
        );
        // Anywhere, but for what is WordPress' own.
        let old = [("old", "other_site")];
        assert!(no(&["old/"], &[], &old).contains("in the folder wp-content/abspath/old,"));
        assert!(is_wordpress("wordpress", b"wp-admin/old") && !is_wordpress("wordpress", b"old"));
        assert!(
            no(&["d"], &[], &[("d", "node_modules")])
                .contains("has to stay: wp-content/abspath/d.")
        );
        // These are files, so nothing is in them.
        let odd = [
            ("e.php", "unreadable"),
            ("debug.log", "log"),
            ("wp-content/.ht.object-cache.sqlite", "cache"),
        ];
        let had = [
            "e.php",
            "debug.log",
            "wp-content/",
            "wp-content/.ht.object-cache.sqlite",
        ];
        assert!(with_lists(&had, &["wp-content/"], &odd).is_ok());
        // Without what stays there is nothing in the way.
        assert_eq!(
            with_lists(&["a"], &["a/", "a/b.php"], &[]).unwrap(),
            ["gone a", "file a"]
        );
    }

    /// A site as the disk has it. Under a folder that the site doesn't look into is what only the disk knows.
    #[derive(Clone, PartialEq, Eq, Debug)]
    enum Node {
        File(u32),
        Dir,
        Link,
        /// What the site says of it.
        Hidden(&'static str),
    }
    type Tree = std::collections::BTreeMap<Vec<u8>, Node>;

    struct Dice(u64);
    impl Dice {
        fn roll(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n as u64) as usize
        }

        fn one<T: Copy>(&mut self, of: &[T]) -> T {
            of[self.roll(of.len())]
        }
    }

    fn cut(tree: &mut Tree, path: &[u8]) {
        let below = [path, b"/"].concat();
        tree.retain(|p, _| p != path && !p.starts_with(&below));
    }

    /// Put something somewhere, over whatever is in its way.
    fn grow(tree: &mut Tree, dice: &mut Dice, n: usize, now: bool) {
        const DIRS: [&[u8]; 5] = [b"wp-content", b"a", b"b", b"x.zip", b"\xe9"];
        const FILES: [&[u8]; 6] = [b"f.php", b"y.zip", b"Z.ZIP", b"a", b"\xe9.zip", b"x.zip"];
        for _ in 0..n {
            let mut path = vec![];
            for _ in 0..dice.roll(4) {
                path = [
                    &path[..],
                    if path.is_empty() { b"" } else { b"/" },
                    dice.one(&DIRS),
                ]
                .concat();
                if !matches!(tree.get(&path), Some(Node::Dir)) {
                    cut(tree, &path);
                    tree.insert(path.clone(), Node::Dir);
                }
            }
            let mut end = [&path[..], if path.is_empty() { b"" } else { b"/" }].concat();
            let odd = now && dice.roll(8) == 0;
            end.extend(if odd {
                dice.one(&DIRS)
            } else {
                dice.one(&FILES)
            });
            cut(tree, &end);
            if !odd {
                tree.insert(end, Node::File(dice.0 as u32));
                continue;
            }
            let why = dice.one(&["link", "cache", "node_modules", "other_site", "unreadable"]);
            if why == "link" {
                tree.insert(end, Node::Link);
                continue;
            }
            for name in ["h.zip", "h.php", "a"] {
                tree.insert([&end[..], b"/", name.as_bytes()].concat(), Node::File(1));
            }
            tree.insert(end, Node::Hidden(why));
        }
    }

    fn name(path: &[u8]) -> String {
        match std::str::from_utf8(path) {
            Ok(p) => p.into(),
            Err(_) => format!("b64:{}", B64.encode(path)),
        }
    }

    fn hidden(tree: &Tree, path: &[u8]) -> Option<&'static str> {
        let mut p = parent(path);
        while !p.is_empty() {
            if let Some(Node::Hidden(why)) = tree.get(p) {
                return Some(why);
            }
            p = parent(p);
        }
        None
    }

    fn seen_by_site(tree: &Tree) -> Listing {
        let mut out = Listing::default();
        for (path, node) in tree.iter().filter(|(p, _)| hidden(tree, p).is_none()) {
            let (root, path) = ("wordpress".to_owned(), name(path));
            let folder = store::FolderEntry {
                root: root.clone(),
                path: path.clone(),
                mode: 0o755,
            };
            let mut odd = |why: &str| {
                out.problems.push(store::Missing {
                    root: Some(root.clone()),
                    path: path.clone(),
                    why: why.into(),
                    ..Default::default()
                });
            };
            match node {
                Node::File(n) => out.files.push(FileEntry {
                    root,
                    path,
                    size: u64::from(*n),
                    mode: 0o644,
                    ..Default::default()
                }),
                Node::Dir => out.folders.push(folder),
                Node::Link => odd("link"),
                Node::Hidden(why) => {
                    odd(why);
                    if *why == "unreadable" {
                        out.folders.push(folder);
                    }
                }
            }
        }
        out
    }

    /// As the restore file on the site does it.
    fn done(mut tree: Tree, list: &List, lines: &[Line]) -> Tree {
        let mut gone = HashSet::new();
        for l in lines {
            let path = raw(&l.path);
            assert!(
                l.kind == "gone" || !inside(parent(&path), &gone),
                "the site refuses {l:?}"
            );
            match l.kind {
                "dir" if matches!(tree.get(&path), Some(Node::Dir | Node::Hidden(_))) => {}
                kind => {
                    cut(&mut tree, &path);
                    gone.remove(&path);
                    match kind {
                        "gone" => _ = gone.insert(path),
                        "file" => _ = tree.insert(path, Node::File(list.files[l.file].size as u32)),
                        _ => _ = tree.insert(path, Node::Dir),
                    }
                }
            }
        }
        tree
    }

    fn a_backup(tree: &Tree, dice: &mut Dice) -> List {
        let mut some = |of: &[&str]| -> Vec<String> {
            let picked = of.iter().filter(|_| dice.roll(3) == 0);
            picked.map(|s| (*s).to_owned()).collect()
        };
        let leave_out = LeaveOut {
            folders: some(&[
                "a",
                "a/b",
                "b/a",
                "wp-content/a",
                "wp-content/b/a",
                "b64:6Q==",
            ]),
            types: some(&[".zip", ".zip"]),
        };
        let mut list = List {
            roots: json!([{ "id": "wordpress" }]),
            leave_out,
            ..Default::default()
        };
        let rules = Rules::of(&list.leave_out, &[&Value::Null], &list.roots);
        let all = seen_by_site(tree);
        for f in all.files {
            match rules.why("wordpress", &raw(&f.path)) {
                Some(_) => list.left.push(store::LeftFile {
                    root: f.root,
                    path: f.path,
                    size: f.size,
                }),
                None => list.files.push(f),
            }
        }
        let folders = all.folders.into_iter();
        list.folders = folders
            .filter(|f| rules.folder("wordpress", &raw(&f.path)).is_none())
            .collect();
        // What an app that sealed another reason in it said.
        if dice.roll(4) == 0 {
            list.leave_out = LeaveOut::default();
        }
        list
    }

    /// Everything on the site that isn't in the backup and that its lists leave out.
    fn precious(tree: &Tree, list: &List) -> Vec<(Vec<u8>, Node)> {
        let keeps = Keeps::of(list, &Value::Null);
        let had: HashSet<Vec<u8>> = list.files.iter().map(|f| raw(&f.path)).collect();
        let all = tree.iter().filter(|(p, n)| {
            let kind = matches!(n, Node::File(_) | Node::Link);
            kind && !had.contains(*p) && keeps.keeps("wordpress", p)
        });
        all.map(|(p, n)| (p.clone(), n.clone())).collect()
    }

    fn all_there(after: &Tree, of: &[(Vec<u8>, Node)]) -> bool {
        of.iter().all(|(p, n)| after.get(p) == Some(n))
    }

    #[test]
    fn no_restore_takes_or_replaces_what_the_lists_left_out() {
        let (mut refused, mut kept, mut freed) = (0, 0, 0);
        for seed in 1..=6000 {
            let dice = &mut Dice(0x9e37_79b9_7f4a_7c15_u64.wrapping_mul(seed));
            let mut site = Tree::new();
            grow(&mut site, dice, 12, false);
            let list = a_backup(&site, dice);
            if dice.roll(3) == 0 {
                site.clear();
            }
            grow(&mut site, dice, 8, true);
            let keeps = Keeps::of(&list, &Value::Null);
            let now = seen_by_site(&site);
            let p = plan(&list, &now, Config::Asked, &keeps);
            let mut lines = p.lines;
            lines.extend(p.look);
            let before = precious(&site, &list);
            let after = done(site.clone(), &list, &lines);
            if let Some(m) = p.clash {
                refused += 1;
                // Not for nothing: it would have taken something, or could have.
                let odd = now.problems.iter().any(|p| {
                    let path = raw(&p.path);
                    keeps.could("wordpress", &path) || p.why == "other_site"
                });
                assert!(odd || !all_there(&after, &before), "{seed}: {m}");
                continue;
            }
            assert!(
                all_there(&after, &before),
                "{seed}: {:?} {lines:?}",
                list.leave_out
            );
            for f in &list.files {
                assert_eq!(
                    after.get(&raw(&f.path)),
                    Some(&Node::File(f.size as u32)),
                    "{seed}: {}",
                    f.path
                );
            }
            // And everything else that isn't in the backup goes, as ever.
            let had: HashSet<Vec<u8>> = list.files.iter().map(|f| raw(&f.path)).collect();
            for (path, node) in &after {
                let may = !matches!(node, Node::File(_) | Node::Link)
                    || had.contains(path)
                    || keeps.keeps("wordpress", path)
                    || hidden(&after, path).is_some();
                assert!(may, "{seed}: {} is still there", name(path));
            }
            kept += before.len();
            freed += lines.iter().filter(|l| l.kind == "gone").count();
        }
        assert!(
            refused > 100 && kept > 5000 && freed > 5000,
            "{refused} {kept} {freed}"
        );
    }

    #[test]
    fn what_came_while_a_restore_was_sent_is_spared_too() {
        let (mut changed, mut refused) = (0, 0);
        for seed in 1..=6000 {
            let dice = &mut Dice(0x9e37_79b9_7f4a_7c15_u64.wrapping_mul(seed));
            let mut site = Tree::new();
            grow(&mut site, dice, 8, false);
            let list = a_backup(&site, dice);
            site.clear();
            grow(&mut site, dice, 8, false);
            let keeps = Keeps::of(&list, &Value::Null);
            let now = seen_by_site(&site);
            let first = plan(&list, &now, Config::Asked, &keeps);
            if first.clash.is_some() || !first.lines.iter().any(|l| l.kind == "gone") {
                continue;
            }
            let mut lines = first.lines;
            lines.extend(first.look);
            let sent = lines.clone();
            // An upload, or a backup plugin at its work.
            grow(&mut site, dice, 2, true);
            let now = seen_by_site(&site);
            let new = plan(&list, &now, Config::Asked, &keeps);
            if new
                .clash
                .or_else(|| spare(&mut lines, &new.lines, &now))
                .is_some()
            {
                refused += 1;
                continue;
            }
            for (was, is) in sent.iter().zip(&lines) {
                assert!(
                    was == is || (was.kind == "gone" && is.kind == "dir"),
                    "{seed}"
                );
            }
            let before = precious(&site, &list);
            let after = done(site.clone(), &list, &lines);
            assert!(all_there(&after, &before), "{seed}: {lines:?}");
            changed += usize::from(!all_there(&done(site, &list, &sent), &before));
        }
        assert!(changed > 50 && refused < 1500, "{changed} {refused}");
    }

    #[test]
    fn a_folder_comes_before_what_is_in_it_however_it_is_written() {
        let outer = B64.encode(b"\xff");
        let (outer, inner) = (format!("b64:{outer}/"), B64.encode(b"\xff/in"));
        let out = changes(&[&format!("b64:{inner}/"), &outer], &[], &[]);
        assert_eq!(out[0], format!("dir {}", outer.trim_end_matches('/')));
        // And it covers what is in it when it goes.
        let out = changes(&[], &[&format!("b64:{inner}/"), &outer], &[]);
        assert_eq!(out, [format!("gone {}", outer.trim_end_matches('/'))]);
    }

    #[test]
    fn an_older_backup_does_not_bring_back_what_an_object_cache_kept() {
        let had = [
            "wp-content/.ht.object-cache.sqlite",
            "wp-content/.ht.object-cache.my-site_2.sqlite",
            "wp-content/.ht.object-cache.x.sqlite-wal",
            "wp-content/.ht.object-cache.sqlite-journal",
            // Not its names, or not its folder: a person has to see these.
            "wp-content/.ht.object-cache.php",
            "wp-content/.ht.object-cache..sqlite",
            "wp-content/.ht.object-cache.a.b.sqlite",
            "wp-content/.ht.object-cache.sqlite.php",
            "wp-content/x/.ht.object-cache.sqlite",
            ".ht.object-cache.sqlite",
        ];
        let want: Vec<_> = had[4..].iter().map(|p| format!("file {p}")).collect();
        assert_eq!(changes(&had, &[], &[]), want);
        let list = |content: &str| List {
            layout: json!({ "folders": { "content": content } }),
            ..Default::default()
        };
        let name = ".ht.object-cache.sqlite";
        assert!(is_cache(&list("app"), "wordpress", &format!("app/{name}")));
        assert!(!is_cache(
            &list("app"),
            "wordpress",
            &format!("wp-content/{name}")
        ));
        assert!(is_cache(&list("../app"), "content", name));
    }

    #[test]
    fn wp_config_is_left_alone_unless_asked_and_the_maintenance_page_always() {
        let (had, there) = (
            ["wp-config.php:5", ".maintenance"],
            ["wp-config.php:6", ".maintenance"],
        );
        assert_eq!(planned(&had, &there, &[], false), (vec![], String::new()));
        assert_eq!(changes(&[], &there, &[]), Vec::<String>::new());
        let (out, _) = planned(&had, &there, &[], true);
        assert_eq!(out, ["file wp-config.php"]);
    }
}
