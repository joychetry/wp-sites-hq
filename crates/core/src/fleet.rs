// SPDX-License-Identifier: GPL-3.0-or-later
//! Plugins, themes and updates across sites (plan Phase 2): what each site runs
//! (a cached inventory), the changes WP Sites HQ can make, and jobs that make
//! them on many sites with progress per site.
//!
//! Every change runs as a job the human confirmed in the app window. An AI
//! agent may propose a job (a plan); it runs only after a person confirms it
//! there, and the socket has no way to confirm (plan 5.6).

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::activity::{Actor, Outcome};
use crate::backup::First;
use crate::backup::restore::IN_THE_WAY;
use crate::connect::{AppPassword, SiteError, plain, rest_url};
use crate::net::{self, Retry};
use crate::packages::installed_message;
use crate::rules::{Held, WORDPRESS};
use crate::safe_update::{INTERRUPTED, STEP_BEFORE, blamed};
use crate::sites::{Mode, Site};
use crate::{Changed, Core};

/// One plugin or theme on one site.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    /// Plugin file (`folder/main.php`) or theme folder (stylesheet).
    pub id: String,
    pub name: String,
    pub version: String,
    pub active: bool,
    /// `None` when the site doesn't say (Basic mode, older Classic Monks).
    pub auto_update: Option<bool>,
    /// The newer version waiting, if any.
    pub update: Option<String>,
    /// The version from before the last update, kept on the site: it can be put back.
    #[serde(default)]
    pub kept_version: Option<String>,
    /// Why the update isn't run now, by the update rules. Never saved: `inventories` fills it in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<Held>,
}

/// What a site runs, as last read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inventory {
    pub wordpress: Option<String>,
    pub wordpress_update: Option<String>,
    /// The connection says whether WordPress has an update; without it, none offered means nothing.
    #[serde(default)]
    pub wordpress_update_known: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wordpress_held: Option<Held>,
    pub plugins: Vec<Item>,
    pub themes: Vec<Item>,
    /// Translation updates waiting.
    pub translations: usize,
    /// Basic mode can't see updates.
    pub updates_known: bool,
    /// Installs and updates need FTP details nobody stored (plan M4).
    pub needs_credentials: bool,
}

impl Inventory {
    /// What the site runs of a plugin, a theme or WordPress, and what it is offered.
    pub(crate) fn version_of(&self, kind: &str, package: &str) -> (Option<&str>, Option<&str>) {
        let items = match kind {
            "core" => {
                return (self.wordpress.as_deref(), self.wordpress_update.as_deref());
            }
            "plugin" => &self.plugins,
            _ => &self.themes,
        };
        items
            .iter()
            .find(|i| i.id == package)
            .map_or((None, None), |i| (Some(&i.version), i.update.as_deref()))
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SiteInventory {
    pub site_id: i64,
    pub fetched_at: i64,
    pub inventory: Inventory,
}

/// A change to one site. Plugins by file, themes by folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Action {
    UpdatePlugin {
        plugin: String,
    },
    RollbackPlugin {
        plugin: String,
        version: String,
    },
    ActivatePlugin {
        plugin: String,
    },
    DeactivatePlugin {
        plugin: String,
    },
    DeletePlugin {
        plugin: String,
    },
    AutoUpdatePlugin {
        plugin: String,
        on: bool,
    },
    /// A WordPress.org slug, or a link to a zip (Classic Monks Pro).
    InstallPlugin {
        source: String,
        activate: bool,
    },
    UpdateTheme {
        theme: String,
    },
    /// Put back the version the site kept from before the last update.
    RollbackTheme {
        theme: String,
        version: String,
    },
    ActivateTheme {
        theme: String,
    },
    DeleteTheme {
        theme: String,
    },
    UpdateCore,
    UpdateTranslations,
    /// A plugin or theme from a zip staged with `stage_zip` (Classic Monks M8).
    InstallZip {
        /// `<sha256>.zip` in the data folder.
        file: String,
        /// The name it had on this computer.
        name: String,
        /// plugin or theme.
        kind: String,
        activate: bool,
        overwrite: bool,
    },
    /// Add one entry, the same on every site it's sent to. Terms by name.
    PublishPost {
        post_type: String,
        title: String,
        body: String,
        status: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        date: Option<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        terms: BTreeMap<String, Vec<String>>,
    },
    /// Publish, draft or hide an entry.
    SetPostStatus {
        post_type: String,
        post_id: i64,
        title: String,
        status: String,
    },
    TrashPost {
        post_type: String,
        post_id: i64,
        title: String,
    },
    UntrashPost {
        post_type: String,
        post_id: i64,
        title: String,
    },
    /// A WooCommerce product's prices or stock. `None` leaves it; a sale price of "" removes it.
    UpdateProduct {
        product_id: i64,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        regular_price: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sale_price: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stock_quantity: Option<i64>,
    },
}

impl Action {
    /// What an AI agent may put in a plan: plugins and themes it can name, core and
    /// translations, and installs from WordPress.org. Content, products and zips stay
    /// with a person: their labels would come from the agent's own words, and a zip's
    /// file is something only a person picks.
    fn agent_may_propose(&self) -> bool {
        use Action::*;
        match self {
            InstallPlugin { source, .. } => {
                !source.is_empty()
                    && source
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            }
            UpdatePlugin { .. }
            | RollbackPlugin { .. }
            | ActivatePlugin { .. }
            | DeactivatePlugin { .. }
            | DeletePlugin { .. }
            | AutoUpdatePlugin { .. }
            | UpdateTheme { .. }
            | RollbackTheme { .. }
            | ActivateTheme { .. }
            | DeleteTheme { .. }
            | UpdateCore
            | UpdateTranslations => true,
            InstallZip { .. }
            | PublishPost { .. }
            | SetPostStatus { .. }
            | TrashPost { .. }
            | UntrashPost { .. }
            | UpdateProduct { .. } => false,
        }
    }

    /// Changes an entry, not what the site runs.
    fn is_content(&self) -> bool {
        use Action::*;
        matches!(
            self,
            PublishPost { .. }
                | SetPostStatus { .. }
                | TrashPost { .. }
                | UntrashPost { .. }
                | UpdateProduct { .. }
        )
    }

    /// The plugin, theme or WordPress this updates: what an update rule can hold.
    pub(crate) fn updates(&self) -> Option<(&'static str, &str)> {
        match self {
            Action::UpdatePlugin { plugin } => Some(("plugin", plugin)),
            Action::UpdateTheme { theme } => Some(("theme", theme)),
            Action::UpdateCore => Some(("core", WORDPRESS)),
            _ => None,
        }
    }

    /// Runs only inside the update window: it puts another version on the site.
    fn in_window(&self) -> bool {
        use Action::*;
        self.updates().is_some()
            || matches!(
                self,
                RollbackPlugin { .. }
                    | RollbackTheme { .. }
                    | UpdateTranslations
                    | InstallZip {
                        overwrite: true,
                        ..
                    }
            )
    }

    /// Puts new code on the site, so a backup from before it is worth having.
    pub(crate) fn wants_backup(&self) -> bool {
        let over = matches!(
            self,
            Action::InstallZip {
                overwrite: true,
                ..
            }
        );
        over || self.updates().is_some()
    }

    /// The Classic Monks tool and its arguments.
    pub(crate) fn classic_monks(&self) -> (&'static str, Value) {
        use Action::*;
        match self {
            UpdatePlugin { plugin } => ("update-plugin", json!({ "plugin_file": plugin })),
            RollbackPlugin { plugin, version } => (
                "rollback-plugin",
                json!({ "plugin": plugin, "version": version, "note": "Rolled back from WP Sites HQ." }),
            ),
            ActivatePlugin { plugin } => ("activate-plugin", json!({ "plugin_file": plugin })),
            DeactivatePlugin { plugin } => ("deactivate-plugin", json!({ "plugin_file": plugin })),
            DeletePlugin { plugin } => ("uninstall-plugin", json!({ "plugin_file": plugin })),
            AutoUpdatePlugin { plugin, on } => (
                "set-plugin-auto-update",
                json!({ "plugin_file": plugin, "enabled": on }),
            ),
            InstallPlugin { source, activate } if is_link(source) => (
                "install-plugin",
                json!({ "source_url": source, "activate": activate }),
            ),
            InstallPlugin { source, activate } => (
                "install-plugin",
                json!({ "slug": source, "activate": activate }),
            ),
            UpdateTheme { theme } => ("update-theme", json!({ "stylesheet": theme })),
            RollbackTheme { theme, version } => (
                "restore-previous-version",
                json!({ "type": "theme", "id": theme, "version": version, "reason": "Put back from WP Sites HQ." }),
            ),
            ActivateTheme { theme } => ("activate-theme", json!({ "stylesheet": theme })),
            DeleteTheme { theme } => ("delete-theme", json!({ "stylesheet": theme })),
            UpdateCore => ("update-core", json!({})),
            UpdateTranslations => ("update-translations", json!({})),
            // Sent in chunks by `install_zip`.
            InstallZip { .. } => ("install-zip", json!({})),
            // Run through the content code, which also speaks core REST.
            PublishPost { .. } | SetPostStatus { .. } | TrashPost { .. } | UntrashPost { .. } => {
                ("", json!({}))
            }
            UpdateProduct { .. } => ("update-products", json!({})),
        }
    }

    /// Writes files on the site, so it can't run where WordPress needs FTP details.
    fn writes_files(&self) -> bool {
        use Action::*;
        !self.is_content()
            && !matches!(
                self,
                ActivatePlugin { .. }
                    | DeactivatePlugin { .. }
                    | AutoUpdatePlugin { .. }
                    | ActivateTheme { .. }
            )
    }

    /// Name the plugin or theme by its file or folder, as the site does, when it
    /// was given by folder or name. Errs with what the site doesn't have.
    fn resolve(&mut self, inv: &Inventory) -> Result<(), String> {
        use Action::*;
        let find = |items: &[Item], wanted: &str| {
            items
                .iter()
                .find(|i| {
                    i.id == wanted
                        || i.id.split('/').next() == Some(wanted)
                        || i.name.eq_ignore_ascii_case(wanted)
                })
                .map(|i| i.id.clone())
        };
        match self {
            UpdatePlugin { plugin }
            | RollbackPlugin { plugin, .. }
            | ActivatePlugin { plugin }
            | DeactivatePlugin { plugin }
            | DeletePlugin { plugin }
            | AutoUpdatePlugin { plugin, .. } => {
                *plugin = find(&inv.plugins, plugin).ok_or(format!("plugin {plugin}"))?;
            }
            UpdateTheme { theme }
            | RollbackTheme { theme, .. }
            | ActivateTheme { theme }
            | DeleteTheme { theme } => {
                *theme = find(&inv.themes, theme).ok_or(format!("theme {theme}"))?;
            }
            InstallPlugin { .. } | InstallZip { .. } | UpdateCore | UpdateTranslations => {}
            PublishPost { .. } | SetPostStatus { .. } | TrashPost { .. } | UntrashPost { .. } => {}
            UpdateProduct { .. } => {}
        }
        Ok(())
    }

