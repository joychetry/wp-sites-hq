// SPDX-License-Identifier: GPL-3.0-or-later
//! Client reports: reads what is known about a client's sites for one month, keeps
//! what was chosen for them and every report made. The words and the pages are
//! `monks_report`'s.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use monks_report::facts::{
    Branding, Checked, Choices, Facts, Fate, Kind, Month, Offer, Outage, Post, Posts, Problem,
    Query, Read, Sales, Search, Security, Stamp, Store, Update,
};
use monks_report::{doc::Logo, words};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::Core;
use crate::business::{AppSettings, Client};
use crate::connect::{SiteError, plain};
use crate::content;
use crate::fleet::{Action, Inventory, has_tool};
use crate::history;
use crate::monitor::UPTIME_EVERY;
use crate::paths;
use crate::sites::{Mode, Site};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReportAsk {
    /// The client's sites, unless `site_ids` names some.
    pub client_id: Option<i64>,
    pub site_ids: Vec<i64>,
    /// "2026-10".
    pub month: String,
    /// The computer's time zone as the window knows it ("Europe/London").
    pub zone: String,
}

/// A report being made: everything read once, and what was chosen the last time.
#[derive(Debug, Clone)]
pub struct Opened {
    pub ask: ReportAsk,
    pub client: Option<Client>,
    pub facts: Facts,
    pub choices: Choices,
    pub branding: Branding,
    /// The branding is this client's own.
    pub own: bool,
    /// What the last report of the same month says differently: (figure, then, now).
    pub changed: Vec<(String, String, String)>,
}

/// A report made before.
#[derive(Debug, Clone, Serialize)]
pub struct Past {
    pub id: i64,
    pub client_id: Option<i64>,
    pub client: String,
    pub month: String,
    pub sites: usize,
    pub made_at: i64,
    pub pdf: String,
    pub html: String,
    /// The PDF is still where it was saved.
    pub here: bool,
    /// Sent to the client from here, and to whom.
    pub sent_at: Option<i64>,
    pub sent_to: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Saved {
    pub id: i64,
    pub pdf: String,
    pub html: String,
}

/// A report saved, with the PDF as it was written and pictures of its pages.
pub(crate) struct Made {
    pub saved: Saved,
    pub bytes: Vec<u8>,
    pub pages: Vec<String>,
    /// The summary, for a screen reader: the pages are pictures.
    pub summary: Vec<String>,
}

/// What is kept for a client's next report (`clients.report`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// The note of each month ("2026-10"): another month starts without one.
    notes: BTreeMap<String, String>,
    choices: Choices,
    /// The month the suggestions in `choices` were written for.
    next_for: String,
    /// Their own branding, where it differs from everyone's.
    own: Option<Branding>,
}

/// The settings key of everyone's logo.
const LOGO: &str = "report_logo";
/// The most a note, or the reason for a suggestion, can hold.
const LONGEST: usize = 5000;

fn stamp(c: &Connection, at: i64) -> rusqlite::Result<Stamp> {
    c.prepare_cached(
        "WITH t AS (SELECT datetime(?1, 'unixepoch', 'localtime') AS t)
         SELECT CAST(substr(t, 1, 4) AS INTEGER), CAST(substr(t, 6, 2) AS INTEGER), CAST(substr(t, 9, 2) AS INTEGER),
                CAST(substr(t, 12, 2) AS INTEGER), CAST(substr(t, 15, 2) AS INTEGER) FROM t",
    )?
    .query_row([at], |r| {
        Ok(Stamp {
            y: r.get(0)?,
            m: r.get(1)?,
            d: r.get(2)?,
            h: r.get(3)?,
            min: r.get(4)?,
            at,
        })
    })
}

/// What this computer calls its time zone ("Europe/London"), where the clock SQLite
/// cuts days by comes from: TZ, or else the system's own setting.
// shortcut: none on Windows, which has names of its own; the window gives the zone there.
pub fn system_zone() -> Option<String> {
    if let Some(tz) = std::env::var_os("TZ") {
        return zone_in(tz.to_str()?);
    }
    let link = std::fs::read_link("/etc/localtime").ok();
    link.and_then(|l| zone_in(l.to_str()?)).or_else(|| {
        // Where /etc/localtime is a copy of the zone's file.
        zone_in(std::fs::read_to_string("/etc/timezone").ok()?.trim())
    })
}

/// "Asia/Kolkata" from that, ":Asia/Kolkata" or "../usr/share/zoneinfo/Asia/Kolkata".
/// "IST-5:30" and "Etc/GMT-5" name no place, and the last one means UTC+5.
pub(crate) fn zone_in(s: &str) -> Option<String> {
    let s = s.strip_prefix(':').unwrap_or(s);
    let s = s.rsplit_once("zoneinfo/").map_or(s, |x| x.1);
    let fits = |c: char| c.is_ascii_alphanumeric() || "/_+-".contains(c);
    let ok = s.contains('/') && !s.starts_with(['/', '.']) && !s.starts_with("Etc/");
    (ok && s.chars().all(fits)).then(|| s.into())
}

/// "UTC+5:30", when nothing names the zone.
fn offset(c: &Connection, at: i64) -> rusqlite::Result<String> {
    let secs: i64 = c.query_row(
        "SELECT unixepoch(datetime(?1, 'unixepoch', 'localtime')) - ?1",
        [at],
        |r| r.get(0),
    )?;
    let (h, m) = (secs.abs() / 3600, secs.abs() % 3600 / 60);
    let sign = if secs < 0 { '-' } else { '+' };
    Ok(match (h, m) {
        (0, 0) => "UTC".into(),
        (h, 0) => format!("UTC{sign}{h}"),
        (h, m) => format!("UTC{sign}{h}:{m:02}"),
    })
}

fn days(c: &Connection, site: i64, month: Month) -> rusqlite::Result<Vec<Checked>> {
    Ok(history::days(c, site, &month.to_string())?
        .iter()
        .map(|d| Checked {
            day: d.day[8..].parse().unwrap_or(1),
            checks: d.checks,
            up: d.up,
            ms: d.ms,
        })
        .collect())
}

