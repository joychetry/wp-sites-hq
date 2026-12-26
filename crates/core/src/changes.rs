// SPDX-License-Identifier: GPL-3.0-or-later
//! "What's new": what changed between the installed version and the offered one, in the
//! maker's own words. WordPress.org's HTML is turned into plain text here; a window never
//! gets any of it. Asked for when a person opens it, and kept a day.

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Core;
use crate::connect::{SiteError, plain};
use crate::fleet::decode_entities;
use crate::net::{self, Retry};
use crate::security::version_cmp;
use crate::wporg::{plugin_slug, valid};

/// The most text a window is given.
const MAX: usize = 20_000;
const KEEP: i64 = 86_400;
const NOT_SHARED: &str = "This maker doesn't share its changes with WordPress.";

/// One version's changes. Lines that start with "• " are a list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    pub version: String,
    /// As the maker wrote it; often empty.
    pub date: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Changes {
    /// Newest first.
    pub releases: Vec<Release>,
    /// What to say instead of, or below, the releases.
    pub note: String,
    pub link: Option<String>,
}

/// What WordPress.org answered about a plugin.
#[derive(Default, Serialize, Deserialize)]
struct Known {
    /// Its newest version there; empty: it isn't there.
    version: String,
    releases: Vec<Release>,
}

/// HTML as lines of plain text; list items start with "• ".
fn lines(html: &str) -> Vec<String> {
    let mut out = String::new();
    let mut rest = html;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i].replace(['\n', '\r'], " "));
        rest = &rest[i..];
        if let Some(r) = rest.strip_prefix("<!--") {
            rest = r.find("-->").map_or("", |e| &r[e + 3..]);
            continue;
        }
        let Some(end) = rest.find('>') else {
            rest = "";
            break;
        };
        let tag = rest[1..end].to_ascii_lowercase();
        let name = tag
            .trim_start_matches('/')
            .split(|c: char| !c.is_ascii_alphanumeric())
            .next()
            .unwrap_or_default()
            .to_string();
        rest = &rest[end + 1..];
        match name.as_str() {
            "script" | "style" | "iframe" if !tag.starts_with('/') => {
                let close = format!("</{name}");
                // ASCII only, so the places in both are the same.
                rest = rest
                    .to_ascii_lowercase()
                    .find(&close)
                    .map_or("", |e| &rest[e..]);
            }
            "li" if !tag.starts_with('/') => out.push_str("\n• "),
            "p" | "br" | "div" | "ul" | "ol" | "li" | "tr" | "pre" | "blockquote" | "h1" | "h2"
            | "h3" | "h4" | "h5" | "h6"
                // "• " and its first paragraph are one line.
                if !out.ends_with("• ") =>
            {
                out.push('\n');
            }
            _ => {}
        }
    }
    out.push_str(&rest.replace(['\n', '\r'], " "));
    out.lines()
        .map(|l| {
            let clean: String = decode_entities(l)
                .chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .filter(|c| !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'))
                .collect();
            clean.split_whitespace().collect::<Vec<_>>().join(" ")
        })
        .filter(|l| !l.is_empty() && l != "•")
        .collect()
}

/// "10.3.0 2026-10-01", "Version 4.4 – 12 May", "= 2.1 =": the version and what follows it.
fn heading(line: &str) -> Option<(String, String)> {
    if line.starts_with('•') || line.chars().count() > 80 {
        return None;
    }
    let l = line.trim_matches(['=', '[', ' ']);
    let l = match l.get(..7) {
        Some(w) if w.eq_ignore_ascii_case("version") => l[7..].trim_start_matches([':', ' ']),
        _ => l,
    };
    let l = l.strip_prefix(['v', 'V']).unwrap_or(l);
    let end = l
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+')))
        .unwrap_or(l.len());
    let version = l[..end].trim_end_matches(['.', '-']);
    let numbers = version.starts_with(|c: char| c.is_ascii_digit()) && version.contains('.');
    let after = l[end..].trim_matches(|c: char| !c.is_alphanumeric());
    // "5.3 or later is required" is a sentence; a date has a number in it.
    (numbers && (after.is_empty() || after.contains(|c: char| c.is_ascii_digit())))
        .then(|| (version.to_string(), after.to_string()))
}

fn releases(html: &str) -> Vec<Release> {
    let mut out: Vec<Release> = vec![];
    for line in lines(html) {
        match (heading(&line), out.last_mut()) {
            (Some((version, date)), _) => out.push(Release {
                version,
                date,
                text: String::new(),
            }),
            (None, Some(r)) => {
                if !r.text.is_empty() {
                    r.text.push('\n');
                }
                r.text.push_str(&line);
            }
            // Words above the first version are about none of them.
            (None, None) => {}
        }
    }
    out
}

