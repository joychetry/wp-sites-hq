// SPDX-License-Identifier: GPL-3.0-or-later
//! Where a person is in the first steps, and the list of sites they bring from elsewhere.
//! The database decides who sees the first steps: a new data folder does, one an earlier
//! version made gets "What's new" once instead.

use std::collections::HashSet;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Core;
use crate::business::{Export, MAX_IMPORT, clean_client, ensure_client, parse_csv};
use crate::connect::{SiteError, plain};
use crate::sites::{self, Details, Health, Mode, NewSite, normalize_url, url_string};

const KEY: &str = "onboarding";
const AGENT: &str = "agent_seen";
const PAGES: [&str; 3] = ["Updates", "Reports", "AI"];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    #[default]
    Welcome,
    Site,
    Read,
    Found,
    Watch,
    Brand,
    Done,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Onboarding {
    pub step: Step,
    /// The address looked at on "Add your site", so nobody types it twice.
    pub url: String,
    /// The site the first check is about.
    pub site_id: Option<i64>,
    /// An earlier version made this folder and "What's new" was not read yet.
    pub news: bool,
    /// The setup list on Overview is hidden.
    pub hidden: bool,
    /// Pages whose first-visit note was read.
    pub seen: Vec<String>,
    /// An AI app has reached WP Sites HQ. Read only: the core knows, the window doesn't.
    #[serde(skip_deserializing)]
    pub agent: bool,
}

/// Runs with the migrations, in their transaction. Only the first version with the first steps finds no row.
pub(crate) fn decide(c: &Connection, new_folder: bool) -> rusqlite::Result<()> {
    let at = if new_folder {
        Onboarding::default()
    } else {
        Onboarding {
            step: Step::Done,
            news: true,
            hidden: true,
            seen: PAGES.map(String::from).to_vec(),
            ..Default::default()
        }
    };
    c.execute(
        "INSERT OR IGNORE INTO settings (key, value) VALUES (?1, ?2)",
        params![KEY, serde_json::to_string(&at).expect("plain struct")],
    )?;
    Ok(())
}

fn setting(c: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    c.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
        r.get(0)
    })
    .optional()
}

fn set(c: &Connection, key: &str, value: &str) -> rusqlite::Result<usize> {
    c.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        [key, value],
    )
}

/// How a line of a list of sites can go.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    Ready,
    Here,
    Twice,
    #[default]
    NotAddress,
}

/// One line of a list of sites: only its address, name, tags and client. Lists can hold passwords
/// and keys, so nothing else of a line is kept, shown or put in an error.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Line {
    /// Its number in the file, for a line that can't be used.
    pub line: usize,
    pub url: String,
    pub name: String,
    pub tags: Vec<String>,
    pub client: String,
    pub fit: Fit,
}

/// A word that fits on a screen: one line, no control characters.
fn short(s: &str, max: usize) -> String {
    let s: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    s.trim().chars().take(max).collect()
}

/// An address in a list: a whole one, so a name or an email in the wrong column isn't one.
fn address(cell: &str) -> Option<String> {
    let cell = cell.trim();
    if cell.is_empty() || cell.contains('@') || cell.contains(char::is_whitespace) {
        return None;
    }
    // Lists often leave the scheme out or still say http.
    let https = cell
        .split_once("://")
        .map_or_else(|| cell.to_string(), |(_, rest)| format!("https://{rest}"));
    let url = normalize_url(cell)
        .or_else(|_| normalize_url(&https))
        .ok()?;
    let host = url.host_str()?;
    let whole = host.contains('.') || host.contains(':') || host == "localhost";
    (whole
        && !cell.starts_with(['.', '/'])
        && matches!(cell.split_once("://"), None | Some(("http" | "https", _))))
    .then(|| url_string(&url))
}

/// The character between columns: Excel writes semicolons in half of Europe.
fn comma(text: &str) -> char {
    let (mut quoted, mut n) = (false, [0usize; 3]);
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            '\n' if !quoted && n.iter().any(|&n| n > 0) => break,
            ',' if !quoted => n[0] += 1,
            ';' if !quoted => n[1] += 1,
            '\t' if !quoted => n[2] += 1,
            _ => {}
        }
    }
    match n {
        [a, b, c] if b > a && b >= c => ';',
        [a, _, c] if c > a => '\t',
        _ => ',',
    }
}

