// SPDX-License-Identifier: GPL-3.0-or-later
//! Updates that are checked: the home page and the pages a person picked are loaded
//! before and after a plugin, a theme or WordPress changes. When one breaks, a plugin
//! or theme is put back; WordPress isn't, and the person is told what broke.
//!
//! The site checks itself inside the update request (connector 1.1.0). What is here
//! looks from outside, which is the only check left when the site can't. Nothing is
//! called rolled back before the pages were loaded again, and nothing is called broken
//! because this computer went offline.

use std::time::Duration;

use serde_json::{Value, json};

use crate::Core;
use crate::connect::{Grant, SiteError, plain};
use crate::fleet::{Action, Inventory, Item, ItemState, JobItem, done_message, has_tool};
use crate::monitor::{now, public_host, slept};
use crate::net::{self, Retry};
use crate::security::version_cmp;
use crate::sites::{self, Site};

/// Most pages a person may add to the home page (the site's own limit too).
pub const MAX_PAGES: usize = 5;
const MAX_PATH: usize = 200;
/// How much of a page is read to look for a fatal error; one can stop it halfway down.
const PAGE_READ: usize = 1024 * 1024;
/// WordPress' page for a PHP fatal error (WP_Fatal_Error_Handler).
const CRITICAL_ERROR: &str = "There has been a critical error on this website";

const BAD_PATH: &str = "Write the part after the address, like /shop/.";
const OFFLINE: &str =
    "This computer is offline, so nothing was changed. Try again when it's back online.";

/// What a running change is doing, kept with it: a closed app says how far it got.
pub(crate) const STEP_BEFORE: &str = "Checking the pages before the change.";
const STEP_CHANGE: &str = "Making the change on the site.";
const STEP_AFTER: &str = "Checking the pages after the change.";
const STEP_BACK: &str = "Putting the earlier version back.";

/// A change under way when the app closed, until its site is looked at.
pub(crate) const INTERRUPTED: &str = "WP Sites HQ closed during this change, so it isn't known yet whether it finished. The site is looked at when it answers.";

/// What an update puts in place.
#[derive(Clone, Copy)]
enum Kind<'a> {
    Plugin(&'a str),
    Theme(&'a str),
    WordPress,
    /// A zip that replaces an installed copy.
    Zip,
}

impl Kind<'_> {
    fn word(self) -> &'static str {
        match self {
            Kind::Theme(_) => "theme",
            _ => "plugin",
        }
    }

    /// Where its code lives, as a line in the error log names it.
    fn folder(self) -> Option<String> {
        match self {
            Kind::Plugin(id) => Some(match id.split_once('/') {
                Some((folder, _)) => format!("plugins/{folder}/"),
                None => format!("plugins/{id}"),
            }),
            Kind::Theme(id) => Some(format!("themes/{id}/")),
            Kind::WordPress | Kind::Zip => None,
        }
    }

    fn item(self, inv: &Inventory) -> Option<&Item> {
        match self {
            Kind::Plugin(id) => inv.plugins.iter().find(|p| p.id == id),
            Kind::Theme(id) => inv.themes.iter().find(|t| t.id == id),
            Kind::WordPress | Kind::Zip => None,
        }
    }

    fn version(self, inv: &Inventory) -> Option<String> {
        match self {
            Kind::WordPress => inv.wordpress.clone(),
            k => k.item(inv).map(|i| i.version.clone()),
        }
    }

    /// What a person can still do while the site answers WP Sites HQ.
    fn way_out(self) -> &'static str {
        match self {
            Kind::Plugin(_) => " Turn it off under Plugins, or ask your host.",
            Kind::Theme(_) => " Use another theme under Themes, or ask your host.",
            Kind::WordPress => {
                " WP Sites HQ doesn't put WordPress back. Open the site, or ask your host to restore a backup."
            }
            Kind::Zip => {
                " A zip can't be undone from here. Turn it off, install the earlier zip again, or ask your host."
            }
        }
    }
}

/// What broke, in words for just after the change and for now.
#[derive(Debug, Clone, PartialEq)]
struct Break {
    /// None: the error log or the connection, not one page.
    path: Option<String>,
    who: String,
    then: String,
    now: String,
    /// The PHP error or the network's words, when there are any.
    reason: String,
}

impl Break {
    /// "/shop/ answered 500 after the update: <reason>."
    fn after(&self, change: &str) -> String {
        self.say(&format!("{} after the {change}", self.then))
    }

    /// "/shop/ now answers 500: <reason>."
    fn today(&self) -> String {
        self.say(&format!("now {}", self.now))
    }

    fn say(&self, what: &str) -> String {
        let reason = self.reason.trim().trim_end_matches('.');
        if reason.is_empty() {
            format!("{} {what}.", self.who)
        } else {
            format!("{} {what}: {reason}.", self.who)
        }
    }
}

/// "The home page answered 500" in the middle of a sentence.
fn mid(s: &str) -> String {
    match s.strip_prefix("The ") {
        Some(rest) => format!("the {rest}"),
        None => s.to_string(),
    }
}

/// One page, loaded until the answer is settled.
#[derive(Debug, PartialEq)]
enum Page {
    Works,
    /// 401, 403 or 429: the server is there, and says nothing about the page.
    Refused(u16),
    Broken(Break),
    /// This computer is offline.
    Offline,
}

/// The pages that worked before the change; only those can be broken by it.
struct Before {
    pages: Vec<String>,
    /// Weren't working already.
    left_out: Vec<String>,
    /// The site can load its own pages.
    inside: bool,
    /// The error log's size.
    mark: Value,
}

/// What the pages say after the change.
#[derive(Default)]
struct After {
    checked: Vec<String>,
    /// The server refused the check and the site couldn't look itself.
    unchecked: Vec<String>,
    broken: Option<Break>,
    offline: bool,
}

/// How a call that changes the site ended.
enum Sent {
    Answered(Value),
    /// The answer was lost, but the site runs another version now.
    Changed,
}

/// Connector 1.1.0: it knows the pages to check, keeps the earlier version, and refuses
/// an update to another version than the one a person reviewed.
fn new_connector(site: &Site) -> bool {
    site.capabilities["connector"]["version"]
        .as_str()
        .is_some_and(|v| version_cmp(v, "1.1.0").is_ge())
}

fn page_name(path: &str) -> &str {
    if path == "/" { "The home page" } else { path }
}

/// "The home page works.", "The home page and 2 more pages work."
fn pages_work(pages: &[String]) -> String {
    let more = pages.iter().filter(|p| *p != "/").count();
    let home = more < pages.len();
    match (home, more) {
        (true, 0) => "The home page works.".into(),
        (true, 1) => "The home page and 1 more page work.".into(),
        (true, n) => format!("The home page and {n} more pages work."),
        (false, _) => format!(
            "{} {}.",
            list(pages),
            if more == 1 { "works" } else { "work" }
        ),
    }
}

/// "/shop/", "/shop/ and /cart/", "/shop/, /cart/ and /checkout/".
fn list(paths: &[String]) -> String {
    let names: Vec<&str> = paths.iter().map(|p| page_name(p)).collect();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        Some((last, _)) => last.to_string(),
        None => String::new(),
    }
}

/// Where a page is, without its query guessed at: the site's address and the path.
fn address(site: &Site, path: &str) -> String {
    if path == "/" {
        site.url.clone()
    } else {
        format!("{}{path}", site.url)
    }
}

/// A path on the site itself, as the connector's `check_paths` takes it.
fn check_path(path: &str) -> Result<(), SiteError> {
    let plain_path = path
        .to_ascii_lowercase()
        .replace("%2e", ".")
        .replace("%2f", "/")
        .replace("%5c", "/");
    let ok = path.starts_with('/')
        && !path.starts_with("//")
        && path != "/"
        && path.chars().count() <= MAX_PATH
        && !path.contains("://")
        && !path
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '\\' | '#'))
        && !plain_path.split(['/', '?']).any(|s| s == "..");
    if ok { Ok(()) } else { Err(plain(BAD_PATH)) }
}

/// An answer that isn't a page: gone, or the site's own error.
fn verdict(path: &str, status: u16, fatal: bool) -> Page {
    let broken = |then: String, now: String| {
        Page::Broken(Break {
            path: Some(path.into()),
            who: page_name(path).into(),
            then,
            now,
            reason: String::new(),
        })
    };
    match status {
        500.. | 404 | 410 => broken(format!("answered {status}"), format!("answers {status}")),
        _ if fatal => broken(
            "showed a PHP fatal error".into(),
            "shows a PHP fatal error".into(),
        ),
        // Redirected in a circle.
        0 => broken("redirected in a loop".into(), "redirects in a loop".into()),
        401 | 403 | 429 => Page::Refused(status),
        _ => Page::Works,
    }
}

/// The site's own load of a page (`get-http-status`): None when it couldn't make one.
fn inside_verdict(path: &str, v: &Value) -> Option<Page> {
    let status = v["status"].as_u64().unwrap_or(0) as u16;
    if status == 0 || v["error"].is_string() {
        return None;
    }
    let fatal = v["fatal"].as_str();
    Some(match verdict(path, status, fatal.is_some()) {
        Page::Broken(b) => Page::Broken(Break {
            reason: fatal.unwrap_or_default().into(),
            ..b
        }),
        // The site answers itself: a password on it is no break.
        _ => Page::Works,
    })
}

