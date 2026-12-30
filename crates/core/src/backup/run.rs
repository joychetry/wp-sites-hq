// SPDX-License-Identifier: GPL-3.0-or-later
//! Making one backup: list the files, read what changed, read the database, look at the files once more, read back what
//! was written, and only then say there is a backup.
//!
//! Every answer of the site stands alone and is asked for again when it is missing, short or damaged. What the site says
//! about itself is never trusted: not its sizes, its counts or its names.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use rusqlite::params;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::sync::watch;

use super::guess::{self, Cost, Left, Still, Took, Work};
use super::keys::{BackupKey, Kind};
use super::leave::{BigFolder, LeaveOut, Left as LeftOut, Rules, Zips, raw};
use super::notes::{self, Level, Note};
use super::store::{
    self, FileEntry, FolderEntry, LeftFile, List, Missing, PIECE, Record, SiteStore, StoreError,
    TableEntry, Writer,
};
use super::{READ_ALL_EVERY, select};
use crate::Core;
use crate::activity::{Actor, Outcome};
use crate::connect::{Grant, SiteError, plain, site_said};
use crate::net::{self, Retry};
use crate::sites::{OAuthClient, Site};

const LEAST: u64 = 256 * 1024;
/// So many failures without a good answer in between end a backup.
const FAILURES: u32 = 8;
/// How often something that changes under our hands is begun again.
const TRIES: u32 = 3;
/// More than any site has; a hacked one could go on for ever.
const MOST_FILES: usize = 2_000_000;
/// One row can be larger than an answer should be.
const LARGEST_ANSWER: usize = 256 * 1024 * 1024;
/// What a look asks as: nothing that runs has it.
pub(super) const NOBODY: i64 = i64::MIN;
/// So many seconds what a look listed is good for the backup after it.
pub(super) const LISTED_FOR: i64 = 600;
/// One answer never takes so long: the computer slept.
const SLEPT: f64 = 900.0;
const OFFLINE: &str = "This computer is offline. Backups go on when it's back.";
const OLD_PLUGIN: &str =
    "This site's plugin can't make backups yet. Update WP Sites HQ on the site.";

/// Why a run ends without a backup.
pub(super) enum End {
    Stopped,
    Failed(String),
    /// Something on the disk isn't what was written: once more, without what is there.
    Damaged,
    /// The process ends. Nothing is noted, so it goes on at the next start.
    Killed,
    /// A restore can't work on this site, however often it is tried.
    Refused(String),
    /// A restore by hand goes on when a person has done this (`restores.waits`), and what to tell them.
    Wait(&'static str, String),
}

pub(super) type Go<T> = Result<T, End>;
type Key = (String, String);

pub(super) fn failed<T>(why: impl Into<String>) -> Go<T> {
    Err(End::Failed(why.into()))
}

impl From<SiteError> for End {
    fn from(e: SiteError) -> Self {
        End::Failed(e.to_string())
    }
}

/// What went wrong with one request.
enum Fault {
    End(End),
    /// Ask again. `smaller`: for less.
    Again {
        why: String,
        smaller: bool,
        no_answer: bool,
    },
}

/// Asks one site, for as much as it can take.
pub(super) struct Asking {
    core: Arc<Core>,
    id: i64,
    site_id: i64,
    stop: watch::Receiver<bool>,
    size: u64,
    most: u64,
    good: u32,
    failures: u32,
    /// The table or file it is at.
    at: String,
    /// A person is looking at it: few tries, and being offline is an answer too.
    pub(super) quick: bool,
    /// Why a quick one gave up: this computer is offline, or the site's plugin said no.
    pub(super) offline: bool,
    pub(super) refused: bool,
    /// Seconds the last good answer took.
    took: f64,
    /// All answers that were no good.
    bad: u32,
    /// It waited for this computer to be online again.
    paused: bool,
}

pub(super) fn wait_for(failures: u32) -> Duration {
    if cfg!(test) {
        return Duration::from_millis(2);
    }
    Duration::from_secs(2u64.pow(failures.min(6)))
}

impl Asking {
    pub(super) fn new(core: Arc<Core>, id: i64, site_id: i64, stop: watch::Receiver<bool>) -> Self {
        Self {
            core,
            id,
            site_id,
            stop,
            size: PIECE as u64,
            most: PIECE as u64,
            good: 0,
            failures: 0,
            at: String::new(),
            quick: false,
            offline: false,
            refused: false,
            took: 0.0,
            bad: 0,
            paused: false,
        }
    }

    pub(super) fn core(&self) -> &Arc<Core> {
        &self.core
    }

    pub(super) fn id(&self) -> i64 {
        self.id
    }

    /// A person waits for it, and nothing of it is kept.
    fn looks(&self) -> bool {
        self.quick || self.id == NOBODY
    }

    /// The last question has had no good answer yet.
    pub(super) fn failing(&self) -> bool {
        self.failures > 0
    }

    pub(super) fn answered(&mut self) {
        self.failures = 0;
    }

    /// What it is at, for a person who reads why it stopped.
    pub(super) fn at(&mut self, name: &str) {
        self.at = name.into();
    }

    /// From now on nobody stops it: `stay` never says so.
    pub(super) fn unstoppable(&mut self, stay: &watch::Sender<bool>) {
        self.stop = stay.subscribe();
    }

    /// From now on this stops it.
    pub(super) fn stopped_by(&mut self, stop: watch::Receiver<bool>) {
        self.stop = stop;
    }

    pub(super) async fn stopped(&mut self) {
        let _ = self.stop.wait_for(|s| *s).await;
    }

    /// Tests end the app at any of these places.
    pub(super) fn could_die(&self) -> Go<()> {
        #[cfg(test)]
        if let Some(n) = &mut self.core.backups.test.lock().unwrap().die_after {
            *n = n.saturating_sub(1);
            if *n == 0 {
                return Err(End::Killed);
            }
        }
        Ok(())
    }

    /// Whether a request without an answer is the site's doing. If not it has waited a while.
    pub(super) async fn is_online(&mut self, site: &Site, began: Instant) -> Go<bool> {
        if self.core.online(site, began).await {
            self.core.backup_at(self.id, |b| b.message.clear());
            return Ok(true);
        }
        if self.looks() {
            self.offline = true;
            return failed("This computer is offline. Try again when it's back.");
        }
        // Not the site's fault, so it doesn't count.
        self.paused = true;
        self.core
            .backup_at(self.id, |b| (b.message, b.left) = (OFFLINE.into(), None));
        self.sleep(if cfg!(test) {
            Duration::from_millis(20)
        } else {
            Duration::from_secs(20)
        })
        .await?;
        Ok(false)
    }

    pub(super) async fn wait(&mut self) -> Go<()> {
        self.sleep(wait_for(self.failures)).await
    }

    pub(super) fn go(&self) -> Go<()> {
        if *self.stop.borrow() {
            Err(End::Stopped)
        } else {
            Ok(())
        }
    }

    pub(super) async fn sleep(&mut self, how_long: Duration) -> Go<()> {
        tokio::select! {
            _ = self.stop.wait_for(|s| *s) => Err(End::Stopped),
            () = tokio::time::sleep(how_long) => Ok(()),
        }
    }

