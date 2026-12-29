// SPDX-License-Identifier: GPL-3.0-or-later
//! Alerts outside the app: by email through the person's own mail server, to a Slack or
//! Discord webhook of theirs, or by their own Telegram bot. Straight from this computer, with nothing of ours in between.
//!
//! `plan` decides once for each step of an alert and each channel whether it goes there, and
//! writes that down before anything is sent. `send_waiting` sends what is written down, and
//! says after it what became of it.

use crate::alerts::{NAME, SETTLED, count, host, site_name, tidy};
use crate::connect::{SiteError, plain};
use crate::{Changed, Core};
use jiff::tz::TimeZone;
use lettre::address::Envelope;
use lettre::message::{Attachment, Mailbox, MultiPart, SinglePart, header};
use lettre::transport::smtp::authentication::{Credentials, Mechanism};
use lettre::transport::smtp::client::{AsyncSmtpConnection, Certificate, TlsParameters};
use lettre::transport::smtp::commands::{Data, Mail as MailFrom, Quit, Rcpt};
use lettre::transport::smtp::extension::ClientId;
use lettre::transport::smtp::response::Severity;
use lettre::{Address, Message};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;
use zeroize::Zeroizing;

pub mod telegram;

pub const SLACK: &str = "https://hooks.slack.com/services/";
pub const DISCORD: [&str; 2] = [
    "https://discord.com/api/webhooks/",
    "https://discordapp.com/api/webhooks/",
];

/// How often something that failed or waits is looked at again.
pub(crate) const LOOK_EVERY: Duration = Duration::from_secs(60);
/// What is found within this goes out in one message.
pub(crate) const TOGETHER: Duration = Duration::from_secs(3);

/// Closing the app, or the app taking over from `wpshq`, waits this long for a slow mail
/// server. After that the message goes again at the next start.
const HOLD: Duration = Duration::from_secs(15);

/// Waits after the first failures, then `LATER`, until `TRIES` in about 24 hours.
const RETRY: [i64; 3] = [60, 5 * 60, 30 * 60];
const LATER: i64 = 2 * 3600;
const TRIES: i64 = 15;
/// The longest a service may tell us to wait.
const LONGEST: i64 = 86_400;

/// Lines in one message.
const LINES: usize = 20;
/// Discord's limit for one message.
const DISCORD_MAX: usize = 2000;
const MAX_TO: usize = 10;

const TEST: &str = "WP Sites HQ can reach you here. This is a test.";

/// The step an alert is at: its stage; for a site that was down 0 down, 1 keeps going down,
/// 2 and 3 back up after those.
const STEP: &str =
    "iif(a.kind = 'down', min(a.stage, 1) + 2 * (a.resolved_at IS NOT NULL), a.stage)";

/// What the window sends and shows. Never a secret.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub from: String,
    pub to: Vec<String>,
    /// "Sent by WP Sites HQ on <computer name>" as the last line.
    pub sign: bool,
    /// Slack, Discord: the last letters of the address, to tell two apart.
    pub ends: String,
    /// Telegram: the chat's ID or @name, what it is called, and the bot's name without the @.
    pub chat: String,
    pub chat_name: String,
    pub bot: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Channel {
    pub id: i64,
    pub kind: String,
    pub name: String,
    pub settings: Settings,
    /// Alert kinds, or just "all".
    pub kinds: Vec<String>,
    pub on: bool,
    pub last_ok: Option<i64>,
    /// While off: why it stopped by itself.
    pub error: String,
    /// Something waits, and is tried again then.
    pub next_at: Option<i64>,
    /// Something waits until this computer is online.
    pub offline: bool,
}

/// A channel as the window wants it saved.
#[derive(Debug, Clone, Deserialize)]
pub struct Edit {
    pub id: Option<i64>,
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub settings: Settings,
    pub kinds: Vec<String>,
}

/// A file to send along with an email.
pub struct File {
    pub name: String,
    /// "application/pdf".
    pub mime: String,
    pub bytes: Vec<u8>,
}

/// An email for somebody else, through a saved channel.
pub struct Letter<'a> {
    pub to: &'a [String],
    /// Gets it too, and nobody else sees that: an address for the server, not in the message.
    pub copy: Option<&'a str>,
    /// Who it is from, beside the channel's address.
    pub from: &'a str,
    pub subject: &'a str,
    pub text: &'a str,
    pub files: Vec<File>,
}

/// What became of an email.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mailed {
    /// The server took it, but not for the addresses in `refused`.
    Sent { refused: Vec<String> },
    /// It didn't go out, and why. Another try may help.
    NotSent(String),
    /// The same, and another try can't help: a bad address or a refused sign-in.
    Refused(String),
    /// Nobody was reached, so nothing was handed over.
    NoAnswer(String),
    /// The server had all of it and never answered: it may have gone out.
    Unknown(String),
}

/// Why something didn't go out, in our own words: errors of the libraries carry addresses.
#[derive(Debug)]
struct Failed {
    how: How,
    why: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum How {
    /// Trying again can't help.
    Final,
    /// Not this message, whenever it comes. The channel itself works.
    NotThis,
    Later,
    /// The service said for how many seconds.
    Wait(i64),
    /// Nobody was reached.
    NoAnswer,
    /// Sent, but not confirmed.
    Unknown,
}

fn failed(how: How, why: impl Into<String>) -> Failed {
    Failed {
        how,
        why: why.into(),
    }
}

/// Read from the database.
struct Row {
    id: i64,
    kind: String,
    name: String,
    settings: Settings,
    kinds: Vec<String>,
    on: bool,
    last_ok: Option<i64>,
    error: String,
    held_until: Option<i64>,
    rev: i64,
}

const ROW: &str = "id, kind, name, settings, kinds, on_since, last_ok, error, held_until, rev";

fn row(r: &rusqlite::Row) -> rusqlite::Result<Row> {
    let (settings, kinds): (String, String) = (r.get(3)?, r.get(4)?);
    Ok(Row {
        id: r.get(0)?,
        kind: r.get(1)?,
        name: r.get(2)?,
        settings: serde_json::from_str(&settings).unwrap_or_default(),
        kinds: serde_json::from_str(&kinds).unwrap_or_default(),
        on: r.get::<_, Option<i64>>(5)?.is_some(),
        last_ok: r.get(6)?,
        error: r.get(7)?,
        held_until: r.get(8)?,
        rev: r.get(9)?,
    })
}

fn rows(c: &Connection) -> rusqlite::Result<Vec<Row>> {
    c.prepare_cached(&format!("SELECT {ROW} FROM channels ORDER BY id"))?
        .query_map([], row)?
        .collect()
}

fn find(c: &Connection, id: i64) -> rusqlite::Result<Option<Row>> {
    c.prepare_cached(&format!("SELECT {ROW} FROM channels WHERE id = ?1"))?
        .query_row([id], row)
        .optional()
}

fn wants(kinds: &[String], kind: &str) -> bool {
    // A channel that stopped is told on every other one: nothing else would say it.
    kind == "channel" || kinds.iter().any(|k| k == "all" || k == kind)
}

fn secret_name(id: i64) -> String {
    format!("channel:{id}")
}

fn service(kind: &str) -> &'static str {
    match kind {
        "slack" => "Slack",
        "discord" => "Discord",
        "telegram" => "Telegram",
        _ => "Email",
    }
}

/// Due at `at`. A time further off than any wait we give is from a clock that was set back.
pub(crate) fn is_due(at: Option<i64>, now: i64, longest: i64) -> bool {
    at.is_none_or(|t| t <= now || t > now + longest)
}

/// Write down for each alert's step and each channel that is on whether it goes there. In the
/// transaction that changes the alerts, so nothing falls in between.
pub(crate) fn plan(c: &Connection, now: i64) -> rusqlite::Result<()> {
    type Step = (i64, i64, i64, bool, bool, bool, String, String, bool);
    let undecided: Vec<Step> = c
        .prepare_cached(&format!(
            "SELECT a.id, h.id, {STEP}, a.kind = 'down' AND a.resolved_at IS NOT NULL,
                    a.stage > 0 AND abs(?1 - a.resolved_at) < {SETTLED},
                    a.hidden_at IS NOT NULL OR a.severity = 'info' OR (a.kind <> 'down' AND a.resolved_at IS NOT NULL)
                    -- There before the channel was, and only seen now.
                    OR EXISTS (SELECT 1 FROM security_found f JOIN sites s ON s.id = f.site_id
                               WHERE f.site_id = a.site_id AND NOT f.is_new AND s.added_at <= h.on_since
                               AND a.key = concat('vuln:', f.site_id, ':', f.kind, ':', f.item, ':', f.id)),
                    a.kind, h.kinds,
                    EXISTS (SELECT 1 FROM deliveries d WHERE d.alert_id = a.id AND d.channel_id = h.id
                            AND d.stage < 2 AND d.state <> 'given_up')
             FROM channels h JOIN alerts a
             WHERE h.on_since IS NOT NULL
               AND NOT EXISTS (SELECT 1 FROM deliveries d WHERE d.alert_id = a.id AND d.channel_id = h.id
                               AND d.stage = {STEP})"
        ))?
        .query_map([now], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get::<_, Option<bool>>(4)?.unwrap_or(false),
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get(8)?,
            ))
        })?
        .collect::<Result<_, _>>()?;
    for (alert, channel, step, back, unsettled, unfit, kind, kinds, meant) in undecided {
        // It kept going down: "back up" once it stayed up.
        if back && unsettled {
            continue;
        }
        let kinds: Vec<String> = serde_json::from_str(&kinds).unwrap_or_default();
        // "Back up" goes to whoever was told "down", or still would have been.
        let goes = !unfit && wants(&kinds, &kind) && (!back || meant);
        c.prepare_cached(
            "INSERT INTO deliveries (alert_id, channel_id, stage, state) VALUES (?1, ?2, ?3, ?4)",
        )?
        .execute(params![
            alert,
            channel,
            step,
            if goes { "waiting" } else { "given_up" }
        ])?;
    }
    // Hidden, over, or a later step says it now. A site that is back but not for long enough
    // has no later step yet: its row waits for that one.
    c.prepare_cached(&format!(
        "UPDATE deliveries SET state = 'given_up', next_at = NULL
         WHERE state = 'waiting' AND EXISTS (
            SELECT 1 FROM alerts a WHERE a.id = alert_id AND (
                a.hidden_at IS NOT NULL OR (a.kind <> 'down' AND a.resolved_at IS NOT NULL)
                OR (deliveries.stage <> {STEP} AND EXISTS (
                    SELECT 1 FROM deliveries d WHERE d.alert_id = a.id
                    AND d.channel_id = deliveries.channel_id AND d.stage = {STEP}))))"
    ))?
    .execute([])?;
    Ok(())
}

/// Everything there is now is old news for this channel.
fn baseline(c: &Connection, id: i64) -> rusqlite::Result<()> {
    c.execute(
        &format!(
            "INSERT OR IGNORE INTO deliveries (alert_id, channel_id, stage, state)
             SELECT a.id, ?1, {STEP}, 'given_up' FROM alerts a"
        ),
        [id],
    )?;
    Ok(())
}

fn give_up_waiting(c: &Connection, id: i64) -> rusqlite::Result<()> {
    c.execute(
        "UPDATE deliveries SET state = 'given_up', next_at = NULL WHERE channel_id = ?1 AND state = 'waiting'",
        [id],
    )?;
    Ok(())
}

/// One round for one channel.
struct Round {
    channel: Row,
    /// Alert, step, and whether it is due: the rest goes along.
    steps: Vec<(i64, i64, bool)>,
    note: Note,
    /// The same for the same steps, so a mail server can drop the second of two.
    mark: String,
}

fn rounds(c: &Connection, now: i64, tz: &TimeZone) -> rusqlite::Result<Vec<Round>> {
    let mut out = Vec::new();
    for channel in rows(c)? {
        if !channel.on || !is_due(channel.held_until, now, LONGEST) {
            continue;
        }
        let mut steps = Vec::new();
        let mut told = Vec::new();
        let mut mark = format!("{}", channel.id);
        let mut st = c.prepare_cached(&format!(
            "SELECT d.stage, d.next_at, a.id, a.kind, a.site_id, a.title, a.body, a.opened_at,
                    a.resolved_at IS NOT NULL, s.name, s.url,
                    EXISTS (SELECT 1 FROM deliveries e WHERE e.alert_id = a.id AND e.channel_id = d.channel_id
                            AND e.stage < 2 AND e.state = 'sent')
             FROM deliveries d JOIN alerts a ON a.id = d.alert_id LEFT JOIN sites s ON s.id = a.site_id
             WHERE d.channel_id = ?1 AND d.state = 'waiting' AND d.stage = {STEP}
             ORDER BY a.resolved_at IS NOT NULL, a.severity = 'info', a.severity = 'warning', a.id"
        ))?;
        let mut found = st.query([channel.id])?;
        while let Some(r) = found.next()? {
            let (step, id): (i64, i64) = (r.get(0)?, r.get(2)?);
            steps.push((id, step, is_due(r.get(1)?, now, LATER)));
            let site: (Option<String>, Option<String>) = (r.get(9)?, r.get(10)?);
            let since: i64 = r.get(7)?;
            mark.push_str(&format!(" {id}.{step}.{since}"));
            told.push(Told {
                kind: r.get(3)?,
                site: r.get(4)?,
                name: site.0.unwrap_or_default(),
                url: site.1.unwrap_or_default(),
                title: r.get(5)?,
                body: r.get(6)?,
                since,
                over: r.get(8)?,
                said: r.get(11)?,
            });
        }
        drop(found);
        drop(st);
        if steps.iter().any(|s| s.2) {
            out.push(Round {
                note: note(&told, now, tz),
                channel,
                steps,
                mark,
            });
        }
    }
    Ok(out)
}

/// An alert to put into words.
struct Told {
    kind: String,
    site: Option<i64>,
    name: String,
    url: String,
    title: String,
    body: String,
    since: i64,
    /// Back up.
    over: bool,
    /// This channel was told that it is down.
    said: bool,
}

/// A message before it is written for one service.
#[derive(Debug, Clone, Default, PartialEq)]
struct Note {
    subject: String,
    lines: Vec<String>,
}

/// Without web addresses, which can carry a token or be a link somebody wants clicked, and
/// with `ips` without IP addresses. A version number can look like one.
fn scrub(s: &str, ips: bool, instead: &str) -> String {
    let word = |w: &str| {
        if w.contains("://") || w.to_ascii_lowercase().starts_with("www.") {
            return instead.to_string();
        }
        let bare = w.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != ':');
        let is_ip = bare.trim_end_matches(':').parse::<IpAddr>().is_ok()
            || bare.parse::<SocketAddr>().is_ok()
            || w.trim_matches(|c: char| !c.is_ascii_alphanumeric() && !"[]:".contains(c))
                .parse::<SocketAddr>()
                .is_ok();
        if ips && is_ip {
            instead.to_string()
        } else {
            w.to_string()
        }
    };
    let words: Vec<_> = s.split_whitespace().map(word).collect();
    let kept: Vec<_> = words.iter().filter(|w| !w.is_empty()).cloned().collect();
    kept.join(" ")
}

/// "Since 14:10.", with the day when that isn't today.
fn since(at: i64, now: i64, tz: &TimeZone) -> String {
    let when = |t| jiff::Timestamp::from_second(t).map(|t| t.to_zoned(tz.clone()));
    let (Ok(at), Ok(now)) = (when(at), when(now)) else {
        return String::new();
    };
    let day = if at.date() == now.date() {
        "%H:%M"
    } else {
        "%-d %B, %H:%M"
    };
    format!(" Since {}.", at.strftime(day))
}