fn is_fatal(line: &str) -> bool {
    line.contains("PHP Fatal error") || line.contains("PHP Parse error")
}

/// The plugin a PHP error comes from, when it names one the site has turned on.
pub(crate) fn blamed<'a>(text: &str, inv: &'a Inventory) -> Option<&'a Item> {
    let at = text.find("wp-content/plugins/")? + "wp-content/plugins/".len();
    let name = text[at..].split(['/', ' ', ':']).next()?;
    inv.plugins
        .iter()
        .find(|p| p.active && p.id.split('/').next() == Some(name))
}

/// A page that wasn't added, and why.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct NotAdded {
    pub path: String,
    pub why: String,
}

/// What saving a site's pages did.
#[derive(Debug, serde::Serialize)]
pub struct CheckPages {
    pub site: Site,
    pub not_added: Vec<NotAdded>,
}

impl Core {
    /// Save the pages to check around an update. Each new one is loaded first, and
    /// left out when it doesn't work.
    pub async fn set_check_pages(
        &self,
        id: i64,
        pages: &[String],
    ) -> Result<CheckPages, SiteError> {
        let site = self.site(id)?;
        let mut keep: Vec<String> = Vec::new();
        let mut not_added = Vec::new();
        for page in pages.iter().map(|p| p.trim()) {
            if keep.iter().any(|k| k == page) {
                continue;
            }
            if !site.check_pages.iter().any(|p| p == page) {
                let why = if check_path(page).is_err() {
                    Some(BAD_PATH.to_string())
                } else if keep.len() >= MAX_PAGES {
                    Some(format!(
                        "{page} wasn't added: {MAX_PAGES} pages is the most."
                    ))
                } else {
                    let load = self
                        .load_page(&site, &address(&site, page), PAGE_READ)
                        .await;
                    let status = load.status;
                    if !load.answered {
                        Some(format!("Couldn't load {page} just now. It wasn't added."))
                    } else {
                        match verdict(page, status, fatal_in(&load.head)) {
                            Page::Broken(b) => Some(format!("{page} {}. It wasn't added.", b.then)),
                            _ => None,
                        }
                    }
                };
                if let Some(why) = why {
                    not_added.push(NotAdded {
                        path: page.into(),
                        why,
                    });
                    continue;
                }
            }
            keep.push(page.into());
        }
        keep.truncate(MAX_PAGES);
        self.db(|c| sites::set_check_pages(c, id, &keep))?;
        self.notify();
        Ok(CheckPages {
            site: self.site(id)?,
            not_added,
        })
    }

    fn step(&self, item: i64, step: &str) {
        self.mark(item, ItemState::Running, step);
    }

    /// Load a page from this computer. No answer counts only after three tries, and
    /// never while this computer is offline.
    async fn page_from_here(&self, site: &Site, path: &str) -> Page {
        let mut waits = self.page_retry_after.iter();
        loop {
            let load = self.load_page(site, &address(site, path), PAGE_READ).await;
            // 503 is also WordPress' maintenance page, which goes away by itself.
            if load.answered && (load.status != 503 || waits.len() == 0) {
                self.heard(site.id, public_host(&site.url).is_some());
                return verdict(path, load.status, fatal_in(&load.head));
            }
            let online = load.answered || self.online(site, load.started).await;
            let Some(&wait) = waits.next() else {
                return if online {
                    Page::Broken(Break {
                        path: Some(path.into()),
                        who: page_name(path).into(),
                        then: "didn't load".into(),
                        now: "doesn't load".into(),
                        reason: load.said,
                    })
                } else {
                    Page::Offline
                };
            };
            if self.wait_awake(wait).await {
                // A try from before the computer slept says nothing about now.
                waits = self.page_retry_after.iter();
            }
        }
    }

    /// Wait; true when the computer slept in between.
    async fn wait_awake(&self, wait: Duration) -> bool {
        let before = now();
        tokio::time::sleep(wait).await;
        slept(before, now(), wait)
    }

    /// The site's own load of a page. None: it can't make one.
    async fn page_from_site(&self, site: &Site, path: &str) -> Result<Option<Page>, SiteError> {
        let args = if path == "/" {
            json!({})
        } else {
            json!({ "path": path })
        };
        let v = self
            .call_ability_inner(site.id, "get-http-status", args)
            .await?;
        Ok(inside_verdict(path, &v))
    }

    /// Find the pages that work now. `strict`: refuse when the home page doesn't, as
    /// nobody could tell whether an update broke it.
    async fn check_before(&self, site: &Site, strict: bool) -> Result<Before, SiteError> {
        let mut b = Before {
            pages: Vec::new(),
            left_out: Vec::new(),
            inside: has_tool(site, "get-http-status"),
            mark: Value::Null,
        };
        let paths = std::iter::once("/".to_string()).chain(site.check_pages.iter().cloned());
        for path in paths {
            let own = if b.inside {
                let own = self.page_from_site(site, &path).await?;
                // The host blocks the site's calls to itself: no use asking for each page.
                b.inside = own.is_some() || path != "/";
                own
            } else {
                None
            };
            let here = self.page_from_here(site, &path).await;
            if here == Page::Offline {
                return Err(plain(OFFLINE));
            }
            let refused = own.is_none() && matches!(here, Page::Refused(_));
            let why = match (own, here) {
                (Some(Page::Broken(b)), _) | (_, Page::Broken(b)) => Some(if b.reason.is_empty() {
                    format!("{} {}", mid(&b.who), b.then)
                } else {
                    b.reason
                }),
                (Some(Page::Works), _) | (_, Page::Works) => None,
                (_, Page::Refused(s)) => Some(format!(
                    "it refused this computer's check with {s}, and it can't load its own pages"
                )),
                _ => None,
            };
            match why {
                Some(why) if strict && path == "/" => {
                    return Err(plain(format!(
                        "Not updated: the site wasn't working before the update ({}), so WP Sites HQ couldn't tell whether the update broke it. Fix the site, then try again.",
                        why.trim_end_matches('.')
                    )));
                }
                // Refused, not broken: it is loaded again, and said when that shows nothing.
                Some(_) if strict && !refused => b.left_out.push(path),
                _ => b.pages.push(path),
            }
        }
        if has_tool(site, "get-error-log-since") {
            b.mark = self
                .call_ability_inner(site.id, "get-error-log-since", json!({}))
                .await?["offset"]
                .take();
        }
        Ok(b)
    }

    /// Load the same pages again, and stop at the first one that broke. `ask_site`: the
    /// site didn't check itself, so it loads them too (a cache can hide a break from
    /// here). `folder`: a new fatal error from there counts.
    async fn check_after(
        &self,
        site: &Site,
        before: &Before,
        ask_site: bool,
        folder: Option<&str>,
    ) -> After {
        let mut a = After::default();
        // As the site does: PHP may still run the old code for a moment.
        tokio::time::sleep(self.page_retry_after[0] / 5).await;
        for path in &before.pages {
            let here = self.page_from_here(site, path).await;
            let refused = matches!(here, Page::Refused(_));
            let own = if before.inside && here != Page::Offline && (ask_site || refused) {
                self.page_from_site(site, path).await.ok().flatten()
            } else {
                None
            };
            match (here, own) {
                (Page::Offline, _) => {
                    a.offline = true;
                    return a;
                }
                // The site sees the PHP error behind the page; this computer sees the page.
                (_, Some(Page::Broken(b))) => a.broken = Some(b),
                (Page::Broken(b), _) => a.broken = Some(self.with_reason(site, before, b).await),
                (Page::Works, _) | (_, Some(Page::Works)) => a.checked.push(path.clone()),
                _ => a.unchecked.push(path.clone()),
            }
            if a.broken.is_some() {
                return a;
            }
        }
        self.check_connection_after(site, before, folder, &mut a)
            .await;
        a
    }

    /// The site still answers WP Sites HQ, and its error log has no new fatal error
    /// from what changed.
    async fn check_connection_after(
        &self,
        site: &Site,
        before: &Before,
        folder: Option<&str>,
        a: &mut After,
    ) {
        let (tool, args) = if has_tool(site, "get-error-log-since") {
            ("get-error-log-since", json!({ "offset": before.mark }))
        } else if has_tool(site, "get-site-snapshot") {
            ("get-site-snapshot", json!({}))
        } else {
            return;
        };
        let mut waits = self.page_retry_after.iter();
        let log = loop {
            let started = std::time::Instant::now();
            let e = match self.call_ability_inner(site.id, tool, args.clone()).await {
                Ok(log) => break log,
                Err(e) => e,
            };
            let online = self.online(site, started).await;
            let Some(&wait) = waits.next() else {
                if online {
                    a.broken = Some(Break {
                        path: None,
                        who: "The site".into(),
                        then: "stopped answering WP Sites HQ".into(),
                        now: "doesn't answer WP Sites HQ".into(),
                        reason: e.to_string(),
                    });
                } else {
                    a.offline = true;
                }
                return;
            };
            if self.wait_awake(wait).await {
                waits = self.page_retry_after.iter();
            }
        };
        let Some(folder) = folder else { return };
        if let Some(line) = log_lines(&log).find(|l| is_fatal(l) && l.contains(folder)) {
            a.broken = Some(Break {
                path: None,
                who: "The error log".into(),
                then: "got a new fatal error".into(),
                now: "has a new fatal error".into(),
                reason: without_time(line).into(),
            });
        }
    }