    fn shrink(&mut self) {
        self.good = 0;
        self.size = (self.size / 2).max(LEAST.min(self.most));
    }

    /// Call a reading tool until it answers. `args` gets the size to ask for, which is also returned.
    pub(super) async fn call(
        &mut self,
        tool: &'static str,
        args: impl Fn(u64) -> Value,
    ) -> Go<(Value, u64)> {
        loop {
            self.go()?;
            let (size, began) = (self.size, Instant::now());
            let (why, smaller, no_answer) = match self.once(tool, args(size)).await {
                Ok(v) => {
                    self.failures = 0;
                    self.took = began.elapsed().as_secs_f64().max(0.001);
                    self.good += 1;
                    if self.good >= 8 {
                        self.good = 0;
                        self.size = (self.size * 2).min(self.most);
                    }
                    return Ok((v, size));
                }
                Err(Fault::End(e)) => return Err(e),
                Err(Fault::Again {
                    why,
                    smaller,
                    no_answer,
                }) => (why, smaller, no_answer),
            };
            if no_answer {
                let site = self.core.site(self.site_id)?;
                if !self.is_online(&site, began).await? {
                    continue;
                }
            }
            self.failed(&why)?;
            if smaller {
                self.shrink();
            }
            self.wait().await?;
        }
    }

    /// Count a failure; too many in a row end it.
    pub(super) fn failed(&mut self, why: &str) -> Go<()> {
        self.failures += 1;
        self.bad += 1;
        if self.failures < if self.quick { 3 } else { FAILURES } {
            return Ok(());
        }
        failed(match self.at.as_str() {
            "" => why.to_owned(),
            at => format!("{} It stopped at {at}.", why.trim_end()),
        })
    }

    async fn once(&mut self, tool: &'static str, args: Value) -> Result<Value, Fault> {
        let (core, id) = (self.core.clone(), self.site_id);
        // A task of its own: stopping leaves it, but never cuts a renewal of the sign-in short, which would end it.
        let task = tokio::spawn(async move {
            let _work = core.working().await;
            let site = core.site(id)?;
            let params = json!({ "name": tool, "arguments": args });
            core.mcp_reply(&site, Grant::Operator, "tools/call", params, Retry::Write)
                .await
        });
        let (mut task, looks) = (task, self.looks());
        let got = tokio::select! {
            _ = self.stop.wait_for(|s| *s) => {
                if looks {
                    tokio::spawn(give_up(self.core.clone(), id, task));
                }
                return Err(Fault::End(End::Stopped));
            }
            r = &mut task => r.map_err(|_| Fault::End(End::Killed))?,
        };
        let reply = match got {
            Ok(r) => r,
            Err(SiteError::NoAnswer(m)) => {
                return Err(Fault::Again {
                    why: m.into(),
                    smaller: true,
                    no_answer: true,
                });
            }
            Err(e) => return Err(Fault::End(e.into())),
        };
        let mut said: Value = reply.json().unwrap_or_default();
        if said["result"].is_object() {
            let result = said["result"].take();
            let code = result["structuredContent"]["code"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            return match self.core.tool_output(self.site_id, result) {
                Ok(v) if v.is_object() => Ok(v),
                Ok(_) => Err(again(
                    "The site's answer wasn't one WP Sites HQ could read.",
                )),
                // The database may only be busy.
                Err(e) if code == "cm_backup_database" => Err(again(&e.to_string())),
                Err(e) => {
                    self.refused = true;
                    Err(Fault::End(refused(e.to_string())))
                }
            };
        }
        if let Some(m) = said["error"]["message"].as_str() {
            self.refused = true;
            return Err(Fault::End(refused(site_said(m))));
        }
        Err(again(&net::why_not(&reply)))
    }

    /// Every page of every root.
    pub(super) async fn list(&mut self, roots: &[String]) -> Go<Listing> {
        let mut out = Listing::default();
        for root in roots {
            let mut after: Option<String> = None;
            loop {
                let args = |_| json!({ "root": root, "after": after, "limit": 2000 });
                let (page, _) = self.call("backup-list-files", args).await?;
                let next = out.take(root, &page, after.as_deref())?;
                let n = out.files.len() as u64;
                if self.id == NOBODY {
                    let mut looks = self.core.backups.looks.lock().unwrap();
                    // Not the one after it.
                    if !*self.stop.borrow()
                        && let Some(l) = looks.get_mut(&self.site_id)
                    {
                        l.files = n;
                    }
                }
                self.core.backup_at(self.id, |b| b.done = n);
                match next {
                    None => break,
                    next => after = next,
                }
            }
        }
        Ok(out)
    }
}

/// End a task that asks a site, so that it doesn't take a place from what a person wants now. Never in the middle of a
/// renewal of the sign-in: that would end the sign-in.
pub(super) async fn give_up<T>(core: Arc<Core>, site: i64, task: tokio::task::JoinHandle<T>) {
    let locks = [Grant::Operator, Grant::Agent].map(|g| core.refresh_lock(site, g));
    let _still = (locks[0].lock().await, locks[1].lock().await);
    task.abort();
    let _ = task.await;
}

/// The site's own no, which asking again doesn't change.
fn refused(m: String) -> End {
    let unknown = m.to_ascii_lowercase().contains("unknown tool");
    End::Failed(if unknown { OLD_PLUGIN.into() } else { m })
}

fn again(why: &str) -> Fault {
    Fault::Again {
        why: why.into(),
        smaller: true,
        no_answer: false,
    }
}

pub(super) fn rows(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().map(Vec::as_slice).unwrap_or_default().iter()
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}

fn missing(v: &Value, what: &str, root: Option<&str>) -> Missing {
    Missing {
        what: v["what"].as_str().unwrap_or(what).to_owned(),
        root: v["root"].as_str().or(root).map(String::from),
        path: text(&v["path"]),
        why: text(&v["why"]),
    }
}

/// The content of a part, if it is what the site hashed and no more than was asked for.
fn unpack(part: &Value, most: usize) -> Option<Vec<u8>> {
    let mut data = B64.decode(part["data"].as_str()?).ok()?;
    if part["gz"] == true {
        let mut plain = Vec::new();
        let mut gz = flate2::read::GzDecoder::new(&data[..]).take(most as u64 + 1);
        gz.read_to_end(&mut plain).ok()?;
        data = plain;
    }
    let same = part["sha256"].as_str() == Some(&super::keys::hex(&Sha256::digest(&data)));
    (same && data.len() <= most).then_some(data)
}

#[derive(Default)]
pub(super) struct Listing {
    pub(super) files: Vec<FileEntry>,
    pub(super) folders: Vec<FolderEntry>,
    pub(super) problems: Vec<Missing>,
    /// The site's clock at the first page.
    since: i64,
}

impl Listing {
    /// One page of a root, and where the next one begins.
    pub(super) fn take(
        &mut self,
        root: &str,
        page: &Value,
        after: Option<&str>,
    ) -> Go<Option<String>> {
        let time = page["time"].as_i64().unwrap_or(0);
        self.since = if self.since == 0 {
            time
        } else {
            self.since.min(time)
        };
        for f in rows(&page["files"]) {
            self.files.push(FileEntry {
                root: root.into(),
                path: text(&f["path"]),
                size: f["size"].as_u64().unwrap_or(0),
                mtime: f["mtime"].as_i64().unwrap_or(0),
                ctime: f["ctime"].as_i64().unwrap_or(0),
                mode: f["mode"].as_u64().unwrap_or(0) as u32,
                ..Default::default()
            });
        }
        for f in rows(&page["folders"]) {
            self.folders.push(FolderEntry {
                root: root.into(),
                path: text(&f["path"]),
                mode: f["mode"].as_u64().unwrap_or(0) as u32,
            });
        }
        self.problems
            .extend(rows(&page["problems"]).map(|p| missing(p, "file", Some(root))));
        if self.files.len() + self.folders.len() + self.problems.len() > MOST_FILES {
            return failed(
                "This site lists more than two million files, which is more than a backup can hold.",
            );
        }
        match page["next"].as_str() {
            Some(next) if after == Some(next) => failed("The site's list of files doesn't get on."),
            next => Ok(next.map(String::from)),
        }
    }

