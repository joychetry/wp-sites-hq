// SPDX-License-Identifier: GPL-3.0-or-later
//! Pictures of a site's pages before a job's first update and after its last, taken by the browser
//! that is installed on this computer, and compared. A page can answer and still have lost its
//! menu or its styles. It never undoes anything: a person looks and decides. Nothing that goes
//! wrong here fails or stops an update, and it takes no more than [`STAGE`] each time.

mod browser;
pub mod compare;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

pub use browser::Browser;
use compare::{Area, Bad, Difference, Looks, Picture};

use crate::backup::store::patiently;
use crate::connect::SiteError;
use crate::fleet::{ItemState, Job, JobItem};
use crate::monitor::{now, public_host};
use crate::paths::ensure_private_dir;
use crate::sites::Site;
use crate::{Changed, Core};

/// The longest all pictures of a site hold its job up, before and again after, waiting for a turn included.
const STAGE: Duration = Duration::from_secs(300);
/// Between the two pictures from before that show what moves by itself.
const APART: Duration = if cfg!(test) {
    Duration::from_millis(10)
} else {
    Duration::from_secs(2)
};
/// Browsers at work at once.
const AT_ONCE: usize = 2;
const KEEP_DAYS: i64 = 30;
const KEEP_BYTES: u64 = 500 * 1024 * 1024;

const TAKING: &str = "Taking pictures first.";
const CLOSED: &str = "No after picture: WP Sites HQ closed before it was taken.";

pub(crate) struct Pictures {
    /// The browser found, looked for once while the app runs, and again as long as there is none.
    browser: Mutex<Option<Browser>>,
    turns: tokio::sync::Semaphore,
    /// The app closes: no browser goes on.
    stop: Arc<AtomicBool>,
    /// Sites whose before pictures are being taken: cancelling the job stops them.
    before: Mutex<HashMap<(i64, i64), Arc<AtomicBool>>>,
    /// Sites whose after pictures are being taken.
    after: Mutex<HashSet<(i64, i64)>>,
    /// Browsers running now.
    open: Arc<AtomicUsize>,
    /// For a page, then for all pages of a site.
    limits: Mutex<(Duration, Duration)>,
}

impl Default for Pictures {
    fn default() -> Self {
        Self {
            browser: Default::default(),
            turns: tokio::sync::Semaphore::new(AT_ONCE),
            stop: Default::default(),
            before: Default::default(),
            after: Default::default(),
            open: Default::default(),
            limits: Mutex::new((browser::LIMIT, STAGE)),
        }
    }
}

/// How a site looked after a job's updates: all an AI app is told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SiteLooks {
    pub site_id: i64,
    pub looks: Looks,
    /// Pages nobody can say this of: their pictures couldn't be compared.
    pub not_compared: i64,
}

/// One page of a site in a job.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Page {
    pub id: i64,
    pub path: String,
    /// None: not compared, and `note` says why.
    pub looks: Option<Looks>,
    pub note: String,
    pub areas: Vec<Area>,
    pub before: bool,
    pub after: bool,
    pub before_at: Option<i64>,
    pub taken_at: Option<i64>,
    /// The files were deleted: `age`, `room` or `person`.
    pub gone: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    Before,
    /// The updates run.
    Between,
    After,
    Done,
}

/// The pictures of one site in a job.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SitePictures {
    pub site_id: i64,
    pub site_name: String,
    pub step: Step,
    /// Of the page that changed most.
    pub looks: Option<Looks>,
    pub pages: Vec<Page>,
}

/// For Settings: what takes the pictures, and how much room they use.
#[derive(Debug, Serialize)]
pub struct Kept {
    pub browser: Option<Browser>,
    pub bytes: u64,
}

fn folder(home: &Path) -> PathBuf {
    home.join("pictures")
}

/// Profiles of browsers at work, one folder each. Nothing in here is kept.
fn work(home: &Path) -> PathBuf {
    home.join("pictures-work")
}

/// A folder of our own. A link in its place isn't followed.
fn is_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

/// A browser that was just stopped can hold its files for a moment on Windows.
fn remove_dir(path: &Path) {
    if is_dir(path) {
        let _ = patiently(path, || std::fs::remove_dir_all(path));
    }
}

