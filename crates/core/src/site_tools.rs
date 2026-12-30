// SPDX-License-Identifier: GPL-3.0-or-later
//! Classic Monks Pro's own lists on a site: broken links, the email log, scheduled
//! tasks and code snippets, read when the window asks and never saved.
//!
//! The window gets text to show and a number for each row. What the site said about
//! that row stays here, in memory, so a change is made to exactly what was shown: a
//! task goes back with the very JSON it came with, as WordPress finds an event by a
//! hash of its arguments. A number works once, so two clicks make one change.

use std::collections::HashMap;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use serde_json::{Value, json};

use crate::Core;
use crate::activity::{Actor, Outcome};
use crate::connect::{SiteError, plain, rpc_result};
use crate::content::text;
use crate::control::on_site;
use crate::fleet::has_tool;
use crate::monitor::site_clock;
use crate::net::{Reply, Retry};
use crate::sites::{Mode, Site};

/// The most rows these tools give at once.
const PAGE: u32 = 100;
/// WordPress runs its tasks when someone visits, so a few minutes late is ordinary.
const LATE: i64 = 10 * 60;
/// More late tasks than this, and WP-Cron isn't running.
const STUCK: usize = 10;
/// How much of a task's arguments is shown.
const ARGS_SHOWN: usize = 200;
/// Read this much of a page to learn which post it is.
const PAGE_BYTES: usize = 512 * 1024;

pub const READ_AGAIN: &str = "Read the list again.";
pub const IN_HAND: &str = "WP Sites HQ is already doing that.";
const LOST: &str = "No answer. The site may have done it. Look at the list before you try again.";
const LOST_MAIL: &str = "No answer. Look at the log before you send it again.";
const NOT_A_POST: &str = "WP Sites HQ couldn't tell which post that page is, so it can't check it again. Open the page and check it on the site.";

/// One row as the site gave it: what a change needs, and no more. Of an email that is
/// its number in the site's log, never who it went to or what it said.
#[derive(Debug, Clone, PartialEq)]
enum Row {
    Link {
        id: i64,
        page: String,
        url: String,
    },
    Email {
        id: i64,
    },
    /// `args` is the site's own JSON, byte for byte.
    Task {
        hook: String,
        at: i64,
        args: String,
    },
    /// A change made here that the site can take back, by its number in the site's log.
    Undo {
        tool: &'static str,
        row: i64,
    },
}