    /// Take out what the lists leave out, and say what that was. Of a folder on them only a problem with the folder itself
    /// is still worth a word: that it is a link, for instance.
    fn sift(&mut self, rules: &Rules) -> Vec<LeftFile> {
        if rules.is_empty() {
            return vec![];
        }
        let mut left = vec![];
        self.files.retain(|f| {
            let out = rules.why(&f.root, &raw(&f.path)).is_some();
            if out {
                left.push(LeftFile {
                    root: f.root.clone(),
                    path: f.path.clone(),
                    size: f.size,
                });
            }
            !out
        });
        let out = |root: &str, path: &[u8]| rules.folder(root, path).is_some();
        self.folders.retain(|f| !out(&f.root, &raw(&f.path)));
        self.problems.retain(|p| {
            let (root, path) = (p.root.as_deref().unwrap_or_default(), raw(&p.path));
            path.is_empty() || !out(root, super::leave::parent(&path))
        });
        left
    }

    /// Changed so lately that its times can't show another change.
    fn fresh(&self, ctime: i64) -> bool {
        ctime >= self.since - 1
    }
}

/// What a look before a backup found. The backup reads by it what it would by a list of its own: what changed, came or
/// went since then is in the second list, which every backup makes at its end and which alone says what is in it.
#[derive(Clone)]
pub(super) struct Listed {
    pub(super) site_id: i64,
    /// Where and as whom it was asked.
    url: String,
    oauth: Option<OAuthClient>,
    roots: Vec<String>,
    list: Arc<Listing>,
    seconds: f64,
    at: i64,
    /// What the site said of itself, and how long its answers took: with these a look for other lists asks nothing.
    start: Start,
    pace: Pace,
}

impl Listed {
    fn fits(&self, site: &Site, roots: &[String], now: i64) -> bool {
        self.url == site.url
            && self.oauth == site.oauth
            && self.roots == roots
            && (0..=LISTED_FOR).contains(&(now - self.at))
    }
}

/// What the first step of a site's first backup shows.
#[derive(Debug, Serialize)]
pub struct Look {
    pub files: u64,
    pub bytes: u64,
    pub tables: u64,
    /// The fewest and the most seconds the first one may take.
    pub least: u64,
    pub most: u64,
    /// Under 100 KB a second.
    pub slow: bool,
    /// Over 20 GB.
    pub big: bool,
    pub left_out: Vec<Note>,
    pub free: Option<u64>,
    /// The lists that count for this backup, and what they leave out.
    pub leave_out: LeaveOut,
    pub left: LeftOut,
    /// It goes on with one that isn't finished, so with the lists that one was begun with, whatever they are now.
    pub goes_on: bool,
    /// The largest folders that are in it and don't have to be.
    pub biggest: Vec<BigFolder>,
    /// How many `.zip` files are in the site's uploads, and how large they are, `.zip` on the lists or not. Those in a folder
    /// that is left out aren't counted.
    pub zips: u64,
    pub zip_bytes: u64,
}

impl Core {
    /// What a backup of this site would hold and about how long it takes. Stores nothing.
    pub async fn look_at_backup(self: &Arc<Self>, site_id: i64) -> Result<Look, SiteError> {
        let site = self.site(site_id)?;
        if site.mode != crate::sites::Mode::ClassicMonks {
            return Err(plain(super::NEEDS_PLUGIN));
        }
        let stop = self.begin_look(site_id);
        let mut ask = Asking::new(self.clone(), NOBODY, site_id, stop);
        let (lists, _) = self.lists_for(site_id)?;
        let look = async {
            let start = Start::ask(&mut ask).await?;
            let began = Instant::now();
            let list = Arc::new(ask.list(&start.roots).await?);
            let seconds = began.elapsed().as_secs_f64();
            ask.go()?;
            let mut found = Listed {
                site_id,
                url: site.url.clone(),
                oauth: site.oauth.clone(),
                roots: start.roots.clone(),
                list,
                seconds,
                at: self.now(),
                start,
                pace: Pace::default(),
            };
            // A backup that is started now can use what there is so far.
            *self.backups.listed.lock().unwrap() = Some(found.clone());
            found.pace = ask.pace(&found, &lists).await?;
            let mut kept = self.backups.listed.lock().unwrap();
            if let Some(l) = kept.as_mut().filter(|l| Arc::ptr_eq(&l.list, &found.list)) {
                l.pace = found.pace;
            }
            Go::Ok(found)
        }
        .await;
        let found = look.map_err(|e| match e {
            End::Failed(m) => plain(m),
            _ => plain("Stopped."),
        })?;
        self.look_of(&found)
    }

    /// The same look with the lists as they are now, from what it found a moment ago. The site isn't asked anything.
    pub fn look_again(&self, site_id: i64) -> Result<Look, SiteError> {
        let site = self.site(site_id)?;
        let found = self.backups.listed.lock().unwrap().clone();
        let found = found.filter(|l| l.site_id == site_id && l.pace.done);
        match found.filter(|l| l.fits(&site, &l.roots, self.now())) {
            Some(l) => self.look_of(&l),
            None => Err(plain("That look at the site is too old. Look at it again.")),
        }
    }

    /// What the next backup of a site leaves out, and whether it goes on with one that has its own.
    fn lists_for(&self, site_id: i64) -> Result<(LeaveOut, bool), SiteError> {
        let (root, _) = self.backup_root()?;
        Ok(match self.unfinished(site_id, &root)? {
            Some(b) => (b.leave_out, true),
            None => (self.db(|c| super::lists_of(c, site_id))?, false),
        })
    }