fn outages(
    c: &Connection,
    site: i64,
    (start, end): (i64, i64),
    now: i64,
) -> rusqlite::Result<Vec<Outage>> {
    history::downs(c, site, start, end)?
        .into_iter()
        .map(|d| {
            // Nobody has looked for a while: it isn't known to be down now.
            let lost = d.ended.is_none() && now - d.last_down > history::GAP;
            let to = if lost { Some(d.last_down) } else { d.ended };
            Ok(Outage {
                from: stamp(c, d.started)?,
                to: to.map(|t| stamp(c, t)).transpose()?,
                cut: d.cut || lost,
                why: d.reason,
            })
        })
        .collect()
}

/// The updates and roll backs of a site between two moments, as the app recorded them.
fn updates(
    c: &Connection,
    site: i64,
    (start, end): (i64, i64),
    inv: &Inventory,
) -> rusqlite::Result<Vec<Update>> {
    type Row = (
        String,
        String,
        Option<String>,
        Option<String>,
        String,
        i64,
        bool,
    );
    let rows: Vec<Row> = c
        .prepare_cached(
            "SELECT i.action, i.label, i.from_version, i.to_version, i.state, i.done_at, j.proposed_by = 'agent'
             FROM job_items i JOIN jobs j ON j.id = i.job_id
             WHERE i.site_id = ?1 AND i.done_at >= ?2 AND i.done_at < ?3
               AND i.state IN ('done', 'failed', 'rolled_back') ORDER BY i.done_at, i.id",
        )?
        .query_map(params![site, start, end], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
            ))
        })?
        .collect::<Result<_, _>>()?;
    let mut out = vec![];
    for (action, label, from, to, state, at, by_ai) in rows {
        // An action of another version of the app isn't an update this one knows.
        let Ok(action) = serde_json::from_str::<Action>(&action) else {
            continue;
        };
        let (kind, id, back, all) = match &action {
            Action::UpdateCore => (Kind::WordPress, "", false, &[][..]),
            Action::UpdatePlugin { plugin } => (Kind::Plugin, &**plugin, false, &inv.plugins[..]),
            Action::RollbackPlugin { plugin, .. } => {
                (Kind::Plugin, &**plugin, true, &inv.plugins[..])
            }
            Action::UpdateTheme { theme } => (Kind::Theme, &**theme, false, &inv.themes[..]),
            Action::RollbackTheme { theme, .. } => (Kind::Theme, &**theme, true, &inv.themes[..]),
            _ => continue,
        };
        let has = all.iter().find(|i| i.id == id);
        let name = match (kind, has) {
            (Kind::WordPress, _) => "WordPress".to_string(),
            (_, Some(i)) => i.name.clone(),
            // Removed since: the label still has its name.
            (Kind::Theme, _) => label
                .trim_start_matches("Update the ")
                .trim_start_matches("Roll back the ")
                .trim_end_matches(" theme")
                .into(),
            _ => label
                .trim_start_matches("Update ")
                .trim_start_matches("Roll back ")
                .into(),
        };
        let runs = match kind {
            Kind::WordPress => inv.wordpress.as_deref(),
            _ => has.map(|i| i.version.as_str()),
        };
        let landed = runs.zip(to.as_deref()).is_some_and(|(has, to)| {
            crate::security::version_cmp(has, to) != std::cmp::Ordering::Less
        });
        let fate = match state.as_str() {
            "done" if back => Fate::Restored,
            "done" if from.is_some() && from == to => continue, // It changed nothing.
            "done" => Fate::Done,
            _ if back => continue, // A roll back that failed changed nothing either.
            "rolled_back" => Fate::PutBack,
            _ if landed => Fate::Unsure,
            _ => Fate::Failed,
        };
        out.push(Update {
            kind,
            id: id.into(),
            name,
            from,
            to,
            on: stamp(c, at)?,
            fate,
            by_ai,
        });
    }
    Ok(out)
}

fn security(
    c: &Connection,
    site: i64,
    (start, end): (i64, i64),
    inv: &Inventory,
) -> rusqlite::Result<Security> {
    let s = history::scans(c, site, start, end)?;
    let at = |t: Option<i64>| t.map(|t| stamp(c, t)).transpose();
    Ok(Security {
        scans: s.count,
        first: at(s.first_at)?,
        last: at(s.last_at)?,
        partial: s.partial,
        without_wordpress: s.without_wordpress,
        changed: s.changed.unwrap_or_default(),
        problems: history::found(c, site, start, end)?
            .into_iter()
            .map(|f| {
                let offer = if f.kind == "wordpress" && f.gone_at.is_none() {
                    let update = inv.wordpress_update.clone();
                    history::offer(c, update, inv.wordpress_update_known)?
                } else {
                    None
                };
                Ok(Problem {
                    wordpress: f.kind == "wordpress",
                    offer: offer.map(|o| Offer {
                        version: o.version,
                        left: o.left,
                    }),
                    item: f.item,
                    name: f.name,
                    title: f.title,
                    severity: f.severity,
                    installed: f.installed,
                    fixed_in: f.fixed_in,
                    found: stamp(c, f.found_at)?,
                    is_new: f.is_new,
                    gone: at(f.gone_at)?,
                    gone_to: f.gone_to,
                })
            })
            .collect::<rusqlite::Result<_>>()?,
    })
}

fn logo(c: &Connection, sql: &str, id: i64) -> rusqlite::Result<Option<String>> {
    Ok(c.query_row(sql, [id], |r| r.get(0)).optional()?.flatten())
}

impl Core {
    fn report_client(&self, id: i64) -> Result<Client, SiteError> {
        self.clients()?
            .into_iter()
            .find(|c| c.id == id)
            .ok_or_else(|| plain("That client is gone."))
    }

    fn kept(&self, client: i64) -> Result<Kept, SiteError> {
        let json: Option<String> = self.db(|c| {
            c.query_row("SELECT report FROM clients WHERE id = ?1", [client], |r| {
                r.get(0)
            })
            .optional()
        })?;
        Ok(json
            .and_then(|j| serde_json::from_str(&j).ok())
            .unwrap_or_default())
    }

    fn keep(&self, client: i64, k: &Kept) -> Result<(), SiteError> {
        let json = serde_json::to_string(k).expect("plain struct");
        self.db(|c| {
            c.execute(
                "UPDATE clients SET report = ?2 WHERE id = ?1",
                params![client, json],
            )
        })?;
        Ok(())
    }

