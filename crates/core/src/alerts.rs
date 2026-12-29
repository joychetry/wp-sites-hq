// SPDX-License-Identifier: GPL-3.0-or-later
//! What needs a person, once each. `evaluate` compares what is wrong now with the open
//! alerts, opens new ones and ends the ones that are over; `tell` hands a window the words
//! for what it hasn't said yet. A core without a window only does the first, so a window
//! that starts later still says it.
//!
//! What is wrong is read from the tables the screens and the reports read: `downtime`,
//! `security_found`, `monitors` and `sites`. They change only when somebody answered, so
//! while a feed is silent or this computer is offline nothing opens and nothing ends.

use std::collections::HashMap;
use std::sync::atomic::Ordering;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::connect::{SiteError, plain};
use crate::monitor::now;
use crate::{Changed, Core};

const DAY: i64 = 24 * 3600;
/// A site down again this soon is the same trouble, not a new one.
pub(crate) const SETTLED: i64 = 3600;
/// Alerts that are over are kept this long.
const KEEP: i64 = 90 * DAY;
/// The most a window lists of what is over.
const PAST: i64 = 200;
/// The longest name a sentence carries: names come from sites and public lists.
pub(crate) const NAME: usize = 60;
/// The longest name in a desktop notice, which shows only a few lines.
const NOTICE_NAME: usize = 40;

/// Which kinds a desktop notice is shown for. Off: listed, not told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notices {
    pub down: bool,
    pub vulnerability: bool,
    pub certificate: bool,
    pub domain: bool,
    pub sign_in: bool,
    pub backup: bool,
    pub report: bool,
    pub looks: bool,
}

impl Default for Notices {
    fn default() -> Self {
        Self {
            down: true,
            vulnerability: true,
            certificate: true,
            domain: true,
            sign_in: true,
            backup: true,
            report: true,
            looks: true,
        }
    }
}

impl Notices {
    fn on(&self, kind: &str) -> bool {
        match kind {
            "down" => self.down,
            "vulnerability" => self.vulnerability,
            "certificate" => self.certificate,
            "domain" => self.domain,
            "sign_in" => self.sign_in,
            "backup" => self.backup,
            "report" => self.report,
            "looks" => self.looks,
            _ => true,
        }
    }
}

/// One line of the Alerts list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Alert {
    pub id: i64,
    pub kind: String,
    pub site_id: Option<i64>,
    pub site: Option<String>,
    /// danger, warning or info.
    pub severity: String,
    pub title: String,
    pub body: String,
    pub opened_at: i64,
    pub resolved_at: Option<i64>,
    pub hidden: bool,
    pub seen: bool,
    /// The job whose pictures it is about.
    pub job: Option<i64>,
}

/// A desktop notice, in plain text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub body: String,
}

/// Something wrong now.
struct Problem {
    key: String,
    kind: &'static str,
    site: Option<i64>,
    severity: &'static str,
    stage: i64,
    title: String,
    body: String,
    since: i64,
}