    fn look_of(&self, found: &Listed) -> Result<Look, SiteError> {
        let (lists, goes_on) = self.lists_for(found.site_id)?;
        let start = &found.start;
        let rules = start.rules(&lists);
        let (mut left, mut have) = (vec![], vec![]);
        for f in &found.list.files {
            let of = (&*f.root, &*f.path, f.size);
            match rules.why(&f.root, &raw(&f.path)) {
                Some(_) => left.push(of),
                None => have.push(of),
            }
        }
        let bytes = have.iter().map(|f| f.2).sum::<u64>() + start.bytes();
        let mut out = found.list.problems.clone();
        out.extend(start.left_out.iter().cloned());
        let (least, most) = found.range(&rules);
        let (root, _) = self.backup_root()?;
        let all = left.iter().chain(&have).copied();
        let zips = rules.zips(all, &start.said["layout"], &start.said["roots"]);
        Ok(Look {
            files: have.len() as u64,
            bytes,
            tables: start.tables.len() as u64,
            least,
            most,
            slow: found.pace.speed < 100_000.0 && bytes > PIECE as u64,
            big: bytes > 20 * 1024 * 1024 * 1024,
            left_out: notes::grouped(&out),
            free: store::free(if root.exists() { &root } else { &self.home }),
            left: rules.count(left.into_iter()),
            biggest: rules.biggest(have.into_iter()),
            leave_out: lists,
            goes_on,
            zips: zips.files,
            zip_bytes: zips.bytes,
        })
    }
}

/// How quick a site is, by a few of its answers.
#[derive(Default, Clone, Copy)]
struct Pace {
    cost: Cost,
    /// Seconds for a byte of rows.
    row: f64,
    /// Bytes a second of its quickest answer.
    speed: f64,
    /// So much is asked for at once.
    size: u64,
    /// Every answer was a good one.
    steady: bool,
    done: bool,
}

impl Listed {
    /// The files a first backup reads.
    fn want(&self, rules: &Rules) -> VecDeque<Want> {
        let files = self.list.files.iter();
        let files = files.filter(|f| rules.why(&f.root, &raw(&f.path)).is_none());
        files.map(|f| Want::new(f.clone(), 0)).collect()
    }

    /// The fewest and the most seconds a first backup may take.
    fn range(&self, rules: &Rules) -> (u64, u64) {
        let (want, rows) = (self.want(rules), self.start.bytes() as f64);
        let work = Work {
            files: want.len() as f64,
            bytes: want.iter().map(Want::left).sum::<u64>() as f64,
            rows,
            row_answers: (rows / self.pace.size.max(1) as f64).ceil(),
            // The backup takes over the list of this look, and makes another at its end.
            listing: self.seconds,
            limit: self.start.said["limits"]["seconds"].as_f64().unwrap_or(0.0),
            answers: requests(want, self.pace.size.max(1)).0,
        };
        guess::range(&work, &self.pace.cost, self.pace.row, self.pace.steady)
    }
}

impl Asking {
    /// Asks four things at the most: next to nothing, many small files, few large ones, and rows.
    async fn pace(&mut self, found: &Listed, lists: &LeaveOut) -> Go<Pace> {
        let want = found.want(&found.start.rules(lists));
        let tiny = want.iter().map(|w| &w.f).min_by_key(|f| f.size).map(|f| {
            json!({ "items": [{ "root": f.root, "path": f.path, "offset": 0, "length": f.size.min(self.size) }] })
        });
        let (_, small, large) = requests(want, self.size);
        // A site without files has no such answer: a list takes at least one.
        let mut least = Took {
            seconds: found.seconds,
            ..Default::default()
        };
        if let Some(tiny) = tiny {
            least = self.sample("backup-read-files", tiny).await?;
        }
        let mut each = [least; 2];
        for (n, ask) in [small, large].into_iter().enumerate() {
            if !ask.is_null() {
                each[n] = self.sample("backup-read-files", ask).await?;
            }
        }
        let cost = Cost::of(least, each[0], each[1]);
        let biggest = (found.start.tables.iter()).max_by_key(|t| t["bytes"].as_u64());
        let row = match biggest {
            Some(t) => {
                let ask =
                    json!({ "tables": [{ "name": t["name"], "after": null }], "bytes": self.size });
                let t = self.sample("backup-read-rows", ask).await?;
                (t.seconds - cost.answer).max(0.0) / t.bytes.max(1.0)
            }
            None => 0.0,
        };
        Ok(Pace {
            cost,
            row,
            speed: each[1].bytes / each[1].seconds,
            size: self.size,
            steady: self.bad == 0,
            done: true,
        })
    }

    /// One answer, for the time it takes.
    async fn sample(&mut self, tool: &'static str, args: Value) -> Go<Took> {
        let (got, _) = self.call(tool, |_| args.clone()).await?;
        let parts = || rows(&got["parts"]);
        let bytes = parts().filter_map(|p| {
            let packed = p["length"].as_u64();
            packed.or_else(|| unpack(p, LARGEST_ANSWER).map(|d| d.len() as u64))
        });
        Ok(Took {
            seconds: self.took,
            files: parts().count() as f64,
            bytes: bytes.sum::<u64>() as f64,
        })
    }
}

/// The site's `backup-start`.
#[derive(Clone)]
pub(super) struct Start {
    pub(super) said: Value,
    pub(super) roots: Vec<String>,
    pub(super) tables: Vec<Value>,
    left_out: Vec<Missing>,
}

impl Start {
    /// From the file of a restore by hand.
    pub(super) fn by_hand(said: Value, roots: Vec<String>, tables: Vec<Value>) -> Self {
        Self {
            said,
            roots,
            tables,
            left_out: vec![],
        }
    }

    pub(super) async fn ask(ask: &mut Asking) -> Go<Self> {
        let (said, _) = ask
            .call("backup-start", |_| json!({ "note": "WP Sites HQ" }))
            .await?;
        let roots: Vec<String> = rows(&said["roots"]).map(|r| text(&r["id"])).collect();
        if roots.is_empty() || said["tables"].as_array().is_none() {
            return failed(OLD_PLUGIN);
        }
        let chunk = said["limits"]["chunk"].as_u64().unwrap_or(LEAST);
        ask.most = chunk.clamp(1024, PIECE as u64);
        ask.size = ask.most;
        Ok(Self {
            roots,
            tables: rows(&said["tables"]).cloned().collect(),
            left_out: rows(&said["left_out"])
                .map(|m| missing(m, "file", None))
                .collect(),
            said,
        })
    }

    fn rules(&self, lists: &LeaveOut) -> Rules {
        Rules::of(lists, &[&self.said["layout"]], &self.said["roots"])
    }

    fn bytes(&self) -> u64 {
        self.tables.iter().filter_map(|t| t["bytes"].as_u64()).sum()
    }
}

/// A file still to be read.
pub(super) struct Want {
    f: FileEntry,
    at: u64,
    tries: u32,
    moving: bool,
}

impl Want {
    /// `at`: what is here of it already.
    pub(super) fn new(f: FileEntry, at: u64) -> Self {
        Self {
            f,
            at,
            tries: 0,
            moving: false,
        }
    }

