// SPDX-License-Identifier: GPL-3.0-or-later
//! Monitoring (plan Phase 6): each site's home page every five minutes (up or
//! down, how fast, and when its certificate expires), when its domain expires
//! (RDAP, once a day), and Google PageSpeed when asked. It runs while the core
//! runs: the app in the tray, or a headless core.
//!
//! Down needs proof: three failed tries in a row, while this computer is online.
//! Only that settles a site as down, here and in the site's health.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::connect::{SiteError, plain};
use crate::sites::{Health, Site};
use crate::{Changed, Core};

/// How often each home page is loaded.
pub const UPTIME_EVERY: Duration = Duration::from_secs(5 * 60);
const DOMAIN_EVERY: i64 = 24 * 3600;
/// Uptime rows older than this are dropped. `history` keeps their days in short.
const KEEP: i64 = 62 * 24 * 3600;
const LOCAL: &str = "A local address: there's no domain to renew and PageSpeed can't reach it.";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageSpeed {
    /// Google's performance score, 0 to 100, for a phone.
    pub score: u8,
    pub lcp: String,
    pub cls: String,
    pub tbt: String,
    pub at: i64,
}

/// One site's monitors, as last measured.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Monitor {
    pub site_id: i64,
    /// On the public internet: has a domain, and PageSpeed can reach it.
    pub public: bool,
    pub checked_at: Option<i64>,
    pub up: Option<bool>,
    pub status: u16,
    pub ms: i64,
    /// Why it's down, in plain words.
    pub error: String,
    /// Up, but the server refused the check: what it answered, in plain words.
    pub note: String,
    /// The last check failed and is being tried again: when it first failed.
    /// The rest still says what was last settled.
    pub checking_since: Option<i64>,
    /// The last check didn't count, because this computer was offline.
    pub offline: bool,
    /// Since when it has been down, while it is.
    pub down_since: Option<i64>,
    /// Share of checks that found it up, as a percentage.
    pub uptime_day: Option<f64>,
    pub uptime_month: Option<f64>,
    /// The last 24 hours, an hour each, oldest first: None where no check ran.
    pub day: Vec<Option<Hour>>,
    pub cert_expires: Option<i64>,
    /// When that was last read. While nobody answers, how close it is says nothing new.
    pub cert_seen: Option<i64>,
    pub domain: Option<String>,
    pub domain_expires: Option<i64>,
    pub domain_seen: Option<i64>,
    /// Why there's no expiry date, when there isn't.
    pub domain_note: String,
    pub pagespeed: Option<PageSpeed>,
}

/// One hour of home page checks.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Hour {
    /// Average response time of the checks that found it up.
    pub ms: Option<i64>,
    /// Every check that hour found it up.
    pub up: bool,
}

/// The share of checks that found a site up in the last 24 hours and 30 days, and those 24 hours by hour.
type Shares = (Option<f64>, Option<f64>, Vec<Option<Hour>>);

/// What was counted stays right until the site's next check, and moves on with the clock after this many seconds.
/// While hundreds of sites are checked the window asks again with every few results.
const COUNTED_FOR: i64 = 300;

/// Counted shares by site, with the site's newest check and the time they were counted for.
pub(crate) type Counted = HashMap<i64, ((i64, i64), Shares)>;

fn shares(c: &Connection, site: i64) -> rusqlite::Result<Shares> {
    // The days that are over are counted already; only the checks before and after them are read
    // one by one.
    let month = c
        .prepare_cached(
            "WITH cut AS MATERIALIZED (SELECT unixepoch() - 30 * 24 * 3600 AS t),
             whole AS MATERIALIZED (
                 SELECT total(checks) AS n, total(up) AS up,
                     coalesce(min(first_at), 0) AS first_at, coalesce(max(last_at), 0) AS last_at
                 FROM site_days WHERE site_id = ?1 AND first_at > (SELECT t FROM cut)),
             part AS (
                 SELECT up FROM uptime WHERE site_id = ?1
                     AND at > (SELECT t FROM cut) AND at < (SELECT first_at FROM whole)
                 UNION ALL
                 SELECT up FROM uptime WHERE site_id = ?1
                     AND at > (SELECT max(t, last_at) FROM cut, whole))
             SELECT 100 * (whole.up + (SELECT total(up) FROM part))
                 / nullif(whole.n + (SELECT count(*) FROM part), 0) FROM whole",
        )?
        .query_row([site], |r| r.get(0))?;
    let mut day = vec![None; 24];
    let (mut checks, mut found_up) = (0, 0);
    let mut hours = c.prepare_cached(
        "SELECT (unixepoch() - at) / 3600, CAST(avg(CASE WHEN up = 1 THEN ms END) AS INTEGER), count(*), sum(up)
         FROM uptime WHERE site_id = ?1 AND at > unixepoch() - 24 * 3600 GROUP BY 1",
    )?;
    for h in hours.query_map([site], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, i64>(3)?,
        ))
    })? {
        let (ago, ms, n, up) = h?;
        (checks, found_up) = (checks + n, found_up + up);
        if let Some(slot) = usize::try_from(23 - ago).ok().and_then(|i| day.get_mut(i)) {
            *slot = Some(Hour { ms, up: up == n });
        }
    }
    let share = (checks > 0).then_some(found_up as f64 * 100.0 / checks as f64);
    Ok((share, month, day))
}

pub(crate) fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// One DER element: (tag, content, what follows).
fn tlv(b: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&tag, b) = b.split_first()?;
    let (&first, mut b) = b.split_first()?;
    let len = if first < 0x80 {
        usize::from(first)
    } else {
        let n = usize::from(first & 0x7f);
        if n == 0 || n > 3 || b.len() < n {
            return None;
        }
        let len = b[..n].iter().fold(0, |l, &x| (l << 8) | usize::from(x));
        b = &b[n..];
        len
    };
    (b.len() >= len).then(|| (tag, &b[..len], &b[len..]))
}

/// When an X.509 certificate stops being valid (TBSCertificate's notAfter).
pub fn not_after(der: &[u8]) -> Option<i64> {
    let (_, cert, _) = tlv(der)?;
    let (_, tbs, _) = tlv(cert)?;
    let (tag, _, mut rest) = tlv(tbs)?;
    if tag != 0xa0 {
        rest = tbs; // No explicit version: the serial comes first.
    }
    // Serial, signature algorithm, issuer, then validity.
    for _ in 0..3 {
        rest = tlv(rest)?.2;
    }
    let (_, validity, _) = tlv(rest)?;
    let (_, _, after) = tlv(validity)?;
    let (tag, time, _) = tlv(after)?;
    let t = std::str::from_utf8(time).ok()?;
    match tag {
        // UTCTime: YYMMDDHHMMSSZ, years 1950 to 2049.
        0x17 => {
            let yy: i64 = t.get(..2)?.parse().ok()?;
            unix(if yy < 50 { 2000 + yy } else { 1900 + yy }, t.get(2..)?)
        }
        // GeneralizedTime: YYYYMMDDHHMMSSZ.
        0x18 => unix(t.get(..4)?.parse().ok()?, t.get(4..)?),
        _ => None,
    }
}

/// Seconds since 1970 for a year and "MMDDHHMMSS…".
fn unix(year: i64, rest: &str) -> Option<i64> {
    let n = |r: std::ops::Range<usize>| rest.get(r)?.parse::<i64>().ok();
    let (m, d, h, mi, s) = (n(0..2)?, n(2..4)?, n(4..6)?, n(6..8)?, n(8..10)?);
    // Days from civil (Howard Hinnant's algorithm).
    let y = if m <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86400 + h * 3600 + mi * 60 + s)
}