/// One alert as (subject, line).
fn says(t: &Told, now: i64, tz: &TimeZone) -> (String, String) {
    let raw = site_name(&t.name, &t.url, NAME);
    let site = match scrub(&raw, true, "") {
        s if s.is_empty() => "A site without a name".to_string(),
        s => s,
    };
    // Not every alert is about a site.
    let named = |s: &str| match &*raw {
        "" => s.to_string(),
        raw => s.replace(raw, &site),
    };
    let title = scrub(&named(&t.title), false, "(a link)");
    let body = scrub(&named(&t.body), false, "its address");
    let all = |s: String| (s.clone(), format!("{s}. {body}"));
    match &*t.kind {
        "down" if t.over => {
            let long = body.strip_prefix("It ").unwrap_or(&body);
            let long = long.trim_end_matches('.');
            let line = if t.said {
                format!("{site} is back up. {body}")
            } else if long.starts_with("went down") {
                format!("{site} {long}, and is back.")
            } else {
                format!("{site} {long} and is back.")
            };
            (format!("{site} is back up"), line)
        }
        "down" => {
            let why = scrub(&body, true, "its address");
            let line = format!("{site} is down. {why}{}", since(t.since, now, tz));
            (format!("{site} is down"), line)
        }
        "certificate" => {
            let title =
                title.replacen("The certificate", &format!("The certificate for {site}"), 1);
            let body = body.strip_prefix(&format!("{}. ", host(&t.url)));
            match body {
                Some(b) => (title.clone(), format!("{title}. {b}")),
                None => all(title),
            }
        }
        "domain" => all(format!("The domain {title}")),
        // Its own words have the errors of the site's code in them.
        "broke" => {
            let title = format!("{site} broke in your update window");
            let line = format!(
                "{title}. An update left it not working. Open WP Sites HQ to see which one and why."
            );
            (title, line)
        }
        _ => all(title),
    }
}

fn note(told: &[Told], now: i64, tz: &TimeZone) -> Note {
    let mut said: Vec<_> = told.iter().map(|t| says(t, now, tz)).collect();
    if said.len() == 1 {
        let (subject, line) = said.remove(0);
        return Note {
            subject,
            lines: vec![line],
        };
    }
    let sites = |over: bool| {
        let of = told.iter().filter(|t| t.over == over);
        of.filter_map(|t| t.site).collect::<HashSet<_>>().len()
    };
    let open = told.iter().filter(|t| !t.over).count();
    let back = sites(true);
    let on = match sites(false) {
        0 => String::new(),
        n => format!(" on {}", count(n, "site")),
    };
    let up = format!("{} back up", if back == 1 { "is" } else { "are" });
    Note {
        subject: match open {
            0 => format!("{} {up}", count(back, "site")),
            _ if back == 0 => format!("{}{on}", count(open, "problem")),
            _ => format!("{}{on}, {back} {up}", count(open, "problem")),
        },
        lines: said.into_iter().map(|s| s.1).collect(),
    }
}

impl Note {
    fn test() -> Self {
        Self {
            subject: "A test from WP Sites HQ".into(),
            lines: vec![TEST.into()],
        }
    }

    /// As one text, with `escape` for the service's own signs and at most `max` letters.
    fn text(&self, sign: Option<&str>, escape: fn(&str) -> String, max: usize) -> String {
        let write = |shown: usize| {
            let mut out = Vec::new();
            if self.lines.len() > 1 {
                out.push(format!("{}:", escape(&self.subject)));
                out.extend(
                    self.lines[..shown]
                        .iter()
                        .map(|l| format!("• {}", escape(l))),
                );
                if shown < self.lines.len() {
                    out.push(format!("and {} more", self.lines.len() - shown));
                }
            } else {
                out.extend(self.lines.iter().map(|l| escape(l)));
            }
            if let Some(computer) = sign {
                out.push(format!("\nSent by WP Sites HQ on {}", escape(computer)));
            }
            out.join("\n")
        };
        (1..=self.lines.len().min(LINES))
            .rev()
            .map(write)
            .find(|t| t.encode_utf16().count() <= max)
            .unwrap_or_else(|| write(0))
    }
}

fn as_is(s: &str) -> String {
    s.into()
}