/// The address a browser may be sent to for a page, or why a site gets no pictures.
/// `behind`: a folder password goes with requests to this address.
fn address(
    site: &str,
    path: &str,
    behind: impl Fn(&reqwest::Url) -> bool,
) -> Result<reqwest::Url, &'static str> {
    const BAD: &str = "No pictures: this site's address can't be given to a browser.";
    let home = reqwest::Url::parse(site).map_err(|_| BAD)?;
    let full = if path == "/" {
        site.to_string()
    } else {
        format!("{site}{path}")
    };
    let mut url = reqwest::Url::parse(&full).map_err(|_| BAD)?;
    let own = url.host_str().is_some() && url.origin() == home.origin();
    if !own || !url.username().is_empty() || url.password().is_some() {
        return Err(BAD);
    }
    match url.scheme() {
        "https" => {}
        "http" if public_host(site).is_none() && !public_ip(&url) => {}
        "http" => return Err("No pictures: this site isn't on https."),
        _ => return Err(BAD),
    }
    // Every program on this computer can read a command line.
    if behind(&url) {
        return Err("No pictures: this site is behind a folder password.");
    }
    // A cache would show the page from before.
    let mut fresh = [0u8; 8];
    getrandom::fill(&mut fresh).expect("the OS random source works");
    let fresh = fresh.map(|b| format!("{b:02x}")).concat();
    url.query_pairs_mut().append_pair("wpshq", &fresh);
    Ok(url)
}

/// An address in numbers that isn't of this computer or its own network.
fn public_ip(url: &reqwest::Url) -> bool {
    let host = url.host_str().unwrap_or_default();
    match host.trim_matches(['[', ']']).parse() {
        Ok(std::net::IpAddr::V4(ip)) => {
            !(ip.is_loopback() || ip.is_private() || ip.is_link_local())
        }
        Ok(std::net::IpAddr::V6(ip)) => {
            !(ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local())
        }
        Err(_) => false,
    }
}

/// Marks a site as being worked on for as long as it lives.
struct Mark<F: FnMut()>(F);
impl<F: FnMut()> Drop for Mark<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

fn wanted(i: &JobItem) -> bool {
    i.state == ItemState::Waiting && i.held.is_none() && i.action.wants_backup()
}

/// How each site of a job looked, for those that were compared.
pub(crate) fn looks(c: &Connection, job: i64) -> rusqlite::Result<Vec<SiteLooks>> {
    c.prepare_cached(
        "SELECT site_id, max(changed), sum(changed IS NULL) FROM pictures WHERE job_id = ?1
         GROUP BY site_id HAVING max(changed) IS NOT NULL ORDER BY site_id",
    )?
    .query_map([job], |r| {
        Ok(SiteLooks {
            site_id: r.get(0)?,
            looks: Looks::of(r.get(1)?),
            not_compared: r.get(2)?,
        })
    })?
    .collect()
}

/// Sites that look different after a job that ran by itself, until a person looked or changed something there.
pub(crate) struct Stranger {
    pub job: i64,
    pub sites: Vec<i64>,
    pub since: i64,
}

pub(crate) fn strangers(c: &Connection, now: i64) -> rusqlite::Result<Vec<Stranger>> {
    let mut st = c.prepare_cached(
        "SELECT p.job_id, p.site_id, p.changed, p.taken_at
         FROM pictures p JOIN jobs j ON j.id = p.job_id JOIN sites s ON s.id = p.site_id
         WHERE p.changed IS NOT NULL AND NOT p.seen AND j.finished_at IS NOT NULL AND p.taken_at > ?1 - 7 * 86400
           AND EXISTS (SELECT 1 FROM job_items i WHERE i.job_id = p.job_id AND i.site_id = p.site_id AND i.queued_for IS NOT NULL)
           AND NOT EXISTS (SELECT 1 FROM job_items l WHERE l.site_id = p.site_id AND l.job_id > p.job_id
                           AND l.state = 'done' AND l.queued_for IS NULL)
         ORDER BY p.job_id, s.name, p.site_id",
    )?;
    let mut rows = st.query([now])?;
    let mut out: BTreeMap<i64, Stranger> = BTreeMap::new();
    while let Some(r) = rows.next()? {
        if Looks::of(r.get(2)?) != Looks::Different {
            continue;
        }
        let (job, site, at): (i64, i64, i64) = (r.get(0)?, r.get(1)?, r.get(3)?);
        let s = out.entry(job).or_insert(Stranger {
            job,
            sites: vec![],
            since: at,
        });
        s.since = s.since.max(at);
        if !s.sites.contains(&site) {
            s.sites.push(site);
        }
    }
    Ok(out.into_values().collect())
}