    /// What the job list says, and the versions it goes between.
    fn describe(&self, inv: &Inventory) -> (String, Option<String>, Option<String>) {
        use Action::*;
        let plugin = |id: &str| inv.plugins.iter().find(|p| p.id == id);
        let theme = |id: &str| inv.themes.iter().find(|t| t.id == id);
        let name =
            |item: Option<&Item>, id: &str| item.map_or_else(|| id.to_string(), |i| i.name.clone());
        let version = |item: Option<&Item>| item.map(|i| i.version.clone());
        match self {
            UpdatePlugin { plugin: id } => {
                let p = plugin(id);
                (
                    format!("Update {}", name(p, id)),
                    version(p),
                    p.and_then(|p| p.update.clone()),
                )
            }
            RollbackPlugin {
                plugin: id,
                version: to,
            } => {
                let p = plugin(id);
                (
                    format!("Roll back {}", name(p, id)),
                    version(p),
                    Some(to.clone()),
                )
            }
            ActivatePlugin { plugin: id } => {
                (format!("Activate {}", name(plugin(id), id)), None, None)
            }
            DeactivatePlugin { plugin: id } => {
                (format!("Deactivate {}", name(plugin(id), id)), None, None)
            }
            DeletePlugin { plugin: id } => (
                format!("Delete {}", name(plugin(id), id)),
                version(plugin(id)),
                None,
            ),
            AutoUpdatePlugin { plugin: id, on } => (
                format!(
                    "Turn {} automatic updates for {}",
                    if *on { "on" } else { "off" },
                    name(plugin(id), id)
                ),
                None,
                None,
            ),
            InstallPlugin { source, .. } => (format!("Install {source}"), None, None),
            UpdateTheme { theme: id } => {
                let t = theme(id);
                (
                    format!("Update the {} theme", name(t, id)),
                    version(t),
                    t.and_then(|t| t.update.clone()),
                )
            }
            RollbackTheme {
                theme: id,
                version: to,
            } => {
                let t = theme(id);
                (
                    format!("Roll back the {} theme", name(t, id)),
                    version(t),
                    Some(to.clone()),
                )
            }
            ActivateTheme { theme: id } => {
                (format!("Use the {} theme", name(theme(id), id)), None, None)
            }
            DeleteTheme { theme: id } => (
                format!("Delete the {} theme", name(theme(id), id)),
                version(theme(id)),
                None,
            ),
            UpdateCore => (
                "Update WordPress".into(),
                inv.wordpress.clone(),
                inv.wordpress_update.clone(),
            ),
            UpdateTranslations => ("Update translations".into(), None, None),
            InstallZip {
                name,
                kind,
                overwrite,
                ..
            } => (
                match (kind.as_str(), overwrite) {
                    ("theme", true) => format!("Install the theme from {name}, replacing it"),
                    ("theme", false) => format!("Install the theme from {name}"),
                    (_, true) => format!("Install {name}, replacing the plugin"),
                    _ => format!("Install {name}"),
                },
                None,
                None,
            ),
            PublishPost {
                title,
                status,
                date,
                ..
            } => {
                let label = match (status.as_str(), date) {
                    ("publish" | "future", Some(d)) => {
                        format!("Schedule \u{201c}{title}\u{201d} for {d}")
                    }
                    ("publish", None) => format!("Publish \u{201c}{title}\u{201d}"),
                    _ => format!("Add \u{201c}{title}\u{201d} as a {}", status_word(status)),
                };
                (label, None, None)
            }
            SetPostStatus { title, status, .. } => (
                match status.as_str() {
                    "publish" => format!("Publish \u{201c}{title}\u{201d}"),
                    s => format!("Make \u{201c}{title}\u{201d} a {}", status_word(s)),
                },
                None,
                None,
            ),
            TrashPost { title, .. } => (
                format!("Move \u{201c}{title}\u{201d} to the trash"),
                None,
                None,
            ),
            UntrashPost { title, .. } => (
                format!("Bring \u{201c}{title}\u{201d} back from the trash"),
                None,
                None,
            ),
            UpdateProduct {
                name,
                regular_price,
                sale_price,
                stock_quantity,
                ..
            } => {
                let mut what = vec![];
                if let Some(p) = regular_price {
                    what.push(format!("price {p}"));
                }
                match sale_price.as_deref() {
                    Some("") => what.push("no sale price".into()),
                    Some(p) => what.push(format!("sale price {p}")),
                    None => {}
                }
                if let Some(q) = stock_quantity {
                    what.push(format!("stock {q}"));
                }
                (
                    format!("Change \u{201c}{name}\u{201d}: {}", what.join(", ")),
                    None,
                    None,
                )
            }
        }
    }
}

fn status_word(status: &str) -> &str {
    match status {
        "pending" => "pending review entry",
        "private" => "private entry",
        "future" => "scheduled entry",
        _ => "draft",
    }
}

fn is_link(source: &str) -> bool {
    source.starts_with("https://") || source.starts_with("http://")
}

/// Core REST names a plugin by its file without `.php`.
fn rest_plugin(file: &str) -> &str {
    file.strip_suffix(".php").unwrap_or(file)
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn version_or_none(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty()).map(String::from)
}

/// An offered update counts only when it is newer than what's installed: some premium
/// updaters offer the installed version again (#48). Versions that aren't plain dotted
/// numbers can't be ordered safely, so those offers are dropped only when they match.
fn newer(offer: Option<String>, installed: &str) -> Option<String> {
    let numeric = |v: &str| {
        v.split('.')
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    };
    let installed = installed.trim();
    offer.filter(|o| {
        let o = o.trim();
        if numeric(o) && numeric(installed) {
            crate::security::version_cmp(o, installed).is_gt()
        } else {
            o != installed
        }
    })
}

/// From Classic Monks' `get-site-snapshot` (M4).
pub fn from_snapshot(s: &Value) -> Inventory {
    let items = |list: &Value, id: &str| -> Vec<Item> {
        list.as_array()
            .into_iter()
            .flatten()
            .map(|p| Item {
                id: text(&p[id]),
                name: text(&p["name"]),
                version: text(&p["version"]),
                active: p["active"] == true,
                auto_update: p["auto_update"].as_bool(),
                update: newer(version_or_none(&p["update"]), &text(&p["version"])),
                kept_version: version_or_none(&p["kept_version"]),
                held: None,
            })
            .collect()
    };
    let wordpress = version_or_none(&s["core"]["version"]);
    Inventory {
        wordpress_update: newer(
            version_or_none(&s["core"]["update"]),
            wordpress.as_deref().unwrap_or_default(),
        ),
        wordpress,
        wordpress_update_known: s["core"].get("update").is_some(),
        wordpress_held: None,
        plugins: items(&s["plugins"], "plugin"),
        themes: items(&s["themes"], "stylesheet"),
        translations: s["updates"]["translations"].as_array().map_or(0, Vec::len),
        updates_known: true,
        needs_credentials: s["filesystem"]["needs_credentials"] == true,
    }
}

/// From an older Classic Monks with no snapshot: `get-plugins` and `list-themes`.
pub fn from_older(plugins: &Value, themes: &Value) -> Inventory {
    Inventory {
        plugins: plugins["plugins"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| Item {
                id: text(&p["file"]),
                name: text(&p["name"]),
                version: text(&p["version"]),
                active: p["active"] == true,
                auto_update: None,
                kept_version: None,
                held: None,
                update: newer(
                    (p["update_available"] == true)
                        .then(|| version_or_none(&p["available_version"]))
                        .flatten(),
                    &text(&p["version"]),
                ),
            })
            .collect(),
        themes: themes["themes"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|t| Item {
                id: text(&t["stylesheet"]),
                name: text(&t["name"]),
                version: text(&t["version"]),
                active: t["active"] == true,
                kept_version: None,
                held: None,
                auto_update: t["auto_update"].as_bool(),
                update: newer(version_or_none(&t["update_version"]), &text(&t["version"])),
            })
            .collect(),
        updates_known: true,
        ..Default::default()
    }
}

/// From core REST (Basic mode): no updates, no automatic-update state.
pub fn from_rest(plugins: &Value, themes: &Value) -> Inventory {
    let rendered = |v: &Value| v["rendered"].as_str().map_or_else(|| text(v), String::from);
    Inventory {
        plugins: plugins
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| Item {
                id: format!("{}.php", text(&p["plugin"])),
                name: text(&p["name"]),
                version: text(&p["version"]),
                active: p["status"] == "active",
                ..Default::default()
            })
            .collect(),
        themes: themes
            .as_array()
            .into_iter()
            .flatten()
            .map(|t| Item {
                id: text(&t["stylesheet"]),
                name: rendered(&t["name"]),
                version: text(&t["version"]),
                active: t["status"] == "active",
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// A plugin found on WordPress.org.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Found {
    pub slug: String,
    pub name: String,
    pub version: String,
    pub active_installs: u64,
    pub summary: String,
}

/// The plugins in a WordPress.org `query_plugins` answer.
pub fn found(v: &Value) -> Vec<Found> {
    v["plugins"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| Found {
            slug: text(&p["slug"]),
            name: decode_entities(&text(&p["name"])),
            version: text(&p["version"]),
            active_installs: p["active_installs"].as_u64().unwrap_or(0),
            summary: decode_entities(&text(&p["short_description"])),
        })
        .collect()
}

/// WordPress.org sends names HTML-escaped ("Yoast SEO &#8211; Advanced").
pub(crate) fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';').filter(|&e| e <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..end];
        let ch = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemState {
    Waiting,
    Running,
    Done,
    Failed,
    /// A safe update broke the site, so the version before it was put back.
    RolledBack,
    /// Never sent: an earlier change broke a site, an update rule holds it, a person
    /// cancelled it, or the app closed before it.
    Skipped,
}

impl ItemState {
    fn as_str(self) -> &'static str {
        match self {
            ItemState::Waiting => "waiting",
            ItemState::Running => "running",
            ItemState::Done => "done",
            ItemState::Failed => "failed",
            ItemState::RolledBack => "rolled_back",
            ItemState::Skipped => "skipped",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "running" => ItemState::Running,
            "done" => ItemState::Done,
            "failed" => ItemState::Failed,
            "rolled_back" => ItemState::RolledBack,
            "skipped" => ItemState::Skipped,
            _ => ItemState::Waiting,
        }
    }
}

/// One change in a job, as the app asks for it.
#[derive(Debug, Clone, Deserialize)]
pub struct Change {
    pub site_id: i64,
    pub action: Action,
}

#[derive(Debug, Clone, Serialize)]
pub struct JobItem {
    pub id: i64,
    pub site_id: Option<i64>,
    pub site_name: String,
    pub action: Action,
    pub label: String,
    pub from_version: Option<String>,
    pub to_version: Option<String>,
    pub state: ItemState,
    pub message: String,
    /// The plugin a broken WordPress update's error comes from, while it is still on.
    pub blamed: Option<Blamed>,
    /// A failed update whose new version is installed all the same: the site broke, or the
    /// app closed. Running it again would do nothing.
    pub landed: bool,
    /// Waits for its site's update window, which opens then.
    pub queued_for: Option<i64>,
    /// An update rule holds it as things are now: it would not run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held: Option<Held>,
    /// Not run, as the backup before it failed. A person may run it without one.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_backup: bool,
}

/// A plugin a person can turn off to get a site going again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Blamed {
    pub plugin: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Job {
    pub id: i64,
    pub title: String,
    pub created_at: i64,
    pub finished_at: Option<i64>,
    /// `Human`, or `Agent` for a plan an AI agent proposed.
    pub proposed_by: Actor,
    /// The AI app that proposed an agent's plan, as it names itself (untrusted, plain text).
    pub agent_app: Option<String>,
    /// When a person confirmed it. An agent's plan waits until then.
    pub confirmed_at: Option<i64>,
    pub declined_at: Option<i64>,
    /// An agent's plan nobody answered within [`PLAN_TTL`]. It never runs.
    pub expired: bool,
    /// A person chose the time: the update window doesn't hold it.
    pub run_now: bool,
    /// Whether sites are backed up before their updates. `None`: an agent's plan nobody confirmed, or one of an older
    /// version. What a person set up goes then.
    #[serde(skip)]
    pub backup: Option<First>,
    /// Whether pictures are taken, when a person chose it for this job.
    #[serde(skip)]
    pub pictures: Option<bool>,
    /// How each site that was compared looked after its updates.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub looks: Vec<crate::pictures::SiteLooks>,
    pub items: Vec<JobItem>,
}

/// The site's changes wait for its window together, so their order stays.
fn waits_for_window(items: &[JobItem]) -> bool {
    items.iter().any(|i| i.action.in_window())
}

impl Job {
    /// What still has to run, by site. One nobody can read is with them: it is marked failed.
    fn waiting(&self) -> BTreeMap<i64, Vec<JobItem>> {
        let mut out: BTreeMap<i64, Vec<JobItem>> = BTreeMap::new();
        for i in &self.items {
            if i.state == ItemState::Waiting
                || (i.state == ItemState::Failed && i.message == UNREADABLE)
            {
                out.entry(i.site_id.unwrap_or_default())
                    .or_default()
                    .push(i.clone());
            }
        }
        out
    }