    /// The branding a client's report gets, and whether it is their own.
    pub fn report_branding(&self, client: Option<i64>) -> Result<(Branding, bool), SiteError> {
        let own = client
            .map(|c| self.kept(c))
            .transpose()?
            .and_then(|k| k.own);
        let is_own = own.is_some();
        let mut b = match own {
            Some(b) => b,
            None => {
                let s = self.app_settings()?;
                Branding {
                    name: s.report_name,
                    contact: s.report_footer,
                    accent: s.report_accent,
                    white_label: s.white_label,
                    logo: None,
                }
            }
        };
        let json = self.db(|c| match client.filter(|_| is_own) {
            Some(id) => logo(c, "SELECT report_logo FROM clients WHERE id = ?1", id),
            None => c
                .query_row("SELECT value FROM settings WHERE key = ?1", [LOGO], |r| {
                    r.get(0)
                })
                .optional(),
        })?;
        b.logo = json.and_then(|j| serde_json::from_str::<Logo>(&j).ok());
        Ok((b, is_own))
    }

    /// Give a client their own branding, starting from everyone's, or take it away.
    pub fn report_own_branding(&self, client: i64, own: bool) -> Result<Branding, SiteError> {
        self.report_client(client)?;
        let mut k = self.kept(client)?;
        if own != k.own.is_some() {
            let (mut b, _) = self.report_branding(None)?;
            let logo = b.logo.take().filter(|_| own);
            k.own = own.then_some(b);
            self.keep(client, &k)?;
            self.set_logo(Some(client), logo.as_ref())?;
        }
        Ok(self.report_branding(Some(client))?.0)
    }