/// Other people's words on one line: no line breaks, no characters that reorder or hide
/// text, and no longer than `max`.
pub(crate) fn tidy(s: &str, max: usize) -> String {
    let hidden = |c: char| matches!(c, '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}');
    let clean: String = s
        .chars()
        .filter(|&c| !hidden(c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let line = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= max {
        return line;
    }
    let cut: String = line.chars().take(max - 1).collect();
    format!("{}…", cut.trim_end())
}

pub(crate) fn count(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// "25 minutes", "2 hours", "3 days".
pub(crate) fn lasted(secs: i64) -> String {
    let secs = secs.max(0) as usize;
    match secs {
        0..60 => "less than a minute".into(),
        60..3600 => count(secs / 60, "minute"),
        3600..86_400 => count(secs / 3600, "hour"),
        _ => count(secs / 86_400, "day"),
    }
}

/// How close an end is, by the last time somebody read it: 0 soon, 1 very soon, 2 over.
fn stage(end: i64, seen: i64, soon: i64, very: i64) -> Option<i64> {
    match (end - seen).div_euclid(DAY) {
        i64::MIN..0 => Some(2),
        d if d <= very => Some(1),
        d if d <= soon => Some(0),
        _ => None,
    }
}

/// "ends in 12 days", "ends today", or that it was due when nobody has read it since.
fn ends(end: i64, now: i64, stage: i64) -> String {
    match (end - now).div_euclid(DAY) {
        _ if stage == 2 => "has ended".into(),
        i64::MIN..0 => "was due to end".into(),
        0 => "ends today".into(),
        d => format!("ends in {}", count(d as usize, "day")),
    }
}

pub(crate) fn host(url: &str) -> String {
    let host = reqwest::Url::parse(url).ok();
    let host = host.as_ref().and_then(|u| u.host_str()).unwrap_or(url);
    tidy(host, NAME)
}

/// A site's name for a sentence: its address when the name says nothing.
pub(crate) fn site_name(name: &str, url: &str, max: usize) -> String {
    match tidy(name, max) {
        n if n.is_empty() => tidy(&host(url), max),
        n => n,
    }
}

/// Everything wrong now, by the last answers.
fn problems(c: &Connection, now: i64) -> rusqlite::Result<Vec<Problem>> {
    let mut out = Vec::new();
    let names: HashMap<i64, String> = c
        .prepare_cached("SELECT id, name, url FROM sites")?
        .query_map([], |r| {
            let (name, url): (String, String) = (r.get(1)?, r.get(2)?);
            Ok((r.get(0)?, site_name(&name, &url, NAME)))
        })?
        .collect::<Result<_, _>>()?;
    let mut st = c.prepare_cached(
        "SELECT s.id, iif(s.health = 'down', s.health_detail, d.reason), d.started
         FROM downtime d JOIN sites s ON s.id = d.site_id WHERE d.ended IS NULL",
    )?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        let (site, why): (i64, String) = (r.get(0)?, r.get(1)?);
        out.push(Problem {
            key: format!("down:{site}"),
            kind: "down",
            site: Some(site),
            severity: "danger",
            stage: 0,
            title: format!("{} is down", names[&site]),
            body: tidy(&why, 200),
            since: r.get(2)?,
        });
    }
    for o in crate::history::open_problems(c, None)? {
        let (id, site, v) = (o.id, o.site, o.what);
        let wordpress = v.kind == "wordpress";
        let has = match v.count {
            1 => "a known vulnerability".into(),
            n => format!("{n} known vulnerabilities"),
        };
        let fix = match v.fixed_in {
            _ if wordpress => tidy(&v.todo, 200),
            Some(v) => format!("Fixed in {}.", tidy(&v, 20)),
            None => "No fix yet.".into(),
        };
        out.push(Problem {
            key: format!("vuln:{site}:{}:{}:{id}", v.kind, v.id),
            kind: "vulnerability",
            site: Some(site),
            severity: match v.severity.as_deref() {
                _ if wordpress && v.urgent => "danger",
                _ if wordpress => "warning",
                Some("critical" | "high") => "danger",
                Some("low") => "info",
                _ => "warning",
            },
            // WordPress is one alert for all it has: told once more when an urgent one joins.
            stage: i64::from(wordpress && v.urgent),
            title: format!(
                "{} {} has {has}",
                tidy(&v.name, NAME),
                tidy(&v.installed, 20)
            ),
            body: format!("On {}. {fix}", names[&site]),
            since: o.since,
        });
    }
    let mut st = c.prepare_cached(
        "SELECT s.id, s.url, m.cert_expires, m.cert_seen_at, m.domain, m.domain_expires, m.domain_seen_at
         FROM monitors m JOIN sites s ON s.id = m.site_id",
    )?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        let (site, url): (i64, String) = (r.get(0)?, r.get(1)?);
        if let (Some(end), Some(seen)) = (r.get::<_, Option<i64>>(2)?, r.get(3)?)
            && let Some(stage) = stage(end, seen, 14, 3)
        {
            let body = match stage {
                2 => "Visitors see a security warning.".into(),
                _ if end < now => format!(
                    "{}. It couldn't be read since. Check it with the host.",
                    host(&url)
                ),
                _ => format!(
                    "{}. Free certificates usually renew by themselves before this. Check it with the host.",
                    host(&url)
                ),
            };
            out.push(Problem {
                key: format!("cert:{site}:{end}"),
                kind: "certificate",
                site: Some(site),
                severity: if stage == 0 { "warning" } else { "danger" },
                stage,
                title: format!("The certificate {}", ends(end, now, stage)),
                body,
                since: now,
            });
        }
        if let (Some(domain), Some(end), Some(seen)) = (
            r.get::<_, Option<String>>(4)?,
            r.get::<_, Option<i64>>(5)?,
            r.get(6)?,
        ) && let Some(stage) = stage(end, seen, 30, 7)
        {
            out.push(Problem {
                key: format!("domain:{site}:{end}"),
                kind: "domain",
                site: Some(site),
                severity: if stage == 0 { "warning" } else { "danger" },
                stage,
                title: format!("{} {}", tidy(&domain, NAME), ends(end, now, stage)),
                body: if stage < 2 && end < now {
                    "Its registry hasn't answered since. Check it where the domain was bought."
                } else {
                    "Renew it where the domain was bought."
                }
                .into(),
                since: now,
            });
        }
    }
    let mut st =
        c.prepare_cached("SELECT id FROM sites WHERE sign_in_again = 1 AND api_url <> ''")?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        let site: i64 = r.get(0)?;
        out.push(Problem {
            key: format!("sign_in:{site}"),
            kind: "sign_in",
            site: Some(site),
            severity: "warning",
            stage: 0,
            title: format!("{} needs you to sign in again", names[&site]),
            body: "Checks, updates and reports leave it out until then.".into(),
            since: now,
        });
    }
    // An update that started by itself and left the site broken. Over when a person changed
    // something on the site since; another update that ran by itself doesn't count.
    // shortcut: mended outside WP Sites HQ, it stays for 7 days or until it is hidden, load the pages again if that bothers people.
    let mut st = c.prepare_cached(
        "SELECT i.id, s.id, i.label, i.message, coalesce(i.done_at, ?1)
         FROM job_items i JOIN sites s ON s.id = i.site_id
         WHERE i.broke AND i.state = 'failed' AND i.queued_for IS NOT NULL AND i.done_at > ?1 - 7 * 86400
           AND NOT EXISTS (SELECT 1 FROM job_items l WHERE l.site_id = i.site_id AND l.id > i.id
                           AND l.state = 'done' AND l.queued_for IS NULL)",
    )?;
    let mut rows = st.query([now])?;
    while let Some(r) = rows.next()? {
        let (item, site): (i64, i64) = (r.get(0)?, r.get(1)?);
        let (label, why): (String, String) = (r.get(2)?, r.get(3)?);
        out.push(Problem {
            key: format!("broke:{item}"),
            kind: "broke",
            site: Some(site),
            severity: "danger",
            stage: 0,
            title: format!("{} broke in your update window", names[&site]),
            body: tidy(&format!("{label}: {why}"), 400),
            since: r.get(4)?,
        });
    }
    let mut st = c.prepare_cached(
        "SELECT j.id, j.title, j.missed_at, count(DISTINCT i.site_id), min(i.site_id)
         FROM jobs j JOIN job_items i ON i.job_id = j.id AND i.state = 'waiting'
         WHERE j.missed_at IS NOT NULL AND j.finished_at IS NULL GROUP BY j.id",
    )?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        let (job, title, sites): (i64, String, i64) = (r.get(0)?, r.get(1)?, r.get(3)?);
        out.push(Problem {
            key: format!("missed:{job}"),
            kind: "missed",
            site: r.get::<_, Option<i64>>(4)?.filter(|_| sites == 1),
            severity: "warning",
            stage: 0,
            title: "Updates missed their window".into(),
            body: format!(
                "{}: this computer was off, asleep or offline, or WP Sites HQ wasn't running. It waits for the next window.",
                tidy(&title, 100)
            ),
            since: r.get(2)?,
        });
    }
    for s in crate::pictures::strangers(c, now)? {
        let names: Vec<String> = s.sites.iter().map(|id| names[id].clone()).collect();
        let more = names.len().saturating_sub(3);
        let list = names.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
        out.push(Problem {
            key: format!("looks:{}", s.job),
            kind: "looks",
            site: (names.len() == 1).then_some(s.sites[0]),
            severity: "warning",
            stage: 0,
            title: match &names[..] {
                [one] => format!("{one} looks different after its updates"),
                many => format!("{} look different after their updates", count(many.len(), "site")),
            },
            body: format!(
                "{}Compare the pictures from before and after. Nothing was put back because of them.",
                match (names.len(), more) {
                    (1, _) => String::new(),
                    (_, 0) => format!("{list}. "),
                    (_, n) => format!("{list} and {n} more. "),
                }
            ),
            since: s.since,
        });
    }
    for t in crate::backup::plan::troubles(c, now)? {
        out.push(Problem {
            key: t.key,
            kind: "backup",
            site: t.site,
            severity: "warning",
            stage: 0,
            title: t.title,
            body: tidy(&t.body, 400),
            since: t.since,
        });
    }
    if let Some((stage, title, body)) = crate::report_schedule::waiting(c)? {
        out.push(Problem {
            key: "report".into(),
            kind: "report",
            site: None,
            severity: "warning",
            stage,
            title,
            body,
            since: now,
        });
    }
    // Refused for good, so it stopped by itself. Turned off by a person, it has no error.
    let mut st = c.prepare_cached(
        "SELECT id, name, error FROM channels WHERE on_since IS NULL AND error <> ''",
    )?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        let (id, name): (i64, String) = (r.get(0)?, r.get(1)?);
        out.push(Problem {
            key: format!("channel:{id}"),
            kind: "channel",
            site: None,
            severity: "warning",
            stage: 0,
            title: format!("Alerts to {name} have stopped"),
            body: r.get(2)?,
            since: now,
        });
    }
    Ok(out)
}

/// An alert as saved, for comparing.
struct Row {
    id: i64,
    site: Option<i64>,
    kind: String,
    severity: String,
    title: String,
    body: String,
    stage: i64,
    opened_at: i64,
    resolved_at: Option<i64>,
}

const ROW: &str = "id, site_id, kind, severity, title, body, stage, opened_at, resolved_at";

fn row(r: &rusqlite::Row) -> rusqlite::Result<Row> {
    Ok(Row {
        id: r.get(0)?,
        site: r.get(1)?,
        kind: r.get(2)?,
        severity: r.get(3)?,
        title: r.get(4)?,
        body: r.get(5)?,
        stage: r.get(6)?,
        opened_at: r.get(7)?,
        resolved_at: r.get(8)?,
    })
}

