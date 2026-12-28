// SPDX-License-Identifier: GPL-3.0-or-later
//! Update rules: what a person leaves out, how long a new version waits, and when updates
//! may run. `Core::held` is the one place that says no to an update; every way to run one
//! ends in `safe_update::update_safely`, which asks it with the version the site offers at
//! that moment. The window is asked in `fleet::run_site`, before each change starts.
//!
//! No argument, plan or job can carry a way around a rule. A person changes the rule, which
//! leaves a line in the activity log.

use std::collections::HashMap;
use std::sync::Arc;

use jiff::civil::Time;
use jiff::{Timestamp, ToSpan, Zoned};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::activity::{Actor, Outcome};
use crate::connect::{SiteError, plain};
use crate::fleet::{Action, Inventory};
use crate::security::{SCAN_EVERY, Vulnerability, version_cmp};
use crate::{Changed, Core};

const DAY: i64 = 86_400;
/// The longest wait a person can set, in days.
pub const MAX_WAIT: u32 = 30;
/// An offer no site has shown for this long is forgotten.
const FORGET: i64 = 180 * DAY;
/// WordPress' own `package`: it has no file or folder.
pub const WORDPRESS: &str = "wordpress";

/// The time and time zone rules are read by. Tests set their own.
#[derive(Clone)]
pub struct Clock(Arc<dyn Fn() -> Zoned + Send + Sync>);

impl Default for Clock {
    fn default() -> Self {
        Self(Arc::new(Zoned::now))
    }
}

impl Clock {
    pub fn now(&self) -> Zoned {
        (self.0)()
    }

    /// This computer's clock, so many hours on: for scripts/backup-proof.sh.
    pub fn ahead(hours: i64) -> Self {
        Self(Arc::new(move || {
            Zoned::now().saturating_add(jiff::SignedDuration::from_hours(hours))
        }))
    }

    #[cfg(test)]
    pub(crate) fn fake(at: &str) -> (Self, Arc<std::sync::Mutex<Zoned>>) {
        let set = Arc::new(std::sync::Mutex::new(at.parse::<Zoned>().unwrap()));
        let read = set.clone();
        (Self(Arc::new(move || read.lock().unwrap().clone())), set)
    }
}

/// When updates may start, in this computer's time zone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Window {
    /// Off: any time.
    pub on: bool,
    /// 1 is Monday. A window that crosses midnight belongs to the day it starts on.
    pub days: Vec<i8>,
    /// "02:00".
    pub from: String,
    pub to: String,
}

impl Default for Window {
    fn default() -> Self {
        Self {
            on: false,
            days: (1..=7).collect(),
            from: "02:00".into(),
            to: "05:00".into(),
        }
    }
}

impl Window {
    fn times(&self) -> Option<(Time, Time)> {
        let read = |t: &str| Time::strptime("%H:%M", t).ok();
        Some((read(&self.from)?, read(&self.to)?))
    }

    pub(crate) fn checked(&self) -> Result<Self, SiteError> {
        let (from, to) = self
            .times()
            .ok_or_else(|| plain("Write the times as 02:00 and 05:00."))?;
        if from == to {
            return Err(plain(
                "The window has to end at another time than it starts.",
            ));
        }
        let mut days = self.days.clone();
        days.retain(|d| (1..=7).contains(d));
        days.sort_unstable();
        days.dedup();
        if self.on && days.is_empty() {
            return Err(plain("Pick at least one day."));
        }
        let word = |t: Time| t.strftime("%H:%M").to_string();
        Ok(Self {
            on: self.on,
            days,
            from: word(from),
            to: word(to),
        })
    }

    /// When it opens next; `None` when an update may start now.
    fn opens(&self, now: &Zoned) -> Option<i64> {
        if !self.on {
            return None;
        }
        // Checked when it was saved: one nobody can read holds nothing back forever.
        let (from, to) = self.times()?;
        let length = (from.duration_until(to).as_secs()).rem_euclid(DAY);
        let zone = now.time_zone();
        // The one that began yesterday can still be open.
        (-1..=8)
            .find_map(|n| {
                let day = now.date().checked_add(n.days()).ok()?;
                if !self.days.contains(&day.weekday().to_monday_one_offset()) {
                    return None;
                }
                let end_day = if to <= from {
                    day.tomorrow().ok()?
                } else {
                    day
                };
                // An hour the clocks skip starts when they have been put forward.
                let at = |d: jiff::civil::Date, t| d.to_datetime(t).to_zoned(zone.clone()).ok();
                let start = at(day, from)?.timestamp().as_second();
                let mut end = at(end_day, to)?.timestamp().as_second();
                if end <= start {
                    end = start + length;
                }
                (end > now.timestamp().as_second()).then_some(start)
            })
            .filter(|&start| start > now.timestamp().as_second())
    }
}

/// Something a person decided about one plugin, theme or version of WordPress.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    #[serde(default)]
    pub id: i64,
    /// `None`: every site.
    pub site_id: Option<i64>,
    /// plugin, theme or core.
    pub kind: String,
    /// Plugin file, theme folder, or `wordpress`.
    pub package: String,
    /// ignore, or no_wait: let one version through before its wait is over.
    pub rule: String,
    /// `None`: every version.
    pub version: Option<String>,
    /// What a person calls it.
    pub name: String,
    #[serde(default)]
    pub created_at: i64,
}

impl Rule {
    pub(crate) fn checked(&self) -> Result<Self, SiteError> {
        let text = |s: &str| s.trim().chars().take(200).collect::<String>();
        let r = Self {
            version: self.version.as_deref().map(text).filter(|v| !v.is_empty()),
            package: text(&self.package),
            name: text(&self.name),
            ..self.clone()
        };
        let known = matches!(&*r.kind, "plugin" | "theme" | "core")
            && matches!(&*r.rule, "ignore" | "no_wait")
            && !r.package.is_empty()
            && (r.kind == "core") == (r.package == WORDPRESS);
        if !known {
            return Err(plain("That isn't an update rule WP Sites HQ knows."));
        }
        if r.kind == "core" && r.version.is_none() {
            return Err(plain(
                "WordPress can only be ignored one version at a time: its updates close security holes.",
            ));
        }
        if r.rule == "no_wait" && (r.version.is_none() || r.site_id.is_some()) {
            return Err(plain("Name the version that doesn't have to wait."));
        }
        Ok(Self {
            name: if r.name.is_empty() {
                r.package.clone()
            } else {
                r.name.clone()
            },
            ..r
        })
    }