const URL: &[&str] = &[
    "url",
    "site url",
    "address",
    "site address",
    "website",
    "domain",
    "link",
];
const NAME: &[&str] = &[
    "name",
    "site name",
    "site friendly name",
    "title",
    "site title",
    "site",
];
const TAGS: &[&str] = &["tags", "tag", "group", "groups", "group name"];
const CLIENT: &[&str] = &["client", "client name", "customer"];

/// The sites in a CSV file, a MainWP export or this app's own export.
fn lines(text: &str) -> Vec<Line> {
    if text
        .trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with('{')
    {
        let Ok(e) = serde_json::from_str::<Export>(text.trim_start_matches('\u{feff}')) else {
            return vec![];
        };
        let rows = e.sites.into_iter().enumerate();
        return rows
            .map(|(i, s)| Line {
                line: i + 1,
                url: address(&s.url).unwrap_or_default(),
                name: short(&s.name, 200),
                tags: s
                    .tags
                    .iter()
                    .chain(&s.group)
                    .map(|t| short(t, 60))
                    .collect(),
                client: short(s.client.as_deref().unwrap_or_default(), 120),
                fit: Fit::default(),
            })
            .collect();
    }
    let rows = parse_csv(text, comma(text));
    let Some(head) = rows.first() else {
        return vec![];
    };
    let cols = |names: &[&str]| -> Vec<usize> {
        (0..head.len())
            .filter(|&i| {
                let h = head[i].trim().to_lowercase().replace(['_', '-'], " ");
                names.contains(&h.as_str())
            })
            .collect()
    };
    let (url, first) = match cols(URL).first() {
        Some(&i) => (i, 1),
        // No names over the columns: the one with an address in it, and nothing of the others.
        None => match head.iter().position(|c| address(c).is_some()) {
            Some(i) => (i, 0),
            None => return vec![],
        },
    };
    let (name, tags, client) = if first == 1 {
        (cols(NAME), cols(TAGS), cols(CLIENT))
    } else {
        Default::default()
    };
    let text_of = |row: &[String], at: &[usize], max: usize| {
        at.iter()
            .filter_map(|&i| row.get(i))
            .map(|v| short(v.trim().trim_start_matches('\''), max))
            .find(|v| !v.is_empty())
            .unwrap_or_default()
    };
    rows.iter()
        .enumerate()
        .skip(first)
        .map(|(i, row)| {
            // Longer than the first line: a stray comma pushed its columns over, and a password
            // may now stand where the name should.
            let over = row.iter().skip(head.len()).any(|c| !c.trim().is_empty());
            let url = row.get(url).filter(|_| !over).and_then(|c| address(c));
            let Some(url) = url else {
                return Line {
                    line: i + 1,
                    ..Default::default()
                };
            };
            Line {
                line: i + 1,
                url,
                name: text_of(row, &name, 200),
                tags: tags
                    .iter()
                    .filter_map(|&i| row.get(i))
                    .flat_map(|t| t.split([';', ',', '|']))
                    .map(|t| short(t, 60))
                    .filter(|t| !t.is_empty())
                    .collect(),
                client: text_of(row, &client, 120),
                fit: Fit::default(),
            }
        })
        .collect()
}

impl Core {
    pub fn onboarding(&self) -> Result<Onboarding, SiteError> {
        let (json, agent) = self.db(|c| Ok((setting(c, KEY)?, setting(c, AGENT)?)))?;
        let mut o: Onboarding = json
            .and_then(|j| serde_json::from_str(&j).ok())
            // Nobody is sent back to the start by a row that can't be read.
            .unwrap_or(Onboarding {
                step: Step::Done,
                ..Default::default()
            });
        o.agent = agent.is_some();
        // Removed while its first check ran: there is nothing to read, so add one.
        if let Some(id) = o.site_id
            && self.db(|c| sites::get(c, id))?.is_none()
        {
            o.site_id = None;
            if matches!(o.step, Step::Read | Step::Found) {
                o.step = Step::Site;
            }
        }
        Ok(o)
    }