    /// Ask the site what is behind a page this computer finds broken.
    async fn with_reason(&self, site: &Site, before: &Before, mut b: Break) -> Break {
        if !b.reason.is_empty() {
            return b;
        }
        if before.inside
            && let Some(path) = &b.path
            && let Ok(Some(Page::Broken(own))) = self.page_from_site(site, path).await
        {
            b.reason = own.reason;
        }
        if b.reason.is_empty()
            && !before.mark.is_null()
            && let Ok(log) = self
                .call_ability_inner(
                    site.id,
                    "get-error-log-since",
                    json!({ "offset": before.mark }),
                )
                .await
            && let Some(line) = log_lines(&log).find(|l| is_fatal(l))
        {
            b.reason = without_time(line).into();
        }
        b
    }

    /// What the site runs now, read again. None: it doesn't answer.
    async fn installed(&self, site: &Site, kind: Kind<'_>) -> Option<String> {
        let mut waits = self.page_retry_after.iter();
        loop {
            if let Ok(inv) = self.refresh_inventory_inner(site.id).await {
                return Some(kind.version(&inv).unwrap_or_default());
            }
            tokio::time::sleep(*waits.next()?).await;
        }
    }

    /// Send a change. A lost answer isn't a change that didn't happen, so the site is
    /// asked what it runs; whatever failed, the pages are looked at before anyone is told.
    async fn send_change(
        &self,
        site: &Site,
        before: &Before,
        kind: Kind<'_>,
        from: Option<&str>,
        tool: &str,
        args: Value,
    ) -> Result<Sent, SiteError> {
        let reply = self
            .mcp(
                site,
                Grant::Operator,
                "tools/call",
                json!({ "name": tool, "arguments": args }),
                Retry::Write,
            )
            .await;
        let (lost, e) = match reply {
            Ok(r) => match self.tool_output(site.id, r) {
                Ok(out) => return Ok(Sent::Answered(out)),
                Err(e @ SiteError::NeedsApproval { .. }) => return Err(e),
                // The site's own words: it knows what it did.
                Err(e) => (false, e),
            },
            Err(e @ (SiteError::SignInAgain | SiteError::NeedsApproval { .. })) => return Err(e),
            Err(e) => (true, e),
        };
        let runs = self.installed(site, kind).await;
        if lost && runs.is_some() && from.is_some() && runs.as_deref() != from {
            return Ok(Sent::Changed);
        }
        let a = self.check_after(site, before, true, None).await;
        let e = end(&e.to_string());
        let state = match runs.as_deref() {
            _ if matches!(kind, Kind::Zip) => String::new(),
            None => {
                " The site doesn't say what it runs now, so it isn't known whether the change was made.".into()
            }
            Some("") => format!(" No version of the {} is installed now.", kind.word()),
            Some(v) if from != Some(v) => format!(" {v} is installed now."),
            Some(v) if lost => format!(" {v} is still installed."),
            Some(_) => String::new(),
        };
        if let Some(b) = a.broken {
            return Err(SiteError::Broken(format!(
                "{e}{state} {}{}",
                b.today(),
                if runs.is_some() {
                    kind.way_out()
                } else {
                    " Ask your host."
                }
            )));
        }
        // Said as the site said it, when nothing else is to say.
        let pages = if state.is_empty() || a.checked.is_empty() {
            String::new()
        } else {
            format!(" {}", pages_work(&a.checked))
        };
        Err(plain(format!("{e}{state}{pages}")))
    }

    /// Whether this update may run, by what the site offers now, and the version to ask for.
    fn may_update(
        &self,
        site: &Site,
        item: &JobItem,
        kind: Kind<'_>,
        inv: &Inventory,
    ) -> Result<Option<String>, SiteError> {
        let to = item.to_version.as_deref();
        let offered = match kind {
            Kind::WordPress => inv.wordpress_update.as_deref(),
            k => k.item(inv).and_then(|i| i.update.as_deref()),
        };
        // Offered nothing it says: only a site that keeps to the planned version can be asked for it.
        let version = offered.or(to.filter(|_| keeps_to_version(site, kind)));
        if let Some(held) = self.held(site.id, &item.action, version)? {
            return Err(SiteError::Held(held.not_run()));
        }
        match (offered, to) {
            (Some(offered), Some(to)) if offered != to => Err(other_version(offered, to)),
            _ => Ok(to.or(offered).map(String::from)),
        }
    }

    /// Update a plugin, a theme or WordPress, or replace one with a zip, and check the
    /// site before and after. The only way an update runs.
    pub(crate) async fn update_safely(
        &self,
        site: &Site,
        item: &JobItem,
    ) -> Result<String, SiteError> {
        let kind = match &item.action {
            Action::UpdatePlugin { plugin } => Kind::Plugin(plugin),
            Action::UpdateTheme { theme } => Kind::Theme(theme),
            Action::UpdateCore => Kind::WordPress,
            _ => Kind::Zip,
        };
        let new = new_connector(site);
        self.step(item.id, STEP_BEFORE);
        let inv = self.refresh_inventory_inner(site.id).await?;
        let from = kind.version(&inv).filter(|v| !v.is_empty());
        self.may_update(site, item, kind, &inv)?;
        let before = self.check_before(site, true).await?;
        // Asked again, last thing before the change: checking the pages can take minutes, in
        // which a person can add a rule. A site that installs whatever is newest is read again.
        let to = if matches!(kind, Kind::Zip) || keeps_to_version(site, kind) {
            self.may_update(site, item, kind, &inv)?
        } else {
            let now = self.refresh_inventory_inner(site.id).await?;
            self.may_update(site, item, kind, &now)?
        };
        let to = to.as_deref();
        self.step(item.id, STEP_CHANGE);

        let sent = if let Action::InstallZip {
            file,
            name,
            kind: what,
            activate,
            overwrite,
        } = &item.action
        {
            match self
                .install_zip(site.id, file, name, what, *activate, *overwrite)
                .await
            {
                Ok(out) => Sent::Answered(out),
                Err(e) => {
                    let a = self.check_after(site, &before, true, None).await;
                    return Err(match a.broken {
                        Some(b) => SiteError::Broken(format!(
                            "{} {}{}",
                            end(&e.to_string()),
                            b.today(),
                            kind.way_out()
                        )),
                        None => e,
                    });
                }
            }
        } else {
            let (tool, args) = update_call(site, kind, &before, to);
            self.send_change(site, &before, kind, from.as_deref(), tool, args)
                .await?
        };
        let out = match sent {
            Sent::Answered(out) => out,
            Sent::Changed => Value::Null,
        };
        self.step(item.id, STEP_AFTER);

        // The site found a break itself and put the earlier version back.
        if out["rolled_back"] == true {
            let back = version_in(&out["previous_version"])
                .or(from)
                .unwrap_or_default();
            let b = Break {
                path: out["failed_path"]
                    .as_str()
                    .filter(|p| before.pages.iter().any(|x| x == p))
                    .map(String::from),
                who: String::new(),
                then: String::new(),
                now: String::new(),
                reason: String::new(),
            };
            let why = end(out["reason"]
                .as_str()
                .unwrap_or("The update broke the site."));
            let off = out["message"]
                .as_str()
                .is_some_and(|m| m.contains("utomatic updates"));
            return Err(self
                .verify_back(site, &before, kind, &back, &b, &why, off)
                .await);
        }
        if out["updated"] == false {
            return Err(match (out["offered"].as_str(), to) {
                (Some(offered), Some(to)) => other_version(offered, to),
                _ => plain(done_message(&out)),
            });
        }

        // Which version is there now, when it isn't the one that was planned (older connectors).
        let runs = version_in(&out["version"]).or_else(|| to.map(String::from));
        if let (Some(runs), Some(to)) = (&runs, to)
            && runs != to
        {
            let _ = self.db(|c| {
                c.execute(
                    "UPDATE job_items SET to_version = ?2 WHERE id = ?1",
                    rusqlite::params![item.id, runs],
                )
            });
        }
        let folder = match kind {
            Kind::Zip => out["slug"].as_str().map(|s| match &item.action {
                Action::InstallZip { kind, .. } if kind == "theme" => format!("themes/{s}/"),
                _ => format!("plugins/{s}/"),
            }),
            k => k.folder(),
        };
        let a = self
            .check_after(site, &before, out["checked"] != true, folder.as_deref())
            .await;
        let done = match (&item.action, kind) {
            (Action::InstallZip { name, .. }, _) => crate::packages::installed_message(&out, name),
            _ => "Updated.".to_string(),
        };
        if a.offline {
            return if out["checked"] == true {
                Ok(format!(
                    "{done} The site checked its own pages. This computer went offline, so they weren't checked from here."
                ))
            } else {
                Err(plain(format!(
                    "{done} This computer went offline before the pages could be checked. Open the site to see whether it works."
                )))
            };
        }
        if let Some(b) = a.broken {
            return Err(match kind {
                Kind::Plugin(_) | Kind::Theme(_) => {
                    let from = version_in(&out["previous_version"]).or(from);
                    self.put_back(site, item, &before, kind, from, &b, &inv)
                        .await
                }
                Kind::WordPress => {
                    let who = blamed(&b.reason, &inv)
                        .map(|p| format!(" The error comes from {}.", p.name))
                        .unwrap_or_default();
                    SiteError::Broken(format!(
                        "WordPress {} is installed, but {}{who}{}",
                        runs.unwrap_or_default(),
                        mid(&b.today()),
                        kind.way_out()
                    ))
                }
                Kind::Zip => {
                    SiteError::Broken(format!("{done} But {}{}", mid(&b.today()), kind.way_out()))
                }
            });
        }
        // Turned off by the update itself (the site says why).
        if out["active"] == false && kind.item(&inv).is_some_and(|i| i.active) {
            return Err(plain(done_message(&out)));
        }
        let mut say = vec![done];
        if has_tool(site, "get-http-status") && !before.inside {
            say.push("Checked from this computer only: the site can't load its own pages.".into());
        } else if !a.checked.is_empty() {
            say.push(pages_work(&a.checked));
        }
        if !before.left_out.is_empty() {
            let one = before.left_out.len() == 1;
            say.push(format!(
                "{} {} working before the update, so {} checked.",
                list(&before.left_out),
                if one { "wasn't" } else { "weren't" },
                if one { "it wasn't" } else { "they weren't" },
            ));
        }
        if !a.unchecked.is_empty() {
            say.push(format!(
                "The server refused to show {} to this computer, so what the update did there isn't known.",
                mid(&list(&a.unchecked))
            ));
        }
        if !new && matches!(kind, Kind::Plugin(_) | Kind::Theme(_)) {
            say.push(format!(
                "Update {} on this site: the older version can't check every page or keep the earlier version.",
                site.capabilities["plugin"]["name"]
                    .as_str()
                    .unwrap_or("Classic Monks")
            ));
        }
        Ok(say.join(" "))
    }