/// An RFC 3339 date as RDAP gives it ("2027-08-13T04:00:00Z").
fn rfc3339(d: &str) -> Option<i64> {
    let digits: String = d.chars().filter(char::is_ascii_digit).take(14).collect();
    unix(digits.get(..4)?.parse().ok()?, digits.get(4..)?)
}

/// The host, if it's a public name a registry could know.
pub(crate) fn public_host(url: &str) -> Option<String> {
    let host = reqwest::Url::parse(url).ok()?.host_str()?.to_lowercase();
    let local = [
        ".local",
        ".test",
        ".localhost",
        ".internal",
        ".lan",
        ".home.arpa",
        ".example",
        ".invalid",
    ];
    let ip = host.parse::<std::net::IpAddr>().is_ok() || host.starts_with('[');
    (!ip && host.contains('.') && !local.iter().any(|l| host.ends_with(l))).then_some(host)
}

/// Whether this computer is online: one of the hosts that say so answers, whatever it says.
pub(crate) async fn any_answers(http: &reqwest::Client, hosts: &[String]) -> bool {
    for host in hosts {
        let ask = http.head(host).timeout(Duration::from_secs(10));
        if ask.send().await.is_ok() {
            return true;
        }
    }
    false
}

/// The domain names to ask RDAP about, shortest first: a.b.example.co.uk
/// tries co.uk, example.co.uk, and so on, until a registry knows one.
fn candidates(host: &str) -> Vec<String> {
    let labels: Vec<&str> = host.split('.').collect();
    (2..=labels.len())
        .map(|n| labels[labels.len() - n..].join("."))
        .collect()
}

fn pagespeed_of(v: &Value) -> Option<PageSpeed> {
    let lh = &v["lighthouseResult"];
    let score = lh["categories"]["performance"]["score"].as_f64()?;
    let shown = |audit: &str| {
        lh["audits"][audit]["displayValue"]
            .as_str()
            .unwrap_or("not measured")
            .replace('\u{a0}', " ")
    };
    Some(PageSpeed {
        score: (score * 100.0).round() as u8,
        lcp: shown("largest-contentful-paint"),
        cls: shown("cumulative-layout-shift"),
        tbt: shown("total-blocking-time"),
        at: now(),
    })
}

/// How much of a home page is read to look for a PHP error printed into it.
const PAGE_HEAD: usize = 64 * 1024;

/// What the checks under way know, beyond what is settled in the database.
#[derive(Default)]
pub(crate) struct Watch {
    /// Sites being tried again, and when each first failed.
    checking: HashMap<i64, i64>,
    /// Sites whose last check didn't count because this computer was offline.
    pub(crate) offline: HashSet<i64>,
    /// When each site last answered, and whether it is on the public internet.
    answered: HashMap<i64, (Instant, bool)>,
    /// When this computer was last found offline, asked for a public site or a local one.
    not_online: HashMap<bool, Instant>,
    /// A `Changed::Monitors` is on its way.
    telling: bool,
}

/// WordPress.org in `Watch::answered`, beside the sites.
const WORDPRESS_ORG: i64 = 0;

/// An answer proves the connection a site needs: the public internet proves
/// both, a local site (which answers with no internet) only other local ones.
fn proves(answered_public: bool, public: bool) -> bool {
    answered_public || !public
}

impl Watch {
    /// Someone answered, so this computer is online as far as they prove it.
    fn heard(&mut self, id: i64, public: bool, public_ids: &HashSet<i64>) {
        self.answered.insert(id, (Instant::now(), public));
        self.offline
            .retain(|o| !proves(public, public_ids.contains(o)));
    }

    #[cfg(test)]
    pub(crate) fn set_offline(&mut self, id: i64) {
        self.offline.insert(id);
    }

    fn heard_since(&self, since: Instant, public: bool) -> bool {
        self.answered
            .values()
            .any(|&(at, p)| at >= since && proves(p, public))
    }

    /// The other site that answered last, within the last round or two.
    fn witness(&self, id: i64, public: bool) -> Option<i64> {
        self.answered
            .iter()
            .filter(|&(&other, &(at, p))| {
                other != id
                    && other != WORDPRESS_ORG
                    && proves(p, public)
                    && at.elapsed() < UPTIME_EVERY * 2
            })
            .max_by_key(|(_, (at, _))| *at)
            .map(|(&other, _)| other)
    }
}

/// One load of a page.
pub(crate) struct Load {
    pub(crate) started: Instant,
    at: i64,
    /// An HTTP answer came back, whatever it said.
    pub(crate) answered: bool,
    /// The start of the page, as much as was asked for.
    pub(crate) head: Vec<u8>,
    pub(crate) up: bool,
    pub(crate) status: u16,
    pub(crate) ms: i64,
    /// Why it's down, or the note on a site that refused the check.
    pub(crate) said: String,
    cert: Option<i64>,
    /// The site's clock, as its answer says.
    pub(crate) date: Option<i64>,
}

/// How a check of a home page ended.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Settled {
    Up {
        ms: i64,
        note: String,
    },
    Down(String),
    /// This computer is offline: nothing was recorded.
    Offline,
    /// WP Sites HQ is changing the site: its maintenance mode isn't downtime.
    Busy,
}

/// Up or down by what the home page answered, and what to say about it.
fn judge(status: u16, fatal: bool) -> (bool, String) {
    if status >= 500 {
        return (false, format!("The home page answered {status}."));
    }
    if fatal {
        return (false, "The home page shows a PHP fatal error.".into());
    }
    match status {
        401 | 403 | 429 => (
            true,
            format!(
                "Answered, but refused the check ({status}). A firewall or password may be blocking it."
            ),
        ),
        400.. => {
            let words = reqwest::StatusCode::from_u16(status)
                .ok()
                .and_then(|s| s.canonical_reason())
                .map(|w| format!(" ({})", w.to_lowercase()))
                .unwrap_or_default();
            (false, format!("The home page answered {status}{words}."))
        }
        _ => (true, String::new()),
    }
}

/// Far more time went by than the wait: the computer slept in between.
pub(crate) fn slept(before: i64, after: i64, wait: Duration) -> bool {
    after - before > wait.as_secs() as i64 + 60
}

/// Save when the certificate a check was given ends. A host with several servers can give
/// another one at each check: then the one that ends first stays until no server gave it for an hour.
pub(crate) fn saw_certificate(
    c: &Connection,
    site: i64,
    now: i64,
    end: i64,
) -> rusqlite::Result<()> {
    const KEPT: &str = "(cert_expires < ?2 AND cert_mixed_at BETWEEN ?3 - 86400 AND ?3
                         AND cert_seen_at BETWEEN ?3 - 3600 AND ?3)";
    c.prepare_cached(&format!(
        "INSERT INTO monitors (site_id, cert_expires, cert_seen_at) VALUES (?1, ?2, ?3)
         ON CONFLICT (site_id) DO UPDATE SET
             cert_mixed_at = iif(cert_expires > ?2 OR {KEPT}, ?3, cert_mixed_at),
             cert_expires = iif({KEPT}, cert_expires, ?2),
             cert_seen_at = iif({KEPT}, cert_seen_at, ?3)"
    ))?
    .execute([site, end, now])?;
    Ok(())
}

/// The site's own clock, unix seconds, as its answer says it.
pub(crate) fn site_clock(headers: &reqwest::header::HeaderMap) -> Option<i64> {
    let date = headers.get(reqwest::header::DATE)?.to_str().ok()?;
    let date = jiff::fmt::rfc2822::parse(date).ok()?;
    Some(date.timestamp().as_second())
}

impl Core {
    /// Load one of the site's pages once, as a visitor would, reading `max` bytes of it.
    pub(crate) async fn load_page(&self, site: &Site, url: &str, max: usize) -> Load {
        self.load_page_as(site, url, max, None).await
    }