impl Core {
    /// The browser that takes the pictures. Reading its version can take a moment.
    fn browser(&self) -> Option<Browser> {
        let mut known = self.pictures.browser.lock().unwrap();
        // Tests bring their own: they never start the one of whoever runs them.
        if known.is_none() && !cfg!(test) {
            *known = browser::find();
        }
        known.clone()
    }

    /// Which browser takes the pictures, and the room they use. Only the window asks.
    pub fn pictures_browser(&self) -> Kept {
        let files = files_in(&folder(&self.home));
        Kept {
            browser: self.browser(),
            bytes: files.iter().map(|f| f.1).sum(),
        }
    }

    /// No browser goes on, for an app that closes. Waits a moment until they are gone.
    pub fn end_pictures(&self) {
        self.pictures.stop.store(true, Ordering::SeqCst);
        let until = Instant::now() + Duration::from_secs(3);
        while self.pictures.open.load(Ordering::SeqCst) > 0 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// A person cancelled what of a job hadn't begun: its pictures aren't needed either.
    pub(crate) fn cancel_pictures(&self, job: i64) {
        for ((j, _), stop) in self.pictures.before.lock().unwrap().iter() {
            if *j == job {
                stop.store(true, Ordering::SeqCst);
            }
        }
    }

    /// One picture. Errs with why not, to follow "The before picture didn't work: ".
    async fn picture_of(
        &self,
        site: &Site,
        path: &str,
        browser: &Browser,
        until: Instant,
        stop: &Arc<AtomicBool>,
    ) -> Result<Result<Picture, Bad>, String> {
        let late = || "there was no time left for this page".to_string();
        let turn = tokio::time::timeout_at(until.into(), self.pictures.turns.acquire());
        let _turn = turn.await.map_err(|_| late())?.expect("never closed");
        let url = address(&site.url, path, |u| self.limits.folders.header(u).is_some())
            .map_err(|_| "its address changed".to_string())?;
        // The browser doesn't say what a page answered: a picture of an error is a picture too.
        let agent = browser.agent();
        let load = self.load_page_as(site, url.as_str(), 1024, Some(&agent));
        let load = tokio::time::timeout_at(until.into(), load)
            .await
            .map_err(|_| late())?;
        if !load.answered {
            return Err("the page didn't answer".into());
        }
        if load.status != 200 {
            return Err(match load.status {
                0 => "the page redirects in a loop".into(),
                s => format!("the page answered {s}"),
            });
        }
        let limit = self.pictures.limits.lock().unwrap().0;
        let limit = limit.min(until.saturating_duration_since(Instant::now()));
        if limit.is_zero() {
            return Err(late());
        }
        let (home, browser, stop) = (self.home.clone(), browser.clone(), stop.clone());
        let (closing, open) = (self.pictures.stop.clone(), self.pictures.open.clone());
        let taken = tokio::task::spawn_blocking(move || {
            open.fetch_add(1, Ordering::SeqCst);
            let _open = Mark(|| {
                open.fetch_sub(1, Ordering::SeqCst);
            });
            if closing.load(Ordering::SeqCst) {
                return Err("WP Sites HQ closed".into());
            }
            let mut name = [0u8; 8];
            getrandom::fill(&mut name).expect("the OS random source works");
            let own = work(&home).join(name.map(|b| format!("{b:02x}")).concat());
            let room = |e: std::io::Error| format!("there is no folder for it ({e})");
            ensure_private_dir(&work(&home)).map_err(room)?;
            ensure_private_dir(&own).map_err(room)?;
            let _own = Mark(|| remove_dir(&own));
            let bytes = browser::take(&browser, &url, &own, limit, &[&stop, &closing])?;
            Ok(Picture::read(&bytes))
        });
        match taken.await {
            Ok(r) => r,
            Err(_) => Err("something went wrong with it".into()),
        }
    }

    /// Pictures of a site's pages before the first update of a job there. Never says no to the update.
    pub(crate) async fn pictures_before(&self, job: &Job, site: i64, items: &[JobItem]) {
        let want = job
            .pictures
            .unwrap_or_else(|| self.app_settings().is_ok_and(|s| s.pictures));
        if !want || !items.iter().any(wanted) {
            return;
        }
        let Ok(site) = self.site(site) else { return };
        // The job went on in another window: what it was before the first change is known already.
        let known = self.db(|c| {
            let sql = "SELECT EXISTS (SELECT 1 FROM pictures WHERE job_id = ?1 AND site_id = ?2 AND before_file IS NOT NULL)";
            c.query_row(sql, [job.id, site.id], |r| r.get(0))
        });
        if known.unwrap_or(true) {
            return;
        }
        let Some(browser) = self.browser() else {
            return;
        };
        self.forget_pictures(job.id, Some(site.id));
        let pages: Vec<&str> = std::iter::once("/")
            .chain(site.check_pages.iter().map(String::as_str))
            .collect();
        let refused = address(&site.url, "/", |u| self.limits.folders.header(u).is_some()).err();
        if let Some(why) = refused {
            let _ = self.picture_row(job.id, site.id, "/", why);
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let key = (job.id, site.id);
        self.pictures
            .before
            .lock()
            .unwrap()
            .insert(key, stop.clone());
        let _busy = Mark(|| {
            self.pictures.before.lock().unwrap().remove(&key);
            let _ = self.changed.send(Changed::Jobs);
        });
        for i in items {
            // Not over what a person cancelled in the meantime.
            let _ = self.db(|c| {
                c.execute(
                    "UPDATE job_items SET message = ?2 WHERE id = ?1 AND state = 'waiting'",
                    params![i.id, TAKING],
                )
            });
        }
        let _ = self.changed.send(Changed::Jobs);
        let until = Instant::now() + self.pictures.limits.lock().unwrap().1;
        for path in pages {
            let shot = || self.picture_of(&site, path, &browser, until, &stop);
            let both = async {
                let first = shot().await?.map_err(|b| words(&b).to_string())?;
                let at = now();
                tokio::time::sleep(APART).await;
                let second = shot().await?.map_err(|b| words(&b).to_string())?;
                Ok::<_, String>((first, second, at))
            };
            let both = both.await;
            if stop.load(Ordering::SeqCst) {
                break;
            }
            let note = both.as_ref().err();
            let note = note.map_or(String::new(), |why| {
                format!("The before picture didn't work: {why}.")
            });
            let Ok(id) = self.picture_row(job.id, site.id, path, &note) else {
                continue;
            };
            if let Ok((first, second, at)) = both {
                let _ = self
                    .save_picture(job.id, id, "before", first, move |p| {
                        Some((compare::moving(p, &second), at))
                    })
                    .await;
            }
        }
        if stop.load(Ordering::SeqCst) {
            self.forget_pictures(job.id, Some(site.id));
        }
    }

    /// The same pages after the last update. `ran`: something changed. `works`: the site was fine after it.
    pub(crate) async fn pictures_after(&self, job: i64, site: i64, ran: bool, works: bool) {
        let rows: Vec<(i64, String)> = self
            .db(|c| {
                c.prepare_cached(
                    "SELECT id, path FROM pictures WHERE job_id = ?1 AND site_id = ?2 AND before_file IS NOT NULL ORDER BY id",
                )?
                .query_map([job, site], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect()
            })
            .unwrap_or_default();
        if !ran {
            // It may go on in the next update window; `finished` clears what no change followed.
            return;
        }
        let (Some(browser), Ok(site)) = (self.browser(), self.site(site)) else {
            return;
        };
        if rows.is_empty() {
            return;
        }
        let key = (job, site.id);
        self.pictures.after.lock().unwrap().insert(key);
        let _busy = Mark(|| {
            self.pictures.after.lock().unwrap().remove(&key);
            let _ = self.changed.send(Changed::Jobs);
        });
        let _ = self.changed.send(Changed::Jobs);
        let until = Instant::now() + self.pictures.limits.lock().unwrap().1;
        let never = Arc::new(AtomicBool::new(false));
        for (id, path) in rows {
            let taken = if works {
                self.picture_of(&site, &path, &browser, until, &never).await
            } else {
                Err(String::new())
            };
            let taken_at = now();
            let (note, difference) = match taken {
                Err(why) if why.is_empty() => (
                    "No after picture: the site didn't work after the updates.".to_string(),
                    None,
                ),
                Err(why) => (format!("The after picture didn't work: {why}."), None),
                // It was a page before, and now nothing is on it: that is an answer.
                Ok(Err(Bad::OneColour)) => (
                    "The page is empty now: the after picture has one colour only.".to_string(),
                    Some(Difference::everything()),
                ),
                Ok(Err(b)) => (
                    format!("The after picture didn't work: {}.", words(&b)),
                    None,
                ),
                Ok(Ok(after)) => match self.compared(job, id, after).await {
                    Some(Some(d)) => (String::new(), Some(d)),
                    Some(None) => (
                        "Most of this page moves by itself, so it can't be compared.".to_string(),
                        None,
                    ),
                    None => ("The pictures couldn't be compared.".to_string(), None),
                },
            };
            let areas = difference.as_ref().map(|d| &d.areas[..]).unwrap_or(&[]);
            let areas = serde_json::to_string(areas).expect("plain numbers");
            let percent = difference.as_ref().map(|d| d.percent);
            let _ = self.db(|c| {
                c.execute(
                    "UPDATE pictures SET note = ?2, changed = ?3, areas = ?4, taken_at = ?5, seen = 0 WHERE id = ?1",
                    params![id, note, percent, areas, taken_at],
                )
            });
        }
    }

    /// Keep the after picture and compare it with the one from before. None: it couldn't be done.
    async fn compared(&self, job: i64, id: i64, after: Picture) -> Option<Option<Difference>> {
        let (name, moves): (String, Vec<u8>) = self
            .db(|c| {
                let sql = "SELECT before_file, moving FROM pictures WHERE id = ?1 AND before_file IS NOT NULL AND moving IS NOT NULL";
                c.query_row(sql, [id], |r| Ok((r.get(0)?, r.get(1)?)))
            })
            .ok()?;
        self.save_picture(job, id, "after", after.clone(), |_| None)
            .await?;
        let file = folder(&self.home).join(job.to_string()).join(name);
        tokio::task::spawn_blocking(move || {
            let before = Picture::read(&std::fs::read(file).ok()?).ok()?;
            Some(compare::compare(&before, &after, &moves))
        })
        .await
        .ok()?
    }

    /// Write a picture into the job's folder and note it. `more`: what moves by itself, and when it was taken.
    async fn save_picture(
        &self,
        job: i64,
        id: i64,
        which: &'static str,
        picture: Picture,
        more: impl FnOnce(&Picture) -> Option<(Vec<u8>, i64)> + Send + 'static,
    ) -> Option<()> {
        let name = format!("{id}-{which}.png");
        let (dir, file) = (folder(&self.home), name.clone());
        let more = tokio::task::spawn_blocking(move || {
            ensure_private_dir(&dir)?;
            let dir = dir.join(job.to_string());
            ensure_private_dir(&dir)?;
            std::fs::write(dir.join(file), picture.png())?;
            std::io::Result::Ok(more(&picture))
        });
        let saved = more.await.ok()?;
        let more = match saved {
            Ok(m) => m,
            Err(e) => {
                let note = format!("The {which} picture couldn't be saved ({e}).");
                let _ = self.db(|c| {
                    c.execute(
                        "UPDATE pictures SET note = ?2 WHERE id = ?1",
                        params![id, note],
                    )
                });
                return None;
            }
        };
        self.db(|c| match more {
            Some((moves, at)) => c.execute(
                "UPDATE pictures SET before_file = ?2, moving = ?3, before_at = ?4 WHERE id = ?1",
                params![id, name, moves, at],
            ),
            None => c.execute(
                "UPDATE pictures SET after_file = ?2 WHERE id = ?1",
                params![id, name],
            ),
        })
        .ok()?;
        Some(())
    }

    fn picture_row(&self, job: i64, site: i64, path: &str, note: &str) -> Result<i64, SiteError> {
        self.db(|c| {
            c.execute(
                "INSERT INTO pictures (job_id, site_id, path, note) VALUES (?1, ?2, ?3, ?4)",
                params![job, site, path, note],
            )?;
            Ok(c.last_insert_rowid())
        })
    }

    /// Drop a job's pictures, of one site or of all.
    fn forget_pictures(&self, job: i64, site: Option<i64>) {
        let files: Vec<String> = self
            .db(|c| {
                let files = c
                    .prepare_cached(
                        "SELECT before_file FROM pictures WHERE job_id = ?1 AND site_id = coalesce(?2, site_id) AND before_file IS NOT NULL
                         UNION ALL SELECT after_file FROM pictures WHERE job_id = ?1 AND site_id = coalesce(?2, site_id) AND after_file IS NOT NULL",
                    )?
                    .query_map(params![job, site], |r| r.get(0))?
                    .collect::<Result<_, _>>()?;
                c.execute(
                    "DELETE FROM pictures WHERE job_id = ?1 AND site_id = coalesce(?2, site_id)",
                    params![job, site],
                )?;
                Ok(files)
            })
            .unwrap_or_default();
        let dir = folder(&self.home).join(job.to_string());
        for f in files {
            let _ = std::fs::remove_file(dir.join(f));
        }
    }

    /// A job is over: a site where nothing ran has nothing to compare. Then make room.
    pub(crate) fn pictures_finished(&self, job: i64) {
        let idle: Vec<i64> = self
            .db(|c| {
                c.prepare_cached(
                    "SELECT DISTINCT p.site_id FROM pictures p JOIN jobs j ON j.id = p.job_id
                     WHERE p.job_id = ?1 AND j.finished_at IS NOT NULL AND NOT EXISTS
                       (SELECT 1 FROM job_items i WHERE i.job_id = ?1 AND i.site_id = p.site_id
                        AND i.state IN ('done', 'failed', 'rolled_back'))",
                )?
                .query_map([job], |r| r.get(0))?
                .collect()
            })
            .unwrap_or_default();
        for site in idle {
            self.forget_pictures(job, Some(site));
        }
        self.clear_old_pictures();
    }

    /// At start: nothing takes pictures yet, so every profile and browser in our folder is a leftover.
    pub(crate) fn pictures_at_start(&self) {
        let work = work(&self.home);
        if is_dir(&work) {
            browser::stop_left(&work);
            remove_dir(&work);
        }
        let _ = self.db(|c| {
            c.execute(
                "UPDATE pictures SET note = ?1 WHERE taken_at IS NULL AND note = '' AND NOT EXISTS
                   (SELECT 1 FROM job_items i WHERE i.job_id = pictures.job_id AND i.site_id = pictures.site_id AND i.state = 'waiting')",
                [CLOSED],
            )
        });
        self.clear_old_pictures();
    }

    /// Delete what is older than 30 days, then the oldest until 500 MB are left, then files nobody knows.
    pub(crate) fn clear_old_pictures(&self) {
        self.clear_pictures(KEEP_BYTES);
    }

    fn clear_pictures(&self, most: u64) {
        let root = folder(&self.home);
        let mut files: Vec<_> = files_in(&root);
        type Row = (i64, i64, Option<String>, Option<String>, i64);
        let rows: Vec<Row> = match self.db(|c| {
            c.prepare_cached(
                "SELECT p.id, p.job_id, p.before_file, p.after_file, coalesce(p.taken_at, p.before_at, j.created_at)
                 FROM pictures p JOIN jobs j ON j.id = p.job_id
                 WHERE p.before_file IS NOT NULL OR p.after_file IS NOT NULL ORDER BY 5 DESC, 1 DESC",
            )?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
            .collect()
        }) {
            Ok(rows) => rows,
            Err(_) => return,
        };
        let old = self.clock.now().timestamp().as_second() - KEEP_DAYS * 86_400;
        let mut used = 0;
        for (id, job, before, after, at) in rows {
            let mine: Vec<PathBuf> = [before, after]
                .into_iter()
                .flatten()
                .map(|f| root.join(job.to_string()).join(f))
                .collect();
            let of = |p: &PathBuf| files.iter().find(|f| f.0 == *p).map_or(0, |f| f.1);
            used += mine.iter().map(of).sum::<u64>();
            let why = match () {
                _ if at < old => "age",
                _ if used > most => "room",
                _ => {
                    files.retain(|f| !mine.contains(&f.0));
                    continue;
                }
            };
            self.picture_gone(id, why);
        }
        // Not named by a row that stays. A picture being written now has its row, and gets its name in a
        // moment: only files that were there for an hour go.
        let hour = std::time::SystemTime::now() - Duration::from_secs(3600);
        for (file, _, written) in files {
            let named = self.db(|c| named(c, &file)).unwrap_or(true);
            if !named && (written < hour || self.no_pictures_now()) {
                let _ = std::fs::remove_file(file);
            }
        }
        for dir in std::fs::read_dir(&root).into_iter().flatten().flatten() {
            // Only empty ones go.
            let _ = std::fs::remove_dir(dir.path());
        }
    }

    fn no_pictures_now(&self) -> bool {
        self.pictures.before.lock().unwrap().is_empty()
            && self.pictures.after.lock().unwrap().is_empty()
    }

    /// The files go; how the page looked stays.
    fn picture_gone(&self, id: i64, why: &str) {
        let _ = self.db(|c| {
            c.execute(
                "UPDATE pictures SET before_file = NULL, after_file = NULL, moving = NULL, gone = ?2 WHERE id = ?1",
                params![id, why],
            )
        });
    }

    /// Delete every picture. Only the window asks.
    pub fn pictures_delete(&self) -> Result<Kept, SiteError> {
        if !self.no_pictures_now() {
            return Err(crate::connect::plain(
                "Pictures are being taken right now. Try again in a minute.",
            ));
        }
        self.db(|c| {
            c.execute(
                "UPDATE pictures SET before_file = NULL, after_file = NULL, moving = NULL, gone = 'person'
                 WHERE before_file IS NOT NULL OR after_file IS NOT NULL",
                [],
            )
        })?;
        remove_dir(&folder(&self.home));
        let _ = self.changed.send(Changed::Jobs);
        Ok(self.pictures_browser())
    }

    /// A job's pictures, a site after the other. Only the window asks.
    pub fn pictures_of(&self, job: i64) -> Result<Vec<SitePictures>, SiteError> {
        let rows: Vec<(i64, String, bool, Page)> = self.db(|c| {
            c.prepare_cached(
                "SELECT p.site_id, s.name, p.id, p.path, p.changed, p.note, p.areas, p.before_file IS NOT NULL,
                        p.after_file IS NOT NULL, p.before_at, p.taken_at, p.gone,
                        EXISTS (SELECT 1 FROM job_items i WHERE i.job_id = p.job_id AND i.site_id = p.site_id AND i.state IN ('waiting', 'running'))
                          OR (p.before_file IS NOT NULL AND p.taken_at IS NULL AND p.note = '' AND j.finished_at IS NULL)
                 FROM pictures p JOIN sites s ON s.id = p.site_id JOIN jobs j ON j.id = p.job_id WHERE p.job_id = ?1 ORDER BY s.name, p.site_id, p.id",
            )?
            .query_map([job], |r| {
                let areas: String = r.get(6)?;
                let page = Page {
                    id: r.get(2)?,
                    path: r.get(3)?,
                    looks: r.get::<_, Option<f64>>(4)?.map(Looks::of),
                    note: r.get(5)?,
                    areas: serde_json::from_str(&areas).unwrap_or_default(),
                    before: r.get(7)?,
                    after: r.get(8)?,
                    before_at: r.get(9)?,
                    taken_at: r.get(10)?,
                    gone: r.get(11)?,
                };
                Ok((r.get(0)?, r.get(1)?, r.get(12)?, page))
            })?
            .collect()
        })?;
        let mut out: Vec<SitePictures> = Vec::new();
        let new = |site_id, site_name, step| SitePictures {
            site_id,
            site_name,
            step,
            looks: None,
            pages: vec![],
        };
        for (site, name, open, page) in rows {
            if out.last().is_none_or(|s| s.site_id != site) {
                out.push(new(site, name, Step::Done));
            }
            let s = out.last_mut().expect("pushed above");
            // Also after the last update, until the after picture of each page is there.
            if open {
                s.step = Step::Between;
            }
            s.looks = s.looks.max(page.looks);
            s.pages.push(page);
        }
        for (step, sites) in [
            (
                Step::Before,
                self.pictures
                    .before
                    .lock()
                    .unwrap()
                    .keys()
                    .copied()
                    .collect::<Vec<_>>(),
            ),
            (
                Step::After,
                self.pictures
                    .after
                    .lock()
                    .unwrap()
                    .iter()
                    .copied()
                    .collect(),
            ),
        ] {
            for (_, site) in sites.into_iter().filter(|(j, _)| *j == job) {
                match out.iter_mut().find(|s| s.site_id == site) {
                    Some(s) => s.step = step,
                    None => {
                        let name = self.site(site).map(|s| s.name).unwrap_or_default();
                        out.push(new(site, name, step));
                    }
                }
            }
        }
        Ok(out)
    }

    /// One picture as a `data:` address, `small` for a list. Only the window asks.
    pub fn picture(&self, id: i64, after: bool, small: bool) -> Option<String> {
        let sql = "SELECT job_id, iif(?2, after_file, before_file) FROM pictures WHERE id = ?1";
        let (job, name): (i64, Option<String>) = self
            .db(|c| {
                c.query_row(sql, params![id, after], |r| Ok((r.get(0)?, r.get(1)?)))
                    .optional()
            })
            .ok()??;
        let file = folder(&self.home).join(job.to_string()).join(name?);
        // Read as a picture again: whatever else lies there by now never reaches the window.
        let picture = Picture::read(&std::fs::read(file).ok()?).ok()?;
        let bytes = if small {
            picture.small()
        } else {
            picture.png()
        };
        let data = base64::engine::general_purpose::STANDARD.encode(bytes);
        Some(format!("data:image/png;base64,{data}"))
    }

    /// The address of the page a picture shows, for the browser of whoever looks. Only the window asks.
    pub fn picture_page(&self, id: i64) -> Result<String, SiteError> {
        self.db(|c| {
            c.query_row(
                "SELECT s.url || iif(p.path = '/', '', p.path) FROM pictures p JOIN sites s ON s.id = p.site_id WHERE p.id = ?1",
                [id],
                |r| r.get(0),
            )
        })
    }

    /// A person looked at a site's comparison: its alert is over.
    pub fn pictures_seen(&self, job: i64, site: i64) -> Result<(), SiteError> {
        let n = self.db(|c| {
            c.execute(
                "UPDATE pictures SET seen = 1 WHERE job_id = ?1 AND site_id = ?2 AND NOT seen AND changed IS NOT NULL",
                [job, site],
            )
        })?;
        if n > 0 {
            self.problems_changed();
        }
        Ok(())
    }
}

/// Why a file wasn't a picture of a page.
fn words(b: &Bad) -> &'static str {
    match b {
        Bad::Unreadable => "the browser wrote a file that isn't a picture",
        Bad::Size => "the picture has another size than was asked for",
        Bad::OneColour => "it has one colour only, so there is nothing to compare",
    }
}

/// Whether a row names this file.
fn named(c: &Connection, file: &Path) -> rusqlite::Result<bool> {
    let part =
        |p: Option<&std::ffi::OsStr>| p.and_then(|n| n.to_str()).unwrap_or_default().to_string();
    let (name, job) = (
        part(file.file_name()),
        part(file.parent().and_then(Path::file_name)),
    );
    c.query_row(
        "SELECT EXISTS (SELECT 1 FROM pictures WHERE job_id = ?1 AND ?2 IN (before_file, after_file))",
        params![job.parse::<i64>().unwrap_or(-1), name],
        |r| r.get(0),
    )
}

/// The files in the folders of the jobs, with their size and age. Links aren't followed.
fn files_in(root: &Path) -> Vec<(PathBuf, u64, std::time::SystemTime)> {
    let list = |dir: &Path| {
        let all = is_dir(dir).then(|| std::fs::read_dir(dir).ok()).flatten();
        all.into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect::<Vec<_>>()
    };
    list(root)
        .iter()
        .flat_map(|d| list(d))
        .filter_map(|f| {
            let m = std::fs::symlink_metadata(&f).ok()?;
            let at = m.modified().unwrap_or(std::time::UNIX_EPOCH);
            m.is_file().then_some((f, m.len(), at))
        })
        .collect()
}

#[cfg(test)]
#[path = "pictures/tests.rs"]
mod tests;