    /// Put the version from before the update back, then look at the pages again.
    #[allow(clippy::too_many_arguments)]
    async fn put_back(
        &self,
        site: &Site,
        item: &JobItem,
        before: &Before,
        kind: Kind<'_>,
        from: Option<String>,
        b: &Break,
        inv: &Inventory,
    ) -> SiteError {
        let why = b.after("update");
        let from = from.unwrap_or_default();
        let auto = kind.item(inv).and_then(|i| i.auto_update) == Some(true);
        let new = new_connector(site);
        let id = match kind {
            Kind::Plugin(id) | Kind::Theme(id) => id,
            _ => "",
        };
        let reason: String = format!("Safe update from WP Sites HQ: {why}")
            .chars()
            .take(500)
            .collect();
        let (tool, args) = if new && has_tool(site, "restore-previous-version") {
            (
                "restore-previous-version",
                json!({ "type": kind.word(), "id": id, "version": from, "reason": reason }),
            )
        } else if matches!(kind, Kind::Plugin(_)) && has_tool(site, "rollback-plugin") {
            (
                "rollback-plugin",
                json!({ "plugin": id, "version": from, "note": reason }),
            )
        } else {
            return SiteError::Broken(format!(
                "Updated, but {} This site's connection can't put {from} back.{}",
                mid(&why),
                kind.way_out()
            ));
        };
        self.step(item.id, STEP_BACK);
        let sent = self.call_ability_inner(site.id, tool, args).await;
        // Otherwise WordPress installs the broken version again tonight. The new connector does it itself.
        let mut off = sent
            .as_ref()
            .is_ok_and(|out| out["auto_update_turned_off"] == true);
        if let Err(e) = sent {
            // The answer may be lost, not the change: the site says what it runs.
            match self.installed(site, kind).await {
                Some(v) if v == from => {}
                Some(v) => {
                    let runs = if v.is_empty() {
                        format!("no version of the {} is installed now", kind.word())
                    } else {
                        format!("{v} is still installed")
                    };
                    return SiteError::Broken(format!(
                        "Updated, but {} Putting {from} back failed ({}), so {runs}.{}",
                        mid(&why),
                        e.to_string().trim_end_matches('.'),
                        kind.way_out()
                    ));
                }
                None => {
                    let copy = if new {
                        " The old copy is in wp-content on the server."
                    } else {
                        ""
                    };
                    let word = kind.word();
                    return SiteError::Broken(format!(
                        "Updated, but the site no longer answers WP Sites HQ, so {from} couldn't be put back.{copy} Ask your host, or rename the {word}'s folder to turn it off. {why}"
                    ));
                }
            }
        }
        if auto && !new && has_tool(site, "set-plugin-auto-update") {
            off = self
                .call_ability_inner(
                    site.id,
                    "set-plugin-auto-update",
                    json!({ "plugin_file": id, "enabled": false }),
                )
                .await
                .is_ok();
        }
        self.verify_back(site, before, kind, &from, b, &why, off)
            .await
    }

    /// The earlier version is back, says the site: only the pages decide whether that helped.
    #[allow(clippy::too_many_arguments)]
    async fn verify_back(
        &self,
        site: &Site,
        before: &Before,
        kind: Kind<'_>,
        version: &str,
        b: &Break,
        why: &str,
        auto_off: bool,
    ) -> SiteError {
        let a = self.check_after(site, before, true, None).await;
        let auto = if auto_off {
            " Automatic updates for it were turned off."
        } else {
            ""
        };
        if let Some(still) = a.broken {
            return SiteError::Broken(format!(
                "{version} was put back, but {} The update was undone because {}{auto}{}",
                mid(&still.today()),
                mid(why),
                kind.way_out()
            ));
        }
        let looked = match &b.path {
            Some(p) => a.checked.contains(p),
            None => !a.checked.is_empty(),
        };
        if a.offline || !looked {
            let but = if a.offline {
                "this computer went offline before the pages could be checked again"
            } else {
                "the server refused to show the page to this computer, so it couldn't be checked again"
            };
            return plain(format!(
                "{version} was put back, but {but}. Open the site to see whether it works. {why}{auto}"
            ));
        }
        SiteError::RolledBack(format!("Rolled back to {version}. {why}{auto}"))
    }

    /// Put an earlier version back because a person asked, and look at the pages after.
    pub(crate) async fn roll_back(&self, site: &Site, item: &JobItem) -> Result<String, SiteError> {
        let (kind, version) = match &item.action {
            Action::RollbackTheme { theme, version } => (Kind::Theme(theme), version),
            Action::RollbackPlugin { plugin, version } => (Kind::Plugin(plugin), version),
            _ => return Err(plain("That isn't a rollback.")),
        };
        self.step(item.id, STEP_BEFORE);
        let inv = self.refresh_inventory_inner(site.id).await?;
        let from = kind.version(&inv);
        // Going back is often the way to mend a page, so a broken one doesn't stop it.
        let before = self.check_before(site, false).await?;
        self.step(item.id, STEP_CHANGE);
        let (tool, args) = item.action.classic_monks();
        let sent = self
            .send_change(site, &before, kind, from.as_deref(), tool, args)
            .await?;
        self.step(item.id, STEP_AFTER);
        let a = self.check_after(site, &before, true, None).await;
        if let Some(b) = a.broken {
            return Err(SiteError::Broken(format!(
                "{version} was put back, but {}{}",
                mid(&b.today()),
                kind.way_out()
            )));
        }
        let done = match sent {
            Sent::Answered(out) => done_message(&out),
            Sent::Changed => format!("{version} was put back."),
        };
        if a.offline || a.checked.is_empty() {
            return Ok(format!(
                "{done} The pages couldn't be checked afterwards. Open the site to see whether it works."
            ));
        }
        Ok(format!("{done} {}", pages_work(&a.checked)))
    }