    fn set_logo(&self, client: Option<i64>, logo: Option<&Logo>) -> Result<(), SiteError> {
        let json = logo.map(|l| serde_json::to_string(l).expect("plain struct"));
        self.db(|c| match (client, json) {
            (Some(id), j) => c.execute(
                "UPDATE clients SET report_logo = ?2 WHERE id = ?1",
                params![id, j],
            ),
            (None, Some(j)) => c.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                [LOGO, &j],
            ),
            (None, None) => c.execute("DELETE FROM settings WHERE key = ?1", [LOGO]),
        })?;
        Ok(())
    }

    /// Check, clean and keep a logo, or forget the one there is. It goes with whichever
    /// branding the client's report uses.
    pub fn report_logo(
        &self,
        client: Option<i64>,
        file: Option<&[u8]>,
    ) -> Result<Option<Logo>, SiteError> {
        let new = file
            .map(monks_report::logo::clean)
            .transpose()
            .map_err(plain)?;
        let own = client.filter(|_| self.report_branding(client).is_ok_and(|b| b.1));
        self.set_logo(own, new.as_ref())?;
        Ok(new)
    }

    /// Keep what was chosen, for this client's next report, and the branding for whoever
    /// uses it. The logo is kept by `report_logo`.
    pub fn report_keep(
        &self,
        ask: &ReportAsk,
        choices: &Choices,
        branding: &Branding,
    ) -> Result<(), SiteError> {
        let short = |s: &str, n: usize| s.trim().chars().take(n).collect::<String>();
        let mut kept = ask.client_id.map(|c| self.kept(c)).transpose()?;
        let is_own = kept.as_ref().is_some_and(|k| k.own.is_some());
        // Checks the colour and cuts what is too long, for both kinds of branding.
        let s = self.app_settings()?;
        let b = AppSettings {
            report_name: branding.name.clone(),
            report_footer: branding.contact.clone(),
            report_accent: branding.accent.clone(),
            white_label: branding.white_label,
            ..s.clone()
        };
        let b = if is_own {
            b.checked()?
        } else if b != s {
            self.save_app_settings(&b)?
        } else {
            b
        };
        if let (Some(id), Some(k)) = (ask.client_id, &mut kept) {
            let mut c = choices.clone();
            let note: String = std::mem::take(&mut c.note).chars().take(LONGEST).collect();
            k.notes.remove(&ask.month);
            if !note.trim().is_empty() {
                k.notes.insert(ask.month.clone(), note);
            }
            // As long as the figures it is about.
            while k.notes.len() > 25 {
                k.notes.pop_first();
            }
            c.next.truncate(5);
            for n in &mut c.next {
                n.title = short(&n.title, 300);
                n.why = short(&n.why, LONGEST);
            }
            // Last month's words, kept as they were, are still last month's.
            if k.choices.next != c.next {
                k.next_for = ask.month.clone();
            }
            k.choices = c;
            if is_own {
                k.own = Some(Branding {
                    name: b.report_name,
                    contact: b.report_footer,
                    accent: b.report_accent,
                    white_label: b.white_label,
                    logo: None,
                });
            }
            self.keep(id, k)?;
        }
        Ok(())
    }

    /// Read everything a report needs. `tell` hears which site is being asked for what;
    /// an empty word: that site is read.
    /// `again` is a past report to make once more, with the words it had.
    pub async fn report_open(
        self: &Arc<Self>,
        ask: &ReportAsk,
        again: Option<i64>,
        tell: impl Fn(i64, &'static str) + Send + Sync + 'static,
    ) -> Result<Opened, SiteError> {
        let (mut ask, mut old) = (ask.clone(), None);
        if let Some(id) = again {
            let (json, choices): (String, String) = self
                .db(|c| {
                    c.query_row(
                        "SELECT ask ->> 'ask', ask ->> 'choices' FROM reports WHERE id = ?1",
                        [id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()
                })?
                .ok_or_else(|| plain("That report isn't in the list any more."))?;
            let zone = ask.zone;
            ask = serde_json::from_str(&json)
                .map_err(|_| plain("That report was made by another version. Make a new one."))?;
            ask.zone = zone;
            old = serde_json::from_str::<Choices>(&choices).ok();
        }
        let month = Month::parse(&ask.month).ok_or_else(|| plain("Pick a month."))?;
        let all = self.sites()?;
        let client = ask.client_id.map(|c| self.report_client(c)).transpose()?;
        let sites: Vec<Site> = all
            .into_iter()
            .filter(|s| {
                if ask.site_ids.is_empty() {
                    ask.client_id.is_some() && s.client_id == ask.client_id
                } else {
                    ask.site_ids.contains(&s.id)
                }
            })
            .collect();
        if sites.is_empty() {
            return Err(plain(
                "No sites to report on. Give the client a site on Clients, or pick sites.",
            ));
        }
        let now = self.clock.now().timestamp().as_second();
        let (span, made, zone) = self.db(|c| {
            Ok((
                history::month_span(c, &ask.month)?,
                stamp(c, now)?,
                offset(c, now)?,
            ))
        })?;
        if span.0 > now {
            return Err(plain("That month hasn't started yet."));
        }
        let tell = Arc::new(tell);
        let mut set = tokio::task::JoinSet::new();
        for (i, site) in sites.into_iter().enumerate() {
            let (core, tell) = (self.clone(), tell.clone());
            set.spawn(async move {
                let _work = core.working().await;
                let id = site.id;
                let r = core.site_facts(&site, month, now, |w| tell(id, w)).await;
                tell(id, "");
                (i, r)
            });
        }
        let mut read = vec![];
        while let Some(r) = set.join_next().await {
            let (i, r) = r.map_err(|e| plain(e.to_string()))?;
            read.push((i, r?));
        }
        read.sort_by_key(|r| r.0);
        let facts = Facts {
            client: client.as_ref().map(|c| c.name.clone()).unwrap_or_default(),
            month,
            made,
            start: span.0,
            end: span.1,
            zone: Some(ask.zone.clone())
                .filter(|z| !z.is_empty())
                .or_else(system_zone)
                .unwrap_or(zone),
            every: UPTIME_EVERY.as_secs() as i64 / 60,
            sites: read.into_iter().map(|r| r.1).collect(),
        };
        let choices = match old {
            Some(c) => c,
            None => {
                let mut k = ask
                    .client_id
                    .map(|c| self.kept(c))
                    .transpose()?
                    .unwrap_or_default();
                k.choices.note = k.notes.remove(&ask.month).unwrap_or_default();
                k.choices
            }
        };
        let (branding, own) = self.report_branding(ask.client_id)?;
        let last: Option<String> = self.db(|c| {
            c.query_row(
                "SELECT figures FROM reports WHERE month = ?1
                 AND ask -> 'ask' -> 'client_id' IS json(?2) AND ask -> 'ask' -> 'site_ids' = json(?3)
                 ORDER BY id DESC LIMIT 1",
                params![
                    ask.month,
                    serde_json::json!(ask.client_id).to_string(),
                    serde_json::json!(ask.site_ids).to_string()
                ],
                |r| r.get(0),
            )
            .optional()
        })?;
        let changed = last
            .and_then(|l| serde_json::from_str::<Vec<(String, String)>>(&l).ok())
            .map(|l| words::changed(&l, &words::figures(&facts)))
            .unwrap_or_default();
        Ok(Opened {
            ask,
            client,
            facts,
            choices,
            branding,
            own,
            changed,
        })
    }

    /// One site's month. What the site or Google can't give is said to have failed.
    async fn site_facts(
        &self,
        site: &Site,
        month: Month,
        now: i64,
        tell: impl Fn(&'static str),
    ) -> Result<monks_report::facts::Site, SiteError> {
        let inv = self.inventory_of(site.id)?.unwrap_or_default();
        let phone = self
            .monitors()?
            .into_iter()
            .find(|m| m.site_id == site.id)
            .and_then(|m| m.pagespeed);
        let mut out = self.db(|c| {
            let span = history::month_span(c, &month.to_string())?;
            let before = history::month_span(c, &month.before().to_string())?;
            let added: i64 =
                c.query_row("SELECT added_at FROM sites WHERE id = ?1", [site.id], |r| {
                    r.get(0)
                })?;
            Ok(monks_report::facts::Site {
                name: site.name.clone(),
                url: site.url.clone(),
                wordpress: site.wp_version.clone(),
                php: site.php_version.clone(),
                added: stamp(c, added)?,
                days: days(c, site.id, month)?,
                days_before: days(c, site.id, month.before())?,
                outages: outages(c, site.id, span, now)?,
                updates: updates(c, site.id, span, &inv)?,
                updates_before: words::in_place(&updates(c, site.id, before, &inv)?) as i64,
                security: security(c, site.id, span, &inv)?,
                security_before: security(c, site.id, before, &inv)?,
                phone: match &phone {
                    Some(p) if (span.0..span.1).contains(&p.at) => Some((p.score, stamp(c, p.at)?)),
                    _ => None,
                },
                ..Default::default()
            })
        })?;
        let first = format!("{month}-01");
        let today = self.db(|c| stamp(c, now))?;
        let last = if month.has(&today) {
            today.d
        } else {
            month.days()
        };
        let last = format!("{month}-{last:02}");
        let prev = month.before();
        let then = (format!("{prev}-01"), format!("{prev}-{:02}", prev.days()));

        tell("posts");
        out.posts = match self.posts_between(site.id, &first, &last).await {
            Ok(p) => Read::Got(p),
            Err(e) => Read::Failed(e.to_string()),
        };
        if site.mode == Mode::ClassicMonks && has_tool(site, "get-store-overview") {
            tell("shop sales");
            let sales = |o: crate::shop::Overview| Sales {
                currency: o.currency,
                revenue: o.revenue,
                orders: o.orders,
            };
            out.store = match self
                .store_overview_inner(site.id, 30, Some((&first, &last)))
                .await
            {
                Ok(o) => Read::Got(Store {
                    out_of_stock: o.out_of_stock,
                    before: self
                        .store_overview_inner(site.id, 30, Some((&then.0, &then.1)))
                        .await
                        .ok()
                        .map(sales),
                    now: sales(o),
                }),
                Err(e) => Read::Failed(e.to_string()),
            };
        }
        let settings = self.app_settings()?;
        if settings.search_console {
            tell("Google search");
            let n = |v: f64| v.round() as i64;
            out.search = match self.search_stats(site.id, &first, &last).await {
                Ok(s) => Read::Got(Search {
                    clicks: n(s.clicks),
                    shown: n(s.impressions),
                    before: self
                        .search_stats(site.id, &then.0, &then.1)
                        .await
                        .ok()
                        .map(|s| n(s.clicks)),
                    top: s
                        .top_queries
                        .into_iter()
                        .map(|q| Query {
                            clicks: n(q.clicks),
                            position: q.position,
                            words: q.query,
                        })
                        .collect(),
                }),
                // The site isn't in Search Console: nothing failed.
                Err(e) if e.to_string().starts_with(crate::seo::NO_PROPERTY) => Read::Off,
                Err(e) => Read::Failed(e.to_string()),
            };
        }
        if settings.agentedseo && out.search.got().is_none() {
            // It counts back from today, so the report says which 30 days.
            out.seo_clicks = self
                .agentedseo_inner(site.id, 30)
                .await
                .ok()
                .flatten()
                .and_then(|s| s.clicks)
                .map(|c| c.round() as i64);
        }
        Ok(out)
    }

    /// What went live between two days, by the site's own dates, oldest first. Lists
    /// come newest first, so page back until a page reaches past the first day.
    // shortcut: reads at most 10 pages (about 200 posts) back; pass the month to the site when lists take dates.
    async fn posts_between(&self, site: i64, from: &str, to: &str) -> Result<Posts, SiteError> {
        let mut out = Posts::default();
        for page in 1..=10 {
            let q = content::Query {
                post_type: "post".into(),
                status: Some("publish".into()),
                search: None,
                page: Some(page),
            };
            let got = self.posts_inner(site, &q).await?;
            for p in &got.posts {
                // The "Hello world!" WordPress starts with is nobody's work.
                if p.id == 1 && p.slug == "hello-world" {
                    continue;
                }
                let Some(d) = p.date.get(..10).filter(|d| *d >= from && *d <= to) else {
                    continue;
                };
                let n = |r: std::ops::Range<usize>| d.get(r).and_then(|x| x.parse().ok());
                let (Some(y), Some(m), Some(day)) = (n(0..4), n(5..7), n(8..10)) else {
                    continue;
                };
                out.list.push(Post {
                    y: y as i32,
                    m,
                    d: day,
                    title: p.title.clone(),
                });
            }
            let reached = got
                .posts
                .last()
                .and_then(|p| p.date.get(..10))
                .is_none_or(|d| d < from);
            out.more = !reached && page < got.pages;
            if !out.more {
                break;
            }
        }
        if out.more && out.list.is_empty() {
            // Not "nothing was published": the month was never reached.
            return Err(plain(
                "Too many newer posts to read back to that month.".to_string(),
            ));
        }
        out.list.reverse();
        Ok(out)
    }

    /// The suggestions are a person's words for this month, not left from another.
    pub(crate) fn report_next_is_for(&self, client: i64, month: &str) -> Result<bool, SiteError> {
        Ok(self.kept(client)?.next_for == month)
    }

    /// Save an opened report as a PDF and a web page in `dir`, and remember it.
    pub fn report_save(
        &self,
        o: &Opened,
        choices: &Choices,
        branding: &Branding,
        dir: &Path,
    ) -> Result<Saved, SiteError> {
        Ok(self.report_make(o, choices, branding, dir)?.saved)
    }

    pub(crate) fn report_make(
        &self,
        o: &Opened,
        choices: &Choices,
        branding: &Branding,
        dir: &Path,
    ) -> Result<Made, SiteError> {
        let doc = words::write(&o.facts, choices, branding);
        let failed = |e: String| plain(format!("The report couldn't be laid out: {e}"));
        let laid = monks_report::lay_out(&doc).map_err(failed)?;
        let bytes = laid.pdf().map_err(failed)?;
        let stem = stem(&doc.client, o.facts.month);
        let put = |ext: &str, bytes: &[u8]| paths::save_new(dir, &format!("{stem}.{ext}"), bytes);
        let place = |e: std::io::Error| {
            let name = dir.file_name().unwrap_or_default().to_string_lossy();
            plain(match e.kind() {
                std::io::ErrorKind::PermissionDenied => {
                    format!("Couldn't save the report: WP Sites HQ may not write in {name}.")
                }
                std::io::ErrorKind::StorageFull => {
                    format!("Couldn't save the report: the disk {name} is on is full.")
                }
                _ => format!("Couldn't save the report in {name}: {e}"),
            })
        };
        let pdf = put("pdf", &bytes).map_err(place)?;
        let html = put("html", monks_report::html(&doc).as_bytes()).map_err(|e| {
            // Half a report is not a report.
            let _ = std::fs::remove_file(&pdf);
            place(e)
        })?;
        let (pdf, html) = (pdf.display().to_string(), html.display().to_string());
        let ask =
            serde_json::json!({ "ask": o.ask, "choices": choices, "sites": o.facts.sites.len() });
        let figures = serde_json::to_string(&words::figures(&o.facts)).expect("plain words");
        let id = self.db(|c| {
            c.execute(
                "INSERT INTO reports (client_id, client_name, month, pdf, html, ask, figures)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    o.ask.client_id,
                    doc.client,
                    o.ask.month,
                    pdf,
                    html,
                    ask.to_string(),
                    figures
                ],
            )?;
            Ok(c.last_insert_rowid())
        })?;
        Ok(Made {
            saved: Saved { id, pdf, html },
            bytes,
            pages: laid.svgs(),
            summary: doc.summary_lines(),
        })
    }

    /// Every report made, newest first.
    pub fn reports(&self) -> Result<Vec<Past>, SiteError> {
        self.db(|c| {
            c.prepare_cached(
                "SELECT id, client_id, client_name, month, coalesce(ask ->> 'sites', 0), made_at, pdf, html, sent_at, sent_to
                 FROM reports ORDER BY id DESC",
            )?
            .query_map([], |r| {
                let pdf: String = r.get(6)?;
                Ok(Past {
                    id: r.get(0)?,
                    client_id: r.get(1)?,
                    client: r.get(2)?,
                    month: r.get(3)?,
                    sites: r.get::<_, i64>(4)?.max(0) as usize,
                    made_at: r.get(5)?,
                    here: Path::new(&pdf).is_file(),
                    pdf,
                    html: r.get(7)?,
                    sent_at: r.get(8)?,
                    sent_to: r.get(9)?,
                })
            })?
            .collect()
        })
    }

    /// The files of every report made: the only ones outside Downloads the app opens.
    pub fn report_files(&self) -> HashSet<PathBuf> {
        self.reports()
            .unwrap_or_default()
            .into_iter()
            .flat_map(|p| [PathBuf::from(p.pdf), PathBuf::from(p.html)])
            .collect()
    }
}

/// "corner-bakery-november-2026": the client in their own letters.
pub(crate) fn stem(client: &str, m: Month) -> String {
    let words: Vec<String> = client
        .split(|c: char| !c.is_alphanumeric() && !is_mark(c))
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let mut name = words.join("-");
    // File names end at 255 bytes, and " (2).html" may follow.
    while name.len() > 150 {
        name.pop();
    }
    if name.is_empty() {
        name.push_str("websites");
    }
    format!("{name}-{}-{}", m.name().to_lowercase(), m.y)
}

/// Vowel signs and the like that belong to the letter before them.
fn is_mark(c: char) -> bool {
    matches!(c as u32, 0x0300..=0x036f | 0x0900..=0x0dff | 0x0e31..=0x0e4e | 0x064b..=0x065f)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Options;
    use crate::testsite::TestSite;
    use serde_json::json;

    #[test]
    fn the_systems_zone_is_a_place_or_nothing() {
        for (from, zone) in [
            ("/usr/share/zoneinfo/Asia/Kolkata", Some("Asia/Kolkata")),
            ("../usr/share/zoneinfo/Europe/London", Some("Europe/London")),
            (
                "/var/db/timezone/zoneinfo/America/Argentina/Buenos_Aires",
                Some("America/Argentina/Buenos_Aires"),
            ),
            (":Europe/London", Some("Europe/London")),
            ("Asia/Kolkata", Some("Asia/Kolkata")),
            ("", None),
            ("UTC", None),
            ("Etc/GMT-5", None),
            ("IST-5:30", None),
            ("EST5EDT,M3.2.0/2,M11.1.0/2", None),
            ("/etc/my-zone", None),
        ] {
            assert_eq!(zone_in(from).as_deref(), zone, "{from:?}");
        }
    }

    #[test]
    fn file_names_keep_the_clients_own_letters() {
        let m = Month { y: 2026, m: 11 };
        assert_eq!(stem("Corner Bakery", m), "corner-bakery-november-2026");
        assert_eq!(
            stem("../../etc/pass\0wd \u{202e}x", m),
            "etc-pass-wd-x-november-2026"
        );
        assert_eq!(stem("हिन्दी बेकरी", m), "हिन्दी-बेकरी-november-2026");
        assert_eq!(stem("", m), "websites-november-2026");
        assert!(stem(&"語".repeat(500), m).len() < 200);
    }

    fn browser(url: &str) -> std::io::Result<()> {
        let url = url.to_string();
        tokio::spawn(async move { reqwest::get(url).await });
        Ok(())
    }

    async fn start() -> (tempfile::TempDir, Arc<Core>) {
        let home = tempfile::tempdir().unwrap();
        let opts = Options {
            keychain: Ok(keyring_core::mock::Store::new().unwrap()),
            ..Default::default()
        };
        let core = Core::start(home.path(), opts).await.unwrap();
        (home, core)
    }

    fn client(core: &Core, name: &str) -> i64 {
        let c = Client {
            id: 0,
            name: name.into(),
            email: String::new(),
            notes: String::new(),
        };
        core.save_client(&c).unwrap().id
    }

    fn text(o: &Opened) -> String {
        monks_report::html(&words::write(&o.facts, &o.choices, &o.branding))
    }

    #[tokio::test]
    async fn a_monthly_report_covers_a_clients_two_sites() {
        let (_home, core) = start().await;
        let (a, b) = (TestSite::start().await, TestSite::start().await);
        let sa = core.add_site_oauth(&a.url, browser).await.unwrap();
        let sb = core
            .add_site_basic(&b.url, "admin", "abcd efgh ijkl mnop qrst uvwx")
            .await
            .unwrap();
        let post = |id: i64, title: &str, date: &str| {
            a.state().posts.push(json!({ "id": id, "type": "post", "title": title, "status": "publish", "date": date, "content": "" }));
        };
        post(6, "Old news", "2026-08-03 09:00:00");
        // What a new WordPress starts with, on both kinds of site; and two that only look like it.
        let slug = |s: &TestSite, id: i64, slug: &str, title: &str| {
            s.state().posts.push(json!({ "id": id, "type": "post", "title": title, "status": "publish", "slug": slug, "date": "2026-10-01 09:00:00", "content": "" }));
        };
        for s in [&a, &b] {
            slug(s, 1, "hello-world", "Hello world!");
        }
        slug(&b, 1, "we-are-open", "We are open");
        slug(&b, 7, "hello-world", "Hello, new world");
        post(5, "Autumn menu", "2026-10-03 09:00:00");
        // A busy November after it: October's post is on the second page, newest first.
        for i in 0..25 {
            post(100 + i, &format!("Later {i}"), "2026-11-02 09:00:00");
        }
        let c = client(&core, "Corner Bakery");
        core.set_site_client(sa.id, Some(c)).unwrap();
        core.set_site_client(sb.id, Some(c)).unwrap();
        let update = r#"{"do":"update_plugin","plugin":"woocommerce/woocommerce.php"}"#;
        core.db(|db| {
            let (start, _) = history::month_span(db, "2026-10")?;
            db.execute("UPDATE sites SET added_at = ?1", [start - 9 * 86400])?;
            db.execute("INSERT INTO jobs (id, title, proposed_by) VALUES (900, 'x', 'agent')", [])?;
            for (label, at, to) in [("Update Shop", start + 3600, "2.0"), ("Update Early", start - 3600, "1.9")] {
                db.execute(
                    "INSERT INTO job_items (job_id, site_id, site_name, action, label, from_version, to_version, state, done_at)
                     VALUES (900, ?1, 'A', ?2, ?3, '1.0', ?4, 'done', ?5)",
                    params![sa.id, update, label, to, at],
                )?;
            }
            db.execute(
                "INSERT INTO uptime (site_id, at, up, status, ms, error)
                 VALUES (?1, ?2, 1, 200, 300, ''), (?1, ?2 + 60, 0, 500, 300, 'down'), (?1, ?2 + 360, 1, 200, 300, '')",
                params![sa.id, start + 100],
            )
        })
        .unwrap();

        let ask = ReportAsk {
            client_id: Some(c),
            month: "2026-10".into(),
            zone: "Europe/London".into(),
            ..Default::default()
        };
        let told = Arc::new(std::sync::Mutex::new(vec![]));
        let t = told.clone();
        let o = core
            .report_open(&ask, None, move |id, w| t.lock().unwrap().push((id, w)))
            .await
            .unwrap();
        let told = told.lock().unwrap().clone();
        for w in ["posts", "shop sales", ""] {
            assert!(told.contains(&(sa.id, w)), "{told:?}");
        }
        assert_eq!(o.facts.sites.len(), 2);
        let s = o.facts.sites.iter().find(|s| s.url == sa.url).unwrap();
        assert_eq!((s.days.len(), s.days[0].checks, s.days[0].up), (1, 3, 2));
        assert_eq!(s.updates.len(), 1);
        assert_eq!(s.updates[0].to.as_deref(), Some("2.0"));
        assert!(s.updates[0].by_ai);
        assert_eq!(s.posts.got().unwrap().list.len(), 1);
        assert!(s.store.got().is_some() && s.search == Read::Off);
        let basic = o.facts.sites.iter().find(|s| s.url == sb.url).unwrap();
        let titles = |s: &monks_report::facts::Site| -> Vec<String> {
            let list = &s.posts.got().unwrap().list;
            list.iter().map(|p| p.title.clone()).collect()
        };
        assert_eq!(titles(basic), ["We are open", "Hello, new world"]);
        assert_eq!(basic.store, Read::Off);
        let h = text(&o);
        assert!(h.contains("Autumn menu") && !h.contains("Old news") && !h.contains("Later 1"));
        assert!(h.contains("London time"));

        let out = tempfile::tempdir().unwrap();
        let r = core
            .report_save(&o, &o.choices, &o.branding, out.path())
            .unwrap();
        assert!(
            r.pdf.ends_with("corner-bakery-october-2026.pdf"),
            "{}",
            r.pdf
        );
        assert!(std::fs::read(&r.pdf).unwrap().starts_with(b"%PDF-"));
        assert!(
            std::fs::read_to_string(&r.html)
                .unwrap()
                .contains("Autumn menu")
        );
        let next = core
            .report_save(&o, &o.choices, &o.branding, out.path())
            .unwrap();
        assert!(next.html.ends_with("corner-bakery-october-2026 (2).html"));
        let past = core.reports().unwrap();
        assert_eq!(
            (past.len(), past[0].id, past[0].sites, past[0].here),
            (2, next.id, 2, true)
        );
        assert!(core.report_files().contains(Path::new(&r.pdf)));
        std::fs::remove_file(&next.pdf).unwrap();
        assert!(!core.reports().unwrap()[0].here);

        // Something is known now that wasn't: making it again says so.
        core.db(|db| {
            let (start, _) = history::month_span(db, "2026-10")?;
            db.execute(
                "INSERT INTO job_items (job_id, site_id, site_name, action, label, from_version, to_version, state, done_at)
                 VALUES (900, ?1, 'A', '{\"do\":\"update_core\"}', 'x', '6.8', '6.9', 'done', ?2)",
                params![sa.id, start + 7200],
            )
        })
        .unwrap();
        let again = core
            .report_open(&ReportAsk::default(), Some(r.id), |_, _| {})
            .await
            .unwrap();
        assert_eq!(again.ask.month, "2026-10");
        assert!(
            again
                .changed
                .iter()
                .any(|(_, then, now)| then == "1" && now == "2"),
            "{:?}",
            again.changed
        );

        // More newer posts than are read back: said, not taken for a month without any.
        for i in 0..200 {
            post(1000 + i, "Newer", "2026-12-02 09:00:00");
        }
        let far = core.report_open(&ask, None, |_, _| {}).await.unwrap();
        let s = far.facts.sites.iter().find(|s| s.url == sa.url).unwrap();
        assert!(matches!(s.posts, Read::Failed(_)), "{:?}", s.posts);
        assert!(text(&far).contains("read what was published in October"));
        core.delete_client(c).unwrap();
        assert_eq!(
            core.reports().unwrap()[1].client,
            "Corner Bakery",
            "a client removed since"
        );

        for bad in [
            ReportAsk {
                month: "2026-10".into(),
                ..Default::default()
            },
            ReportAsk {
                month: "Oct".into(),
                site_ids: vec![sa.id],
                ..Default::default()
            },
            ReportAsk {
                month: "2099-10".into(),
                site_ids: vec![sa.id],
                ..Default::default()
            },
        ] {
            assert!(
                core.report_open(&bad, None, |_, _| {}).await.is_err(),
                "{bad:?}"
            );
        }
    }

    #[tokio::test]
    async fn a_site_that_does_not_answer_is_named_and_the_rest_is_kept() {
        let (_home, core) = start().await;
        let a = TestSite::start().await;
        let sa = core.add_site_oauth(&a.url, browser).await.unwrap();
        core.db(|db| db.execute("UPDATE sites SET url = 'http://127.0.0.1:1', api_url = 'http://127.0.0.1:1/wp-json/'", []))
            .unwrap();
        // Lost contact while it was down, in a month that is over.
        core.db(|db| {
            let (start, _) = history::month_span(db, "2026-10")?;
            db.execute("UPDATE sites SET added_at = ?1", [start])?;
            db.execute(
                "INSERT INTO downtime (site_id, started, last_down, reason) VALUES (?1, ?2, ?3, 'No answer')",
                params![sa.id, start + 7200, start + 9000],
            )
        })
        .unwrap();
        let ask = ReportAsk {
            site_ids: vec![sa.id],
            month: "2026-10".into(),
            ..Default::default()
        };
        let o = core.report_open(&ask, None, |_, _| {}).await.unwrap();
        let s = &o.facts.sites[0];
        assert!(s.posts.failed().is_some() && s.store.failed().is_some());
        assert!(
            s.outages[0].cut && s.outages[0].to.is_some(),
            "not still down: nobody looked"
        );
        assert!(!words::misses(&o.facts).is_empty());
        // The window didn't say its zone: the system's own name, and an offset only without one.
        match system_zone() {
            Some(z) => assert_eq!(o.facts.zone, z),
            None => assert!(o.facts.zone.starts_with("UTC"), "{}", o.facts.zone),
        }

        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("not-there");
        std::fs::write(&gone, "a file, not a folder").unwrap();
        assert!(
            core.report_save(&o, &o.choices, &o.branding, &gone)
                .is_err()
        );
        assert!(core.reports().unwrap().is_empty());
    }

    #[tokio::test]
    async fn branding_from_before_is_kept_and_a_client_can_have_their_own() {
        let (_home, core) = start().await;
        let (a, b) = (client(&core, "A"), client(&core, "B"));
        // As 0.7.0 saved it.
        core.save_app_settings(&AppSettings {
            report_name: "Studio North".into(),
            report_footer: "hello@north.test".into(),
            report_accent: "#1f6feb".into(),
            white_label: true,
            ..Default::default()
        })
        .unwrap();
        let (all, own) = core.report_branding(Some(a)).unwrap();
        assert_eq!(
            (
                &*all.name,
                &*all.contact,
                &*all.accent,
                all.white_label,
                own
            ),
            ("Studio North", "hello@north.test", "#1f6feb", true, false)
        );
        let svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 9 9\"><rect width=\"9\" height=\"9\"/></svg>";
        core.report_logo(None, Some(svg)).unwrap();
        assert!(core.report_logo(None, Some(b"not a picture")).is_err());
        assert!(core.report_branding(Some(b)).unwrap().0.logo.is_some());

        let mut mine = core.report_own_branding(a, true).unwrap();
        assert!(mine.logo.is_some(), "starts from everyone's");
        mine.name = "Kitchen Table".into();
        let ask = |c, m: &str| ReportAsk {
            client_id: Some(c),
            month: m.into(),
            ..Default::default()
        };
        let choices = Choices {
            note: "Busy month.".into(),
            off: vec!["speed".into()],
            letter: true,
            ..Default::default()
        };
        core.report_keep(&ask(a, "2026-10"), &choices, &mine)
            .unwrap();
        core.report_logo(Some(a), None).unwrap();
        let (got, own) = core.report_branding(Some(a)).unwrap();
        assert_eq!((&*got.name, got.logo, own), ("Kitchen Table", None, true));
        let (rest, own) = core.report_branding(Some(b)).unwrap();
        assert_eq!(
            (&*rest.name, rest.logo.is_some(), own),
            ("Studio North", true, false)
        );
        assert_eq!(core.app_settings().unwrap().report_name, "Studio North");
        // A colour that isn't one is refused, for one client as for all.
        for c in [a, b] {
            let bad = Branding {
                accent: "red;}".into(),
                ..mine.clone()
            };
            assert!(
                core.report_keep(&ask(c, "2026-10"), &choices, &bad)
                    .is_err()
            );
        }

        // What was chosen comes back; the note was only about October.
        let site = TestSite::start().await;
        let s = core.add_site_oauth(&site.url, browser).await.unwrap();
        core.set_site_client(s.id, Some(a)).unwrap();
        let o = core
            .report_open(&ask(a, "2026-10"), None, |_, _| {})
            .await
            .unwrap();
        assert_eq!(o.choices, choices);
        let o = core
            .report_open(&ask(a, "2026-09"), None, |_, _| {})
            .await
            .unwrap();
        assert_eq!((&*o.choices.note, o.choices.letter), ("", true));
        // Changing September's report leaves October's note alone.
        core.report_keep(&ask(a, "2026-09"), &o.choices, &o.branding)
            .unwrap();
        let o = core
            .report_open(&ask(a, "2026-10"), None, |_, _| {})
            .await
            .unwrap();
        assert_eq!(o.choices.note, "Busy month.");

        core.report_own_branding(a, false).unwrap();
        let (back, own) = core.report_branding(Some(a)).unwrap();
        assert_eq!(
            (&*back.name, back.logo.is_some(), own),
            ("Studio North", true, false)
        );
    }

    #[test]
    fn wordpress_and_the_scans_without_it_reach_the_report() {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::store::Store::open(&dir.path().join("monks.db")).unwrap();
        let c = store.conn();
        c.execute_batch(
            r#"INSERT INTO sites (id, url, name, mode, api_url) VALUES (1, 'https://a.test', 'A', 'basic', 'x');
             INSERT INTO security_scans (site_id, at, missed, wordpress) VALUES (1, 10, 0, NULL), (1, 20, 0, 1);
             INSERT INTO security_found (site_id, kind, item, name, title, installed, found_at, is_new, count)
             VALUES (1, 'wordpress', '', 'WordPress', 'Known', '7.1.3', 20, 0, 46);
             INSERT INTO lookups (key, fetched_at, body) VALUES ('core/7.2', unixepoch(), '{"vulnerability":null}');"#,
        )
        .unwrap();
        let inv = |update: Option<&str>, known| Inventory {
            wordpress: Some("7.1.3".into()),
            wordpress_update: update.map(String::from),
            wordpress_update_known: known,
            ..Default::default()
        };
        let offer = |inv: &Inventory| {
            security(c, 1, (0, 99), inv)
                .unwrap()
                .problems
                .remove(0)
                .offer
        };
        let some = |version: Option<&str>, left| {
            Some(Offer {
                version: version.map(String::from),
                left,
            })
        };
        assert_eq!(offer(&inv(Some("7.2"), true)), some(Some("7.2"), Some(0)));
        assert_eq!(
            offer(&inv(Some("7.3"), true)),
            some(Some("7.3"), None),
            "nobody asked"
        );
        assert_eq!(offer(&inv(None, true)), some(None, None));
        assert_eq!(offer(&inv(None, false)), None, "can't see updates");
        let s = security(c, 1, (0, 99), &inv(None, true)).unwrap();
        assert_eq!((s.scans, s.without_wordpress, s.problems.len()), (2, 1, 1));
        assert!(s.problems[0].wordpress && !s.problems[0].is_new);
        // Before it was found, the month only has a scan that didn't look.
        let s = security(c, 1, (0, 15), &inv(None, true)).unwrap();
        assert_eq!((s.scans, s.without_wordpress, s.problems.len()), (1, 1, 0));
    }
}