    fn left(&self) -> u64 {
        self.f.size.saturating_sub(self.at)
    }
}

/// How much of each file the next request asks for: as many whole ones as fit, or a part of one that doesn't.
fn lengths(want: &VecDeque<Want>, size: u64) -> Vec<u64> {
    let (mut left, mut lengths) = (size, vec![]);
    for w in want.iter().take(500) {
        let rest = w.left();
        if rest > left && !lengths.is_empty() {
            break;
        }
        let length = rest.min(left);
        left -= length;
        lengths.push(length);
    }
    lengths
}

/// The next request.
fn items(want: &VecDeque<Want>, size: u64) -> (Vec<u64>, Value) {
    let lengths = lengths(want, size);
    let items = want.iter().zip(&lengths).map(|(w, length)| {
        json!({ "root": w.f.root, "path": w.f.path, "offset": w.at, "length": length })
    });
    let items = json!({ "items": items.collect::<Vec<_>>() });
    (lengths, items)
}

/// How many requests a backup makes for these files, the one with the most files and the one with the largest.
pub(super) fn requests(mut want: VecDeque<Want>, size: u64) -> (f64, Value, Value) {
    let (mut answers, mut most, mut largest) = (0.0, 0, 0);
    let (mut small, mut large) = (Value::Null, Value::Null);
    while !want.is_empty() {
        let lengths = lengths(&want, size);
        let each = lengths.iter().sum::<u64>() / lengths.len() as u64;
        if lengths.len() > most {
            (most, small) = (lengths.len(), items(&want, size).1);
        }
        if each > largest {
            (largest, large) = (each, items(&want, size).1);
        }
        for length in lengths {
            let w = want.front_mut().expect("one for each length");
            w.at += length;
            if w.left() == 0 {
                want.pop_front();
            }
        }
        answers += 1.0;
    }
    (answers, small, large)
}

/// A table still to be read.
struct Rest {
    t: TableEntry,
    tries: u32,
    restarts: u32,
}

pub(super) struct Run {
    ask: Asking,
    list_name: String,
    /// The tables here are this run's own, however long they take, and not what one before it left.
    own_tables: bool,
    key: Arc<BackupKey>,
    root: PathBuf,
    /// Why a file the site lists isn't here.
    lost: HashMap<Key, String>,
    /// Tables that went away.
    gone: Vec<String>,
    done: u64,
    /// Answers in a row without anything of use.
    idle: u32,
    /// From a look just before it.
    pub(super) listed: Option<Listed>,
    left: Left,
    still: Still,
}

impl Run {
    pub(super) fn new(
        core: Arc<Core>,
        id: i64,
        site_id: i64,
        list_name: String,
        key: Arc<BackupKey>,
        root: PathBuf,
        stop: watch::Receiver<bool>,
    ) -> Self {
        Self {
            ask: Asking::new(core, id, site_id, stop),
            list_name,
            own_tables: false,
            key,
            root,
            lost: HashMap::new(),
            gone: vec![],
            done: 0,
            idle: 0,
            listed: None,
            left: Left::default(),
            still: Still::default(),
        }
    }

    fn core(&self) -> &Arc<Core> {
        &self.ask.core
    }

    pub(super) async fn go(mut self) {
        let (core, id, site) = (self.core().clone(), self.ask.id, self.ask.site_id);
        let what = match core.backup_row(id).map(|b| b.why).as_deref() {
            Ok("schedule") => "Made a backup on its schedule",
            Ok("update") => "Made a backup before an update",
            _ => "Made a backup",
        };
        let end = match self.attempt(false).await {
            // Something in the folder changed since it was written. What this run wrote is thrown away, and what older
            // backups hold is read before it is used again.
            Err(End::Damaged) => match self.attempt(true).await {
                Err(End::Damaged) => failed(
                    "The disk gave back something else than was written to it. It may be failing.",
                ),
                r => r,
            },
            r => r,
        };
        let (state, message, outcome) = match end {
            Err(End::Killed) => return,
            Ok("complete") => {
                core.record(Actor::Human, Some(site), what, Outcome::Done, "");
                core.backup_over(site, "complete");
                return;
            }
            Ok(_) => {
                let detail = "It isn't complete: Backups says what is missing.";
                core.record(Actor::Human, Some(site), what, Outcome::Failed, detail);
                core.backup_over(site, "incomplete");
                return;
            }
            Err(End::Stopped) => ("stopped", String::new(), None),
            Err(End::Failed(m) | End::Refused(m)) => ("failed", m, Some(Outcome::Failed)),
            Err(End::Damaged | End::Wait(..)) => unreachable!("handled above, or a restore's"),
        };
        let _ = core.backup_ended(id, state, &message);
        if let Some(outcome) = outcome {
            core.record(Actor::Human, Some(site), what, outcome, &message);
        }
        core.backup_over(site, state);
    }

    /// An error of the disk, told apart from a disk that isn't there any more.
    fn broke(&self, e: StoreError) -> End {
        match e {
            StoreError::Io(_) | StoreError::Held if !store::root_ready(&self.root) => {
                End::Failed(StoreError::Gone(self.root.display().to_string()).to_string())
            }
            StoreError::Damaged => End::Damaged,
            StoreError::Stopped => End::Stopped,
            StoreError::Full => End::Failed(format!(
                "{} Make room, then try again: it goes on where it was.",
                StoreError::Full
            )),
            e => End::Failed(e.to_string()),
        }
    }

    fn save(&self, w: &mut Writer, records: Vec<Record>) -> Go<()> {
        w.save(records).map_err(|e| self.broke(e))?;
        self.ask.could_die()
    }

    fn step(&self, doing: &'static str, total: u64) {
        self.core().backup_at(self.ask.id, |b| {
            (b.doing, b.done, b.total) = (doing, 0, total);
            b.message.clear();
        });
    }

    fn add(&mut self, bytes: usize) {
        self.done += bytes as u64;
        let done = self.done;
        self.core().backup_at(self.ask.id, |b| {
            (b.done, b.total) = (done, b.total.max(done))
        });
    }

    /// Say how long it still takes, after `seconds` of work.
    fn tell_left(&mut self, seconds: f64) {
        if std::mem::take(&mut self.ask.paused) || seconds > SLEPT {
            self.left.anew();
        }
        let left = self.left.after(seconds, &self.still);
        self.core().backup_at(self.ask.id, |b| b.left = left);
    }

    async fn attempt(&mut self, careful: bool) -> Go<&'static str> {
        let core = self.core().clone();
        let (id, site_id) = (self.ask.id, self.ask.site_id);
        let mut stop = self.ask.stop.clone();
        let mut stopped = async || {
            let _ = stop.wait_for(|s| *s).await;
        };
        // Two sites at a time, and never while something changes this one.
        let say = |m: &str| core.backup_at(id, |b| b.message = m.into());
        say("Two other backups are running. This one waits for its turn.");
        let _turn = tokio::select! {
            _ = stopped() => return Err(End::Stopped),
            t = core.backups.turns.acquire() => t.expect("never closed"),
        };
        say("Something else is changing this site. The backup starts after it.");
        let lock = core.site_lock(site_id);
        let _site_lock = tokio::select! {
            _ = stopped() => return Err(End::Stopped),
            l = lock.lock() => l,
        };
        let site = core.site(site_id)?;
        self.step("start", 0);
        let start = Start::ask(&mut self.ask).await?;