    /// Changes the app was in the middle of when it closed: look at each site and say what
    /// is known. One whose site doesn't answer is looked at again on the next round.
    pub(crate) async fn explain_interrupted(&self) {
        let left: Vec<(i64, i64)> = self
            .db(|c| {
                c.prepare(
                    "SELECT job_id, id FROM job_items WHERE state = 'failed' AND message = ?1 AND site_id IS NOT NULL",
                )?
                .query_map([INTERRUPTED], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect()
            })
            .unwrap_or_default();
        for (job, id) in left {
            let Ok(job) = self.job(job) else { continue };
            let Some(item) = job.items.iter().find(|i| i.id == id) else {
                continue;
            };
            let Some(site) = item.site_id.and_then(|s| self.site(s).ok()) else {
                continue;
            };
            let lock = self.site_lock(site.id);
            let _one = lock.lock().await;
            if let Some(known) = self.what_is_known(&site, item).await {
                self.mark(item.id, ItemState::Failed, &known);
                self.record(
                    job.runner(),
                    item.site_id,
                    &item.label,
                    crate::activity::Outcome::Failed,
                    &known,
                );
            }
        }
        self.problems_changed();
    }

    async fn what_is_known(&self, site: &Site, item: &JobItem) -> Option<String> {
        let kind = match &item.action {
            Action::UpdatePlugin { plugin } | Action::RollbackPlugin { plugin, .. } => {
                Some(Kind::Plugin(plugin))
            }
            Action::UpdateTheme { theme } | Action::RollbackTheme { theme, .. } => {
                Some(Kind::Theme(theme))
            }
            Action::UpdateCore => Some(Kind::WordPress),
            Action::ActivatePlugin { plugin }
            | Action::DeactivatePlugin { plugin }
            | Action::DeletePlugin { plugin }
            | Action::AutoUpdatePlugin { plugin, .. } => Some(Kind::Plugin(plugin)),
            Action::ActivateTheme { theme } | Action::DeleteTheme { theme } => {
                Some(Kind::Theme(theme))
            }
            _ => None,
        };
        let inv = self.refresh_inventory_inner(site.id).await.ok();
        let mut checked = Vec::new();
        let mut broken = None;
        for path in std::iter::once("/".to_string()).chain(site.check_pages.iter().cloned()) {
            match self.page_from_here(site, &path).await {
                Page::Offline => return None,
                Page::Works => checked.push(path),
                Page::Refused(_) => {}
                Page::Broken(b) => {
                    broken = Some(b);
                    break;
                }
            }
        }
        // It answers nothing, and no page says why: look again later.
        if inv.is_none() && broken.is_none() {
            return None;
        }
        let version = kind.zip(inv.as_ref()).and_then(|(k, i)| k.version(i));
        let now = kind.zip(inv.as_ref()).map(|(k, i)| k.item(i));
        let runs = match (&version, &item.to_version, &item.from_version) {
            _ if matches!(
                item.action,
                Action::ActivatePlugin { .. }
                    | Action::DeactivatePlugin { .. }
                    | Action::ActivateTheme { .. }
            ) && matches!(now, Some(Some(_))) =>
            {
                if now.flatten().is_some_and(|i| i.active) {
                    "It is turned on now.".into()
                } else {
                    "It is turned off now.".into()
                }
            }
            _ if matches!(now, Some(None)) && !matches!(kind, Some(Kind::WordPress)) => {
                "It isn't installed now.".into()
            }
            (Some(v), Some(to), _) if v == to => format!("{v} is installed now."),
            (Some(v), _, Some(from)) if v == from => format!("{v} is still installed."),
            (Some(v), ..) => format!("{v} is installed now."),
            _ => "It isn't known whether it finished.".into(),
        };
        let pages = match broken {
            Some(b) => {
                // Nobody was there when it happened: it is in Alerts.
                self.broke(item.id);
                let kept = kind
                    .zip(inv.as_ref())
                    .and_then(|(k, i)| k.item(i)?.kept_version.clone());
                let out = match (kept, kind) {
                    (Some(v), Some(Kind::Theme(_))) => format!(" Roll back to {v} under Themes."),
                    (Some(v), _) => format!(" Roll back to {v} under Plugins."),
                    (None, Some(k)) => k.way_out().into(),
                    (None, None) => " Open the site, or ask your host.".into(),
                };
                format!(" {}{out}", b.today())
            }
            None if checked.is_empty() => String::new(),
            None => format!(" {}", pages_work(&checked)),
        };
        Some(format!(
            "WP Sites HQ closed during this change. {runs}{pages}"
        ))
    }
}

/// It installs the version it is told to, or nothing.
fn keeps_to_version(site: &Site, kind: Kind<'_>) -> bool {
    match kind {
        Kind::WordPress => site.capabilities["connector"]["version"].is_string(),
        _ => new_connector(site),
    }
}

/// The update tool and what it's told, as much as the site's connector understands.
fn update_call(
    site: &Site,
    kind: Kind<'_>,
    before: &Before,
    to: Option<&str>,
) -> (&'static str, Value) {
    let new = new_connector(site);
    let (tool, mut args) = match kind {
        Kind::Plugin(id) => ("update-plugin", json!({ "plugin_file": id })),
        Kind::Theme(id) => ("update-theme", json!({ "stylesheet": id })),
        Kind::WordPress | Kind::Zip => {
            // Classic Monks from before the shared connector may not know `version`.
            let args = match to {
                Some(v) if keeps_to_version(site, Kind::WordPress) => {
                    json!({ "version": v })
                }
                _ => json!({}),
            };
            return ("update-core", args);
        }
    };
    if new || (matches!(kind, Kind::Plugin(_)) && has_tool(site, "get-http-status")) {
        args["safe"] = true.into();
    }
    if new {
        let extra: Vec<&String> = before.pages.iter().filter(|p| *p != "/").collect();
        args["check_paths"] = json!(extra);
        if let Some(to) = to {
            args["expect_version"] = to.into();
        }
    }
    (tool, args)
}

fn other_version(offered: &str, planned: &str) -> SiteError {
    plain(format!(
        "Version {offered} is offered now, not {planned}. Check the list and run it again."
    ))
}

fn version_in(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty()).map(String::from)
}

/// A log line without the time PHP puts in front: "[26-Dec-2026 16:27:10 UTC] PHP Fatal error: ...".
fn without_time(line: &str) -> &str {
    let line = line.trim();
    line.strip_prefix('[')
        .and_then(|l| l.split_once("] "))
        .map_or(line, |(_, said)| said.trim_start())
}