    /// The same, naming itself as `agent` does.
    pub(crate) async fn load_page_as(
        &self,
        site: &Site,
        url: &str,
        max: usize,
        agent: Option<&str>,
    ) -> Load {
        let _permits = self.limits.acquire(&site.url).await;
        let (started, at) = (Instant::now(), now());
        let mut req = self.probe.get(url);
        if let Some(agent) = agent {
            req = req.header(reqwest::header::USER_AGENT, agent);
        }
        let r = match self.limits.execute(req).await {
            Ok(r) => r,
            Err(e) => {
                return Load {
                    started,
                    at,
                    answered: e.is_redirect(),
                    head: Vec::new(),
                    up: false,
                    status: 0,
                    ms: started.elapsed().as_millis() as i64,
                    said: crate::net::NetError::from(e).message.to_string(),
                    cert: None,
                    date: None,
                };
            }
        };
        let status = r.status().as_u16();
        let cert = r
            .extensions()
            .get::<reqwest::tls::TlsInfo>()
            .and_then(|t| t.peer_certificate())
            .and_then(not_after);
        let date = site_clock(r.headers());
        // The start of the page: a PHP fatal error with status 200 is printed there.
        let mut r = r;
        let mut head = Vec::new();
        while head.len() < max {
            match r.chunk().await {
                Ok(Some(c)) => head.extend_from_slice(&c),
                _ => break,
            }
        }
        let (up, said) = judge(status, crate::net::php_fatal(&head));
        Load {
            started,
            at,
            answered: true,
            head,
            up,
            status,
            ms: started.elapsed().as_millis() as i64,
            said,
            cert,
            date,
        }
    }

    pub(crate) fn heard(&self, id: i64, public: bool) {
        let public_ids = self
            .sites()
            .unwrap_or_default()
            .iter()
            .filter(|s| public_host(&s.url).is_some())
            .map(|s| s.id)
            .collect();
        self.watch.lock().unwrap().heard(id, public, &public_ids);
    }

    /// Whether this computer is online, asked because `site` didn't answer a
    /// request begun at `since`. Another site's answer since then settles it;
    /// then a site that answered not long ago, loaded again; then WordPress.org.
    pub(crate) async fn online(&self, site: &Site, since: Instant) -> bool {
        let _one = self.asking.lock().await;
        let public = public_host(&site.url).is_some();
        let witness = {
            let w = self.watch.lock().unwrap();
            if w.heard_since(since, public) {
                return true;
            }
            if w.not_online.get(&public).is_some_and(|at| *at >= since) {
                return false;
            }
            w.witness(site.id, public)
        };
        let asked = Instant::now();
        if let Some(other) = witness.and_then(|id| self.site(id).ok()) {
            let _permits = self.limits.acquire(&other.url).await;
            if self
                .limits
                .execute(self.probe.get(&other.url))
                .await
                .is_ok()
            {
                self.heard(other.id, public_host(&other.url).is_some());
                return true;
            }
        }
        if any_answers(&self.http, &self.feeds.online).await {
            self.heard(WORDPRESS_ORG, true);
            return true;
        }
        self.watch.lock().unwrap().not_online.insert(public, asked);
        false
    }

    /// A job is changing the site right now, or a restore: its visitors may see a maintenance page.
    fn changing(&self, id: i64) -> bool {
        self.restore_switches(id)
            || self
                .db(|c| {
                    c.query_row(
                "SELECT EXISTS (SELECT 1 FROM job_items WHERE site_id = ?1 AND state = 'running')",
                [id],
                |r| r.get(0),
            )
                })
                .unwrap_or(false)
    }

    /// The last check on record.
    fn last_settled(&self, id: i64) -> Option<Settled> {
        self.db(|c| {
            c.query_row(
                "SELECT up, ms, error FROM uptime WHERE site_id = ?1 ORDER BY rowid DESC LIMIT 1",
                [id],
                |r| {
                    Ok(if r.get(0)? {
                        Settled::Up {
                            ms: r.get(1)?,
                            note: r.get(2)?,
                        }
                    } else {
                        Settled::Down(r.get(2)?)
                    })
                },
            )
            .optional()
        })
        .ok()
        .flatten()
    }

    /// Check one home page until the answer is settled, and record it. While
    /// another check of the site runs, this waits for that one's answer.
    pub(crate) async fn settle(&self, site: &Site) -> Settled {
        let lock = self
            .check_locks
            .lock()
            .unwrap()
            .entry(site.id)
            .or_default()
            .clone();
        let Ok(_one) = lock.try_lock() else {
            drop(lock.lock().await);
            if self.watch.lock().unwrap().offline.contains(&site.id) {
                return Settled::Offline;
            }
            return self.last_settled(site.id).unwrap_or(Settled::Busy);
        };
        let settled = self.try_home(site).await;
        self.watch.lock().unwrap().checking.remove(&site.id);
        self.monitors_changed();
        settled
    }

    async fn try_home(&self, site: &Site) -> Settled {
        // Already down: one try a round, and one success brings it back.
        let known_down = matches!(self.last_settled(site.id), Some(Settled::Down(_)));
        let mut waits = self.retry_after.iter();
        let mut first_failed = None;
        loop {
            if self.changing(site.id) {
                return Settled::Busy;
            }
            let load = self.load_page(site, &site.url, PAGE_HEAD).await;
            if load.answered {
                self.heard(site.id, public_host(&site.url).is_some());
            } else if !self.online(site, load.started).await {
                self.watch.lock().unwrap().offline.insert(site.id);
                return Settled::Offline;
            }
            if load.up {
                self.record_home(site, &load, None);
                return Settled::Up {
                    ms: load.ms,
                    note: load.said,
                };
            }
            // A job may have started during the load, and its maintenance page answered.
            if self.changing(site.id) {
                return Settled::Busy;
            }
            let first = *first_failed.get_or_insert(load.at);
            let wait = if known_down { None } else { waits.next() };
            let Some(&wait) = wait else {
                self.record_home(site, &load, (!known_down).then_some(first));
                return Settled::Down(load.said);
            };
            self.watch.lock().unwrap().checking.insert(site.id, first);
            self.monitors_changed();
            let before = now();
            tokio::time::sleep(wait).await;
            if slept(before, now(), wait) {
                // A try from before the computer slept says nothing about now.
                waits = self.retry_after.iter();
                first_failed = None;
            }
        }
    }

    /// Save a settled check, and the site's health with it, so every screen agrees.
    fn record_home(&self, site: &Site, load: &Load, failed_at: Option<i64>) {
        let health = self.db(|c| {
            // Before the oldest checks go: their days are kept in short.
            crate::history::close_days(c, site.id)?;
            crate::history::checked(c, site.id, now(), load.up, &load.said, failed_at)?;
            c.execute(
                "INSERT INTO uptime (site_id, up, status, ms, error, failed_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![site.id, load.up, load.status, load.ms, load.said, failed_at],
            )?;
            c.execute(
                "DELETE FROM uptime WHERE site_id = ?1 AND at < unixepoch() - ?2",
                params![site.id, KEEP],
            )?;
            if let Some(end) = load.cert {
                saw_certificate(c, site.id, now(), end)?;
            } else if load.said == crate::net::EXPIRED {
                c.execute(
                    "UPDATE monitors SET cert_seen_at = ?2 WHERE site_id = ?1 AND cert_expires <= ?2",
                    params![site.id, now()],
                )?;
            }
            if load.up {
                c.execute(
                    "UPDATE sites SET health = 'ok', health_detail = ?2 WHERE id = ?1 AND health = 'down'",
                    params![site.id, crate::connect::answered(load.ms, &load.said)],
                )
            } else {
                c.execute(
                    "UPDATE sites SET health = 'down', health_detail = ?2
                     WHERE id = ?1 AND (health <> 'down' OR health_detail <> ?2)",
                    params![site.id, load.said],
                )
            }
        });
        if health.is_ok_and(|n| n > 0) {
            self.notify();
        }
    }