    /// Who makes its changes: the person, or an agent whose plan they confirmed.
    pub(crate) fn runner(&self) -> Actor {
        match self.proposed_by {
            Actor::Human => Actor::Human,
            _ => Actor::AgentConfirmed,
        }
    }
}

/// A site whose Classic Monks doesn't treat this app as its operator asks a person first.
pub const NEEDS_APPROVAL: &str =
    "The site asks you to approve this change first. Approve it on the site at";

/// Most changes one plan may hold.
pub const PLAN_MAX: usize = 200;

/// How long an agent's plan waits for a person (7 days); after that it expires.
pub const PLAN_TTL: i64 = 7 * 86_400;

const PLAN_EXPIRED: &str = "This plan expired: nobody confirmed it within 7 days, so it will \
     never run. Ask the AI app to plan it again if you still want it.";

/// Why an agent's plan was refused for what it asks.
pub const AGENT_PLAN_ONLY: &str = "An AI agent's plan can only update, roll back, turn on or off, \
     delete or install (by WordPress.org slug) plugins and themes, and update WordPress or \
     translations. Changes to posts, products and zips are made by a person in the app.";

const UNREADABLE: &str =
    "This change couldn't be read (another version of WP Sites HQ saved it). Nothing was sent.";
const STOPPED: &str = "This change stopped unexpectedly. Check the site before trying again.";
const BROKE_SITE: &str = "Not run: an earlier change broke this site.";
const STOPPED_EARLIER: &str = "Not run: an earlier change stopped unexpectedly.";
const CLOSED_BEFORE: &str = "Not run: WP Sites HQ closed before it changed anything.";
const NOT_QUEUED: &str = "Nothing in this job waits for an update window any more.";
const BACKING_UP: &str = "Backing up the site first.";
const CANCELLED: &str = "Not run: you cancelled it.";
const WAITS_OFFLINE: &str =
    "This computer is offline. It starts when it's back, if the update window is still open.";

/// How often the queue looks whether a window opened.
pub(crate) const QUEUE_EVERY: Duration = Duration::from_secs(30);

/// The sites one job is changing now.
#[derive(Default)]
pub(crate) struct Running {
    sites: HashSet<i64>,
    /// WordPress can't be put back, so a job updates it on one site at a time.
    wordpress: Arc<tokio::sync::Mutex<()>>,
}

const CLOSED: &str = "WP Sites HQ closed before this finished. Check the site, then try again.";

fn job_items(conn: &Connection, job: i64) -> rusqlite::Result<Vec<JobItem>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, site_id, site_name, action, label, from_version, to_version, state, message, queued_for, no_backup
         FROM job_items WHERE job_id = ?1 ORDER BY id",
    )?;
    stmt.query_map([job], |r| {
        let action: String = r.get(3)?;
        let state: String = r.get(7)?;
        let (action, state, message) = match serde_json::from_str(&action) {
            Ok(a) => (a, ItemState::parse(&state), r.get(8)?),
            // Saved by another version, or damaged: it fails, it never runs as something else.
            Err(_) => (
                Action::UpdateTranslations,
                ItemState::Failed,
                UNREADABLE.to_string(),
            ),
        };
        Ok(JobItem {
            id: r.get(0)?,
            site_id: r.get(1)?,
            site_name: r.get(2)?,
            action,
            label: r.get(4)?,
            from_version: r.get(5)?,
            to_version: r.get(6)?,
            state,
            message,
            blamed: None,
            landed: false,
            queued_for: r.get(9)?,
            held: None,
            no_backup: r.get(10)?,
        })
    })?
    .collect()
}

fn get_job(conn: &Connection, id: i64) -> rusqlite::Result<Option<Job>> {
    conn.query_row(
        "SELECT id, title, created_at, finished_at, proposed_by, confirmed_at, declined_at,
                proposed_by = 'agent' AND confirmed_at IS NULL AND declined_at IS NULL
                AND created_at <= unixepoch() - ?2, agent_app, run_now, backup, pictures
         FROM jobs WHERE id = ?1",
        params![id, PLAN_TTL],
        |r| {
            Ok(Job {
                id: r.get(0)?,
                title: r.get(1)?,
                created_at: r.get(2)?,
                finished_at: r.get(3)?,
                proposed_by: Actor::parse(&r.get::<_, String>(4)?),
                confirmed_at: r.get(5)?,
                declined_at: r.get(6)?,
                expired: r.get(7)?,
                agent_app: r.get(8)?,
                run_now: r.get(9)?,
                backup: r.get::<_, Option<String>>(10)?.map(|b| First::parse(&b)),
                pictures: r.get(11)?,
                looks: Vec::new(),
                items: Vec::new(),
            })
        },
    )
    .optional()?
    .map(|mut j| {
        j.items = job_items(conn, j.id)?;
        j.looks = crate::pictures::looks(conn, j.id)?;
        Ok(j)
    })
    .transpose()
}

fn set_item(conn: &Connection, id: i64, state: ItemState, message: &str) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE job_items SET state = ?2, message = ?3,
         done_at = iif(?2 IN ('done', 'failed', 'rolled_back'), coalesce(done_at, unixepoch()), NULL)
         WHERE id = ?1",
        params![id, state.as_str(), message],
    )?;
    Ok(())
}

/// The site's own words about a finished change, or a plain "Done."
pub(crate) fn done_message(out: &Value) -> String {
    out["message"]
        .as_str()
        .filter(|m| !m.is_empty())
        .unwrap_or("Done.")
        .to_string()
}

const FTP_NEEDED: &str = "WordPress on this site needs FTP details to change files, so WP Sites HQ can't install or update here. Set FS_METHOD to direct in wp-config.php, or do it in wp-admin.";

/// Agents get this for any change on a site they have no grant on (plan 5.6).
pub const NO_AGENT_ACCESS: &str = "AI agents can only read this site: it has no AI agent access. Propose the change as a plan, which a person confirms in the WP Sites HQ app, or ask them to turn on AI agent access for this site there (AI), so the site asks them to approve each change.";

impl Core {
    pub(crate) fn inventory_of(&self, id: i64) -> Result<Option<Inventory>, SiteError> {
        let json: Option<String> = self.db(|c| {
            c.query_row(
                "SELECT snapshot FROM inventory WHERE site_id = ?1",
                [id],
                |r| r.get(0),
            )
            .optional()
        })?;
        Ok(json.and_then(|j| serde_json::from_str(&j).ok()))
    }

