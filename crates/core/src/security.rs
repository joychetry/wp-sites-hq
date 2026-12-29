// SPDX-License-Identifier: GPL-3.0-or-later
//! Security (plan Phase 6): known vulnerabilities in what each site runs, from
//! WPVulnerability (free, no key), plugins WordPress.org closed or nobody has
//! updated in two years (the same answers carry both), and checksums of
//! WordPress and plugins against WordPress.org's, read by Classic Monks.

use std::cmp::Ordering;
use std::sync::Arc;

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::connect::SiteError;
use crate::fleet::{Inventory, Item, has_tool};
use crate::sites::{Mode, Site};
use crate::{Changed, Core};

/// Answers are kept this long, so sites running the same plugin share one.
const LOOKUP_FOR: i64 = 24 * 3600;
/// A plugin nobody updated for this long counts as abandoned.
const ABANDONED_AFTER: i64 = 2 * 365 * 24 * 3600;
/// Each site is scanned again after this long while the core runs.
pub const SCAN_EVERY: i64 = 24 * 3600;

/// Outside services WP Sites HQ reads. Tests point them at a local server.
#[derive(Debug, Clone)]
pub struct Feeds {
    pub vulnerabilities: String,
    pub rdap: String,
    pub pagespeed: String,
    /// Google sign-in, tokens and Search Console's API, for Search Console.
    pub google_auth: String,
    pub google_token: String,
    pub search_console: String,
    /// WordPress.org's API: plugin search, plugin icons, theme screenshots.
    pub wordpress_org: String,
    /// Tests: a local server standing in for WordPress.org's image hosts.
    pub wordpress_org_images: Option<String>,
    /// The WP Sites HQ plugin's latest GitHub release (the API's `releases/latest`).
    pub plugin_release: String,
    /// Asked in turn whether this computer is online, when no site answers. Any answer will do.
    pub online: Vec<String>,
    /// What a webhook address may start with.
    pub slack: Vec<String>,
    pub discord: Vec<String>,
    /// Telegram's bot API, up to the bot's token.
    pub telegram: String,
    /// Tests: a local server standing in for every mail server, and the certificate it is trusted by.
    pub mail: Option<(std::net::SocketAddr, Vec<u8>)>,
}