    /// Tell the window, once for the changes of the same moment.
    fn monitors_changed(&self) {
        if std::mem::replace(&mut self.watch.lock().unwrap().telling, true) {
            return;
        }
        let (watch, changed) = (self.watch.clone(), self.changed.clone());
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(250)).await;
            watch.lock().unwrap().telling = false;
            let _ = changed.send(Changed::Monitors);
        });
    }

    /// The last checks found this computer offline.
    pub(crate) fn is_offline(&self) -> bool {
        !self.watch.lock().unwrap().offline.is_empty()
    }

    /// The site is gone: forget what its checks knew.
    pub(crate) fn forget_checks(&self, id: i64) {
        self.check_locks.lock().unwrap().remove(&id);
        self.shares.lock().unwrap().remove(&id);
        let mut w = self.watch.lock().unwrap();
        w.checking.remove(&id);
        w.offline.remove(&id);
        w.answered.remove(&id);
    }

    /// When the site's domain expires, from its registry over RDAP.
    pub async fn check_domain(&self, site: &Site) -> Result<(), SiteError> {
        let asked = Instant::now();
        // The date it gave before for this same domain.
        let before: Option<String> = self.db(|c| {
            c.query_row(
                "SELECT domain FROM monitors WHERE site_id = ?1 AND domain_expires IS NOT NULL",
                [site.id],
                |r| r.get(0),
            )
            .optional()
        })?;
        let (domain, expires, note) = match public_host(&site.url) {
            None => (None, None, LOCAL.to_string()),
            Some(host) => match self.rdap(&host).await {
                Some(found)
                    if found.1.is_some()
                        || !before.is_some_and(|d| candidates(&host).contains(&d)) =>
                {
                    found
                }
                // An answer without the date, where there was one, is no answer.
                Some(_) => return self.domain_silent(site),
                None if !self.online(site, asked).await => return Ok(()),
                // Keep the date it gave before.
                None => return self.domain_silent(site),
            },
        };
        self.db(|c| {
            c.execute(
                "INSERT INTO monitors (site_id, domain, domain_expires, domain_note, domain_at, domain_seen_at)
                 VALUES (?1, ?2, ?3, ?4, unixepoch(), iif(?3 IS NULL, NULL, unixepoch()))
                 ON CONFLICT (site_id) DO UPDATE SET domain = excluded.domain,
                 domain_expires = excluded.domain_expires, domain_note = excluded.domain_note,
                 domain_at = excluded.domain_at, domain_seen_at = excluded.domain_seen_at",
                params![site.id, domain, expires, note],
            )
        })?;
        Ok(())
    }

    /// The registry didn't say: the date it gave before stays, and when that was.
    fn domain_silent(&self, site: &Site) -> Result<(), SiteError> {
        self.db(|c| {
            c.execute(
                "INSERT INTO monitors (site_id, domain_note, domain_at) VALUES (?1, ?2, unixepoch())
                 ON CONFLICT (site_id) DO UPDATE SET domain_note = excluded.domain_note,
                 domain_at = excluded.domain_at",
                params![
                    site.id,
                    "The domain registry didn't answer. It's asked again tomorrow."
                ],
            )
        })?;
        Ok(())
    }

    /// The domain, when it expires, and why there's no date. None: no answer.
    async fn rdap(&self, host: &str) -> Option<(Option<String>, Option<i64>, String)> {
        let mut silent = false;
        for name in candidates(host) {
            let url = format!("{}/domain/{name}", self.feeds.rdap);
            // The probe client: rdap.org redirects to each registry's own server.
            let Ok(r) = self.probe.get(&url).send().await else {
                return None;
            };
            let status = r.status();
            if !status.is_success() {
                // Busy or broken is not "no such domain".
                silent |= status.as_u16() == 429 || status.is_server_error();
                continue;
            }
            let Ok(v) = r.json::<Value>().await else {
                silent = true;
                continue;
            };
            let expires = v["events"].as_array().and_then(|events| {
                events
                    .iter()
                    .find(|e| e["eventAction"] == "expiration")
                    .and_then(|e| e["eventDate"].as_str())
                    .and_then(rfc3339)
            });
            if expires.is_some() {
                return Some((Some(name), expires, String::new()));
            }
        }
        if silent {
            return None;
        }
        Some((
            None,
            None,
            "The domain's registry doesn't share when it expires.".into(),
        ))
    }

    /// Google PageSpeed for a phone. Takes up to a minute; no key needed, but
    /// Google limits how often it answers without one.
    pub async fn run_pagespeed(&self, id: i64) -> Result<PageSpeed, SiteError> {
        let site = self.site(id)?;
        if public_host(&site.url).is_none() {
            return Err(plain(
                "PageSpeed can only test sites on the public internet.",
            ));
        }
        let r = self
            .http
            .get(&self.feeds.pagespeed)
            .query(&[
                ("url", site.url.as_str()),
                ("strategy", "mobile"),
                ("category", "performance"),
            ])
            .timeout(Duration::from_secs(120))
            .send()
            .await
            .map_err(crate::net::NetError::from)?;
        let status = r.status().as_u16();
        let v: Value = r.json().await.unwrap_or_default();
        let ps = match (status, pagespeed_of(&v)) {
            (200, Some(ps)) => ps,
            (429, _) => {
                return Err(plain(
                    "Google's shared daily limit for PageSpeed tests without a key is used up. Try again tomorrow.",
                ));
            }
            _ => {
                let said = v["error"]["message"].as_str().unwrap_or("no reason given");
                return Err(plain(format!("PageSpeed couldn't test the site: {said}")));
            }
        };
        let json = serde_json::to_string(&ps).expect("plain data");
        self.db(|c| {
            c.execute(
                "INSERT INTO monitors (site_id, pagespeed, pagespeed_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT (site_id) DO UPDATE SET pagespeed = excluded.pagespeed,
                 pagespeed_at = excluded.pagespeed_at",
                params![id, json, ps.at],
            )
        })?;
        let _ = self.changed.send(Changed::Monitors);
        Ok(ps)
    }

    /// Every site's monitors.
    pub fn monitors(&self) -> Result<Vec<Monitor>, SiteError> {
        let sites = self.sites()?;
        let (checking, offline) = {
            let w = self.watch.lock().unwrap();
            (w.checking.clone(), w.offline.clone())
        };
        self.db(|c| {
            let mut out = Vec::with_capacity(sites.len());
            for s in &sites {
                let mut m = Monitor {
                    site_id: s.id,
                    public: public_host(&s.url).is_some(),
                    checking_since: checking.get(&s.id).copied(),
                    offline: offline.contains(&s.id),
                    ..Default::default()
                };
                let mut rowid = 0;
                if let Some((newest, at, up, status, ms, error)) = c
                    .prepare_cached(
                        "SELECT rowid, at, up, status, ms, error FROM uptime WHERE site_id = ?1 ORDER BY rowid DESC LIMIT 1",
                    )?
                    .query_row([s.id], |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
                    })
                    .optional()?
                {
                    rowid = newest;
                    (m.checked_at, m.up, m.status, m.ms) = (Some(at), Some(up), status, ms);
                    *(if up { &mut m.note } else { &mut m.error }) = error;
                }
                let until = (rowid, now() / COUNTED_FOR);
                let kept = self.shares.lock().unwrap().get(&s.id).cloned();
                (m.uptime_day, m.uptime_month, m.day) = match kept {
                    Some((of, shares)) if of == until => shares,
                    _ => {
                        let shares = shares(c, s.id)?;
                        self.shares.lock().unwrap().insert(s.id, (until, shares.clone()));
                        shares
                    }
                };
                if m.up == Some(false) {
                    m.down_since = c.query_row(
                        "SELECT min(coalesce(failed_at, at)) FROM uptime WHERE site_id = ?1 AND up = 0
                         AND rowid > coalesce((SELECT max(rowid) FROM uptime WHERE site_id = ?1 AND up = 1), 0)",
                        [s.id],
                        |r| r.get(0),
                    )?;
                }
                if let Some((cert, domain, expires, note, ps, cert_seen, domain_seen)) = c
                    .query_row(
                        "SELECT cert_expires, domain, domain_expires, domain_note, pagespeed, cert_seen_at, domain_seen_at
                         FROM monitors WHERE site_id = ?1",
                        [s.id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?, r.get(5)?, r.get(6)?)),
                    )
                    .optional()?
                {
                    (m.cert_expires, m.domain, m.domain_expires, m.domain_note) = (cert, domain, expires, note);
                    (m.cert_seen, m.domain_seen) = (cert_seen, domain_seen);
                    m.pagespeed = ps.and_then(|p| serde_json::from_str(&p).ok());
                }
                out.push(m);
            }
            Ok(out)
        })
    }

    /// Settle one home page, then look up its domain when that is `due`.
    async fn check_home_and_domain(&self, site: &Site, due: bool) {
        let settled = self.settle(site).await;
        // Back up: the 15 minute check says how the connection is; don't leave that for later.
        if site.health == Health::Down
            && let Settled::Up { ms, note } = &settled
        {
            let _work = self.working().await;
            self.check_connected(site.id, Some(crate::connect::answered(*ms, note)))
                .await;
        }
        if due && settled != Settled::Offline {
            let _ = self.check_domain(site).await;
        }
    }

    /// Check one site's home page until it is settled, and look up its domain
    /// now (a row's "Check again").
    pub async fn check_monitor(&self, id: i64) -> Result<(), SiteError> {
        self.check_home_and_domain(&self.site(id)?, true).await;
        self.problems_changed();
        let _ = self.changed.send(Changed::Monitors);
        Ok(())
    }

    /// Check every home page until each is settled, and look up domains not
    /// looked up for a day (or every domain, when `all`). The window hears of
    /// each result as it comes. A site WP Sites HQ is changing right now is
    /// skipped: a safe update puts it in maintenance mode, which isn't downtime.
    pub async fn check_monitors(self: &Arc<Self>, all: bool) {
        let Ok(sites) = self.sites() else { return };
        let batch = self.batch();
        let fresh: Vec<i64> = self
            .db(|c| {
                let mut stmt = c.prepare_cached(
                    "SELECT site_id FROM monitors WHERE domain_at BETWEEN unixepoch() - ?1 AND unixepoch()
                     -- Past its end since it was asked: ask whether it was renewed.
                     AND NOT coalesce(domain_expires BETWEEN domain_at AND unixepoch(), 0)",
                )?;
                stmt.query_map([DOMAIN_EVERY], |r| r.get(0))?.collect()
            })
            .unwrap_or_default();
        let mut set = tokio::task::JoinSet::new();
        for site in sites {
            let core = self.clone();
            let due = all || !fresh.contains(&site.id);
            set.spawn(async move { core.check_home_and_domain(&site, due).await });
        }
        while set.join_next().await.is_some() {}
        // Before the window hears of the round, as it then tells what is new.
        drop(batch);
        let _ = self.changed.send(Changed::Monitors);
    }
}