    fn what(&self) -> String {
        match &self.version {
            Some(v) => format!("{} {v}", self.name),
            None => self.name.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeldBy {
    Ignored,
    Waits,
    /// A rule may hold, and the site doesn't say which version it offers.
    Unknown,
}

/// Why an update isn't run now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Held {
    pub by: HeldBy,
    /// "Ignored by you", "Waits until 30 December".
    pub reason: String,
    /// The day a wait ends, "2026-12-30".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until: Option<String>,
    /// What a person should know besides.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// It closes a known vulnerability of the installed version.
    pub fixes: bool,
    /// The rules that ignore it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<i64>,
}

impl Held {
    /// As the change's own line says it.
    pub(crate) fn not_run(&self) -> String {
        match self.by {
            HeldBy::Ignored => "Not run: ignored by you.".into(),
            HeldBy::Waits => format!("Not run: it {}.", self.reason.replacen('W', "w", 1)),
            HeldBy::Unknown => {
                "Not run: the site doesn't say which version it offers, so your update rules can't be checked."
                    .into()
            }
        }
    }
}

/// Whether an update closes a known vulnerability, by the site's last scan.
#[derive(Clone, Copy, PartialEq)]
enum Fixes {
    Yes,
    No,
    NotKnown,
}

struct Scan {
    fresh: bool,
    unanswered: bool,
    wordpress: bool,
}

/// Everything the rules are read from, at one moment.
pub(crate) struct Rules {
    now: Zoned,
    wait: i64,
    wait_for_fixes: bool,
    window: Window,
    rules: Vec<Rule>,
    offers: HashMap<(String, String, String), i64>,
    sites: HashMap<i64, (Option<i64>, Option<Window>)>,
    problems: HashMap<i64, Vec<Vulnerability>>,
    scans: HashMap<i64, Scan>,
    /// Known vulnerabilities left in each offered version of WordPress.
    left: HashMap<String, Option<u32>>,
}

fn list(c: &Connection) -> rusqlite::Result<Vec<Rule>> {
    c.prepare_cached(
        "SELECT id, site_id, kind, package, rule, version, name, created_at FROM update_rules
         ORDER BY name COLLATE NOCASE, id",
    )?
    .query_map([], |r| {
        Ok(Rule {
            id: r.get(0)?,
            site_id: r.get(1)?,
            kind: r.get(2)?,
            package: r.get(3)?,
            rule: r.get(4)?,
            version: r.get(5)?,
            name: r.get(6)?,
            created_at: r.get(7)?,
        })
    })?
    .collect()
}

pub(crate) fn insert(c: &Connection, r: &Rule, now: i64) -> rusqlite::Result<usize> {
    c.execute(
        "INSERT INTO update_rules (site_id, kind, package, rule, version, name, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) ON CONFLICT DO NOTHING",
        params![r.site_id, r.kind, r.package, r.rule, r.version, r.name, now],
    )
}

/// Remember when each version a site offers was first seen anywhere.
pub(crate) fn saw_offers(c: &Connection, inv: &Inventory, now: i64) -> rusqlite::Result<()> {
    let mut st = c.prepare_cached(
        // The clock was ahead when it was first seen: it counts from now.
        "INSERT INTO offers (kind, package, version, first_seen, last_seen) VALUES (?1, ?2, ?3, ?4, ?4)
         ON CONFLICT DO UPDATE SET first_seen = min(first_seen, excluded.first_seen), last_seen = excluded.last_seen",
    )?;
    for (kind, items) in [("plugin", &inv.plugins), ("theme", &inv.themes)] {
        for i in items {
            if let Some(v) = &i.update {
                st.execute(params![kind, i.id, v, now])?;
            }
        }
    }
    if let Some(v) = &inv.wordpress_update {
        st.execute(params!["core", WORDPRESS, v, now])?;
    }
    c.execute("DELETE FROM offers WHERE last_seen < ?1", [now - FORGET])?;
    Ok(())
}

impl Rules {
    pub(crate) fn load(c: &Connection, now: Zoned) -> rusqlite::Result<Self> {
        let app = crate::business::settings(c)?;
        let at = now.timestamp().as_second();
        let sites: HashMap<_, _> = c
            .prepare_cached("SELECT id, update_wait, update_window FROM sites")?
            .query_map([], |r| {
                let window: Option<String> = r.get(2)?;
                let window = window.and_then(|w| serde_json::from_str(&w).ok());
                Ok((r.get(0)?, (r.get(1)?, window)))
            })?
            .collect::<Result<_, _>>()?;
        let rules = list(c)?;
        let mut out = Self {
            now,
            wait: app.update_wait.into(),
            wait_for_fixes: app.update_wait_fixes,
            window: app.update_window,
            rules,
            offers: HashMap::new(),
            sites,
            problems: HashMap::new(),
            scans: HashMap::new(),
            left: HashMap::new(),
        };
        let waits = out.wait > 0 || out.sites.values().any(|s| s.0.is_some_and(|w| w > 0));
        // Most people have no rules: nothing below can matter then.
        if !waits && out.rules.is_empty() {
            return Ok(out);
        }
        out.offers = c
            .prepare_cached("SELECT kind, package, version, first_seen FROM offers")?
            .query_map([], |r| Ok(((r.get(0)?, r.get(1)?, r.get(2)?), r.get(3)?)))?
            .collect::<Result<_, _>>()?;
        for o in crate::history::open_problems(c, None)? {
            out.problems.entry(o.site).or_default().push(o.what);
        }
        out.scans = c
            .prepare_cached(
                "SELECT site_id, checked_at, wordpress,
                        iif(json_valid(report), report ->> '$.unanswered', NULL) FROM security",
            )?
            .query_map([], |r| {
                let (checked, unanswered): (i64, Option<i64>) = (r.get(1)?, r.get(3)?);
                Ok((
                    r.get(0)?,
                    Scan {
                        fresh: unanswered.is_some() && (at - checked).abs() < 2 * SCAN_EVERY,
                        unanswered: unanswered != Some(0),
                        wordpress: r.get(2)?,
                    },
                ))
            })?
            .collect::<Result<_, _>>()?;
        let cores: Vec<_> = out
            .offers
            .keys()
            .filter(|k| k.0 == "core")
            .map(|k| k.2.clone())
            .collect();
        for v in cores {
            let left = crate::history::offer(c, Some(v.clone()), true)?.and_then(|o| o.left);
            out.left.insert(v, left);
        }
        Ok(out)
    }

    fn fixes(&self, site: i64, kind: &str, id: &str, installed: &str, to: &str) -> Fixes {
        let Some(scan) = self.scans.get(&site).filter(|s| s.fresh) else {
            return Fixes::NotKnown;
        };
        let wordpress = kind == "core";
        if wordpress && !scan.wordpress {
            return Fixes::NotKnown;
        }
        let mut known = self
            .problems
            .get(&site)
            .into_iter()
            .flatten()
            .filter(|v| {
                if wordpress {
                    v.kind == "wordpress"
                } else {
                    v.kind == kind && v.id == id
                }
            })
            .peekable();
        if known.peek().is_none() {
            return if scan.unanswered {
                Fixes::NotKnown
            } else {
                Fixes::No
            };
        }
        let mut out = Fixes::No;
        for v in known {
            match (&v.fixed_in, self.left.get(to)) {
                (Some(f), _) if version_cmp(f, to).is_le() && version_cmp(f, installed).is_gt() => {
                    return Fixes::Yes;
                }
                // WordPress' list names no fix: a version with fewer of them closes some.
                (None, Some(Some(left))) if wordpress && *left < v.count => return Fixes::Yes,
                (None, None | Some(None)) if wordpress => out = Fixes::NotKnown,
                _ => {}
            }
        }
        out
    }

    /// Why this update can't run now. `to` is the version that would be installed.
    pub(crate) fn held(
        &self,
        site: i64,
        kind: &str,
        package: &str,
        installed: Option<&str>,
        to: Option<&str>,
    ) -> Option<Held> {
        let to = to.map(str::trim);
        let fixes = to.map_or(Fixes::NotKnown, |to| {
            self.fixes(site, kind, package, installed.unwrap_or_default(), to)
        });
        let held = |by, reason: &str| Held {
            by,
            reason: reason.into(),
            until: None,
            note: String::new(),
            fixes: fixes == Fixes::Yes,
            rules: vec![],
        };
        const NO_VERSION: &str = "The site doesn't say which version it offers";
        let about = |rule: &str| {
            self.rules
                .iter()
                .filter(|r| r.rule == rule && r.kind == kind && r.package == package)
                .filter(|r| r.site_id.is_none_or(|s| s == site))
                .collect::<Vec<_>>()
        };
        let ignores = about("ignore");
        let hits: Vec<i64> = ignores
            .iter()
            .filter(|r| r.version.is_none() || r.version.as_deref() == to)
            .map(|r| r.id)
            .collect();
        if !hits.is_empty() {
            return Some(Held {
                rules: hits,
                ..held(HeldBy::Ignored, "Ignored by you")
            });
        }
        let own = self.sites.get(&site).and_then(|s| s.0);
        let wait = own.unwrap_or(self.wait) * DAY;
        let Some(to) = to else {
            return (wait > 0 || !ignores.is_empty()).then(|| held(HeldBy::Unknown, NO_VERSION));
        };
        if wait == 0
            || about("no_wait")
                .iter()
                .any(|r| r.version.as_deref() == Some(to))
        {
            return None;
        }
        if !self.wait_for_fixes && fixes == Fixes::Yes {
            return None;
        }
        let now = self.now.timestamp().as_second();
        let key = (kind.to_string(), package.to_string(), to.to_string());
        let over = self.offers.get(&key).map_or(now, |&t| t.min(now)) + wait;
        if now >= over {
            return None;
        }
        let day = Timestamp::from_second(over)
            .ok()?
            .to_zoned(self.now.time_zone().clone());
        Some(Held {
            until: Some(day.date().to_string()),
            note: if !self.wait_for_fixes && fixes == Fixes::NotKnown {
                "It isn't known whether it fixes a vulnerability: the last security scan is missing, old or incomplete.".into()
            } else {
                String::new()
            },
            ..held(
                HeldBy::Waits,
                &day.strftime("Waits until %-d %B").to_string(),
            )
        })
    }

    /// When this site's window opens next; `None`: updates may start now.
    pub(crate) fn opens(&self, site: i64) -> Option<i64> {
        let own = self.sites.get(&site).and_then(|s| s.1.as_ref());
        own.unwrap_or(&self.window).opens(&self.now)
    }

    /// Fill in what is held, for the screens.
    pub(crate) fn mark(&self, site: i64, inv: &mut Inventory) {
        for (kind, items) in [("plugin", &mut inv.plugins), ("theme", &mut inv.themes)] {
            for i in items.iter_mut().filter(|i| i.update.is_some()) {
                i.held = self.held(site, kind, &i.id, Some(&i.version), i.update.as_deref());
            }
        }
        if inv.wordpress_update.is_some() {
            inv.wordpress_held = self.held(
                site,
                "core",
                WORDPRESS,
                inv.wordpress.as_deref(),
                inv.wordpress_update.as_deref(),
            );
        }
    }
}

/// Every rule, and when each site's window opens when updates can't start now.
#[derive(Debug, Clone, Serialize)]
pub struct AllRules {
    pub rules: Vec<Rule>,
    pub opens: HashMap<i64, i64>,
}

impl Core {
    pub(crate) fn rules(&self) -> Result<Rules, SiteError> {
        let now = self.clock.now();
        self.db(|c| Rules::load(c, now))
    }

    /// The gate: why this change can't run on this site now, or nothing. `version` is what the
    /// site offers at this moment. Only updates can be held.
    pub fn held(
        &self,
        site: i64,
        action: &Action,
        version: Option<&str>,
    ) -> Result<Option<Held>, SiteError> {
        let Some((kind, package)) = action.updates() else {
            return Ok(None);
        };
        let installed = self
            .inventory_of(site)?
            .and_then(|i| {
                crate::history::runs(
                    &i,
                    crate::sites::Mode::ClassicMonks,
                    if kind == "core" { WORDPRESS } else { kind },
                    package,
                )
            })
            .flatten();
        Ok(self
            .rules()?
            .held(site, kind, package, installed.as_deref(), version))
    }

    pub fn rules_list(&self) -> Result<AllRules, SiteError> {
        let rules = self.rules()?;
        let opens = rules
            .sites
            .keys()
            .filter_map(|&id| Some((id, rules.opens(id)?)))
            .collect();
        Ok(AllRules {
            rules: rules.rules,
            opens,
        })
    }

    pub(crate) fn rules_changed(&self) {
        let _ = self.changed.send(Changed::Inventory);
        let _ = self.changed.send(Changed::Jobs);
    }

    /// A person ignores something, or lets a version through. Only the window calls this.
    pub fn rule_add(&self, r: &Rule) -> Result<AllRules, SiteError> {
        let r = r.checked()?;
        if let Some(site) = r.site_id {
            self.site(site)?;
        }
        let now = self.clock.now().timestamp().as_second();
        if self.db(|c| insert(c, &r, now))? > 0 {
            let every = if r.site_id.is_none() {
                " on every site"
            } else {
                ""
            };
            let what = match &*r.rule {
                "ignore" => format!("Ignored updates of {}{every}", r.what()),
                _ => format!("Let {} through without waiting", r.what()),
            };
            self.record(
                Actor::Human,
                r.site_id,
                &what,
                Outcome::Done,
                "Update rule.",
            );
            self.rules_changed();
        }
        self.rules_list()
    }

    pub fn rule_remove(&self, id: i64) -> Result<AllRules, SiteError> {
        let gone = self.db(|c| {
            let r = list(c)?.into_iter().find(|r| r.id == id);
            c.execute("DELETE FROM update_rules WHERE id = ?1", [id])?;
            Ok(r)
        })?;
        if let Some(r) = gone {
            let what = match &*r.rule {
                "ignore" => format!("Stopped ignoring updates of {}", r.what()),
                _ => format!("Lets {} wait again", r.what()),
            };
            self.record(
                Actor::Human,
                r.site_id,
                &what,
                Outcome::Done,
                "Update rule.",
            );
            self.rules_changed();
        }
        self.rules_list()
    }

    /// One site's own wait and window; `None` is as in Settings.
    pub fn set_site_rules(
        &self,
        id: i64,
        wait: Option<u32>,
        window: Option<&Window>,
    ) -> Result<crate::sites::Site, SiteError> {
        let wait = wait.map(checked_wait).transpose()?;
        let window = window.map(Window::checked).transpose()?;
        self.site(id)?;
        self.db(|c| save_site_rules(c, id, wait, window.as_ref()))?;
        let detail = match (wait, &window) {
            (None, None) => "As in Settings.".into(),
            (wait, window) => said(wait, window.as_ref()),
        };
        self.record(
            Actor::Human,
            Some(id),
            "Changed the site's update rules",
            Outcome::Done,
            &detail,
        );
        self.notify();
        self.rules_changed();
        self.site(id)
    }

    /// The settings were saved: a change to the rules goes in the log with its date.
    pub(crate) fn settings_changed(
        &self,
        was: &crate::business::AppSettings,
        is: &crate::business::AppSettings,
    ) {
        let rules = |s: &crate::business::AppSettings| {
            (s.update_wait, s.update_wait_fixes, s.update_window.clone())
        };
        if rules(was) == rules(is) {
            return;
        }
        let mut detail = said(Some(is.update_wait), Some(&is.update_window));
        if is.update_wait > 0 && is.update_wait_fixes {
            detail += " Fixes for known vulnerabilities wait too.";
        }
        self.record(
            Actor::Human,
            None,
            "Changed the update rules",
            Outcome::Done,
            &detail,
        );
        self.rules_changed();
    }

    /// A wait ended since the last look: the lists change without anybody doing anything.
    pub(crate) fn a_wait_ended(&self) {
        let now = self.clock.now().timestamp().as_second();
        let last = self
            .looked_at
            .swap(now, std::sync::atomic::Ordering::Relaxed);
        let ended = self.db(|c| {
            let app = crate::business::settings(c)?.update_wait;
            c.query_row(
                "SELECT EXISTS (SELECT 1 FROM offers, (SELECT ?1 AS days UNION SELECT update_wait FROM sites) w
                                WHERE first_seen + w.days * 86400 > ?2 AND first_seen + w.days * 86400 <= ?3)",
                params![app, last, now],
                |r| r.get::<_, bool>(0),
            )
        });
        if last > 0 && ended.is_ok_and(|e| e) {
            self.rules_changed();
        }
    }
}

pub(crate) fn checked_wait(days: u32) -> Result<u32, SiteError> {
    if days > MAX_WAIT {
        return Err(plain(format!(
            "An update can wait at most {MAX_WAIT} days."
        )));
    }
    Ok(days)
}

pub(crate) fn save_site_rules(
    c: &Connection,
    id: i64,
    wait: Option<u32>,
    window: Option<&Window>,
) -> rusqlite::Result<usize> {
    c.execute(
        "UPDATE sites SET update_wait = ?2, update_window = ?3 WHERE id = ?1",
        params![
            id,
            wait,
            window.map(|w| serde_json::to_string(w).expect("plain struct"))
        ],
    )
}

/// "Updates wait 3 days. They run between 02:00 and 05:00 on Mon, Tue."
fn said(wait: Option<u32>, window: Option<&Window>) -> String {
    const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    let mut out = vec![];
    match wait {
        Some(0) => out.push("Updates don't wait.".to_string()),
        Some(1) => out.push("Updates wait 1 day.".into()),
        Some(n) => out.push(format!("Updates wait {n} days.")),
        None => {}
    }
    match window {
        Some(w) if w.on && w.days.len() == 7 => {
            out.push(format!(
                "They run between {} and {} every day.",
                w.from, w.to
            ));
        }
        Some(w) if w.on => {
            let days: Vec<_> = w.days.iter().map(|&d| DAYS[d as usize - 1]).collect();
            out.push(format!(
                "They run between {} and {} on {}.",
                w.from,
                w.to,
                days.join(", ")
            ));
        }
        Some(_) => out.push("They run at any time.".into()),
        None => {}
    }
    out.join(" ")
}

/// The rules of one site as an AI agent reads them. It can't change them.
pub(crate) fn for_agents(
    core: &Core,
    sites: &[crate::sites::Site],
) -> Result<Vec<Value>, SiteError> {
    let app = core.app_settings()?;
    let all = core.db(list)?;
    Ok(sites
        .iter()
        .map(|s| {
            let window = s.update_window.as_ref().unwrap_or(&app.update_window);
            let mut v = json!(s);
            // agent_call refuses these, so agents don't see them either.
            for list in ["abilities", "read_only"] {
                if let Some(tools) = v["capabilities"][list].as_array_mut() {
                    tools.retain(|t| !t.as_str().is_some_and(crate::agents::is_backup_tool));
                }
            }
            v["update_rules"] = json!({
                "wait_days": s.update_wait.unwrap_or(app.update_wait),
                "vulnerability_fixes_wait": app.update_wait_fixes,
                "window": window.on.then_some(window),
                "ignored": all.iter()
                    .filter(|r| r.rule == "ignore" && r.site_id.is_none_or(|id| id == s.id))
                    .map(|r| json!({ "kind": r.kind, "package": r.package, "name": r.name, "version": r.version }))
                    .collect::<Vec<_>>(),
            });
            v
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::{Change, ItemState, Job, JobItem};
    use crate::safe_update::tests::{BOOM, THEME, WOO, World, plugin, theme};
    use crate::testsite::TestSite;

    const UPDATE_TOOLS: [&str; 5] = [
        "update-plugin",
        "update-theme",
        "update-core",
        "install-zip",
        "update-translations",
    ];

    fn at(s: &str) -> Zoned {
        s.parse().unwrap()
    }

    fn window(days: &[i8], from: &str, to: &str) -> Window {
        Window {
            on: true,
            days: days.into(),
            from: from.into(),
            to: to.into(),
        }
    }

    fn ignore(site: Option<i64>, kind: &str, package: &str, version: Option<&str>) -> Rule {
        Rule {
            id: 0,
            site_id: site,
            kind: kind.into(),
            package: package.into(),
            rule: "ignore".into(),
            version: version.map(String::from),
            name: "WooCommerce".into(),
            created_at: 0,
        }
    }

    impl World {
        fn set(&self, when: &str) {
            *self.clock.lock().unwrap() = at(when);
        }

        fn settings(&self, f: impl FnOnce(&mut crate::business::AppSettings)) {
            let mut s = self.core.app_settings().unwrap();
            f(&mut s);
            self.core.save_app_settings(&s).unwrap();
        }

        /// No update call arrived at any site.
        fn nothing_sent(&self) {
            for (site, _) in &self.sites {
                let s = site.state();
                let sent: Vec<_> = s
                    .calls
                    .iter()
                    .filter(|(t, _)| {
                        UPDATE_TOOLS.contains(&&**t)
                            || t.contains("rollback")
                            || t.contains("restore")
                    })
                    .collect();
                assert!(sent.is_empty(), "{sent:?}");
            }
        }

        async fn start(&self, changes: &[(i64, Action)]) -> Job {
            self.core
                .start_job("Night", self.changes(changes))
                .await
                .unwrap()
        }

        fn changes(&self, changes: &[(i64, Action)]) -> Vec<Change> {
            changes
                .iter()
                .cloned()
                .map(|(site_id, action)| Change { site_id, action })
                .collect()
        }

        fn job(&self, id: i64) -> Job {
            self.core.job(id).unwrap()
        }

        /// Until nothing in the job runs, whether it is over or waits for a window.
        async fn settle(&self, id: i64) -> Job {
            // The spawned job has to take its sites first.
            tokio::time::sleep(std::time::Duration::from_millis(60)).await;
            for _ in 0..1500 {
                let busy = self.core.running.lock().unwrap().contains_key(&id);
                let j = self.job(id);
                if !busy && j.items.iter().all(|i| i.state != ItemState::Running) {
                    return j;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            panic!("the job didn't settle");
        }

        async fn tick(&self, id: i64) -> Job {
            self.core.run_queue();
            self.settle(id).await
        }

        /// The last scan of the first site: when, and what it found with a fix.
        fn scan(&self, when: &str, found: &[(&str, &str, &str)], unanswered: usize) {
            let t = at(when).timestamp().as_second();
            let vulnerabilities = found
                .iter()
                .map(|(kind, id, fixed)| Vulnerability {
                    kind: kind.to_string(),
                    id: id.to_string(),
                    name: "X".into(),
                    installed: if *kind == "wordpress" {
                        "7.1.3"
                    } else {
                        "10.2.0"
                    }
                    .into(),
                    title: "Hole".into(),
                    severity: None,
                    fixed_in: (!fixed.is_empty()).then(|| fixed.to_string()),
                    link: None,
                    count: 3,
                    urgent: false,
                    offer: None,
                    todo: String::new(),
                })
                .collect();
            let r = crate::security::Report {
                site_id: self.id(),
                checked_at: t,
                vulnerabilities,
                unanswered,
                ..Default::default()
            };
            self.core
                .db(|c| {
                    c.execute("DELETE FROM security_found", [])?;
                    crate::history::scanned(c, &r, &[], |_, _| None)?;
                    c.execute(
                        "INSERT INTO security (site_id, checked_at, report, wordpress) VALUES (?1, ?2, ?3, 1)
                         ON CONFLICT DO UPDATE SET checked_at = ?2, report = ?3, wordpress = 1",
                        params![r.site_id, t, serde_json::to_string(&r).unwrap()],
                    )
                })
                .unwrap();
        }

        fn held_now(&self, action: &Action, version: &str) -> Option<Held> {
            self.core.held(self.id(), action, Some(version)).unwrap()
        }

        fn alerts(&self) -> Vec<(String, String, String)> {
            let all = self.core.alerts(false).unwrap();
            all.into_iter().map(|a| (a.kind, a.title, a.body)).collect()
        }
    }

    fn states(j: &Job) -> Vec<ItemState> {
        j.items.iter().map(|i| i.state).collect()
    }

    fn said(i: &JobItem) -> (ItemState, &str) {
        (i.state, &i.message)
    }

    // ---- the window

    #[test]
    fn a_window_opens_on_its_days_and_may_cross_midnight() {
        let night = window(&[1, 2, 3, 4, 5], "02:00", "05:00");
        let opens = |w: &Window, now: &str| {
            let now = at(now);
            w.opens(&now).map(|t| {
                Timestamp::from_second(t)
                    .unwrap()
                    .to_zoned(now.time_zone().clone())
                    .strftime("%a %H:%M")
                    .to_string()
            })
        };
        // 2026-12-29 is a Tuesday.
        assert_eq!(
            opens(&night, "2026-12-29T01:59:59[Europe/Berlin]").as_deref(),
            Some("Tue 02:00")
        );
        assert_eq!(opens(&night, "2026-12-29T02:00[Europe/Berlin]"), None);
        assert_eq!(opens(&night, "2026-12-29T04:59:59[Europe/Berlin]"), None);
        assert_eq!(
            opens(&night, "2026-12-29T05:00[Europe/Berlin]").as_deref(),
            Some("Wed 02:00")
        );
        assert_eq!(
            opens(&night, "2027-01-01T12:00[Europe/Berlin]").as_deref(),
            Some("Mon 02:00")
        );
        // Friday 22:00 to 04:00 is open on Saturday morning, not on Friday morning.
        let late = window(&[5], "22:00", "04:00");
        assert_eq!(
            opens(&late, "2027-01-01T03:00[Europe/Berlin]").as_deref(),
            Some("Fri 22:00")
        );
        assert_eq!(opens(&late, "2027-01-01T23:30[Europe/Berlin]"), None);
        assert_eq!(opens(&late, "2027-01-02T03:59[Europe/Berlin]"), None);
        assert_eq!(
            opens(&late, "2027-01-02T04:00[Europe/Berlin]").as_deref(),
            Some("Fri 22:00")
        );
        // Off, or the same moment in another time zone.
        assert_eq!(
            opens(
                &Window {
                    on: false,
                    ..night.clone()
                },
                "2026-12-29T12:00[Europe/Berlin]"
            ),
            None
        );
        assert_eq!(opens(&night, "2026-12-29T03:00[Asia/Kolkata]"), None);
        assert_eq!(
            opens(&night, "2026-12-28T22:30[Europe/Berlin]").as_deref(),
            Some("Tue 02:00")
        );
    }

    #[test]
    fn a_window_holds_over_both_changes_of_the_clocks() {
        let w = window(&[1, 2, 3, 4, 5, 6, 7], "02:00", "03:00");
        // The night the clocks go forward has no 02:00: it opens at 03:00, for as long.
        let before = at("2027-03-28T01:59:59[Europe/Berlin]");
        let start = at("2027-03-28T03:00[Europe/Berlin]")
            .timestamp()
            .as_second();
        assert_eq!(w.opens(&before), Some(start));
        assert_eq!(w.opens(&at("2027-03-28T03:59[Europe/Berlin]")), None);
        assert!(w.opens(&at("2027-03-28T04:00[Europe/Berlin]")).is_some());
        // The night they go back has 02:00 twice: open through both.
        for t in [
            "2026-10-25T02:30+02:00[Europe/Berlin]",
            "2026-10-25T02:30+01:00[Europe/Berlin]",
        ] {
            assert_eq!(w.opens(&at(t)), None, "{t}");
        }
        assert!(w.opens(&at("2026-10-25T03:00[Europe/Berlin]")).is_some());
    }

    #[test]
    fn a_window_that_makes_no_sense_is_refused() {
        assert!(window(&[1], "02:00", "02:00").checked().is_err());
        assert!(window(&[], "02:00", "03:00").checked().is_err());
        assert!(window(&[1], "2 am", "03:00").checked().is_err());
        assert!(window(&[1], "25:00", "03:00").checked().is_err());
        let w = window(&[7, 1, 1, 9], "2:00", "03:00").checked().unwrap();
        assert_eq!((w.days, w.from.as_str()), (vec![1, 7], "02:00"));
    }

    // ---- every way to an update ends at the gate

    fn all_three() -> [(Action, &'static str, &'static str, &'static str); 3] {
        [
            (plugin(), "plugin", WOO, "10.3.0"),
            (theme(), "theme", THEME, "1.3"),
            (Action::UpdateCore, "core", WORDPRESS, "7.2"),
        ]
    }

    /// The lists, a job, a retry, a confirmed plan, the socket: an ignored update is never sent.
    #[tokio::test]
    async fn an_ignored_update_is_not_sent_whichever_way_it_is_asked_for() {
        let w = World::new(2).await;
        for (_, kind, package, version) in all_three() {
            w.core
                .rule_add(&ignore(None, kind, package, Some(version)))
                .unwrap();
        }
        let actions: Vec<_> = w
            .sites
            .iter()
            .flat_map(|s| all_three().map(|a| (s.1, a.0)))
            .collect();
        // The screens count from here.
        for i in w.core.inventories().unwrap() {
            let inv = i.inventory;
            assert_eq!(
                inv.plugins[0].held.as_ref().unwrap().reason,
                "Ignored by you"
            );
            assert!(inv.themes[0].held.is_some() && inv.wordpress_held.is_some());
        }
        // A job, and the same again as Retry sends it.
        for _ in 0..2 {
            let job = w.run(actions.clone()).await;
            for i in &job.items {
                assert_eq!(said(i), (ItemState::Skipped, "Not run: ignored by you."));
            }
        }
        // A plan says so before anybody confirms it, and a confirmed one doesn't run it.
        let plan = w
            .core
            .propose_plan("P", w.changes(&actions), Some("Claude"))
            .unwrap();
        assert!(
            plan.items
                .iter()
                .all(|i| i.held.as_ref().unwrap().by == HeldBy::Ignored)
        );
        w.core.confirm_plan(plan.id).await.unwrap();
        let job = w.wait(plan.id).await;
        assert!(states(&job).iter().all(|s| *s == ItemState::Skipped));
        // An agent on the socket, and through the site's own MCP adapter.
        let url = &w.site().url;
        for (tool, args) in [
            ("update-plugin", json!({ "plugin_file": WOO })),
            ("update-theme", json!({ "stylesheet": THEME })),
            ("update-core", json!({})),
        ] {
            assert!(w.core.agent_call(url, tool, args.clone()).await.is_err());
            let run =
                json!({ "ability_name": format!("classic-monks/{tool}"), "parameters": args });
            assert!(
                w.core
                    .agent_call(url, "mcp-adapter-execute-ability", run)
                    .await
                    .is_err()
            );
        }
        w.nothing_sent();
        // The log says who stopped it, and it isn't a failure.
        let log = w.core.activity_log(None).unwrap();
        assert!(
            log.iter()
                .any(|e| e.what == "Update WooCommerce" && e.outcome == Outcome::Refused)
        );
        assert!(log.iter().any(|e| e.what
            == "Ignored updates of WooCommerce 10.3.0 on every site"
            && e.actor == Actor::Human));
    }

    #[tokio::test]
    async fn ignoring_is_for_one_site_or_all_and_for_one_version_or_every() {
        let w = World::new(2).await;
        let (a, b) = (w.sites[0].1, w.sites[1].1);
        w.core
            .rule_add(&ignore(Some(a), "plugin", WOO, None))
            .unwrap();
        w.core
            .rule_add(&ignore(None, "theme", THEME, Some("1.2.9")))
            .unwrap();
        let job = w
            .run(vec![(a, plugin()), (b, plugin()), (a, theme())])
            .await;
        assert_eq!(
            states(&job),
            [ItemState::Skipped, ItemState::Done, ItemState::Done]
        );
        // WordPress: never all of its versions. Nonsense isn't kept.
        assert!(
            w.core
                .rule_add(&ignore(None, "core", WORDPRESS, None))
                .is_err()
        );
        assert!(w.core.rule_add(&ignore(None, "plugin", " ", None)).is_err());
        assert!(
            w.core
                .rule_add(&ignore(None, "core", WOO, Some("1")))
                .is_err()
        );
        assert!(
            w.core
                .rule_add(&ignore(Some(999), "plugin", WOO, None))
                .is_err()
        );
        // Twice is once, and gone is gone.
        let r = w
            .core
            .rule_add(&ignore(Some(a), "plugin", WOO, None))
            .unwrap()
            .rules;
        assert_eq!(r.len(), 2);
        for r in r {
            w.core.rule_remove(r.id).unwrap();
        }
        assert_eq!(w.one(plugin()).await.0, ItemState::Done);
    }

    #[tokio::test]
    async fn a_rule_added_at_any_moment_before_the_change_holds_it() {
        // After the plan was proposed; after it was confirmed, while another job has the site.
        for confirmed in [false, true] {
            let w = World::new(1).await;
            let plan = w
                .core
                .propose_plan("P", w.changes(&[(w.id(), plugin())]), None)
                .unwrap();
            assert!(plan.items[0].held.is_none());
            let lock = w.core.site_lock(w.id());
            let busy = lock.lock().await;
            if confirmed {
                w.core.confirm_plan(plan.id).await.unwrap();
            }
            w.core.rule_add(&ignore(None, "plugin", WOO, None)).unwrap();
            assert!(w.job(plan.id).items[0].held.is_some());
            if !confirmed {
                w.core.confirm_plan(plan.id).await.unwrap();
            }
            drop(busy);
            assert_eq!(w.wait(plan.id).await.items[0].state, ItemState::Skipped);
            w.nothing_sent();
        }
        // While the job runs: the pages are being checked.
        for (action, kind, package, _) in all_three() {
            let w = World::new(1).await;
            let core = w.core.clone();
            let version = (kind == "core").then_some("7.2");
            let r = ignore(None, kind, package, version);
            w.site().state().on_shop = Some(Box::new(move |_| {
                core.rule_add(&r).unwrap();
            }));
            assert_eq!(
                w.one(action).await,
                (ItemState::Skipped, "Not run: ignored by you.".into())
            );
            w.nothing_sent();
        }
    }

    /// Attack: 10.3.0 was planned and has waited; the site offers 10.4.0 when it runs.
    #[tokio::test]
    async fn another_version_than_planned_is_judged_as_what_it_is() {
        for old_connector in [false, true] {
            let w = World::with(
                1,
                if old_connector {
                    |s: &TestSite| {
                        s.state().hq_connector = json!({ "version": "1.0.7", "hosts": [] })
                    }
                } else {
                    |_: &TestSite| {}
                },
            )
            .await;
            w.set("2026-12-01T12:00[Europe/Berlin]");
            w.core.refresh_inventory(w.id()).await.unwrap();
            w.settings(|s| s.update_wait = 3);
            w.set("2026-12-10T12:00[Europe/Berlin]");
            assert_eq!(w.held_now(&plugin(), "10.3.0"), None, "it has waited");
            w.site().state().plugins[0]["update"] = json!("10.4.0");
            let (state, m) = w.one(plugin()).await;
            assert_eq!(
                (state, m.as_str()),
                (ItemState::Skipped, "Not run: it waits until 13 December.")
            );
            w.nothing_sent();
        }
        // An older connector installs whatever is newest, so the site is asked again right before.
        let w = World::with(1, |s| {
            let mut s = s.state();
            s.hq_connector = json!({ "version": "1.0.7", "hosts": [] });
            s.on_shop = None;
        })
        .await;
        w.core
            .rule_add(&ignore(None, "plugin", WOO, Some("10.4.0")))
            .unwrap();
        w.site().state().on_shop = Some(Box::new(|s| s.plugins[0]["update"] = json!("10.4.0")));
        assert_eq!(w.one(plugin()).await.0, ItemState::Skipped);
        w.nothing_sent();
        // And one with rules on it that doesn't name a version is not sent blind.
        w.site().state().plugins[0]["update"] = Value::Null;
        let (state, m) = w.one(plugin()).await;
        assert_eq!(state, ItemState::Skipped);
        assert!(
            m.starts_with("Not run: the site doesn't say which version it offers"),
            "{m}"
        );
        w.nothing_sent();
    }

    // ---- waiting

    #[tokio::test]
    async fn a_version_waits_from_when_any_site_first_showed_it() {
        let w = World::new(2).await;
        let (a, b) = (w.sites[0].1, w.sites[1].1);
        w.core.db(|c| c.execute("DELETE FROM offers", [])).unwrap();
        w.set("2026-12-20T09:00[Europe/Berlin]");
        w.core.refresh_inventory(b).await.unwrap();
        w.settings(|s| s.update_wait = 7);
        w.set("2026-12-26T09:00[Europe/Berlin]");
        w.core.refresh_inventory(a).await.unwrap();
        let held = w.held_now(&plugin(), "10.3.0").unwrap();
        assert_eq!(
            (held.reason.as_str(), held.until.as_deref()),
            ("Waits until 27 December", Some("2026-12-27"))
        );
        assert!(
            held.note.contains("isn't known"),
            "never scanned: {}",
            held.note
        );
        let (state, m) = w.one(plugin()).await;
        assert_eq!(
            (state, m.as_str()),
            (ItemState::Skipped, "Not run: it waits until 27 December.")
        );
        // Its own wait on one site; 0 there is no wait at all.
        w.core.set_site_rules(a, Some(0), None).unwrap();
        assert_eq!(w.held_now(&plugin(), "10.3.0"), None);
        assert!(w.core.held(b, &plugin(), Some("10.3.0")).unwrap().is_some());
        w.core.set_site_rules(a, None, None).unwrap();
        assert!(w.core.set_site_rules(a, Some(31), None).is_err());
        // One version let through, everywhere; the next one still waits.
        let r = Rule {
            rule: "no_wait".into(),
            ..ignore(None, "plugin", WOO, Some("10.3.0"))
        };
        assert!(
            w.core
                .rule_add(&Rule {
                    version: None,
                    ..r.clone()
                })
                .is_err()
        );
        w.core.rule_add(&r).unwrap();
        assert_eq!(w.held_now(&plugin(), "10.3.0"), None);
        assert!(w.held_now(&plugin(), "10.4.0").is_some());
        // Over by itself.
        w.set("2026-12-27T09:00[Europe/Berlin]");
        assert_eq!(w.held_now(&theme(), "1.3"), None);
        // The clock was years ahead when it was first seen: it counts from the next look.
        w.core
            .db(|c| {
                c.execute(
                    "UPDATE offers SET first_seen = 9999999999 WHERE kind = 'theme'",
                    [],
                )
            })
            .unwrap();
        w.core.refresh_inventory(a).await.unwrap();
        assert_eq!(
            w.held_now(&theme(), "1.3").unwrap().until.as_deref(),
            Some("2027-01-03")
        );
        // Half a year unseen is forgotten.
        w.set("2027-08-01T09:00[Europe/Berlin]");
        w.site().state().plugins[0]["update"] = Value::Null;
        w.core.refresh_inventory(a).await.unwrap();
        let left: i64 = w
            .core
            .db(|c| {
                c.query_row(
                    "SELECT count(*) FROM offers WHERE kind = 'plugin'",
                    [],
                    |r| r.get(0),
                )
            })
            .unwrap();
        assert_eq!(left, 0);
    }

    #[tokio::test]
    async fn a_fix_for_a_known_vulnerability_does_not_wait_unless_told_to() {
        let w = World::new(1).await;
        w.set("2026-12-20T09:00[Europe/Berlin]");
        w.core.refresh_inventory(w.id()).await.unwrap();
        w.settings(|s| s.update_wait = 7);
        let scanned = "2026-12-20T03:00[Europe/Berlin]";
        let is = |action: &Action, to: &str| w.held_now(action, to).map(|h| h.note.is_empty());
        // Known to fix nothing: waits, with nothing more to say.
        w.scan(scanned, &[], 0);
        assert_eq!(is(&plugin(), "10.3.0"), Some(true));
        // Fixed at or below what is offered; not when the fix is still to come.
        w.scan(scanned, &[("plugin", WOO, "10.2.5")], 0);
        assert_eq!(is(&plugin(), "10.3.0"), None);
        w.scan(scanned, &[("plugin", WOO, "10.3.1")], 0);
        assert_eq!(is(&plugin(), "10.3.0"), Some(true));
        w.scan(scanned, &[("plugin", WOO, "")], 0);
        assert_eq!(is(&plugin(), "10.3.0"), Some(true));
        // Old, incomplete, unreadable or missing is not known: waits, and says so.
        w.scan(
            "2026-12-15T03:00[Europe/Berlin]",
            &[("plugin", WOO, "10.2.5")],
            0,
        );
        assert_eq!(is(&plugin(), "10.3.0"), Some(false));
        w.scan(scanned, &[], 2);
        assert_eq!(is(&plugin(), "10.3.0"), Some(false));
        w.scan(scanned, &[("plugin", WOO, "10.2.5")], 0);
        w.core
            .db(|c| c.execute("UPDATE security SET report = '{'", []))
            .unwrap();
        assert_eq!(is(&plugin(), "10.3.0"), Some(false));
        w.core
            .db(|c| c.execute("DELETE FROM security", []))
            .unwrap();
        assert_eq!(is(&plugin(), "10.3.0"), Some(false));

        // Ignoring wins, and says what it leaves open.
        w.scan(scanned, &[("plugin", WOO, "10.2.5")], 0);
        let id = w
            .core
            .rule_add(&ignore(None, "plugin", WOO, None))
            .unwrap()
            .rules[0]
            .id;
        let held = w.held_now(&plugin(), "10.3.0").unwrap();
        assert_eq!((held.by, held.fixes), (HeldBy::Ignored, true));
        assert_eq!(w.one(plugin()).await.0, ItemState::Skipped);
        w.core.rule_remove(id).unwrap();
        // The switch.
        w.settings(|s| s.update_wait_fixes = true);
        assert_eq!(is(&plugin(), "10.3.0"), Some(true));
        assert_eq!(w.one(plugin()).await.0, ItemState::Skipped);
        w.nothing_sent();
        w.settings(|s| s.update_wait_fixes = false);
        assert_eq!(w.one(plugin()).await.0, ItemState::Done);
    }

    /// WordPress' list names no version that fixes it: the offered one has fewer of them.
    #[tokio::test]
    async fn a_wordpress_that_closes_known_holes_does_not_wait() {
        let w = World::new(1).await;
        w.set("2026-12-20T09:00[Europe/Berlin]");
        w.core.refresh_inventory(w.id()).await.unwrap();
        w.settings(|s| s.update_wait = 7);
        w.scan(
            "2026-12-20T03:00[Europe/Berlin]",
            &[("wordpress", "", "")],
            0,
        );
        let core = Action::UpdateCore;
        // Nobody has answered about 7.2 yet.
        let held = w.held_now(&core, "7.2").unwrap();
        assert!(!held.note.is_empty());
        let answer = |body: &str| {
            w.core
                .db(|c| {
                    c.execute(
                        "INSERT INTO lookups (key, fetched_at, body) VALUES ('core/7.2', unixepoch(), ?1)
                         ON CONFLICT DO UPDATE SET body = ?1",
                        [body],
                    )
                })
                .unwrap();
        };
        let hole = |n: usize| {
            let one = |i| json!({ "name": format!("Hole {i}"), "source": [{ "id": format!("CVE-{i}"), "name": format!("CVE-{i}") }] });
            json!({ "vulnerability": (0..n).map(one).collect::<Vec<_>>() }).to_string()
        };
        answer(&hole(3));
        assert!(
            w.held_now(&core, "7.2").unwrap().note.is_empty(),
            "7.2 has as many: it waits"
        );
        answer(&hole(1));
        assert_eq!(w.held_now(&core, "7.2"), None);
        assert_eq!(w.one(core).await.0, ItemState::Done);
    }

    // ---- the queue

    /// Sites with the same window as in Settings: every night from 02:00 to 05:00.
    async fn nightly(count: usize) -> World {
        let w = World::new(count).await;
        w.settings(|s| s.update_window = window(&[1, 2, 3, 4, 5, 6, 7], "02:00", "05:00"));
        w.set("2026-12-29T14:00[Europe/Berlin]");
        w
    }

    #[tokio::test]
    async fn a_job_outside_the_window_waits_for_it_and_runs_once() {
        let w = nightly(2).await;
        let (a, b) = (w.sites[0].1, w.sites[1].1);
        let job = w
            .start(&[
                (a, plugin()),
                (a, Action::DeactivatePlugin { plugin: WOO.into() }),
                (b, theme()),
            ])
            .await;
        let opens = at("2026-12-30T02:00[Europe/Berlin]")
            .timestamp()
            .as_second();
        assert!(
            job.items.iter().all(|i| i.queued_for == Some(opens)),
            "a site's changes stay in order"
        );
        assert!(job.finished_at.is_none() && !job.run_now);
        w.set("2026-12-30T01:59:30[Europe/Berlin]");
        assert_eq!(states(&w.tick(job.id).await), [ItemState::Waiting; 3]);
        w.nothing_sent();
        // It holds no work while it waits: the app can close and update itself.
        assert!(w.core.try_finish().is_some());
        w.set("2026-12-30T02:00[Europe/Berlin]");
        // The window, the background and the CLI share this core: whoever asks, however often.
        for _ in 0..20 {
            let core = w.core.clone();
            tokio::spawn(async move { core.run_queue() });
        }
        let job = w.wait(job.id).await;
        assert_eq!(states(&job), [ItemState::Done; 3]);
        // The clock goes back into the same window: nothing runs again.
        w.set("2026-12-30T01:00[Europe/Berlin]");
        w.tick(job.id).await;
        w.set("2026-12-30T02:30[Europe/Berlin]");
        w.tick(job.id).await;
        assert_eq!(w.called("update-plugin").len(), 1);
        assert_eq!(w.called("deactivate-plugin").len(), 1);
        assert_eq!(
            w.sites[1]
                .0
                .state()
                .calls
                .iter()
                .filter(|c| c.0 == "update-theme")
                .count(),
            1
        );
        assert!(w.alerts().is_empty(), "{:?}", w.alerts());
    }

    /// The day after a restore: undoing it would leave a newer plugin beside an older database.
    #[tokio::test]
    async fn an_update_that_starts_by_itself_waits_until_a_restore_is_kept_or_undone() {
        let w = nightly(1).await;
        let site = w.sites[0].1;
        let job = w.start(&[(site, plugin())]).await;
        let restore = |sql: &str| w.core.db(|c| c.execute(sql, [site])).unwrap();
        restore(
            "INSERT INTO restores (backup_at, site_id, what, work, step, state, started_at)
             VALUES (0, ?1, 'everything', 'x', 'check', 'ready', 0)",
        );
        w.set("2026-12-30T02:00[Europe/Berlin]");
        let j = w.tick(job.id).await;
        assert_eq!(states(&j), [ItemState::Waiting]);
        assert_eq!(j.items[0].message, crate::backup::restore::IN_THE_WAY);
        assert!(w.called("update-plugin").is_empty());
        restore("UPDATE restores SET state = 'kept', ended_at = 1 WHERE site_id = ?1");
        w.core.run_queue();
        assert_eq!(states(&w.wait(job.id).await), [ItemState::Done]);
        assert_eq!(w.called("update-plugin").len(), 1);
    }

    #[tokio::test]
    async fn everything_that_changes_a_version_waits_and_the_rest_does_not() {
        let w = nightly(1).await;
        let staged = w.core.stage_zip("x.zip", b"PK\x03\x04zip").unwrap();
        let zip = |overwrite| Action::InstallZip {
            file: staged.file.clone(),
            name: "x.zip".into(),
            kind: "plugin".into(),
            activate: false,
            overwrite,
        };
        for action in [
            plugin(),
            theme(),
            Action::UpdateCore,
            Action::UpdateTranslations,
            Action::RollbackPlugin {
                plugin: WOO.into(),
                version: "10.1.0".into(),
            },
            Action::RollbackTheme {
                theme: THEME.into(),
                version: "1.1".into(),
            },
            zip(true),
        ] {
            let job = w.start(&[(w.id(), action.clone())]).await;
            assert!(job.items[0].queued_for.is_some(), "{action:?}");
            w.core.job_cancel(job.id).unwrap();
        }
        w.nothing_sent();
        assert_eq!(w.one(zip(false)).await.0, ItemState::Done);
        assert_eq!(
            w.one(Action::DeactivatePlugin { plugin: WOO.into() })
                .await
                .0,
            ItemState::Done
        );
        // An ignore rule is about versions a site is offered, not about a zip a person picked.
        w.core.rule_add(&ignore(None, "plugin", WOO, None)).unwrap();
        w.set("2026-12-30T03:00[Europe/Berlin]");
        assert_eq!(w.one(zip(true)).await.0, ItemState::Done);
    }

    #[tokio::test]
    async fn each_site_keeps_to_its_own_window() {
        let w = nightly(3).await;
        let ids: Vec<i64> = w.sites.iter().map(|s| s.1).collect();
        w.core
            .set_site_rules(ids[1], None, Some(&window(&[3], "22:00", "23:00")))
            .unwrap();
        w.core
            .set_site_rules(ids[2], None, Some(&Window::default()))
            .unwrap();
        let job = w
            .start(&[(ids[0], plugin()), (ids[1], plugin()), (ids[2], plugin())])
            .await;
        let job = w.settle(job.id).await;
        assert_eq!(
            states(&job),
            [ItemState::Waiting, ItemState::Waiting, ItemState::Done],
            "off is any time"
        );
        w.set("2026-12-30T04:00[Europe/Berlin]");
        let job = w.tick(job.id).await;
        assert_eq!(
            states(&job),
            [ItemState::Done, ItemState::Waiting, ItemState::Done]
        );
        assert!(job.finished_at.is_none());
        w.set("2026-12-30T22:59[Europe/Berlin]");
        let job = w.tick(job.id).await;
        assert_eq!(states(&job), [ItemState::Done; 3]);
        assert!(job.finished_at.is_some());
    }

    #[tokio::test]
    async fn what_is_left_when_the_window_closes_waits_for_the_next() {
        let w = nightly(1).await;
        let job = w.start(&[(w.id(), plugin()), (w.id(), theme())]).await;
        w.set("2026-12-30T04:59[Europe/Berlin]");
        // It closes while the first one is under way: that one finishes.
        let clock = w.clock.clone();
        w.site().state().on_shop = Some(Box::new(move |_| {
            *clock.lock().unwrap() = at("2026-12-30T05:01[Europe/Berlin]");
        }));
        let job = w.tick(job.id).await;
        assert_eq!(states(&job), [ItemState::Done, ItemState::Waiting]);
        let next = at("2026-12-31T02:00[Europe/Berlin]")
            .timestamp()
            .as_second();
        assert_eq!(job.items[1].queued_for, Some(next));
        w.tick(job.id).await;
        assert!(w.alerts().is_empty(), "nothing was missed");
        w.set("2026-12-31T02:10[Europe/Berlin]");
        assert_eq!(states(&w.tick(job.id).await), [ItemState::Done; 2]);
    }

    #[tokio::test]
    async fn sleeping_through_the_window_waits_for_the_next_and_is_said_once() {
        let w = nightly(1).await;
        let job = w.start(&[(w.id(), plugin())]).await;
        // Woken at nine.
        w.set("2026-12-30T09:00[Europe/Berlin]");
        for _ in 0..3 {
            assert_eq!(states(&w.tick(job.id).await), [ItemState::Waiting]);
        }
        let missed = w.alerts();
        assert_eq!(missed.len(), 1);
        assert_eq!(
            (missed[0].0.as_str(), missed[0].1.as_str()),
            ("missed", "Updates missed their window")
        );
        assert!(
            missed[0].2.starts_with("Night: this computer was off"),
            "{}",
            missed[0].2
        );
        // The next one is missed too: still one alert.
        w.set("2026-12-31T09:00[Europe/Berlin]");
        w.tick(job.id).await;
        assert_eq!(w.alerts().len(), 1);
        w.nothing_sent();
        // Woken inside it: it runs then, and the alert is over.
        w.set("2027-01-01T03:20[Europe/Berlin]");
        assert_eq!(states(&w.tick(job.id).await), [ItemState::Done]);
        assert!(w.alerts().is_empty());
    }

    #[tokio::test]
    async fn another_time_zone_or_an_earlier_clock_moves_the_window_not_the_job() {
        let w = nightly(1).await;
        let job = w.start(&[(w.id(), plugin())]).await;
        // 14:00 in Berlin is 18:30 in Kolkata, where 02:00 comes sooner.
        w.set("2026-12-29T18:30[Asia/Kolkata]");
        let j = w.tick(job.id).await;
        let there = at("2026-12-30T02:00[Asia/Kolkata]").timestamp().as_second();
        assert_eq!(j.items[0].queued_for, Some(there));
        // The clock is set back two days, then right again.
        w.set("2026-12-27T14:00[Asia/Kolkata]");
        let j = w.tick(job.id).await;
        assert_eq!(
            j.items[0].queued_for,
            Some(at("2026-12-28T02:00[Asia/Kolkata]").timestamp().as_second())
        );
        assert_eq!(j.items[0].state, ItemState::Waiting);
        assert!(w.alerts().is_empty());
        w.set("2026-12-30T02:00[Asia/Kolkata]");
        assert_eq!(states(&w.tick(job.id).await), [ItemState::Done]);
        assert_eq!(w.called("update-plugin").len(), 1);
    }

    #[tokio::test]
    async fn offline_in_the_window_waits_and_says_so() {
        let w = nightly(1).await;
        let job = w.start(&[(w.id(), plugin())]).await;
        w.set("2026-12-30T02:00[Europe/Berlin]");
        w.online.state().home_status = 0;
        w.site().state().home_status = 0;
        let j = w.tick(job.id).await;
        assert_eq!(j.items[0].state, ItemState::Waiting);
        assert!(
            j.items[0].message.starts_with("This computer is offline."),
            "{}",
            j.items[0].message
        );
        w.site().state().home_status = 200;
        assert_eq!(states(&w.tick(job.id).await), [ItemState::Done]);
    }

    #[tokio::test]
    async fn run_now_changes_the_time_and_nothing_else() {
        let w = nightly(1).await;
        w.core
            .rule_add(&ignore(None, "theme", THEME, None))
            .unwrap();
        let job = w.start(&[(w.id(), plugin()), (w.id(), theme())]).await;
        // Nobody but the window can ask for it: not the socket, not a plan, not a change.
        for method in [
            "job.run_now",
            "job_run_now",
            "rule.add",
            "rule_remove",
            "job.cancel",
        ] {
            let args = json!({ "id": job.id, "run_now": true });
            assert!(
                crate::ipc::call(&w.core.home, method, args).await.is_err(),
                "{method}"
            );
        }
        let ask = json!({ "title": "Now", "run_now": true, "changes": [
            { "site": w.site().url, "run_now": true, "action": { "do": "update_plugin", "plugin": WOO, "run_now": true } }] });
        let plan = crate::ipc::call(&w.core.home, "plan.create", ask)
            .await
            .unwrap();
        assert_eq!(plan["run_now"], false);
        let plan = plan["id"].as_i64().unwrap();
        let confirmed = w.core.confirm_plan(plan).await.unwrap();
        assert!(
            !confirmed.run_now && confirmed.items[0].queued_for.is_some(),
            "confirming queues it"
        );
        w.core.job_cancel(plan).unwrap();
        w.nothing_sent();

        w.core.job_run_now(job.id).unwrap();
        // Pressed in two windows at once.
        assert!(w.core.job_run_now(job.id).is_err());
        let j = w.wait(job.id).await;
        assert_eq!(states(&j), [ItemState::Done, ItemState::Skipped]);
        assert_eq!(j.items[1].message, "Not run: ignored by you.");
        assert_eq!(w.called("update-plugin").len(), 1);
    }

    #[tokio::test]
    async fn a_cancelled_job_never_runs() {
        let w = nightly(1).await;
        let job = w.start(&[(w.id(), plugin())]).await;
        let j = w.core.job_cancel(job.id).unwrap();
        assert_eq!(
            said(&j.items[0]),
            (ItemState::Skipped, "Not run: you cancelled it.")
        );
        assert!(j.finished_at.is_some());
        assert!(w.core.job_cancel(job.id).is_err() && w.core.job_run_now(job.id).is_err());
        w.set("2026-12-30T03:00[Europe/Berlin]");
        w.tick(job.id).await;
        w.nothing_sent();
    }

    #[tokio::test]
    async fn queued_jobs_survive_a_restart_and_running_ones_are_closed() {
        let w = nightly(2).await;
        let (a, b) = (w.sites[0].1, w.sites[1].1);
        let job = w.start(&[(a, plugin()), (a, theme()), (b, plugin())]).await;
        let left = w.left(
            &plugin(),
            "10.2.0",
            "10.3.0",
            crate::safe_update::STEP_BEFORE,
        );
        w.core.close_unfinished_jobs().unwrap();
        let j = w.job(job.id);
        assert_eq!(states(&j), [ItemState::Waiting; 3]);
        assert!(j.finished_at.is_none());
        assert_eq!(states(&w.job(left)), [ItemState::Skipped; 2], "as before");
        // It closed in the middle of the first site: that one isn't gone on with by itself.
        w.core
            .db(|c| {
                c.execute(
                    "UPDATE job_items SET state = 'running', message = ?2 WHERE id = ?1",
                    params![j.items[0].id, "Making the change on the site."],
                )
            })
            .unwrap();
        w.core.close_unfinished_jobs().unwrap();
        assert_eq!(
            states(&w.job(job.id)),
            [ItemState::Failed, ItemState::Skipped, ItemState::Waiting]
        );
        w.set("2026-12-30T02:00[Europe/Berlin]");
        let j = w.tick(job.id).await;
        assert_eq!(j.items[2].state, ItemState::Done);
        assert!(j.finished_at.is_some());
        assert!(w.called("update-plugin").is_empty());
    }

    /// Nobody watches at night: a site it broke and couldn't mend is in Alerts by morning.
    #[tokio::test]
    async fn a_night_update_that_breaks_a_site_is_in_the_alerts() {
        let w = nightly(2).await;
        let (a, b) = (w.sites[0].1, w.sites[1].1);
        for (s, _) in &w.sites {
            s.state().core_breaks_only = true;
            s.state().update_breaks = Some(("/shop/", 500, BOOM));
        }
        let job = w
            .start(&[(a, Action::UpdateCore), (b, Action::UpdateCore)])
            .await;
        w.set("2026-12-30T02:00[Europe/Berlin]");
        let j = w.tick(job.id).await;
        let failed: Vec<_> = j
            .items
            .iter()
            .filter(|i| i.state == ItemState::Failed)
            .collect();
        assert_eq!(failed.len(), 1, "it stops at the first: {:?}", states(&j));
        let alerts = w.alerts();
        assert_eq!(alerts.len(), 1, "{alerts:?}");
        assert_eq!(alerts[0].0, "broke");
        assert_eq!(
            alerts[0].1,
            format!("{} broke in your update window", failed[0].site_name)
        );
        assert!(
            alerts[0].2.contains("/shop/ now answers 500"),
            "{}",
            alerts[0].2
        );
        // A person does something about it.
        w.settings(|s| s.update_window.on = false);
        let off = Action::DeactivatePlugin { plugin: WOO.into() };
        w.run(vec![(failed[0].site_id.unwrap(), off)]).await;
        assert!(w.alerts().is_empty());
        // With a person there, the job itself says it: no alert.
        let w = World::new(1).await;
        w.site().state().update_breaks = Some(("/shop/", 500, BOOM));
        assert_eq!(w.one(Action::UpdateCore).await.0, ItemState::Failed);
        assert!(w.alerts().is_empty());
    }

    // ---- around it

    #[tokio::test]
    async fn agents_read_the_rules_and_the_log_keeps_every_change() {
        let w = World::new(1).await;
        w.settings(|s| {
            s.update_wait = 3;
            s.update_window = window(&[1, 2], "02:00", "05:00");
        });
        w.settings(|s| s.report_name = "Studio".into());
        w.core
            .rule_add(&ignore(Some(w.id()), "plugin", WOO, None))
            .unwrap();
        for (method, args) in [
            ("sites.list", Value::Null),
            ("site.describe", json!({ "site": w.site().url })),
        ] {
            let v = crate::ipc::call(&w.core.home, method, args).await.unwrap();
            let rules = if v.is_array() {
                &v[0]["update_rules"]
            } else {
                &v["update_rules"]
            };
            assert_eq!(rules["wait_days"], 3);
            assert_eq!(rules["window"]["from"], "02:00");
            assert_eq!(rules["ignored"][0]["package"], WOO);
        }
        let log = w.core.activity_log(None).unwrap();
        let rules: Vec<_> = log
            .iter()
            .filter(|e| e.what == "Changed the update rules")
            .collect();
        assert_eq!(rules.len(), 1, "saving a report's name isn't one");
        assert_eq!(
            rules[0].detail,
            "Updates wait 3 days. They run between 02:00 and 05:00 on Mon, Tue."
        );
        assert!(
            log.iter()
                .any(|e| e.what == "Ignored updates of WooCommerce" && e.site_id == Some(w.id()))
        );
    }

    #[tokio::test]
    async fn rules_move_with_an_export_by_the_sites_address() {
        let w = World::new(1).await;
        w.core
            .rule_add(&ignore(Some(w.id()), "plugin", WOO, None))
            .unwrap();
        w.core
            .rule_add(&ignore(None, "core", WORDPRESS, Some("7.2")))
            .unwrap();
        w.core
            .set_site_rules(w.id(), Some(5), Some(&window(&[6], "01:00", "02:00")))
            .unwrap();
        let file = w.core.export(false).unwrap();
        for r in w.core.rules_list().unwrap().rules {
            w.core.rule_remove(r.id).unwrap();
        }
        w.core.set_site_rules(w.id(), None, None).unwrap();
        assert_eq!(w.core.import(&file).unwrap().update_rules, 3);
        assert_eq!(
            w.core.import(&file).unwrap().update_rules,
            1,
            "the same rules aren't added twice"
        );
        let rules = w.core.rules_list().unwrap().rules;
        assert_eq!(rules.len(), 2);
        assert!(
            rules
                .iter()
                .any(|r| r.site_id == Some(w.id()) && r.package == WOO)
        );
        let s = w.core.site(w.id()).unwrap();
        assert_eq!(
            (s.update_wait, s.update_window.unwrap().days),
            (Some(5), vec![6])
        );
        // A file that would ignore every WordPress, or wait for a year, isn't read at all.
        let bad = file.replace("\"version\": \"7.2\"", "\"version\": null");
        assert!(w.core.import(&bad).is_err());
        assert!(
            w.core
                .import(&file.replace("\"update_wait\": 5", "\"update_wait\": 365"))
                .is_err()
        );
    }

    /// A job from the version before, still waiting when the app was updated.
    #[test]
    fn version_16_keeps_its_jobs_and_has_no_rules() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("monks.db");
        crate::store::old_version(&path, 16, |c| {
            c.execute_batch(
                "INSERT INTO sites (id, url, name, mode, api_url) VALUES (1, 'https://a.test', 'A', 'basic', 'x');
                 INSERT INTO settings (key, value) VALUES ('app', '{\"report_name\":\"Studio\"}');
                 INSERT INTO jobs (id, title, proposed_by) VALUES (1, 'Plan', 'agent');
                 INSERT INTO jobs (id, title, confirmed_at) VALUES (2, 'Mine', 5);
                 INSERT INTO job_items (job_id, site_id, site_name, action, label) VALUES
                     (1, 1, 'A', '{\"do\":\"update_core\"}', 'Update WordPress'), (2, 1, 'A', '{\"do\":\"update_core\"}', 'Update WordPress');",
            )
            .unwrap();
        });
        let store = crate::store::Store::open(&path).unwrap();
        let c = store.conn();
        assert_eq!(
            store.schema_version().unwrap(),
            crate::store::SCHEMA_VERSION
        );
        let queued: i64 = c
            .query_row("SELECT count(*) FROM job_items WHERE state = 'waiting' AND queued_for IS NULL AND NOT broke", [], |r| r.get(0))
            .unwrap();
        assert_eq!(queued, 2);
        let r = Rules::load(c, at("2026-12-29T14:00[Europe/Berlin]")).unwrap();
        assert_eq!(
            (r.wait, r.window.on, r.rules.len(), r.opens(1)),
            (0, false, 0, None)
        );
        assert_eq!(r.held(1, "plugin", WOO, Some("1"), Some("2")), None);
        for bad in [
            "INSERT INTO update_rules (kind, package, rule, name) VALUES ('core', 'wordpress', 'ignore', 'W')",
            "INSERT INTO update_rules (kind, package, rule, name) VALUES ('plugin', 'x', 'no_wait', 'X')",
        ] {
            assert!(c.execute(bad, []).is_err());
        }
    }
}