        // The folder this site has here already, whatever it was called when that was made.
        let used = core.db(|c| {
            let sql = "site_id = ?1 AND site_url = ?2 AND folder <> ''";
            select(c, sql, params![site_id, site.url])
        })?;
        let used = used.into_iter().map(|b| PathBuf::from(b.folder));
        let mut mine = None;
        for d in used.filter(|d| d.parent() == Some(&*self.root)) {
            if store::is_of(&d, &site.url, &self.key).map_err(|e| self.broke(e))? {
                mine = Some(d);
                break;
            }
        }
        let dir = match mine {
            Some(d) => d,
            None => store::make_site(&self.root, &site.name, site_id, &site.url, &self.key)
                .map_err(|e| self.broke(e))?,
        };
        let folder = dir.display().to_string();
        core.db(|c| {
            c.execute(
                "UPDATE backups SET folder = ?2 WHERE id = ?1",
                params![id, folder],
            )
        })?;
        core.backup_at(id, |b| b.folder = folder.clone());
        let before = core.db(|c| {
            let sql = "folder = ?1 AND id != ?2 AND state IN ('complete', 'incomplete')";
            select(c, sql, params![folder, id])
        })?;
        let previous = before.iter().find(|b| b.state == "complete" && !b.damaged);
        let careful = careful || before.iter().any(|b| b.damaged);
        // A damaged one says nothing about its parts, nor does a time that is still to come.
        let now = core.now();
        let read = before.iter().filter(|b| !b.damaged).filter_map(|b| {
            let at = b.checked_at.filter(|at| *at <= now)?;
            Some((b.list.clone(), at))
        });
        let read = read.collect();
        let me = core.backup_me()?;
        let open = || SiteStore::open(&dir, self.key.clone(), &me);
        let begin = |s| {
            Writer::begin(
                s,
                &self.list_name,
                previous.map(|b| b.list.as_str()),
                careful,
                &read,
            )
        };
        let mut w = open().and_then(begin).map_err(|e| self.broke(e))?;
        #[cfg(test)]
        {
            w.room = core.backups.test.lock().unwrap().room;
        }

        self.step("list", 0);
        let listed = self.listed.take();
        let listed = listed.filter(|l| l.fits(&site, &start.roots, core.now()));
        let first = match listed {
            Some(l) => {
                self.left.listing = l.seconds;
                l.list
            }
            None => {
                let began = Instant::now();
                let list = self.ask.list(&start.roots).await?;
                self.left.listing = began.elapsed().as_secs_f64();
                Arc::new(list)
            }
        };
        let lists = core.backup_row(id)?.leave_out;
        let rules = start.rules(&lists);
        let want = self.wanted(&mut w, &first, &rules)?;
        self.room_for(&w, &want, &start)?;
        let bytes = want.iter().map(Want::left).sum::<u64>() + start.bytes();
        self.step("files", bytes);
        self.still = Still {
            files: want.len() as f64,
            bytes: bytes.saturating_sub(start.bytes()) as f64,
            tables: start.tables.len() as f64,
            rows: start.bytes() as f64,
            back: bytes as f64,
        };
        self.read_files(&mut w, want, &first).await?;
        drop(first);
        self.core().backup_at(id, |b| b.doing = "rows");
        self.start_over_if_old(&mut w, &start).await?;
        self.read_tables(&mut w, &start).await?;
        // The database names files that came while it was read.
        self.step("again", 0);
        let mut second = self.ask.list(&start.roots).await?;
        let left = second.sift(&rules);
        // The site's own clock, which only ever keeps this app from deleting something.
        let odd = (second.since - core.now()).abs() > super::DAY;
        let want = self.wanted(&mut w, &second, &rules)?;
        self.done = 0;
        let bytes = want.iter().map(Want::left).sum();
        self.step("again", bytes);
        self.left.listing = 0.0;
        self.still = Still {
            files: want.len() as f64,
            bytes: bytes as f64,
            back: self.still.back + bytes as f64,
            ..Default::default()
        };
        self.tell_left(0.0);
        self.read_files(&mut w, want, &second).await?;

        let mut list = self.list(&w, &site, start, second);
        list.odd_clock = odd;
        (list.leave_out, list.left) = (lists, left);
        self.finish(w, list, id).await
    }

    /// The files that aren't here yet as they are on the site, but for those that stay out.
    fn wanted(&self, w: &mut Writer, l: &Listing, rules: &Rules) -> Go<VecDeque<Want>> {
        let mut want = VecDeque::new();
        for f in &l.files {
            if rules.why(&f.root, &raw(&f.path)).is_some() {
                continue;
            }
            if !w.unchanged(f).map_err(|e| self.broke(e))? {
                want.push_back(Want::new(f.clone(), w.begun(f)));
            }
        }
        Ok(want)
    }

    fn room_for(&self, w: &Writer, want: &VecDeque<Want>, start: &Start) -> Go<()> {
        let tables: u64 = start
            .tables
            .iter()
            .filter(|t| {
                !w.tables
                    .get(t["name"].as_str().unwrap_or_default())
                    .is_some_and(|t| t.done)
            })
            .filter_map(|t| t["bytes"].as_u64())
            .sum();
        let need = want.iter().map(Want::left).sum::<u64>() + tables + store::RESERVE;
        match store::free(&self.root) {
            Some(free) if free < need => failed(format!(
                "The disk with the backup folder has {} free. This backup needs up to {}.",
                bytes_text(free),
                bytes_text(need)
            )),
            _ => Ok(()),
        }
    }