/// The versions above `from` and up to `to`, newest first, no longer than a window shows.
fn between(all: &[Release], from: &str, to: &str) -> (Vec<Release>, bool) {
    let mut out: Vec<Release> = all
        .iter()
        .filter(|r| version_cmp(&r.version, from).is_gt() && version_cmp(&r.version, to).is_le())
        .cloned()
        .collect();
    out.sort_by(|a, b| version_cmp(&b.version, &a.version));
    let (mut left, mut cut) = (MAX, false);
    out.retain_mut(|r| {
        let has = r.text.chars().count();
        if left == 0 {
            cut = true;
            return false;
        }
        if has > left {
            cut = true;
            r.text = r.text.chars().take(left).collect();
        }
        left -= has.min(left);
        true
    });
    (out, cut)
}

impl Core {
    /// What changed in `package` (plugin, theme or core) from the installed version to the
    /// offered one.
    pub async fn package_changes(
        &self,
        kind: &str,
        package: &str,
        from: &str,
        to: &str,
    ) -> Result<Changes, SiteError> {
        let only = |note: &str, link: Option<String>| Changes {
            releases: vec![],
            note: note.into(),
            link,
        };
        if kind == "core" {
            let page = to.trim().replace('.', "-");
            let ok =
                !page.is_empty() && page.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
            let link = ok.then(|| {
                format!("https://wordpress.org/documentation/wordpress-version/version-{page}/")
            });
            return Ok(only(
                "WordPress describes each release on its own page.",
                link,
            ));
        }
        let slug = plugin_slug(package);
        // WordPress.org keeps no list of changes for themes.
        if kind != "plugin" || !valid(slug) {
            return Ok(only(NOT_SHARED, None));
        }
        let known = self.known_changes(slug, to).await?;
        // Another plugin with the same folder name isn't this one.
        if known.version.is_empty() || version_cmp(&known.version, to).is_lt() {
            return Ok(only(NOT_SHARED, None));
        }
        let link = Some(format!("https://wordpress.org/plugins/{slug}/#developers"));
        let (releases, cut) = between(&known.releases, from, to);
        let note = match (releases.is_empty(), cut) {
            (true, _) => "WordPress.org has no list of changes for these versions.",
            (_, true) => "This is the first part. The rest is on WordPress.org.",
            _ => "",
        };
        Ok(Changes {
            releases,
            note: note.into(),
            link,
        })
    }