impl Default for Feeds {
    fn default() -> Self {
        Self {
            vulnerabilities: "https://www.wpvulnerability.net".into(),
            rdap: "https://rdap.org".into(),
            pagespeed: "https://www.googleapis.com/pagespeedonline/v5/runPagespeed".into(),
            google_auth: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            google_token: "https://oauth2.googleapis.com/token".into(),
            search_console: "https://searchconsole.googleapis.com/webmasters/v3".into(),
            // Unit tests never reach the real directory: nothing listens there.
            wordpress_org: if cfg!(test) {
                "http://127.0.0.1:9".into()
            } else {
                "https://api.wordpress.org".into()
            },
            wordpress_org_images: None,
            plugin_release: if cfg!(test) {
                "http://127.0.0.1:9".into()
            } else {
                "https://api.github.com/repos/joychetry/wp-sites-hq-plugin/releases/latest".into()
            },
            online: if cfg!(test) {
                vec!["http://127.0.0.1:9".into()]
            } else {
                vec![
                    "https://api.wordpress.org/".into(),
                    "https://wordpress.org/".into(),
                ]
            },
            // Unit tests can't reach a real mail server, Slack, Discord or Telegram either.
            slack: if cfg!(test) {
                vec!["http://127.0.0.1:9/services/".into()]
            } else {
                vec![crate::channels::SLACK.into()]
            },
            discord: if cfg!(test) {
                vec!["http://127.0.0.1:9/api/webhooks/".into()]
            } else {
                crate::channels::DISCORD.map(String::from).to_vec()
            },
            telegram: if cfg!(test) {
                "http://127.0.0.1:9/bot".into()
            } else {
                crate::channels::telegram::API.into()
            },
            mail: cfg!(test).then(|| (([127, 0, 0, 1], 9).into(), Vec::new())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vulnerability {
    /// `plugin`, `theme` or `wordpress`.
    pub kind: String,
    /// Plugin file or theme folder; empty for WordPress.
    pub id: String,
    pub name: String,
    pub installed: String,
    pub title: String,
    /// critical, high, medium or low, when the feed knows.
    pub severity: Option<String>,
    /// The first version without it; `None` when no fix is out yet.
    pub fixed_in: Option<String>,
    pub link: Option<String>,
    /// How many the list has: WordPress is one problem, however many its version has.
    #[serde(default = "one")]
    pub count: u32,
    /// WordPress: one of them is rated high or critical, or needs no account.
    #[serde(default)]
    pub urgent: bool,
    /// WordPress: the update to it; `None` when the connection can't see updates.
    #[serde(default)]
    pub offer: Option<Offer>,
    /// WordPress: what to do, in words.
    #[serde(default)]
    pub todo: String,
}

fn one() -> u32 {
    1
}

/// The WordPress update a site is offered.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    /// `None`: the site has none.
    pub version: Option<String>,
    /// How many known vulnerabilities that version has; `None`: nobody has answered lately.
    pub left: Option<u32>,
}

/// What to do about a vulnerable WordPress. Never a version from a guess.
pub fn todo(offer: Option<&Offer>) -> String {
    match offer {
        None => "This connection can't see WordPress updates. Look under Dashboard, Updates on the site.".into(),
        Some(Offer { version: None, .. }) => "No update is offered on this site yet.".into(),
        Some(Offer { version: Some(v), left }) => match left {
            Some(0) => format!("Update to {v}, which has none known."),
            Some(1) => format!("Update to {v}, which still has 1 known vulnerability."),
            Some(n) => format!("Update to {v}, which still has {n} known vulnerabilities."),
            None => format!("Update to {v}."),
        },
    }
}

/// One known vulnerability in a version of WordPress.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Advisory {
    pub title: String,
    pub severity: Option<String>,
    pub link: Option<String>,
    /// The title says that no account is needed.
    pub unauthenticated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Abandoned {
    pub id: String,
    pub name: String,
    pub version: String,
    /// When WordPress.org last saw a release.
    pub last_updated: Option<i64>,
    /// WordPress.org closed it: no more updates, often for security.
    pub closed: bool,
    pub reason: Option<String>,
}

/// Files that differ from WordPress.org's copy of one thing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Differs {
    pub name: String,
    pub modified: Vec<String>,
    pub missing: Vec<String>,
    pub added: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checksums {
    /// How many things (WordPress, each plugin) were compared.
    pub checked: usize,
    /// Plugins WordPress.org has no checksums for (premium, custom).
    pub not_verifiable: Vec<String>,
    pub changed: Vec<Differs>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub site_id: i64,
    pub checked_at: i64,
    pub vulnerabilities: Vec<Vulnerability>,
    pub abandoned: Vec<Abandoned>,
    /// `None` when the site can't compare checksums; `notes` says why.
    pub checksums: Option<Checksums>,
    /// What couldn't be checked, in plain words.
    pub notes: Vec<String>,
    /// How many things the site runs nobody could answer for: finding nothing says nothing.
    #[serde(default)]
    pub unanswered: usize,
}

/// Compare versions as PHP's version_compare does for plain dotted versions.
/// shortcut: letters sort as text (1.0-beta > 1.0), fine for release versions; upgrade if pre-releases matter.
pub fn version_cmp(a: &str, b: &str) -> Ordering {
    let parts = |v: &str| -> Vec<String> {
        v.split(['.', '-', '_', '+'])
            .filter(|p| !p.is_empty())
            .map(String::from)
            .collect()
    };
    let (a, b) = (parts(a), parts(b));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (
            a.get(i).map_or("0", String::as_str),
            b.get(i).map_or("0", String::as_str),
        );
        let o = match (x.parse::<u64>(), y.parse::<u64>()) {
            (Ok(x), Ok(y)) => x.cmp(&y),
            _ => x.cmp(y),
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    Ordering::Equal
}

/// Whether `installed` falls in a WPVulnerability `operator` range. `None`: it doesn't say.
fn affected(installed: &str, op: &Value) -> Option<bool> {
    let open = |v: &Value| v.is_null() || v == "";
    let check = |version: &Value, operator: Option<&str>| {
        if open(version) {
            return Some(true);
        }
        let o = version_cmp(installed, version.as_str()?);
        match operator? {
            "lt" => Some(o == Ordering::Less),
            "le" => Some(o != Ordering::Greater),
            "gt" => Some(o == Ordering::Greater),
            "ge" => Some(o != Ordering::Less),
            "eq" => Some(o == Ordering::Equal),
            _ => None,
        }
    };
    if open(&op["max_version"]) && open(&op["min_version"]) {
        // No range: every version, while no fix is out.
        return (op["unfixed"] == "1" || op["unfixed"] == 1).then_some(true);
    }
    let from = check(&op["min_version"], op["min_operator"].as_str());
    let to = check(
        &op["max_version"],
        op["max_operator"].as_str().or(Some("lt")),
    );
    match (from, to) {
        (Some(false), _) | (_, Some(false)) => Some(false),
        (Some(true), Some(true)) => Some(true),
        _ => None,
    }
}

/// The words the feed rates with; anything else ("none", a score of 0.0) is no rating.
const RATINGS: [&str; 4] = ["critical", "high", "medium", "low"];

fn severity(impact: &Value) -> Option<String> {
    let said = impact["cvss3"]["severity"].as_str().map(str::to_lowercase);
    said.filter(|s| RATINGS.contains(&s.as_str())).or_else(|| {
        let letter = impact["cvss"]["severity"].as_str()?;
        let word = RATINGS.iter().find(|r| r[..1] == *letter)?;
        Some(word.to_string())
    })
}

/// Text that is there and says something.
fn said(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| !s.trim().is_empty())
}

/// A source with words beats a bare CVE number.
fn named(sources: &[Value]) -> Option<&Value> {
    sources
        .iter()
        .find(|s| said(&s["name"]).is_some() && s["name"] != s["id"])
}

fn link(sources: &[Value]) -> Option<String> {
    let mut all = named(sources).into_iter().chain(sources);
    all.find_map(|s| said(&s["link"])).map(String::from)
}

/// A vulnerability in words: a source's own title, else the first sentence of
/// a CVE's description with its number, else the feed's version range.
fn title(name: &Value, sources: &[Value]) -> String {
    if let Some(n) = named(sources).and_then(|s| said(&s["name"])) {
        return n.to_string();
    }
    let described = sources.iter().find_map(|s| {
        let d = s["description"].as_str()?.trim_start_matches("[en]").trim();
        let first = d.split(". ").next().unwrap_or(d).trim_end_matches('.');
        let first = first.split(".This").next().unwrap_or(first);
        (!first.is_empty()).then(|| format!("{first} ({})", said(&s["id"]).unwrap_or("CVE")))
    });
    described
        .or_else(|| said(name).map(String::from))
        .unwrap_or_else(|| "A known vulnerability".into())
}

/// The entries of one feed answer. `null` is "none known"; anything else that isn't a list
/// is no answer (`None`), and never "nothing wrong".
fn entries(data: &Value) -> Option<&[Value]> {
    match data.get("vulnerability")? {
        Value::Null => Some(&[]),
        Value::Array(list) => Some(list),
        _ => None,
    }
}

/// The vulnerabilities in one feed answer that hit the installed version of a plugin or
/// theme, and whether the answer was clear about all of them.
fn vulnerabilities(kind: &str, item: &Item, data: &Value) -> (Vec<Vulnerability>, bool) {
    let (mut found, mut clear) = (vec![], true);
    let Some(list) = entries(data) else {
        return (found, false);
    };
    for v in list {
        let op = &v["operator"];
        match affected(&item.version, op) {
            Some(true) => {}
            Some(false) => continue,
            None => {
                clear = false;
                continue;
            }
        }
        let sources = v["source"].as_array().cloned().unwrap_or_default();
        let fixed_in = (op["max_operator"] == "lt" && op["unfixed"] != "1" && op["unfixed"] != 1)
            .then(|| op["max_version"].as_str().map(String::from))
            .flatten();
        found.push(Vulnerability {
            kind: kind.into(),
            id: item.id.clone(),
            name: item.name.clone(),
            installed: item.version.clone(),
            title: crate::fleet::decode_entities(&title(&v["name"], &sources)),
            severity: severity(&v["impact"]),
            fixed_in,
            link: link(&sources),
            count: 1,
            urgent: false,
            offer: None,
            todo: String::new(),
        });
    }
    (found, clear)
}

fn rank(severity: Option<&str>) -> usize {
    let at = RATINGS.iter().position(|r| Some(*r) == severity);
    at.unwrap_or(RATINGS.len())
}

/// What one feed answer has for the WordPress version it was asked about, the ones that need
/// no account first. An entry without a range is about that version. `None`: not readable.
pub(crate) fn wordpress_advisories(version: &str, data: &Value) -> Option<Vec<Advisory>> {
    // With the ids of their sources: the entries of an answer share one `uuid`.
    let mut all: Vec<(Vec<String>, Advisory)> = vec![];
    for v in entries(data)? {
        if affected(version, &v["operator"]) == Some(false) {
            continue;
        }
        let sources = v["source"].as_array().cloned().unwrap_or_default();
        let mut ids: Vec<String> = sources
            .iter()
            .filter_map(|s| said(&s["id"]).map(String::from))
            .collect();
        // An entry's own name is only the version.
        let title = crate::fleet::decode_entities(&title(&Value::Null, &sources));
        let mut entry = Advisory {
            unauthenticated: title.to_lowercase().contains("unauthenticated"),
            title,
            severity: severity(&v["impact"]),
            link: link(&sources),
        };
        // Two entries that name the same source are one problem: the feed says so.
        let (same, rest) = all
            .into_iter()
            .partition(|(has, _)| has.iter().any(|id| ids.contains(id)));
        all = rest;
        let same: Vec<(Vec<String>, Advisory)> = same;
        for (has, mut e) in same {
            ids.extend(has);
            let worst = std::cmp::min_by_key(e.severity.take(), entry.severity.take(), |s| {
                rank(s.as_deref())
            });
            if e.unauthenticated || !entry.unauthenticated {
                entry = e;
            }
            entry.severity = worst;
        }
        all.push((ids, entry));
    }
    let mut all: Vec<Advisory> = all.into_iter().map(|(_, e)| e).collect();
    all.sort_by_key(|e| (!e.unauthenticated, rank(e.severity.as_deref())));
    Some(all)
}

/// WordPress as one problem, `Some(None)` when its version has none known, `None` when the
/// answer can't be read.
pub(crate) fn wordpress(version: &str, data: &Value) -> Option<Option<Vulnerability>> {
    let all = wordpress_advisories(version, data)?;
    let worst = all.iter().map(|e| e.severity.clone());
    let severity = worst.min_by_key(|s| rank(s.as_deref())).flatten();
    Some((!all.is_empty()).then(|| Vulnerability {
        kind: "wordpress".into(),
        id: String::new(),
        name: "WordPress".into(),
        installed: version.into(),
        title: "Known vulnerabilities in this version of WordPress".into(),
        urgent: rank(severity.as_deref()) < 2 || all.iter().any(|e| e.unauthenticated),
        severity,
        fixed_in: None,
        link: None,
        count: all.len() as u32,
        offer: None,
        todo: String::new(),
    }))
}

/// A WordPress.org plugin that was closed, or not updated for two years.
fn abandoned(item: &Item, data: &Value, now: i64) -> Option<Abandoned> {
    data["name"].as_str()?;
    let last_updated = data["latest"]
        .as_str()
        .and_then(|t| t.parse().ok())
        .or(data["latest"].as_i64());
    let closed = data["closed"] == 1 || data["closed"] == "1";
    let old = last_updated.is_some_and(|t| now - t > ABANDONED_AFTER);
    (closed || old).then(|| Abandoned {
        id: item.id.clone(),
        name: item.name.clone(),
        version: item.version.clone(),
        last_updated,
        closed,
        reason: data["closed_reason"].as_str().map(String::from),
    })
}

/// The WordPress.org slug of a plugin file or theme folder.
fn slug(id: &str) -> &str {
    let folder = id.split('/').next().unwrap_or(id);
    folder.strip_suffix(".php").unwrap_or(folder)
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

impl Core {
    /// One WPVulnerability answer's `data`, shared by every site for a day.
    async fn feed(&self, path: &str) -> Result<Value, String> {
        let cached: Option<String> = self
            .db(|c| {
                c.query_row(
                    "SELECT body FROM lookups WHERE key = ?1 AND fetched_at BETWEEN unixepoch() - ?2 AND unixepoch()",
                    params![path, LOOKUP_FOR],
                    |r| r.get(0),
                )
                .optional()
            })
            .map_err(|e| e.to_string())?;
        if let Some(body) = cached {
            return serde_json::from_str(&body).map_err(|e| e.to_string());
        }
        let url = format!("{}/{path}/", self.feeds.vulnerabilities);
        let reply = self
            .http
            .get(&url)
            .send()
            .await
            .map_err(|e| crate::net::NetError::from(e).message.to_string())?;
        if !reply.status().is_success() {
            return Err(format!("it answered {}", reply.status().as_u16()));
        }
        let v: Value = reply
            .json()
            .await
            .map_err(|_| "its answer wasn't readable".to_string())?;
        let data = v["data"].clone();
        // It always says something, even about a plugin it doesn't know.
        if !data.is_object() {
            return Err("its answer was empty".into());
        }
        let body = data.to_string();
        self.db(|c| {
            c.execute(
                "INSERT INTO lookups (key, fetched_at, body) VALUES (?1, unixepoch(), ?2)
                 ON CONFLICT (key) DO UPDATE SET fetched_at = excluded.fetched_at, body = excluded.body",
                params![path, body],
            )
        })
        .map_err(|e| e.to_string())?;
        Ok(data)
    }

    /// Look up everything the site runs, compare checksums, and keep the report.
    pub async fn scan_security(&self, id: i64) -> Result<Report, SiteError> {
        let _work = self.working().await;
        let site = self.site(id)?;
        let inv = match self.inventory_of(id)? {
            Some(inv) => inv,
            None => self.refresh_inventory_inner(id).await?,
        };
        let mut report = Report {
            site_id: id,
            checked_at: now(),
            ..Default::default()
        };
        let mut missed = self.look_up(&inv, site.mode, &mut report).await;
        report.checksums = self.checksums(&site, &inv, &mut report.notes).await;
        // Updated while this ran: what was looked up is about a version the site no longer has.
        let now_has = self.inventory_of(id)?.unwrap_or_else(|| inv.clone());
        let runs = |kind: &str, item: &str| crate::history::runs(&now_has, site.mode, kind, item);
        report.vulnerabilities.retain(|v| {
            let same = runs(&v.kind, &v.id).is_none_or(|n| n.as_ref() == Some(&v.installed));
            if !same {
                missed.push((v.kind.clone(), v.id.clone()));
            }
            same
        });
        report.unanswered = missed.len();
        let json = serde_json::to_string(&report).expect("plain data");
        let compared = !missed.iter().any(|(kind, _)| kind == "wordpress");
        self.db(|c| {
            // It reads whether this site was scanned before WordPress was compared.
            crate::history::scanned(c, &report, &missed, runs)?;
            c.execute(
                "INSERT INTO security (site_id, checked_at, report, wordpress) VALUES (?1, ?2, ?3, 1)
                 ON CONFLICT (site_id) DO UPDATE SET checked_at = excluded.checked_at, report = excluded.report,
                     wordpress = max(wordpress, ?4)",
                params![id, report.checked_at, json, compared],
            )?;
            // What it couldn't check again is still there.
            let open = crate::history::open_problems(c, Some(id))?;
            report.vulnerabilities = open.into_iter().map(|o| o.what).collect();
            Ok(())
        })?;
        let _ = self.changed.send(Changed::Security);
        self.problems_changed();
        Ok(report)
    }

    /// Returns the (kind, id) of what got no answer, or none that says enough.
    async fn look_up(
        &self,
        inv: &Inventory,
        mode: Mode,
        report: &mut Report,
    ) -> Vec<(String, String)> {
        let (mut silent, mut unclear) = (vec![], vec![]);
        match &inv.wordpress {
            Some(version) => match self.feed(&format!("core/{version}")).await {
                Ok(data) => match wordpress(version, &data) {
                    Some(found) => {
                        if let (Some(_), Some(offered)) = (&found, &inv.wordpress_update) {
                            // Whether that update settles it. Without an answer nothing is promised.
                            let _ = self.feed(&format!("core/{offered}")).await;
                        }
                        report.vulnerabilities.extend(found);
                    }
                    None => silent.push(("wordpress", String::new())),
                },
                Err(_) => silent.push(("wordpress", String::new())),
            },
            None => {
                report.notes.push(
                    "The site doesn't say which WordPress it runs, so WordPress wasn't checked."
                        .into(),
                );
                unclear.push(("wordpress", String::new()));
            }
        }
        // Every site has a theme, and one connected through a plugin has that plugin.
        for (kind, list) in [("plugin", &inv.plugins), ("theme", &inv.themes)] {
            if crate::history::runs(inv, mode, kind, "").is_none() {
                report.notes.push(format!(
                    "The site's {kind} list came back empty, so its {kind}s weren't checked."
                ));
                unclear.push((kind, String::new()));
            }
            for item in list {
                let path = format!("{kind}/{}", slug(&item.id));
                let Ok(data) = self.feed(&path).await else {
                    silent.push((kind, item.id.clone()));
                    continue;
                };
                let (found, clear) = vulnerabilities(kind, item, &data);
                report.vulnerabilities.extend(found);
                if !clear {
                    report.notes.push(format!(
                        "WPVulnerability's answer about {} wasn't clear. It may have a problem that isn't listed here.",
                        item.name
                    ));
                    unclear.push((kind, item.id.clone()));
                }
                if kind == "plugin" {
                    let old = abandoned(item, &data, report.checked_at);
                    report.abandoned.extend(old);
                }
            }
        }
        if !silent.is_empty() {
            report.notes.push(format!(
                "WPVulnerability didn't answer for {} of the things this site runs. Scan again later.",
                silent.len()
            ));
        }
        let missed = silent.into_iter().chain(unclear);
        missed.map(|(kind, id)| (kind.to_string(), id)).collect()
    }

    /// Sites whose last scan was by a version of the app that dropped the answer about WordPress:
    /// give them one now, from what was read of them last. Its few lookups are shared.
    pub(crate) async fn compare_wordpress(self: &Arc<Self>) {
        let waiting: Vec<i64> = self
            .db(|c| {
                c.prepare_cached("SELECT site_id FROM security WHERE wordpress = 0")?
                    .query_map([], |r| r.get(0))?
                    .collect()
            })
            .unwrap_or_default();
        if waiting.is_empty() {
            return;
        }
        let mut sites: Vec<(i64, String)> = vec![];
        let mut versions = std::collections::BTreeSet::new();
        for i in self.inventories().unwrap_or_default() {
            if let (Some(version), true) = (i.inventory.wordpress, waiting.contains(&i.site_id)) {
                versions.insert(version.clone());
                versions.extend(i.inventory.wordpress_update);
                sites.push((i.site_id, version));
            }
        }
        let mut set = tokio::task::JoinSet::new();
        for version in versions {
            let core = self.clone();
            set.spawn(async move { core.feed(&format!("core/{version}")).await.is_ok() });
        }
        while set.join_next().await.is_some() {}
        let _round = self.batch();
        let _ = self.db(|c| {
            let tx = c.unchecked_transaction()?;
            for (site, version) in &sites {
                crate::history::first_compared(&tx, *site, version, now())?;
            }
            tx.commit()
        });
        let _ = self.changed.send(Changed::Security);
    }

    /// The known vulnerabilities in a version of WordPress, for the list behind the one row.
    pub async fn wordpress_problems(&self, version: &str) -> Result<Vec<Advisory>, SiteError> {
        let data = match self.db(|c| crate::history::answer(c, version))? {
            Some(data) => data,
            None => self
                .feed(&format!("core/{version}"))
                .await
                .map_err(|e| crate::connect::plain(format!("The list couldn't be read: {e}.")))?,
        };
        wordpress_advisories(version, &data)
            .ok_or_else(|| crate::connect::plain("The list's answer wasn't readable."))
    }

    async fn checksums(
        &self,
        site: &Site,
        inv: &Inventory,
        notes: &mut Vec<String>,
    ) -> Option<Checksums> {
        if site.mode == Mode::Basic {
            notes.push(
                "Comparing files with WordPress.org needs the WP Sites HQ plugin, Classic Monks or Classic Monks Pro on the site."
                    .into(),
            );
            return None;
        }
        if !has_tool(site, "verify-core-checksums") {
            notes.push(
                "Comparing files with WordPress.org needs a current WP Sites HQ plugin or Classic Monks Pro on the site.".into(),
            );
            return None;
        }
        let mut sums = Checksums::default();
        let found = |name: &str, out: &Value, sums: &mut Checksums| {
            sums.checked += 1;
            if out["verifiable"] == false {
                sums.not_verifiable.push(name.to_string());
                return;
            }
            let c = Differs {
                name: name.into(),
                modified: strings(&out["modified"]),
                missing: strings(&out["missing"]),
                added: strings(&out["added"]),
            };
            if !(c.modified.is_empty() && c.missing.is_empty() && c.added.is_empty()) {
                sums.changed.push(c);
            }
        };
        match self
            .call_ability_inner(site.id, "verify-core-checksums", json!({}))
            .await
        {
            Ok(out) => found("WordPress", &out, &mut sums),
            Err(e) => notes.push(format!("WordPress' checksums couldn't be read: {e}")),
        }
        if has_tool(site, "verify-plugin-checksums") {
            for p in &inv.plugins {
                match self
                    .call_ability_inner(
                        site.id,
                        "verify-plugin-checksums",
                        json!({ "plugin_file": p.id }),
                    )
                    .await
                {
                    Ok(out) => found(&p.name, &out, &mut sums),
                    Err(e) => notes.push(format!("{}'s checksums couldn't be read: {e}", p.name)),
                }
            }
        }
        Some(sums)
    }

    /// Every site's last report, with the vulnerabilities still open now.
    pub fn security_reports(&self) -> Result<Vec<Report>, SiteError> {
        let (rows, open) = self.db(|c| {
            let mut stmt =
                c.prepare_cached("SELECT report, wordpress = 0 FROM security ORDER BY site_id")?;
            let rows: Vec<(String, bool)> = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<_, _>>()?;
            Ok((rows, crate::history::open_problems(c, None)?))
        })?;
        let mut by_site = std::collections::HashMap::<i64, Vec<Vulnerability>>::new();
        for o in open {
            by_site.entry(o.site).or_default().push(o.what);
        }
        Ok(rows
            .iter()
            .filter_map(|(r, old)| Some((serde_json::from_str::<Report>(r).ok()?, *old)))
            .map(|(mut r, old)| {
                if old {
                    r.unanswered += 1;
                    r.notes
                        .push("WordPress itself wasn't checked yet. The next scan does.".into());
                }
                r.vulnerabilities = by_site.remove(&r.site_id).unwrap_or_default();
                r
            })
            .collect())
    }

    /// Scan every site (or the ones not scanned for a day), side by side.
    pub async fn scan_all_security(self: &Arc<Self>, only_due: bool) {
        let Ok(all) = self.sites() else { return };
        let done: Vec<(i64, i64)> = self
            .db(|c| {
                let mut stmt = c.prepare_cached("SELECT site_id, checked_at FROM security")?;
                stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect()
            })
            .unwrap_or_default();
        let _batch = self.batch();
        let mut set = tokio::task::JoinSet::new();
        for site in all {
            let last = done.iter().find(|d| d.0 == site.id).map(|d| d.1);
            if only_due && last.is_some_and(|t| (0..SCAN_EVERY).contains(&(now() - t))) {
                continue;
            }
            let core = self.clone();
            set.spawn(async move { core.scan_security(site.id).await });
        }
        while set.join_next().await.is_some() {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Options;
    use crate::testsite::TestSite;
    use axum::extract::{Path, State};
    use std::sync::atomic::{AtomicUsize, Ordering as AtOrd};

    fn item(id: &str, version: &str) -> Item {
        Item {
            id: id.into(),
            name: "Contact Form 7".into(),
            version: version.into(),
            ..Default::default()
        }
    }

    fn cf7() -> Value {
        json!({ "name": "Contact Form 7", "latest": "1792572180", "closed": 0, "vulnerability": [
            { "name": "Contact Form 7 [contact-form-7] < 5.3.2",
              "operator": { "min_version": null, "min_operator": null, "max_version": "5.3.2", "max_operator": "lt", "unfixed": "0" },
              "source": [{ "id": "CVE-2020-35489", "name": "CVE-2020-35489", "link": "https://www.cve.org/x" },
                         { "id": "w1", "name": "Contact Form 7 &lt; 5.3.2 - Unrestricted File Upload", "link": "https://wpscan.com/v" }],
              "impact": { "cvss3": { "severity": "critical" } } },
            { "name": "Contact Form 7 [contact-form-7] <= 5.9",
              "operator": { "min_version": "5.0", "min_operator": "ge", "max_version": "5.9", "max_operator": "le", "unfixed": "0" },
              "source": [], "impact": { "cvss": { "severity": "m" } } },
            { "name": "Contact Form 7 unfixed", "operator": { "min_version": null, "max_version": null, "unfixed": "1" }, "source": [] },
        ]})
    }

    #[test]
    fn versions_compare_like_php() {
        assert_eq!(version_cmp("5.3.1", "5.3.2"), Ordering::Less);
        assert_eq!(version_cmp("5.10", "5.9"), Ordering::Greater);
        assert_eq!(version_cmp("6.0", "6.0.0"), Ordering::Equal);
        assert_eq!(version_cmp("10.3.0", "10.2.9"), Ordering::Greater);
    }

    #[test]
    fn only_the_installed_versions_vulnerabilities_count() {
        let old = vulnerabilities(
            "plugin",
            &item("contact-form-7/wp-contact-form-7.php", "5.3.1"),
            &cf7(),
        )
        .0;
        assert_eq!(old.len(), 3, "{old:?}");
        assert_eq!(
            old[0].title,
            "Contact Form 7 < 5.3.2 - Unrestricted File Upload"
        );
        assert_eq!(old[0].severity.as_deref(), Some("critical"));
        assert_eq!(old[0].fixed_in.as_deref(), Some("5.3.2"));
        assert_eq!(old[0].link.as_deref(), Some("https://wpscan.com/v"));
        assert_eq!(old[2].fixed_in, None, "no fix out yet");
        let mid = vulnerabilities("plugin", &item("x", "5.9"), &cf7()).0;
        assert_eq!(mid[0].severity.as_deref(), Some("medium"));
        let cve = json!({ "name": "Woo [woocommerce] >= 9.8.0 - < 11.2.0", "source": [{ "id": "CVE-2026-1", "name": "CVE-2026-1",
            "description": "[en] Incorrect Privilege Assignment vulnerability in WooCommerce allows Privilege Escalation.This issue affects WooCommerce: from 9.8.0." }] });
        let sources = cve["source"].as_array().unwrap().clone();
        assert_eq!(
            title(&cve["name"], &sources),
            "Incorrect Privilege Assignment vulnerability in WooCommerce allows Privilege Escalation (CVE-2026-1)"
        );
        assert_eq!(title(&json!("Range"), &[]), "Range");
        assert_eq!(mid[0].fixed_in, None, "le: the fixed version isn't known");
        assert_eq!(
            vulnerabilities("plugin", &item("x", "6.1"), &cf7()).0.len(),
            1
        );
        assert_eq!(
            vulnerabilities("plugin", &item("x", "1"), &json!({ "vulnerability": null })),
            (vec![], true)
        );
    }

    #[test]
    fn closed_or_two_years_quiet_is_abandoned() {
        let now = 1_800_000_000;
        let p = item("old/old.php", "1.0");
        assert!(
            abandoned(
                &p,
                &json!({ "name": "Old", "latest": (now - 100).to_string(), "closed": 0 }),
                now
            )
            .is_none()
        );
        let quiet = abandoned(&p, &json!({ "name": "Old", "latest": (now - ABANDONED_AFTER - 1).to_string(), "closed": 0 }), now).unwrap();
        assert!(!quiet.closed);
        let closed = abandoned(&p, &json!({ "name": "Old", "latest": null, "closed": 1, "closed_reason": "security-issue" }), now).unwrap();
        assert_eq!(
            (closed.closed, closed.reason.as_deref()),
            (true, Some("security-issue"))
        );
        assert!(
            abandoned(&p, &json!({ "name": null, "closed": null }), now).is_none(),
            "not on WordPress.org"
        );
        assert_eq!(slug("hello.php"), "hello");
        assert_eq!(slug("woocommerce/woocommerce.php"), "woocommerce");
    }

    /// The feed's real answers, a few entries of each.
    fn core_answer(version: &str) -> Value {
        let all: Value = serde_json::from_str(match version {
            "7.1.3" => include_str!("../tests/fixtures/wpvulnerability/core-7.1.3.json"),
            "7.1.4" => include_str!("../tests/fixtures/wpvulnerability/core-7.1.4.json"),
            _ => include_str!("../tests/fixtures/wpvulnerability/core-7.2.json"),
        })
        .unwrap();
        all["data"].clone()
    }

    #[test]
    fn wordpress_is_one_problem_with_everything_its_version_has() {
        let old = wordpress("7.1.3", &core_answer("7.1.3")).unwrap().unwrap();
        assert_eq!(
            (old.kind.as_str(), old.count, old.urgent),
            ("wordpress", 4, true)
        );
        assert_eq!(old.severity.as_deref(), Some("high"), "one is rated");
        assert_eq!(old.fixed_in, None);
        let left = wordpress("7.1.4", &core_answer("7.1.4")).unwrap().unwrap();
        // Nobody rated them, and nothing is made up; one needs no account.
        assert_eq!((left.count, left.severity, left.urgent), (2, None, true));
        assert_eq!(wordpress("7.2", &core_answer("7.2")), Some(None));

        let list = wordpress_advisories("7.1.3", &core_answer("7.1.3")).unwrap();
        let first: Vec<bool> = list.iter().map(|a| a.unauthenticated).collect();
        assert_eq!(first, [true, true, false, false]);
        assert!(list.iter().all(|a| a.link.is_some()));
        assert!(list[2].title.ends_with("(CVE-2026-119977)"), "{list:?}");

        // No answer is not a clean one.
        for bad in [
            json!({ "core": "7.1.3" }),
            json!({ "vulnerability": {} }),
            json!({ "vulnerability": "x" }),
        ] {
            assert_eq!(wordpress("7.1.3", &bad), None, "{bad}");
            assert!(!vulnerabilities("plugin", &item("x", "1"), &bad).1, "{bad}");
        }
    }

    #[test]
    fn wordpress_entries_are_told_apart_by_source_and_none_is_dropped() {
        let source = |id: &str, name: &str| json!({ "id": id, "name": name });
        let entry = |sources: Value| json!({ "uuid": "same", "name": "7.1.3", "source": sources, "impact": [] });
        let titles = |list: Vec<Value>| -> Vec<String> {
            let all = wordpress_advisories("7.1.3", &json!({ "vulnerability": list })).unwrap();
            all.into_iter().map(|a| a.title).collect()
        };
        // The same words from two sources stay two; a shared source is one, over three entries too.
        assert_eq!(
            titles(vec![
                entry(json!([source("a", "Hole")])),
                entry(json!([source("b", "Hole")]))
            ])
            .len(),
            2
        );
        let mut rated = entry(json!([source("a", "Hole"), source("b", "b")]));
        rated["impact"] = json!({ "cvss3": { "severity": "Medium" } });
        let one = vec![
            entry(json!([source("a", "Hole")])),
            entry(json!([source("b", "Unauthenticated hole")])),
            rated,
        ];
        let all = wordpress_advisories("7.1.3", &json!({ "vulnerability": one })).unwrap();
        assert_eq!(all.len(), 1, "{all:?}");
        assert_eq!(
            (&*all[0].title, all[0].severity.as_deref()),
            ("Unauthenticated hole", Some("medium"))
        );
        // No source, no name, no id: still there, each on its own.
        let bare = vec![
            entry(json!(null)),
            entry(json!([])),
            entry(json!([source("", " ")])),
            json!({}),
            json!(7),
        ];
        assert_eq!(titles(bare), ["A known vulnerability"; 5]);
        // A range is applied when there is one.
        let mut ranged = entry(json!([source("a", "Hole")]));
        ranged["operator"] =
            json!({ "max_version": "7.1.3", "max_operator": "lt", "unfixed": "0" });
        assert!(titles(vec![ranged.clone()]).is_empty());
        ranged["operator"]["max_operator"] = json!("le");
        assert_eq!(titles(vec![ranged]).len(), 1);
    }

    #[test]
    fn a_missing_field_is_never_read_as_nothing_wrong() {
        let clear = |op: Value| {
            let (found, clear) = vulnerabilities(
                "plugin",
                &item("x", "5.0"),
                &json!({ "vulnerability": [{ "name": "x", "operator": op }] }),
            );
            (found.len(), clear)
        };
        for op in [
            json!(null),
            json!({}),
            json!({ "max_version": null, "min_version": null, "unfixed": "0" }),
            json!({ "max_version": 5.9, "max_operator": "lt" }),
            json!({ "max_version": "5.9", "max_operator": "before" }),
            json!({ "min_version": "4.0", "max_version": "5.9", "max_operator": "lt" }),
        ] {
            assert_eq!(clear(op.clone()), (0, false), "{op}");
        }
        assert_eq!(clear(json!({ "unfixed": 1 })), (1, true));
        assert_eq!(
            clear(json!({ "max_version": "4.0", "max_operator": "lt" })),
            (0, true)
        );
        for (impact, said) in [
            (json!([]), None),
            (
                json!({ "cvss3": { "severity": "none" }, "cvss": { "severity": "h" } }),
                Some("high"),
            ),
            (
                json!({ "cvss": { "score": "0.0", "severity": null } }),
                None,
            ),
            (json!({ "cvss3": { "severity": "NONE" } }), None),
        ] {
            assert_eq!(severity(&impact).as_deref(), said, "{impact}");
        }
        let offer = |v: Option<&str>, left| Offer {
            version: v.map(String::from),
            left,
        };
        assert_eq!(
            todo(Some(&offer(Some("7.2"), Some(0)))),
            "Update to 7.2, which has none known."
        );
        assert_eq!(
            todo(Some(&offer(Some("7.1.4"), Some(24)))),
            "Update to 7.1.4, which still has 24 known vulnerabilities."
        );
        assert_eq!(
            todo(Some(&offer(Some("7.1.4"), None))),
            "Update to 7.1.4.",
            "nobody answered: no promise"
        );
        assert_eq!(
            todo(Some(&offer(None, None))),
            "No update is offered on this site yet."
        );
        assert!(todo(None).contains("can't see WordPress updates"));
    }

    async fn feed_server() -> (String, Arc<AtomicUsize>) {
        let hits = Arc::new(AtomicUsize::new(0));
        let app = axum::Router::new()
            .route(
                "/{kind}/{slug}/",
                axum::routing::get(|State(h): State<Arc<AtomicUsize>>, Path((kind, slug)): Path<(String, String)>| async move {
                    h.fetch_add(1, AtOrd::SeqCst);
                    let data = match (kind.as_str(), slug.as_str()) {
                        ("plugin", "woocommerce") => json!({ "name": "WooCommerce", "latest": "1", "closed": 0, "vulnerability": [
                            { "name": "Woo < 10.3", "operator": { "max_version": "10.3.0", "max_operator": "lt", "unfixed": "0" }, "source": [] }] }),
                        ("core", version) => core_answer(version),
                        ("theme", _) => return axum::http::StatusCode::INTERNAL_SERVER_ERROR.into_response(),
                        _ => json!({ "name": null, "vulnerability": null }),
                    };
                    axum::Json(json!({ "error": 0, "data": data })).into_response()
                }),
            )
            .with_state(hits.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (url, hits)
    }
    use axum::response::IntoResponse;

    #[tokio::test]
    async fn a_scan_finds_vulnerabilities_abandoned_plugins_and_changed_files() {
        let (feed, hits) = feed_server().await;
        let home = tempfile::tempdir().unwrap();
        let opts = Options {
            keychain: Ok(keyring_core::mock::Store::new().unwrap()),
            feeds: Feeds {
                vulnerabilities: feed,
                ..Default::default()
            },
            ..Default::default()
        };
        let core = Core::start(home.path(), opts).await.unwrap();
        let site = TestSite::start().await;
        site.state().modified_core = vec!["wp-includes/version.php".into()];
        site.state().plugins.push(json!({ "plugin": "premium/premium.php", "name": "Premium", "version": "1.0", "active": true, "update": null }));
        let browser = |url: &str| {
            let url = url.to_string();
            tokio::spawn(async move { reqwest::get(url).await });
            Ok(())
        };
        let s = core.add_site_oauth(&site.url, browser).await.unwrap();
        let mut events = core.subscribe();
        let r = core.scan_security(s.id).await.unwrap();
        assert_eq!(r.vulnerabilities.len(), 2, "{r:?}");
        let w = &r.vulnerabilities[0];
        assert_eq!(
            (w.name.as_str(), w.installed.as_str(), w.count),
            ("WordPress", "7.1.3", 4)
        );
        assert_eq!(w.todo, "No update is offered on this site yet.");
        let list = core.wordpress_problems("7.1.3").await.unwrap();
        assert_eq!(list.len(), 4);
        let v = &r.vulnerabilities[1];
        assert_eq!(
            (v.kind.as_str(), v.name.as_str(), v.installed.as_str()),
            ("plugin", "WooCommerce", "10.2.0")
        );
        assert_eq!(v.fixed_in.as_deref(), Some("10.3.0"));
        assert_eq!(r.abandoned.len(), 1, "last released in 1970");
        assert_eq!(r.abandoned[0].name, "WooCommerce");
        let sums = r.checksums.as_ref().unwrap();
        assert_eq!(sums.checked, 3);
        assert_eq!(sums.not_verifiable, ["Premium"]);
        assert_eq!(sums.changed[0].name, "WordPress");
        assert_eq!(sums.changed[0].modified, ["wp-includes/version.php"]);
        assert_eq!(
            r.notes,
            ["WPVulnerability didn't answer for 1 of the things this site runs. Scan again later."]
        );
        assert!(matches!(events.recv().await, Ok(Changed::Security)));
        assert_eq!(core.security_reports().unwrap(), std::slice::from_ref(&r));

        // The answers are kept: a second scan asks again only for what failed.
        let before = hits.load(AtOrd::SeqCst);
        core.scan_all_security(false).await;
        assert_eq!(hits.load(AtOrd::SeqCst), before + 1);
        core.scan_all_security(true).await;
        assert_eq!(
            hits.load(AtOrd::SeqCst),
            before + 1,
            "scanned today already"
        );

        // Older Classic Monks: no checksums, and it says why.
        site.state().no_safe_tools = true;
        let s = core.sign_in_again_oauth(s.id, browser).await.unwrap();
        let r = core.scan_security(s.id).await.unwrap();
        assert!(r.checksums.is_none());
        assert!(r.notes.contains(
            &"Comparing files with WordPress.org needs a current WP Sites HQ plugin or Classic Monks Pro on the site.".to_string()
        ));
    }

    #[tokio::test]
    async fn wordpress_is_followed_from_an_offer_to_the_update_that_settles_it() {
        let (feed, _) = feed_server().await;
        let home = tempfile::tempdir().unwrap();
        let opts = Options {
            keychain: Ok(keyring_core::mock::Store::new().unwrap()),
            feeds: Feeds {
                vulnerabilities: feed,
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
        let wp = |r: &[Vulnerability]| {
            let w = r.iter().find(|v| v.kind == "wordpress")?;
            Some((w.installed.clone(), w.count, w.todo.clone()))
        };
        let open = || wp(&core.security_reports().unwrap()[0].vulnerabilities);
        site.state().core_update = Some("7.1.4".into());
        core.refresh_inventory(s.id).await.unwrap();
        core.scan_security(s.id).await.unwrap();
        let still = "Update to 7.1.4, which still has 2 known vulnerabilities.";
        assert_eq!(open(), Some(("7.1.3".into(), 4, still.into())));
        assert_eq!(
            core.alerts(false)
                .unwrap()
                .iter()
                .filter(|a| a.title.starts_with("WordPress"))
                .count(),
            1
        );

        // Updated: known at once from the answer about the offer, and the same alert.
        site.state().wp_version = "7.1.4".into();
        site.state().core_update = Some("7.2".into());
        core.refresh_inventory(s.id).await.unwrap();
        assert_eq!(open(), Some(("7.1.4".into(), 2, "Update to 7.2.".into())));
        core.scan_security(s.id).await.unwrap();
        assert_eq!(open().unwrap().2, "Update to 7.2, which has none known.");
        let a = core.alerts(false).unwrap();
        let a: Vec<_> = a
            .iter()
            .filter(|a| a.title.starts_with("WordPress"))
            .collect();
        assert_eq!(
            (a.len(), a[0].title.as_str()),
            (1, "WordPress 7.1.4 has 2 known vulnerabilities")
        );
        assert!(
            a[0].body.ends_with("Update to 7.2, which has none known."),
            "{}",
            a[0].body
        );

        // On 7.2 it is over, without waiting for a scan.
        site.state().wp_version = "7.2".into();
        site.state().core_update = None;
        core.refresh_inventory(s.id).await.unwrap();
        assert_eq!(open(), None);
        assert!(
            !core
                .alerts(false)
                .unwrap()
                .iter()
                .any(|a| a.title.starts_with("WordPress"))
        );
        let row: (i64, Option<String>) = core
            .db(|c| {
                c.query_row(
                    "SELECT count(*), max(gone_to) FROM security_found WHERE kind = 'wordpress'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
            })
            .unwrap();
        assert_eq!(row, (1, Some("7.2".into())), "one row all along");
    }

    #[tokio::test]
    async fn a_site_that_does_not_say_its_version_is_not_called_checked() {
        let (feed, _) = feed_server().await;
        let home = tempfile::tempdir().unwrap();
        let opts = Options {
            keychain: Ok(keyring_core::mock::Store::new().unwrap()),
            feeds: Feeds {
                vulnerabilities: feed,
                ..Default::default()
            },
            ..Default::default()
        };
        let core = Core::start(home.path(), opts).await.unwrap();
        let mut report = Report::default();
        let missed = core
            .look_up(&Inventory::default(), Mode::ClassicMonks, &mut report)
            .await;
        let kinds: Vec<&str> = missed.iter().map(|m| m.0.as_str()).collect();
        assert_eq!(kinds, ["wordpress", "plugin", "theme"]);
        assert_eq!(report.notes.len(), 3, "{:?}", report.notes);
    }
}