fn log_lines(log: &Value) -> impl Iterator<Item = &str> {
    log["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}

/// A PHP error printed into the page, or WordPress' own words for one.
fn fatal_in(page: &[u8]) -> bool {
    net::php_fatal(page) || String::from_utf8_lossy(page).contains(CRITICAL_ERROR)
}

/// One sentence, with its full stop.
fn end(s: &str) -> String {
    let s = s.trim();
    if s.ends_with(['.', '!', '?']) {
        s.to_string()
    } else {
        format!("{s}.")
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::Options;
    use crate::fleet::{Change, Job};
    use crate::security::Feeds;
    use crate::testsite::TestSite;
    use std::sync::Arc;

    pub(crate) const WOO: &str = "woocommerce/woocommerce.php";
    pub(crate) const THEME: &str = "twentytwentyfive";
    pub(crate) const BOOM: &str =
        "PHP Fatal error: boom in ABSPATH/wp-content/plugins/woocommerce/shop.php on line 9";

    /// Sites with a /shop/ and a /cart/, an update waiting for each kind, and a host that
    /// says whether this computer is online.
    pub(crate) struct World {
        _home: tempfile::TempDir,
        pub core: Arc<Core>,
        pub online: TestSite,
        pub sites: Vec<(TestSite, i64)>,
        /// What the update rules take the time to be.
        pub clock: Arc<std::sync::Mutex<jiff::Zoned>>,
    }

    fn browser(url: &str) -> std::io::Result<()> {
        let url = url.to_string();
        tokio::spawn(async move { reqwest::get(url).await });
        Ok(())
    }

    impl World {
        pub async fn new(count: usize) -> Self {
            Self::with(count, |_| {}).await
        }

        pub async fn with(count: usize, prepare: fn(&TestSite)) -> Self {
            let home = tempfile::tempdir().unwrap();
            let online = TestSite::start().await;
            let (clock, set) = crate::rules::Clock::fake(&jiff::Zoned::now().to_string());
            let opts = Options {
                clock,
                keychain: Ok(keyring_core::mock::Store::new().unwrap()),
                feeds: Feeds {
                    online: vec![online.url.clone()],
                    wordpress_org: online.url.clone(),
                    ..Default::default()
                },
                ..Default::default()
            };
            let core = Core::start(home.path(), opts).await.unwrap();
            let mut sites = Vec::new();
            for n in 0..count {
                let site = TestSite::start().await;
                {
                    let mut s = site.state();
                    for page in ["/shop/", "/cart/"] {
                        s.pages.insert(page.into(), (200, String::new()));
                    }
                    s.themes[0]["update"] = json!("1.3");
                    s.core_update = Some("7.2".into());
                }
                prepare(&site);
                let s = core.add_site_oauth(&site.url, browser).await.unwrap();
                let set = core
                    .set_check_pages(s.id, &["/shop/".into(), "/cart/".into()])
                    .await
                    .unwrap();
                assert_eq!(set.not_added, []);
                core.db(|c| {
                    c.execute(
                        "UPDATE sites SET name = ?2 WHERE id = ?1",
                        rusqlite::params![s.id, format!("Site {}", n + 1)],
                    )
                })
                .unwrap();
                core.refresh_inventory(s.id).await.unwrap();
                sites.push((site, s.id));
            }
            World {
                _home: home,
                core,
                online,
                sites,
                clock: set,
            }
        }

        pub fn site(&self) -> &TestSite {
            &self.sites[0].0
        }

        pub fn id(&self) -> i64 {
            self.sites[0].1
        }

        pub async fn run(&self, changes: Vec<(i64, Action)>) -> Job {
            let changes = changes
                .into_iter()
                .map(|(site_id, action)| Change { site_id, action })
                .collect();
            let job = self.core.start_job("Test", changes).await.unwrap();
            self.wait(job.id).await
        }

        pub async fn wait(&self, id: i64) -> Job {
            for _ in 0..1500 {
                let j = self.core.job(id).unwrap();
                if j.finished_at.is_some() {
                    return j;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("the job didn't finish");
        }

        pub async fn one(&self, action: Action) -> (ItemState, String) {
            let i = self.run(vec![(self.id(), action)]).await.items.remove(0);
            (i.state, i.message)
        }

        pub fn called(&self, tool: &str) -> Vec<Value> {
            let s = self.site().state();
            s.calls
                .iter()
                .filter(|(t, _)| t == tool)
                .map(|(_, a)| a.clone())
                .collect()
        }

        /// A change as a closed app leaves it.
        pub fn left(&self, action: &Action, from: &str, to: &str, step: &str) -> i64 {
            self.core
                .db(|c| {
                    c.execute("INSERT INTO jobs (title) VALUES ('left')", [])?;
                    let job = c.last_insert_rowid();
                    for state in ["running", "waiting"] {
                        c.execute(
                            "INSERT INTO job_items (job_id, site_id, site_name, action, label, from_version, to_version, state, message)
                             VALUES (?1, ?2, 'x', ?3, 'Update', ?4, ?5, ?6, iif(?6 = 'running', ?7, ''))",
                            rusqlite::params![
                                job,
                                self.id(),
                                serde_json::to_string(action).unwrap(),
                                from,
                                to,
                                state,
                                step
                            ],
                        )?;
                    }
                    Ok(job)
                })
                .unwrap()
        }
    }

    pub(crate) fn plugin() -> Action {
        Action::UpdatePlugin { plugin: WOO.into() }
    }

    pub(crate) fn theme() -> Action {
        Action::UpdateTheme {
            theme: THEME.into(),
        }
    }

    #[tokio::test]
    async fn a_good_update_says_what_was_checked() {
        let w = World::new(1).await;
        for action in [plugin(), theme(), Action::UpdateCore] {
            assert_eq!(
                w.one(action).await,
                (
                    ItemState::Done,
                    "Updated. The home page and 2 more pages work.".into()
                )
            );
        }
        let sent = &w.called("update-plugin")[0];
        assert_eq!(
            *sent,
            json!({ "plugin_file": WOO, "safe": true, "check_paths": ["/shop/", "/cart/"], "expect_version": "10.3.0" })
        );
        assert_eq!(
            w.called("update-theme")[0],
            json!({ "stylesheet": THEME, "safe": true, "check_paths": ["/shop/", "/cart/"], "expect_version": "1.3" })
        );
        assert_eq!(w.called("update-core")[0], json!({ "version": "7.2" }));
    }

    /// Every way a listed page can break, for a plugin and a theme: put back, and only
    /// called so once the page was loaded again.
    #[tokio::test]
    async fn a_plugin_or_theme_that_breaks_a_page_is_put_back() {
        let w = World::new(1).await;
        for (status, fatal, says) in [
            (
                500,
                BOOM,
                format!("/shop/ answered 500 after the update: {BOOM}."),
            ),
            (404, "", "/shop/ answered 404 after the update.".into()),
            (410, "", "/shop/ answered 410 after the update.".into()),
            (
                200,
                BOOM,
                format!("/shop/ showed a PHP fatal error after the update: {BOOM}."),
            ),
            (0, "", "/shop/ didn't load after the update: ".into()),
        ] {
            for (action, back) in [(plugin(), "10.2.0"), (theme(), "1.2")] {
                w.site().state().update_breaks = Some(("/shop/", status, fatal));
                w.core.refresh_inventory(w.id()).await.unwrap();
                let (state, message) = w.one(action).await;
                assert_eq!(state, ItemState::RolledBack, "{status}: {message}");
                assert!(
                    message.starts_with(&format!("Rolled back to {back}. {says}")),
                    "{message}"
                );
                let s = w.site().state();
                assert_eq!(s.plugins[0]["version"], "10.2.0");
                assert_eq!(s.themes[0]["version"], "1.2");
            }
        }
    }

    #[tokio::test]
    async fn automatic_updates_turned_off_are_said() {
        let w = World::with(1, |s| {
            s.state().plugins[0]["auto_update"] = json!(true);
            s.state().update_breaks = Some(("/shop/", 500, BOOM));
        })
        .await;
        let (_, message) = w.one(plugin()).await;
        assert!(
            message.ends_with("Automatic updates for it were turned off."),
            "{message}"
        );
        assert_eq!(w.site().state().plugins[0]["auto_update"], false);
    }

    /// Attack: "rolled back" without the page working again.
    #[tokio::test]
    async fn nothing_is_called_rolled_back_while_the_page_is_still_broken() {
        for site_does_it in [false, true] {
            let w = World::with(1, |s| {
                let mut s = s.state();
                s.put_back_is_no_help = true;
                s.update_breaks = Some(("/shop/", 500, BOOM));
            })
            .await;
            if site_does_it {
                // The site says rolled_back itself, and the page breaks all the same.
                let mut s = w.site().state();
                s.update_fatals = true;
                s.update_breaks = None;
                s.breaks_when_rolled_back = Some(("/shop/", 500, BOOM));
            }
            let job = w.run(vec![(w.id(), plugin()), (w.id(), theme())]).await;
            assert_eq!(job.items[0].state, ItemState::Failed);
            let m = &job.items[0].message;
            assert!(
                m.starts_with("10.2.0 was put back, but /shop/ now answers 500: "),
                "{m}"
            );
            assert!(
                m.ends_with("Turn it off under Plugins, or ask your host."),
                "{m}"
            );
            assert_eq!(
                (job.items[1].state, job.items[1].message.as_str()),
                (
                    ItemState::Skipped,
                    "Not run: an earlier change broke this site."
                )
            );
            assert!(w.called("update-theme").is_empty());
        }
    }

    /// Attack: the site says it put the old version back, and this computer can't check.
    #[tokio::test]
    async fn a_put_back_nobody_could_check_is_not_called_rolled_back() {
        let w = World::new(1).await;
        {
            let mut s = w.site().state();
            s.update_fatals = true;
            s.breaks_when_rolled_back = Some(("/", 0, ""));
        }
        w.online.state().home_status = 0;
        let (state, message) = w.one(plugin()).await;
        assert_eq!(state, ItemState::Failed);
        assert!(
            message.starts_with("10.2.0 was put back, but this computer went offline before the pages could be checked again. Open the site to see whether it works."),
            "{message}"
        );
    }

    /// Attack: putting it back fails, or the site stops answering.
    #[tokio::test]
    async fn a_broken_site_that_cannot_be_put_back_says_what_and_how_out() {
        let w = World::with(1, |s| {
            s.state().update_breaks = Some(("/shop/", 500, BOOM));
        })
        .await;
        w.site().state().fail_tool = Some("restore-previous-version".into());
        let (state, m) = w.one(plugin()).await;
        assert_eq!(state, ItemState::Failed);
        assert_eq!(
            m,
            format!(
                "Updated, but /shop/ answered 500 after the update: {BOOM}. Putting 10.2.0 back failed (The update could not be installed), so 10.3.0 is still installed. Turn it off under Plugins, or ask your host."
            )
        );

        // The site no longer answers WP Sites HQ; its pages do.
        for action in [plugin(), theme()] {
            let w = World::new(1).await;
            let (tool, back, word) = match &action {
                Action::UpdatePlugin { .. } => ("update-plugin", "10.2.0", "plugin"),
                _ => ("update-theme", "1.2", "theme"),
            };
            w.site().state().mcp_gone_after = Some(tool.into());
            let (state, m) = w.one(action).await;
            assert_eq!(state, ItemState::Failed);
            assert!(
                m.starts_with(&format!("Updated, but the site no longer answers WP Sites HQ, so {back} couldn't be put back. The old copy is in wp-content on the server. Ask your host, or rename the {word}'s folder to turn it off.")),
                "{m}"
            );
        }
    }

    /// Attack: the answer to the update, or to the put-back, never arrives.
    #[tokio::test]
    async fn a_lost_answer_is_settled_by_looking_at_the_site() {
        let w = World::new(1).await;
        w.site().state().lose_answer = Some("update-plugin".into());
        assert_eq!(
            w.one(plugin()).await,
            (
                ItemState::Done,
                "Updated. The home page and 2 more pages work.".into()
            )
        );

        // It was made and broke a page, then the answer to the put-back is lost too.
        {
            let mut s = w.site().state();
            s.lose_answer = Some("update-theme".into());
            s.update_breaks = Some(("/shop/", 500, BOOM));
        }
        let (state, m) = w.one(theme()).await;
        assert_eq!(state, ItemState::RolledBack, "{m}");
        {
            let mut s = w.site().state();
            s.lose_answer = Some("restore-previous-version".into());
            s.update_breaks = Some(("/shop/", 500, BOOM));
        }
        let (state, m) = w.one(theme()).await;
        assert_eq!(state, ItemState::RolledBack, "{m}");
        assert_eq!(w.site().state().themes[0]["version"], "1.2");

        // The answer is lost and the site stays silent: neither done nor harmless.
        {
            let mut s = w.site().state();
            s.lose_answer = Some("update-theme".into());
            s.mcp_gone_after = Some("update-theme".into());
        }
        let (state, m) = w.one(theme()).await;
        assert_eq!(state, ItemState::Failed);
        assert!(
            m.contains("it isn't known whether the change was made"),
            "{m}"
        );
    }

    /// Attack: the site says the update failed, and left a page broken.
    #[tokio::test]
    async fn an_update_that_failed_and_broke_the_site_says_both() {
        let w = World::new(1).await;
        {
            let mut s = w.site().state();
            s.fail_tool = Some("update-plugin".into());
            s.fail_breaks = Some(("/shop/", 500, BOOM));
        }
        let job = w.run(vec![(w.id(), plugin()), (w.id(), theme())]).await;
        assert_eq!(
            job.items[0].message,
            format!(
                "The update could not be installed. /shop/ now answers 500: {BOOM}. Turn it off under Plugins, or ask your host."
            )
        );
        assert_eq!(job.items[1].state, ItemState::Skipped);
    }

    #[tokio::test]
    async fn this_computer_going_offline_never_makes_a_site_broken() {
        // Before: nothing is changed.
        let w = World::new(1).await;
        w.online.state().home_status = 0;
        w.site().state().home_status = 0;
        w.site().state().loopback_blocked = true;
        let (state, m) = w.one(plugin()).await;
        assert_eq!((state, m.as_str()), (ItemState::Failed, OFFLINE));
        assert!(w.called("update-plugin").is_empty());

        // After: updated, checked by the site alone, and nothing is put back.
        w.site().state().home_status = 200;
        w.site().state().loopback_blocked = false;
        w.site().state().update_breaks = Some(("/", 0, ""));
        let (state, m) = w.one(plugin()).await;
        assert_eq!(state, ItemState::Done, "{m}");
        assert!(m.contains("This computer went offline"), "{m}");
        assert!(w.called("restore-previous-version").is_empty());
    }

    #[tokio::test]
    async fn a_page_that_answers_on_the_third_try_works() {
        let w = World::new(1).await;
        w.site().state().hang_ups_after_update = 2;
        let (state, m) = w.one(plugin()).await;
        assert_eq!(
            (state, m.as_str()),
            (
                ItemState::Done,
                "Updated. The home page and 2 more pages work."
            )
        );
        w.site().state().hang_ups_after_update = 3;
        let (state, m) = w.one(theme()).await;
        assert_eq!(state, ItemState::RolledBack, "{m}");
    }

    #[tokio::test]
    async fn a_refusal_is_never_a_break() {
        for status in [401, 403, 429] {
            let w = World::new(1).await;
            w.site().state().refuses_visitors = Some(status);
            // The site can look at itself.
            assert_eq!(
                w.one(plugin()).await,
                (
                    ItemState::Done,
                    "Updated. The home page and 2 more pages work.".into()
                )
            );
            // And finds a break nobody outside can see.
            w.site().state().update_breaks = Some(("/shop/", 500, BOOM));
            assert_eq!(w.one(theme()).await.0, ItemState::RolledBack);
            // Nobody can look: refused before anything changes.
            w.site().state().loopback_blocked = true;
            let (state, m) = w.one(theme()).await;
            assert_eq!(state, ItemState::Failed);
            assert!(
                m.contains(&format!("refused this computer's check with {status}")),
                "{m}"
            );
        }
    }

    #[tokio::test]
    async fn a_site_that_cannot_reach_itself_is_checked_from_here() {
        let w = World::with(1, |s| s.state().loopback_blocked = true).await;
        assert_eq!(
            w.one(plugin()).await,
            (
                ItemState::Done,
                "Updated. Checked from this computer only: the site can't load its own pages."
                    .into()
            )
        );
        w.site().state().update_breaks = Some(("/shop/", 500, BOOM));
        let (state, m) = w.one(theme()).await;
        assert_eq!(state, ItemState::RolledBack, "{m}");
        assert!(m.contains("/shop/ answered 500 after the update"), "{m}");
    }

    #[tokio::test]
    async fn a_page_broken_before_the_update_is_left_out_and_named() {
        let w = World::new(1).await;
        w.site()
            .state()
            .pages
            .insert("/shop/".into(), (500, BOOM.into()));
        let (state, m) = w.one(plugin()).await;
        assert_eq!(
            (state, m.as_str()),
            (
                ItemState::Done,
                "Updated. The home page and 1 more page work. /shop/ wasn't working before the update, so it wasn't checked."
            )
        );
        assert_eq!(
            w.called("update-plugin")[0]["check_paths"],
            json!(["/cart/"])
        );
    }

    #[tokio::test]
    async fn another_version_than_the_planned_one_is_never_installed() {
        let w = World::new(1).await;
        {
            let mut s = w.site().state();
            s.plugins[0]["update"] = json!("10.4.0");
            s.themes[0]["update"] = json!("1.4");
            s.core_update = Some("7.3".into());
        }
        // The job was planned from the list read before.
        let job = w
            .run(vec![
                (w.id(), plugin()),
                (w.id(), theme()),
                (w.id(), Action::UpdateCore),
            ])
            .await;
        for (item, (now, not)) in
            job.items
                .iter()
                .zip([("10.4.0", "10.3.0"), ("1.4", "1.3"), ("7.3", "7.2")])
        {
            assert_eq!(item.state, ItemState::Failed);
            assert_eq!(
                item.message,
                format!(
                    "Version {now} is offered now, not {not}. Check the list and run it again."
                )
            );
        }
        for tool in ["update-plugin", "update-theme", "update-core"] {
            assert!(w.called(tool).is_empty(), "{tool}");
        }
    }

    #[tokio::test]
    async fn an_older_connector_gets_no_input_it_does_not_know() {
        let old = |s: &TestSite| {
            let mut s = s.state();
            s.hq_connector = json!({ "version": "1.0.7", "hosts": [] });
            s.no_tools = vec!["restore-previous-version", "rollback-plugin"];
        };
        let w = World::with(1, old).await;
        let (state, m) = w.one(plugin()).await;
        assert_eq!(state, ItemState::Done, "{m}");
        assert!(m.contains("Update Classic Monks Pro on this site"), "{m}");
        assert_eq!(
            w.called("update-plugin")[0],
            json!({ "plugin_file": WOO, "safe": true })
        );
        // It breaks a theme's page and has no way back: said, with the way out.
        w.site().state().update_breaks = Some(("/shop/", 500, BOOM));
        let (state, m) = w.one(theme()).await;
        assert_eq!(state, ItemState::Failed);
        assert_eq!(w.called("update-theme")[0], json!({ "stylesheet": THEME }));
        assert_eq!(
            m,
            format!(
                "Updated, but /shop/ answered 500 after the update: {BOOM}. This site's connection can't put 1.2 back. Use another theme under Themes, or ask your host."
            )
        );

        // With Classic Monks Pro's own rollback, a plugin still goes back.
        let w = World::with(1, |s| {
            let mut s = s.state();
            s.hq_connector = json!({ "version": "1.0.7", "hosts": [] });
            s.no_tools = vec!["restore-previous-version"];
            s.plugins[0]["auto_update"] = json!(true);
            s.update_breaks = Some(("/shop/", 500, BOOM));
        })
        .await;
        let (state, m) = w.one(plugin()).await;
        assert_eq!(state, ItemState::RolledBack, "{m}");
        assert!(
            m.ends_with("Automatic updates for it were turned off."),
            "{m}"
        );
        assert_eq!(w.site().state().plugins[0]["auto_update"], false);
    }

    /// WordPress runs last on a site, one site at a time; when it breaks one, no other
    /// site gets it, and plugins and themes elsewhere carry on.
    #[tokio::test]
    async fn a_broken_wordpress_update_stops_the_right_items_only() {
        let w = World::new(3).await;
        w.sites[0].0.state().update_breaks = Some(("/shop/", 500, BOOM));
        let mut changes = Vec::new();
        for (_, id) in &w.sites {
            changes.extend([
                (*id, Action::UpdateTranslations),
                (*id, Action::UpdateCore),
                (*id, theme()),
                (*id, plugin()),
            ]);
        }
        // Whichever goes first breaks: all three would.
        for (site, _) in &w.sites {
            site.state().core_breaks_only = true;
            site.state().update_breaks = Some(("/shop/", 500, BOOM));
        }
        let job = w.run(changes).await;
        let core: Vec<_> = job
            .items
            .iter()
            .filter(|i| i.action == Action::UpdateCore)
            .collect();
        let broke: Vec<_> = core
            .iter()
            .filter(|i| i.state == ItemState::Failed)
            .collect();
        assert_eq!(broke.len(), 1, "{core:?}");
        assert_eq!(
            broke[0].message,
            format!(
                "WordPress 7.2 is installed, but /shop/ now answers 500: {BOOM}. The error comes from WooCommerce. WP Sites HQ doesn't put WordPress back. Open the site, or ask your host to restore a backup."
            )
        );
        assert!(broke[0].landed, "7.2 is installed: nothing to try again");
        let blamed = broke[0].blamed.as_ref().unwrap();
        assert_eq!(
            (blamed.plugin.as_str(), blamed.name.as_str()),
            (WOO, "WooCommerce")
        );
        for i in core.iter().filter(|i| i.state != ItemState::Failed) {
            assert_eq!(i.state, ItemState::Skipped);
            assert_eq!(
                i.message,
                format!(
                    "Not run: the WordPress update broke {}.",
                    broke[0].site_name
                )
            );
        }
        for i in &job.items {
            match i.action {
                Action::UpdatePlugin { .. } | Action::UpdateTheme { .. } => {
                    assert_eq!(i.state, ItemState::Done, "{}", i.message)
                }
                Action::UpdateTranslations if i.site_id == broke[0].site_id => {
                    assert_eq!(i.message, "Not run: an earlier change broke this site.")
                }
                Action::UpdateTranslations => assert_ne!(i.state, ItemState::Skipped),
                _ => {}
            }
        }
        let updated = w
            .sites
            .iter()
            .filter(|(s, _)| s.state().wp_version == "7.2")
            .count();
        assert_eq!(updated, 1);
    }

    #[tokio::test]
    async fn a_zip_that_breaks_the_site_is_said_not_undone() {
        let w = World::new(1).await;
        let staged = w.core.stage_zip("mc-hello.zip", b"PK\x03\x04zip").unwrap();
        let zip = |overwrite| Action::InstallZip {
            file: staged.file.clone(),
            name: "mc-hello.zip".into(),
            kind: "plugin".into(),
            activate: false,
            overwrite,
        };
        assert_eq!(w.one(zip(false)).await.0, ItemState::Done);
        w.site().state().update_breaks = Some(("/shop/", 500, BOOM));
        let (state, m) = w.one(zip(true)).await;
        assert_eq!(state, ItemState::Failed);
        assert!(
            m.starts_with("Replaced with MC Hello 1.0")
                && m.contains("But /shop/ now answers 500")
                && m.contains("A zip can't be undone from here."),
            "{m}"
        );
    }

    #[tokio::test]
    async fn a_theme_goes_back_by_hand_and_a_page_still_broken_is_said() {
        let w = World::new(1).await;
        assert_eq!(w.one(theme()).await.0, ItemState::Done);
        let inv = w.core.inventory_of(w.id()).unwrap().unwrap();
        assert_eq!(inv.themes[0].kept_version.as_deref(), Some("1.2"));
        let back = Action::RollbackTheme {
            theme: THEME.into(),
            version: "1.2".into(),
        };
        let (state, m) = w.one(back.clone()).await;
        assert_eq!(
            (state, m.as_str()),
            (
                ItemState::Done,
                "Version 1.2 is back. The home page and 2 more pages work."
            )
        );
        // The copy is spent: the site says so, nothing pretends.
        let (state, m) = w.one(back.clone()).await;
        assert_eq!(state, ItemState::Failed);
        assert_eq!(m, "This site has no earlier copy of Twenty Twenty-Five.");

        // A broken shop doesn't stop it, and is said when it's still broken after.
        assert_eq!(w.one(theme()).await.0, ItemState::Done);
        w.site()
            .state()
            .pages
            .insert("/shop/".into(), (500, BOOM.into()));
        let (state, m) = w.one(back).await;
        assert_eq!(state, ItemState::Failed);
        assert!(
            m.starts_with("1.2 was put back, but /shop/ now answers 500"),
            "{m}"
        );
        assert_eq!(w.site().state().themes[0]["version"], "1.2");
    }

    /// An agent can ask for it, by the theme's name, and nothing is sent until a person confirms.
    #[tokio::test]
    async fn an_agent_can_only_propose_putting_a_theme_back() {
        let w = World::new(1).await;
        assert_eq!(w.one(theme()).await.0, ItemState::Done);
        let ask = vec![Change {
            site_id: w.id(),
            action: Action::RollbackTheme {
                theme: "twenty twenty-five".into(),
                version: "1.2".into(),
            },
        }];
        let plan = w.core.propose_plan("Back", ask, Some("Claude")).unwrap();
        assert_eq!(
            plan.items[0].label,
            "Roll back the Twenty Twenty-Five theme"
        );
        assert_eq!(plan.items[0].state, ItemState::Waiting);
        w.core.close_unfinished_jobs().unwrap();
        assert!(w.called("restore-previous-version").is_empty());
        w.core.confirm_plan(plan.id).await.unwrap();
        let job = w.wait(plan.id).await;
        assert_eq!(
            job.items[0].state,
            ItemState::Done,
            "{}",
            job.items[0].message
        );
        assert_eq!(w.site().state().themes[0]["version"], "1.2");
    }

    /// The app closed halfway: what was never sent is said so, and what was sent is looked at.
    #[tokio::test]
    async fn a_change_the_app_closed_in_the_middle_of_is_explained() {
        // Still checking: nothing was changed.
        let w = World::new(1).await;
        let job = w.left(&plugin(), "10.2.0", "10.3.0", STEP_BEFORE);
        w.core.close_unfinished_jobs().unwrap();
        for i in w.core.job(job).unwrap().items {
            assert_eq!(i.state, ItemState::Skipped);
            assert_eq!(
                i.message,
                "Not run: WP Sites HQ closed before it changed anything."
            );
        }
        w.core.explain_interrupted().await;
        assert_eq!(w.core.job(job).unwrap().items[0].state, ItemState::Skipped);

        // Sent. The site doesn't answer yet, then says the old version is there.
        let job = w.left(&plugin(), "10.2.0", "10.3.0", STEP_CHANGE);
        w.core.close_unfinished_jobs().unwrap();
        let said = || w.core.job(job).unwrap().items.remove(0);
        assert_eq!(
            (said().state, said().message.as_str()),
            (ItemState::Failed, INTERRUPTED)
        );
        assert_eq!(w.core.job(job).unwrap().items[1].state, ItemState::Skipped);
        w.site().state().mcp_off = true;
        w.core.explain_interrupted().await;
        assert_eq!(said().message, INTERRUPTED, "asked again later");
        w.site().state().mcp_off = false;
        w.core.explain_interrupted().await;
        assert_eq!(
            said().message,
            "WP Sites HQ closed during this change. 10.2.0 is still installed. The home page and 2 more pages work."
        );
        assert_eq!(said().state, ItemState::Failed);
        let log = w.core.activity_log(None).unwrap();
        assert_eq!(log[0].detail, said().message);

        // It went in and broke the shop: the way back is named.
        for (action, from, to, way) in [
            (
                plugin(),
                "10.2.0",
                "10.3.0",
                "Roll back to 10.2.0 under Plugins.",
            ),
            (theme(), "1.2", "1.3", "Roll back to 1.2 under Themes."),
            (
                Action::UpdateCore,
                "7.1.3",
                "7.2",
                "WP Sites HQ doesn't put WordPress back.",
            ),
        ] {
            let job = w.left(&action, from, to, STEP_AFTER);
            w.core.close_unfinished_jobs().unwrap();
            {
                let mut s = w.site().state();
                s.plugins[0]["version"] = json!("10.3.0");
                s.plugins[0]["kept_version"] = json!("10.2.0");
                s.themes[0]["version"] = json!("1.3");
                s.themes[0]["kept_version"] = json!("1.2");
                s.wp_version = "7.2".into();
                s.pages.insert("/shop/".into(), (500, BOOM.into()));
            }
            w.core.explain_interrupted().await;
            let i = w.core.job(job).unwrap().items.remove(0);
            assert!(
                i.message.starts_with(&format!("WP Sites HQ closed during this change. {to} is installed now. /shop/ now answers 500")),
                "{}",
                i.message
            );
            assert!(i.message.contains(way), "{}", i.message);
        }
    }

    /// What a page's step says while it runs is what the next start goes by.
    #[tokio::test]
    async fn a_running_update_records_how_far_it_got() {
        let w = World::new(1).await;
        let mut events = w.core.subscribe();
        let job = w
            .core
            .start_job(
                "Test",
                vec![Change {
                    site_id: w.id(),
                    action: plugin(),
                }],
            )
            .await
            .unwrap();
        let mut seen = Vec::new();
        while w.core.job(job.id).unwrap().finished_at.is_none() {
            let i = w.core.job(job.id).unwrap().items.remove(0);
            if i.state == ItemState::Running && seen.last() != Some(&i.message) {
                seen.push(i.message);
            }
            let _ = tokio::time::timeout(Duration::from_millis(2), events.recv()).await;
        }
        let order: Vec<_> = seen.iter().filter(|m| !m.is_empty()).collect();
        assert!(order.contains(&&STEP_BEFORE.to_string()), "{order:?}");
        assert!(order.contains(&&STEP_AFTER.to_string()), "{order:?}");
    }

    #[tokio::test]
    async fn pages_to_check_are_paths_that_answer() {
        let w = World::new(1).await;
        for bad in [
            "shop",
            "/",
            "//evil.test/",
            "https://evil.test/",
            "/a b/",
            "/a\\b",
            "/../wp-login.php",
            "/%2e%2e/x",
            "/a%5C../b",
            "/x#y",
            "/x?u=https://evil.test",
            "/a\nb",
        ] {
            assert!(check_path(bad).is_err(), "{bad:?}");
        }
        assert!(check_path(&format!("/{}", "a".repeat(200))).is_err());
        assert!(check_path("/shop/?orderby=price").is_ok());

        let state = |n: u16| (n, String::new());
        w.site().state().pages.extend([
            ("/gone/".into(), state(0)),
            ("/private/".into(), state(403)),
            ("/a/".into(), state(200)),
            ("/b/".into(), state(200)),
        ]);
        let pages = [
            "/shop/",
            "nope",
            "/missing/",
            "/gone/",
            "/private/",
            "/shop/",
            "/a/",
            "/b/",
            "/cart/",
        ];
        let set = w
            .core
            .set_check_pages(w.id(), &pages.map(String::from))
            .await
            .unwrap();
        assert_eq!(
            set.site.check_pages,
            ["/shop/", "/private/", "/a/", "/b/", "/cart/"]
        );
        let why: Vec<_> = set.not_added.iter().map(|n| n.why.as_str()).collect();
        assert_eq!(
            why,
            [
                BAD_PATH,
                "/missing/ answered 404. It wasn't added.",
                "Couldn't load /gone/ just now. It wasn't added."
            ]
        );
        let six: Vec<String> = pages[..1]
            .iter()
            .chain(&["/private/", "/a/", "/b/", "/cart/", "/d/"])
            .map(|s| s.to_string())
            .collect();
        let set = w.core.set_check_pages(w.id(), &six).await.unwrap();
        assert_eq!(set.site.check_pages.len(), MAX_PAGES);
        assert_eq!(
            set.not_added[0].why,
            "/d/ wasn't added: 5 pages is the most."
        );
        // A page already on the list stays, even while it's broken.
        w.site().state().pages.insert("/shop/".into(), state(500));
        let set = w
            .core
            .set_check_pages(w.id(), &["/shop/".to_string()])
            .await
            .unwrap();
        assert_eq!(set.site.check_pages, ["/shop/"]);
    }
}