/// What the tray and the window say while this computer is offline.
pub const OFFLINE: &str = "This computer is offline. Checks are paused.";

/// The tray's line: "All 4 sites up", or "1 site down: Corner Bakery".
/// `sites` are (id, name).
pub fn tray_line(monitors: &[Monitor], sites: &[(i64, &str)]) -> String {
    let named = |is: fn(&Monitor) -> bool| -> Vec<&str> {
        sites
            .iter()
            .filter(|s| monitors.iter().any(|m| m.site_id == s.0 && is(m)))
            .map(|s| s.1)
            .collect()
    };
    if !named(|m| m.offline).is_empty() {
        return OFFLINE.into();
    }
    let down = named(|m| m.up == Some(false));
    let again = named(|m| m.checking_since.is_some());
    let up = named(|m| m.up == Some(true)).len();
    match (down.len(), sites.len()) {
        (_, 0) => "No sites yet".into(),
        (1, _) => format!("1 site down: {}", down[0]),
        (n, _) if n > 1 => format!("{n} sites down: {}", down.join(", ")),
        _ if !again.is_empty() => format!("Checking again: {}", again.join(", ")),
        (_, n) if up < n => format!("{up} of {n} sites up, the rest not checked yet"),
        (_, 1) => "Your site is up".into(),
        (_, n) => format!("All {n} sites up"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Options;
    use crate::security::Feeds;
    use crate::testsite::TestSite;
    use axum::extract::Path;
    use axum::response::IntoResponse;
    use serde_json::json;

    #[test]
    fn certificate_expiry_is_read_from_der() {
        let mut params = rcgen::CertificateParams::new(vec!["mc-a.local".into()]).unwrap();
        params.not_after = rcgen::date_time_ymd(2027, 3, 14);
        let key = rcgen::KeyPair::generate().unwrap();
        let cert = params.self_signed(&key).unwrap();
        assert_eq!(not_after(cert.der()), Some(1_804_982_400));
        params.not_after = rcgen::date_time_ymd(2051, 1, 2);
        let cert = params.self_signed(&key).unwrap();
        assert_eq!(
            not_after(cert.der()),
            Some(2_556_230_400),
            "GeneralizedTime after 2049"
        );
        assert_eq!(not_after(&[0x30, 0x05, 0x01]), None);
        assert_eq!(not_after(b""), None);
    }

    #[test]
    fn the_tray_says_what_is_down() {
        let sites = [(1, "MC A"), (2, "Corner Bakery")];
        let m = |id, up: Option<bool>| Monitor {
            site_id: id,
            up,
            ms: 412,
            error: "The site didn't answer.".into(),
            ..Default::default()
        };
        assert_eq!(tray_line(&[], &[]), "No sites yet");
        assert_eq!(
            tray_line(&[m(1, Some(true))], &sites[..1]),
            "Your site is up"
        );
        assert_eq!(
            tray_line(&[m(1, Some(true)), m(2, None)], &sites),
            "1 of 2 sites up, the rest not checked yet"
        );
        assert_eq!(
            tray_line(&[m(1, Some(true)), m(2, Some(true))], &sites),
            "All 2 sites up"
        );
        let again = Monitor {
            checking_since: Some(5),
            ..m(2, Some(true))
        };
        assert_eq!(
            tray_line(&[m(1, Some(true)), again], &sites),
            "Checking again: Corner Bakery"
        );
        let offline = Monitor {
            offline: true,
            ..m(2, Some(false))
        };
        assert_eq!(tray_line(&[m(1, Some(true)), offline], &sites), OFFLINE);
        assert_eq!(
            tray_line(&[m(1, Some(true)), m(2, Some(false))], &sites),
            "1 site down: Corner Bakery"
        );
        assert_eq!(
            tray_line(&[m(1, Some(false)), m(2, Some(false))], &sites),
            "2 sites down: MC A, Corner Bakery"
        );
    }

    #[test]
    fn dates_hosts_and_domains() {
        assert_eq!(rfc3339("2027-08-13T04:00:00Z"), Some(1_818_129_600));
        assert_eq!(rfc3339("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(public_host("https://mc-a.local/"), None);
        assert_eq!(public_host("http://127.0.0.1:8881"), None);
        assert_eq!(public_host("https://localhost"), None);
        assert_eq!(
            public_host("https://Shop.Example.co.uk/x").as_deref(),
            Some("shop.example.co.uk")
        );
        assert_eq!(
            candidates("shop.example.co.uk"),
            ["co.uk", "example.co.uk", "shop.example.co.uk"]
        );
        let ps = pagespeed_of(&json!({ "lighthouseResult": {
            "categories": { "performance": { "score": 0.874 } },
            "audits": { "largest-contentful-paint": { "displayValue": "2.4\u{a0}s" }, "cumulative-layout-shift": { "displayValue": "0.01" } } } }))
        .unwrap();
        assert_eq!(
            (ps.score, ps.lcp.as_str(), ps.cls.as_str(), ps.tbt.as_str()),
            (87, "2.4 s", "0.01", "not measured")
        );
        assert!(pagespeed_of(&json!({ "error": {} })).is_none());
    }

    async fn feeds() -> String {
        let app = axum::Router::new()
            .route(
                "/domain/{name}",
                axum::routing::get(|Path(name): Path<String>| async move {
                    match name.as_str() {
                        "example.com" => axum::Json(json!({ "events": [
                            { "eventAction": "registration", "eventDate": "1995-08-14T04:00:00Z" },
                            { "eventAction": "expiration", "eventDate": "2027-08-13T04:00:00Z" }] }))
                        .into_response(),
                        "busy.com" => axum::http::StatusCode::SERVICE_UNAVAILABLE.into_response(),
                        "blank.com" => axum::Json(json!({ "events": [] })).into_response(),
                        "broken.com" => "<html>".into_response(),
                        _ => axum::http::StatusCode::NOT_FOUND.into_response(),
                    }
                }),
            )
            .route(
                "/pagespeed",
                axum::routing::get(|q: axum::extract::Query<std::collections::HashMap<String, String>>| async move {
                    if q["url"].contains("busy") {
                        return (axum::http::StatusCode::TOO_MANY_REQUESTS, "{}").into_response();
                    }
                    axum::Json(json!({ "lighthouseResult": { "categories": { "performance": { "score": 0.5 } }, "audits": {} } })).into_response()
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        url
    }

    /// The month's share is read from the days that are kept in short. It is what counting every
    /// check of the month says, with days closed or not and the month beginning inside a day.
    #[tokio::test]
    async fn the_share_of_a_month_is_the_same_as_from_every_check() {
        let home = tempfile::tempdir().unwrap();
        let core = Core::start(home.path(), Options::default()).await.unwrap();
        core.db(|c| {
            for id in 1..=4 {
                c.execute(
                    "INSERT INTO sites (id, name, url, api_url, mode) VALUES (?1, 'S', 'https://s' || ?1 || '.test', '', 'basic')",
                    [id],
                )?;
            }
            // Site 1: 40 days. 2: only today. 3: ended 35 days ago. 4: never checked.
            for (id, from, to) in [(1, 40 * 86400, 0), (2, 1800, 0), (3, 40 * 86400, 35 * 86400)] {
                c.execute(
                    "WITH RECURSIVE t (at) AS (SELECT unixepoch() - ?2 UNION ALL SELECT at + 907 FROM t WHERE at + 907 <= unixepoch() - ?3)
                     INSERT INTO uptime (site_id, at, up, status, ms) SELECT ?1, at, at % 7 <> 0, 200, 90 FROM t",
                    params![id, from, to],
                )?;
            }
            Ok(())
        })
        .unwrap();
        let same = |when: &str| {
            let month: Vec<Option<f64>> = core
                .monitors()
                .unwrap()
                .iter()
                .map(|m| m.uptime_month)
                .collect();
            for (i, share) in month.iter().enumerate() {
                let every: Option<f64> = core
                    .db(|c| {
                        c.query_row(
                            "SELECT avg(up) * 100 FROM uptime WHERE site_id = ?1 AND at > unixepoch() - 30 * 86400",
                            [i as i64 + 1],
                            |r| r.get(0),
                        )
                    })
                    .unwrap();
                assert_eq!(share.is_some(), every.is_some(), "{when}, site {}", i + 1);
                let (a, b) = (share.unwrap_or(0.0), every.unwrap_or(0.0));
                assert!((a - b).abs() < 1e-6, "{when}, site {}: {a}, {b}", i + 1);
            }
        };
        same("no day closed");
        core.db(|c| (1..=4).try_for_each(|id| crate::history::close_days(c, id)))
            .unwrap();
        let days = "SELECT count(*) FROM site_days WHERE site_id = 1";
        assert!(
            core.db(|c| c.query_row(days, [], |r| r.get::<_, i64>(0)))
                .unwrap()
                >= 39
        );
        // Counted again: a new check came in.
        let check = |c: &Connection| {
            c.execute(
                "INSERT INTO uptime (site_id, up, status, ms) VALUES (1, 0, 500, 90)",
                [],
            )
        };
        core.db(check).unwrap();
        same("the days closed");
        // It reads them there: the checks inside a closed day aren't needed any more.
        let count = || core.db(|c| shares(c, 1)).unwrap();
        let before = count();
        core.db(|c| {
            c.execute(
                "DELETE FROM uptime WHERE site_id = 1 AND at BETWEEN unixepoch() - 20 * 86400 AND unixepoch() - 10 * 86400",
                [],
            )
        })
        .unwrap();
        assert_eq!(count(), before);
        // Between two checks nothing is counted again, until the clock moved on.
        core.db(|c| {
            c.execute(
                "DELETE FROM uptime WHERE site_id = 1 AND up = 0 AND at < unixepoch() - 60",
                [],
            )
        })
        .unwrap();
        let day = || core.monitors().unwrap()[0].uptime_day.unwrap();
        let kept = day();
        for ((_, at), _) in core.shares.lock().unwrap().values_mut() {
            assert!(*at > 0, "it was counted for a time");
            *at -= 1;
        }
        assert!(day() > kept, "{kept}, {}", day());
    }

    #[tokio::test]
    async fn uptime_domains_and_pagespeed_are_recorded() {
        let feed = feeds().await;
        let home = tempfile::tempdir().unwrap();
        let opts = Options {
            keychain: Ok(keyring_core::mock::Store::new().unwrap()),
            feeds: Feeds {
                rdap: feed.clone(),
                online: vec![feed.clone()],
                pagespeed: format!("{feed}/pagespeed"),
                ..Default::default()
            },
            ..Default::default()
        };
        let core = Core::start(home.path(), opts).await.unwrap();
        let site = TestSite::start().await;
        let browser = |url: &str| {
            let url = url.to_string();
            tokio::spawn(async move { reqwest::get(url).await });
            Ok(())
        };
        let s = core.add_site_oauth(&site.url, browser).await.unwrap();
        let mut events = core.subscribe();
        core.check_monitors(false).await;
        assert!(matches!(events.recv().await, Ok(Changed::Monitors)));
        let m = core.monitors().unwrap().remove(0);
        assert_eq!((m.up, m.status, m.down_since), (Some(true), 200, None));
        assert_eq!((m.uptime_day, m.uptime_month), (Some(100.0), Some(100.0)));
        assert_eq!(m.cert_expires, None, "plain http has no certificate");
        assert_eq!(m.domain_note, LOCAL, "127.0.0.1 has no domain");
        assert!(!m.public);

        site.state().home_status = 503;
        core.check_monitors(false).await;
        core.check_monitors(false).await;
        let m = core.monitors().unwrap().remove(0);
        assert_eq!((m.up, m.status), (Some(false), 503));
        assert_eq!(m.error, "The home page answered 503.");
        assert!(m.down_since.is_some());
        assert!((m.uptime_day.unwrap() - 100.0 / 3.0).abs() < 0.01);
        // All three checks fall in this hour: the last slot, down at least once, timed by the one up check.
        assert_eq!(m.day.len(), 24);
        assert!(m.day[..23].iter().all(Option::is_none));
        let hour = m.day[23].unwrap();
        assert!(!hour.up);
        assert!(hour.ms.is_some());
        // A PHP fatal error on the page with status 200 is down too: visitors see only the error.
        site.state().home_status = 200;
        site.state().php_fatal = true;
        core.check_monitor(s.id).await.unwrap();
        let m = core.monitors().unwrap().remove(0);
        assert_eq!((m.up, m.status), (Some(false), 200));
        assert_eq!(m.error, "The home page shows a PHP fatal error.");
        site.state().php_fatal = false;
        site.state().home_status = 200;
        core.check_monitor(s.id).await.unwrap();
        assert_eq!(core.monitors().unwrap()[0].down_since, None, "up again");

        // While WP Sites HQ changes the site (a safe update's maintenance mode), its home page isn't checked.
        site.state().home_status = 503;
        core.db(|c| {
            c.execute("INSERT INTO jobs (title) VALUES ('update')", [])?;
            c.execute(
                "INSERT INTO job_items (job_id, site_id, site_name, action, label, state) VALUES (?1, ?2, 'x', '{\"do\":\"update_core\"}', 'Update WordPress', 'running')",
                params![c.last_insert_rowid(), s.id],
            )
        })
        .unwrap();
        core.check_monitors(false).await;
        let m = core.monitors().unwrap().remove(0);
        assert_eq!(
            (m.up, m.down_since),
            (Some(true), None),
            "not down while it updates"
        );
        core.db(|c| c.execute("UPDATE job_items SET state = 'done'", []))
            .unwrap();
        core.check_monitors(false).await;
        assert_eq!(
            core.monitors().unwrap()[0].up,
            Some(false),
            "checked again after"
        );
        site.state().home_status = 200;

        // A public domain: the registry knows example.com, not www.example.com's co-names.
        let public = Site {
            url: "https://www.example.com".into(),
            ..core.site(s.id).unwrap()
        };
        core.check_domain(&public).await.unwrap();
        let m = core.monitors().unwrap().remove(0);
        assert_eq!(
            (m.domain.as_deref(), m.domain_expires),
            (Some("example.com"), Some(1_818_129_600))
        );
        let unknown = Site {
            url: "https://shop.unknown-registry.xyz".into(),
            ..public
        };
        core.check_domain(&unknown).await.unwrap();
        assert_eq!(
            core.monitors().unwrap()[0].domain_note,
            "The domain's registry doesn't share when it expires."
        );

        // A registry that is busy, broken or answers without a date says nothing: the date it gave
        // stays, with when it gave it.
        for name in ["busy.com", "broken.com", "blank.com"] {
            core.db(|c| {
                c.execute(
                    "UPDATE monitors SET domain = ?1, domain_expires = 5000, domain_seen_at = 40, domain_note = ''",
                    [name],
                )
            })
            .unwrap();
            let silent = Site {
                url: format!("https://www.{name}"),
                ..core.site(s.id).unwrap()
            };
            core.check_domain(&silent).await.unwrap();
            let m = core.monitors().unwrap().remove(0);
            assert_eq!(
                (m.domain.as_deref(), m.domain_expires, m.domain_seen),
                (Some(name), Some(5000), Some(40))
            );
            assert_eq!(
                m.domain_note,
                "The domain registry didn't answer. It's asked again tomorrow."
            );
        }

        let err = core.run_pagespeed(s.id).await.unwrap_err();
        assert_eq!(
            err.to_string(),
            "PageSpeed can only test sites on the public internet."
        );
        core.db(|c| c.execute("UPDATE sites SET url = 'https://shop.example.com'", []))
            .unwrap();
        assert_eq!(core.run_pagespeed(s.id).await.unwrap().score, 50);
        assert_eq!(
            core.monitors().unwrap()[0]
                .pagespeed
                .as_ref()
                .unwrap()
                .score,
            50
        );
        core.db(|c| c.execute("UPDATE sites SET url = 'https://busy.example.com'", []))
            .unwrap();
        assert!(
            core.run_pagespeed(s.id)
                .await
                .unwrap_err()
                .to_string()
                .starts_with("Google's shared daily limit")
        );
    }

    /// A home page that answers with the next status in the list (the last one
    /// stays); 0 closes the connection without an answer.
    struct Page {
        url: String,
        next: Arc<std::sync::Mutex<Vec<u16>>>,
        hits: Arc<std::sync::atomic::AtomicUsize>,
    }

    impl Page {
        async fn start(statuses: &[u16]) -> Self {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let page = Page {
                url: format!("http://{}", listener.local_addr().unwrap()),
                next: Arc::new(std::sync::Mutex::new(statuses.to_vec())),
                hits: Default::default(),
            };
            let (next, hits) = (page.next.clone(), page.hits.clone());
            tokio::spawn(async move {
                while let Ok((mut c, _)) = listener.accept().await {
                    let _ = c.read(&mut [0; 4096]).await;
                    hits.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let status = {
                        let mut n = next.lock().unwrap();
                        if n.len() > 1 { n.remove(0) } else { n[0] }
                    };
                    if status != 0 {
                        let answer = format!(
                            "HTTP/1.1 {status} x\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                        );
                        let _ = c.write_all(answer.as_bytes()).await;
                    }
                }
            });
            page
        }

        fn say(&self, statuses: &[u16]) {
            *self.next.lock().unwrap() = statuses.to_vec();
        }

        fn hits(&self) -> usize {
            self.hits.load(std::sync::atomic::Ordering::SeqCst)
        }
    }

    /// Sites on local pages, and the host that says whether this computer is online.
    struct Fleet {
        _home: tempfile::TempDir,
        core: Arc<Core>,
        online: Page,
    }

    impl Fleet {
        async fn start(pages: &[&Page]) -> Self {
            Self::with_waits(pages, [Duration::from_millis(5); 2]).await
        }

        async fn with_waits(pages: &[&Page], retry_after: [Duration; 2]) -> Self {
            let online = Page::start(&[200]).await;
            let home = tempfile::tempdir().unwrap();
            let opts = Options {
                keychain: Ok(keyring_core::mock::Store::new().unwrap()),
                feeds: Feeds {
                    // The first host never answers: the second one is asked.
                    online: vec!["http://127.0.0.1:9".into(), online.url.clone()],
                    ..Default::default()
                },
                retry_after,
                ..Default::default()
            };
            let core = Core::start(home.path(), opts).await.unwrap();
            // These sites have no password saved, so they need a new sign-in too: not told here.
            core.save_app_settings(&crate::business::AppSettings {
                notices: crate::alerts::Notices {
                    sign_in: false,
                    ..Default::default()
                },
                ..Default::default()
            })
            .unwrap();
            for (i, p) in pages.iter().enumerate() {
                core.db(|c| {
                    c.execute(
                        "INSERT INTO sites (url, name, mode, api_url, health) VALUES (?1, ?2, 'basic', '', 'ok')",
                        params![p.url, format!("Site {}", i + 1)],
                    )
                })
                .unwrap();
            }
            Fleet {
                _home: home,
                core,
                online,
            }
        }

        /// One round, and the notices after it.
        async fn round(&self) -> Vec<String> {
            self.core.check_monitors(false).await;
            self.news()
        }

        /// The titles of the notice a window would show now.
        fn news(&self) -> Vec<String> {
            let notice = self.core.alerts_to_tell();
            notice.into_iter().map(|n| n.title).collect()
        }

        fn monitor(&self, id: i64) -> Monitor {
            let mut all = self.core.monitors().unwrap().into_iter();
            all.find(|m| m.site_id == id).unwrap()
        }

        fn health(&self, id: i64) -> Health {
            self.core.site(id).unwrap().health
        }

        fn rows(&self) -> i64 {
            self.core
                .db(|c| c.query_row("SELECT count(*) FROM uptime", [], |r| r.get(0)))
                .unwrap()
        }
    }

    #[tokio::test]
    async fn one_failure_then_success_stays_up_with_no_notice() {
        let page = Page::start(&[503, 0, 200]).await;
        let f = Fleet::start(&[&page]).await;
        assert!(f.round().await.is_empty());
        let m = f.monitor(1);
        assert_eq!((m.up, m.uptime_day), (Some(true), Some(100.0)));
        assert_eq!(
            (page.hits(), f.rows()),
            (3, 1),
            "only the success is recorded"
        );
        assert_eq!(m.checking_since, None);
        assert_eq!(f.health(1), Health::Ok);
    }

    #[tokio::test]
    async fn three_failures_are_down_since_the_first_and_one_success_ends_it() {
        let page = Page::start(&[200]).await;
        let f = Fleet::with_waits(&[&page], [Duration::from_millis(1100); 2]).await;
        f.round().await;
        page.say(&[503]);
        let before = now();
        // While it is tried again it is neither up nor down, and the last settled state stays.
        let core = f.core.clone();
        let round = tokio::spawn(async move { core.check_monitors(false).await });
        tokio::time::sleep(Duration::from_millis(500)).await;
        let m = f.monitor(1);
        assert_eq!((m.up, m.uptime_day), (Some(true), Some(100.0)));
        assert!(
            m.checking_since
                .is_some_and(|at| (before..=before + 1).contains(&at))
        );
        assert!(f.news().is_empty());
        // Another check of the site waits for the same answer instead of loading it too.
        f.core.check_monitor(1).await.unwrap();
        round.await.unwrap();
        assert_eq!(page.hits(), 4);
        assert_eq!(f.news(), ["Site 1 is down"]);
        let m = f.monitor(1);
        assert_eq!((m.up, m.checking_since), (Some(false), None));
        assert!(
            m.down_since.unwrap() <= before + 1,
            "since the first failed try"
        );
        assert!(m.checked_at.unwrap() >= before + 2);
        assert_eq!(f.health(1), Health::Down);

        // Known down: one try a round, said once.
        assert!(f.round().await.is_empty());
        assert_eq!(page.hits(), 5);
        assert_eq!(f.monitor(1).down_since, m.down_since);
        page.say(&[200]);
        assert_eq!(f.round().await, ["Site 1 is back up"]);
        assert_ne!(f.health(1), Health::Down);
        assert!(f.round().await.is_empty());
    }

    #[tokio::test]
    async fn offline_records_nothing_and_says_nothing() {
        let (a, b) = (Page::start(&[200]).await, Page::start(&[200]).await);
        let f = Fleet::start(&[&a, &b]).await;
        b.say(&[503]);
        assert_eq!(f.round().await, ["Site 2 is down"]);
        let rows = f.rows();
        for p in [&a, &b, &f.online] {
            p.say(&[0]);
        }
        let hits = a.hits();
        assert!(f.round().await.is_empty());
        f.core.check_site(1).await;
        assert_eq!(f.rows(), rows);
        assert_eq!(a.hits(), hits + 2, "no retries while offline");
        for id in [1, 2] {
            let m = f.monitor(id);
            assert!(m.offline);
            assert_eq!(m.up, Some(id == 1), "the last settled state stays");
        }
        assert_eq!((f.health(1), f.health(2)), (Health::Ok, Health::Down));

        // Back online: only the site that was down before comes back.
        for p in [&a, &b, &f.online] {
            p.say(&[200]);
        }
        assert_eq!(f.round().await, ["Site 2 is back up"]);
        assert!(!f.monitor(1).offline && !f.monitor(2).offline);
    }

    #[tokio::test]
    async fn one_site_failing_while_another_answers_is_really_down() {
        let (a, b) = (Page::start(&[200]).await, Page::start(&[0]).await);
        let f = Fleet::start(&[&a, &b]).await;
        // Even where WordPress.org is blocked: the other site proves the connection.
        f.online.say(&[0]);
        f.round().await;
        f.round().await;
        assert_eq!(f.monitor(2).up, Some(false));
        assert!(!f.monitor(2).offline);
        assert_eq!(f.monitor(1).up, Some(true));

        // The only site, and the internet works: down too.
        let c = Page::start(&[0]).await;
        let f = Fleet::start(&[&c]).await;
        assert_eq!(f.round().await, ["Site 1 is down"]);
    }

    #[tokio::test]
    async fn a_computer_that_sleeps_between_tries_says_nothing() {
        let (a, b) = (Page::start(&[200]).await, Page::start(&[200]).await);
        let f = Fleet::with_waits(&[&a, &b], [Duration::from_millis(300); 2]).await;
        f.round().await;
        // Site 2 fails a try while site 1 answers; then the connection goes, as after a wake.
        b.say(&[0]);
        let core = f.core.clone();
        let round = tokio::spawn(async move { core.check_monitors(false).await });
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert!(f.monitor(2).checking_since.is_some());
        a.say(&[0]);
        f.online.say(&[0]);
        round.await.unwrap();
        assert!(f.news().is_empty());
        let m = f.monitor(2);
        assert_eq!(
            (m.up, m.offline, m.checking_since),
            (Some(true), true, None)
        );

        // Tries from before a sleep don't count with those after it.
        let wait = Duration::from_secs(20);
        assert!(!slept(100, 125, wait));
        assert!(slept(100, 4000, wait));
    }

    #[test]
    fn a_local_site_does_not_prove_the_internet() {
        let mut w = Watch::default();
        let start = Instant::now();
        let public = HashSet::from([2, 3]);
        w.offline.extend([1, 2]);
        w.heard(1, false, &public);
        assert!(w.heard_since(start, false) && !w.heard_since(start, true));
        assert_eq!(w.offline, HashSet::from([2]));
        assert_eq!((w.witness(2, true), w.witness(4, false)), (None, Some(1)));
        w.heard(3, true, &public);
        assert!(w.heard_since(start, true) && w.offline.is_empty());
        assert_eq!(w.witness(2, true), Some(3));
    }

    #[tokio::test]
    async fn a_missing_page_is_down_and_a_refused_check_is_up_with_a_note() {
        let (gone, refused) = (Page::start(&[404]).await, Page::start(&[403]).await);
        let f = Fleet::start(&[&gone, &refused]).await;
        assert_eq!(f.round().await, ["Site 1 is down"]);
        let m = f.monitor(1);
        assert_eq!(m.error, "The home page answered 404 (not found).");
        let m = f.monitor(2);
        assert_eq!((m.up, m.status, m.error.as_str()), (Some(true), 403, ""));
        assert_eq!(
            m.note,
            "Answered, but refused the check (403). A firewall or password may be blocking it."
        );
        assert_eq!(judge(410, false).1, "The home page answered 410 (gone).");
        assert_eq!(
            judge(418, false),
            (false, "The home page answered 418 (i'm a teapot).".into())
        );
        assert!(judge(401, false).0 && judge(429, false).0 && judge(204, false).0);
        assert!(
            !judge(403, true).0,
            "a fatal error page is down whatever its status"
        );
    }
}