    pub fn save_onboarding(&self, o: &Onboarding) -> Result<Onboarding, SiteError> {
        let mut o = o.clone();
        // An address with a password in it isn't kept, nor is anything that isn't one.
        if normalize_url(&o.url).is_err() {
            o.url.clear();
        }
        o.seen.retain(|p| PAGES.contains(&p.as_str()));
        let json = serde_json::to_string(&o).expect("plain struct");
        self.db(|c| set(c, KEY, &json))?;
        self.onboarding()
    }

    /// An AI app reached the core for the first time in this run.
    pub(crate) fn agent_came(&self) {
        let _ = self.db(|c| set(c, AGENT, "1"));
    }

    /// What a list of sites holds, and how each line fits. Nothing is saved.
    pub fn read_site_list(&self, text: &str) -> Result<Vec<Line>, SiteError> {
        if text.len() > MAX_IMPORT {
            return Err(plain("The file is larger than 5 MB. Is it the right one?"));
        }
        let mut all = lines(text);
        if !all.iter().any(|l| !l.url.is_empty()) {
            return Ok(vec![]);
        }
        let here: HashSet<String> = self.sites()?.into_iter().map(|s| s.url).collect();
        let mut seen = HashSet::new();
        for l in all.iter_mut().filter(|l| !l.url.is_empty()) {
            l.fit = if here.contains(&l.url) {
                Fit::Here
            } else if seen.insert(l.url.clone()) {
                Fit::Ready
            } else {
                Fit::Twice
            };
        }
        Ok(all)
    }