    async fn read_files(
        &mut self,
        w: &mut Writer,
        mut want: VecDeque<Want>,
        l: &Listing,
    ) -> Go<()> {
        while let Some(next) = want.front() {
            let (began, before) = (Instant::now(), want.len());
            self.ask.at = next.f.path.clone();
            let (got, size) = self
                .ask
                .call("backup-read-files", |size| items(&want, size).1)
                .await?;
            let lengths = items(&want, size).0;
            let (mut records, mut later, mut got_on, mut bytes) = (vec![], vec![], false, 0);
            for (part, length) in rows(&got["parts"]).zip(&lengths) {
                let x = want.front().expect("one for each length");
                let asked = (Some(x.f.root.as_str()), Some(x.f.path.as_str()), Some(x.at));
                // Answers come in the order asked; what is missing is asked for again.
                if (
                    part["root"].as_str(),
                    part["path"].as_str(),
                    part["offset"].as_u64(),
                ) != asked
                {
                    break;
                }
                let mut x = want.pop_front().expect("the same");
                let key = (x.f.root.clone(), x.f.path.clone());
                if let Some(e) = part["error"].as_str() {
                    // Listed twice and never there isn't one that was just deleted.
                    let why = match e {
                        "missing" if !self.lost.contains_key(&key) => "vanished",
                        _ => "unreadable",
                    };
                    self.lost.insert(key, why.into());
                    got_on = true;
                    continue;
                }
                let Some(data) = unpack(part, *length as usize) else {
                    later.push(x);
                    break;
                };
                let said = |k: &str| part[k].as_i64().unwrap_or(0);
                let (whole, times) = (
                    part["size"].as_u64().unwrap_or(0),
                    (said("mtime"), said("ctime")),
                );
                let same = (whole, times) == (x.f.size, (x.f.mtime, x.f.ctime));
                if !same && x.at > 0 && !x.moving {
                    x.tries += 1;
                    x.at = 0;
                    // It changes faster than it can be read: kept as it comes, and named.
                    x.moving = x.tries >= TRIES;
                    (x.f.size, x.f.mtime, x.f.ctime) = (whole, times.0, times.1);
                    got_on = true;
                    later.push(x);
                    continue;
                }
                if x.at == 0 && !x.moving {
                    (x.f.size, x.f.mtime, x.f.ctime) = (whole, times.0, times.1);
                }
                let end = x.at + data.len() as u64;
                // One that grows for ever ends where it did when it was begun.
                let last = end >= x.f.size || (x.moving && data.is_empty());
                if data.is_empty() && !last {
                    later.push(x);
                    break;
                }
                let mut pieces = vec![];
                for c in data.chunks(PIECE) {
                    pieces.push(w.put(Kind::File, c).map_err(|e| self.broke(e))?);
                }
                let mut file = FileEntry {
                    pieces,
                    fresh: l.fresh(x.f.ctime),
                    moving: x.moving,
                    ..x.f.clone()
                };
                if last {
                    file.size = end;
                    self.lost.remove(&key);
                }
                records.push(Record::Part {
                    file,
                    at: x.at,
                    last,
                });
                (x.at, got_on) = (end, true);
                bytes += data.len();
                if !last {
                    later.push(x);
                }
            }
            later.into_iter().rev().for_each(|x| want.push_front(x));
            if !records.is_empty() {
                self.save(w, records)?;
            }
            self.add(bytes);
            self.got_on(got_on).await?;
            let took = Took {
                seconds: began.elapsed().as_secs_f64(),
                files: before.saturating_sub(want.len()).max(1) as f64,
                bytes: bytes as f64,
            };
            self.left.files.add(took);
            self.still.files = want.len() as f64;
            self.still.bytes = (self.still.bytes - took.bytes).max(0.0);
            self.tell_left(took.seconds);
        }
        Ok(())
    }

    /// An answer with nothing of use in it counts as a failure.
    async fn got_on(&mut self, yes: bool) -> Go<()> {
        if yes {
            self.idle = 0;
            return Ok(());
        }
        // `call` took it for a good one, so it is counted here.
        self.idle += 1;
        self.ask.failures = self.idle - 1;
        self.ask
            .failed("The site's answers didn't have what was asked for.")?;
        self.ask.shrink();
        self.ask.sleep(wait_for(self.idle)).await
    }

    /// Tables a run before this one began too long ago would be of another time of day than the rest. Asked once, right
    /// before the tables go on, as the files may have taken long. By the site's clock alone, which dates the tables too.
    async fn start_over_if_old(&mut self, w: &mut Writer, start: &Start) -> Go<()> {
        if std::mem::replace(&mut self.own_tables, true) {
            return Ok(());
        }
        let Some(from) = w.tables.values().map(|t| t.from).min() else {
            return Ok(());
        };
        let args = |_| json!({ "root": start.roots[0], "after": null, "limit": 1 });
        let (page, _) = self.ask.call("backup-list-files", args).await?;
        let now = page["time"].as_i64().unwrap_or(0);
        // Also when the clock was set back since.
        if !(0..=super::TABLES_GO_ON_FOR).contains(&(now - from)) {
            self.save(w, vec![Record::NoTable(None)])?;
        }
        Ok(())
    }

    async fn read_tables(&mut self, w: &mut Writer, start: &Start) -> Go<()> {
        let mut rest: VecDeque<Rest> = VecDeque::new();
        for t in &start.tables {
            let name = text(&t["name"]);
            let mut entry = TableEntry {
                engine: text(&t["engine"]),
                paged: text(&t["paged"]),
                snapshot: t["snapshot"] == true,
                bytes: t["bytes"].as_u64().unwrap_or(0),
                name,
                ..Default::default()
            };
            if let Some(have) = w.tables.get(&entry.name) {
                if have.done && have.error.is_none() {
                    continue;
                }
                if have.error.is_none() {
                    entry.next.clone_from(&have.next);
                }
            }
            rest.push_back(Rest {
                t: entry,
                tries: 0,
                restarts: 0,
            });
        }
        while let Some(first) = rest.front() {
            let (began, before) = (Instant::now(), rest.len());
            self.ask.at = first.t.name.clone();
            let args = |size: u64| {
                let tables = rest
                    .iter()
                    .take(500)
                    .map(|r| json!({ "name": r.t.name, "after": r.t.next }));
                json!({ "tables": tables.collect::<Vec<_>>(), "bytes": size })
            };
            let (got, _) = self.ask.call("backup-read-rows", args).await?;
            let time = got["snapshot"].as_i64().unwrap_or(0);
            let (mut records, mut later, mut got_on, mut bytes) = (vec![], vec![], false, 0);
            for part in rows(&got["parts"]) {
                if rest
                    .front()
                    .is_none_or(|r| part["table"].as_str() != Some(&r.t.name))
                {
                    break;
                }
                let mut r = rest.pop_front().expect("just seen");
                let begins = r.t.next.is_none();
                let mut error = part["error"].as_str().map(String::from);
                let have = w.tables.get(&r.t.name).filter(|_| !begins);
                let hash = part["structure_hash"].as_str().unwrap_or_default();
                let changed = error.is_none() && have.is_some_and(|h| h.structure_hash != hash);
                if changed || matches!(error.as_deref(), Some("bad_position" | "changed")) {
                    r.restarts += 1;
                    got_on = true;
                    if r.restarts <= 5 {
                        r.t.next = None;
                        later.push(r);
                        continue;
                    }
                    error = Some("changed".into());
                } else if matches!(error.as_deref(), Some("timeout" | "unreadable")) {
                    r.tries += 1;
                    if r.tries <= TRIES {
                        self.ask.shrink();
                        got_on = true;
                        later.push(r);
                        continue;
                    }
                } else if error.as_deref() == Some("missing") {
                    records.push(Record::NoTable(Some(r.t.name.clone())));
                    self.gone.push(r.t.name);
                    got_on = true;
                    continue;
                }
                let data = match unpack(part, LARGEST_ANSWER) {
                    Some(d) => d,
                    None if error.is_some() => vec![],
                    None => {
                        later.push(r);
                        break;
                    }
                };
                let done = part["done"] == true;
                let next = part["next"].as_str().map(String::from);
                if error.is_none() && !done && (next.is_none() || next == r.t.next) {
                    later.push(r);
                    break;
                }
                // A site that never stops giving rows isn't telling the truth about its tables.
                let so_far = have.map_or(0, |h| h.bytes) + data.len() as u64;
                if so_far > r.t.bytes.saturating_mul(20).saturating_add(1 << 30) {
                    return failed(format!(
                        "The table {} gives far more than the site says is in it.",
                        r.t.name
                    ));
                }
                let mut pieces = vec![];
                for c in data.chunks(PIECE) {
                    pieces.push(w.put(Kind::Rows, c).map_err(|e| self.broke(e))?);
                }
                let table = TableEntry {
                    structure: text(&part["structure"]),
                    structure_hash: hash.to_owned(),
                    rows: part["rows"].as_u64().unwrap_or(0),
                    bytes: data.len() as u64,
                    parts: 1,
                    from: time,
                    to: time,
                    pieces,
                    next: next.clone(),
                    done: done || error.is_some(),
                    error: error.clone(),
                    ..r.t.clone()
                };
                records.push(Record::Rows {
                    table,
                    first: begins,
                });
                bytes += data.len();
                got_on = true;
                if !done && error.is_none() {
                    (r.t.next, r.tries) = (next, 0);
                    later.push(r);
                }
                // The next part's `have` needs this one, and a table is only once in an answer.
            }
            later.into_iter().rev().for_each(|r| rest.push_front(r));
            if !records.is_empty() {
                self.save(w, records)?;
            }
            self.add(bytes);
            self.got_on(got_on).await?;
            let took = Took {
                seconds: began.elapsed().as_secs_f64(),
                files: before.saturating_sub(rest.len()).max(1) as f64,
                bytes: bytes as f64,
            };
            self.left.rows.add(took);
            self.still.tables = rest.len() as f64;
            self.still.rows = (self.still.rows - took.bytes).max(0.0);
            self.tell_left(took.seconds);
        }
        // What the site said of their size is only about right.
        self.still.rows = 0.0;
        Ok(())
    }