impl Row {
    fn same_kind(&self, other: &Row) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

#[derive(Debug)]
struct Kept {
    site: i64,
    /// A change to it is on its way.
    busy: bool,
    row: Row,
}

/// The rows the window was shown, by the number it got for each.
#[derive(Debug, Default)]
pub(crate) struct Listed {
    last: u64,
    rows: HashMap<u64, Kept>,
    /// How many changes each site had, so a list read during one isn't trusted.
    changes: HashMap<i64, u64>,
}

impl Listed {
    /// Numbers for the rows of one answer. A row that was already here keeps its number;
    /// the `first` page of a list replaces what was known of its kind.
    fn put(&mut self, site: i64, first: Option<&Row>, rows: Vec<Row>) -> Vec<u64> {
        if let Some(kind) = first {
            self.rows.retain(|_, k| {
                k.site != site || k.busy || !k.row.same_kind(kind) || rows.contains(&k.row)
            });
        }
        rows.into_iter()
            .map(|row| {
                let known = self
                    .rows
                    .iter()
                    .find(|(_, k)| k.site == site && k.row == row);
                if let Some((id, _)) = known {
                    return *id;
                }
                self.last += 1;
                let busy = false;
                self.rows.insert(self.last, Kept { site, busy, row });
                self.last
            })
            .collect()
    }
}

/// A list from one site. `off` is what the site says when that part of Pro is turned off.
#[derive(Debug, Serialize)]
pub struct List<T> {
    pub rows: Vec<T>,
    /// How many there are on the site, when it says.
    pub total: Option<u64>,
    pub off: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct LinkRow {
    pub id: u64,
    pub url: String,
    pub page: String,
    /// 0 when nothing answered.
    pub code: i64,
    pub error: String,
    pub warning: bool,
    /// The site's own clock, as it writes it.
    pub checked: String,
}

#[derive(Debug, Serialize)]
pub struct EmailRow {
    pub id: u64,
    pub to: String,
    pub subject: String,
    pub status: String,
    pub error: String,
    pub at: String,
    /// It failed and the site isn't about to try it again by itself.
    pub can_send: bool,
}

#[derive(Debug, Serialize)]
pub struct Emails {
    #[serde(flatten)]
    pub list: List<EmailRow>,
    /// The share that was sent in the last 30 days, when any was.
    pub sent_rate: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct TaskRow {
    pub id: u64,
    pub hook: String,
    /// The arguments as short text; empty when there are none.
    pub args: String,
    pub at: i64,
    /// Its schedule's name, empty for a task that runs once.
    pub schedule: String,
    pub interval: i64,
    pub late: bool,
}

#[derive(Debug, Serialize)]
pub struct Tasks {
    #[serde(flatten)]
    pub list: List<TaskRow>,
    /// So many are late that the site isn't running its tasks.
    pub stuck: bool,
}

#[derive(Debug, Serialize)]
pub struct SnippetRow {
    pub file: String,
    pub name: String,
    pub description: String,
    pub kind: String,
    pub on: bool,
    pub runs: String,
}

/// A link that was replaced or a task that was deleted.
#[derive(Debug, Serialize)]
pub struct Changed {
    /// Copies of the link that were replaced.
    pub places: u64,
    /// Takes it back, when the site logged this change for certain.
    pub undo: Option<u64>,
}

#[derive(Deserialize)]
struct Events {
    #[serde(default)]
    total: Option<u64>,
    #[serde(default)]
    events: Vec<Event>,
}

#[derive(Deserialize)]
struct Event {
    #[serde(default)]
    hook: Value,
    #[serde(default)]
    timestamp: Value,
    #[serde(default)]
    schedule: Value,
    #[serde(default)]
    interval: Value,
    args: Option<Box<RawValue>>,
}

impl Event {
    fn row(&self) -> Row {
        Row::Task {
            hook: text(&self.hook),
            at: self.timestamp.as_i64().unwrap_or_default(),
            args: self
                .args
                .as_ref()
                .map_or_else(|| "[]".into(), |a| a.get().into()),
        }
    }
}

/// A tool's answer read straight from the bytes, so a raw piece in it stays as it came.
fn typed<T: DeserializeOwned>(reply: &Reply) -> Option<T> {
    #[derive(Deserialize)]
    struct Message {
        result: Output,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Output {
        structured_content: Option<Box<RawValue>>,
        #[serde(default)]
        content: Vec<Part>,
    }
    #[derive(Deserialize)]
    struct Part {
        #[serde(default)]
        text: String,
    }
    let out = reply.json::<Message>()?.result;
    match out.structured_content {
        Some(raw) => serde_json::from_str(raw.get()).ok(),
        None => serde_json::from_str(&out.content.first()?.text).ok(),
    }
}

/// Whether the site did anything can't be known: it may have, and its answer got lost.
/// A refusal (4xx) comes before the tool.
fn lost(reply: &Reply) -> bool {
    let said = reply
        .json::<Value>()
        .is_some_and(|v| v.get("result").is_some() || v.get("error").is_some());
    !said && (!(400..500).contains(&reply.status) || reply.status == 408)
}

/// JSON from a site as short text: `\u00e9` reads as é, but what would hide or turn
/// text around stays written out.
fn short(json: &str) -> String {
    if matches!(json.trim(), "[]" | "{}" | "null") {
        return String::new();
    }
    let hex =
        |at: &str| u16::from_str_radix(at.get(2..6).filter(|_| at.starts_with("\\u"))?, 16).ok();
    let hides = |c: char| {
        c.is_control()
            || matches!(c, '"' | '\\' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    let mut out = String::new();
    let mut rest = json;
    while let Some(c) = rest.chars().next() {
        let mut took = c.len_utf8();
        if c == '\\' {
            let units: Vec<u16> = [hex(rest), rest.get(6..).and_then(hex)]
                .into_iter()
                .map_while(|u| u)
                .collect();
            let first = char::decode_utf16(units).next().and_then(Result::ok);
            match first.filter(|c| !hides(*c)) {
                Some(c) => {
                    out.push(c);
                    took = 6 * c.len_utf16();
                }
                None if rest.starts_with("\\/") => {
                    out.push('/');
                    took = 2;
                }
                None => {
                    // The escape as it is, with the character after the backslash.
                    took += rest[1..].chars().next().map_or(0, char::len_utf8);
                    out.push_str(&rest[..took]);
                }
            }
        } else if hides(c) && c != '"' {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
        rest = &rest[took..];
    }
    if out.chars().count() > ARGS_SHOWN {
        out = out.chars().take(ARGS_SHOWN).chain(['…']).collect();
    }
    out
}

/// The post a page shows, from its shortlink or the classes WordPress puts on its body.
fn post_id(html: &str) -> Option<i64> {
    let number = |s: &str| {
        let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
        s[..end].parse::<i64>().ok().filter(|n| *n > 0)
    };
    let tag = |start: usize| &html[start..start + html[start..].find('>').unwrap_or(0)];
    let short = html
        .match_indices("<link")
        .map(|(at, _)| tag(at))
        .find(|t| t.contains("shortlink"))
        .and_then(|t| number(&t[t.find("?p=")? + 3..]));
    short.or_else(|| {
        let body = tag(html.find("<body")?);
        let class = &body[body.find("class=")? + 6..];
        let quote = class.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        class[1..]
            .split(quote)
            .next()?
            .split_whitespace()
            .find_map(|c| number(c.strip_prefix("postid-").or(c.strip_prefix("page-id-"))?))
    })
}

/// The same input, read as PHP reads it: an empty list and an empty object are one.
fn same_input(a: &Value, b: &Value) -> bool {
    let empty = |v: &Value| {
        v.as_array().is_some_and(Vec::is_empty) || v.as_object().is_some_and(|o| o.is_empty())
    };
    match (a, b) {
        _ if empty(a) && empty(b) => true,
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_input(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(k, v)| b.get(k).is_some_and(|w| same_input(v, w)))
        }
        _ => a == b,
    }
}

/// A new address for a link: a web address and nothing else.
fn web_address(input: &str) -> Result<String, SiteError> {
    let input = input.trim();
    let odd = input.contains(|c: char| c.is_control() || c.is_whitespace());
    let ok = reqwest::Url::parse(input)
        .is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.has_host());
    if odd || !ok || !input.contains("://") {
        return Err(plain(
            "Enter a full web address that starts with https:// or http://.",
        ));
    }
    Ok(input.to_string())
}

/// The site looks a task up by its exact arguments. One with a decimal like 1.0 is told as 1 and
/// then not found.
const TASK_NOT_FOUND: &str = "The site doesn't find this task by what it said about it, so nothing was changed. If it is still in the list, change it on the site itself.";

impl Core {
    /// The site, if it has this tool of Classic Monks Pro.
    fn pro_site(&self, id: i64, tool: &str) -> Result<Site, SiteError> {
        let site = self.site(id)?;
        if site.mode != Mode::ClassicMonks {
            return Err(plain(
                "This site is in Basic mode. This list comes with Classic Monks Pro.",
            ));
        }
        if !has_tool(&site, tool) {
            return Err(plain(
                "This list comes with Classic Monks Pro, which isn't on this site.",
            ));
        }
        Ok(site)
    }

    /// Read a list. A part of Pro that is turned off is an answer, not a failure.
    /// `rows` gives what the window sees and what is kept of it, side by side.
    async fn read_list<T, V>(
        &self,
        id: i64,
        tool: &str,
        args: Value,
        first: Option<Row>,
        rows: impl Fn(&T, &Reply) -> (Vec<Row>, V),
    ) -> Result<(Option<V>, Vec<u64>, Option<String>), SiteError>
    where
        T: DeserializeOwned,
    {
        self.pro_site(id, tool)?;
        loop {
            let changes = || self.listed.lock().unwrap().changes.get(&id).copied();
            let before = changes();
            let reply = self.ability_reply(id, tool, &args, Retry::ReadOnly).await?;
            let read = typed::<T>(&reply).map(|t| rows(&t, &reply));
            match rpc_result(reply).and_then(|r| self.tool_output(id, r)) {
                Err(SiteError::ModuleOff(why)) => return Ok((None, vec![], Some(why))),
                r => r?,
            };
            let (keep, show) =
                read.ok_or_else(|| plain("The site sent a list WP Sites HQ can't read."))?;
            let mut listed = self.listed.lock().unwrap();
            // Something was changed while it was read, so it may show what is gone.
            if listed.changes.get(&id).copied() != before {
                continue;
            }
            return Ok((Some(show), listed.put(id, first.as_ref(), keep), None));
        }
    }

    /// Take a row for a change. From here on its number does nothing else.
    fn take(&self, id: u64, kind: impl Fn(&Row) -> bool) -> Result<(i64, Row), SiteError> {
        let mut listed = self.listed.lock().unwrap();
        let kept = listed.rows.get_mut(&id).filter(|k| kind(&k.row));
        let kept = kept.ok_or_else(|| plain(READ_AGAIN))?;
        if kept.busy {
            return Err(plain(IN_HAND));
        }
        kept.busy = true;
        Ok((kept.site, kept.row.clone()))
    }

    /// The change is over, however it went: its row is read again before the next one.
    fn over(&self, site: i64, id: u64) {
        let mut listed = self.listed.lock().unwrap();
        listed.rows.remove(&id);
        *listed.changes.entry(site).or_default() += 1;
    }

    /// The page is closed, and the messages with Undo went with it: forget what it showed.
    pub fn site_tools_left(&self) {
        let mut listed = self.listed.lock().unwrap();
        listed.rows.retain(|_, k| k.busy);
    }

    pub(crate) fn forget_listed(&self, site: i64) {
        let mut listed = self.listed.lock().unwrap();
        listed.rows.retain(|_, k| k.site != site);
    }

    /// Ask for a change once. An answer that got lost says so and is never asked for again.
    async fn change(
        &self,
        site: i64,
        tool: &str,
        args: &(impl Serialize + Sync),
        no_answer: &'static str,
    ) -> Result<Value, SiteError> {
        self.pro_site(site, tool)?;
        match self.ability_reply(site, tool, args, Retry::Write).await {
            Err(SiteError::NoAnswer(_)) => Err(SiteError::NoAnswer(no_answer)),
            Ok(reply) if lost(&reply) => Err(SiteError::NoAnswer(no_answer)),
            reply => {
                let result = rpc_result(reply?)?;
                if result["structuredContent"]["code"] == "cm_cron_event_not_found" {
                    return Err(plain(TASK_NOT_FOUND));
                }
                self.tool_output(site, result)
            }
        }
    }

    /// The site's log of one tool, newest first.
    async fn logged(&self, site: i64, tool: &str) -> Option<Vec<Value>> {
        if !has_tool(&self.site(site).ok()?, "undo-operation") {
            return None;
        }
        let args = json!({ "tool": tool, "per_page": 20 });
        let mut log = self
            .call_ability_inner(site, "list-ai-activity", args)
            .await
            .ok()?;
        serde_json::from_value(log["rows"].take()).ok()
    }

    /// `change`, and what takes it back: the one row the site logged for this tool with
    /// this input since we asked. None, or more than one, and nothing is offered.
    async fn undoable(
        &self,
        site: i64,
        tool: &'static str,
        args: &(impl Serialize + Sync),
    ) -> Result<(Value, Option<u64>), SiteError> {
        let newest = |rows: &[Value]| rows.iter().filter_map(|r| r["id"].as_i64()).max();
        let before = self.logged(site, tool).await;
        let out = self.change(site, tool, args, LOST).await?;
        let Some(before) = before.map(|rows| newest(&rows).unwrap_or(0)) else {
            return Ok((out, None));
        };
        let sent = serde_json::to_value(args).unwrap_or_default();
        let ours: Vec<i64> = self
            .logged(site, tool)
            .await
            .unwrap_or_default()
            .iter()
            .filter(|r| r["tool"] == tool && same_input(&r["input"], &sent))
            .filter(|r| r["status"] == "ok" && r["can_undo"] == true)
            .filter_map(|r| r["id"].as_i64().filter(|id| *id > before))
            .collect();
        let undo = match ours[..] {
            [row] => {
                let row = vec![Row::Undo { tool, row }];
                self.listed.lock().unwrap().put(site, None, row).pop()
            }
            _ => None,
        };
        Ok((out, undo))
    }

    /// Write a change down in our own words. What the site said about it can name the person
    /// an email was for, or anyone a task was about, so it only goes to the window.
    fn note_quietly<T>(&self, site: i64, what: &str, no: &str, r: &Result<T, SiteError>) {
        let (outcome, why) = match r {
            Ok(_) => (Outcome::Done, String::new()),
            Err(SiteError::NeedsApproval { approve_url, .. }) => (
                Outcome::Waiting,
                format!("It waits for approval on the site: {approve_url}"),
            ),
            Err(SiteError::NoAnswer(_)) => (Outcome::Failed, "No answer.".into()),
            Err(_) => (Outcome::Failed, no.into()),
        };
        self.record(Actor::Human, Some(site), what, outcome, &why);
    }

    async fn take_back(&self, id: u64, tool: &str, what: &str) -> Result<(), SiteError> {
        let _work = self.working().await;
        let (site, row) =
            self.take(id, |r| matches!(r, Row::Undo { tool: t, .. } if *t == tool))?;
        let Row::Undo { row, .. } = row else {
            unreachable!("just matched")
        };
        let lock = self.site_lock(site);
        let _one = lock.lock().await;
        let r = self
            .change(site, "undo-operation", &json!({ "id": row }), LOST)
            .await;
        self.over(site, id);
        self.record_result(Actor::Human, Some(site), what, r)?;
        Ok(())
    }

    /// Broken links, or the ones that only may be (`warnings`), newest first.
    pub async fn links_list(
        &self,
        id: i64,
        warnings: bool,
        offset: u32,
    ) -> Result<List<LinkRow>, SiteError> {
        let _work = self.working().await;
        let health = if warnings { "warning" } else { "broken" };
        let args = json!({ "status": "active", "health": health, "limit": PAGE, "offset": offset });
        let kind = Row::Link {
            id: 0,
            page: String::new(),
            url: String::new(),
        };
        let first = (offset == 0).then_some(kind);
        let read = |v: &Value, _: &Reply| {
            let links = v["links"].as_array().map(Vec::as_slice).unwrap_or_default();
            let keep = links
                .iter()
                .map(|l| Row::Link {
                    id: l["id"].as_i64().unwrap_or_default(),
                    page: text(&l["referrer"]),
                    url: text(&l["url"]),
                })
                .collect();
            let show: Vec<LinkRow> = links
                .iter()
                .map(|l| LinkRow {
                    id: 0,
                    url: text(&l["url"]),
                    page: text(&l["referrer"]),
                    code: l["response_code"].as_i64().unwrap_or_default(),
                    error: text(&l["error"]),
                    warning: l["health"] == "warning",
                    checked: text(&l["last_checked"]),
                })
                .collect();
            (keep, (show, v["total"].as_u64()))
        };
        let (show, ids, off) = self
            .read_list(id, "get-broken-links", args, first, read)
            .await?;
        let (mut rows, total) = show.unwrap_or_default();
        rows.iter_mut().zip(ids).for_each(|(r, id)| r.id = id);
        Ok(List { rows, total, off })
    }

    /// Put another address where the broken link is, everywhere on its page.
    pub async fn link_replace(&self, id: u64, new_url: &str) -> Result<Changed, SiteError> {
        let new_url = web_address(new_url)?;
        let _work = self.working().await;
        // Before the row is taken, so the address can be typed again.
        let same = |k: &Kept| matches!(&k.row, Row::Link { url, .. } if *url == new_url);
        if self.listed.lock().unwrap().rows.get(&id).is_some_and(same) {
            return Err(plain("That is the address the link has now."));
        }
        let (site, row) = self.take(id, |r| matches!(r, Row::Link { .. }))?;
        let Row::Link { id: link, .. } = row else {
            unreachable!("just matched")
        };
        let lock = self.site_lock(site);
        let _one = lock.lock().await;
        let args = json!({ "link_id": link, "new_url": new_url });
        let r = self.undoable(site, "replace-broken-link", &args).await;
        self.over(site, id);
        let (out, undo) =
            self.record_result(Actor::Human, Some(site), "Replaced a broken link", r)?;
        let places = out["occurrences"].as_u64().unwrap_or_default();
        Ok(Changed { places, undo })
    }

    pub async fn link_undo(&self, undo: u64) -> Result<(), SiteError> {
        self.take_back(undo, "replace-broken-link", "Undid a replaced link")
            .await
    }

    /// Look at the links of a broken link's page again. Gives how many are broken there.
    /// The tool wants the post's number and the list only has the page's address, so the
    /// page itself says which post it is.
    pub async fn links_rescan(&self, id: u64) -> Result<u64, SiteError> {
        let _work = self.working().await;
        let (site, row) = self.take(id, |r| matches!(r, Row::Link { .. }))?;
        let Row::Link { page, .. } = row else {
            unreachable!("just matched")
        };
        let lock = self.site_lock(site);
        let _one = lock.lock().await;
        let r = self.rescan(site, &page).await;
        self.over(site, id);
        let what = "Checked a page's links again";
        self.record_result(Actor::Human, Some(site), what, r)
    }

    async fn rescan(&self, id: i64, page: &str) -> Result<u64, SiteError> {
        let site = self.pro_site(id, "rescan-post-links")?;
        let page = on_site(&site, page).map_err(|_| plain(NOT_A_POST))?;
        let load = self.load_page(&site, &page, PAGE_BYTES).await;
        if !load.answered {
            return Err(plain("The page didn't answer, so it wasn't checked again."));
        }
        let post = Some(load.status)
            .filter(|s| *s == 200)
            .and_then(|_| post_id(&String::from_utf8_lossy(&load.head)))
            .ok_or_else(|| plain(NOT_A_POST))?;
        let out = self
            .change(id, "rescan-post-links", &json!({ "post_id": post }), LOST)
            .await?;
        let path = |u: &str| {
            let u = reqwest::Url::parse(u).ok()?;
            Some((
                u.path().trim_end_matches('/').to_string(),
                u.query().map(String::from),
            ))
        };
        if path(&text(&out["permalink"])) != path(&page) {
            return Err(plain(NOT_A_POST));
        }
        Ok(out["broken_found"].as_u64().unwrap_or_default())
    }

    /// The newest emails in the site's log. Nothing of them is kept but their numbers.
    pub async fn emails_list(
        &self,
        id: i64,
        status: &str,
        search: &str,
    ) -> Result<Emails, SiteError> {
        let _work = self.working().await;
        let mut args = json!({ "limit": PAGE, "search": search });
        if !status.is_empty() {
            args["status"] = status.into();
        }
        let read = |v: &Value, _: &Reply| {
            let logs = v["logs"].as_array().map(Vec::as_slice).unwrap_or_default();
            let keep = logs
                .iter()
                .map(|l| Row::Email {
                    id: l["id"].as_i64().unwrap_or_default(),
                })
                .collect();
            let show: Vec<EmailRow> = logs
                .iter()
                .map(|l| EmailRow {
                    id: 0,
                    to: text(&l["to"]),
                    subject: text(&l["subject"]),
                    status: text(&l["status"]),
                    error: text(&l["error_message"]),
                    at: text(&l["date_time"]),
                    can_send: l["can_retry"] == true,
                })
                .collect();
            (keep, show)
        };
        let first = Some(Row::Email { id: 0 });
        let list = self.read_list(id, "get-email-logs", args, first, read);
        let stats = async {
            let stats = self.call_ability_inner(id, "get-email-stats", json!({}));
            stats.await.ok()
        };
        let (list, stats) = tokio::join!(list, stats);
        let (show, ids, off) = list?;
        let mut rows = show.unwrap_or_default();
        rows.iter_mut().zip(ids).for_each(|(r, id)| r.id = id);
        // With no emails the site says 0, which would read as none arrived.
        let sent_rate = stats
            .filter(|s| s["total_logs"].as_u64() > Some(0))
            .and_then(|s| s["success_rate"].as_f64());
        let total = None;
        Ok(Emails {
            list: List { rows, total, off },
            sent_rate,
        })
    }

    /// Send a failed email again, to the people it went to before.
    pub async fn email_resend(&self, id: u64) -> Result<(), SiteError> {
        let _work = self.working().await;
        let (site, row) = self.take(id, |r| matches!(r, Row::Email { .. }))?;
        let Row::Email { id: email } = row else {
            unreachable!("just matched")
        };
        let lock = self.site_lock(site);
        let _one = lock.lock().await;
        let r = self
            .change(site, "resend-email", &json!({ "id": email }), LOST_MAIL)
            .await;
        self.over(site, id);
        let what = "Sent a failed email again";
        self.note_quietly(site, what, "The site didn't send it.", &r);
        r.map(drop)
    }

    /// Scheduled tasks, soonest first. Late is by the site's clock, never this computer's.
    pub async fn tasks_list(&self, id: i64, search: &str) -> Result<Tasks, SiteError> {
        let _work = self.working().await;
        let read = |v: &Events, reply: &Reply| {
            let now = site_clock(&reply.headers);
            let show: Vec<TaskRow> = v
                .events
                .iter()
                .map(|e| {
                    let at = e.timestamp.as_i64().unwrap_or_default();
                    TaskRow {
                        id: 0,
                        hook: text(&e.hook),
                        args: e.args.as_ref().map(|a| short(a.get())).unwrap_or_default(),
                        at,
                        schedule: text(&e.schedule),
                        interval: e.interval.as_i64().unwrap_or_default(),
                        late: now.is_some_and(|now| now - at > LATE),
                    }
                })
                .collect();
            let keep = v.events.iter().map(Event::row).collect();
            (keep, (show, v.total))
        };
        let first = Row::Task {
            hook: String::new(),
            at: 0,
            args: String::new(),
        };
        let args = json!({ "limit": PAGE, "hook": search });
        let (show, ids, off) = self
            .read_list(id, "list-cron-events", args, Some(first), read)
            .await?;
        let (mut rows, total) = show.unwrap_or_default();
        rows.iter_mut().zip(ids).for_each(|(r, id)| r.id = id);
        Ok(Tasks {
            stuck: rows.iter().filter(|r| r.late).count() > STUCK,
            list: List { rows, total, off },
        })
    }

    /// Run a task now. The tool finds one by its hook and arguments alone, so the list is
    /// read first: the task must still be there at the time it was shown with.
    pub async fn task_run(&self, id: u64) -> Result<(), SiteError> {
        let _work = self.working().await;
        let (site, row) = self.take(id, |r| matches!(r, Row::Task { .. }))?;
        let lock = self.site_lock(site);
        let _one = lock.lock().await;
        let r = self.run_task(site, &row).await;
        self.over(site, id);
        let what = format!("Ran {}", task_name(&row));
        self.note_quietly(site, &what, "It didn't run.", &r);
        r
    }

    async fn run_task(&self, site: i64, row: &Row) -> Result<(), SiteError> {
        let Row::Task { hook, args, .. } = row else {
            unreachable!("only tasks are run")
        };
        let ask = json!({ "limit": PAGE, "hook": hook });
        let reply = self
            .ability_reply(site, "list-cron-events", &ask, Retry::ReadOnly)
            .await?;
        let now = typed::<Events>(&reply).unwrap_or(Events {
            total: None,
            events: vec![],
        });
        self.tool_output(site, rpc_result(reply)?)?;
        if !now.events.iter().any(|e| e.row() == *row) {
            return Err(plain(
                "This task isn't on the site any more as it was shown. Read the list again.",
            ));
        }
        let ask = TaskArgs {
            hook,
            args: raw(args)?,
            timestamp: None,
        };
        self.change(site, "run-cron-event", &ask, LOST).await?;
        Ok(())
    }

    /// Delete a task. Gives what puts it back.
    pub async fn task_delete(&self, id: u64) -> Result<Changed, SiteError> {
        let _work = self.working().await;
        let (site, row) = self.take(id, |r| matches!(r, Row::Task { .. }))?;
        let Row::Task { hook, at, args } = &row else {
            unreachable!("just matched")
        };
        let lock = self.site_lock(site);
        let _one = lock.lock().await;
        let ask = TaskArgs {
            hook,
            args: raw(args)?,
            timestamp: Some(*at),
        };
        let r = self.undoable(site, "delete-cron-event", &ask).await;
        self.over(site, id);
        let what = format!("Deleted {}", task_name(&row));
        let (_, undo) = self.record_result(Actor::Human, Some(site), &what, r)?;
        Ok(Changed { places: 1, undo })
    }

    pub async fn task_undo(&self, undo: u64) -> Result<(), SiteError> {
        let what = "Put a deleted scheduled task back";
        self.take_back(undo, "delete-cron-event", what).await
    }

    /// Code snippets by name. Their code is never asked for, and nothing here changes one.
    pub async fn snippets_list(
        &self,
        id: i64,
        search: &str,
    ) -> Result<List<SnippetRow>, SiteError> {
        let _work = self.working().await;
        let args = json!({ "limit": PAGE, "search": search });
        let read = |v: &Value, _: &Reply| {
            let list = v["snippets"].as_array().into_iter().flatten();
            let show: Vec<SnippetRow> = list
                .map(|s| SnippetRow {
                    file: text(&s["filename"]),
                    name: text(&s["name"]),
                    description: text(&s["description"]),
                    kind: text(&s["type"]),
                    on: s["status"] == "published",
                    runs: text(&s["run_at"]),
                })
                .collect();
            (vec![], (show, v["total"].as_u64()))
        };
        let (show, _, off) = self
            .read_list(id, "list-snippets", args, None, read)
            .await?;
        let (rows, total) = show.unwrap_or_default();
        Ok(List { rows, total, off })
    }

    /// Where a snippet opens in the site's Code Manager. White label moves that page to another address, and only the site
    /// knows which. A site that doesn't say has it at the usual one, as nearly all do.
    pub async fn code_manager(&self, id: i64, file: &str) -> Result<String, SiteError> {
        let _work = self.working().await;
        let site = self.pro_site(id, "list-snippets")?;
        let names = json!({ "names": ["cm_enable_white_label", "cm_white_label_menu_slug"] });
        let said = match has_tool(&site, "get-settings") {
            true => self.call_ability_inner(id, "get-settings", names).await,
            false => Ok(Value::Null),
        };
        let admin = format!("{}/wp-admin/", site.url.trim_end_matches('/'));
        let Some(menu) = menu_of(&said.unwrap_or_default()["settings"]) else {
            return on_site(&site, &admin);
        };
        let query = [
            ("page", &*format!("{menu}-code")),
            ("action", "edit"),
            ("file", file),
        ];
        let url = reqwest::Url::parse_with_params(&format!("{admin}admin.php"), query)
            .map_err(|_| plain("The site has no address."))?;
        on_site(&site, url.as_str())
    }
}

/// The menu Classic Monks has on a site. `None`: it has a name of its own there, and not one a page can have.
fn menu_of(settings: &Value) -> Option<String> {
    let on = match &settings["cm_enable_white_label"] {
        Value::Bool(on) => *on,
        Value::Number(n) => n.as_i64() != Some(0),
        v => !matches!(&*text(v), "" | "0"),
    };
    let name = match &settings["cm_white_label_menu_slug"] {
        v if on && !v.is_null() => text(v),
        _ => return Some("classic-monks".into()),
    };
    let fits = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
    (!name.is_empty() && name.chars().all(fits)).then_some(name)
}

/// What the run and delete tools take. `args` is the site's own JSON.
#[derive(Serialize)]
struct TaskArgs<'a> {
    hook: &'a str,
    args: Box<RawValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    timestamp: Option<i64>,
}

fn raw(args: &str) -> Result<Box<RawValue>, SiteError> {
    RawValue::from_string(args.into()).map_err(|_| plain(READ_AGAIN))
}

fn task_name(row: &Row) -> String {
    let Row::Task { hook, .. } = row else {
        return "a scheduled task".into();
    };
    let short: String = hook.chars().filter(|c| !c.is_control()).take(100).collect();
    format!("the scheduled task {short}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Options;
    use crate::testsite::{Task, TestSite};
    use std::sync::Arc;

    async fn core_at(home: &std::path::Path) -> Arc<Core> {
        let opts = Options {
            keychain: Ok(keyring_core::mock::Store::new().unwrap()),
            ..Default::default()
        };
        Core::start(home, opts).await.unwrap()
    }

    fn browser(url: &str) -> std::io::Result<()> {
        let url = url.to_string();
        tokio::spawn(async move { reqwest::get(url).await });
        Ok(())
    }

    /// A site with Classic Monks Pro, connected.
    async fn pro() -> (tempfile::TempDir, Arc<Core>, TestSite, i64) {
        let home = tempfile::tempdir().unwrap();
        let core = core_at(home.path()).await;
        let site = TestSite::start().await;
        site.state().pro = true;
        site.state()
            .pages
            .insert("/shop/".into(), (200, String::new()));
        let s = core.add_site_oauth(&site.url, browser).await.unwrap();
        (home, core, site, s.id)
    }

    fn link(site: &TestSite, n: i64, health: &str) -> Value {
        json!({
            "id": n, "url": format!("https://gone.test/{n}"), "referrer": format!("{}/shop/", site.url.trim_end_matches('/')),
            "response_code": 404, "health": health, "error": "Not Found", "last_checked": "2026-12-28 09:00:00",
        })
    }

    fn email(n: i64, status: &str) -> Value {
        json!({
            "id": n, "date_time": "2026-12-28 09:00:00", "to": "anna@example.com", "subject": format!("Order {n}"),
            "status": status, "error_message": "", "can_retry": status == "failed",
        })
    }

    fn task(hook: &str, at: i64, args: &str) -> Task {
        Task {
            hook: hook.into(),
            at,
            args: args.into(),
            schedule: "hourly".into(),
        }
    }

    fn count(site: &TestSite, tool: &str) -> usize {
        site.state().calls.iter().filter(|(t, _)| t == tool).count()
    }

    const HARD: &str = r#"{"b":1.0,"a":[],"o":{},"n":9007199254740993,"f":1e2,"\u00e9\/":"\u0928 \ud83d\ude00","deep":{"z":[1,2.50,{"y":null,"x":{}}]}}"#;

    #[tokio::test]
    async fn a_tasks_arguments_go_back_byte_for_byte() {
        let (_h, core, site, s) = pro().await;
        let lists = [
            HARD,
            "{}",
            "[]",
            r#"["7",7,-0.0,123456789012345678901234567890]"#,
        ];
        for (i, args) in lists.iter().enumerate() {
            site.state().tasks.push(task("sync", 100 + i as i64, args));
        }
        let shown = core.tasks_list(s, "").await.unwrap().list;
        assert_eq!(shown.total, Some(4));
        assert_eq!(
            shown.rows[0].args,
            r#"{"b":1.0,"a":[],"o":{},"n":9007199254740993,"f":1e2,"é/":"न 😀","deep":{"z":[1,2.50,{"y":null,"x":{}}]}}"#
        );
        assert_eq!(
            (shown.rows[1].args.as_str(), shown.rows[2].args.as_str()),
            ("", "")
        );
        for r in &shown.rows {
            core.task_run(r.id).await.unwrap();
        }
        let ran: Vec<String> = site.state().ran.iter().map(|(_, a)| a.clone()).collect();
        assert_eq!(ran, lists);

        // Deleted by hook, arguments and time, and put back as it was.
        let before = site.state().tasks.clone();
        let shown = core.tasks_list(s, "").await.unwrap().list;
        let gone = core.task_delete(shown.rows[0].id).await.unwrap();
        assert_eq!(site.state().tasks, before[1..]);
        core.task_undo(gone.undo.expect("one row for certain"))
            .await
            .unwrap();
        assert_eq!(site.state().tasks.last(), Some(&before[0]));
        let did: Vec<String> = core
            .activity_log(None)
            .unwrap()
            .into_iter()
            .map(|e| e.what)
            .collect();
        assert_eq!(
            did[..2],
            [
                "Put a deleted scheduled task back",
                "Deleted the scheduled task sync"
            ]
        );
        assert_eq!(did[2], "Ran the scheduled task sync");
    }

    #[tokio::test]
    async fn a_task_its_own_site_cant_find_says_so_plainly() {
        let (_h, core, site, s) = pro().await;
        site.state().tasks = vec![task("mail_queue", 4_000_000_000, "[1.0]")];
        site.state().task_gone = true;
        for run in [true, false] {
            let id = core.tasks_list(s, "").await.unwrap().list.rows[0].id;
            let e = match run {
                true => core.task_run(id).await.unwrap_err(),
                false => core.task_delete(id).await.unwrap_err(),
            };
            assert_eq!(e.to_string(), TASK_NOT_FOUND);
        }
        assert!(site.state().ran.is_empty());
        assert_eq!(site.state().tasks.len(), 1);
    }

    #[tokio::test]
    async fn the_task_that_runs_is_the_one_shown() {
        let (_h, core, site, s) = pro().await;
        site.state().tasks = vec![task("a", 100, "[1]"), task("b", 200, "[2]")];
        let shown = core.tasks_list(s, "").await.unwrap().list.rows;
        // The site moved on: another is first now, and a's next time is another one.
        site.state().tasks = vec![task("b", 200, "[2]"), task("a", 3700, "[1]")];
        let e = core.task_run(shown[0].id).await.unwrap_err();
        assert!(e.to_string().contains("isn't on the site any more"), "{e}");
        assert!(site.state().ran.is_empty());
        core.task_run(shown[1].id).await.unwrap();
        assert_eq!(site.state().ran, [("b".to_string(), "[2]".to_string())]);
        assert!(core.task_delete(shown[0].id).await.is_err(), "used up");

        // A number of another kind, or one nobody gave out, does nothing.
        site.state().emails = vec![email(1, "failed")];
        let mail = core.emails_list(s, "", "").await.unwrap().list.rows;
        for id in [mail[0].id, 999] {
            assert_eq!(core.task_run(id).await.unwrap_err().to_string(), READ_AGAIN);
        }
    }

    #[tokio::test]
    async fn late_is_by_the_sites_own_clock() {
        let (_h, core, site, s) = pro().await;
        site.state().site_time = Some(1_000_000);
        site.state().tasks = vec![
            task("late", 1_000_000 - 601, "[]"),
            task("ordinary", 1_000_000 - 600, "[]"),
            task("next", 1_000_000 + 60, "[]"),
        ];
        let t = core.tasks_list(s, "").await.unwrap();
        let late: Vec<bool> = t.list.rows.iter().map(|r| r.late).collect();
        assert_eq!((late, t.stuck), (vec![true, false, false], false));
        site.state().tasks = (0..11).map(|n| task("late", n, "[]")).collect();
        assert!(core.tasks_list(s, "").await.unwrap().stuck);
        site.state().tasks.pop();
        assert!(
            !core.tasks_list(s, "").await.unwrap().stuck,
            "ten are not too many"
        );
        assert_eq!(
            core.tasks_list(s, "nothing").await.unwrap().list.total,
            Some(0)
        );
    }

    #[tokio::test]
    async fn a_link_is_replaced_and_put_back() {
        let (_h, core, site, s) = pro().await;
        let all: Vec<Value> = (1..=130).map(|n| link(&site, n, "broken")).collect();
        site.state().links = all;
        let odd = link(&site, 500, "warning");
        site.state().links.push(odd);
        let first = core.links_list(s, false, 0).await.unwrap();
        let more = core.links_list(s, false, 100).await.unwrap();
        assert_eq!(
            (first.rows.len(), more.rows.len(), first.total),
            (100, 30, Some(130))
        );
        assert_eq!(more.rows[0].url, "https://gone.test/101");
        let maybe = core.links_list(s, true, 0).await.unwrap().rows;
        assert_eq!((maybe.len(), maybe[0].warning), (1, true));

        let first = core.links_list(s, false, 0).await.unwrap().rows;
        for bad in [
            "javascript:alert(1)",
            "ftp://x.test/a",
            "//x.test/a",
            "https://",
            "x",
            "https://x.test/a b",
            "data:text/html,x",
            " ",
        ] {
            let e = core.link_replace(first[0].id, bad).await.unwrap_err();
            assert!(
                e.to_string().starts_with("Enter a full web address"),
                "{bad}: {e}"
            );
        }
        let e = core
            .link_replace(first[0].id, "https://gone.test/1")
            .await
            .unwrap_err();
        assert!(e.to_string().contains("has now"));
        assert_eq!(count(&site, "replace-broken-link"), 0);
        let done = core
            .link_replace(first[0].id, " https://new.test/a ")
            .await
            .unwrap();
        assert_eq!(done.places, 2);
        assert_eq!(
            site.state()
                .calls
                .iter()
                .find(|(t, _)| t == "replace-broken-link")
                .unwrap()
                .1,
            json!({ "link_id": 1, "new_url": "https://new.test/a" })
        );
        assert_eq!(
            core.link_replace(first[0].id, "https://new.test/b")
                .await
                .unwrap_err()
                .to_string(),
            READ_AGAIN
        );
        let undo = done.undo.unwrap();
        assert!(
            core.task_undo(undo).await.is_err(),
            "it takes back a link, not a task"
        );
        core.link_undo(undo).await.unwrap();
        assert!(core.link_undo(undo).await.is_err(), "once only");
        assert_eq!(site.state().links[0]["id"], 1);

        // Leaving the page forgets the rest.
        core.site_tools_left();
        assert_eq!(
            core.link_replace(first[1].id, "https://new.test/a")
                .await
                .unwrap_err()
                .to_string(),
            READ_AGAIN
        );
    }

    #[tokio::test]
    async fn undo_is_offered_only_for_a_row_that_is_ours_for_certain() {
        let (_h, core, site, s) = pro().await;
        let ours = |c: &Changed| c.undo.is_some();
        // The same change from before doesn't count, and another input doesn't either.
        site.state().tasks = vec![task("a", 1, "[]"); 1];
        let id = core.tasks_list(s, "").await.unwrap().list.rows[0].id;
        assert!(ours(&core.task_delete(id).await.unwrap()));
        site.state().tasks = vec![task("a", 1, "[]")];
        let id = core.tasks_list(s, "").await.unwrap().list.rows[0].id;
        assert!(
            ours(&core.task_delete(id).await.unwrap()),
            "the older row isn't in the way"
        );

        // Someone else did the very same meanwhile: which one is ours can't be told.
        // Another task, a try that failed and a row without undo are never ours.
        let twin = site.state().activity[0].clone();
        for (field, value, offered) in [
            ("id", json!(50), false),
            (
                "input",
                json!({ "hook": "b", "args": [], "timestamp": 1 }),
                true,
            ),
            ("status", json!("error"), true),
            ("can_undo", json!(false), true),
        ] {
            site.state().tasks = vec![task("a", 1, "[]")];
            site.state().activity.clear();
            let id = core.tasks_list(s, "").await.unwrap().list.rows[0].id;
            let go = site.hold("delete-cron-event");
            let meanwhile = async {
                while site.state().held == 0 {
                    tokio::task::yield_now().await;
                }
                let mut twin = twin.clone();
                twin["id"] = 50.into();
                twin[field] = value;
                site.state().activity.insert(0, twin);
                go.send(true).unwrap();
            };
            let (gone, ()) = tokio::join!(core.task_delete(id), meanwhile);
            assert_eq!(ours(&gone.unwrap()), offered, "{field}");
        }
    }

    #[test]
    fn inputs_are_compared_as_php_reads_them() {
        let same = |a: Value, b: Value| same_input(&a, &b);
        assert!(same(
            json!({ "args": {}, "x": [[]] }),
            json!({ "args": [], "x": [{}] })
        ));
        assert!(!same(json!({ "args": [1] }), json!({ "args": [2] })));
        assert!(!same(json!({ "args": [1] }), json!({ "args": [1, 2] })));
        assert!(!same(json!({ "a": 1 }), json!({ "a": 1, "b": 2 })));
        assert!(
            !same(json!({ "a": 1.0 }), json!({ "a": 1 })),
            "the site logged another number"
        );
    }

    #[tokio::test]
    async fn a_failed_email_is_sent_once() {
        let (_h, core, site, s) = pro().await;
        site.state().emails = vec![email(3, "failed"), email(2, "sent"), email(1, "sent")];
        let e = core.emails_list(s, "failed", "").await.unwrap();
        assert_eq!((e.list.rows.len(), e.sent_rate.unwrap().round()), (1, 67.0));
        assert!(e.list.rows[0].can_send);
        assert_eq!(
            core.emails_list(s, "", "ORDER 2")
                .await
                .unwrap()
                .list
                .rows
                .len(),
            1
        );
        let id = core.emails_list(s, "", "").await.unwrap().list.rows[0].id;

        // Two clicks at once, and the list read while the first is on its way.
        let go = site.hold("resend-email");
        let meanwhile = async {
            while site.state().held == 0 {
                tokio::task::yield_now().await;
            }
            assert_eq!(
                core.email_resend(id).await.unwrap_err().to_string(),
                IN_HAND
            );
            let again = core.emails_list(s, "failed", "").await.unwrap().list.rows[0].id;
            assert_eq!(
                core.email_resend(again).await.unwrap_err().to_string(),
                IN_HAND
            );
            go.send(true).unwrap();
        };
        // A second click that waits for the site instead of being refused would wait for ever.
        let both = async { tokio::join!(core.email_resend(id), meanwhile) };
        let (sent, ()) = tokio::time::timeout(std::time::Duration::from_secs(30), both)
            .await
            .expect("the second click is refused at once");
        sent.unwrap();
        assert_eq!(
            core.email_resend(id).await.unwrap_err().to_string(),
            READ_AGAIN
        );
        assert_eq!(site.state().mails, [3]);
        assert!(
            site.state()
                .calls
                .iter()
                .all(|(_, a)| a.get("include_body").is_none())
        );
        site.state().emails.clear();
        assert_eq!(core.emails_list(s, "", "").await.unwrap().sent_rate, None);
    }

    #[tokio::test]
    async fn a_site_is_changed_one_thing_at_a_time() {
        let (_h, core, site, s) = pro().await;
        site.state().emails = vec![email(3, "failed")];
        site.state().links = vec![link(&site, 1, "broken"), link(&site, 2, "broken")];
        // The same task twice: only its time tells them apart.
        site.state().tasks = [1, 2, 3].map(|at| task("a", at, "[]")).into();
        let links = core.links_list(s, false, 0).await.unwrap().rows;
        let mail = core.emails_list(s, "", "").await.unwrap().list.rows[0].id;
        let tasks = core.tasks_list(s, "").await.unwrap().list.rows;
        let undo = core.task_delete(tasks[1].id).await.unwrap().undo.unwrap();
        let left = || -> Vec<i64> { site.state().tasks.iter().map(|t| t.at).collect() };
        assert_eq!(left(), [1, 3]);

        let go = site.hold("resend-email");
        let calls = || site.state().calls.len();
        let meanwhile = async {
            while site.state().held == 0 {
                tokio::task::yield_now().await;
            }
            let before = calls();
            // Time enough for the others to reach the site, were they not waiting.
            for _ in 0..5 {
                core.emails_list(s, "", "").await.unwrap();
            }
            assert_eq!(calls(), before + 10, "a list and its rate, five times");
            go.send(true).unwrap();
        };
        let (a, b, c, d, e, f, ()) = tokio::join!(
            core.email_resend(mail),
            core.link_replace(links[0].id, "https://new.test/"),
            core.links_rescan(links[1].id),
            core.task_run(tasks[0].id),
            core.task_delete(tasks[2].id),
            core.task_undo(undo),
            meanwhile
        );
        a.unwrap();
        b.unwrap();
        c.unwrap();
        d.unwrap();
        e.unwrap();
        f.unwrap();
    }

    #[tokio::test]
    async fn a_list_read_while_a_change_ends_is_read_again() {
        let (_h, core, site, s) = pro().await;
        // Not the first change: each one counts.
        site.state().emails = vec![email(4, "failed"), email(3, "failed")];
        let rows = core.emails_list(s, "failed", "").await.unwrap().list.rows;
        core.email_resend(rows[0].id).await.unwrap();
        let id = rows[1].id;
        let go = site.hold("get-email-logs");
        let change = async {
            while site.state().held == 0 {
                tokio::task::yield_now().await;
            }
            core.email_resend(id).await.unwrap();
            go.send(true).unwrap();
        };
        let reads = count(&site, "get-email-logs");
        let (list, ()) = tokio::join!(core.emails_list(s, "failed", ""), change);
        assert!(list.unwrap().list.rows.is_empty());
        assert_eq!(count(&site, "get-email-logs"), reads + 2);
    }

    #[tokio::test]
    async fn a_lost_answer_says_so_and_nothing_is_done_twice() {
        let (_h, core, site, s) = pro().await;
        let l = link(&site, 1, "broken");
        site.state().links = vec![l.clone(), link(&site, 2, "broken")];
        site.state().emails = vec![email(3, "failed")];
        site.state().tasks = vec![task("a", 1, "[]"), task("b", 2, "[]")];
        let links = core.links_list(s, false, 0).await.unwrap().rows;
        let mails = core.emails_list(s, "", "").await.unwrap().list.rows;
        let tasks = core.tasks_list(s, "").await.unwrap().list.rows;
        let lose = |tool: &str| site.state().lose_answer = Some(tool.into());

        lose("resend-email");
        assert_eq!(
            core.email_resend(mails[0].id)
                .await
                .unwrap_err()
                .to_string(),
            LOST_MAIL
        );
        assert_eq!(site.state().mails, [3]);
        site.state().emails = vec![email(4, "failed")];
        let id = core.emails_list(s, "", "").await.unwrap().list.rows[0].id;
        site.state().empty_answer = Some("resend-email".into());
        let e = core.email_resend(id).await.unwrap_err();
        assert_eq!(e.to_string(), LOST_MAIL, "an empty answer is a lost one");
        assert_eq!(site.state().mails, [3, 4]);
        lose("replace-broken-link");
        let e = core
            .link_replace(links[0].id, "https://new.test/")
            .await
            .unwrap_err();
        assert_eq!(e.to_string(), LOST);
        lose("rescan-post-links");
        assert_eq!(
            core.links_rescan(links[1].id)
                .await
                .unwrap_err()
                .to_string(),
            LOST
        );
        lose("run-cron-event");
        assert_eq!(
            core.task_run(tasks[0].id).await.unwrap_err().to_string(),
            LOST
        );
        lose("delete-cron-event");
        assert_eq!(
            core.task_delete(tasks[1].id).await.unwrap_err().to_string(),
            LOST
        );
        for tool in [
            "replace-broken-link",
            "rescan-post-links",
            "run-cron-event",
            "delete-cron-event",
        ] {
            assert_eq!(count(&site, tool), 1, "{tool}");
        }
        // Undo as well.
        let id = core.tasks_list(s, "").await.unwrap().list.rows[0].id;
        let undo = core.task_delete(id).await.unwrap().undo.unwrap();
        lose("undo-operation");
        assert_eq!(core.task_undo(undo).await.unwrap_err().to_string(), LOST);
        assert_eq!(
            core.task_undo(undo).await.unwrap_err().to_string(),
            READ_AGAIN
        );
        assert_eq!(count(&site, "undo-operation"), 1);
    }

    #[test]
    fn an_answer_that_says_nothing_is_a_lost_one() {
        let reply = |status, body: &str| Reply {
            status,
            headers: Default::default(),
            body: body.into(),
        };
        assert!(lost(&reply(200, "")), "a task that ends PHP");
        assert!(lost(&reply(504, "<html>Gateway timeout</html>")));
        assert!(lost(&reply(408, "")), "a server that gave up waiting");
        assert!(!lost(&reply(403, "<html>Blocked</html>")));
        assert!(!lost(&reply(200, r#"{"result":{"isError":true}}"#)));
        assert!(!lost(&reply(500, r#"{"error":{"message":"no"}}"#)));
    }

    #[tokio::test]
    async fn a_page_is_checked_again_by_the_post_it_names() {
        let (_h, core, site, s) = pro().await;
        let mut elsewhere = link(&site, 2, "broken");
        elsewhere["referrer"] = "https://other.test/shop/".into();
        let mut archive = link(&site, 3, "broken");
        archive["referrer"] = site.url.clone().into();
        // The page names a post, and the post says it lives at another address.
        let mut other = link(&site, 4, "broken");
        other["referrer"] = format!("{}/shop/?paged=2", site.url.trim_end_matches('/')).into();
        site.state().links = vec![
            link(&site, 1, "broken"),
            elsewhere,
            archive,
            other,
            link(&site, 5, "broken"),
        ];
        let rows = core.links_list(s, false, 0).await.unwrap().rows;
        assert_eq!(core.links_rescan(rows[0].id).await.unwrap(), 5);
        // What a page that refuses says about posts doesn't count.
        site.state().refuses_visitors = Some(403);
        assert_eq!(
            core.links_rescan(rows[4].id).await.unwrap_err().to_string(),
            NOT_A_POST
        );
        site.state().refuses_visitors = None;
        for r in &rows[1..4] {
            assert_eq!(
                core.links_rescan(r.id).await.unwrap_err().to_string(),
                NOT_A_POST
            );
        }
        let asked: Vec<Value> = site
            .state()
            .calls
            .iter()
            .filter(|(t, _)| t == "rescan-post-links")
            .map(|c| c.1.clone())
            .collect();
        assert_eq!(asked, [json!({ "post_id": 5 }), json!({ "post_id": 5 })]);
    }

    #[test]
    fn a_page_says_which_post_it_is() {
        let p = post_id;
        assert_eq!(
            p("<head><link rel=\"shortlink\" href=\"https://x.test/?p=42\" /></head>"),
            Some(42)
        );
        assert_eq!(
            p("<body class=\"home page-template page-id-7 parent-pageid-9\">"),
            Some(7)
        );
        assert_eq!(
            p("<link rel='shortlink' href='https://x.test/' /><body class='single postid-8'>"),
            Some(8)
        );
        assert_eq!(p("<body data-x=\"postid-3\"><p class=\"postid-4\">"), None);
        assert_eq!(p("<body class=\"archive\"><link href='?p=3'>"), None);
        assert_eq!(p("<body class=\"postid-\"> <link"), None);
        assert_eq!(p(""), None);
    }

    #[tokio::test]
    async fn a_part_that_is_off_and_a_site_that_fails_are_told_apart() {
        let (_h, core, site, s) = pro().await;
        site.state().module_off = vec![
            "get-broken-links",
            "get-email-logs",
            "get-email-stats",
            "list-snippets",
        ];
        let off = core.links_list(s, false, 0).await.unwrap();
        assert_eq!(
            (off.rows.len(), off.off.as_deref()),
            (
                0,
                Some(&*format!(
                    "Turn on \"Enable Broken Link Detection\" under Core first. That is in Classic Monks on {}, not in WP Sites HQ.",
                    core.site(s).unwrap().name
                ))
            )
        );
        assert!(
            core.emails_list(s, "", "")
                .await
                .unwrap()
                .list
                .off
                .is_some()
        );
        assert!(core.snippets_list(s, "").await.unwrap().off.is_some());
        // Every other call says it too. What isn't a switch of Classic Monks stays as the site says it.
        let said = |m: &str| {
            let e = json!({ "isError": true, "structuredContent": { "error": m, "code": "cm_module_disabled" } });
            core.tool_output(s, e).unwrap_err().to_string()
        };
        let name = core.site(s).unwrap().name;
        assert_eq!(
            said("Turn on \"Plugin & Theme Rollback\" under Core > Plugins first."),
            format!(
                "Turn on \"Plugin & Theme Rollback\" under Core > Plugins first. That is in Classic Monks on {name}, not in WP Sites HQ."
            )
        );
        assert_eq!(
            said("Activate the Bricks theme first."),
            "Activate the Bricks theme first."
        );
        site.state().fail_with = Some(("list-cron-events", "Something broke.".into()));
        assert_eq!(
            core.tasks_list(s, "").await.unwrap_err().to_string(),
            "Something broke."
        );
        // Its numbers failing doesn't take the log away.
        site.state().module_off = vec!["get-email-stats"];
        site.state().emails = vec![email(1, "sent")];
        let e = core.emails_list(s, "", "").await.unwrap();
        assert_eq!((e.list.rows.len(), e.sent_rate), (1, None));
    }

    #[tokio::test]
    async fn sites_without_these_lists_say_which_way() {
        let (_h, core, site, s) = pro().await;
        let free = TestSite::start().await;
        let f = core.add_site_oauth(&free.url, browser).await.unwrap().id;
        assert!(
            core.links_list(f, false, 0)
                .await
                .unwrap_err()
                .to_string()
                .contains("isn't on this site")
        );
        let old = TestSite::start().await;
        let b = core
            .add_site_basic(&old.url, "admin", "abcd efgh ijkl mnop qrst uvwx")
            .await
            .unwrap()
            .id;
        assert!(
            core.tasks_list(b, "")
                .await
                .unwrap_err()
                .to_string()
                .contains("Basic mode")
        );
        site.state().snippets = vec![
            json!({ "filename": "a.php", "name": "A", "type": "php", "status": "published", "run_at": "init" }),
            json!({ "filename": "b.css", "name": "B", "status": "draft" }),
        ];
        let list = core.snippets_list(s, "").await.unwrap();
        assert_eq!(
            (list.total, list.rows[0].on, list.rows[1].on),
            (Some(2), true, false)
        );
        assert!(
            site.state()
                .calls
                .iter()
                .all(|(_, a)| a.get("include_code").is_none())
        );
        site.state().emails = vec![email(3, "failed")];
        core.emails_list(s, "", "").await.unwrap();
        assert!(!core.listed.lock().unwrap().rows.is_empty());
        core.mark_sign_in_again(s).unwrap();
        assert!(matches!(
            core.snippets_list(s, "").await,
            Err(SiteError::SignInAgain)
        ));
        // A site that is taken away takes its rows along.
        core.remove_site(s).await.unwrap();
        assert!(core.listed.lock().unwrap().rows.is_empty());
    }

    #[tokio::test]
    async fn a_snippet_opens_where_the_site_has_its_code_manager() {
        let (_h, core, site, s) = pro().await;
        let at = site.url.trim_end_matches('/').to_string();
        let page = |menu: &str| {
            format!("{at}/wp-admin/admin.php?page={menu}-code&action=edit&file=a%26b.php")
        };
        let opens = async || core.code_manager(s, "a&b.php").await.unwrap();
        assert_eq!(opens().await, page("classic-monks"));
        let label = |on: Value, menu: Value| {
            let mut st = site.state();
            st.settings.insert("cm_enable_white_label".into(), on);
            st.settings.insert("cm_white_label_menu_slug".into(), menu);
        };
        for on in [json!(true), json!("1"), json!(1)] {
            label(on, json!("our-agency"));
            assert_eq!(opens().await, page("our-agency"));
        }
        // On, but never given a name of its own.
        label(json!(true), Value::Null);
        assert_eq!(opens().await, page("classic-monks"));
        for off in [json!(false), json!("0"), json!(""), json!(0)] {
            label(off, json!("our-agency"));
            assert_eq!(opens().await, page("classic-monks"));
        }
        // The dashboard, rather than a page that isn't there.
        for bad in ["", "a&page=x", "../x"] {
            label(json!(true), json!(bad));
            assert_eq!(opens().await, format!("{at}/wp-admin/"));
        }
        // One that doesn't say has it at the usual address.
        site.state().fail_with = Some(("get-settings", "Something broke.".into()));
        assert_eq!(opens().await, page("classic-monks"));
    }

    #[tokio::test]
    async fn a_slow_site_holds_only_itself_up() {
        let (_h, core, slow, a) = pro().await;
        let quick = TestSite::start().await;
        quick.state().pro = true;
        let b = core.add_site_oauth(&quick.url, browser).await.unwrap().id;
        let go = slow.hold("list-cron-events");
        let other = async {
            while slow.state().held == 0 {
                tokio::task::yield_now().await;
            }
            core.tasks_list(b, "").await.unwrap();
            go.send(true).unwrap();
        };
        let (first, ()) = tokio::join!(core.tasks_list(a, ""), other);
        first.unwrap();
    }

    #[tokio::test]
    async fn a_change_that_needs_approval_keeps_its_link() {
        let (_h, core, site, s) = pro().await;
        site.state().tasks = vec![task("a", 1, "[]")];
        let id = core.tasks_list(s, "").await.unwrap().list.rows[0].id;
        site.state().operator = false;
        let e = core.task_run(id).await.unwrap_err();
        assert!(
            matches!(&e, SiteError::NeedsApproval { approve_url, .. } if approve_url.contains("cm-ai-approve")),
            "{e}"
        );
        assert!(e.to_string().contains("needs approval"));
        assert_eq!(
            core.activity_log(None).unwrap()[0].outcome,
            Outcome::Waiting
        );
    }

    /// The part of the next test that runs as a program of its own, so all it prints can be read.
    #[tokio::test]
    async fn an_email_goes_everywhere_it_can() {
        let Ok(home) = std::env::var("WPSHQ_TEST_EMAIL_HOME") else {
            return;
        };
        let core = core_at(std::path::Path::new(&home)).await;
        let site = TestSite::start().await;
        site.state().pro = true;
        let s = core.add_site_oauth(&site.url, browser).await.unwrap().id;
        let marked = |n: i64, status: &str| {
            json!({
                "id": n, "date_time": "2026-12-28 09:00:00", "from": "zqmark-from@example.com", "to": "zqmark-to@example.com",
                "subject": "zqmark-subject", "status": status, "error_message": "zqmark-error", "can_retry": true,
            })
        };
        site.state().emails = vec![
            marked(1, "failed"),
            marked(2, "failed"),
            marked(3, "failed"),
            marked(4, "failed"),
        ];
        let list = core
            .emails_list(s, "failed", "zqmark-to")
            .await
            .unwrap()
            .list
            .rows;
        assert_eq!(
            (list.len(), list[0].to.as_str()),
            (4, "zqmark-to@example.com")
        );
        core.email_resend(list[0].id).await.unwrap();
        site.state().fail_with = Some(("resend-email", "Refused for zqmark-to@example.com".into()));
        let e = core.email_resend(list[1].id).await.unwrap_err();
        assert!(
            e.to_string().contains("zqmark-to"),
            "the window is told what the site says"
        );
        site.state().fail_with = None;
        site.state().lose_answer = Some("resend-email".into());
        core.email_resend(list[2].id).await.unwrap_err();
        site.state().operator = false;
        core.email_resend(list[3].id).await.unwrap_err();
        site.state().operator = true;
        // A task's own words can name someone too.
        site.state().tasks = vec![task("mail", 1, "[]")];
        let id = core.tasks_list(s, "").await.unwrap().list.rows[0].id;
        site.state().fail_with = Some((
            "run-cron-event",
            "The event failed: zqmark-to@example.com".into(),
        ));
        core.task_run(id).await.unwrap_err();

        assert!(
            site.state()
                .activity
                .iter()
                .any(|r| r["summary"].as_str().unwrap().contains("zqmark-to"))
        );
        let log = core.activity(s, 1).await.unwrap();
        let log: Vec<_> = log
            .rows
            .into_iter()
            .filter(|r| r.tool == "resend-email")
            .map(|r| r.summary)
            .collect();
        assert!(
            log.contains(&"Sent a failed email again".to_string()),
            "{log:?}"
        );
        assert!(!format!("{log:?}").contains("zqmark"), "{log:?}");
        core.check_site(s).await;
        // What a program on this computer can ask for.
        for (method, params) in [
            ("status", json!({})),
            ("sites.list", json!({})),
            ("site.describe", json!({ "site": s })),
        ] {
            let said = format!("{:?}", crate::ipc::call(&core.home, method, params).await);
            assert!(!said.contains("zqmark"), "{method}: {said}");
        }
        let did = core.activity_log(None).unwrap();
        assert_eq!(
            did.iter()
                .filter(|e| e.what == "Sent a failed email again")
                .count(),
            4
        );
        println!("went everywhere");
        core.finish().await;
    }

    #[test]
    fn nothing_from_an_email_log_is_stored_or_printed() {
        let home = tempfile::tempdir().unwrap();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "site_tools::tests::an_email_goes_everywhere_it_can",
                "--nocapture",
            ])
            .env("WPSHQ_TEST_EMAIL_HOME", home.path())
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout).to_string()
            + &String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success() && said.contains("went everywhere"),
            "{said}"
        );
        assert!(!said.contains("zqmark"), "{said}");
        let mut folders = vec![home.path().to_path_buf()];
        let mut files = 0;
        while let Some(folder) = folders.pop() {
            for f in std::fs::read_dir(folder).unwrap() {
                let f = f.unwrap();
                if f.file_type().unwrap().is_dir() {
                    folders.push(f.path());
                } else if f.file_type().unwrap().is_file() {
                    files += 1;
                    let held = std::fs::read(f.path()).unwrap();
                    let found = held.windows(6).any(|w| w == b"zqmark");
                    assert!(!found, "{} holds something of an email", f.path().display());
                }
            }
        }
        assert!(files > 0, "the database at least");
    }

    #[test]
    fn arguments_read_shortly_and_hide_nothing() {
        assert_eq!(short("[ ]"), "[ ]");
        assert_eq!(
            short(r#"["\u202e\u0000\n\"x\\"]"#),
            r#"["\u202e\u0000\n\"x\\"]"#
        );
        assert_eq!(short("[\"\u{202e}\"]"), "[\"\\u{202e}\"]");
        assert_eq!(short(r#"["\ud83d"]"#), r#"["\ud83d"]"#);
        assert_eq!(
            short(&format!("[\"{}\"]", "é".repeat(300))).chars().count(),
            ARGS_SHOWN + 1
        );
    }
}