    /// Add the sites of a list, each still to be signed in to. All of them, or none.
    pub fn add_site_list(&self, list: &[Line]) -> Result<usize, SiteError> {
        let added = self.db(|c| {
            let tx = c.unchecked_transaction()?;
            let mut added = 0;
            for l in list {
                let Some(url) = address(&l.url) else { continue };
                if sites::find_by_url(&tx, &url)?.is_some() {
                    continue;
                }
                let name = short(&l.name, 200);
                let host = url.split("://").last().unwrap_or(&url);
                let id = sites::insert(
                    &tx,
                    &NewSite {
                        url: &url,
                        mode: Mode::ClassicMonks,
                        // Never signed in: what `Site::never_signed_in` looks at.
                        api_url: "",
                        oauth: None,
                        username: None,
                    },
                    &Details {
                        name: if name.is_empty() { host.into() } else { name },
                        capabilities: Value::Object(Default::default()),
                        ..Default::default()
                    },
                )?;
                sites::set_sign_in_again(&tx, id, true)?;
                sites::set_health(&tx, id, Health::Unknown, "")?;
                let mut tags: Vec<String> = vec![];
                for t in l.tags.iter().map(|t| short(t, 60)) {
                    if !t.is_empty() && !tags.iter().any(|x| x.eq_ignore_ascii_case(&t)) {
                        tags.push(t);
                    }
                }
                sites::set_tags(&tx, id, &tags)?;
                let client = crate::business::Client {
                    id: 0,
                    name: short(&l.client, 120),
                    email: String::new(),
                    notes: String::new(),
                };
                if clean_client(&client).is_ok() {
                    let (client, _) = ensure_client(&tx, &client.name)?;
                    tx.execute(
                        "UPDATE sites SET client_id = ?2 WHERE id = ?1",
                        params![id, client],
                    )?;
                }
                added += 1;
            }
            tx.commit()?;
            Ok(added)
        })?;
        self.notify();
        Ok(added)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{Store, old_version};
    use crate::{Options, paths};
    use std::sync::Arc;

    async fn core(home: &std::path::Path) -> Arc<Core> {
        Core::start(home, Options::default()).await.unwrap()
    }

    async fn fresh() -> (tempfile::TempDir, Arc<Core>) {
        let home = tempfile::tempdir().unwrap();
        let c = core(home.path()).await;
        (home, c)
    }

    #[tokio::test]
    async fn a_new_folder_starts_at_welcome_and_carries_on_at_each_step() {
        let home = tempfile::tempdir().unwrap();
        let c = core(home.path()).await;
        assert_eq!(c.onboarding().unwrap(), Onboarding::default());
        drop(c);
        for step in [
            Step::Welcome,
            Step::Site,
            Step::Watch,
            Step::Brand,
            Step::Done,
        ] {
            let c = core(home.path()).await;
            let at = Onboarding {
                step,
                url: "https://example.com".into(),
                ..c.onboarding().unwrap()
            };
            c.save_onboarding(&at).unwrap();
            drop(c);
            let c = core(home.path()).await;
            let now = c.onboarding().unwrap();
            assert_eq!((now.step, now.url.as_str()), (step, "https://example.com"));
            assert!(!now.news, "never What's new in a folder of its own");
        }
    }

    #[tokio::test]
    async fn a_folder_from_0_7_0_gets_whats_new_and_never_the_first_steps() {
        for sites in [0, 1] {
            let home = tempfile::tempdir().unwrap();
            old_version(&paths::database(home.path()), 11, |c| {
                if sites == 1 {
                    c.execute(
                        "INSERT INTO sites (url, name, mode, api_url) VALUES ('https://a.test', 'A', 'basic', 'https://a.test/wp-json/')",
                        [],
                    )
                    .unwrap();
                }
            });
            let c = core(home.path()).await;
            let mut o = c.onboarding().unwrap();
            assert_eq!((o.step, o.news, o.hidden), (Step::Done, true, true));
            assert_eq!(o.seen, PAGES);
            o.news = false;
            c.save_onboarding(&o).unwrap();
            drop(c);
            let o = core(home.path()).await.onboarding().unwrap();
            assert_eq!((o.step, o.news), (Step::Done, false), "once");
        }
    }

    #[test]
    fn a_folder_from_any_earlier_version_is_not_new() {
        for v in 1..=crate::store::SCHEMA_VERSION {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("monks.db");
            old_version(&path, v, |_| {});
            let s = Store::open(&path).unwrap();
            let o: Onboarding =
                serde_json::from_str(&setting(s.conn(), KEY).unwrap().unwrap()).unwrap();
            assert!(o.news && o.step == Step::Done, "schema {v}");
        }
    }

    #[tokio::test]
    async fn a_removed_site_sends_the_first_check_back_to_the_address() {
        let (_home, c) = fresh().await;
        let list = c.read_site_list("url\nhttps://a.test\n").unwrap();
        c.add_site_list(&list).unwrap();
        let id = c.sites().unwrap()[0].id;
        for (step, then) in [
            (Step::Read, Step::Site),
            (Step::Found, Step::Site),
            (Step::Watch, Step::Watch),
        ] {
            let o = Onboarding {
                step,
                site_id: Some(id + 1),
                ..Default::default()
            };
            let o = c.save_onboarding(&o).unwrap();
            assert_eq!((o.step, o.site_id), (then, None));
        }
        let o = Onboarding {
            step: Step::Read,
            site_id: Some(id),
            ..Default::default()
        };
        assert_eq!(c.save_onboarding(&o).unwrap().step, Step::Read);
        c.remove_site(id).await.unwrap();
        assert_eq!(c.onboarding().unwrap().step, Step::Site);
    }

    #[tokio::test]
    async fn an_address_with_a_password_is_not_kept() {
        let (_home, c) = fresh().await;
        let o = Onboarding {
            url: "https://me:secret@example.com".into(),
            seen: vec!["Updates".into(), "Nowhere".into()],
            ..Default::default()
        };
        let o = c.save_onboarding(&o).unwrap();
        assert_eq!((o.url.as_str(), o.seen.len()), ("", 1));
    }

    #[tokio::test]
    async fn an_ai_app_that_came_is_remembered() {
        let (home, c) = fresh().await;
        assert!(!c.onboarding().unwrap().agent);
        crate::ipc::call(home.path(), "status", Value::Null)
            .await
            .unwrap();
        assert!(!c.onboarding().unwrap().agent, "only asked if it runs");
        crate::ipc::call(home.path(), "sites.list", Value::Null)
            .await
            .unwrap();
        assert!(c.onboarding().unwrap().agent);
    }

    #[tokio::test]
    async fn a_mainwp_export_gives_no_password_or_key() {
        let (home, c) = fresh().await;
        let text = "\u{feff}\"Site Name\";\"Url\";\"Admin Name\";\"Admin Password\";\"Tag\";\"Security ID\";\"HTTP username\";\"HTTP password\"\r\n\
            \"Corner \"\"Bakery\"\"\r\nand shop\";\"https://a.test/\";boss;hunter2;\"shops;food\";key-123;web;letmein\r\n\
            Two;http://b.test;boss;hunter2;;key-123;web;letmein\r\n\
            Odd; one; http://c.test;boss;hunter2;;key-123;web;letmein\r\n\
            Four;https://me:hunter2@d.test;boss;;;;;\r\n\
            Again;https://a.test;boss;;;;;\r\n\
            No;boss@example.com;boss;;;;;\r\n";
        let l = c.read_site_list(text).unwrap();
        assert_eq!(
            (l[0].url.as_str(), l[0].name.as_str(), l[0].tags.join("+")),
            (
                "https://a.test",
                "Corner \"Bakery\"  and shop",
                "shops+food".into()
            )
        );
        use Fit::*;
        let fits: Vec<Fit> = l.iter().map(|l| l.fit).collect();
        assert_eq!(
            fits,
            [Ready, Ready, NotAddress, NotAddress, Twice, NotAddress]
        );
        assert_eq!(
            l[2],
            Line {
                line: 4,
                ..Default::default()
            },
            "a pushed over line shows nothing"
        );
        assert_eq!(c.add_site_list(&l).unwrap(), 2);
        let said = format!("{l:?} {:?}", c.sites().unwrap());
        drop(c);
        let mut kept = vec![];
        for f in std::fs::read_dir(home.path()).unwrap() {
            let f = f.unwrap();
            if f.file_type().unwrap().is_file() {
                kept.extend(std::fs::read(f.path()).unwrap());
            }
        }
        for secret in ["hunter2", "key-123", "letmein", "boss"] {
            assert!(!said.contains(secret), "{secret}");
            assert!(
                !kept.windows(secret.len()).any(|w| w == secret.as_bytes()),
                "{secret} in the data folder"
            );
        }
    }

    #[tokio::test]
    async fn lists_of_all_kinds() {
        let (_home, c) = fresh().await;
        let urls = |t: &str| -> Vec<String> {
            let l = c.read_site_list(t).unwrap();
            l.into_iter().map(|l| l.url).collect()
        };
        assert_eq!(
            urls("a.test\nb.test\n"),
            ["https://a.test", "https://b.test"]
        );
        assert_eq!(urls("Site URL\tClient\na.test\tAda\n"), ["https://a.test"]);
        assert_eq!(
            urls("WEBSITE,name\nexample.com/blog/,x"),
            ["https://example.com/blog"]
        );
        // No names over the columns: nothing but the address is read.
        let l = c
            .read_site_list("a.test,hunter2\nb.test,letmein\n")
            .unwrap();
        assert!(l.iter().all(|l| l.name.is_empty() && l.fit == Fit::Ready));
        for wrong in [
            "",
            "\n\n",
            "name,email\nAda,ada@example.com\n",
            "PK\u{3}\u{4}\u{0}\u{fffd}\u{fffd}",
            "{\"not\": \"ours\"}",
            "url\n\n",
        ] {
            assert!(urls(wrong).is_empty(), "{wrong:?}");
        }
        let own = r#"{"wp_sites_hq":1,"sites":[{"url":"https://a.test","name":"A","tags":["x"],"client":"Ada"}]}"#;
        assert_eq!(c.read_site_list(own).unwrap()[0].client, "Ada");
    }

    #[tokio::test]
    async fn a_thousand_lines_go_in_at_once() {
        let (_home, c) = fresh().await;
        let mut text = String::from("name,url,tags,client\n");
        for i in 0..1000 {
            text += &format!("Site {i},https://s{i}.test,\"shops, food\",Ada\n");
        }
        let l = c.read_site_list(&text).unwrap();
        assert_eq!(c.add_site_list(&l).unwrap(), 1000);
        assert_eq!(c.add_site_list(&l).unwrap(), 0, "not twice");
        let all = c.sites().unwrap();
        assert!(all.iter().all(|s| s.never_signed_in()
            && s.tags.len() == 2
            && s.client.as_deref() == Some("Ada")));
        c.problems_changed();
        assert!(c.alerts(false).unwrap().is_empty(), "nothing expired");
        assert!(
            c.read_site_list(&text)
                .unwrap()
                .iter()
                .all(|l| l.fit == Fit::Here)
        );
    }
}