    /// Every site's last-read inventory.
    pub fn inventories(&self) -> Result<Vec<SiteInventory>, SiteError> {
        let rules = self.rules()?;
        let mut all: Vec<SiteInventory> = self.db(|c| {
            let mut stmt = c.prepare_cached(
                "SELECT site_id, fetched_at, snapshot FROM inventory ORDER BY site_id",
            )?;
            let rows =
                stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)))?;
            Ok(rows
                .filter_map(Result::ok)
                .filter_map(|(site_id, fetched_at, json)| {
                    Some(SiteInventory {
                        site_id,
                        fetched_at,
                        inventory: serde_json::from_str(&json).ok()?,
                    })
                })
                .collect())
        })?;
        for i in &mut all {
            rules.mark(i.site_id, &mut i.inventory);
        }
        Ok(all)
    }

    /// Read what the site runs and keep it. Old Classic Monks without the
    /// snapshot tool is read with two older tools.
    pub async fn refresh_inventory(&self, id: i64) -> Result<Inventory, SiteError> {
        let _work = self.working().await;
        let inv = self.refresh_inventory_inner(id).await;
        self.refresh_package_icons().await;
        inv
    }

    pub(crate) async fn refresh_inventory_inner(&self, id: i64) -> Result<Inventory, SiteError> {
        let site = self.site(id)?;
        let mut inv = match site.mode {
            Mode::ClassicMonks if has_tool(&site, "get-site-snapshot") => from_snapshot(
                &self
                    .call_ability_inner(id, "get-site-snapshot", json!({}))
                    .await?,
            ),
            Mode::ClassicMonks if has_tool(&site, "get-plugins") => {
                let plugins = self
                    .call_ability_inner(id, "get-plugins", json!({ "status": "all", "limit": 100 }))
                    .await?;
                let themes = if has_tool(&site, "list-themes") {
                    self.call_ability_inner(id, "list-themes", json!({}))
                        .await?
                } else {
                    Value::Null
                };
                from_older(&plugins, &themes)
            }
            Mode::ClassicMonks => {
                return Err(plain(
                    "This connection has no plugin tools. Sign in again and tick the plugin and theme tool groups.",
                ));
            }
            Mode::Basic => {
                let secret: AppPassword = self.load_secret(id)?;
                let get = |route: &'static str| {
                    self.rest_get(
                        &site.url,
                        &site.api_url,
                        route,
                        &[("context", "edit")],
                        &secret,
                    )
                };
                let (plugins, themes) = (get("/wp/v2/plugins").await?, get("/wp/v2/themes").await?);
                let read = |r: &net::Reply| -> Result<Value, SiteError> {
                    match r.status {
                        200 => r.json().filter(Value::is_array).ok_or_else(|| {
                            plain("The site sent a plugin list WP Sites HQ couldn't read.")
                        }),
                        403 if net::blocked(r) => Err(plain(net::FIREWALL)),
                        401 | 403 => Err(plain(
                            "This application password's user can't manage plugins. Use an administrator's application password.",
                        )),
                        s => Err(plain(net::explain_status(r).map_or_else(
                            || format!("The REST API answered {s}."),
                            String::from,
                        ))),
                    }
                };
                from_rest(&read(&plugins)?, &read(&themes)?)
            }
        };
        // Only the snapshot has it; the site's own check does too.
        inv.wordpress = inv.wordpress.or_else(|| site.wp_version.clone());
        let json = serde_json::to_string(&inv).expect("plain struct");
        // What to do about a vulnerable WordPress is in the words of its row.
        let offered = self.inventory_of(id)?.map(|i| i.wordpress_update);
        let ended = self.db(|c| {
            c.execute(
                "INSERT INTO inventory (site_id, snapshot, fetched_at) VALUES (?1, ?2, unixepoch())
                 ON CONFLICT (site_id) DO UPDATE SET snapshot = ?2, fetched_at = unixepoch()",
                params![id, json],
            )?;
            crate::rules::saw_offers(c, &inv, self.clock.now().timestamp().as_second())?;
            crate::history::inventoried(c, id, crate::monitor::now(), |kind, item| {
                crate::history::runs(&inv, site.mode, kind, item)
            })
        })?;
        let _ = self.changed.send(Changed::Inventory);
        if ended || offered.is_some_and(|o| o != inv.wordpress_update) {
            let _ = self.changed.send(Changed::Security);
            self.problems_changed();
        }
        Ok(inv)
    }

    /// Versions a plugin can go back to, newest first (Classic Monks only).
    pub async fn plugin_versions(&self, id: i64, plugin: &str) -> Result<Value, SiteError> {
        self.call_ability(id, "list-plugin-versions", json!({ "plugin": plugin }))
            .await
    }

    /// Search WordPress.org's plugin directory. The results' icons are cached
    /// after it answers, for the tiles.
    pub async fn search_plugins(self: &Arc<Self>, query: &str) -> Result<Vec<Found>, SiteError> {
        let query = query.trim();
        if query.chars().count() < 2 {
            return Err(plain("Type at least two letters to search."));
        }
        let reply = net::send(&self.limits, "api.wordpress.org", Retry::ReadOnly, || {
            self.http
                .get(format!("{}/plugins/info/1.2/", self.feeds.wordpress_org))
                .query(&[
                    ("action", "query_plugins"),
                    ("request[search]", query),
                    ("request[per_page]", "12"),
                ])
        })
        .await?;
        let answer = reply
            .json::<Value>()
            .filter(|_| reply.status == 200)
            .ok_or_else(|| {
                plain("WordPress.org didn't answer the search. Try again in a minute.")
            })?;
        let core = self.clone();
        let results = found(&answer);
        tokio::spawn(async move { core.cache_found_icons(&answer).await });
        Ok(results)
    }

    /// Record a job the human confirmed, then run it in the background, or queue it for
    /// each site's update window.
    /// Sites run side by side; one site's changes run one after another.
    /// Async only so every caller is inside the runtime the job is spawned on.
    pub async fn start_job(
        self: &Arc<Self>,
        title: &str,
        changes: Vec<Change>,
    ) -> Result<Job, SiteError> {
        self.start_job_with(title, changes, None, None).await
    }

    /// The same, with what the person chose about backups and pictures for this one.
    pub async fn start_job_with(
        self: &Arc<Self>,
        title: &str,
        changes: Vec<Change>,
        first: Option<First>,
        pictures: Option<bool>,
    ) -> Result<Job, SiteError> {
        let id = self.insert_job(title, &changes, Actor::Human, None)?;
        self.set_first(id, first)?;
        self.db(|c| {
            c.execute(
                "UPDATE jobs SET pictures = ?2 WHERE id = ?1",
                params![id, pictures],
            )
        })?;
        self.start_or_queue(id)
    }

    /// Note what goes for a job a person started or confirmed: their choice, or what they set up.
    fn set_first(&self, id: i64, first: Option<First>) -> Result<(), SiteError> {
        let first = match first {
            Some(f) => f,
            None => self.backup_first()?,
        };
        self.db(|c| {
            c.execute(
                "UPDATE jobs SET backup = ?2 WHERE id = ?1",
                params![id, first.as_str()],
            )
        })?;
        Ok(())
    }

    /// An AI agent's plan: recorded, shown in the app, and left waiting for a
    /// person to confirm it there. Plugins and themes may be named by folder or name.
    /// `app` is the AI app's own name for itself, kept as short plain text.
    pub fn propose_plan(
        &self,
        title: &str,
        mut changes: Vec<Change>,
        app: Option<&str>,
    ) -> Result<Job, SiteError> {
        if changes.len() > PLAN_MAX {
            return Err(plain(format!(
                "A plan can hold at most {PLAN_MAX} changes. Split it into smaller plans."
            )));
        }
        for c in &mut changes {
            if !c.action.agent_may_propose() {
                return Err(plain(AGENT_PLAN_ONLY));
            }
            let site = self.site(c.site_id)?;
            if let Some(inv) = self.inventory_of(c.site_id)? {
                c.action.resolve(&inv).map_err(|what| {
                    plain(format!(
                        "{} has no {what}. List its plugins and themes first.",
                        site.name
                    ))
                })?;
            }
        }
        let title = if title.trim().is_empty() {
            "Plan from an AI agent"
        } else {
            title
        };
        let app: Option<String> = app
            .map(|a| a.chars().filter(|c| !c.is_control()).collect::<String>())
            .map(|a| a.trim().chars().take(60).collect::<String>())
            .filter(|a| !a.is_empty());
        let id = self.insert_job(title, &changes, Actor::Agent, app.as_deref())?;
        let job = self.job(id)?;
        let sites = job
            .items
            .iter()
            .filter_map(|i| i.site_id)
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        self.record(
            Actor::Agent,
            None,
            &format!("Proposed a plan: {}", job.title),
            Outcome::Waiting,
            &format!(
                "{} on {}. Waiting for you to confirm it under AI.",
                count(job.items.len(), "change"),
                count(sites, "site")
            ),
        );
        let _ = self.changed.send(Changed::Jobs);
        Ok(job)
    }

    /// The person in the app confirms an agent's plan: it runs with the app's
    /// grant. Only the window calls this; the socket can't reach it.
    pub async fn confirm_plan(self: &Arc<Self>, id: i64) -> Result<Job, SiteError> {
        let job = self.decide_plan(id, "confirmed_at")?;
        self.set_first(id, None)?;
        self.record(
            Actor::Human,
            None,
            &format!("Confirmed the plan: {}", job.title),
            Outcome::Done,
            "Proposed by an AI agent.",
        );
        self.start_or_queue(id)
    }

    /// The person in the app turns an agent's plan down, or clears an expired
    /// one. Nothing runs.
    pub fn decline_plan(&self, id: i64) -> Result<Job, SiteError> {
        let expired = self.job(id).is_ok_and(|j| j.expired);
        let job = self.decide_plan(id, "declined_at")?;
        let what = if expired {
            "Removed the expired plan"
        } else {
            "Declined the plan"
        };
        self.record(
            Actor::Human,
            None,
            &format!("{what}: {}", job.title),
            Outcome::Done,
            "Proposed by an AI agent. Nothing changed.",
        );
        let _ = self.changed.send(Changed::Jobs);
        Ok(job)
    }

    /// Mark a waiting plan confirmed or declined, once.
    fn decide_plan(&self, id: i64, column: &'static str) -> Result<Job, SiteError> {
        // Only a plan still in time can be confirmed; any unanswered one can be declined.
        let (finished, in_time) = if column == "declined_at" {
            (", finished_at = unixepoch()", String::new())
        } else {
            ("", format!("AND created_at > unixepoch() - {PLAN_TTL}"))
        };
        let n = self.db(|c| {
            c.execute(
                &format!(
                    "UPDATE jobs SET {column} = unixepoch(){finished} WHERE id = ?1
                     AND proposed_by = 'agent' AND confirmed_at IS NULL AND declined_at IS NULL
                     {in_time}"
                ),
                [id],
            )
        })?;
        if n == 0 {
            if self.job(id).is_ok_and(|j| j.expired) {
                return Err(plain(PLAN_EXPIRED));
            }
            return Err(plain(
                "This plan isn't waiting any more: it was confirmed or declined already.",
            ));
        }
        self.job(id)
    }

    /// Agents' plans waiting for a person, oldest first. Expired ones stay
    /// listed (marked `expired`) until a person removes them.
    pub fn waiting_plans(&self) -> Result<Vec<Job>, SiteError> {
        let ids: Vec<i64> = self.db(|c| {
            let mut stmt = c.prepare_cached(
                "SELECT id FROM jobs WHERE proposed_by = 'agent' AND confirmed_at IS NULL
                 AND declined_at IS NULL ORDER BY id",
            )?;
            stmt.query_map([], |r| r.get(0))?.collect()
        })?;
        ids.into_iter().map(|id| self.job(id)).collect()
    }

    /// Start the sites whose window is open; the others wait for theirs.
    fn start_or_queue(self: &Arc<Self>, id: i64) -> Result<Job, SiteError> {
        let job = self.job(id)?;
        let rules = self.rules()?;
        let mut due = vec![];
        for (site, items) in job.waiting() {
            let opens = rules.opens(site).filter(|_| waits_for_window(&items));
            match opens.filter(|_| !job.run_now) {
                Some(opens) => self.queue(&items, opens)?,
                None => due.push(site),
            }
        }
        self.spawn_job(id, due);
        self.job(id)
    }

    fn spawn_job(self: &Arc<Self>, id: i64, sites: Vec<i64>) {
        if !sites.is_empty() {
            let core = self.clone();
            tokio::spawn(async move { core.run_job(id, sites).await });
        }
        let _ = self.changed.send(Changed::Jobs);
    }

    /// Changes that wait until their site's window opens.
    fn queue(&self, items: &[JobItem], opens: i64) -> Result<(), SiteError> {
        self.db(|c| {
            let tx = c.unchecked_transaction()?;
            for i in items {
                tx.execute(
                    "UPDATE job_items SET queued_for = ?2, message = '' WHERE id = ?1 AND state = 'waiting'",
                    params![i.id, opens],
                )?;
            }
            tx.commit()
        })?;
        Ok(())
    }

    /// Start every queued change whose window is open now. One whose window went by while
    /// this computer was off, asleep or offline waits for the next, and the job says so.
    pub fn run_queue(self: &Arc<Self>) {
        let Ok(jobs) = self.db(|c| {
            c.prepare_cached(
                "SELECT DISTINCT job_id FROM job_items WHERE state = 'waiting' AND queued_for IS NOT NULL",
            )?
            .query_map([], |r| r.get::<_, i64>(0))?
            .collect::<Result<Vec<_>, _>>()
        }) else {
            return;
        };
        let (Ok(rules), now) = (self.rules(), self.clock.now().timestamp().as_second()) else {
            return;
        };
        for id in jobs {
            // Read before the items: what a site's own run is about to change isn't waiting.
            let busy = |site| {
                let running = self.running.lock().unwrap();
                running.get(&id).is_some_and(|r| r.sites.contains(&site))
            };
            let busy: HashSet<i64> = match self.job(id) {
                Ok(j) => j.waiting().into_keys().filter(|&s| busy(s)).collect(),
                Err(_) => continue,
            };
            let Ok(job) = self.job(id) else { continue };
            let (mut due, mut moved) = (vec![], false);
            for (site, items) in job.waiting() {
                let Some(was) = items.iter().filter_map(|i| i.queued_for).min() else {
                    continue;
                };
                if busy.contains(&site) {
                    continue;
                }
                match rules.opens(site).filter(|_| !job.run_now) {
                    None => due.push(site),
                    Some(opens) if opens == was => {}
                    Some(opens) => {
                        // The one it waited for came and went, or a person changed the window.
                        if was <= now {
                            let _ = self.db(|c| {
                                c.execute(
                                    "UPDATE jobs SET missed_at = coalesce(missed_at, ?2) WHERE id = ?1",
                                    [id, was],
                                )
                            });
                        }
                        moved |= self.queue(&items, opens).is_ok();
                    }
                }
            }
            if moved {
                self.problems_changed();
            }
            if moved || !due.is_empty() {
                self.spawn_job(id, due);
            }
        }
    }

    /// A person runs a queued job at a time outside the window. Everything else that can
    /// hold an update still does. Only the window calls this.
    pub fn job_run_now(self: &Arc<Self>, id: i64) -> Result<Job, SiteError> {
        let n = self.db(|c| {
            let tx = c.unchecked_transaction()?;
            let n = tx.execute(
                "UPDATE job_items SET queued_for = NULL, message = '' WHERE job_id = ?1
                 AND state = 'waiting' AND queued_for IS NOT NULL",
                [id],
            )?;
            if n > 0 {
                tx.execute(
                    "UPDATE jobs SET run_now = 1, missed_at = NULL WHERE id = ?1",
                    [id],
                )?;
            }
            tx.commit()?;
            Ok(n)
        })?;
        if n == 0 {
            return Err(plain(NOT_QUEUED));
        }
        let job = self.job(id)?;
        self.record(
            Actor::Human,
            None,
            &format!("Ran outside the update window: {}", job.title),
            Outcome::Done,
            "",
        );
        self.problems_changed();
        self.start_or_queue(id)
    }

    /// A person takes back what a job still has waiting for a window.
    pub fn job_cancel(&self, id: i64) -> Result<Job, SiteError> {
        let n = self.db(|c| {
            c.execute(
                "UPDATE job_items SET state = 'skipped', message = ?2, queued_for = NULL
                 WHERE job_id = ?1 AND state = 'waiting' AND queued_for IS NOT NULL",
                params![id, CANCELLED],
            )
        })?;
        if n == 0 {
            return Err(plain(NOT_QUEUED));
        }
        self.cancel_pictures(id);
        self.finish_job(id);
        let job = self.job(id)?;
        self.record(
            Actor::Human,
            None,
            &format!("Cancelled: {}", job.title),
            Outcome::Done,
            &format!("{} didn't run.", count(n, "change")),
        );
        Ok(job)
    }

    /// The job is over once nothing in it waits or runs.
    fn finish_job(&self, id: i64) {
        let _ = self.db(|c| {
            c.execute(
                "UPDATE jobs SET finished_at = unixepoch() WHERE id = ?1 AND finished_at IS NULL AND NOT EXISTS
                     (SELECT 1 FROM job_items WHERE job_id = ?1 AND state IN ('waiting', 'running'))",
                [id],
            )
        });
        self.pictures_finished(id);
        self.problems_changed();
        let _ = self.changed.send(Changed::Jobs);
    }

    fn insert_job(
        &self,
        title: &str,
        changes: &[Change],
        by: Actor,
        app: Option<&str>,
    ) -> Result<i64, SiteError> {
        if changes.is_empty() {
            return Err(plain("Pick at least one change."));
        }
        let mut rows = Vec::with_capacity(changes.len());
        for c in changes {
            let site = self.site(c.site_id)?;
            let inv = self.inventory_of(c.site_id)?.unwrap_or_default();
            rows.push((site, c.action.describe(&inv), c));
        }
        let title: String = title.trim().chars().take(200).collect();
        self.db(|conn| {
            let tx = conn.unchecked_transaction()?;
            tx.execute(
                "INSERT INTO jobs (title, proposed_by, confirmed_at, agent_app)
                 VALUES (?1, ?2, CASE WHEN ?2 = 'human' THEN unixepoch() END, ?3)",
                params![title, by.as_str(), app],
            )?;
            let job = tx.last_insert_rowid();
            for (site, (label, from, to), c) in &rows {
                tx.execute(
                    "INSERT INTO job_items (job_id, site_id, site_name, action, label, from_version, to_version)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        job,
                        site.id,
                        site.name,
                        serde_json::to_string(&c.action).expect("plain enum"),
                        label,
                        from,
                        to
                    ],
                )?;
            }
            tx.commit()?;
            Ok(job)
        })
    }

    pub fn job(&self, id: i64) -> Result<Job, SiteError> {
        self.job_with(id, &mut HashMap::new())
    }

    /// `read` keeps each site's inventory, which many changes of many jobs ask about.
    fn job_with(
        &self,
        id: i64,
        read: &mut HashMap<i64, Option<Inventory>>,
    ) -> Result<Job, SiteError> {
        let mut job = self
            .db(|c| get_job(c, id))?
            .ok_or_else(|| plain("That job isn't in WP Sites HQ any more."))?;
        let rules = if job.finished_at.is_none() && job.declined_at.is_none() {
            Some(self.rules()?)
        } else {
            None
        };
        for item in &mut job.items {
            if let Some(rules) = &rules
                && item.state == ItemState::Waiting
                && let (Some(site), Some((kind, package))) = (item.site_id, item.action.updates())
                && let Some(inv) = self.inventory_once(site, read)?
            {
                let (runs, offered) = inv.version_of(kind, package);
                item.held = rules.held(site, kind, package, runs, offered);
            }
        }
        for item in &mut job.items {
            if item.state == ItemState::Failed
                && let Some(site) = item.site_id
                && let Some(inv) = self.inventory_once(site, read)?
            {
                if item.action == Action::UpdateCore {
                    item.blamed = blamed(&item.message, inv).map(|p| Blamed {
                        plugin: p.id.clone(),
                        name: p.name.clone(),
                    });
                }
                let runs = match &item.action {
                    Action::UpdatePlugin { plugin } => inv
                        .plugins
                        .iter()
                        .find(|p| p.id == *plugin)
                        .map(|p| &p.version),
                    Action::UpdateTheme { theme } => inv
                        .themes
                        .iter()
                        .find(|t| t.id == *theme)
                        .map(|t| &t.version),
                    Action::UpdateCore => inv.wordpress.as_ref(),
                    _ => None,
                };
                item.landed = runs.is_some() && runs == item.to_version.as_ref();
            }
        }
        Ok(job)
    }

    fn inventory_once<'a>(
        &self,
        site: i64,
        read: &'a mut HashMap<i64, Option<Inventory>>,
    ) -> Result<Option<&'a Inventory>, SiteError> {
        Ok(match read.entry(site) {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(e) => e.insert(self.inventory_of(site)?),
        }
        .as_ref())
    }

    /// The latest jobs, newest first.
    pub fn jobs(&self, limit: u32) -> Result<Vec<Job>, SiteError> {
        let ids: Vec<i64> = self.db(|c| {
            let mut stmt = c.prepare_cached("SELECT id FROM jobs ORDER BY id DESC LIMIT ?1")?;
            stmt.query_map([limit], |r| r.get(0))?.collect()
        })?;
        let mut read = HashMap::new();
        ids.into_iter()
            .map(|id| self.job_with(id, &mut read))
            .collect()
    }

    async fn run_job(self: Arc<Self>, id: i64, sites: Vec<i64>) {
        // Taken before the changes are read, so whoever asks twice starts them once.
        let (sites, wordpress) = {
            let mut running = self.running.lock().unwrap();
            let r = running.entry(id).or_default();
            let mine: Vec<i64> = sites.into_iter().filter(|&s| r.sites.insert(s)).collect();
            (mine, r.wordpress.clone())
        };
        let mut set = tokio::task::JoinSet::new();
        let mut of = std::collections::HashMap::new();
        for &site in &sites {
            let (core, wordpress) = (self.clone(), wordpress.clone());
            let task = set.spawn(async move {
                // The backup does its own site work, so nothing is held while it runs.
                core.back_up_first(id, site).await;
                let _work = core.working().await;
                core.run_site(id, site, &wordpress).await
            });
            of.insert(task.id(), site);
        }
        while let Some(done) = set.join_next_with_id().await {
            // A site's task that panicked left its changes waiting or running.
            if let Err(e) = done
                && let Some(site) = of.get(&e.id())
            {
                let _ = self.db(|c| {
                    c.execute(
                        "UPDATE job_items SET state = iif(state = 'waiting', 'skipped', 'failed'),
                         message = iif(state = 'waiting', ?3, ?2),
                         done_at = iif(state = 'waiting', NULL, unixepoch())
                         WHERE job_id = ?1 AND state IN ('waiting', 'running') AND coalesce(site_id, 0) = ?4",
                        params![id, STOPPED, STOPPED_EARLIER, site],
                    )
                });
            }
        }
        {
            let mut running = self.running.lock().unwrap();
            if let Some(r) = running.get_mut(&id) {
                r.sites.retain(|s| !sites.contains(s));
                if r.sites.is_empty() {
                    running.remove(&id);
                }
            }
        }
        self.finish_job(id);
    }

    /// Back a site up before this job updates it, if it should be. When that fails nothing of the job runs there.
    async fn back_up_first(self: &Arc<Self>, id: i64, site: i64) {
        let Ok(job) = self.job(id) else { return };
        let mut items = job.waiting().remove(&site).unwrap_or_default();
        items.retain(|i| i.state == ItemState::Waiting);
        if !items
            .iter()
            .any(|i| i.held.is_none() && i.action.wants_backup())
        {
            return;
        }
        // `run_site` says what becomes of them.
        if self.restore_open(site) {
            return;
        }
        let first = job.backup.or_else(|| self.backup_first().ok());
        if !self.backup_needed(site, first.unwrap_or_default()) {
            return;
        }
        // Started by itself while this computer is offline: `run_site` says that it waits.
        if items.iter().any(|i| i.queued_for.is_some())
            && let Ok(s) = self.site(site)
            && !self.reaches(&s).await
        {
            return;
        }
        for i in &items {
            self.mark(i.id, ItemState::Waiting, BACKING_UP);
        }
        let Err(why) = self.backup_before(site).await else {
            return;
        };
        for i in &items {
            let n = self.db(|c| {
                c.execute(
                    "UPDATE job_items SET state = 'skipped', message = ?2, queued_for = NULL, no_backup = 1
                     WHERE id = ?1 AND state = 'waiting'",
                    params![i.id, why],
                )
            });
            if n.is_ok_and(|n| n == 1) {
                self.record(job.runner(), Some(site), &i.label, Outcome::Refused, &why);
            }
        }
        let _ = self.changed.send(Changed::Jobs);
    }

    /// One site's changes in a job, one after another.
    async fn run_site(&self, id: i64, site: i64, wordpress: &tokio::sync::Mutex<()>) {
        let lock = self.site_lock(site);
        let _one_job_per_site = lock.lock().await;
        let Ok(job) = self.job(id) else { return };
        let actor = job.runner();
        let Some(mut items) = job.waiting().remove(&site) else {
            return;
        };
        // Plugins and themes first: their updates are what makes them ready for it.
        items.sort_by_key(|i| match i.action {
            Action::UpdateCore => 1,
            Action::UpdateTranslations => 2,
            _ => 0,
        });
        let content = items.iter().all(|i| i.action.is_content());
        // Started by itself, with nobody there to read why it failed: wait for a connection.
        if items.iter().any(|i| i.queued_for.is_some())
            && let Ok(s) = self.site(site)
            && !self.reaches(&s).await
        {
            for i in items.iter().filter(|i| i.message != WAITS_OFFLINE) {
                self.mark(i.id, ItemState::Waiting, WAITS_OFFLINE);
            }
            return;
        }
        if self.restore_open(site) {
            for i in &items {
                // Started by itself: it waits for the restore. A person reads why it didn't run.
                if i.queued_for.is_none() {
                    self.mark(i.id, ItemState::Skipped, IN_THE_WAY);
                    self.record(actor, i.site_id, &i.label, Outcome::Refused, IN_THE_WAY);
                } else if i.message != IN_THE_WAY {
                    self.mark(i.id, ItemState::Waiting, IN_THE_WAY);
                }
            }
            return;
        }
        // Before the first change, and not while the window is closed: the changes only go back in the queue then.
        if matches!(self.window_closed(id, site, &items), Ok(None)) {
            self.pictures_before(&job, site, &items).await;
        }
        let (mut broken, mut ran, mut updated) = (false, false, false);
        for n in 0..items.len() {
            let item = &items[n];
            if item.state == ItemState::Failed {
                self.mark(item.id, ItemState::Failed, &item.message);
                let _ = self.db(|c| {
                    c.execute(
                        "UPDATE job_items SET queued_for = NULL WHERE id = ?1",
                        [item.id],
                    )
                });
                continue;
            }
            if broken {
                self.mark(item.id, ItemState::Skipped, BROKE_SITE);
                continue;
            }
            let mut _turn = None;
            if item.action == Action::UpdateCore {
                _turn = Some(wordpress.lock().await);
                // It can't be put back, so it stops everywhere once it breaks one site.
                if let Some(name) = self.wordpress_broke(id) {
                    let why = format!("Not run: the WordPress update broke {name}.");
                    self.mark(item.id, ItemState::Skipped, &why);
                    continue;
                }
            }
            // The clock is read before each change. Waiting for a turn can take a while.
            match self.window_closed(id, site, &items[n..]) {
                Ok(None) => {}
                Ok(Some(opens)) => {
                    let _ = self.queue(&items[n..], opens);
                    break;
                }
                Err(e) => {
                    self.mark(item.id, ItemState::Failed, &e.to_string());
                    continue;
                }
            }
            // Cancelled in the meantime: not waiting any more.
            let started = self.db(|c| {
                c.execute(
                    "UPDATE job_items SET state = 'running', message = '' WHERE id = ?1 AND state = 'waiting'",
                    [item.id],
                )
            });
            if !started.is_ok_and(|n| n == 1) {
                continue;
            }
            let _ = self.changed.send(Changed::Jobs);
            ran = true;
            updated |= item.action.wants_backup();
            let result = self.run_action(site, item).await;
            broken = matches!(result, Err(SiteError::Broken(_)));
            if broken {
                self.broke(item.id);
            }
            let (state, msg) = match result {
                Ok(m) => (ItemState::Done, m),
                // The site's words are for an agent; a person reads these.
                Err(SiteError::NeedsApproval { approve_url, .. }) => (
                    ItemState::Failed,
                    format!("{NEEDS_APPROVAL} {approve_url}, then try this change again."),
                ),
                Err(SiteError::RolledBack(m)) => (ItemState::RolledBack, m),
                Err(SiteError::Held(m)) => (ItemState::Skipped, m),
                Err(e) => (ItemState::Failed, e.to_string()),
            };
            self.mark(item.id, state, &msg);
            let outcome = match state {
                ItemState::Done => Outcome::Done,
                ItemState::Skipped => Outcome::Refused,
                _ => Outcome::Failed,
            };
            self.record(actor, item.site_id, &item.label, outcome, &msg);
        }
        // The versions changed: read them again so the screens are right.
        if ran && !content {
            let _ = self.refresh_inventory_inner(site).await;
        }
        self.pictures_after(id, site, updated, !broken).await;
    }

    /// The change left its site broken: what follows in the job doesn't run there.
    pub(crate) fn broke(&self, item: i64) {
        let _ = self.db(|c| c.execute("UPDATE job_items SET broke = 1 WHERE id = ?1", [item]));
    }

    /// The site this job's WordPress update broke.
    fn wordpress_broke(&self, id: i64) -> Option<String> {
        let action = serde_json::to_string(&Action::UpdateCore).expect("plain enum");
        self.db(|c| {
            c.query_row(
                "SELECT site_name FROM job_items WHERE job_id = ?1 AND broke AND action = ?2 LIMIT 1",
                params![id, action],
                |r| r.get(0),
            )
            .optional()
        })
        .ok()
        .flatten()
    }

    /// When the window opens again, for changes that have to wait for it. Read again each
    /// time: the clock moves, and a person can change the rules or press Run now.
    fn window_closed(
        &self,
        id: i64,
        site: i64,
        rest: &[JobItem],
    ) -> Result<Option<i64>, SiteError> {
        if !waits_for_window(rest)
            || self
                .db(|c| c.query_row("SELECT run_now FROM jobs WHERE id = ?1", [id], |r| r.get(0)))?
        {
            return Ok(None);
        }
        Ok(self.rules()?.opens(site))
    }

    /// The site answers, or something else does: this computer is online.
    async fn reaches(&self, site: &Site) -> bool {
        let started = Instant::now();
        self.load_page(site, &site.url, 1024).await.answered || self.online(site, started).await
    }

    pub(crate) fn site_lock(&self, id: i64) -> Arc<tokio::sync::Mutex<()>> {
        self.site_locks
            .lock()
            .unwrap()
            .entry(id)
            .or_default()
            .clone()
    }

    /// A job changes this site now.
    pub(crate) fn job_runs_on(&self, site: i64) -> bool {
        let running = self.running.lock().unwrap();
        running.values().any(|r| r.sites.contains(&site))
    }

    pub(crate) fn mark(&self, item: i64, state: ItemState, message: &str) {
        let _ = self.db(|c| set_item(c, item, state, message));
        let _ = self.changed.send(Changed::Jobs);
    }

    /// Jobs a closed app left unfinished: say how far each change got, instead of
    /// "running" forever. One that was sent is looked at later (`explain_interrupted`).
    pub fn close_unfinished_jobs(&self) -> Result<(), SiteError> {
        // Plans still waiting for a person stay waiting.
        let ids: Vec<i64> = self.db(|c| {
            c.prepare(
                "SELECT id FROM jobs WHERE (proposed_by = 'human' OR confirmed_at IS NOT NULL)
                 AND (finished_at IS NULL OR id IN
                      (SELECT job_id FROM job_items WHERE state = 'running'))",
            )?
            .query_map([], |r| r.get(0))?
            .collect()
        })?;
        for id in ids {
            let job = self.job(id)?;
            // A site it was in the middle of isn't gone on with by itself.
            let cut: HashSet<_> = job
                .items
                .iter()
                .filter(|i| i.state == ItemState::Running)
                .map(|i| i.site_id)
                .collect();
            for item in &job.items {
                let (state, message) = match item.state {
                    // It still waits for its window.
                    ItemState::Waiting
                        if item.queued_for.is_some() && !cut.contains(&item.site_id) =>
                    {
                        continue;
                    }
                    ItemState::Waiting => (ItemState::Skipped, CLOSED_BEFORE),
                    ItemState::Running if item.message == STEP_BEFORE => {
                        (ItemState::Skipped, CLOSED_BEFORE)
                    }
                    ItemState::Running if item.action.is_content() => (ItemState::Failed, CLOSED),
                    ItemState::Running => (ItemState::Failed, INTERRUPTED),
                    _ => continue,
                };
                self.db(|c| set_item(c, item.id, state, message))?;
                if state == ItemState::Failed {
                    self.record(
                        job.runner(),
                        item.site_id,
                        &item.label,
                        Outcome::Failed,
                        message,
                    );
                }
            }
            self.db(|c| {
                c.execute(
                    "UPDATE jobs SET finished_at = unixepoch() WHERE id = ?1 AND NOT EXISTS
                         (SELECT 1 FROM job_items WHERE job_id = ?1 AND state = 'waiting')",
                    [id],
                )
            })?;
        }
        Ok(())
    }

    /// Make one change on one site, as the operator. Returns what to tell the person.
    /// The only gate for updates: each goes through `update_safely`.
    async fn run_action(&self, id: i64, item: &JobItem) -> Result<String, SiteError> {
        let action = &item.action;
        if let Action::UpdateProduct { .. } = action {
            return self.run_product(id, action).await;
        }
        if action.is_content() {
            return self.run_content(id, action).await;
        }
        let site = self.site(id)?;
        if action.writes_files() && self.inventory_of(id)?.is_some_and(|i| i.needs_credentials) {
            return Err(plain(FTP_NEEDED));
        }
        if let Action::InstallZip {
            file,
            name,
            kind,
            activate,
            overwrite,
        } = action
        {
            if *overwrite && site.mode == Mode::ClassicMonks && has_tool(&site, "install-zip") {
                return self.update_safely(&site, item).await;
            }
            return self
                .install_zip(id, file, name, kind, *activate, *overwrite)
                .await
                .map(|out| installed_message(&out, name));
        }
        if site.mode == Mode::Basic {
            return self.run_basic(&site, action).await;
        }
        let (tool, args) = action.classic_monks();
        if !has_tool(&site, tool) {
            return Err(plain(format!(
                "This connection can't do that: it has no {tool} tool. Update Classic Monks on the site, or sign in again and tick the plugin and theme tool groups."
            )));
        }
        match action {
            Action::UpdatePlugin { .. } | Action::UpdateTheme { .. } | Action::UpdateCore => {
                return self.update_safely(&site, item).await;
            }
            Action::RollbackPlugin { .. } | Action::RollbackTheme { .. } => {
                return self.roll_back(&site, item).await;
            }
            _ => {}
        }
        let out = self.call_ability_inner(id, tool, args).await?;
        if out["updated"] == false {
            return Err(plain(done_message(&out)));
        }
        Ok(done_message(&out))
    }

    /// Core REST can activate, deactivate, delete and install from WordPress.org.
    async fn run_basic(&self, site: &Site, action: &Action) -> Result<String, SiteError> {
        use reqwest::Method;
        let (method, route, body) = match action {
            Action::ActivatePlugin { plugin } => (
                Method::POST,
                format!("/wp/v2/plugins/{}", rest_plugin(plugin)),
                json!({ "status": "active" }),
            ),
            Action::DeactivatePlugin { plugin } => (
                Method::POST,
                format!("/wp/v2/plugins/{}", rest_plugin(plugin)),
                json!({ "status": "inactive" }),
            ),
            Action::DeletePlugin { plugin } => (
                Method::DELETE,
                format!("/wp/v2/plugins/{}", rest_plugin(plugin)),
                Value::Null,
            ),
            Action::InstallPlugin { source, activate } if !is_link(source) => (
                Method::POST,
                "/wp/v2/plugins".to_string(),
                json!({ "slug": source, "status": if *activate { "active" } else { "inactive" } }),
            ),
            Action::InstallPlugin { .. } => {
                return Err(plain(
                    "Basic mode installs from WordPress.org only. Install the WP Sites HQ plugin, Classic Monks or Classic Monks Pro on the site to install from a link.",
                ));
            }
            _ => {
                return Err(plain(
                    "Basic mode can't do this. It needs the WP Sites HQ plugin, Classic Monks or Classic Monks Pro on the site.",
                ));
            }
        };
        let secret: AppPassword = self.load_secret(site.id)?;
        let url = rest_url(&site.api_url, &route);
        let reply = net::send(&self.limits, &site.url, Retry::Write, || {
            let req = self
                .http
                .request(method.clone(), &url)
                .basic_auth(&secret.username, Some(&secret.password));
            if body.is_null() { req } else { req.json(&body) }
        })
        .await?;
        match reply.status {
            200 | 201 => Ok("Done.".into()),
            401 => {
                self.mark_sign_in_again(site.id)?;
                Err(SiteError::SignInAgain)
            }
            s => {
                let said = reply
                    .json::<Value>()
                    .and_then(|v| v["message"].as_str().map(String::from));
                Err(plain(said.unwrap_or_else(|| {
                    net::explain_status(&reply)
                        .map_or_else(|| format!("The site answered {s}."), String::from)
                })))
            }
        }
    }
}