    /// Everything there is to know about it. Whatever the site lists and isn't here is named.
    fn list(&self, w: &Writer, site: &Site, start: Start, second: Listing) -> List {
        let mut missing = start.left_out;
        missing.extend(second.problems);
        let mut files = Vec::with_capacity(second.files.len());
        for f in second.files {
            let key = (f.root.clone(), f.path.clone());
            match w.files.get(&key).filter(|f| f.done) {
                Some(f) => files.push(f.clone()),
                None => missing.push(Missing {
                    what: "file".into(),
                    root: Some(f.root),
                    path: f.path,
                    why: self.lost.get(&key).cloned().unwrap_or("unreadable".into()),
                }),
            }
        }
        missing.extend(self.gone.iter().map(|t| Missing {
            what: "table".into(),
            root: None,
            path: t.clone(),
            why: "table_gone".into(),
        }));
        let mut seen = HashSet::new();
        missing.retain(|m| seen.insert(m.clone()));
        // In the order the site gave them: users before what belongs to them.
        let tables = start
            .tables
            .iter()
            .filter_map(|t| w.tables.get(t["name"].as_str()?).cloned());
        List {
            site: site.name.clone(),
            url: site.url.clone(),
            wordpress: text(&start.said["wordpress"]),
            php: text(&start.said["php"]),
            prefix: text(&start.said["prefix"]),
            multisite: start.said["multisite"] == true,
            database: start.said["database"].clone(),
            roots: start.said["roots"].clone(),
            people: start.said["people"].clone(),
            layout: start.said["layout"].clone(),
            files,
            folders: second.folders,
            tables: tables.collect(),
            missing,
            ..Default::default()
        }
    }

    async fn finish(&mut self, mut w: Writer, mut list: List, id: i64) -> Go<&'static str> {
        let core = self.core().clone();
        let row = core.backup_row(id)?;
        let now = core.now();
        (list.started_at, list.ended_at) = (row.started_at, now);
        list.why = row.why.clone();
        let odd = list.odd_clock;
        let notes = notes::of_list(&list);
        let whole = notes.first().is_none_or(|n| n.level != Level::Bad);
        let counts = (
            list.files.len() as i64,
            list.tables.len() as i64,
            list.tables.iter().map(|t| t.rows as i64).sum::<i64>(),
            (list.files.iter().map(|f| f.size).sum::<u64>()
                + list.tables.iter().map(|t| t.bytes).sum::<u64>()) as i64,
        );
        let read = w.read_since(&list);
        let full = read.is_none_or(|at| now - at >= READ_ALL_EVERY);
        let checked = match read {
            // Something old was not read now, and `ended_at` would say it was.
            Some(at) if !full && at != i64::MAX => at.min(now - 1),
            _ => now,
        };
        let total = w.to_read(&list, full);
        self.step("save", total);
        let (done, began) = (std::cell::Cell::new(0), Instant::now());
        let go = |n: u64| {
            done.set(done.get() + n);
            let took = began.elapsed().as_secs_f64();
            core.backup_at(id, |b| {
                b.done = done.get();
                // The disk's own pace, as soon as it shows.
                if took > 10.0 {
                    let rest = total.saturating_sub(b.done) as f64;
                    b.left = Some((took * rest / b.done.max(1) as f64) as u64);
                }
            });
            !*self.ask.stop.borrow()
        };
        let zips = match list.leave_out.types.iter().any(|t| t == ".zip") {
            true => {
                let left = list.left.iter().map(|f| (&*f.root, &*f.path, f.size));
                Rules::of(&list.leave_out, &[&list.layout], &list.roots).zips(
                    left,
                    &list.layout,
                    &list.roots,
                )
            }
            false => Zips::default(),
        };
        let made = match w.finish(list, full, &go) {
            Ok(m) => m,
            Err(StoreError::Damaged) => {
                let _ = w.settle().and_then(|s| s.tidy());
                return Err(End::Damaged);
            }
            Err(e) => return Err(self.broke(e)),
        };
        self.ask.could_die()?;
        let state = if whole { "complete" } else { "incomplete" };
        core.db(|c| {
            c.execute(
                "UPDATE backups SET state = ?2, files = ?3, tables = ?4, rows = ?5, bytes = ?6, new_bytes = ?7, ended_at = ?8,
                        checked_at = ?9, notes = ?10, message = '', damaged = 0, odd_clock = ?11 WHERE id = ?1",
                params![
                    id,
                    state,
                    counts.0,
                    counts.1,
                    counts.2,
                    counts.3,
                    made.written as i64,
                    now,
                    checked,
                    serde_json::to_string(&notes).expect("plain data"),
                    odd,
                ],
            )?;
            // Only the first one says it.
            c.execute(
                "INSERT OR IGNORE INTO backup_zip_hints (site_id, files, bytes) SELECT site_id, ?2, ?3 FROM backups WHERE id = ?1 AND site_id IS NOT NULL",
                params![id, zips.files as i64, zips.bytes as i64],
            )
        })?;
        self.ask.could_die()?;
        // It is made; what is left over goes next time if it can't now.
        if let Ok(store) = w.settle() {
            let _ = if whole && !odd {
                core.let_go(&store, id)
            } else {
                store.tidy()
            };
        }
        core.backups_changed();
        Ok(state)
    }
}

/// "1.4 GB", in the window's units (1 KB = 1024 bytes).
pub(super) fn bytes_text(n: u64) -> String {
    let (mut x, mut unit) = (n as f64, 0);
    while x >= 1024.0 && unit < 4 {
        x /= 1024.0;
        unit += 1;
    }
    let unit = ["B", "KB", "MB", "GB", "TB"][unit];
    if x < 10.0 && unit != "B" {
        format!("{x:.1} {unit}")
    } else {
        format!("{x:.0} {unit}")
    }
}