    async fn known_changes(&self, slug: &str, to: &str) -> Result<Known, SiteError> {
        let key = format!("changes/{slug}");
        let kept: Option<String> = self.db(|c| {
            c.query_row(
                "SELECT body FROM lookups WHERE key = ?1 AND fetched_at BETWEEN unixepoch() - ?2 AND unixepoch()",
                params![key, KEEP],
                |r| r.get(0),
            )
            .optional()
        })?;
        if let Some(k) = kept.and_then(|b| serde_json::from_str::<Known>(&b).ok())
            // Released since: what was kept doesn't have it yet.
            && (k.version.is_empty() || version_cmp(&k.version, to).is_ge())
        {
            return Ok(k);
        }
        let no_answer = || plain("WordPress.org didn't answer.");
        let reply = net::send(&self.limits, "api.wordpress.org", Retry::ReadOnly, || {
            self.http
                .get(format!("{}/plugins/info/1.2/", self.feeds.wordpress_org))
                .query(&[
                    ("action", "plugin_information"),
                    ("request[slug]", slug),
                    ("request[fields][sections]", "1"),
                    ("request[fields][reviews]", "0"),
                    ("request[fields][versions]", "0"),
                    ("request[fields][screenshots]", "0"),
                ])
        })
        .await
        .map_err(|_| no_answer())?;
        let v = reply.json::<Value>().ok_or_else(no_answer)?;
        let known = match (reply.status, v["version"].as_str()) {
            (200, Some(version)) => Known {
                version: version.into(),
                releases: releases(v["sections"]["changelog"].as_str().unwrap_or_default()),
            },
            // "Plugin not found.", or closed there.
            (200 | 404, None) if v["error"].is_string() => Known::default(),
            _ => return Err(no_answer()),
        };
        let body = serde_json::to_string(&known).expect("plain struct");
        self.db(|c| {
            c.execute(
                "INSERT INTO lookups (key, fetched_at, body) VALUES (?1, unixepoch(), ?2)
                 ON CONFLICT (key) DO UPDATE SET fetched_at = excluded.fetched_at, body = excluded.body",
                params![key, body],
            )
        })?;
        Ok(known)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Options;
    use crate::security::Feeds;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn html_comes_out_as_plain_text() {
        let html = "Intro <b>words</b>\n<h4>2.1 &#8211; 2026-12-21</h4>\n<ul>\n<li>Fix: one &amp; two (<a href=\"javascript:alert(1)\" onclick='x()'>#1</a>)</li>\n<li><p>Second</p></li>\n</ul>
            <script>alert('<li>x</li>')</script><style>p{}</style><!-- <li>hidden</li> --><img src=x onerror=alert(1)>
            <h4>Enhancements</h4><p>5.3 or later is required.<br>Line\u{202e} two</p><h4>Version 2.0</h4><p>&lt;script&gt;kept as words&lt;/script&gt;</p><p><strong>= 1.9 =</strong></p><ul><li>Old</li></ul><p>unclosed <b";
        let r = releases(html);
        assert_eq!(
            r,
            [
                Release {
                    version: "2.1".into(),
                    date: "2026-12-21".into(),
                    text: "• Fix: one & two (#1)\n• Second\nEnhancements\n5.3 or later is required.\nLine two".into()
                },
                Release {
                    version: "2.0".into(),
                    date: String::new(),
                    text: "<script>kept as words</script>".into()
                },
                Release {
                    version: "1.9".into(),
                    date: String::new(),
                    text: "• Old\nunclosed".into()
                }
            ]
        );
    }

    #[test]
    fn only_the_versions_in_between_newest_first_and_never_too_much() {
        let all: Vec<Release> = ["1.8", "2.1", "2.0", "1.9"]
            .iter()
            .map(|v| Release {
                version: v.to_string(),
                date: String::new(),
                text: "x".repeat(15_000),
            })
            .collect();
        let (r, cut) = between(&all, "1.8", "2.0");
        assert_eq!(
            r.iter().map(|r| &*r.version).collect::<Vec<_>>(),
            ["2.0", "1.9"]
        );
        assert!(cut);
        assert_eq!(r.iter().map(|r| r.text.len()).sum::<usize>(), MAX);
        assert_eq!(between(&all, "2.1", "2.2").0, []);
    }

    #[tokio::test]
    async fn asked_once_a_day_and_a_maker_who_shares_nothing_is_said() {
        let hits = Arc::new(AtomicUsize::new(0));
        let h = hits.clone();
        let app = axum::Router::new().route(
            "/plugins/info/1.2/",
            axum::routing::get(move |q: axum::extract::Query<std::collections::HashMap<String, String>>| {
                h.fetch_add(1, Ordering::SeqCst);
                async move {
                    use axum::response::IntoResponse;
                    match q["request[slug]"].as_str() {
                        "shop" => axum::Json(serde_json::json!({ "version": "2.0", "sections": { "changelog": "<h4>2.0</h4><ul><li>New</li></ul><h4>1.0</h4><p>First</p>" } })).into_response(),
                        "broken" => (axum::http::StatusCode::BAD_GATEWAY, "<html>").into_response(),
                        _ => (axum::http::StatusCode::NOT_FOUND, axum::Json(serde_json::json!({ "error": "Plugin not found." }))).into_response(),
                    }
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let home = tempfile::tempdir().unwrap();
        let opts = Options {
            feeds: Feeds {
                wordpress_org: url,
                ..Default::default()
            },
            ..Default::default()
        };
        let core = Core::start(home.path(), opts).await.unwrap();
        for _ in 0..2 {
            let c = core
                .package_changes("plugin", "shop/shop.php", "1.0", "2.0")
                .await
                .unwrap();
            assert_eq!(
                (
                    c.releases.len(),
                    c.releases[0].text.as_str(),
                    c.note.as_str()
                ),
                (1, "• New", "")
            );
            assert_eq!(
                c.link.as_deref(),
                Some("https://wordpress.org/plugins/shop/#developers")
            );
        }
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        // Not there; there under the same name with older versions; a theme; no name to ask for.
        for (kind, id, to) in [
            ("plugin", "premium/premium.php", "2.0"),
            ("plugin", "shop/shop.php", "3.0"),
            ("theme", "bricks", "2.0"),
            ("plugin", "../etc/passwd", "2.0"),
        ] {
            let c = core.package_changes(kind, id, "1.0", to).await.unwrap();
            assert_eq!(
                (c.releases.len(), c.note.as_str(), c.link),
                (0, NOT_SHARED, None),
                "{id}"
            );
        }
        let c = core
            .package_changes("core", "wordpress", "7.1", "7.2.1")
            .await
            .unwrap();
        assert_eq!(
            c.link.as_deref(),
            Some("https://wordpress.org/documentation/wordpress-version/version-7-2-1/")
        );
        assert_eq!(
            core.package_changes("core", "wordpress", "7.1", "../x")
                .await
                .unwrap()
                .link,
            None
        );
        let e = core
            .package_changes("plugin", "broken/broken.php", "1.0", "2.0")
            .await
            .unwrap_err();
        assert_eq!(e.to_string(), "WordPress.org didn't answer.");
    }
}