/// "1 change", "3 changes".
fn count(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

pub(crate) fn has_tool(site: &Site, tool: &str) -> bool {
    site.capabilities["abilities"]
        .as_array()
        .is_some_and(|a| a.iter().any(|t| t == tool))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testsite::TestSite;
    use crate::{Options, connect::SiteError};
    use std::time::Duration;

    async fn core() -> (tempfile::TempDir, Arc<Core>) {
        let home = tempfile::tempdir().unwrap();
        let opts = Options {
            keychain: Ok(keyring_core::mock::Store::new().unwrap()),
            ..Default::default()
        };
        let core = Core::start(home.path(), opts).await.unwrap();
        (home, core)
    }

    #[tokio::test]
    async fn try_finish_waits_for_nothing_and_gives_way_to_running_work() {
        let (_h, core) = core().await;
        let work = core.working().await;
        assert!(core.try_finish().is_none(), "site work is running");
        drop(work);
        let done = core.try_finish().expect("nothing runs");
        drop(done);
        // A dropped guard lets work start again.
        drop(core.working().await);
    }

    fn browser(url: &str) -> std::io::Result<()> {
        let url = url.to_string();
        tokio::spawn(async move { reqwest::get(url).await });
        Ok(())
    }

    async fn wait(core: &Core, job: i64) -> Job {
        for _ in 0..200 {
            let j = core.job(job).unwrap();
            if j.finished_at.is_some() {
                return j;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("job {job} didn't finish");
    }

    #[tokio::test]
    async fn one_post_goes_to_many_sites_and_entries_change_in_bulk() {
        let (_h, core) = core().await;
        let (a, b, c) = (
            TestSite::start().await,
            TestSite::start().await,
            TestSite::start().await,
        );
        let sa = core.add_site_oauth(&a.url, browser).await.unwrap();
        let sb = core.add_site_oauth(&b.url, browser).await.unwrap();
        let sc = core
            .add_site_basic(&c.url, "admin", "abcd efgh ijkl mnop qrst uvwx")
            .await
            .unwrap();
        let publish = Action::PublishPost {
            post_type: "post".into(),
            title: "Open on Sunday".into(),
            body: "<!-- wp:paragraph -->\n<p>From 9.</p>\n<!-- /wp:paragraph -->".into(),
            status: "publish".into(),
            date: None,
            terms: BTreeMap::from([("category".into(), vec!["News".into()])]),
        };
        let changes = [sa.id, sb.id, sc.id]
            .map(|site_id| Change {
                site_id,
                action: publish.clone(),
            })
            .to_vec();
        let snapshots = |s: &TestSite| {
            s.state()
                .calls
                .iter()
                .filter(|(t, _)| t == "get-site-snapshot")
                .count()
        };
        let before = snapshots(&a);
        let job = core.start_job("Publish on 3 sites", changes).await.unwrap();
        assert_eq!(job.items[0].label, "Publish \u{201c}Open on Sunday\u{201d}");
        let job = wait(&core, job.id).await;
        assert!(
            job.items.iter().all(|i| i.state == ItemState::Done),
            "{:?}",
            job.items
        );
        assert!(
            job.items[0].message.starts_with("Published at "),
            "{}",
            job.items[0].message
        );
        for site in [&a, &b, &c] {
            let st = site.state();
            let p = st
                .posts
                .iter()
                .find(|p| p["title"] == "Open on Sunday")
                .unwrap();
            assert_eq!(p["status"], "publish");
            assert!(st.terms.iter().any(|t| t["name"] == "News"));
        }
        assert_eq!(
            snapshots(&a),
            before,
            "a content job doesn't read plugins again"
        );

        // Bulk on one site: draft, trash and back.
        let id = a.state().posts[0]["id"].as_i64().unwrap();
        let entry = |action| Change {
            site_id: sa.id,
            action,
        };
        let (post_type, title) = (String::from("post"), String::from("Open on Sunday"));
        for (action, label, message) in [
            (
                Action::SetPostStatus {
                    post_type: post_type.clone(),
                    post_id: id,
                    title: title.clone(),
                    status: "draft".into(),
                },
                "Make \u{201c}Open on Sunday\u{201d} a draft",
                "Now a draft.",
            ),
            (
                Action::TrashPost {
                    post_type: post_type.clone(),
                    post_id: id,
                    title: title.clone(),
                },
                "Move \u{201c}Open on Sunday\u{201d} to the trash",
                "Moved to the trash.",
            ),
            (
                Action::UntrashPost {
                    post_type: post_type.clone(),
                    post_id: id,
                    title: title.clone(),
                },
                "Bring \u{201c}Open on Sunday\u{201d} back from the trash",
                "Back from the trash, a draft.",
            ),
        ] {
            let job = core.start_job("Bulk", vec![entry(action)]).await.unwrap();
            assert_eq!(job.items[0].label, label);
            let job = wait(&core, job.id).await;
            assert_eq!(job.items[0].message, message, "{label}");
        }

        // A scheduled one says when; Basic mode has no trash to bring back from.
        let later = Action::PublishPost {
            post_type: "post".into(),
            title: "Later".into(),
            body: String::new(),
            status: "publish".into(),
            date: Some("2027-01-01 09:00:00".into()),
            terms: BTreeMap::new(),
        };
        let back = Action::UntrashPost {
            post_type,
            post_id: 1,
            title,
        };
        let job = core
            .start_job(
                "Mixed",
                vec![
                    Change {
                        site_id: sb.id,
                        action: later,
                    },
                    Change {
                        site_id: sc.id,
                        action: back,
                    },
                ],
            )
            .await
            .unwrap();
        assert_eq!(
            job.items[0].label,
            "Schedule \u{201c}Later\u{201d} for 2027-01-01 09:00:00"
        );
        let job = wait(&core, job.id).await;
        assert_eq!(job.items[0].message, "Scheduled for 2027-01-01 09:00:00.");
        assert_eq!(job.items[1].state, ItemState::Failed);
        assert_eq!(job.items[1].message, crate::content::NEEDS_CM_HISTORY);
        assert_eq!(
            Action::PublishPost {
                post_type: "page".into(),
                title: "T".into(),
                body: String::new(),
                status: "pending".into(),
                date: None,
                terms: BTreeMap::new(),
            }
            .describe(&Inventory::default())
            .0,
            "Add \u{201c}T\u{201d} as a pending review entry"
        );
    }

    fn woo() -> String {
        "woocommerce/woocommerce.php".into()
    }

    #[test]
    fn snapshot_older_and_rest_read_the_same_way() {
        let snap = json!({
            "core": { "version": "7.1.3", "update": "7.1.4" },
            "plugins": [{ "plugin": "woocommerce/woocommerce.php", "name": "WooCommerce", "version": "10.2.0", "active": true, "auto_update": false, "update": "10.3.0" }],
            "themes": [{ "stylesheet": "bricks", "name": "Bricks", "version": "2.4.3", "active": true, "auto_update": false, "update": null }],
            "updates": { "translations": [{}, {}] },
            "filesystem": { "needs_credentials": true },
        });
        let inv = from_snapshot(&snap);
        assert_eq!(inv.wordpress_update.as_deref(), Some("7.1.4"));
        assert_eq!(inv.plugins[0].update.as_deref(), Some("10.3.0"));
        assert_eq!(inv.plugins[0].auto_update, Some(false));
        assert_eq!(inv.themes[0].update, None);
        assert_eq!(inv.translations, 2);
        assert!(inv.updates_known && inv.needs_credentials);

        let older = from_older(
            &json!({ "plugins": [{ "file": "woocommerce/woocommerce.php", "name": "WooCommerce", "version": "10.2.0", "active": false, "update_available": true, "available_version": "10.3.0" }] }),
            &json!({ "themes": [{ "stylesheet": "twentytwentyfive", "name": "Twenty Twenty-Five", "version": "1.2", "active": true, "update_version": "" }] }),
        );
        assert_eq!(older.plugins[0].id, woo());
        assert_eq!(older.plugins[0].update.as_deref(), Some("10.3.0"));
        assert_eq!(older.plugins[0].auto_update, None);
        assert!(!older.plugins[0].active);
        assert_eq!(older.themes[0].update, None);

        let rest = from_rest(
            &json!([{ "plugin": "woocommerce/woocommerce", "name": "WooCommerce", "version": "10.2.0", "status": "active" }]),
            &json!([{ "stylesheet": "twentytwentyfive", "name": { "rendered": "Twenty Twenty-Five" }, "version": "1.2", "status": "active" }]),
        );
        assert_eq!(rest.plugins[0].id, woo(), "same id as Classic Monks");
        assert_eq!(rest.themes[0].name, "Twenty Twenty-Five");
        assert!(!rest.updates_known);
        assert_eq!(rest_plugin(&woo()), "woocommerce/woocommerce");
    }

    #[test]
    fn only_newer_versions_are_offered_as_updates() {
        let n = |offer: &str, installed: &str| newer(Some(offer.into()), installed);
        assert_eq!(n("9.5.3", "9.5.3"), None, "same version");
        assert_eq!(n("9.5.2", "9.5.3"), None, "older");
        assert_eq!(n("1.0", "1.0.0"), None, "1.0 is 1.0.0");
        assert_eq!(n("9.5.4", "9.5.3").as_deref(), Some("9.5.4"));
        assert_eq!(n("9.5.10", "9.5.9").as_deref(), Some("9.5.10"));
        assert_eq!(n("2.1.0-beta", " 2.1.0-beta "), None, "same text");
        assert_eq!(n("2.1.0-beta", "2.0.9").as_deref(), Some("2.1.0-beta"));
        assert_eq!(
            n("1.2a", "1.2").as_deref(),
            Some("1.2a"),
            "can't order, kept"
        );
        assert_eq!(newer(None, "1.0"), None);

        // ASE Pro offers the installed version again (#48).
        let snap = json!({
            "core": { "version": "7.1.4", "update": "7.1.4" },
            "plugins": [{ "plugin": "ase/ase.php", "name": "ASE Pro", "version": "9.5.3", "active": true, "update": "9.5.3" }],
            "themes": [{ "stylesheet": "t", "name": "T", "version": "2.0", "active": true, "update": "1.9" }],
        });
        let inv = from_snapshot(&snap);
        assert_eq!(inv.wordpress_update, None);
        assert_eq!(inv.plugins[0].update, None);
        assert_eq!(inv.themes[0].update, None);

        let older = from_older(
            &json!({ "plugins": [{ "file": "ase/ase.php", "name": "ASE Pro", "version": "9.5.3", "active": true, "update_available": true, "available_version": "9.5.3" }] }),
            &json!({ "themes": [{ "stylesheet": "t", "name": "T", "version": "2.0", "active": true, "update_version": "2.0" }] }),
        );
        assert_eq!(older.plugins[0].update, None);
        assert_eq!(older.themes[0].update, None);
    }

    #[test]
    fn wordpress_org_search_is_read_and_unescaped() {
        let v = json!({ "plugins": [{ "slug": "wordpress-seo", "name": "Yoast SEO &#8211; Advanced SEO &amp; more", "version": "26.2", "active_installs": 10000000, "short_description": "It&#039;s &lt;b&gt; &bogus; &#x41;" }] });
        let f = found(&v);
        assert_eq!(f[0].name, "Yoast SEO \u{2013} Advanced SEO & more");
        assert_eq!(f[0].summary, "It's <b> &bogus; A");
        assert_eq!(f[0].active_installs, 10_000_000);
        assert_eq!(decode_entities("a & b &"), "a & b &");
    }

    #[test]
    fn actions_map_to_tools_and_say_what_they_do() {
        let inv = Inventory {
            wordpress: Some("7.1.3".into()),
            wordpress_update: Some("7.1.4".into()),
            plugins: vec![Item {
                id: woo(),
                name: "WooCommerce".into(),
                version: "10.2.0".into(),
                update: Some("10.3.0".into()),
                ..Default::default()
            }],
            ..Default::default()
        };
        let a = Action::UpdatePlugin { plugin: woo() };
        assert_eq!(a.classic_monks().0, "update-plugin");
        assert_eq!(
            a.describe(&inv),
            (
                "Update WooCommerce".into(),
                Some("10.2.0".into()),
                Some("10.3.0".into())
            )
        );
        let r = Action::RollbackPlugin {
            plugin: woo(),
            version: "9.9.0".into(),
        };
        assert_eq!(r.describe(&inv).0, "Roll back WooCommerce");
        assert_eq!(r.classic_monks().1["version"], "9.9.0");
        assert_eq!(
            Action::UpdateCore.describe(&inv).2.as_deref(),
            Some("7.1.4")
        );
        let link = Action::InstallPlugin {
            source: "https://x.test/a.zip".into(),
            activate: true,
        };
        assert_eq!(link.classic_monks().1["source_url"], "https://x.test/a.zip");
        let slug = Action::InstallPlugin {
            source: "akismet".into(),
            activate: false,
        };
        assert_eq!(
            slug.classic_monks().1,
            json!({ "slug": "akismet", "activate": false })
        );
        assert!(!Action::ActivatePlugin { plugin: woo() }.writes_files());
        assert!(Action::DeleteTheme { theme: "x".into() }.writes_files());
        assert_eq!(
            Action::DeletePlugin {
                plugin: "gone/gone.php".into()
            }
            .describe(&inv)
            .0,
            "Delete gone/gone.php",
            "an unknown plugin is named by its file"
        );
        let json = serde_json::to_value(&a).unwrap();
        assert_eq!(json, json!({ "do": "update_plugin", "plugin": woo() }));
    }

    #[tokio::test]
    async fn inventory_is_read_and_kept() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        let s = core.add_site_oauth(&site.url, browser).await.unwrap();
        let inv = core.refresh_inventory(s.id).await.unwrap();
        assert_eq!(inv.plugins[0].id, woo());
        let all = core.inventories().unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].inventory, inv);
        assert!(all[0].fetched_at > 0);
    }

    async fn update_woo(core: &Arc<Core>, site: i64) -> JobItem {
        let job = core
            .start_job(
                "Update WooCommerce",
                vec![Change {
                    site_id: site,
                    action: Action::UpdatePlugin { plugin: woo() },
                }],
            )
            .await
            .unwrap();
        wait(core, job.id).await.items.remove(0)
    }

    #[tokio::test]
    async fn a_safe_update_that_breaks_the_site_is_rolled_back_with_the_reason() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        let s = core.add_site_oauth(&site.url, browser).await.unwrap();
        core.refresh_inventory(s.id).await.unwrap();

        // The new version fatals: the site puts the old one back in the same request.
        site.state().update_fatals = true;
        let item = update_woo(&core, s.id).await;
        assert_eq!(item.state, ItemState::RolledBack, "{}", item.message);
        assert!(
            item.message
                .starts_with("Rolled back to 10.2.0. The home page answered 500"),
            "{}",
            item.message
        );
        assert!(item.message.contains("Call to undefined function boom()"));
        let calls = site.state().calls.clone();
        let at = calls.iter().position(|c| c.0 == "update-plugin").unwrap();
        assert_eq!(calls[at].1["safe"], true);
        assert_eq!(calls[at].1["expect_version"], "10.3.0");
        assert!(calls[..at].iter().any(|c| c.0 == "get-http-status"));
        assert!(
            calls[at..].iter().any(|c| c.0 == "get-http-status"),
            "loaded again before it is called rolled back"
        );
        assert_eq!(site.state().plugins[0]["version"], "10.2.0");
        let log = core.activity_log(None).unwrap();
        assert_eq!(
            (log[0].outcome, log[0].detail.as_str()),
            (Outcome::Failed, item.message.as_str())
        );

        // Only a visitor sees it: WP Sites HQ rolls back over MCP.
        site.state().update_breaks_home = true;
        let item = update_woo(&core, s.id).await;
        assert_eq!(item.state, ItemState::RolledBack, "{}", item.message);
        assert_eq!(
            item.message,
            "Rolled back to 10.2.0. The home page answered 500 after the update: PHP Fatal error: Uncaught Error in ABSPATH/wp-content/plugins/x/x.php on line 3."
        );
        assert!(
            site.state()
                .calls
                .iter()
                .any(|c| c.0 == "restore-previous-version")
        );
        assert_eq!(site.state().plugins[0]["version"], "10.2.0");

        // A fatal error in the log after the update, from this plugin only.
        site.state().error_log =
            vec!["PHP Fatal error: from before in plugins/woocommerce/a.php".into()];
        site.state().log_on_update =
            Some("PHP Fatal error: elsewhere in ABSPATH/wp-content/plugins/other/x.php:3".into());
        let item = update_woo(&core, s.id).await;
        assert_eq!(item.state, ItemState::Done, "{}", item.message);
        site.state().plugins[0]["update"] = json!("10.4.0");
        let line = "[28-Oct-2026 10:00:00 UTC] PHP Fatal error:  Uncaught TypeError in ABSPATH/wp-content/plugins/woocommerce/src/x.php:9";
        site.state().log_on_update = Some(line.into());
        core.refresh_inventory(s.id).await.unwrap();
        let item = update_woo(&core, s.id).await;
        assert_eq!(item.state, ItemState::RolledBack, "{}", item.message);
        assert_eq!(
            item.message,
            format!(
                "Rolled back to 10.3.0. The error log got a new fatal error after the update: {}.",
                line.trim_start_matches("[28-Oct-2026 10:00:00 UTC] ")
            )
        );
    }

    #[tokio::test]
    async fn a_safe_update_needs_a_working_site_first_and_older_sites_are_checked_from_here() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        let s = core.add_site_oauth(&site.url, browser).await.unwrap();
        core.refresh_inventory(s.id).await.unwrap();
        site.state().home_status = 500;
        let item = update_woo(&core, s.id).await;
        assert_eq!(item.state, ItemState::Failed);
        assert!(
            item.message.starts_with(
                "Not updated: the site wasn't working before the update (PHP Fatal error"
            ),
            "{}",
            item.message
        );
        assert_eq!(
            site.state().plugins[0]["version"],
            "10.2.0",
            "nothing changed"
        );

        site.state().home_status = 200;
        site.state().no_safe_tools = true;
        let s = core.sign_in_again_oauth(s.id, browser).await.unwrap();
        let item = update_woo(&core, s.id).await;
        assert_eq!(
            (item.state, item.message.as_str()),
            (ItemState::Done, "Updated. The home page works.")
        );
    }

    #[tokio::test]
    async fn a_job_updates_two_sites_then_one_rolls_back() {
        let (_h, core) = core().await;
        let (a, b) = (TestSite::start().await, TestSite::start().await);
        let sa = core.add_site_oauth(&a.url, browser).await.unwrap();
        let sb = core.add_site_oauth(&b.url, browser).await.unwrap();
        for s in [sa.id, sb.id] {
            core.refresh_inventory(s).await.unwrap();
        }
        let events = core.subscribe();
        let job = core
            .start_job(
                "Update WooCommerce on 2 sites",
                [sa.id, sb.id]
                    .map(|site_id| Change {
                        site_id,
                        action: Action::UpdatePlugin { plugin: woo() },
                    })
                    .to_vec(),
            )
            .await
            .unwrap();
        assert_eq!(job.items.len(), 2);
        assert_eq!(job.items[0].label, "Update WooCommerce");
        assert_eq!(
            (
                job.items[0].from_version.as_deref(),
                job.items[0].to_version.as_deref()
            ),
            (Some("10.2.0"), Some("10.3.0"))
        );
        let job = wait(&core, job.id).await;
        assert!(
            job.items.iter().all(|i| i.state == ItemState::Done),
            "{:?}",
            job.items
        );
        assert_eq!(job.items[0].message, "Updated. The home page works.");
        assert!(!events.is_empty(), "the screens were told");
        for s in [sa.id, sb.id] {
            let inv = core.inventory_of(s).unwrap().unwrap();
            assert_eq!(inv.plugins[0].version, "10.3.0", "read again after the job");
            assert_eq!(inv.plugins[0].update, None);
        }

        let versions = core.plugin_versions(sa.id, &woo()).await.unwrap();
        assert_eq!(versions["versions"][1]["version"], "10.2.0");
        let back = core
            .start_job(
                "Roll back WooCommerce",
                vec![Change {
                    site_id: sa.id,
                    action: Action::RollbackPlugin {
                        plugin: woo(),
                        version: "10.2.0".into(),
                    },
                }],
            )
            .await
            .unwrap();
        let back = wait(&core, back.id).await;
        assert_eq!(
            back.items[0].state,
            ItemState::Done,
            "{}",
            back.items[0].message
        );
        assert_eq!(back.items[0].from_version.as_deref(), Some("10.3.0"));
        assert_eq!(
            core.inventory_of(sa.id).unwrap().unwrap().plugins[0].version,
            "10.2.0"
        );
        assert_eq!(
            core.inventory_of(sb.id).unwrap().unwrap().plugins[0].version,
            "10.3.0"
        );
        assert_eq!(core.jobs(10).unwrap()[0].id, back.id, "newest first");
    }

    #[tokio::test]
    async fn a_failed_change_says_why_and_the_rest_still_run() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        let s = core.add_site_oauth(&site.url, browser).await.unwrap();
        core.refresh_inventory(s.id).await.unwrap();
        site.state().fail_tool = Some("update-plugin".into());
        let job = core
            .start_job(
                "Two changes",
                vec![
                    Change {
                        site_id: s.id,
                        action: Action::UpdatePlugin { plugin: woo() },
                    },
                    Change {
                        site_id: s.id,
                        action: Action::DeactivatePlugin { plugin: woo() },
                    },
                    Change {
                        site_id: s.id,
                        action: Action::UpdateTheme {
                            theme: "missing".into(),
                        },
                    },
                ],
            )
            .await
            .unwrap();
        let job = wait(&core, job.id).await;
        assert_eq!(job.items[0].state, ItemState::Failed);
        assert_eq!(job.items[0].message, "The update could not be installed.");
        assert_eq!(job.items[1].state, ItemState::Done);
        assert!(
            job.items[2].message.contains("It isn't installed."),
            "{}",
            job.items[2].message
        );
        assert!(!core.inventory_of(s.id).unwrap().unwrap().plugins[0].active);
        assert!(core.start_job("none", vec![]).await.is_err());
    }

    #[tokio::test]
    async fn one_job_at_a_time_per_site_and_unreadable_changes_never_run() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        let s = core.add_site_oauth(&site.url, browser).await.unwrap();
        core.refresh_inventory(s.id).await.unwrap();
        let deactivate = Change {
            site_id: s.id,
            action: Action::DeactivatePlugin { plugin: woo() },
        };
        // Another job holds the site: this one waits for it.
        let lock = core.site_lock(s.id);
        let held = lock.lock().await;
        let job = core
            .start_job("Wait", vec![deactivate.clone()])
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(core.job(job.id).unwrap().items[0].state, ItemState::Waiting);
        drop(held);
        assert_eq!(wait(&core, job.id).await.items[0].state, ItemState::Done);

        // An agent's plan whose saved change no longer reads fails; nothing is sent.
        let plan = core.propose_plan("x", vec![deactivate], None).unwrap();
        core.db(|c| {
            c.execute(
                "UPDATE job_items SET action = '{\"do\":\"renamed\"}' WHERE job_id = ?1",
                [plan.id],
            )
        })
        .unwrap();
        let called = || {
            site.state()
                .calls
                .iter()
                .filter(|(t, _)| t == "deactivate-plugin")
                .count()
        };
        let calls = called();
        core.confirm_plan(plan.id).await.unwrap();
        let done = wait(&core, plan.id).await;
        assert_eq!(done.items[0].state, ItemState::Failed);
        assert_eq!(done.items[0].message, UNREADABLE);
        assert_eq!(called(), calls);
        assert_eq!(status_word("future"), "scheduled entry");
    }

    #[tokio::test]
    async fn sites_that_need_ftp_details_are_not_touched() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        let s = core.add_site_oauth(&site.url, browser).await.unwrap();
        site.state().needs_credentials = true;
        core.refresh_inventory(s.id).await.unwrap();
        let job = core
            .start_job(
                "x",
                vec![Change {
                    site_id: s.id,
                    action: Action::UpdatePlugin { plugin: woo() },
                }],
            )
            .await
            .unwrap();
        let job = wait(&core, job.id).await;
        assert!(
            job.items[0].message.contains("FTP"),
            "{}",
            job.items[0].message
        );
        assert!(site.state().calls.iter().all(|(t, _)| t != "update-plugin"));
    }

    #[tokio::test]
    async fn basic_mode_reads_and_changes_plugins_over_rest() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        let s = core
            .add_site_basic(&site.url, "admin", "abcd efgh ijkl mnop qrst uvwx")
            .await
            .unwrap();
        let inv = core.refresh_inventory(s.id).await.unwrap();
        assert_eq!(inv.plugins[0].id, woo());
        assert!(!inv.updates_known);
        let job = core
            .start_job(
                "Basic",
                vec![
                    Change {
                        site_id: s.id,
                        action: Action::DeactivatePlugin { plugin: woo() },
                    },
                    Change {
                        site_id: s.id,
                        action: Action::InstallPlugin {
                            source: "akismet".into(),
                            activate: false,
                        },
                    },
                    Change {
                        site_id: s.id,
                        action: Action::InstallPlugin {
                            source: "https://x.test/a.zip".into(),
                            activate: false,
                        },
                    },
                    Change {
                        site_id: s.id,
                        action: Action::UpdatePlugin { plugin: woo() },
                    },
                    Change {
                        site_id: s.id,
                        action: Action::DeletePlugin {
                            plugin: "akismet/akismet.php".into(),
                        },
                    },
                ],
            )
            .await
            .unwrap();
        let job = wait(&core, job.id).await;
        let states: Vec<_> = job.items.iter().map(|i| i.state).collect();
        use ItemState::*;
        assert_eq!(
            states,
            [Done, Done, Failed, Failed, Done],
            "{:?}",
            job.items
        );
        assert!(
            job.items[3]
                .message
                .contains("needs the WP Sites HQ plugin, Classic Monks or Classic Monks Pro")
        );
        let inv = core.inventory_of(s.id).unwrap().unwrap();
        assert!(!inv.plugins[0].active);
        assert_eq!(inv.plugins.len(), 1, "installed, then deleted");

        site.state().app_password = "revoked".into();
        let job = core
            .start_job(
                "x",
                vec![Change {
                    site_id: s.id,
                    action: Action::ActivatePlugin { plugin: woo() },
                }],
            )
            .await
            .unwrap();
        let job = wait(&core, job.id).await;
        assert!(matches!(job.items[0].message.as_str(), m if m.contains("Sign in again")));
        assert!(core.site(s.id).unwrap().sign_in_again);
    }

    #[tokio::test]
    async fn agents_read_but_their_changes_are_refused_before_anything_is_sent() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        let s = core.add_site_oauth(&site.url, browser).await.unwrap();
        let read = core
            .agent_call(&s.url, "get-site-snapshot", json!({}))
            .await
            .unwrap();
        assert_eq!(read["plugins"][0]["plugin"], woo());
        let calls = site.state().calls.len();
        let err = core
            .agent_call(
                &s.id.to_string(),
                "activate-plugin",
                json!({ "plugin_file": woo() }),
            )
            .await
            .unwrap_err();
        assert!(
            matches!(&err, SiteError::Plain(m) if m == NO_AGENT_ACCESS),
            "{err}"
        );
        assert_eq!(site.state().calls.len(), calls, "nothing reached the site");
        assert!(
            core.agent_call("nope", "get-posts", json!({}))
                .await
                .is_err()
        );
        assert!(
            core.agent_call(&s.url, "no-such-tool", json!({}))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn a_site_that_asks_for_approval_says_so_to_a_person() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        let s = core.add_site_oauth(&site.url, browser).await.unwrap();
        core.refresh_inventory(s.id).await.unwrap();
        // An older Classic Monks with no operator grants gates the app too.
        site.state().operator = false;
        let change = Change {
            site_id: s.id,
            action: Action::UpdatePlugin { plugin: woo() },
        };
        let job = core.start_job("Update", vec![change]).await.unwrap();
        let job = wait(&core, job.id).await;
        assert_eq!(job.items[0].state, ItemState::Failed);
        assert_eq!(
            job.items[0].message,
            format!(
                "{NEEDS_APPROVAL} {}/wp-admin/admin.php?page=cm-ai-approve&op=40, then try this change again.",
                site.url
            )
        );
    }

    #[tokio::test]
    async fn unfinished_jobs_are_closed_with_a_reason() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        let s = core.add_site_oauth(&site.url, browser).await.unwrap();
        let id = core
            .db(|c| {
                c.execute("INSERT INTO jobs (title) VALUES ('left')", [])?;
                let job = c.last_insert_rowid();
                c.execute(
                    "INSERT INTO job_items (job_id, site_id, site_name, action, label, state) VALUES (?1, ?2, 'x', '{\"do\":\"update_core\"}', 'Update WordPress', 'running')",
                    params![job, s.id],
                )?;
                Ok(job)
            })
            .unwrap();
        core.close_unfinished_jobs().unwrap();
        let job = core.job(id).unwrap();
        assert!(job.finished_at.is_some());
        assert_eq!(job.items[0].state, ItemState::Failed);
        assert_eq!(job.items[0].action, Action::UpdateCore);
        assert_eq!(job.items[0].message, INTERRUPTED);
    }

    #[tokio::test]
    async fn a_declined_plan_never_runs_and_plans_name_what_the_site_has() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        let s = core.add_site_oauth(&site.url, browser).await.unwrap();
        let change = |plugin: &str| Change {
            site_id: s.id,
            action: Action::UpdatePlugin {
                plugin: plugin.into(),
            },
        };
        let err = core
            .propose_plan("x", vec![change("nope")], None)
            .unwrap_err();
        assert_eq!(
            err.to_string(),
            "Test Site has no plugin nope. List its plugins and themes first."
        );
        assert!(core.propose_plan("x", vec![], None).is_err());
        // Content, products, zips and installs from a link stay with a person.
        for action in [
            json!({"do": "trash_post", "post_type": "page", "post_id": 2, "title": "Old draft"}),
            json!({"do": "publish_post", "post_type": "post", "title": "x", "body": "x", "status": "publish"}),
            json!({"do": "set_post_status", "post_type": "post", "post_id": 2, "title": "x", "status": "draft"}),
            json!({"do": "untrash_post", "post_type": "post", "post_id": 2, "title": "x"}),
            json!({"do": "update_product", "product_id": 2, "name": "x", "regular_price": "1"}),
            json!({"do": "install_zip", "file": "x.zip", "name": "x", "kind": "plugin", "activate": true, "overwrite": true}),
            json!({"do": "install_plugin", "source": "http://example.test/x.zip", "activate": true}),
            json!({"do": "install_plugin", "source": "", "activate": false}),
        ] {
            let action: Action = serde_json::from_value(action).unwrap();
            let err = core
                .propose_plan(
                    "x",
                    vec![Change {
                        site_id: s.id,
                        action,
                    }],
                    None,
                )
                .unwrap_err();
            assert_eq!(err.to_string(), AGENT_PLAN_ONLY);
        }
        let slug = Action::InstallPlugin {
            source: "classic-editor".into(),
            activate: false,
        };
        assert!(slug.agent_may_propose());
        assert!(
            core.propose_plan("x", vec![change("WooCommerce"); PLAN_MAX + 1], None)
                .is_err()
        );
        let plan = core
            .propose_plan(" ", vec![change("WooCommerce")], None)
            .unwrap();
        assert_eq!(plan.title, "Plan from an AI agent");
        assert_eq!(plan.agent_app, None);
        // The AI app's name for itself is untrusted: no control characters, trimmed, capped.
        let named = |app: &str| {
            let p = core
                .propose_plan("x", vec![change("WooCommerce")], Some(app))
                .unwrap();
            core.decline_plan(p.id).unwrap();
            p.agent_app
        };
        assert_eq!(named("  Claude\n").as_deref(), Some("Claude"));
        assert_eq!(named(&"x".repeat(100)).unwrap().len(), 60);
        assert_eq!(named(" \u{7} "), None);
        let declined = core.decline_plan(plan.id).unwrap();
        assert!(declined.declined_at.is_some() && declined.finished_at.is_some());
        assert!(core.confirm_plan(plan.id).await.is_err());
        assert!(core.decline_plan(plan.id).is_err());
        // A plan nobody answers in 7 days expires: listed as expired, never runnable.
        let old = core
            .propose_plan("Old", vec![change("WooCommerce")], None)
            .unwrap();
        assert!(!old.expired);
        core.db(|c| {
            c.execute(
                "UPDATE jobs SET created_at = unixepoch() - ?2 WHERE id = ?1",
                params![old.id, PLAN_TTL + 1],
            )
        })
        .unwrap();
        let waiting = core.waiting_plans().unwrap();
        assert!(waiting.iter().any(|j| j.id == old.id && j.expired));
        let err = core.confirm_plan(old.id).await.unwrap_err();
        assert_eq!(err.to_string(), PLAN_EXPIRED);
        assert!(core.job(old.id).unwrap().confirmed_at.is_none());
        let removed = core.decline_plan(old.id).unwrap();
        assert!(!removed.expired && removed.declined_at.is_some());
        assert!(core.waiting_plans().unwrap().is_empty());
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!site.state().calls.iter().any(|(t, _)| t == "update-plugin"));
        // A person's own job is theirs in the log.
        let job = core
            .start_job("Update WooCommerce", vec![change(&woo())])
            .await
            .unwrap();
        assert_eq!(job.proposed_by, Actor::Human);
        assert!(job.confirmed_at.is_some());
        wait(&core, job.id).await;
        let log = core.activity_log(None).unwrap();
        assert_eq!(log[0].actor, Actor::Human);
        assert_eq!(log[0].what, "Update WooCommerce");
        assert_eq!(log[0].site_name, "Test Site");
        assert!(
            log.iter()
                .any(|e| e.what == "Declined the plan: Plan from an AI agent")
        );
        assert!(
            log.iter()
                .any(|e| e.what == "Removed the expired plan: Old")
        );
        let older = core.activity_log(Some(log[0].id)).unwrap();
        assert_eq!(older.len(), log.len() - 1);
    }
}