/// Slack reads `<!channel>` and links between these.
fn for_slack(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Discord reads Markdown. Mentions are off in the request itself.
fn for_discord(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if "\\*_~`|<>[]#".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn computer() -> String {
    let name = match ClientId::default() {
        ClientId::Domain(name) => tidy(name.trim_end_matches(".local"), NAME),
        _ => String::new(),
    };
    if name.is_empty() {
        "this computer".into()
    } else {
        name
    }
}

fn is_local(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

pub(crate) fn address(s: &str) -> Result<Address, String> {
    let s = s.trim();
    let not = || format!("{} isn't an email address.", tidy(s, 80));
    if s.is_empty() {
        return Err("Type an email address.".into());
    }
    if !s.is_ascii() {
        return Err(not());
    }
    s.parse().map_err(|_| not())
}

/// A webhook address as it may be used: the service's own, and nothing behind it.
fn webhook(kind: &str, typed: &str, allowed: &[String]) -> Result<reqwest::Url, String> {
    let not = || {
        let (a, begins) = match kind {
            "slack" => ("a Slack", SLACK),
            _ => ("a Discord", DISCORD[0]),
        };
        format!("This isn't {a} webhook address. One starts with {begins}")
    };
    // As it will be read when it is used, not as it was typed.
    let url = reqwest::Url::parse(typed.trim()).map_err(|_| not())?;
    let rest = allowed
        .iter()
        .find_map(|a| url.as_str().strip_prefix(a.as_str()));
    let parts: Vec<&str> = rest.ok_or_else(not)?.split('/').collect();
    let word = |s: &&str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    let right = parts.iter().all(word)
        && match kind {
            "slack" => parts.len() == 3,
            _ => parts.len() == 2 && parts[0].chars().all(|c| c.is_ascii_digit()),
        };
    if right { Ok(url) } else { Err(not()) }
}

/// Check and tidy what the window sent. Nothing in it is trusted.
fn checked(mut e: Edit) -> Result<Edit, String> {
    if !matches!(&*e.kind, "email" | "slack" | "discord" | "telegram") {
        return Err("WP Sites HQ can't send alerts there.".into());
    }
    e.name = tidy(&e.name, 40);
    if e.name.is_empty() {
        e.name = service(&e.kind).into();
    }
    e.kinds.retain(|k| !k.is_empty() && k.len() <= 40);
    if e.kinds.iter().any(|k| k == "all") {
        e.kinds = vec!["all".into()];
    }
    if e.kinds.is_empty() {
        return Err("Choose at least one kind of alert.".into());
    }
    if e.kind == "telegram" {
        e.settings = telegram::checked(&e.settings)?;
        return Ok(e);
    }
    let sign = e.settings.sign;
    if e.kind != "email" {
        e.settings = Settings {
            sign,
            ..Default::default()
        };
        return Ok(e);
    }
    let s = &mut e.settings;
    (s.ends, s.chat, s.chat_name, s.bot) = Default::default();
    s.from = address(&s.from)?.to_string();
    let mut seen = HashSet::new();
    let mut to = Vec::new();
    for a in &s.to {
        let a = address(a)?.to_string();
        if seen.insert(a.to_ascii_lowercase()) {
            to.push(a);
        }
    }
    if to.is_empty() {
        return Err("Add an address to send to.".into());
    }
    if to.len() > MAX_TO {
        return Err(format!("{MAX_TO} addresses at most."));
    }
    s.to = to;
    s.host = s.host.trim().trim_end_matches('.').to_ascii_lowercase();
    let odd = |c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '-');
    if s.host != "::1" && (s.host.is_empty() || s.host.contains(odd)) {
        return Err("Type the mail server's name, like smtp.example.com.".into());
    }
    if s.port == 0 || !(is_local(&s.host) || matches!(s.port, 465 | 587)) {
        return Err("Use port 465 or 587. The others aren't encrypted for sure.".into());
    }
    s.user = s.user.trim().into();
    if s.user.chars().any(char::is_control) || s.user.len() > 320 {
        return Err("That user name can't be right.".into());
    }
    if s.user.is_empty() && !is_local(&s.host) {
        return Err(
            "Type the user name for the mail server. It is often the email address.".into(),
        );
    }
    Ok(e)
}

/// The mail server's answer to one command, or `None` when it gave none in time.
type Said = Option<lettre::transport::smtp::Error>;

async fn within<T>(
    secs: u64,
    ask: impl Future<Output = Result<T, lettre::transport::smtp::Error>>,
) -> Result<T, Said> {
    match tokio::time::timeout(Duration::from_secs(secs), ask).await {
        Ok(r) => r.map_err(Some),
        Err(_) => Err(None),
    }
}

/// How long one step may take. Servers may look at a message before they say they have it.
const STEP_WAIT: u64 = 30;
const END_WAIT: u64 = 60;

fn is_final(e: &Said) -> bool {
    e.as_ref().is_some_and(|e| e.is_permanent())
}

fn is_microsoft(host: &str) -> bool {
    ["office365.com", "outlook.com", "microsoft.com"]
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

fn refused_addresses(list: &[String]) -> String {
    let (them, s) = match list {
        [one] => (one.clone(), ""),
        many => (many.join(", "), "es"),
    };
    format!("The mail server refused the address{s} {them}.")
}

impl Core {
    fn time(&self) -> i64 {
        self.clock.now().timestamp().as_second()
    }

    fn channels_changed(&self) {
        let _ = self.changed.send(Changed::Channels);
    }

    pub fn channels_list(&self) -> Result<Vec<Channel>, SiteError> {
        let now = self.time();
        let cut_off = self.is_offline() || self.cut_off.load(Ordering::SeqCst);
        self.db(|c| {
            rows(c)?
                .into_iter()
                .map(|r| {
                    let (waits, next): (i64, Option<i64>) = c
                        .prepare_cached(
                            "SELECT count(*), min(coalesce(next_at, 0)) FROM deliveries WHERE channel_id = ?1 AND state = 'waiting'",
                        )?
                        .query_row([r.id], |x| Ok((x.get(0)?, x.get(1)?)))?;
                    let held = r.held_until.filter(|_| !is_due(r.held_until, now, LONGEST));
                    let next = next.map(|n| n.max(held.unwrap_or(0)).max(now));
                    Ok(Channel {
                        id: r.id,
                        kind: r.kind,
                        name: r.name,
                        settings: r.settings,
                        kinds: r.kinds,
                        on: r.on,
                        last_ok: r.last_ok,
                        next_at: next.filter(|_| waits > 0 && !r.error.is_empty()),
                        error: r.error,
                        offline: waits > 0 && cut_off,
                    })
                })
                .collect()
        })
    }

    /// Save a channel. With `test` a test goes out first, and nothing is saved unless it
    /// arrived. `secret` is the password, the webhook address or the bot's token; without one
    /// the bot just checked is taken, or the saved one stays.
    pub async fn channel_save(
        &self,
        edit: Edit,
        secret: Option<String>,
        test: bool,
    ) -> Result<(), SiteError> {
        let secret = secret.map(Zeroizing::new);
        let mut e = checked(edit).map_err(plain)?;
        let was = match e.id {
            None => None,
            Some(id) => Some(
                self.db(|c| find(c, id))?
                    .filter(|w| w.kind == e.kind)
                    .ok_or_else(|| plain("That channel is gone."))?,
            ),
        };
        let mut typed = secret.filter(|s| !s.trim().is_empty());
        let telegram = e.kind == "telegram";
        if telegram
            && typed.is_none()
            && let Some((key, bot)) = self.telegram_key(e.id)
        {
            typed = Some(key);
            e.settings.bot = bot;
        }
        let new = typed.is_some();
        let mail = e.kind == "email";
        let mut secret = match (typed, &was) {
            (Some(s), _) => s,
            // Not to another server or for another name than it was typed for.
            (None, Some(w))
                if !mail
                    || (&w.settings.host, &w.settings.user)
                        == (&e.settings.host, &e.settings.user) =>
            {
                self.channel_secret(w.id).map_err(|f| plain(f.why))?
            }
            (None, Some(_)) => {
                return Err(plain(
                    "Type the password again: the server or the user name is another one now.",
                ));
            }
            (None, None) if mail && e.settings.user.is_empty() => Zeroizing::default(),
            (None, None) if mail => return Err(plain("Type the password.")),
            (None, None) if telegram => return Err(plain("Paste the bot's token.")),
            (None, None) => return Err(plain("Paste the webhook address.")),
        };
        if mail {
            if secret.chars().any(char::is_control) || secret.len() > 1000 {
                return Err(plain("That password can't be right."));
            }
            // Google shows app passwords in four groups.
            if new && e.settings.host.ends_with("gmail.com") {
                secret = Zeroizing::new(secret.split_whitespace().collect());
            }
        } else if telegram {
            secret = telegram::token(&secret).map_err(plain)?;
        } else {
            let url = webhook(&e.kind, &secret, self.webhooks(&e.kind)).map_err(plain)?;
            secret = Zeroizing::new(url.to_string());
            e.settings.ends = secret[secret.len() - 4..].into();
        }
        if test {
            let refused = self
                .send_note(
                    &e.kind,
                    &mut e.settings,
                    &secret,
                    &Note::test(),
                    &mark_now(),
                )
                .await
                .map_err(|f| plain(f.why))?;
            if !refused.is_empty() {
                return Err(plain(refused_addresses(&refused)));
            }
        }
        let vault = self.vault()?;
        let now = self.time();
        let settings = serde_json::to_string(&e.settings).expect("plain struct");
        let kinds = serde_json::to_string(&e.kinds).expect("plain list");
        self.db(|c| {
            // What there is up to now is old for a channel that starts now.
            crate::alerts::evaluate(c, now)?;
            let tx = c.unchecked_transaction()?;
            let ok = test.then_some(now);
            let id = if let Some(w) = &was {
                let n = tx.execute(
                    // One that stopped by itself starts again; one a person turned off stays off.
                    "UPDATE channels SET name = ?2, settings = ?3, kinds = ?4, rev = rev + 1,
                         last_ok = coalesce(?5, last_ok), held_until = NULL,
                         on_since = iif(error <> '', coalesce(on_since, ?6), on_since), error = ''
                     WHERE id = ?1",
                    params![w.id, e.name, settings, kinds, ok, now],
                )?;
                if n == 0 {
                    return Ok(Err(plain("That channel is gone.")));
                }
                if !w.on && !w.error.is_empty() {
                    baseline(&tx, w.id)?;
                }
                tx.execute(
                    "UPDATE deliveries SET tries = 0, next_at = NULL WHERE channel_id = ?1 AND state = 'waiting'",
                    [w.id],
                )?;
                // No longer asked for here.
                tx.execute(
                    "UPDATE deliveries SET state = 'given_up' WHERE channel_id = ?1 AND state = 'waiting'
                     AND EXISTS (SELECT 1 FROM alerts a WHERE a.id = alert_id AND a.kind <> 'channel'
                                 AND NOT EXISTS (SELECT 1 FROM json_each(?2) WHERE value IN ('all', a.kind)))",
                    params![w.id, kinds],
                )?;
                w.id
            } else {
                tx.execute(
                    "INSERT INTO channels (kind, name, settings, kinds, on_since, last_ok) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![e.kind, e.name, settings, kinds, now, ok],
                )?;
                let id = tx.last_insert_rowid();
                baseline(&tx, id)?;
                id
            };
            if new || was.is_none() {
                let sealed = Zeroizing::new(serde_json::to_vec(&*secret).expect("plain text"));
                if let Err(e) = vault.put(&tx, &secret_name(id), &sealed) {
                    return Ok(Err(plain(e.to_string())));
                }
            }
            tx.commit()?;
            Ok(Ok(()))
        })??;
        if telegram {
            self.telegram_stop();
        }
        self.channels_changed();
        self.evaluate_alerts();
        Ok(())
    }

    /// Send a test to a saved channel.
    pub async fn channel_test(&self, id: i64) -> Result<(), SiteError> {
        let mut w = self
            .db(|c| find(c, id))?
            .ok_or_else(|| plain("That channel is gone."))?;
        let note = Note::test();
        let sent = match self.channel_secret(id) {
            Ok(secret) => {
                self.send_note(&w.kind, &mut w.settings, &secret, &note, &mark_now())
                    .await
            }
            Err(f) => Err(f),
        };
        let answer = match &sent {
            Ok(refused) if refused.is_empty() => Ok(()),
            Ok(refused) => Err(plain(refused_addresses(refused))),
            Err(f) => Err(plain(f.why.clone())),
        };
        let now = self.time();
        self.db(|c| {
            if sent.is_ok() && !w.on && !w.error.is_empty() {
                // It stopped by itself and works again.
                turn(c, id, true, now)?;
            }
            settle(c, now, &w, &[], &sent)
        })?;
        self.channels_changed();
        self.evaluate_alerts();
        answer
    }

    pub fn channel_set_on(&self, id: i64, on: bool) -> Result<(), SiteError> {
        let now = self.time();
        if !self.db(|c| turn(c, id, on, now))? {
            return Err(plain("That channel is gone."));
        }
        self.channels_changed();
        self.evaluate_alerts();
        Ok(())
    }

    /// Delete a channel and its secret.
    pub fn channel_delete(&self, id: i64) -> Result<(), SiteError> {
        self.db(|c| {
            let tx = c.unchecked_transaction()?;
            self.delete_named(&tx, &secret_name(id))?;
            tx.execute("DELETE FROM channels WHERE id = ?1", [id])?;
            tx.commit()
        })?;
        self.channels_changed();
        self.evaluate_alerts();
        Ok(())
    }

    /// Send an email through a saved channel, once: the caller decides what to do when it
    /// didn't go out, and holds `working` while it waits.
    pub(crate) async fn send_email(
        &self,
        id: i64,
        letter: Letter<'_>,
    ) -> Result<Mailed, SiteError> {
        let w = self
            .db(|c| find(c, id))?
            .filter(|w| w.kind == "email")
            .ok_or_else(|| plain("That email channel is gone."))?;
        let mail = Mail {
            to: letter.to,
            copy: letter.copy,
            from: letter.from,
            subject: letter.subject,
            text: letter.text,
            mark: &mark_now(),
            files: letter.files,
        };
        let sent = match self.channel_secret(id) {
            Ok(secret) => self.smtp(&w.settings, &secret, mail).await,
            Err(f) => Err(f),
        };
        Ok(match sent {
            Ok(refused) => Mailed::Sent { refused },
            Err(f) => match f.how {
                How::Unknown => Mailed::Unknown(f.why),
                How::Final | How::NotThis => Mailed::Refused(f.why),
                How::NoAnswer => Mailed::NoAnswer(f.why),
                How::Later | How::Wait(_) => Mailed::NotSent(f.why),
            },
        })
    }

    /// Send what is due, one message for each channel.
    pub(crate) async fn send_waiting(self: &Arc<Self>) {
        let _one = self.sending.lock().await;
        // What was wrong before the start may be over, and offline nobody can say what is down.
        if self.starting.load(Ordering::SeqCst) > 0 || self.is_offline() {
            return;
        }
        let zoned = self.clock.now();
        let now = zoned.timestamp().as_second();
        let due = self.db(|c| {
            let tx = c.unchecked_transaction()?;
            // An hour can be over without anything else happening.
            plan(&tx, now)?;
            tx.commit()?;
            rounds(c, now, zoned.time_zone())
        });
        let Ok(due) = due else { return };
        let mut set = tokio::task::JoinSet::new();
        for round in due {
            let core = self.clone();
            set.spawn(async move {
                let work = core.working().await;
                let send = core.send_round(round);
                tokio::pin!(send);
                if tokio::time::timeout(HOLD, &mut send).await.is_err() {
                    drop(work);
                    send.await;
                }
            });
        }
        while set.join_next().await.is_some() {}
    }

    async fn send_round(&self, mut round: Round) {
        let w = &mut round.channel;
        let mut sent = match self.channel_secret(w.id) {
            Ok(secret) => {
                self.send_note(&w.kind, &mut w.settings, &secret, &round.note, &round.mark)
                    .await
            }
            Err(f) => Err(f),
        };
        let mut cut_off = false;
        if let Err(f) = &mut sent
            && f.how == How::NoAnswer
        {
            cut_off = !crate::monitor::any_answers(&self.http, &self.feeds.online).await;
            f.how = How::Later;
        }
        let was = self.cut_off.swap(cut_off, Ordering::SeqCst);
        if cut_off {
            // No try counted: it waits until this computer is online.
            if !was {
                self.channels_changed();
            }
            return;
        }
        let now = self.time();
        let _ = self.db(|c| settle(c, now, w, &round.steps, &sent));
        self.channels_changed();
        if matches!(&sent, Err(f) if f.how == How::Final) {
            self.evaluate_alerts();
        }
    }

    /// The password, webhook address or bot token of a channel.
    fn channel_secret(&self, id: i64) -> Result<Zeroizing<String>, Failed> {
        match self.open_named::<String>(&secret_name(id)) {
            Ok(Some(s)) => Ok(Zeroizing::new(s)),
            Ok(None) => Err(failed(
                How::Final,
                "What was saved for it can't be read on this computer any more. Edit it and type it again.",
            )),
            Err(e) => Err(failed(How::Later, e.to_string())),
        }
    }

    fn webhooks(&self, kind: &str) -> &[String] {
        match kind {
            "slack" => &self.feeds.slack,
            _ => &self.feeds.discord,
        }
    }

    /// Send a note, and say which addresses were refused.
    async fn send_note(
        &self,
        kind: &str,
        s: &mut Settings,
        secret: &str,
        note: &Note,
        mark: &str,
    ) -> Result<Vec<String>, Failed> {
        let computer = s.sign.then(computer);
        let sign = computer.as_deref();
        match kind {
            "email" => {
                let mail = Mail {
                    to: &s.to,
                    copy: None,
                    from: "WP Sites HQ",
                    subject: &note.subject,
                    text: &note.text(sign, as_is, usize::MAX),
                    mark,
                    files: Vec::new(),
                };
                self.smtp(s, secret, mail).await
            }
            "slack" => {
                let body = serde_json::json!({
                    "text": note.text(sign, for_slack, usize::MAX),
                    "mrkdwn": false, "unfurl_links": false, "unfurl_media": false,
                });
                self.to_webhook(kind, secret, body).await
            }
            "telegram" => {
                let text = note.text(sign, telegram::quiet, telegram::MAX);
                self.to_telegram(s, secret, text).await
            }
            _ => {
                let body = serde_json::json!({
                    "content": note.text(sign, for_discord, DISCORD_MAX),
                    "allowed_mentions": { "parse": [] },
                });
                self.to_webhook(kind, secret, body).await
            }
        }
    }

    async fn to_webhook(
        &self,
        kind: &str,
        secret: &str,
        body: serde_json::Value,
    ) -> Result<Vec<String>, Failed> {
        let who = service(kind);
        // Again, because it is what is asked now, whatever was saved.
        let mut url =
            webhook(kind, secret, self.webhooks(kind)).map_err(|e| failed(How::Final, e))?;
        if kind == "discord" {
            // Without it Discord says yes before it knows.
            url.set_query(Some("wait=true"));
        }
        let answer = post(who, url, &body).await?;
        let status = answer.status().as_u16();
        Err(match (kind, status) {
            (_, 200..=299) => return Ok(Vec::new()),
            ("slack", 410) => failed(
                How::Final,
                "Slack closed the channel this address was for. Make a new one.",
            ),
            ("slack", 403 | 404) | ("discord", 401 | 404) => failed(
                How::Final,
                format!("{who} doesn't know this address. Make a new one."),
            ),
            (_, 429) => {
                let wait = answer.headers().get("retry-after");
                let wait = wait.and_then(|v| v.to_str().ok()?.trim().parse::<f64>().ok());
                let wait = wait.filter(|w| w.is_finite()).unwrap_or(60.0).ceil() as i64;
                failed(
                    How::Wait(wait.clamp(1, LONGEST)),
                    format!("{who} asks to wait: too many messages."),
                )
            }
            _ => failed(
                How::Later,
                format!("{who} didn't take the message (error {status})."),
            ),
        })
    }

    /// Hand one email to the server in `s`. Encrypted before the password, or not at all.
    async fn smtp(
        &self,
        s: &Settings,
        password: &str,
        mail: Mail<'_>,
    ) -> Result<Vec<String>, Failed> {
        let (host, port) = (&*s.host, s.port);
        let bad = |why: String| failed(How::Later, why);
        let from = address(&s.from).map_err(bad)?;
        let to: Vec<Address> = mail
            .to
            .iter()
            .map(|a| address(a))
            .collect::<Result<_, _>>()
            .map_err(bad)?;
        let copy = mail.copy.map(address).transpose().map_err(bad)?;
        if to.is_empty() || to.len() > MAX_TO {
            return Err(bad(format!("An email goes to 1 to {MAX_TO} addresses.")));
        }
        let bytes = mail
            .write(&from, &to, self.clock.now().timestamp())
            .ok_or_else(|| bad("The message couldn't be written.".into()))?;

        // For mail tools on this computer. Everywhere else it is encrypted.
        let open = is_local(host) && port != 465;
        if !open && !matches!(port, 465 | 587) {
            return Err(bad(
                "Use port 465 or 587. The others aren't encrypted for sure.".into(),
            ));
        }
        let secure = || {
            let mut tls = TlsParameters::builder(host.to_string());
            if let Some((_, cert)) = &self.feeds.mail
                && !cert.is_empty()
            {
                tls = tls.add_root_certificate(Certificate::from_der(cert.clone()).ok()?);
            }
            tls.build().ok()
        };
        let no_tls = || bad("This computer couldn't start a secure connection.".into());
        // Not this computer's name or address in the local network.
        let me = ClientId::Ipv4(Ipv4Addr::LOCALHOST);
        let first = if port == 465 {
            Some(secure().ok_or_else(no_tls)?)
        } else {
            None
        };
        let wait = Some(Duration::from_secs(10));
        let connect = async {
            match &self.feeds.mail {
                Some((at, _)) => {
                    AsyncSmtpConnection::connect_tokio1(*at, wait, &me, first, None).await
                }
                None => {
                    AsyncSmtpConnection::connect_tokio1((host, port), wait, &me, first, None).await
                }
            }
        };
        let other = if port == 465 { 587 } else { 465 };
        let not_safe = |e: &Said| {
            let invalid = |e| {
                matches!(
                    crate::net::tls_cause(e),
                    Some(rustls::Error::InvalidCertificate(_))
                )
            };
            e.as_ref().is_some_and(|e| invalid(e)).then(|| {
                bad(format!(
                    "The certificate of {host} isn't right, so WP Sites HQ won't send the password."
                ))
            })
        };
        let mut conn = within(STEP_WAIT, connect).await.map_err(|e| {
            if let Some(f) = not_safe(&e) {
                return f;
            }
            if e.as_ref().is_some_and(|e| e.status().is_some()) {
                return bad(format!("{host} doesn't want to talk to this computer now."));
            }
            let try_other = if is_local(host) {
                String::new()
            } else {
                format!(" Try {other}.")
            };
            failed(
                How::NoAnswer,
                format!("{host} didn't answer on port {port}.{try_other}"),
            )
        })?;
        if port != 465 && !open {
            if !conn.can_starttls() {
                conn.abort().await;
                return Err(bad(
                    "This server doesn't offer encryption, so WP Sites HQ won't send the password."
                        .into(),
                ));
            }
            let tls = secure().ok_or_else(no_tls)?;
            within(STEP_WAIT, conn.starttls(tls, &me))
                .await
                .map_err(|e| {
                    not_safe(&e).unwrap_or_else(|| {
                        bad(format!("{host} couldn't start an encrypted connection."))
                    })
                })?;
        }
        let gone = || bad(format!("{host} ended the connection too soon."));
        if !s.user.is_empty() {
            let ways = [Mechanism::Plain, Mechanism::Login];
            if conn.server_info().get_auth_mechanism(&ways).is_none() {
                conn.abort().await;
                return Err(bad(format!(
                    "{host} doesn't take a user name and password{}.",
                    if is_local(host) {
                        ". Leave them empty"
                    } else {
                        " here"
                    }
                )));
            }
            let who = Credentials::new(s.user.clone(), password.to_string());
            if let Err(e) = within(STEP_WAIT, conn.auth(&ways, &who)).await {
                let microsoft = is_microsoft(host)
                    || e.as_ref()
                        .is_some_and(|e| e.to_string().contains("5.7.139"));
                conn.abort().await;
                return Err(match e {
                    e if is_final(&e) && microsoft => failed(
                        How::Final,
                        "Microsoft refused to sign in with a password. Most organisations no longer allow it for mail; ask whoever runs yours, or use another mail server.",
                    ),
                    e if is_final(&e) => failed(
                        How::Final,
                        "The server refused this user name and password. Gmail and some others need an app password.",
                    ),
                    Some(e) if e.status().is_some() => {
                        bad(format!("{host} can't check the password now."))
                    }
                    _ => gone(),
                });
            }
        }
        if let Err(e) = within(STEP_WAIT, conn.command(MailFrom::new(Some(from), vec![]))).await {
            conn.abort().await;
            return Err(match e {
                e if is_final(&e) => {
                    failed(How::Final, refused_addresses(std::slice::from_ref(&s.from)))
                }
                Some(e) if e.status().is_some() => bad(format!("{host} doesn't take mail now.")),
                _ => gone(),
            });
        }
        let (mut refused, mut final_ones) = (Vec::new(), 0);
        for a in &to {
            match within(STEP_WAIT, conn.command(Rcpt::new(a.clone(), vec![]))).await {
                Ok(_) => {}
                Err(Some(e)) if e.status().is_some() => {
                    final_ones += usize::from(e.is_permanent());
                    refused.push(a.to_string());
                }
                Err(_) => {
                    conn.abort().await;
                    return Err(gone());
                }
            }
        }
        if refused.len() == to.len() {
            conn.abort().await;
            let how = if final_ones == to.len() {
                How::Final
            } else {
                How::Later
            };
            return Err(failed(how, refused_addresses(&refused)));
        }
        // After the others: a copy alone isn't the email.
        if let Some(a) = copy.filter(|a| !to.contains(a)) {
            match within(STEP_WAIT, conn.command(Rcpt::new(a.clone(), vec![]))).await {
                Ok(_) => {}
                Err(Some(e)) if e.status().is_some() => refused.push(a.to_string()),
                Err(_) => {
                    conn.abort().await;
                    return Err(gone());
                }
            }
        }
        let no = || bad(format!("{host} didn't take the message."));
        let refused_it = |e: &lettre::transport::smtp::Error| match e.is_permanent() {
            true => failed(How::NotThis, no().why),
            false => no(),
        };
        match within(STEP_WAIT, conn.command(Data)).await {
            Ok(r) if r.code().severity == Severity::PositiveIntermediate => {}
            Ok(_) => return Err(no()),
            Err(e) => {
                conn.abort().await;
                return Err(match e {
                    Some(e) if e.status().is_some() => refused_it(&e),
                    _ => gone(),
                });
            }
        }
        match within(END_WAIT, conn.message(&bytes)).await {
            Ok(r) if r.code().severity == Severity::PositiveCompletion => {}
            Ok(_) => return Err(no()),
            Err(Some(e)) if e.status().is_some() => return Err(refused_it(&e)),
            Err(_) => {
                return Err(failed(
                    How::Unknown,
                    format!("{host} had the message but never said whether it took it."),
                ));
            }
        }
        // It has the message, whatever it says to this.
        let _ = within(5, conn.command(Quit)).await;
        Ok(refused)
    }
}

/// Ask a service whose address is the secret. Redirects aren't followed, and the error has the
/// address in it: only what kind it is gets out.
async fn post(
    who: &str,
    url: reqwest::Url,
    body: &serde_json::Value,
) -> Result<reqwest::Response, Failed> {
    let client = crate::net::client_builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| {
            failed(
                How::Later,
                "This computer couldn't start a secure connection.",
            )
        })?;
    client.post(url).json(body).send().await.map_err(|e| {
        if crate::net::tls_cause(&e).is_some() {
            failed(
                How::Later,
                format!("The connection to {who} wasn't secure, so nothing was sent."),
            )
        } else if e.is_connect() {
            failed(How::NoAnswer, format!("{who} didn't answer."))
        } else {
            failed(How::Later, format!("{who} didn't answer in time."))
        }
    })
}

/// An email to write.
struct Mail<'a> {
    to: &'a [String],
    copy: Option<&'a str>,
    from: &'a str,
    subject: &'a str,
    text: &'a str,
    /// The same for the same message.
    mark: &'a str,
    files: Vec<File>,
}

impl Mail<'_> {
    fn write(self, from: &Address, to: &[Address], at: jiff::Timestamp) -> Option<Vec<u8>> {
        use sha2::{Digest, Sha256};
        let id: String = Sha256::digest(format!("{from} {}", self.mark).as_bytes())[..16]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let auto = header::HeaderName::new_from_ascii_str("Auto-Submitted");
        let mut m = Message::builder()
            .from(Mailbox::new(Some(tidy(self.from, NAME)), from.clone()))
            .date(at.into())
            // Ours: lettre's own has this computer's name in it.
            .message_id(Some(format!("<{id}@{}>", from.domain())))
            // A name from a site can't add a line to the head.
            .subject(tidy(self.subject, 200))
            .raw_header(header::HeaderValue::new(auto, "auto-generated".into()))
            .envelope(Envelope::new(Some(from.clone()), to.to_vec()).ok()?);
        for a in to {
            m = m.to(Mailbox::new(None, a.clone()));
        }
        let text = SinglePart::plain(self.text.to_string());
        let m = if self.files.is_empty() {
            m.singlepart(text)
        } else {
            let mut parts = MultiPart::mixed().singlepart(text);
            for f in self.files {
                let mime = header::ContentType::parse(&f.mime).ok()?;
                parts = parts.singlepart(Attachment::new(tidy(&f.name, 100)).body(f.bytes, mime));
            }
            m.multipart(parts)
        };
        Some(m.ok()?.formatted())
    }
}