/// "It was down for 25 minutes.", over every time it went down since `from`.
fn how_long(c: &Connection, site: i64, from: i64, again: i64) -> rusqlite::Result<String> {
    let (secs, cut): (i64, bool) = c.query_row(
        "SELECT coalesce(sum(max(ended - started, 0)), 0), coalesce(max(cut), 0) FROM downtime
         WHERE site_id = ?1 AND started >= ?2 AND ended IS NOT NULL",
        [site, from],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let long = match cut {
        true if secs < 60 => "at least a moment".into(),
        true => format!("at least {}", lasted(secs)),
        false => lasted(secs),
    };
    Ok(if again > 0 {
        format!("It went down {} times, for {long} in all.", again + 1)
    } else {
        format!("It was down for {long}.")
    })
}

/// Bring the list up to date with what is wrong now. Returns whether it changed.
pub(crate) fn evaluate(c: &Connection, now: i64) -> rusqlite::Result<bool> {
    let tx = c.unchecked_transaction()?;
    let mut changes = 0;
    let mut open: HashMap<String, Row> = tx
        .prepare_cached(&format!(
            "SELECT {ROW}, key FROM alerts WHERE resolved_at IS NULL"
        ))?
        .query_map([], |r| Ok((r.get(9)?, row(r)?)))?
        .collect::<Result<_, _>>()?;
    for mut p in problems(&tx, now)? {
        let was = match open.remove(&p.key) {
            Some(row) => Some(row),
            // The same certificate or domain date again was told before. A site down again within the
            // hour is the same trouble: one alert, however often it comes and goes.
            None => tx
                .prepare_cached(&format!(
                    "SELECT {ROW} FROM alerts WHERE key = ?1 ORDER BY id DESC LIMIT 1"
                ))?
                .query_row([&p.key], row)
                .optional()?
                .filter(|r| match p.kind {
                    "down" => r.resolved_at.is_some_and(|t| (now - t).abs() < SETTLED),
                    kind => matches!(kind, "certificate" | "domain"),
                }),
        };
        let Some(was) = was else {
            tx.prepare_cached(
                "INSERT INTO alerts (key, kind, site_id, severity, stage, title, body, opened_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )?
            .execute(params![
                p.key, p.kind, p.site, p.severity, p.stage, p.title, p.body, p.since
            ])?;
            changes += 1;
            continue;
        };
        let again = was.resolved_at.is_some();
        if p.kind == "down" {
            p.stage = was.stage + i64::from(again);
            if p.stage > 0 {
                p.body = format!("{} It has gone down {} times.", p.body, p.stage + 1);
            }
        }
        // Closer to the end than was told, or down again for the first time: worth saying.
        // The clock can go back; what was told stays told.
        let tell = p.stage > was.stage && (p.kind != "down" || p.stage == 1);
        // Down again and again: said once, and the "back up" that waited is off.
        let quiet = p.kind == "down" && again && !tell;
        let stage = p.stage.max(was.stage);
        if again
            || stage != was.stage
            || (&*was.title, &*was.body, &*was.severity) != (&*p.title, &*p.body, p.severity)
        {
            tx.prepare_cached(
                "UPDATE alerts SET severity = ?2, stage = ?3, title = ?4, body = ?5, resolved_at = NULL,
                     told_at = CASE WHEN ?6 THEN NULL WHEN ?7 THEN ?8 ELSE told_at END,
                     seen_at = iif(?6, NULL, seen_at)
                 WHERE id = ?1",
            )?
            .execute(params![was.id, p.severity, stage, p.title, p.body, tell, quiet, now])?;
            changes += 1;
        }
    }
    for r in open.into_values() {
        let (mut title, mut body) = (r.title, r.body);
        if let ("down", Some(site)) = (&*r.kind, r.site) {
            title = format!("{} is back up", title.trim_end_matches(" is down"));
            body = how_long(&tx, site, r.opened_at, r.stage)?;
        }
        tx.prepare_cached(
            // "Back up" is told to whoever was told "down".
            "UPDATE alerts SET resolved_at = ?2, title = ?3, body = ?4,
                 told_at = iif(kind = 'down' AND told_at IS NOT NULL, NULL, coalesce(told_at, ?2))
             WHERE id = ?1",
        )?
        .execute(params![r.id, now, title, body])?;
        changes += 1;
    }
    changes += tx.execute("DELETE FROM alerts WHERE resolved_at < ?1", [now - KEEP])?;
    crate::channels::plan(&tx, now)?;
    tx.commit()?;
    Ok(changes > 0)
}

/// What wasn't told yet, in one notice, and saved as told before anybody shows it.
fn take(c: &Connection, now: i64, want: &Notices) -> rusqlite::Result<Option<Notice>> {
    let tx = c.unchecked_transaction()?;
    // Untold and open is NULL on both sides; over before anybody was told is the same time on both.
    let first: bool = tx.query_row(
        "SELECT NOT EXISTS (SELECT 1 FROM alerts WHERE told_at IS NOT resolved_at)",
        [],
        |r| r.get(0),
    )?;
    let waiting: Vec<(Row, bool, String, bool)> = tx
        .prepare_cached(
            "SELECT a.id, a.site_id, a.kind, a.severity, a.title, a.body, a.stage, a.opened_at,
                    a.resolved_at, a.hidden_at IS NOT NULL, s.name, s.url,
                    EXISTS (SELECT 1 FROM security_found f WHERE f.site_id = a.site_id AND NOT f.is_new
                            AND a.key = concat('vuln:', f.site_id, ':', f.kind, ':', f.item, ':', f.id))
             FROM alerts a LEFT JOIN sites s ON s.id = a.site_id WHERE a.told_at IS NULL
             ORDER BY a.severity = 'info', a.severity = 'warning', a.id",
        )?
        .query_map([], |r| {
            let site: (Option<String>, Option<String>) = (r.get(10)?, r.get(11)?);
            let site = site_name(
                &site.0.unwrap_or_default(),
                &site.1.unwrap_or_default(),
                NOTICE_NAME,
            );
            Ok((row(r)?, r.get(9)?, site, r.get(12)?))
        })?
        .collect::<Result<_, _>>()?;
    let mut told = Vec::new();
    // Problems this app only learned to see are not new ones: said as calmly as the first time.
    let mut old = false;
    for (r, hidden, site, known) in waiting {
        // It kept going down: "back up" once it stayed up.
        if r.stage > 0 && r.resolved_at.is_some_and(|t| (now - t).abs() < SETTLED) {
            continue;
        }
        tx.prepare_cached("UPDATE alerts SET told_at = ?2 WHERE id = ?1")?
            .execute([r.id, now])?;
        let worth = r.resolved_at.is_some() || r.severity != "info";
        if worth && !hidden && want.on(&r.kind) {
            old |= known && r.resolved_at.is_none();
            told.push((r, site));
        }
    }
    tx.commit()?;
    Ok(words(&told, first || old))
}

/// One notice for all of it. `told` are the alerts with their site's name, worst first.
fn words(told: &[(Row, String)], first: bool) -> Option<Notice> {
    // Servers for desktop notices read tags in them, and names come from outside.
    let safe = |s: String| s.replace('<', "‹").replace('>', "›");
    let notice = |title: String, body: String| {
        Some(Notice {
            title: safe(title),
            body: safe(body),
        })
    };
    let (back, new): (Vec<_>, Vec<_>) = told.iter().partition(|(r, _)| r.resolved_at.is_some());
    let sites = |of: &[&(Row, String)]| {
        let ids: std::collections::HashSet<_> = of.iter().filter_map(|(r, _)| r.site).collect();
        count(ids.len().max(1), "site")
    };
    // The list's own words, with the shorter name and the site beside words that don't have it.
    let title = |(r, site): &(Row, String)| match (&*r.kind, r.stage) {
        _ if r.resolved_at.is_some() => format!("{site} is back up"),
        ("down", 0) => format!("{site} is down"),
        ("down", _) => format!("{site} keeps going down"),
        ("sign_in", _) => format!("{site} needs you to sign in again"),
        _ => r.title.clone(),
    };
    let line = |a: &(Row, String)| match &*a.0.kind {
        "down" | "sign_in" | "backup" => title(a),
        _ if a.1.is_empty() => title(a),
        _ => format!("{} ({})", title(a), a.1),
    };
    let body = |(r, site): &(Row, String)| match &*r.kind {
        "down" if r.stage > 0 && r.resolved_at.is_none() => {
            format!(
                "{} The next notice comes when it has stayed up for an hour.",
                r.body
            )
        }
        "certificate" | "domain" if !site.is_empty() => format!("On {site}. {}", r.body),
        _ => r.body.clone(),
    };
    let backs = match &back[..] {
        [] => None,
        [one] => Some(title(one)),
        many => Some(format!("{} are back up", sites(many))),
    };
    match (&new[..], &back[..]) {
        ([], []) => None,
        ([one], _) => notice(
            title(one),
            [Some(body(one)), backs.map(|b| format!("{b}."))]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        ([], [one]) => notice(title(one), body(one)),
        ([], [a, b, rest @ ..]) => {
            let mut lines = vec![a.1.clone(), b.1.clone()];
            lines.extend((!rest.is_empty()).then(|| format!("and {} more", rest.len())));
            notice(backs?, lines.join("\n"))
        }
        (many, _) if first => notice(
            format!(
                "{} need a look on {}",
                count(many.len(), "thing"),
                sites(many)
            ),
            "Open Alerts to see them.".into(),
        ),
        ([a, b, rest @ ..], _) => {
            let mut lines = vec![line(a), line(b)];
            lines.extend((!rest.is_empty()).then(|| format!("and {} more", rest.len())));
            lines.extend(backs);
            notice(
                format!("{} new problems on {}", new.len(), sites(&new)),
                lines.join("\n"),
            )
        }
    }
}

/// Work on many sites at once: the list is brought up to date once, at its end.
pub(crate) struct Batch<'a>(&'a Core);

impl Drop for Batch<'_> {
    fn drop(&mut self) {
        self.0.batches.fetch_sub(1, Ordering::SeqCst);
        if !std::thread::panicking() {
            self.0.evaluate_alerts();
        }
    }
}

impl Core {
    pub(crate) fn batch(&self) -> Batch<'_> {
        self.batches.fetch_add(1, Ordering::SeqCst);
        Batch(self)
    }

    /// Something about one site changed that may open or end an alert.
    pub(crate) fn problems_changed(&self) {
        if self.batches.load(Ordering::SeqCst) == 0 {
            self.evaluate_alerts();
        }
    }

    /// Compare what is wrong now with the open alerts.
    pub fn evaluate_alerts(&self) {
        let now = self.clock.now().timestamp().as_second();
        if self.db(|c| evaluate(c, now)).is_ok_and(|changed| changed) {
            let _ = self.changed.send(Changed::Alerts);
        }
        self.outbox.notify_one();
    }

    /// What a window should tell now: everything new, in one notice, saved as told. None while
    /// the first checks after the start run (what was wrong before may be over) and while this
    /// computer is offline (nobody can say whether it is).
    pub fn alerts_to_tell(&self) -> Option<Notice> {
        if self.starting.load(Ordering::SeqCst) > 0 || self.is_offline() {
            return None;
        }
        let want = self.app_settings().ok()?.notices;
        self.db(|c| take(c, now(), &want)).ok().flatten()
    }

    /// The open alerts, worst first; or with `past` the ones that are over, newest first.
    pub fn alerts(&self, past: bool) -> Result<Vec<Alert>, SiteError> {
        let which = if past {
            "IS NOT NULL ORDER BY a.resolved_at DESC, a.id DESC"
        } else {
            "IS NULL ORDER BY a.severity = 'info', a.severity = 'warning', a.opened_at DESC, a.id DESC"
        };
        self.db(|c| {
            c.prepare_cached(&format!(
                "SELECT a.id, a.kind, a.site_id, s.name, a.severity, a.title, a.body, a.opened_at, a.resolved_at,
                        a.hidden_at IS NOT NULL, a.seen_at IS NOT NULL, a.key
                 FROM alerts a LEFT JOIN sites s ON s.id = a.site_id WHERE a.resolved_at {which} LIMIT ?1"
            ))?
            .query_map([if past { PAST } else { -1 }], |r| {
                Ok(Alert {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    site_id: r.get(2)?,
                    site: r.get(3)?,
                    severity: r.get(4)?,
                    title: r.get(5)?,
                    body: r.get(6)?,
                    opened_at: r.get(7)?,
                    resolved_at: r.get(8)?,
                    hidden: r.get(9)?,
                    seen: r.get(10)?,
                    job: r
                        .get::<_, String>(11)?
                        .strip_prefix("looks:")
                        .and_then(|id| id.parse().ok()),
                })
            })?
            .collect()
        })
    }

    /// The person looked at the open alerts.
    pub fn alerts_seen(&self) -> Result<(), SiteError> {
        let n = self.db(|c| {
            c.execute(
                "UPDATE alerts SET seen_at = unixepoch() WHERE seen_at IS NULL AND resolved_at IS NULL",
                [],
            )
        })?;
        if n > 0 {
            let _ = self.changed.send(Changed::Alerts);
        }
        Ok(())
    }

    /// "Don't remind me": out of the count and never told again, until it is over.
    pub fn hide_alert(&self, id: i64, on: bool) -> Result<(), SiteError> {
        let n = self.db(|c| {
            c.execute(
                "UPDATE alerts SET hidden_at = iif(?2, unixepoch(), NULL), told_at = coalesce(told_at, unixepoch())
                 WHERE id = ?1 AND resolved_at IS NULL",
                params![id, on],
            )
        })?;
        if n == 0 {
            return Err(plain("That alert is over already."));
        }
        let _ = self.changed.send(Changed::Alerts);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Options;
    use crate::security::{Report, Vulnerability};
    use crate::store::Store;
    use std::path::Path;
    use std::sync::Arc;

    const T: i64 = 1_800_000_000;

    struct Db {
        _dir: tempfile::TempDir,
        s: Store,
    }

    impl Db {
        /// Sites 1 to `n`, named Site 1 and so on.
        fn new(n: i64) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let s = Store::open(&dir.path().join("monks.db")).unwrap();
            for id in 1..=n {
                add_site(s.conn(), id);
            }
            Db { _dir: dir, s }
        }

        fn c(&self) -> &Connection {
            self.s.conn()
        }

        /// What a window tells at `t`, as one text.
        fn told(&self, t: i64) -> Option<String> {
            self.told_with(t, &Notices::default())
        }

        fn told_with(&self, t: i64, want: &Notices) -> Option<String> {
            evaluate(self.c(), t).unwrap();
            take(self.c(), t, want)
                .unwrap()
                .map(|n| format!("{}\n{}", n.title, n.body))
        }

        fn check(&self, site: i64, t: i64, up: bool) {
            crate::history::checked(self.c(), site, t, up, "The home page answered 503.", None)
                .unwrap();
        }

        /// A certificate or a domain that ends at `end`, as read at `t`.
        fn ends(&self, what: &str, site: i64, t: i64, end: i64) {
            let sql = format!(
                "INSERT INTO monitors (site_id, domain, {what}_expires, {what}_seen_at) VALUES (?1, 'bakery.com', ?2, ?3)
                 ON CONFLICT DO UPDATE SET {what}_expires = ?2, {what}_seen_at = ?3"
            );
            self.c().execute(&sql, [site, end, t]).unwrap();
        }

        fn scan(&self, site: i64, t: i64, found: &[(&str, &str)], missed: &[&str]) {
            scan(self.c(), site, t, found, missed);
        }

        /// (title, stage, open), oldest first.
        fn rows(&self) -> Vec<(String, i64, bool)> {
            self.c()
                .prepare("SELECT title, stage, resolved_at IS NULL FROM alerts ORDER BY id")
                .unwrap()
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        }

        fn open(&self) -> usize {
            self.rows().iter().filter(|r| r.2).count()
        }
    }

    fn add_site(c: &Connection, id: i64) {
        c.execute(
            "INSERT INTO sites (id, url, name, mode, api_url) VALUES (?1, 'https://s' || ?1 || '.example.org', 'Site ' || ?1, 'basic', 'x')",
            [id],
        )
        .unwrap();
    }

    /// A scan of a site that runs "shop" 1.0 and "form" 1.0. `found` are (plugin, severity).
    fn scan(c: &Connection, site: i64, t: i64, found: &[(&str, &str)], missed: &[&str]) {
        let vulnerabilities = found
            .iter()
            .enumerate()
            .map(|(i, (id, severity))| Vulnerability {
                kind: "plugin".into(),
                id: id.to_string(),
                name: id.to_uppercase(),
                installed: "1.0".into(),
                title: format!("Hole {i} in {id}"),
                severity: (!severity.is_empty()).then(|| severity.to_string()),
                fixed_in: Some("1.2".into()),
                link: None,
                count: 1,
                urgent: false,
                offer: None,
                todo: String::new(),
            })
            .collect();
        let r = Report {
            site_id: site,
            checked_at: t,
            vulnerabilities,
            ..Default::default()
        };
        let missed: Vec<_> = missed
            .iter()
            .map(|m| ("plugin".into(), m.to_string()))
            .collect();
        crate::history::scanned(c, &r, &missed, |_, _| Some(Some("1.0".into()))).unwrap();
    }

    #[test]
    fn a_problem_is_told_once_and_a_site_that_is_back_is_too() {
        let d = Db::new(2);
        assert_eq!(d.told(T), None);
        d.check(1, T, false);
        d.scan(1, T, &[("shop", "high")], &[]);
        d.c()
            .execute("UPDATE sites SET sign_in_again = 1 WHERE id = 2", [])
            .unwrap();
        let said = d.told(T).unwrap();
        assert_eq!(
            said,
            "3 things need a look on 2 sites\nOpen Alerts to see them."
        );
        for i in 1..=6 {
            d.check(1, T + i * 300, false);
            d.scan(1, T + i * 300, &[("shop", "high")], &[]);
            assert_eq!(d.told(T + i * 300), None, "round {i}");
        }
        assert_eq!(d.open(), 3);
        d.check(1, T + 1980, true);
        assert_eq!(
            d.told(T + 1980).unwrap(),
            "Site 1 is back up\nIt was down for 33 minutes."
        );
        assert_eq!(d.told(T + 2280), None);
        // Signed in again: over, nothing to say. Lost again later: a new problem, in its own words.
        d.c()
            .execute("UPDATE sites SET sign_in_again = 0", [])
            .unwrap();
        assert_eq!(d.told(T + 2300), None);
        d.c()
            .execute("UPDATE sites SET sign_in_again = 1 WHERE id = 2", [])
            .unwrap();
        assert_eq!(
            d.told(T + 2400).unwrap(),
            "Site 2 needs you to sign in again\nChecks, updates and reports leave it out until then."
        );
        // Over for 90 days: gone. The open ones stay.
        assert_eq!(d.rows().len(), 4);
        d.told(T + 2500 + KEEP);
        assert_eq!(d.rows().len(), 2);
    }

    #[test]
    fn new_problems_of_one_round_are_one_notice_with_the_first_two_named() {
        let d = Db::new(5);
        d.check(5, T - 600, false);
        d.told(T - 600);
        d.check(1, T, false);
        d.scan(1, T, &[("shop", "")], &[]);
        d.scan(2, T, &[("form", "critical"), ("shop", "low")], &[]);
        d.check(5, T, true);
        assert_eq!(
            d.told(T).unwrap(),
            "3 new problems on 2 sites\nSite 1 is down\nFORM 1.0 has a known vulnerability (Site 2)\nand 1 more\nSite 5 is back up"
        );
        // Low is listed, not told; the unrated one counted above.
        assert_eq!(d.open(), 4);
        for id in [2, 3, 4] {
            d.check(id, T + 300, false);
        }
        assert_eq!(
            d.told(T + 300).unwrap(),
            "3 new problems on 3 sites\nSite 2 is down\nSite 3 is down\nand 1 more"
        );
        for id in [2, 3, 4] {
            d.check(id, T + 600, true);
        }
        assert_eq!(
            d.told(T + 600).unwrap(),
            "3 sites are back up\nSite 2\nSite 3\nand 1 more"
        );
    }

    #[test]
    fn a_certificate_and_a_domain_are_told_at_each_step_once() {
        for (what, says, steps) in [
            (
                "cert",
                "The certificate",
                [(14, "ends in 14 days"), (3, "ends in 3 days")],
            ),
            (
                "domain",
                "bakery.com",
                [(30, "ends in 30 days"), (7, "ends in 7 days")],
            ),
        ] {
            let d = Db::new(1);
            let end = T + 40 * DAY;
            let mut told = Vec::new();
            for hour in 0..42 * 24 {
                let t = T + hour * 3600;
                d.ends(what, 1, t, end);
                told.extend(d.told(t).map(|n| (hour / 24, n)));
            }
            let title = |i: usize| told[i].1.lines().next().unwrap().to_string();
            assert_eq!(told.len(), 3, "{told:?}");
            for (i, (left, words)) in steps.iter().enumerate() {
                assert_eq!(title(i), format!("{says} {words}"));
                assert!([39 - left, 40 - left].contains(&told[i].0), "{told:?}");
            }
            assert_eq!(title(2), format!("{says} has ended"));
            assert!(told[0].1.contains("On Site 1. "), "{told:?}");
            assert_eq!(d.rows().len(), 1, "one alert, whatever its step");
            // Renewed: over. The next one opens a new alert and is told again.
            let t = T + 43 * DAY;
            d.ends(what, 1, t, t + 80 * DAY);
            assert_eq!(d.told(t), None);
            assert_eq!(d.open(), 0);
            d.ends(what, 1, t + 78 * DAY, t + 80 * DAY);
            assert_eq!(
                d.told(t + 78 * DAY).unwrap().lines().next().unwrap(),
                format!("{says} ends in 2 days")
            );
            assert_eq!(d.rows().len(), 2);
        }
    }

    #[test]
    fn dates_nobody_could_read_again_open_nothing_and_end_nothing() {
        let d = Db::new(2);
        d.ends("cert", 1, T, T + 20 * DAY);
        d.ends("domain", 1, T, T + 33 * DAY);
        d.ends("cert", 2, T, T + 10 * DAY);
        assert!(
            d.told(T)
                .unwrap()
                .starts_with("The certificate ends in 10 days")
        );
        // Ten days offline: the words keep up with the calendar, and nothing else moves.
        assert_eq!(d.told(T + 9 * DAY), None);
        assert_eq!(
            d.rows(),
            [("The certificate ends in 1 day".into(), 0, true)]
        );
        assert_eq!(d.told(T + 12 * DAY), None);
        assert_eq!(
            d.rows(),
            [("The certificate was due to end".into(), 0, true)]
        );
        // Read again, and it did.
        d.ends("cert", 2, T + 12 * DAY, T + 10 * DAY);
        assert_eq!(
            d.told(T + 12 * DAY).unwrap(),
            "The certificate has ended\nOn Site 2. Visitors see a security warning."
        );
    }

    #[test]
    fn a_feed_that_did_not_answer_or_answered_with_nothing_ends_nothing() {
        let d = Db::new(1);
        d.scan(1, T, &[("shop", "high"), ("form", "high")], &[]);
        assert!(d.told(T).is_some());
        d.scan(1, T + DAY, &[], &["shop", "form"]);
        assert_eq!((d.told(T + DAY), d.open()), (None, 2));
        // An empty list, once, and the problems again the day after: still the same alerts.
        d.scan(1, T + 2 * DAY, &[], &[]);
        assert_eq!((d.told(T + 2 * DAY), d.open()), (None, 2));
        d.scan(1, T + 3 * DAY, &[("shop", "high"), ("form", "high")], &[]);
        assert_eq!((d.told(T + 3 * DAY), d.rows().len()), (None, 2));
        // Two days in a row without one of them: the list took it back.
        d.scan(1, T + 4 * DAY, &[("shop", "high")], &[]);
        d.scan(1, T + 5 * DAY, &[("shop", "high")], &[]);
        assert_eq!((d.told(T + 5 * DAY), d.open()), (None, 1));
    }

    #[test]
    fn hidden_stays_hidden_and_a_new_problem_on_the_same_plugin_is_told() {
        let d = Db::new(1);
        d.scan(1, T, &[("shop", "high")], &[]);
        d.told(T);
        d.c()
            .execute("UPDATE alerts SET hidden_at = ?1", [T])
            .unwrap();
        d.scan(1, T + DAY, &[("shop", "high")], &[]);
        assert_eq!(d.told(T + DAY), None);
        d.scan(1, T + 2 * DAY, &[("shop", "high"), ("shop", "medium")], &[]);
        assert!(
            d.told(T + 2 * DAY)
                .unwrap()
                .starts_with("SHOP 1.0 has a known vulnerability\nOn Site 1. Fixed in 1.2.")
        );
        let hidden: Vec<bool> = d
            .c()
            .prepare("SELECT hidden_at IS NOT NULL FROM alerts ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(hidden, [true, false]);
        // A hidden date that comes closer is not told either.
        d.ends("cert", 1, T, T + 10 * DAY);
        d.told(T);
        d.c()
            .execute("UPDATE alerts SET hidden_at = ?1", [T])
            .unwrap();
        d.ends("cert", 1, T + 8 * DAY, T + 10 * DAY);
        assert_eq!(d.told(T + 8 * DAY), None);
    }

    #[test]
    fn a_kind_switched_off_is_listed_and_not_told_later_either() {
        let d = Db::new(1);
        let off = Notices {
            down: false,
            ..Default::default()
        };
        d.check(1, T, false);
        assert_eq!(d.told_with(T, &off), None);
        assert_eq!(d.open(), 1);
        assert_eq!(d.told(T + 60), None, "switched on after");
        let old: crate::business::AppSettings =
            serde_json::from_str(r#"{"auto_update":true}"#).unwrap();
        assert_eq!(
            old.notices,
            Notices::default(),
            "settings from 0.7.0: all on"
        );
        let some: Notices = serde_json::from_str(r#"{"down":false}"#).unwrap();
        assert_eq!(some, off);
    }

    #[test]
    fn a_site_that_flaps_is_told_twice_and_then_when_it_settles() {
        let d = Db::new(1);
        let mut told = Vec::new();
        // Down for five minutes and up for five, for four hours.
        for i in 0..48 {
            d.check(1, T + i * 300, i % 2 == 1);
            told.extend(d.told(T + i * 300));
        }
        let quiet = "Site 1 keeps going down\nThe home page answered 503. It has gone down 2 times. The next notice comes when it has stayed up for an hour.";
        assert_eq!(
            told,
            [
                "Site 1 is down\nThe home page answered 503.",
                "Site 1 is back up\nIt was down for 5 minutes.",
                quiet
            ]
        );
        assert_eq!(
            d.rows(),
            [("Site 1 is back up".into(), 23, false)],
            "one alert in the list"
        );
        let up = T + 47 * 300;
        assert_eq!(d.told(up + 3000), None);
        assert_eq!(
            d.told(up + 3600).unwrap(),
            "Site 1 is back up\nIt went down 24 times, for 2 hours in all."
        );
        // Settled: the next time is news again.
        d.check(1, up + 7200, false);
        assert!(d.told(up + 7200).unwrap().starts_with("Site 1 is down\n"));
    }

    #[test]
    fn a_clock_that_moves_back_repeats_nothing_and_stops_nothing() {
        let d = Db::new(2);
        let end = T + 2 * DAY;
        d.ends("cert", 1, T, end);
        d.check(2, T, false);
        assert!(d.told(T).is_some());
        // A month back: the certificate is far from its end, and then the clock is right again.
        let back = T - 30 * DAY;
        d.ends("cert", 1, back, end);
        d.check(2, back, false);
        assert_eq!((d.told(back), d.open()), (None, 1));
        d.ends("cert", 1, T + 60, end);
        assert_eq!((d.told(T + 60), d.open()), (None, 2));
        // A few days back is an earlier step of the same date, already told.
        d.ends("cert", 1, T - 9 * DAY, end);
        assert_eq!(d.told(T - 9 * DAY), None);
        d.ends("cert", 1, T + 120, end);
        assert_eq!(d.told(T + 120), None);
        // Up at a time before it went down: no nonsense about how long.
        d.check(2, back + 60, true);
        let said = d.told(back + 60).unwrap();
        assert!(
            said.starts_with("Site 2 is back up\nIt was down for "),
            "{said}"
        );
        assert!(!said.contains('-'), "{said}");
    }

    #[test]
    fn names_from_outside_are_plain_short_text() {
        assert_eq!(tidy("  a\n b\u{202e}c\u{200b}\t", 60), "a bc");
        assert_eq!(tidy(&"é".repeat(99), 10), format!("{}…", "é".repeat(9)));
        let d = Db::new(2);
        d.c()
            .execute(
                "UPDATE sites SET name = ?1",
                [format!("<a href=\"x\">Big &amp; \n{}", "long ".repeat(60))],
            )
            .unwrap();
        d.check(1, T, false);
        let one = d.told(T).unwrap();
        assert!(!one.contains(['<', '>']), "{one}");
        assert!(
            one.lines().next().unwrap().chars().count() <= NOTICE_NAME + 8,
            "{one}"
        );
        assert!(d.rows()[0].0.chars().count() <= NAME + 8);
        d.scan(1, T + 60, &[("shop", "high")], &[]);
        d.check(2, T + 60, false);
        let two = d.told(T + 60).unwrap();
        assert!(two.contains("SHOP 1.0") && two.contains("is down"), "{two}");
        assert!(two.chars().count() < 260, "{two}");
    }

    #[test]
    fn a_host_with_two_certificates_opens_one_alert() {
        // The checks themselves are in monitor.rs; here are the dates they give, one after the other.
        let d = Db::new(1);
        let (old, new) = (T + 5 * DAY, T + 80 * DAY);
        let mut told = 0;
        for i in 0..200 {
            let t = T + i * 300;
            let end = if (i * 7919) % 5 < 2 { new } else { old };
            crate::monitor::saw_certificate(d.c(), 1, t, end).unwrap();
            told += usize::from(d.told(t).is_some());
        }
        assert_eq!((told, d.rows().len(), d.open()), (1, 1, 1));
        // Every server has the new one: over within the hour or so, and quiet.
        for i in 200..215 {
            crate::monitor::saw_certificate(d.c(), 1, T + i * 300, new).unwrap();
            assert_eq!(d.told(T + i * 300), None);
        }
        assert_eq!(d.open(), 0);
        // A plain renewal counts at once.
        let d = Db::new(1);
        crate::monitor::saw_certificate(d.c(), 1, T, old).unwrap();
        d.told(T);
        crate::monitor::saw_certificate(d.c(), 1, T + 300, new).unwrap();
        d.told(T + 300);
        assert_eq!(d.open(), 0);
    }

    async fn start(home: &Path, headless: bool) -> Arc<Core> {
        let opts = Options {
            headless,
            keychain: Ok(keyring_core::mock::Store::new().unwrap()),
            ..Default::default()
        };
        Core::start(home, opts).await.unwrap()
    }

    /// Stop a core, so its folder can be opened again.
    async fn stop(core: Arc<Core>) {
        let home = core.home.clone();
        drop(core);
        for _ in 0..100 {
            if crate::lock::CoreLock::acquire(&home).is_ok() {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("the core didn't stop");
    }

    fn breaks(core: &Core, site: i64) {
        core.db(|c| crate::history::checked(c, site, now(), false, "No answer.", None))
            .unwrap();
    }

    #[tokio::test]
    async fn what_a_core_without_a_window_found_is_told_once_by_the_next_window() {
        let home = tempfile::tempdir().unwrap();
        let core = start(home.path(), true).await;
        core.db(|c| {
            (1..=3).for_each(|id| add_site(c, id));
            Ok(())
        })
        .unwrap();
        for id in [1, 2, 3] {
            breaks(&core, id);
        }
        core.evaluate_alerts();
        // Over before anybody could be told.
        core.db(|c| crate::history::checked(c, 3, now(), true, "", None))
            .unwrap();
        core.evaluate_alerts();
        stop(core).await;

        let core = start(home.path(), false).await;
        core.starting.store(1, Ordering::SeqCst);
        assert_eq!(core.alerts_to_tell(), None, "not before the first round");
        core.starting.store(0, Ordering::SeqCst);
        core.watch.lock().unwrap().set_offline(1);
        assert_eq!(core.alerts_to_tell(), None, "nor while offline");
        core.forget_checks(1);
        assert_eq!(
            core.alerts_to_tell().unwrap().title,
            "2 things need a look on 2 sites"
        );
        assert_eq!(core.alerts_to_tell(), None);
        stop(core).await;

        let core = start(home.path(), false).await;
        core.evaluate_alerts();
        assert_eq!(core.alerts_to_tell(), None, "a restart tells nothing again");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn many_evaluations_at_once_open_one_alert_and_tell_it_once() {
        let home = tempfile::tempdir().unwrap();
        let core = start(home.path(), false).await;
        core.db(|c| {
            add_site(c, 1);
            Ok(())
        })
        .unwrap();
        breaks(&core, 1);
        let mut set = tokio::task::JoinSet::new();
        for _ in 0..16 {
            let core = core.clone();
            set.spawn(async move {
                core.evaluate_alerts();
                core.alerts_to_tell()
            });
        }
        let told: Vec<_> = set.join_all().await.into_iter().flatten().collect();
        assert_eq!(told.len(), 1);
        assert_eq!(core.alerts(false).unwrap().len(), 1);
    }

    #[tokio::test]
    async fn the_list_is_seen_hidden_and_goes_with_its_site() {
        let home = tempfile::tempdir().unwrap();
        let core = start(home.path(), false).await;
        core.db(|c| {
            (1..=2).for_each(|id| add_site(c, id));
            scan(c, 1, now(), &[("form", "low")], &[]);
            Ok(())
        })
        .unwrap();
        breaks(&core, 1);
        breaks(&core, 2);
        {
            let _round = core.batch();
            core.problems_changed();
            assert!(
                core.alerts(false).unwrap().is_empty(),
                "at the end of the round"
            );
        }
        let all = core.alerts(false).unwrap();
        let brief: Vec<_> = all
            .iter()
            .map(|a| (a.severity.as_str(), a.site.as_deref().unwrap(), a.seen))
            .collect();
        assert_eq!(
            brief,
            [
                ("danger", "Site 2", false),
                ("danger", "Site 1", false),
                ("info", "Site 1", false)
            ]
        );
        let mut events = core.subscribe();
        core.alerts_seen().unwrap();
        assert!(matches!(events.try_recv(), Ok(Changed::Alerts)));
        core.alerts_seen().unwrap();
        assert!(
            events.try_recv().is_err(),
            "nothing new to see, nothing to reload"
        );
        assert!(core.alerts(false).unwrap().iter().all(|a| a.seen));
        core.hide_alert(all[0].id, true).unwrap();
        assert!(core.alerts(false).unwrap()[0].hidden);
        core.hide_alert(all[0].id, false).unwrap();
        assert!(!core.alerts(false).unwrap()[0].hidden);
        core.db(|c| crate::history::checked(c, 2, now(), true, "", None))
            .unwrap();
        core.problems_changed();
        let past = core.alerts(true).unwrap();
        assert_eq!(
            (past.len(), past[0].title.as_str()),
            (1, "Site 2 is back up")
        );
        assert!(core.hide_alert(past[0].id, true).is_err());
        core.remove_site(1).await.unwrap();
        assert!(core.alerts(false).unwrap().is_empty());
        assert_eq!(core.alerts(true).unwrap().len(), 1);
    }

    /// 300 sites from 0.7.0 with old problems on most of them.
    #[tokio::test]
    async fn an_upgrade_from_0_7_0_tells_everything_old_in_one_calm_notice() {
        let home = tempfile::tempdir().unwrap();
        let at = now();
        crate::store::old_version(&crate::paths::database(home.path()), 11, |c| {
            for id in 1..=300_i64 {
                add_site(c, id);
                let report = format!(
                    r#"{{"site_id":{id},"checked_at":{at},"abandoned":[],"checksums":null,"notes":[],"vulnerabilities":[
                    {{"kind":"plugin","id":"woo/woo.php","name":"Woo","installed":"10.2","title":"Hole","severity":"high","fixed_in":"10.3","link":"https://x.test/v"}}]}}"#
                );
                c.execute(
                    "INSERT INTO security VALUES (?1, ?2, ?3)",
                    params![id, at, report],
                )
                .unwrap();
                for (ago, up) in [(600, true), (300, id % 10 > 0)] {
                    c.execute(
                        "INSERT INTO uptime (site_id, at, up, status, ms, error) VALUES (?1, ?2, ?3, 200, 1, 'No answer.')",
                        params![id, at - ago, up],
                    )
                    .unwrap();
                }
                c.execute(
                    "INSERT INTO monitors (site_id, cert_expires, domain, domain_expires, domain_at) VALUES (?1, ?2, 'x.test', ?3, ?4)",
                    [id, at + if id % 3 == 0 { 5 } else { 60 } * DAY, at + 400 * DAY, at],
                )
                .unwrap();
            }
        });
        let core = start(home.path(), false).await;
        core.evaluate_alerts();
        let n = core.alerts_to_tell().unwrap();
        assert_eq!(n.title, "430 things need a look on 300 sites");
        assert_eq!(n.body, "Open Alerts to see them.");
        assert_eq!(core.alerts(false).unwrap().len(), 430);
        let link = core.security_reports().unwrap()[0].vulnerabilities[0]
            .link
            .clone();
        assert_eq!(link.as_deref(), Some("https://x.test/v"));
        let started = std::time::Instant::now();
        core.evaluate_alerts();
        assert!(
            started.elapsed() < std::time::Duration::from_secs(1),
            "{:?}",
            started.elapsed()
        );
        assert_eq!(core.alerts_to_tell(), None);
    }

    /// The feed: 7.1.3 has two known vulnerabilities, 7.2 has none, everything else is clean.
    async fn feed() -> String {
        let app = axum::Router::new().route(
            "/{kind}/{slug}/",
            axum::routing::get(
                |axum::extract::Path((kind, slug)): axum::extract::Path<(String, String)>| async move {
                    let hole = |id: &str| serde_json::json!({ "source": [{ "id": id, "name": format!("Unauthenticated hole {id}") }], "impact": [] });
                    let list = (kind == "core" && slug == "7.1.3").then(|| [hole("a"), hole("b")]);
                    axum::Json(serde_json::json!({ "error": 0, "data": { "vulnerability": list } }))
                },
            ),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        url
    }

    /// 300 sites that `version` of the app scanned, on a WordPress it never mentioned.
    async fn upgraded(home: &Path, version: u32, feed: &str) -> Arc<Core> {
        let at = now();
        crate::store::old_version(&crate::paths::database(home), version, |c| {
            for id in 1..=300_i64 {
                add_site(c, id);
                let (runs, offered) = if id % 10 == 0 {
                    ("7.2", "null")
                } else {
                    ("7.1.3", "\"7.2\"")
                };
                let snapshot = format!(
                    r#"{{"wordpress":"{runs}","wordpress_update":{offered},"wordpress_update_known":true,"plugins":[],"themes":[],"translations":0,"updates_known":true,"needs_credentials":false}}"#
                );
                c.execute(
                    "INSERT INTO inventory (site_id, snapshot) VALUES (?1, ?2)",
                    params![id, snapshot],
                )
                .unwrap();
                let report = format!(
                    r#"{{"site_id":{id},"checked_at":{at},"abandoned":[],"checksums":null,"notes":[],"vulnerabilities":[]}}"#
                );
                c.execute(
                    "INSERT INTO security (site_id, checked_at, report) VALUES (?1, ?2, ?3)",
                    params![id, at, report],
                )
                .unwrap();
            }
        });
        let opts = Options {
            keychain: Ok(keyring_core::mock::Store::new().unwrap()),
            feeds: crate::security::Feeds {
                vulnerabilities: feed.into(),
                ..Default::default()
            },
            ..Default::default()
        };
        Core::start(home, opts).await.unwrap()
    }

    #[tokio::test]
    async fn many_old_sites_on_a_vulnerable_wordpress_are_one_calm_notice() {
        let feed = feed().await;
        // From 0.7.0, and from a version with alerts that has told things before.
        for (version, told) in [(11, false), (15, true)] {
            let home = tempfile::tempdir().unwrap();
            let core = upgraded(home.path(), version, &feed).await;
            if told {
                breaks(&core, 10);
                core.evaluate_alerts();
                assert!(core.alerts_to_tell().is_some());
            }
            core.compare_wordpress().await;
            let n = core.alerts_to_tell().unwrap();
            assert_eq!(
                n.title, "270 things need a look on 270 sites",
                "from {version}"
            );
            assert_eq!(n.body, "Open Alerts to see them.");
            let open = core.alerts(false).unwrap();
            let of_wordpress: Vec<_> = open.iter().filter(|a| a.kind == "vulnerability").collect();
            assert_eq!(
                of_wordpress.len(),
                270,
                "one a site, not one a vulnerability"
            );
            let a = of_wordpress.iter().find(|a| a.site_id == Some(1)).unwrap();
            assert_eq!(
                (a.title.as_str(), a.body.as_str(), a.severity.as_str()),
                (
                    "WordPress 7.1.3 has 2 known vulnerabilities",
                    "On Site 1. Update to 7.2, which has none known.",
                    "danger"
                )
            );
            let old: i64 = core
                .db(|c| {
                    c.query_row(
                        "SELECT count(*) FROM security_found WHERE is_new = 0 AND count = 2",
                        [],
                        |r| r.get(0),
                    )
                })
                .unwrap();
            assert_eq!(old, 270);
            // Nothing left to do, and nothing told again.
            core.compare_wordpress().await;
            core.evaluate_alerts();
            assert_eq!(
                (core.alerts_to_tell(), core.alerts(false).unwrap().len()),
                (None, open.len())
            );
        }
    }

    #[tokio::test]
    async fn without_an_answer_about_wordpress_the_old_sites_keep_waiting() {
        let home = tempfile::tempdir().unwrap();
        let core = upgraded(home.path(), 15, "http://127.0.0.1:9").await;
        core.compare_wordpress().await;
        assert_eq!(core.alerts(false).unwrap().len(), 0);
        let waiting: i64 = core
            .db(|c| {
                c.query_row(
                    "SELECT count(*) FROM security WHERE wordpress = 0",
                    [],
                    |r| r.get(0),
                )
            })
            .unwrap();
        assert_eq!(waiting, 300);
    }

    #[test]
    fn wordpress_is_told_once_and_once_more_when_it_turns_urgent() {
        let d = Db::new(1);
        d.check(1, T, true);
        d.scan(1, T, &[("form", "high")], &[]);
        d.told(T);
        let has = |t: i64, count: u32, urgent: bool, version: &str| {
            let what = Vulnerability {
                kind: "wordpress".into(),
                id: String::new(),
                name: "WordPress".into(),
                installed: version.into(),
                title: "Known vulnerabilities".into(),
                severity: Some("low".into()),
                fixed_in: None,
                link: None,
                count,
                urgent,
                offer: None,
                todo: String::new(),
            };
            let r = Report {
                site_id: 1,
                checked_at: t,
                vulnerabilities: vec![what],
                ..Default::default()
            };
            crate::history::scanned(d.c(), &r, &[("plugin".into(), "form".into())], |_, _| {
                Some(Some(version.into()))
            })
            .unwrap();
            d.told(t)
        };
        assert_eq!(
            has(T + DAY, 1, false, "7.1.3").unwrap(),
            "WordPress 7.1.3 has a known vulnerability\nOn Site 1. This connection can't see WordPress updates. Look under Dashboard, Updates on the site."
        );
        assert_eq!(
            has(T + 2 * DAY, 3, false, "7.1.3"),
            None,
            "more of the same"
        );
        assert!(
            has(T + 3 * DAY, 4, true, "7.1.3")
                .unwrap()
                .starts_with("WordPress 7.1.3 has 4 known vulnerabilities")
        );
        assert_eq!(has(T + 4 * DAY, 2, false, "7.1.4"), None);
        assert_eq!(has(T + 5 * DAY, 2, true, "7.1.4"), None);
        assert_eq!(d.open(), 2);
    }
}