/// For a message that is never sent twice.
fn mark_now() -> String {
    let mut b = [0u8; 16];
    // Without it two tests in the same second look the same to a mail server.
    let _ = getrandom::fill(&mut b);
    format!("{:?} {b:?}", std::time::SystemTime::now())
}

/// A person turned it on or off.
fn turn(c: &Connection, id: i64, on: bool, now: i64) -> rusqlite::Result<bool> {
    if on {
        crate::alerts::evaluate(c, now)?;
    }
    let tx = c.unchecked_transaction()?;
    if on && find(&tx, id)?.is_some_and(|w| w.on) {
        return Ok(true);
    }
    let n = tx.execute(
        "UPDATE channels SET on_since = iif(?2, ?3, NULL), error = '',
             held_until = NULL, rev = rev + 1 WHERE id = ?1",
        params![id, on, now],
    )?;
    if n > 0 && on {
        baseline(&tx, id)?;
    } else if n > 0 {
        give_up_waiting(&tx, id)?;
    }
    tx.commit()?;
    Ok(n > 0)
}

/// Write down what became of a message to the channel `w`, as it was when it was sent.
fn settle(
    c: &Connection,
    now: i64,
    w: &Row,
    steps: &[(i64, i64, bool)],
    sent: &Result<Vec<String>, Failed>,
) -> rusqlite::Result<()> {
    let tx = c.unchecked_transaction()?;
    if sent.is_ok() {
        for (alert, step, _) in steps {
            tx.prepare_cached(
                "UPDATE deliveries SET state = 'sent', next_at = NULL
                 WHERE alert_id = ?1 AND channel_id = ?2 AND stage = ?3",
            )?
            .execute([*alert, w.id, *step])?;
        }
    }
    // Changed by a person since: only what went out counts.
    let same = tx
        .query_row("SELECT rev FROM channels WHERE id = ?1", [w.id], |r| {
            r.get::<_, i64>(0)
        })
        .optional()?;
    let turned = steps.is_empty() && sent.is_ok();
    if same.is_none() || (same != Some(w.rev) && !turned) {
        return tx.commit();
    }
    match sent {
        Ok(refused) => {
            let note = match &refused[..] {
                [] => String::new(),
                some => format!("{} The others got it.", refused_addresses(some)),
            };
            tx.execute(
                "UPDATE channels SET last_ok = ?2, error = iif(on_since IS NULL, error, ?3), held_until = NULL WHERE id = ?1",
                params![w.id, now, note],
            )?;
        }
        Err(f) if f.how == How::Final => {
            tx.execute(
                "UPDATE channels SET on_since = NULL, error = ?2, held_until = NULL
                 WHERE id = ?1 AND (on_since IS NOT NULL OR error <> '')",
                params![w.id, f.why],
            )?;
            give_up_waiting(&tx, w.id)?;
        }
        // A test that failed is told to the person who sent it.
        Err(_) if steps.is_empty() => {}
        Err(f) => {
            let held = match f.how {
                How::Wait(secs) => Some(now + secs),
                _ => None,
            };
            tx.execute(
                "UPDATE channels SET error = ?2, held_until = ?3 WHERE id = ?1",
                params![w.id, f.why, held],
            )?;
            for (alert, step, _) in steps.iter().filter(|s| s.2 && held.is_none()) {
                tx.prepare_cached(
                    "UPDATE deliveries SET tries = tries + 1,
                         state = iif(tries + 1 >= ?4, 'given_up', state),
                         next_at = iif(tries + 1 >= ?4, NULL, ?5 + CASE tries WHEN 0 THEN ?6 WHEN 1 THEN ?7 WHEN 2 THEN ?8 ELSE ?9 END)
                     WHERE alert_id = ?1 AND channel_id = ?2 AND stage = ?3 AND state = 'waiting'",
                )?
                .execute([*alert, w.id, *step, TRIES, now, RETRY[0], RETRY[1], RETRY[2], LATER])?;
            }
        }
    }
    tx.commit()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::Options;
    use crate::security::Feeds;
    use base64::Engine as _;
    use jiff::{SignedDuration, Zoned};
    use serde_json::json;
    use std::collections::VecDeque;
    use std::path::Path;
    use std::sync::Mutex;
    use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
    use tokio::net::TcpListener;
    use tokio_rustls::rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};

    pub(crate) const PASSWORD: &str = "p4ss-Zebra-word";
    const TOKEN: &str = "T000/B000/s3cretTokenx4Tq";
    const HOOK: &str = "1234567/s3cret-Token_x4Tq";
    /// Telegram is looked at once, then the time is over.
    const ONE_LOOK: Duration = Duration::ZERO;
    const BOT: &str = "123456789:s3cret-Telegram_Token-AAAA";

    /// A mail server on this computer.
    #[derive(Default)]
    pub(crate) struct Smtp {
        /// Encrypted from the first byte (465) or not (587, localhost).
        implicit: bool,
        no_starttls: bool,
        /// Answers other than the usual ones, by how the command starts. "" hangs up, "wait" says nothing.
        pub(crate) answers: Vec<(&'static str, &'static str)>,
        /// Every line the server read, with "TLS" where encryption began.
        pub(crate) heard: Vec<String>,
        pub(crate) mails: Vec<String>,
    }

    impl Smtp {
        fn answer(&self, line: &str, usual: &'static str) -> &'static str {
            let found = self.answers.iter().find(|a| line.starts_with(a.0));
            found.map_or(usual, |a| a.1)
        }
    }

    trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
    impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

    async fn talk(
        tcp: tokio::net::TcpStream,
        tls: tokio_rustls::TlsAcceptor,
        s: Arc<Mutex<Smtp>>,
    ) -> Option<()> {
        let mut io: Box<dyn Stream> = Box::new(tcp);
        let mut safe = false;
        if s.lock().unwrap().implicit {
            io = Box::new(tls.accept(io).await.ok()?);
            s.lock().unwrap().heard.push("TLS".into());
            safe = true;
        }
        let mut io = BufReader::new(io);
        let hello = s.lock().unwrap().answer("hello", "220 mail\r\n");
        io.write_all(hello.as_bytes()).await.ok()?;
        loop {
            let mut line = String::new();
            if io.read_line(&mut line).await.ok()? == 0 {
                return None;
            }
            let line = line.trim_end().to_string();
            s.lock().unwrap().heard.push(line.clone());
            let word = line.split([' ', ':']).next().unwrap_or("").to_string();
            let usual = match &*word {
                "EHLO" if !safe && !s.lock().unwrap().no_starttls => {
                    "250-mail\r\n250-STARTTLS\r\n250 AUTH PLAIN LOGIN\r\n"
                }
                "EHLO" => "250-mail\r\n250 AUTH PLAIN LOGIN\r\n",
                "AUTH" => "235 ok\r\n",
                "DATA" => "354 go\r\n",
                "QUIT" => "221 bye\r\n",
                "STARTTLS" => "220 go\r\n",
                _ => "250 ok\r\n",
            };
            let answer = s.lock().unwrap().answer(&line, usual);
            if answer == "wait" {
                std::future::pending::<()>().await;
            }
            io.write_all(answer.as_bytes()).await.ok()?;
            io.flush().await.ok()?;
            if answer.is_empty() {
                return None;
            }
            if word == "STARTTLS" && answer.starts_with("220") {
                io = BufReader::new(Box::new(tls.accept(io.into_inner()).await.ok()?));
                s.lock().unwrap().heard.push("TLS".into());
                safe = true;
            }
            if word == "DATA" && answer.starts_with("354") {
                let mut mail = String::new();
                while !mail.ends_with("\r\n.\r\n") {
                    if io.read_line(&mut mail).await.ok()? == 0 {
                        return None;
                    }
                }
                let end = {
                    let mut s = s.lock().unwrap();
                    s.mails.push(mail);
                    s.answer("end", "250 taken\r\n")
                };
                if end == "wait" {
                    std::future::pending::<()>().await;
                }
                io.write_all(end.as_bytes()).await.ok()?;
                io.flush().await.ok()?;
                if end.is_empty() {
                    return None;
                }
            }
        }
    }

    /// Starts one with a certificate for `name`, and hands back its address and certificate.
    pub(crate) async fn smtp(name: &str) -> (Arc<Mutex<Smtp>>, (SocketAddr, Vec<u8>)) {
        let ck = rcgen::generate_simple_self_signed(vec![name.to_string()]).unwrap();
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(ck.signing_key.serialize_der()));
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let config = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![ck.cert.der().clone()], key)
            .unwrap();
        let tls = tokio_rustls::TlsAcceptor::from(Arc::new(config));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = listener.local_addr().unwrap();
        let state = Arc::new(Mutex::new(Smtp::default()));
        let s = state.clone();
        tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                tokio::spawn(talk(tcp, tls.clone(), s.clone()));
            }
        });
        (state, (at, ck.cert.der().to_vec()))
    }

    /// What a webhook service was asked, and what it answers next: status and extra header.
    #[derive(Default)]
    struct Web {
        got: Vec<(String, serde_json::Value)>,
        next: VecDeque<(u16, &'static str, String)>,
        always: Option<u16>,
        /// Telegram's own: what a method answers next, before the ones above.
        bot: VecDeque<(&'static str, u16, serde_json::Value)>,
    }

    impl Web {
        /// Telegram says why in the body. A no here repeats the token, as a proxy might.
        fn telegram(&mut self, uri: &str) -> (u16, serde_json::Value) {
            let method = uri.rsplit('/').next().unwrap();
            if let Some(i) = self.bot.iter().position(|b| b.0 == method) {
                let (_, status, says) = self.bot.remove(i).unwrap();
                return (status, says);
            }
            let result = match method {
                "getMe" => {
                    json!({ "id": 7, "is_bot": true, "first_name": "Shop\nalerts", "username": "shop_alerts_bot" })
                }
                "getUpdates" => json!([]),
                _ => {
                    json!({ "message_id": 1, "chat": { "id": 4242, "type": "group", "title": "Shop team" } })
                }
            };
            let (status, _, value) =
                (self.next.pop_front()).unwrap_or((self.always.unwrap_or(200), "", String::new()));
            let mut says = json!({ "ok": status == 200, "result": result });
            if status != 200 {
                says = json!({ "ok": false, "error_code": status, "description": format!("No: {uri}") });
            }
            if let Ok(secs) = value.parse::<f64>() {
                says["parameters"] = json!({ "retry_after": secs.ceil() as i64 });
            }
            (status, says)
        }
    }

    async fn web() -> (Arc<Mutex<Web>>, String) {
        let state = Arc::new(Mutex::new(Web::default()));
        let s = state.clone();
        let app = axum::Router::new().fallback(move |uri: axum::http::Uri, body: String| {
            let s = s.clone();
            async move {
                let mut s = s.lock().unwrap();
                if let Ok(v) = serde_json::from_str(&body) {
                    s.got.push((uri.to_string(), v));
                }
                let code = |s| axum::http::StatusCode::from_u16(s).unwrap();
                if uri.path().starts_with("/bot") {
                    let (status, says) = s.telegram(&uri.to_string());
                    return (code(status), [("x-none", String::new())], says.to_string());
                }
                let usual = (s.always.unwrap_or(200), "x-none", String::new());
                let (status, name, value) = s.next.pop_front().unwrap_or(usual);
                (code(status), [(name, value)], "ok".to_string())
            }
        });
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (state, url)
    }

    struct World {
        home: tempfile::TempDir,
        core: Arc<Core>,
        opts: Options,
        clock: Arc<Mutex<Zoned>>,
        mail: Arc<Mutex<Smtp>>,
        web: Arc<Mutex<Web>>,
        url: String,
    }

    impl World {
        async fn new() -> Self {
            Self::with(|_| {}).await
        }

        async fn with(before: impl FnOnce(&Path)) -> Self {
            let (clock, set) =
                crate::rules::Clock::fake("2027-01-15T14:10:00+01:00[Europe/Berlin]");
            let (mail, at) = smtp("smtp.example.com").await;
            let (web, url) = web().await;
            let opts = Options {
                keychain: Ok(keyring_core::mock::Store::new().unwrap()),
                clock,
                feeds: Feeds {
                    online: vec![url.clone()],
                    slack: vec![format!("{url}/services/")],
                    discord: vec![format!("{url}/api/webhooks/")],
                    telegram: format!("{url}/bot"),
                    mail: Some(at),
                    ..Default::default()
                },
                ..Default::default()
            };
            let home = tempfile::tempdir().unwrap();
            before(home.path());
            let core = Core::start(home.path(), opts.clone()).await.unwrap();
            World {
                home,
                core,
                opts,
                clock: set,
                mail,
                web,
                url,
            }
        }

        async fn restart(mut self) -> Self {
            self.core.finish().await;
            let old = Arc::downgrade(&self.core);
            drop(self.core);
            for _ in 0..200 {
                if old.strong_count() == 0 {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            self.core = Core::start(self.home.path(), self.opts.clone())
                .await
                .unwrap();
            self
        }

        fn now(&self) -> i64 {
            self.clock.lock().unwrap().timestamp().as_second()
        }

        fn pass(&self, minutes: i64) {
            let mut c = self.clock.lock().unwrap();
            *c = c.checked_add(SignedDuration::from_mins(minutes)).unwrap();
        }

        fn sites(&self, n: i64) {
            self.core
                .db(|c| {
                    for id in 1..=n {
                        site(c, id, &format!("Site {id}"));
                    }
                    Ok(())
                })
                .unwrap();
        }

        /// The sites stay down for some minutes, checked as often as the app does.
        fn stay_down(&self, sites: &[i64], minutes: i64) {
            for _ in 0..minutes / 5 {
                self.pass(5);
                sites.iter().for_each(|s| self.is_up(*s, false));
            }
        }

        fn is_up(&self, site: i64, up: bool) {
            let t = self.now();
            self.core
                .db(|c| {
                    crate::history::checked(c, site, t, up, "The home page answered 503.", None)
                })
                .unwrap();
            self.core.evaluate_alerts();
        }

        /// An alert of any kind, as `evaluate` writes it.
        fn alert(&self, id: i64, kind: &str, severity: &str, title: &str, body: &str) {
            let t = self.now();
            self.core
                .db(|c| {
                    c.execute(
                        "INSERT INTO alerts (id, key, kind, site_id, severity, title, body, opened_at)
                         VALUES (?1, 'k' || ?1, ?2, 1, ?3, ?4, ?5, ?6)",
                        params![id, kind, severity, title, body, t],
                    )
                })
                .unwrap();
        }

        async fn add(&self, kind: &str) -> i64 {
            self.add_for(kind, &["all"]).await
        }

        async fn add_for(&self, kind: &str, kinds: &[&str]) -> i64 {
            let (e, secret) = (self.edit(kind, kinds), self.secret(kind));
            self.core
                .channel_save(e, Some(secret), false)
                .await
                .unwrap();
            self.core.channels_list().unwrap().last().unwrap().id
        }

        fn edit(&self, kind: &str, kinds: &[&str]) -> Edit {
            Edit {
                id: None,
                kind: kind.into(),
                name: String::new(),
                settings: Settings {
                    host: "smtp.example.com".into(),
                    port: 587,
                    user: "joe@example.com".into(),
                    from: "joe@example.com".into(),
                    to: vec!["ann@example.com".into(), "bob@example.com".into()],
                    chat: "4242".into(),
                    chat_name: "Shop team".into(),
                    ..Default::default()
                },
                kinds: kinds.iter().map(|k| k.to_string()).collect(),
            }
        }

        fn secret(&self, kind: &str) -> String {
            match kind {
                "email" => PASSWORD.into(),
                "slack" => format!("{}/services/{TOKEN}", self.url),
                "telegram" => BOT.into(),
                _ => format!("{}/api/webhooks/{HOOK}", self.url),
            }
        }

        /// The texts Slack, Discord and Telegram got since the last time.
        fn texts(&self) -> Vec<String> {
            let got = std::mem::take(&mut self.web.lock().unwrap().got);
            got.into_iter()
                .filter_map(|(_, v)| {
                    let text = v["text"].as_str().or(v["content"].as_str());
                    text.map(String::from)
                })
                .collect()
        }

        async fn sent(&self) -> Vec<String> {
            self.core.send_waiting().await;
            self.texts()
        }

        fn channel(&self, id: i64) -> Channel {
            let all = self.core.channels_list().unwrap();
            all.into_iter().find(|c| c.id == id).unwrap()
        }

        fn open(&self, kind: &str) -> Vec<String> {
            let all = self.core.alerts(false).unwrap();
            let of = all.into_iter().filter(|a| a.kind == kind);
            of.map(|a| format!("{}. {}", a.title, a.body)).collect()
        }
    }

    fn site(c: &Connection, id: i64, name: &str) {
        c.execute(
            "INSERT INTO sites (id, url, name, mode, api_url) VALUES (?1, 'https://s' || ?1 || '.example.org', ?2, 'basic', 'x')",
            params![id, name],
        )
        .unwrap();
    }

    /// The text of a mail, decoded.
    pub(crate) fn body(mail: &str) -> String {
        let (head, body) = mail.split_once("\r\n\r\n").unwrap();
        let body = body.trim_end_matches("\r\n.\r\n");
        if head.contains("quoted-printable") {
            let flat = body.replace("=\r\n", "");
            let (mut out, b, mut i) = (Vec::new(), flat.as_bytes(), 0);
            while i < b.len() {
                if b[i] == b'=' {
                    out.push(u8::from_str_radix(&flat[i + 1..i + 3], 16).unwrap());
                    i += 3;
                } else {
                    out.push(b[i]);
                    i += 1;
                }
            }
            String::from_utf8(out).unwrap()
        } else if head.contains("base64") {
            let all: String = body.split_whitespace().collect();
            let bytes = base64::engine::general_purpose::STANDARD.decode(all);
            String::from_utf8(bytes.unwrap()).unwrap()
        } else {
            body.into()
        }
        .replace("\r\n", "\n")
    }

    #[tokio::test]
    async fn each_kind_in_each_channel_says_the_same() {
        let w = World::new().await;
        w.sites(1);
        for kind in ["email", "slack", "discord", "telegram"] {
            w.add(kind).await;
        }
        let free = "s1.example.org. Free certificates usually renew by themselves before this. Check it with the host.";
        for (kind, title, text, says) in [
            (
                "down",
                "Site 1 is down",
                "The home page answered 503.",
                "Site 1 is down. The home page answered 503. Since 14:10.",
            ),
            (
                "vulnerability",
                "FORM 1.2.3.4 has a known vulnerability",
                "On Site 1. Fixed in 1.2.3.5.",
                "FORM 1.2.3.4 has a known vulnerability. On Site 1. Fixed in 1.2.3.5.",
            ),
            (
                "certificate",
                "The certificate ends in 10 days",
                free,
                "The certificate for Site 1 ends in 10 days. Free certificates usually renew by themselves before this. Check it with the host.",
            ),
            (
                "certificate",
                "The certificate has ended",
                "Visitors see a security warning.",
                "The certificate for Site 1 has ended. Visitors see a security warning.",
            ),
            (
                "domain",
                "bakery.example ends in 5 days",
                "Renew it where the domain was bought.",
                "The domain bakery.example ends in 5 days. Renew it where the domain was bought.",
            ),
            (
                "sign_in",
                "Site 1 needs you to sign in again",
                "Checks, updates and reports leave it out until then.",
                "Site 1 needs you to sign in again. Checks, updates and reports leave it out until then.",
            ),
            (
                "broke",
                "Site 1 broke in your update window",
                "Shop 1.0 to 2.0: PHP Fatal error: Uncaught Error in /var/www/joe/x.php:12",
                "Site 1 broke in your update window. An update left it not working. Open WP Sites HQ to see which one and why.",
            ),
            (
                "missed",
                "Updates missed their window",
                "3 updates: this computer was off.",
                "Updates missed their window. 3 updates: this computer was off.",
            ),
        ]
        .into_iter()
        {
            let id = w.now() + i64::try_from(says.len()).unwrap();
            w.alert(id, kind, "danger", title, text);
            assert_eq!(w.sent().await.iter().map(|t| t.replace(['\\', '\u{2060}'], "")).collect::<Vec<_>>(), [says; 3], "{kind}");
            let mail = w.mail.lock().unwrap().mails.pop().unwrap();
            assert_eq!(body(&mail), says, "{kind}");
            assert!(w.mail.lock().unwrap().mails.is_empty());
            w.core.db(|c| c.execute("DELETE FROM alerts", [])).unwrap();
        }
    }

    #[tokio::test]
    async fn an_email_has_its_head_and_goes_encrypted_to_everybody() {
        let w = World::new().await;
        w.sites(1);
        for (port, implicit) in [(587, false), (465, true)] {
            w.mail.lock().unwrap().implicit = implicit;
            let mut e = w.edit("email", &["all"]);
            e.settings.port = port;
            e.settings.sign = true;
            w.core
                .channel_save(e, Some(PASSWORD.into()), true)
                .await
                .unwrap();
            let mut s = w.mail.lock().unwrap();
            let heard = std::mem::take(&mut s.heard);
            let tls = heard.iter().position(|l| l == "TLS").unwrap();
            let auth = heard.iter().position(|l| l.starts_with("AUTH")).unwrap();
            assert!(tls < auth, "{heard:?}");
            assert!(heard.contains(&"EHLO [127.0.0.1]".into()), "{heard:?}");
            assert!(heard.contains(&"RCPT TO:<ann@example.com>".into()));
            assert!(heard.contains(&"RCPT TO:<bob@example.com>".into()));
            let mail = s.mails.pop().unwrap();
            assert!(
                mail.contains("Subject: A test from WP Sites HQ\r\n"),
                "{mail}"
            );
            assert!(mail.contains("Auto-Submitted: auto-generated\r\n"));
            assert!(
                mail.contains("\r\nDate: Fri, 15 Jan 2027 13:10:00 +0000\r\n"),
                "{mail}"
            );
            assert!(mail.contains("Content-Type: text/plain; charset=utf-8"));
            assert!(mail.contains("MIME-Version: 1.0"));
            let id = mail
                .lines()
                .find(|l| l.starts_with("Message-ID: <"))
                .unwrap();
            assert!(id.ends_with("@example.com>"), "{id}");
            let text = body(&mail);
            assert_eq!(
                text,
                format!("{TEST}\n\nSent by WP Sites HQ on {}", computer())
            );
        }
        let c = w.channel(1);
        assert_eq!((c.last_ok, c.on), (Some(w.now()), true));
    }

    #[tokio::test]
    async fn ten_sites_at_once_are_one_message_and_each_step_goes_once_over_restarts() {
        let w = World::new().await;
        w.sites(12);
        w.add("slack").await;
        assert!(w.sent().await.is_empty());
        for id in 1..=10 {
            w.is_up(id, false);
        }
        let got = w.sent().await;
        assert_eq!(got.len(), 1);
        assert!(
            got[0].starts_with("10 problems on 10 sites:\n• Site 1 is down. "),
            "{got:?}"
        );
        assert_eq!(got[0].lines().count(), 11);
        let w = w.restart().await;
        w.core.evaluate_alerts();
        w.stay_down(&[1, 2], 30);
        assert!(w.sent().await.is_empty(), "told before the restart");
        w.is_up(1, true);
        w.is_up(2, true);
        w.is_up(11, false);
        let got = w.sent().await;
        assert_eq!(got.len(), 1);
        assert_eq!(
            got[0],
            "1 problem on 1 site, 2 are back up:\n• Site 11 is down. The home page answered 503. Since 14:40.\n• Site 1 is back up. It was down for 30 minutes.\n• Site 2 is back up. It was down for 30 minutes."
        );
        assert!(w.restart().await.sent().await.is_empty());
    }

    #[tokio::test]
    async fn a_message_cut_off_by_the_end_of_the_app_goes_again() {
        let w = World::new().await;
        w.sites(1);
        w.add("slack").await;
        w.is_up(1, false);
        // Written down, and the app is gone before it is sent.
        let w = w.restart().await;
        assert_eq!(w.sent().await.len(), 1);
        assert!(w.sent().await.is_empty());
    }

    /// The whole way with nothing helped along: the app checks, finds it down and sends it.
    #[tokio::test]
    async fn a_running_app_sends_what_it_finds() {
        let w = World::new().await;
        w.add("slack").await;
        w.core
            .db(|c| {
                c.execute(
                    "INSERT INTO sites (id, url, name, mode, api_url) VALUES (1, 'http://127.0.0.1:9', 'Bakery', 'basic', '')",
                    [],
                )
            })
            .unwrap();
        w.core.start_background();
        let mut got = Vec::new();
        for _ in 0..300 {
            got.extend(w.texts());
            if !got.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(got[0].starts_with("Bakery is down. "), "{got:?}");
    }

    #[tokio::test]
    async fn failures_are_tried_again_later_and_later_for_a_day() {
        let w = World::new().await;
        w.sites(2);
        let id = w.add("slack").await;
        w.web.lock().unwrap().always = Some(500);
        w.is_up(1, false);
        let started = w.now();
        let mut at = Vec::new();
        for _ in 0..(30 * 60) {
            if !w.sent().await.is_empty() {
                at.push((w.now() - started) / 60);
            }
            w.pass(1);
            if at.len() == 1 {
                let c = w.channel(id);
                assert_eq!(c.error, "Slack didn't take the message (error 500).");
                assert!(c.on && c.next_at.is_some());
            }
        }
        let mut want = vec![0, 1, 6, 36];
        want.extend((1..=11).map(|n| 36 + n * 120));
        assert_eq!(at, want);
        let c = w.channel(id);
        assert!(c.on && c.next_at.is_none(), "given up, and still on");
        // The next one goes out, and all is well again.
        w.web.lock().unwrap().always = None;
        w.is_up(2, false);
        assert_eq!(w.sent().await.len(), 1);
        assert_eq!(w.channel(id).error, "");
    }

    #[tokio::test]
    async fn a_clock_set_back_doesnt_hold_a_message() {
        let w = World::new().await;
        w.sites(1);
        w.add("slack").await;
        w.is_up(1, false);
        for answer in [(500, "x-none", ""), (429, "retry-after", "3000")] {
            let (status, name, value) = answer;
            w.web
                .lock()
                .unwrap()
                .next
                .push_back((status, name, value.into()));
            assert_eq!(w.sent().await.len(), 1);
            assert!(w.sent().await.is_empty());
            w.pass(-60 * 24 * 30);
        }
        assert_eq!(w.sent().await.len(), 1);
        assert!(w.sent().await.is_empty());
    }

    #[tokio::test]
    async fn too_many_messages_wait_as_long_as_the_service_says() {
        let w = World::new().await;
        w.sites(3);
        for kind in ["slack", "discord", "telegram"] {
            let id = w.add(kind).await;
            w.web
                .lock()
                .unwrap()
                .next
                .push_back((429, "retry-after", "599.5".into()));
            let site = id;
            w.is_up(site, false);
            assert_eq!(w.sent().await.len(), 1);
            let c = w.channel(id);
            assert_eq!(c.next_at, Some(w.now() + 600));
            assert_eq!(
                c.error,
                format!("{} asks to wait: too many messages.", service(kind))
            );
            w.pass(9);
            assert!(w.sent().await.is_empty());
            w.pass(1);
            assert_eq!(w.sent().await.len(), 1);
            let tries: i64 = w
                .core
                .db(|c| c.query_row("SELECT sum(tries) FROM deliveries", [], |r| r.get(0)))
                .unwrap();
            assert_eq!(tries, 0);
            w.core.channel_delete(id).unwrap();
        }
    }

    #[tokio::test]
    async fn refused_for_good_stops_the_channel_and_says_so() {
        let w = World::new().await;
        w.sites(20);
        let mut site = 0;
        for (kind, status, why) in [
            (
                "slack",
                403,
                "Slack doesn't know this address. Make a new one.",
            ),
            (
                "slack",
                404,
                "Slack doesn't know this address. Make a new one.",
            ),
            (
                "slack",
                410,
                "Slack closed the channel this address was for. Make a new one.",
            ),
            (
                "discord",
                401,
                "Discord doesn't know this address. Make a new one.",
            ),
            (
                "discord",
                404,
                "Discord doesn't know this address. Make a new one.",
            ),
            (
                "telegram",
                401,
                "Telegram doesn't know this bot token. Copy the one @BotFather shows for the bot now.",
            ),
            (
                "telegram",
                404,
                "Telegram doesn't know this bot token. Copy the one @BotFather shows for the bot now.",
            ),
            (
                "telegram",
                403,
                "The bot can't write in this chat: it was blocked, removed or never started there. Start or add it again.",
            ),
        ] {
            let id = w.add(kind).await;
            w.web.lock().unwrap().always = Some(status);
            site += 1;
            w.is_up(site, false);
            assert_eq!(w.sent().await.len(), 1);
            let c = w.channel(id);
            assert_eq!((c.on, &*c.error), (false, why));
            assert_eq!(
                w.open("channel"),
                [format!("Alerts to {} have stopped. {why}", service(kind))]
            );
            // No loop: the only channel is the broken one.
            for _ in 0..5 {
                w.pass(180);
                w.core.evaluate_alerts();
                assert!(w.sent().await.is_empty());
            }
            w.core.channel_delete(id).unwrap();
            assert!(w.open("channel").is_empty());
        }
        for (answers, why) in [
            (
                ("AUTH", "535 5.7.8 wrong p4ss-Zebra-word\r\n"),
                "The server refused this user name and password. Gmail and some others need an app password.",
            ),
            (
                (
                    "AUTH",
                    "535 5.7.139 SmtpClientAuthentication is disabled\r\n",
                ),
                "Microsoft refused to sign in with a password. Most organisations no longer allow it for mail; ask whoever runs yours, or use another mail server.",
            ),
            (
                ("MAIL", "553 not yours\r\n"),
                "The mail server refused the address joe@example.com.",
            ),
            (
                ("RCPT", "550 who\r\n"),
                "The mail server refused the addresses ann@example.com, bob@example.com.",
            ),
        ] {
            let id = w.add("email").await;
            w.mail.lock().unwrap().answers = vec![answers];
            site += 1;
            w.is_up(site, false);
            w.core.send_waiting().await;
            let c = w.channel(id);
            assert_eq!((c.on, &*c.error), (false, why));
            w.core.channel_delete(id).unwrap();
        }
    }

    #[tokio::test]
    async fn a_stopped_channel_is_told_on_the_others_and_starts_again_when_mended() {
        let w = World::new().await;
        w.sites(2);
        let slack = w.add("slack").await;
        w.web
            .lock()
            .unwrap()
            .next
            .push_back((404, "x-none", String::new()));
        // It doesn't ask for anything but certificates, and still hears this.
        let discord = w.add_for("discord", &["certificate"]).await;
        w.is_up(1, false);
        assert_eq!(w.sent().await.len(), 1);
        assert_eq!(
            w.sent().await,
            ["Alerts to Slack have stopped. Slack doesn't know this address. Make a new one."]
        );
        let mut e = w.edit("slack", &["all"]);
        e.id = Some(slack);
        w.core
            .channel_save(e, Some(w.secret("slack")), true)
            .await
            .unwrap();
        assert_eq!(w.texts(), [TEST]);
        let c = w.channel(slack);
        assert_eq!((c.on, &*c.error), (true, ""));
        assert!(w.open("channel").is_empty());
        assert!(w.sent().await.is_empty(), "nothing old");
        // Turned off by a person: no alert.
        w.core.channel_set_on(discord, false).unwrap();
        assert!(w.open("channel").is_empty());
        w.is_up(2, false);
        assert_eq!(w.sent().await.len(), 1);
    }

    #[tokio::test]
    async fn back_up_before_the_message_got_out_is_one_message() {
        let w = World::new().await;
        w.sites(1);
        w.add("slack").await;
        w.web.lock().unwrap().always = Some(500);
        w.is_up(1, false);
        assert_eq!(w.sent().await.len(), 1);
        w.stay_down(&[1], 25);
        w.is_up(1, true);
        w.web.lock().unwrap().always = None;
        assert_eq!(
            w.sent().await,
            ["Site 1 was down for 25 minutes and is back."]
        );
        assert!(w.sent().await.is_empty());
    }

    #[tokio::test]
    async fn a_site_that_comes_and_goes_is_told_down_twice_and_back_once_it_stays() {
        let w = World::new().await;
        w.sites(1);
        let id = w.add("slack").await;
        w.is_up(1, false);
        assert_eq!(w.sent().await.len(), 1);
        w.pass(5);
        w.is_up(1, true);
        assert_eq!(
            w.sent().await,
            ["Site 1 is back up. It was down for 5 minutes."]
        );
        for n in 0..4 {
            w.pass(5);
            w.is_up(1, false);
            assert_eq!(w.sent().await.len(), usize::from(n == 0), "{n}");
            w.pass(5);
            w.is_up(1, true);
            assert!(w.sent().await.is_empty());
        }
        // Turned on while it is on changes nothing.
        w.core.channel_set_on(id, true).unwrap();
        w.pass(61);
        assert_eq!(
            w.sent().await,
            ["Site 1 is back up. It went down 5 times, for 25 minutes in all."]
        );
        assert!(w.sent().await.is_empty());
    }

    #[tokio::test]
    async fn nothing_is_lost_when_a_site_comes_and_goes_while_no_message_gets_out() {
        let w = World::new().await;
        w.sites(1);
        w.add("slack").await;
        w.web.lock().unwrap().always = Some(500);
        for _ in 0..2 {
            w.is_up(1, false);
            w.sent().await;
            w.pass(5);
            w.is_up(1, true);
            w.sent().await;
            w.pass(5);
        }
        w.web.lock().unwrap().always = None;
        assert!(
            w.sent().await.is_empty(),
            "not said while it may go down again"
        );
        w.pass(61);
        assert_eq!(
            w.sent().await,
            ["Site 1 went down 2 times, for 10 minutes in all, and is back."]
        );
    }

    #[tokio::test]
    async fn offline_waits_and_counts_no_try() {
        let mut w = World::new().await;
        let dead = "http://127.0.0.1:9/services/".to_string();
        w.opts.feeds.slack = vec![dead.clone()];
        w.opts.feeds.online = vec!["http://127.0.0.1:9".into()];
        w = w.restart().await;
        w.sites(1);
        let e = w.edit("slack", &["all"]);
        let secret = format!("{dead}{TOKEN}");
        w.core.channel_save(e, Some(secret), false).await.unwrap();
        w.is_up(1, false);
        for _ in 0..20 {
            w.core.send_waiting().await;
            w.pass(120);
        }
        let c = w.channel(1);
        assert_eq!((c.on, c.offline, &*c.error), (true, true, ""));
        let step = || {
            w.core
                .db(|c| {
                    c.query_row("SELECT state, tries FROM deliveries", [], |r| {
                        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
                    })
                })
                .unwrap()
        };
        assert_eq!(step(), ("waiting".into(), 0));
        // Online, and only the service is away: that counts.
        w.opts.feeds.online = vec![w.url.clone()];
        let w = w.restart().await;
        w.core.send_waiting().await;
        let c = w.channel(1);
        assert_eq!((c.offline, &*c.error), (false, "Slack didn't answer."));
        assert!(c.next_at.is_some());
    }

    #[tokio::test]
    async fn no_password_without_encryption_or_with_a_wrong_certificate() {
        let w = World::new().await;
        let try_it = async |e: Edit| {
            let err = w.core.channel_save(e, Some(PASSWORD.into()), true).await;
            assert!(w.core.channels_list().unwrap().is_empty(), "saved");
            let heard = std::mem::take(&mut w.mail.lock().unwrap().heard);
            assert!(!heard.iter().any(|l| l.starts_with("AUTH")), "{heard:?}");
            err.unwrap_err().to_string()
        };
        w.mail.lock().unwrap().no_starttls = true;
        assert_eq!(
            try_it(w.edit("email", &["all"])).await,
            "This server doesn't offer encryption, so WP Sites HQ won't send the password."
        );
        w.mail.lock().unwrap().no_starttls = false;
        // The certificate is trusted, but is for smtp.example.com.
        for port in [587, 465] {
            w.mail.lock().unwrap().implicit = port == 465;
            let mut e = w.edit("email", &["all"]);
            e.settings.host = "mail.example.org".into();
            e.settings.port = port;
            assert_eq!(
                try_it(e).await,
                "The certificate of mail.example.org isn't right, so WP Sites HQ won't send the password."
            );
        }
        w.mail.lock().unwrap().implicit = false;
        for port in [25, 2525, 0, 1025] {
            let mut e = w.edit("email", &["all"]);
            e.settings.port = port;
            assert!(try_it(e).await.starts_with("Use port 465 or 587."));
        }
        // STARTTLS promised and then refused.
        w.mail.lock().unwrap().answers = vec![("STARTTLS", "454 not now\r\n")];
        assert_eq!(
            try_it(w.edit("email", &["all"])).await,
            "smtp.example.com couldn't start an encrypted connection."
        );
    }

    #[tokio::test]
    async fn a_certificate_nobody_vouches_for_is_refused() {
        let mut w = World::new().await;
        w.opts.feeds.mail.as_mut().unwrap().1.clear();
        let w = w.restart().await;
        let e = w.edit("email", &["all"]);
        let err = w.core.channel_save(e, Some(PASSWORD.into()), true).await;
        assert!(
            err.unwrap_err()
                .to_string()
                .starts_with("The certificate of smtp.example.com")
        );
        let heard = w.mail.lock().unwrap().heard.clone();
        assert!(!heard.iter().any(|l| l.starts_with("AUTH")), "{heard:?}");
    }

    #[tokio::test]
    async fn a_mail_tool_on_this_computer_may_be_plain() {
        let w = World::new().await;
        w.mail.lock().unwrap().no_starttls = true;
        let mut e = w.edit("email", &["all"]);
        e.settings.host = "localhost".into();
        e.settings.port = 1025;
        e.settings.user = String::new();
        w.core.channel_save(e, None, true).await.unwrap();
        assert_eq!(w.mail.lock().unwrap().mails.len(), 1);
        let heard = w.mail.lock().unwrap().heard.clone();
        assert!(!heard.iter().any(|l| l.starts_with("AUTH") || l == "TLS"));
    }

    #[tokio::test]
    async fn a_mail_server_in_trouble_is_tried_again_and_says_what_it_was() {
        let w = World::new().await;
        w.sites(1);
        let id = w.add("email").await;
        w.is_up(1, false);
        for (answer, why) in [
            (
                ("hello", "421 busy\r\n"),
                "smtp.example.com doesn't want to talk to this computer now.",
            ),
            (
                ("AUTH", "454 later\r\n"),
                "smtp.example.com can't check the password now.",
            ),
            (
                ("AUTH", ""),
                "smtp.example.com ended the connection too soon.",
            ),
            (
                ("MAIL", "451 later\r\n"),
                "smtp.example.com doesn't take mail now.",
            ),
            (
                ("RCPT", "450 later\r\n"),
                "The mail server refused the addresses ann@example.com, bob@example.com.",
            ),
            (
                ("DATA", "554 spam\r\n"),
                "smtp.example.com didn't take the message.",
            ),
            (
                ("end", "554 spam\r\n"),
                "smtp.example.com didn't take the message.",
            ),
            (
                ("end", ""),
                "smtp.example.com had the message but never said whether it took it.",
            ),
        ] {
            w.mail.lock().unwrap().answers = vec![answer];
            w.core.send_waiting().await;
            let c = w.channel(id);
            assert_eq!((c.on, &*c.error), (true, why));
            w.pass(121);
        }
        w.mail.lock().unwrap().answers = vec![("RCPT TO:<bob", "550 who\r\n")];
        let ids = |s: &Smtp| -> HashSet<String> {
            let all = s.mails.iter().flat_map(|m| m.lines());
            all.filter(|l| l.starts_with("Message-ID"))
                .map(String::from)
                .collect()
        };
        assert_eq!(
            ids(&w.mail.lock().unwrap()).len(),
            1,
            "{:?}",
            ids(&w.mail.lock().unwrap())
        );
        w.core.send_waiting().await;
        // It may have come twice by now: a mail server sees that it is the same.
        assert_eq!(ids(&w.mail.lock().unwrap()).len(), 1);
        let c = w.channel(id);
        assert_eq!(
            (c.on, &*c.error, c.next_at),
            (
                true,
                "The mail server refused the address bob@example.com. The others got it.",
                None
            )
        );
        assert_eq!(c.last_ok, Some(w.now()));
    }

    #[tokio::test]
    async fn names_from_outside_stay_names() {
        let w = World::new().await;
        for kind in ["email", "slack", "discord", "telegram"] {
            w.add(kind).await;
        }
        let long = "y".repeat(10_000);
        let names = [
            "Joe's\r\nBcc: eve@example.org\r\n\r\nHello",
            "<!channel> & <https://evil.example/?t=1|click>",
            "@everyone **now** [x](https://evil.example)",
            "\u{202e}live\u{200b}\u{2066}\u{061c} me",
            &long,
            "",
            "\u{200b}\n",
            "Staging 10.0.0.12",
            "192.168.1.5:8080",
            "/stop@shop_bot #sale $USD evil.example/x",
        ];
        w.core
            .db(|c| {
                for (i, n) in names.iter().enumerate() {
                    site(c, i as i64 + 1, n);
                }
                Ok(())
            })
            .unwrap();
        for id in 1..=names.len() as i64 {
            w.is_up(id, false);
            w.core.send_waiting().await;
        }
        let got = std::mem::take(&mut w.web.lock().unwrap().got);
        let (telegram, got): (Vec<_>, Vec<_>) =
            got.into_iter().partition(|g| g.0.starts_with("/bot"));
        let of = |field: &str| -> Vec<String> {
            let all = got.iter().filter_map(|g| g.1[field].as_str());
            all.map(|t| t.replace(" is down. The home page answered 503. Since 14:10.", ""))
                .collect()
        };
        let short = format!("{}…", "y".repeat(59));
        assert_eq!(
            of("text"),
            [
                "Joe's Bcc: eve@example.org Hello",
                "&lt;!channel&gt; &amp;",
                "@everyone **now**",
                "live me",
                &short,
                "s6.example.org",
                "s7.example.org",
                "Staging",
                "A site without a name",
                "/stop@shop_bot #sale $USD evil.example/x",
            ]
        );
        assert_eq!(of("content")[1], "\\<!channel\\> &");
        assert_eq!(of("content")[2], "@everyone \\*\\*now\\*\\*");
        for (url, v) in &got {
            if url.starts_with("/api") {
                assert!(url.ends_with("?wait=true"), "{url}");
                assert_eq!(v["allowed_mentions"], serde_json::json!({ "parse": [] }));
            } else {
                assert_eq!(v["mrkdwn"], false);
            }
        }
        assert_eq!(telegram.len(), names.len());
        for (_, v) in &telegram {
            assert!(v.get("parse_mode").is_none() && v.get("entities").is_none());
            assert_eq!(v["link_preview_options"], json!({ "is_disabled": true }));
            // What Telegram would make a name, command, tag or link of has nothing right behind it.
            let text = v["text"].as_str().unwrap();
            let mut signs = text.char_indices().filter(|(_, c)| "@/.#$".contains(*c));
            assert!(
                signs.all(|(i, _)| {
                    let next = text[i + 1..].chars().next();
                    next.is_none_or(|n| n == '\u{2060}' || n.is_whitespace())
                }),
                "{text}"
            );
            assert!(!text.contains(['\u{202e}', '\u{2066}', '\r']), "{text}");
        }
        let mails = std::mem::take(&mut w.mail.lock().unwrap().mails);
        assert_eq!(mails.len(), names.len());
        for m in &mails {
            let head = m.split_once("\r\n\r\n").unwrap().0;
            assert!(!head.lines().any(|l| l.starts_with("Bcc")), "{head}");
            assert!(head.lines().count() < 14, "{head}");
        }
        assert!(
            mails[0].contains("Subject: Joe's Bcc: eve@example.org Hello is down\r\n"),
            "{}",
            mails[0]
        );
    }

    #[test]
    fn a_long_message_ends_with_how_many_more_and_fits_discord() {
        let tz = TimeZone::UTC;
        let told = |n: usize, name: &str| -> Vec<Told> {
            (0..n)
                .map(|i| Told {
                    kind: "down".into(),
                    site: Some(i as i64),
                    name: name.into(),
                    url: "https://x.example".into(),
                    title: String::new(),
                    body: "_".repeat(200),
                    since: 0,
                    over: false,
                    said: false,
                })
                .collect()
        };
        let text = note(&told(25, "Bakery"), 0, &tz).text(None, as_is, usize::MAX);
        assert_eq!(text.lines().count(), 22);
        assert!(text.starts_with("25 problems on 25 sites:\n"));
        assert!(text.ends_with("\nand 5 more"));
        for n in [1, 2, 19, 300] {
            let name = "*🍞".repeat(100);
            let text =
                note(&told(n, &name), 0, &tz).text(Some("my*computer"), for_discord, DISCORD_MAX);
            assert!(text.encode_utf16().count() <= DISCORD_MAX);
            assert!(text.contains(" is down\\. ") || text.contains(" is down. "));
            assert!(text.ends_with("\n\nSent by WP Sites HQ on my\\*computer"));
            assert_eq!(text.contains(" more"), n > 2, "{n}");
            let name = "@.🍞".repeat(100);
            let text =
                note(&told(n, &name), 0, &tz).text(Some("pc"), telegram::quiet, telegram::MAX);
            assert!(text.encode_utf16().count() <= telegram::MAX);
            assert!(text.ends_with("\n\nSent by WP Sites HQ on pc"));
        }
    }

    #[test]
    fn only_the_services_own_addresses_are_taken() {
        let f = |kind: &str, s: &str| {
            let own = match kind {
                "slack" => vec![SLACK.to_string()],
                _ => DISCORD.map(String::from).to_vec(),
            };
            webhook(kind, s, &own).map(|u| u.to_string())
        };
        let ok = "https://hooks.slack.com/services/T000/B000/xyzXYZ123";
        assert_eq!(f("slack", &format!("  {ok}\n")).unwrap(), ok);
        for ok in [
            "https://discord.com/api/webhooks/123/a-b_C",
            "https://discordapp.com/api/webhooks/123/a-b_C",
        ] {
            assert_eq!(f("discord", ok).unwrap(), ok);
        }
        for bad in [
            "",
            "hooks.slack.com/services/T/B/x",
            "http://hooks.slack.com/services/T/B/x",
            "https://hooks.slack.com.evil.example/services/T/B/x",
            "https://hooks.slack.com@127.0.0.1/services/T/B/x",
            "https://joe:pw@hooks.slack.com/services/T/B/x",
            "https://hooks.slack.com:8443/services/T/B/x",
            "https://hooks.slack.com/services/../api/T/B",
            "https://hooks.slack.com/services/T/B/x?to=http://127.0.0.1",
            "https://hooks.slack.com/services/T/B/x#a",
            "https://hooks.slack.com/services/T/B/x/y",
            "https://hooks.slack.com/services/T//x",
            "https://hooks.slack.com/services/T/B/%2e%2e",
            "https://hooks.slack.com/workflows/T/B/x",
            "https://127.0.0.1/services/T/B/x",
            "http://localhost:3000/services/T/B/x",
            "https://discord.com/api/webhooks/123/abc",
            "file:///etc/passwd",
        ] {
            let e = f("slack", bad).unwrap_err();
            assert_eq!(
                e,
                "This isn't a Slack webhook address. One starts with https://hooks.slack.com/services/",
                "{bad}"
            );
        }
        for bad in [
            "https://discord.com/api/webhooks/abc/def",
            "https://discord.com/api/webhooks/123",
            "https://discord.com/api/webhooks/123/abc/slack",
            "https://discord.com/api/webhooks/123/abc?thread_id=1",
            "https://evil.example/api/webhooks/123/abc",
            "https://discord.com.evil.example/api/webhooks/123/abc",
            ok,
        ] {
            assert!(
                f("discord", bad)
                    .unwrap_err()
                    .starts_with("This isn't a Discord"),
                "{bad}"
            );
        }
    }

    #[tokio::test]
    async fn a_redirect_is_not_followed() {
        let w = World::new().await;
        let to = format!("{}/services/elsewhere", w.url);
        w.web.lock().unwrap().next.push_back((307, "location", to));
        let e = w.edit("slack", &["all"]);
        let err = w.core.channel_save(e, Some(w.secret("slack")), true).await;
        assert_eq!(
            err.unwrap_err().to_string(),
            "Slack didn't take the message (error 307)."
        );
        assert_eq!(w.texts().len(), 1);
    }

    #[tokio::test]
    async fn a_new_channel_gets_nothing_old_also_after_an_upgrade() {
        // 0.7.0 (11) and 0.7.1 (15) as they left their database, with sites down.
        for version in [11, 15] {
            let w = World::with(|home| {
                crate::store::old_version(&crate::paths::database(home), version, |c| {
                    for id in 1..=3 {
                        site(c, id, &format!("Site {id}"));
                    }
                    if version >= 15 {
                        c.execute_batch(
                            "INSERT INTO alerts (key, kind, site_id, severity, title, opened_at)
                             VALUES ('down:1', 'down', 1, 'danger', 'Site 1 is down', 1),
                                    ('sign_in:2', 'sign_in', 2, 'warning', 'Site 2 needs you', 1);
                             UPDATE sites SET sign_in_again = 1 WHERE id = 2;",
                        )
                        .unwrap();
                    }
                });
            })
            .await;
            assert!(w.core.channels_list().unwrap().is_empty());
            w.is_up(1, false);
            let id = w.add("slack").await;
            assert!(w.sent().await.is_empty());
            w.is_up(1, true);
            assert!(w.sent().await.is_empty(), "never told that it was down");
            // Off and on again: what came meanwhile is old too.
            w.core.channel_set_on(id, false).unwrap();
            w.is_up(2, false);
            w.core.channel_set_on(id, true).unwrap();
            assert!(w.sent().await.is_empty());
            w.is_up(3, false);
            assert_eq!(w.sent().await.len(), 1);
        }
    }

    #[tokio::test]
    async fn hidden_low_and_unwanted_alerts_stay_here() {
        let w = World::new().await;
        w.sites(1);
        let id = w.add_for("slack", &["down", "vulnerability"]).await;
        w.alert(
            1,
            "vulnerability",
            "info",
            "A 1 has a known vulnerability",
            "",
        );
        w.alert(2, "sign_in", "warning", "Site 1 needs you", "");
        w.alert(
            3,
            "vulnerability",
            "danger",
            "B 1 has a known vulnerability",
            "On Site 1.",
        );
        w.alert(
            4,
            "vulnerability",
            "danger",
            "C 1 has a known vulnerability",
            "On Site 1.",
        );
        w.core.hide_alert(4, true).unwrap();
        assert_eq!(
            w.sent().await,
            ["B 1 has a known vulnerability. On Site 1."]
        );
        // Hidden while it waits.
        w.web
            .lock()
            .unwrap()
            .next
            .push_back((500, "x-none", String::new()));
        w.alert(
            5,
            "vulnerability",
            "danger",
            "D 1 has a known vulnerability",
            "On Site 1.",
        );
        assert_eq!(w.sent().await.len(), 1);
        w.core.hide_alert(5, true).unwrap();
        w.pass(10);
        assert!(w.sent().await.is_empty());
        // A closer end is a new step, and an unticked kind that waits is dropped.
        w.alert(
            6,
            "vulnerability",
            "danger",
            "E 1 has a known vulnerability",
            "On Site 1.",
        );
        w.web
            .lock()
            .unwrap()
            .next
            .push_back((500, "x-none", String::new()));
        assert_eq!(w.sent().await.len(), 1);
        w.core
            .db(|c| {
                c.execute("UPDATE alerts SET resolved_at = 1 WHERE id < 6", [])?;
                c.execute("INSERT INTO deliveries (alert_id, channel_id, stage, state) SELECT 1, ?1, 9, 'sent'", [id])
            })
            .unwrap();
        let mut e = w.edit("slack", &["down"]);
        e.id = Some(id);
        w.core.channel_save(e, None, false).await.unwrap();
        assert!(w.sent().await.is_empty());
        assert_eq!(w.channel(id).kinds, ["down"]);
    }

    #[tokio::test]
    async fn a_certificate_closer_to_its_end_is_told_again() {
        let w = World::new().await;
        w.sites(1);
        w.add("slack").await;
        w.alert(
            1,
            "certificate",
            "warning",
            "The certificate ends in 10 days",
            "x",
        );
        assert_eq!(w.sent().await.len(), 1);
        w.core
            .db(|c| {
                c.execute(
                    "UPDATE alerts SET stage = 1, title = 'The certificate ends in 3 days'",
                    [],
                )
            })
            .unwrap();
        assert_eq!(
            w.sent().await,
            ["The certificate for Site 1 ends in 3 days. x"]
        );
        assert!(w.sent().await.is_empty());
    }

    #[tokio::test]
    async fn a_secret_never_leaves_the_vault() {
        let w = World::new().await;
        w.sites(3);
        let mut words = Vec::new();
        for kind in ["email", "slack", "discord", "telegram"] {
            // Saved, and refused with an answer that repeats it.
            w.web.lock().unwrap().always = Some(404);
            w.mail.lock().unwrap().answers = vec![("AUTH", "535 no p4ss-Zebra-word\r\n")];
            let e = w.edit(kind, &["all"]);
            let err = w.core.channel_save(e, Some(w.secret(kind)), true).await;
            words.push(err.unwrap_err().to_string());
            words.push(format!(
                "{:?}",
                w.core
                    .channel_save(
                        w.edit(kind, &["all"]),
                        Some(format!("{} bad", w.secret(kind))),
                        kind != "email"
                    )
                    .await
            ));
            let id = w.add(kind).await;
            words.push(format!("{:?}", w.core.channel_test(id).await));
        }
        // The Telegram dialog: refused, checked, waiting, nobody there.
        for always in [Some(401), None] {
            w.web.lock().unwrap().always = always;
            words.push(format!(
                "{:?}",
                w.core.telegram_start(Some(BOT.into()), None).await
            ));
            words.push(format!("{:?}", w.core.telegram_wait_for(ONE_LOOK).await));
        }
        w.web.lock().unwrap().always = Some(404);
        words.push(format!("{:?}", w.core.telegram_wait_for(ONE_LOOK).await));
        words.push(format!(
            "{:?}",
            w.core
                .telegram_start(Some(format!("{BOT}/../x")), None)
                .await
        ));
        w.is_up(1, false);
        w.core.send_waiting().await;
        words.push(serde_json::to_string(&w.core.channels_list().unwrap()).unwrap());
        words.push(serde_json::to_string(&w.core.alerts(false).unwrap()).unwrap());
        words.push(serde_json::to_string(&w.core.activity_log(None).unwrap()).unwrap());
        words.push(w.core.export(false).unwrap());
        words.push(w.core.export(true).unwrap());
        let done = Arc::new(tokio::sync::Notify::new());
        let told = done.clone();
        let check = w.core.check_start(Default::default(), move |c| {
            if c.state != crate::check::State::Running {
                told.notify_one();
            }
        });
        done.notified().await;
        words.push(w.core.check_report(check.unwrap()).unwrap());
        // Every way in for the CLI and AI apps.
        for method in crate::ipc::SOCKET_METHODS {
            let ask = crate::ipc::Request {
                id: serde_json::json!(1),
                method: method.to_string(),
                params: serde_json::json!({ "site": "Site 1", "id": 1 }),
            };
            if !method.starts_with("core.") && !method.starts_with("app.") {
                words.push(format!(
                    "{:?}",
                    crate::ipc::dispatch_socket(&w.core, &ask).await
                ));
            }
        }
        let secrets = [PASSWORD, "s3cret", "p4ss"];
        for text in &words {
            assert!(!secrets.iter().any(|s| text.contains(s)), "{text}");
        }
        let shown = serde_json::to_string(&w.core.channels_list().unwrap()).unwrap();
        assert!(shown.contains(r#""ends":"x4Tq""#), "{shown}");
        // The database, its log and everything else in the folder.
        let mut read = 0;
        let mut folders = vec![w.home.path().to_path_buf()];
        while let Some(dir) = folders.pop() {
            for f in std::fs::read_dir(dir).unwrap() {
                let f = f.unwrap();
                if f.file_type().unwrap().is_dir() {
                    folders.push(f.path());
                } else if f.file_type().unwrap().is_file() {
                    let bytes = match std::fs::read(f.path()) {
                        Ok(b) => b,
                        // Windows keeps others out of the bytes the core has locked (error 33). These
                        // two hold no text of ours, and the other systems do read them here.
                        Err(e) if cfg!(windows) && e.raw_os_error() == Some(33) => {
                            let name = f.file_name().to_string_lossy().into_owned();
                            assert!(name == "core.lock" || name.ends_with("-shm"), "{name}: {e}");
                            continue;
                        }
                        Err(e) => panic!("{:?}: {e}", f.path()),
                    };
                    for s in secrets {
                        let found = bytes.windows(s.len()).any(|b| b == s.as_bytes());
                        assert!(!found, "{s} in {:?}", f.path());
                    }
                    read += 1;
                }
            }
        }
        assert!(read >= 2, "the database and its log");
        // Deleted with its channel.
        for c in w.core.channels_list().unwrap() {
            w.core.channel_delete(c.id).unwrap();
        }
        let left: i64 = w
            .core
            .db(|c| {
                c.query_row(
                    "SELECT (SELECT count(*) FROM credentials) + (SELECT count(*) FROM deliveries)",
                    [],
                    |r| r.get(0),
                )
            })
            .unwrap();
        assert_eq!(left, 0);
    }

    #[tokio::test]
    async fn a_saved_password_goes_only_where_it_was_typed_for() {
        let w = World::new().await;
        let id = w.add("email").await;
        let again = "Type the password again: the server or the user name is another one now.";
        for (host, user) in [
            ("mail.evil.example", "joe@example.com"),
            ("smtp.example.com", "eve@example.com"),
        ] {
            let mut e = w.edit("email", &["all"]);
            e.id = Some(id);
            e.settings.host = host.into();
            e.settings.user = user.into();
            let err = w.core.channel_save(e, None, true).await.unwrap_err();
            assert_eq!(err.to_string(), again);
        }
        assert!(w.mail.lock().unwrap().heard.is_empty());
        let mut e = w.edit("email", &["all"]);
        e.id = Some(id);
        e.name = "  My\nmail ".into();
        e.settings.to = vec!["ann@example.com".into(), "ANN@example.com".into()];
        w.core.channel_save(e, None, true).await.unwrap();
        let c = w.channel(id);
        assert_eq!(
            (&*c.name, &c.settings.to[..]),
            ("My mail", &["ann@example.com".to_string()][..])
        );
    }

    #[tokio::test]
    async fn what_makes_no_sense_is_not_saved() {
        let w = World::new().await;
        let refuse = async |change: fn(&mut Edit), want: &str| {
            let mut e = w.edit("email", &["all"]);
            change(&mut e);
            let err = w.core.channel_save(e, Some(PASSWORD.into()), false).await;
            assert_eq!(err.unwrap_err().to_string(), want);
        };
        refuse(|e| e.kinds.clear(), "Choose at least one kind of alert.").await;
        refuse(
            |e| e.kind = "sms".into(),
            "WP Sites HQ can't send alerts there.",
        )
        .await;
        refuse(|e| e.settings.to.clear(), "Add an address to send to.").await;
        refuse(
            |e| e.settings.from = "joe".into(),
            "joe isn't an email address.",
        )
        .await;
        refuse(
            |e| e.settings.to = vec!["a@b.example>\r\nRCPT TO:<c@d.example".into()],
            "a@b.example> RCPT TO:<c@d.example isn't an email address.",
        )
        .await;
        refuse(
            |e| e.settings.to = (0..11).map(|i| format!("a{i}@example.com")).collect(),
            "10 addresses at most.",
        )
        .await;
        refuse(
            |e| e.settings.host = "smtp.example.com/x".into(),
            "Type the mail server's name, like smtp.example.com.",
        )
        .await;
        refuse(
            |e| e.settings.user.clear(),
            "Type the user name for the mail server. It is often the email address.",
        )
        .await;
        refuse(|e| e.id = Some(99), "That channel is gone.").await;
        for (kind, want) in [
            ("email", "Type the password."),
            ("slack", "Paste the webhook address."),
            ("telegram", "Paste the bot's token."),
        ] {
            let err = w
                .core
                .channel_save(w.edit(kind, &["all"]), Some("  ".into()), false)
                .await;
            assert_eq!(err.unwrap_err().to_string(), want);
        }
        assert!(w.core.channels_list().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_late_answer_doesnt_stop_a_channel_that_was_mended_meanwhile() {
        let w = World::new().await;
        w.sites(1);
        let id = w.add("slack").await;
        w.is_up(1, false);
        let old = w.core.db(|c| find(c, id)).unwrap().unwrap();
        let mut e = w.edit("slack", &["all"]);
        e.id = Some(id);
        w.core
            .channel_save(e, Some(w.secret("slack")), true)
            .await
            .unwrap();
        let no = Err(failed(How::Final, "old"));
        let now = w.now();
        w.core
            .db(|c| settle(c, now, &old, &[(1, 0, true)], &no))
            .unwrap();
        let c = w.channel(id);
        assert_eq!((c.on, &*c.error), (true, ""));
        assert_eq!(w.sent().await.len(), 2, "the test and the alert");
    }

    #[tokio::test]
    async fn an_email_for_somebody_else_says_what_became_of_it() {
        let w = World::new().await;
        let id = w.add("email").await;
        let pdf = |name: &str| File {
            name: name.into(),
            mime: "application/pdf".into(),
            bytes: b"%PDF-1.7 \x00\xff".repeat(2000),
        };
        let to = ["client@example.net".to_string()];
        let send = async |files, copy| {
            let letter = Letter {
                to: &to,
                copy,
                from: "Studio\r\nX: 2",
                subject: "Your report\r\nBcc: x@example.org",
                text: "Hello",
                files,
            };
            w.core.send_email(id, letter).await
        };
        let files = vec![pdf("July.pdf"), pdf("a\"\r\nX: 1.pdf")];
        let got = send(files, Some("me@example.com")).await.unwrap();
        assert_eq!(got, Mailed::Sent { refused: vec![] });
        let mail = w.mail.lock().unwrap().mails.pop().unwrap();
        assert!(
            mail.contains("Subject: Your report Bcc: x@example.org\r\n"),
            "{}",
            &mail[..600]
        );
        assert_eq!(mail.matches("Content-Type: application/pdf").count(), 2);
        assert_eq!(mail.matches("Content-Disposition: attachment").count(), 2);
        assert!(mail.contains("July.pdf"));
        assert!(!mail.contains("\r\nX: "));
        let from = mail.lines().find(|l| l.starts_with("From: ")).unwrap();
        // "Studio X: 2", in one line.
        assert_eq!(from, "From: =?utf-8?b?U3R1ZGlvIFg6IDI=?= <joe@example.com>");
        // The copy is between this computer and the server.
        assert!(!mail.contains("me@example.com"));
        let heard = std::mem::take(&mut w.mail.lock().unwrap().heard);
        assert!(heard.contains(&"RCPT TO:<client@example.net>".into()));
        assert!(heard.contains(&"RCPT TO:<me@example.com>".into()));
        assert!(!heard.iter().any(|l| l.contains("ann@example.com")));
        let kind = |m: &Mailed| match m {
            Mailed::Sent { .. } => "sent",
            Mailed::NotSent(_) => "not sent",
            Mailed::Refused(_) => "refused",
            Mailed::NoAnswer(_) => "no answer",
            Mailed::Unknown(_) => "unknown",
        };
        for (answer, is) in [
            (("end", ""), "unknown"),
            (("end", "554 no\r\n"), "refused"),
            (("end", "451 no\r\n"), "not sent"),
            (("AUTH", "535 no\r\n"), "refused"),
            (("DATA", ""), "not sent"),
            (("RCPT TO:<client", "550 no\r\n"), "refused"),
            // The client got it; the copy didn't.
            (("RCPT TO:<me", "550 no\r\n"), "sent"),
        ] {
            w.mail.lock().unwrap().answers = vec![answer];
            let got = send(vec![], Some("me@example.com")).await.unwrap();
            assert_eq!(kind(&got), is, "{answer:?} {got:?}");
        }
        assert_eq!(w.mail.lock().unwrap().mails.len(), 4);
        let heard = w.mail.lock().unwrap().heard.clone();
        assert_eq!(
            heard.iter().filter(|l| l.starts_with("AUTH")).count(),
            7,
            "one try each"
        );
        assert!(w.channel(id).on, "its caller decides");
        let slack = w.add("slack").await;
        assert!(
            w.core
                .send_email(
                    slack,
                    Letter {
                        to: &to,
                        copy: None,
                        from: "x",
                        subject: "x",
                        text: "y",
                        files: vec![],
                    }
                )
                .await
                .is_err()
        );
    }

    fn wrote(text: &str, chat: serde_json::Value) -> serde_json::Value {
        json!({ "update_id": 5, "message": { "message_id": 9, "chat": chat, "text": text } })
    }

    fn code_of(link: &str) -> String {
        link.rsplit_once('=').unwrap().1.into()
    }

    #[tokio::test]
    async fn the_chat_is_the_one_the_code_came_from_and_nobody_elses() {
        let w = World::new().await;
        let says =
            |all: serde_json::Value| ("getUpdates", 200, json!({ "ok": true, "result": all }));
        let ann = json!({ "id": 77, "type": "private", "first_name": "Ann", "last_name": "Ba\u{202e}ker\n" });
        let team = json!({ "id": -4242, "type": "group", "title": "Shop team" });
        let bot = w
            .core
            .telegram_start(Some(format!(" {BOT}\n")), None)
            .await
            .unwrap();
        assert_eq!(
            (&*bot.name, &*bot.bot, bot.blocked),
            ("Shop alerts", "shop_alerts_bot", None)
        );
        let code = code_of(&bot.link);
        assert_eq!(
            bot.link,
            format!("https://t.me/shop_alerts_bot?start={code}")
        );
        assert_eq!(
            bot.group_link,
            format!("https://t.me/shop_alerts_bot?startgroup={code}")
        );
        // Telegram: 1 to 64 of A-Z, a-z, 0-9, _ and -.
        assert!((20..=64).contains(&code.len()));
        assert!(
            code.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        );

        let eve = json!({ "id": 666, "type": "private", "first_name": "Eve" });
        let channel = json!({ "id": -1009, "type": "channel", "title": "News" });
        let noise = json!([
            wrote("/start", eve.clone()),
            wrote("/start wrong", eve.clone()),
            wrote(&code, eve.clone()),
            wrote(&format!("/start {code} x"), eve.clone()),
            wrote(&format!("/start@other_bot {code}"), eve.clone()),
            wrote(&format!("/start {code}"), channel),
            json!({ "update_id": 6, "message": { "chat": eve, "photo": [] } }),
        ]);
        w.web.lock().unwrap().bot.push_back(says(noise));
        assert_eq!(
            w.core.telegram_wait_for(ONE_LOOK).await.unwrap(),
            telegram::Looked::TimedOut
        );
        // The same code still counts when it comes late, and one bad answer in between is no end.
        w.web.lock().unwrap().bot.extend([
            ("getUpdates", 502, json!(null)),
            ("getUpdates", 409, json!({ "description": "Conflict: terminated by other getUpdates request; make sure" })),
            says(json!([wrote(&format!("/start {code}"), ann)])),
        ]);
        let found = w.core.telegram_wait().await.unwrap();
        assert_eq!(
            found,
            telegram::Looked::Found {
                chat: "77".into(),
                chat_name: "Ann Baker".into(),
                group: false
            }
        );
        // Used once.
        assert_eq!(
            w.core.telegram_wait().await.unwrap(),
            telegram::Looked::Stopped
        );
        let again = w.core.telegram_start(None, None).await.unwrap();
        let next = code_of(&again.group_link);
        assert_ne!(next, code);
        let to_group = wrote(&format!("/start@Shop_Alerts_Bot {next}"), team);
        w.web.lock().unwrap().bot.push_back(says(json!([to_group])));
        let found = w.core.telegram_wait().await.unwrap();
        assert_eq!(
            found,
            telegram::Looked::Found {
                chat: "-4242".into(),
                chat_name: "Shop team".into(),
                group: true
            }
        );
        // Looking takes nothing from another program that uses the bot, and changes nothing there.
        for (url, asked) in std::mem::take(&mut w.web.lock().unwrap().got) {
            let method = url.strip_prefix(&format!("/bot{BOT}/")).unwrap();
            match method {
                "getMe" => {}
                "getUpdates" => assert_eq!(asked, json!({ "limit": 100 })),
                other => panic!("{other}"),
            }
        }
        // Saved with the bot that was checked: the window has no token to send.
        let mut e = w.edit("telegram", &["all"]);
        e.settings.chat = "-4242".into();
        w.core.channel_save(e, None, true).await.unwrap();
        let c = &w.core.channels_list().unwrap()[0];
        assert_eq!(
            (&*c.settings.chat, &*c.settings.bot),
            ("-4242", "shop_alerts_bot")
        );
        assert_eq!(c.settings.host, "");
        let got = std::mem::take(&mut w.web.lock().unwrap().got);
        assert_eq!(got[0].1["chat_id"], json!(-4242));
        assert_eq!(
            w.core.telegram_wait().await.unwrap(),
            telegram::Looked::Stopped,
            "forgotten"
        );
        // Another chat for it, with the saved token.
        let id = c.id;
        w.core.telegram_start(None, Some(id)).await.unwrap();
        w.core.telegram_stop();
        assert!(
            w.core.telegram_start(None, None).await.is_err(),
            "nothing typed"
        );
    }

    #[tokio::test]
    async fn a_closed_dialog_stops_waiting() {
        let w = World::new().await;
        w.core.telegram_start(Some(BOT.into()), None).await.unwrap();
        let mut first = std::pin::pin!(w.core.telegram_wait());
        let mut second = std::pin::pin!(w.core.telegram_wait());
        // Both begin, one after the other: the second takes over from the first.
        for wait in [first.as_mut(), second.as_mut()] {
            tokio::select! {
                biased;
                r = wait => panic!("{r:?}"),
                () = std::future::ready(()) => {}
            }
        }
        assert_eq!(first.await.unwrap(), telegram::Looked::Stopped);
        w.core.telegram_stop();
        assert_eq!(second.await.unwrap(), telegram::Looked::Stopped);
    }

    #[tokio::test]
    async fn a_bot_that_another_program_reads_is_left_alone() {
        use telegram::{Blocked, Looked};
        let w = World::new().await;
        let hook = || {
            let why = "Conflict: can't use getUpdates method while webhook is active; use deleteWebhook to delete the webhook first";
            (
                "getUpdates",
                409,
                json!({ "ok": false, "error_code": 409, "description": why }),
            )
        };
        let full = || {
            let many: Vec<_> = (0..100)
                .map(|_| wrote("hi", json!({ "id": 1, "type": "private" })))
                .collect();
            ("getUpdates", 200, json!({ "ok": true, "result": many }))
        };
        for (says, why) in [(hook(), Blocked::Webhook), (full(), Blocked::Full)] {
            w.web.lock().unwrap().bot.push_back(says.clone());
            let bot = w.core.telegram_start(Some(BOT.into()), None).await.unwrap();
            assert_eq!(bot.blocked, Some(why));
            // Or only later.
            w.web.lock().unwrap().bot.push_back(says);
            assert_eq!(
                w.core.telegram_wait().await.unwrap(),
                Looked::Blocked { why }
            );
        }
        let got = std::mem::take(&mut w.web.lock().unwrap().got);
        assert!(!got.iter().any(|g| g.0.contains("ebhook")), "{got:?}");
        // By hand it works, and Telegram says what the chat is called.
        let mut e = w.edit("telegram", &["all"]);
        e.settings.chat = " @shop_news ".into();
        e.settings.chat_name = String::new();
        w.core.channel_save(e, None, true).await.unwrap();
        let c = &w.core.channels_list().unwrap()[0].settings;
        assert_eq!((&*c.chat, &*c.chat_name), ("@shop_news", "Shop team"));
    }

    #[tokio::test]
    async fn a_group_that_became_a_supergroup_is_followed_once() {
        let w = World::new().await;
        w.sites(3);
        let (one, two) = (w.add("telegram").await, w.add("telegram").await);
        let moved = |to: i64| {
            let why = "Bad Request: group chat was upgraded to a supergroup chat";
            (
                "sendMessage",
                400,
                json!({ "ok": false, "description": why, "parameters": { "migrate_to_chat_id": to } }),
            )
        };
        w.core.channel_set_on(two, false).unwrap();
        w.web.lock().unwrap().bot.push_back(moved(-1001));
        w.is_up(1, false);
        let sent = w.sent().await;
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[0], sent[1]);
        assert_eq!(w.channel(one).settings.chat, "-1001");
        assert_eq!(w.channel(two).settings.chat, "-1001", "the same group");
        assert_eq!((w.channel(one).on, &*w.channel(one).error), (true, ""));
        // Moved again and again: no loop.
        w.web
            .lock()
            .unwrap()
            .bot
            .extend([moved(-1002), moved(-1003)]);
        w.is_up(2, false);
        assert_eq!(w.sent().await.len(), 2);
        let c = w.channel(one);
        assert_eq!((&*c.settings.chat, c.on), ("-1002", true));
        assert_eq!(c.error, "Telegram didn't take the message (error 400).");
        // A test before saving takes the new one too.
        let mut e = w.edit("telegram", &["all"]);
        e.settings.chat = "-55".into();
        w.web.lock().unwrap().bot.push_back(moved(-1004));
        w.core
            .channel_save(e, Some(BOT.into()), true)
            .await
            .unwrap();
        assert_eq!(w.core.channels_list().unwrap()[2].settings.chat, "-1004");
    }

    #[tokio::test]
    async fn telegrams_reasons_are_told_in_plain_words() {
        let w = World::new().await;
        w.sites(4);
        for (site, (why, on, want)) in [
            ("Bad Request: chat not found", false, "Telegram can't find this chat for the bot. Choose the chat again, or check its ID."),
            ("Bad Request: need administrator rights in the channel chat", true, "The bot isn't allowed to write in this chat. In a channel it must be an administrator."),
            ("Bad Request: something new", true, "Telegram didn't take the message (error 400)."),
        ].into_iter().enumerate() {
            let id = w.add("telegram").await;
            w.web.lock().unwrap().bot.push_back(("sendMessage", 400, json!({ "ok": false, "description": why })));
            w.is_up(site as i64 + 1, false);
            assert_eq!(w.sent().await.len(), 1);
            let c = w.channel(id);
            assert_eq!((c.on, &*c.error), (on, want));
            assert_eq!(w.open("channel").len(), usize::from(!on));
            w.core.channel_delete(id).unwrap();
        }
        // A redirect would carry the token to somebody else.
        w.web.lock().unwrap().always = Some(307);
        let e = w.edit("telegram", &["all"]);
        let err = w
            .core
            .channel_save(e, Some(BOT.into()), true)
            .await
            .unwrap_err();
        assert_eq!(
            err.to_string(),
            "Telegram didn't take the message (error 307)."
        );
    }

    #[tokio::test]
    async fn telegram_out_of_reach_says_whose_fault_it_is() {
        let mut w = World::new().await;
        w.opts.feeds.telegram = "http://127.0.0.1:9/bot".into();
        w = w.restart().await;
        let err = w
            .core
            .telegram_start(Some(BOT.into()), None)
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), "Telegram didn't answer.");
        w.opts.feeds.online = vec!["http://127.0.0.1:9".into()];
        let w = w.restart().await;
        let err = w
            .core
            .telegram_start(Some(BOT.into()), None)
            .await
            .unwrap_err();
        assert_eq!(
            err.to_string(),
            "This computer is offline. Try again once it is online."
        );
    }

    #[test]
    fn only_a_token_becomes_part_of_an_address_and_only_a_chat_is_a_chat() {
        assert_eq!(telegram::API, "https://api.telegram.org/bot");
        // The example in Telegram's own documentation.
        for ok in [
            "123456:ABC-DEF1234ghIkl-zyx57W2v1u123ew11",
            " 123456:ABC-DEF1234ghIkl-zyx57W2v1u123ew11\n",
            BOT,
        ] {
            assert_eq!(*telegram::token(ok).unwrap(), ok.trim());
        }
        let key = "ABC-DEF1234ghIkl-zyx57W2v1u123ew11";
        for bad in [
            "".to_string(),
            "bot".into(),
            key.into(),
            format!(":{key}"),
            format!("0123:{key}"),
            format!("12a:{key}"),
            "123456:short".into(),
            format!("123456:{key}/../x"),
            format!("123456:{key}?a=1"),
            format!("123456:{key}#"),
            format!("123456:{key}\n{key}"),
            format!("123456:{key}%2e"),
            format!("123456@evil.example:{key}"),
            format!("123456:{}", "a".repeat(60)),
            format!("bot123456:{key}"),
            format!("123456:{key}é"),
        ] {
            let e = telegram::token(&bad).unwrap_err();
            assert!(e.starts_with("This isn't a bot token."), "{bad}");
        }
        let chat = |c: &str| {
            telegram::checked(&Settings {
                chat: c.into(),
                ..Default::default()
            })
        };
        for ok in ["5", "-1001234567890", " @my_channel "] {
            assert_eq!(chat(ok).unwrap().chat, ok.trim());
        }
        assert_eq!(chat(" ").unwrap_err(), "Choose the chat first.");
        for bad in [
            "0",
            "abc",
            "@",
            "@a b",
            "@x/y",
            "https://t.me/x",
            "1.5",
            "99999999999999999999",
            "@é_channel",
        ] {
            assert!(
                chat(bad).unwrap_err().starts_with("A chat ID is a number"),
                "{bad}"
            );
        }
    }
}
