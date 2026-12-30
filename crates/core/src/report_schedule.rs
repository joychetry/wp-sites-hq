// SPDX-License-Identifier: GPL-3.0-or-later
//! Client reports made each month, and sent by email from this computer.
//!
//! A row of `report_runs` is one client's report for one month. It is made once, waits for a
//! person unless the schedule may send it, and goes out once: `sending` is saved before the first
//! byte leaves, by an update that only takes a row that may be sent. What was going out when the
//! app ended is `unsure`, and only a person decides about that. The report is `report.rs`'s, the
//! email `channels.rs`'s.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use jiff::Zoned;
use jiff::tz::TimeZone;
use monks_report::facts::{Branding, Choices, Facts, Month};
use monks_report::words;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use tokio::sync::{Notify, Semaphore};

use crate::activity::{Actor, Outcome};
use crate::alerts::{NAME, lasted, tidy};
use crate::channels::{self, Letter, Mailed};
use crate::connect::{SiteError, plain};
use crate::history;
use crate::report::{Opened, ReportAsk, stem, zone_in};
use crate::sites::{Health, Site};
use crate::{Changed, Core, paths};

/// How often the schedules are looked at.
pub(crate) const LOOK_EVERY: Duration = Duration::from_secs(15 * 60);
/// Clients read at the same time.
const AT_ONCE: usize = 2;
const MAX_TO: usize = 5;
/// The longest message, in letters.
const LONGEST: usize = 5000;
/// Larger files aren't mailed: many mailboxes refuse them.
const MAX_FILE: u64 = 10 * 1024 * 1024;
/// On the 1st not before this hour, so the last day of the month is complete.
const FIRST_HOUR: i8 = 6;
/// The hour of the second new try.
const MORNING: i8 = 9;
/// The longest a new try waits. Further off, the clock was set back.
const LATEST: i64 = 36 * 3600;
const DAY: i64 = 86_400;

const SUBJECT: &str = "Website report for {month}";
const MESSAGE: &str = "Hi,\n\nHere is the website report for {month}. Reply to this email if you have questions.\n\n{business}";
const OFFLINE: &str = "Waits until this computer is online.";
const CHANGED: &str = "The file was changed or moved. Make it again.";
const STOPPED: &str =
    "WP Sites HQ stopped while sending. Look in your Sent folder or ask the client.";
const GONE: &str = "That report isn't in the list any more.";
const EMAIL_OFF: &str = "Email is off. Turn it on in Settings.";
const LOOK_FIRST: &str = "Look at it before it goes to the client.";
const NO_EMAIL: &str = "Choose the email account to send from.";

/// The reports being made now.
pub struct Making {
    pub(crate) wake: Arc<Notify>,
    busy: Mutex<HashSet<i64>>,
    turns: Semaphore,
    /// Emails whose end couldn't be written down yet: a full disk, or a database another program holds.
    unwritten: Mutex<Vec<Ended>>,
}

/// What became of an email with a report, and when.
struct Ended {
    row: Row,
    mail: Mail,
    review: Option<Reviewed>,
    sent: Mailed,
    at: Zoned,
}

impl Default for Making {
    fn default() -> Self {
        Self {
            wake: Default::default(),
            busy: Default::default(),
            turns: Semaphore::new(AT_ONCE),
            unwritten: Default::default(),
        }
    }
}

/// Holds a run while its report is made.
struct Busy<'a>(&'a Making, i64);

impl Making {
    fn take(&self, id: i64) -> Option<Busy<'_>> {
        let mut busy = self.busy.lock().unwrap_or_else(|e| e.into_inner());
        // Not `then_some`: a `Busy` that is dropped here would wait for this very lock.
        busy.insert(id).then(|| Busy(self, id))
    }
}

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        let mut busy = self.0.busy.lock().unwrap_or_else(|e| e.into_inner());
        busy.remove(&self.1);
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mail {
    pub to: Vec<String>,
    /// Also to the address it is sent from. The client doesn't see that.
    pub copy: bool,
    pub subject: String,
    pub message: String,
}

/// A schedule as the window wants it saved.
#[derive(Debug, Clone, Deserialize)]
pub struct Edit {
    pub client_id: i64,
    pub on: bool,
    pub day: i8,
    pub hour: i8,
    /// Send it without a person.
    pub send: bool,
    pub channel_id: Option<i64>,
    pub mail: Mail,
}

/// A client's schedule. A client without one has what a new one starts with.
#[derive(Debug, Clone, Serialize)]
pub struct Schedule {
    pub client_id: i64,
    pub client: String,
    pub email: String,
    pub sites: usize,
    /// A person saved one.
    pub saved: bool,
    pub on: bool,
    pub day: i8,
    pub hour: i8,
    pub send: bool,
    pub channel_id: Option<i64>,
    pub mail: Mail,
    /// A report to these people from this account was looked at and sent, so the next may go by itself.
    pub reviewed: bool,
    /// The name in `{business}`.
    pub business: String,
    pub next: Option<Next>,
    /// Months nothing was made for, newest first ("2026-10").
    pub missed: Vec<String>,
    /// The month before this one, when nothing was made for it.
    pub last_month: Option<String>,
    pub last_sent: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Next {
    pub month: String,
    pub at: i64,
}

/// A report that was made by a schedule or for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Run {
    pub id: i64,
    pub client_id: i64,
    pub client: String,
    pub month: String,
    pub state: String,
    /// It goes out, or is tried again, without anybody pressing.
    pub goes: bool,
    pub report_id: Option<i64>,
    pub holes: Vec<String>,
    pub message: String,
    pub next_at: Option<i64>,
    pub made_at: Option<i64>,
    pub sent_at: Option<i64>,
    pub sent_to: String,
    /// It may have been sent then: the app stopped, or the server never said.
    pub maybe_at: Option<i64>,
}

/// What a person looks at before it is sent.
#[derive(Debug, Clone, Serialize)]
pub struct Look {
    pub run: Run,
    /// Pictures of the pages of the file that will be sent.
    pub pages: Vec<String>,
    pub summary: Vec<String>,
    /// Names the file, for `run_send`.
    pub sha: String,
    pub mail: Mail,
    /// The address it is sent from.
    pub from: Option<String>,
    /// Why it can't be sent now.
    pub stops: Option<String>,
}

/// A person pressed Send.
#[derive(Debug, Clone, Deserialize)]
pub struct Press {
    pub mail: Mail,
    /// The file that person looked at.
    pub sha: String,
    /// They know that it was sent before, or may have been.
    #[serde(default)]
    pub again: bool,
}

/// The pages of a run's file, beside it.
#[derive(Serialize, Deserialize)]
struct Pages {
    sha: String,
    pages: Vec<String>,
    summary: Vec<String>,
}

/// To whom, from which account and about which sites the last report was that a person looked at.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Reviewed {
    who: String,
    sites: Vec<i64>,
}

/// `report_schedules`, as saved.
struct Plan {
    on_since: Option<i64>,
    day: i8,
    hour: i8,
    send: bool,
    channel: Option<i64>,
    mail: Mail,
    reviewed: Option<Reviewed>,
}

struct Row {
    run: Run,
    goes: i64,
    sha: String,
    sites: Vec<i64>,
    /// As a person sent it.
    mail: Option<Mail>,
    tries: i64,
    pdf: Option<String>,
}

/// What goes into a run's file, and what is known about it.
struct Put {
    choices: Choices,
    branding: Branding,
    sites: Vec<i64>,
    holes: Vec<String>,
    goes: bool,
    message: String,
}

const PLAN: &str = "on_since, day, hour, send, channel_id, mail, reviewed";

fn plan(r: &rusqlite::Row) -> rusqlite::Result<Plan> {
    let (mail, reviewed): (String, String) = (r.get(5)?, r.get(6)?);
    Ok(Plan {
        on_since: r.get(0)?,
        day: r.get(1)?,
        hour: r.get(2)?,
        send: r.get(3)?,
        channel: r.get(4)?,
        mail: serde_json::from_str(&mail).unwrap_or_default(),
        reviewed: serde_json::from_str(&reviewed).ok(),
    })
}

fn plan_of(c: &Connection, client: i64) -> rusqlite::Result<Option<Plan>> {
    c.prepare_cached(&format!(
        "SELECT {PLAN} FROM report_schedules WHERE client_id = ?1"
    ))?
    .query_row([client], plan)
    .optional()
}

/// Runs with `which` after WHERE, oldest month first.
fn runs(c: &Connection, which: &str, with: impl rusqlite::Params) -> rusqlite::Result<Vec<Row>> {
    let sql = format!(
        "SELECT r.id, r.client_id, c.name, r.month, r.state, r.goes, r.report_id, r.holes, r.message, r.next_at,
                r.made_at, r.sent_at, r.sent_to, r.maybe_at, r.sha, r.sites, r.mail, r.tries, p.pdf
         FROM report_runs r JOIN clients c ON c.id = r.client_id LEFT JOIN reports p ON p.id = r.report_id
         WHERE {which} ORDER BY r.month, c.name COLLATE NOCASE, r.id"
    );
    c.prepare_cached(&sql)?
        .query_map(with, |r| {
            let goes: i64 = r.get(5)?;
            let (holes, sites, mail): (String, String, String) =
                (r.get(7)?, r.get(15)?, r.get(16)?);
            Ok(Row {
                run: Run {
                    id: r.get(0)?,
                    client_id: r.get(1)?,
                    client: r.get(2)?,
                    month: r.get(3)?,
                    state: r.get(4)?,
                    goes: goes > 0,
                    report_id: r.get(6)?,
                    holes: serde_json::from_str(&holes).unwrap_or_default(),
                    message: r.get(8)?,
                    next_at: r.get(9)?,
                    made_at: r.get(10)?,
                    sent_at: r.get(11)?,
                    sent_to: r.get(12)?,
                    maybe_at: r.get(13)?,
                },
                goes,
                sha: r.get(14)?,
                sites: serde_json::from_str(&sites).unwrap_or_default(),
                mail: serde_json::from_str(&mail).ok(),
                tries: r.get(17)?,
                pdf: r.get(18)?,
            })
        })?
        .collect()
}

fn run_of(c: &Connection, id: i64) -> rusqlite::Result<Option<Row>> {
    Ok(runs(c, "r.id = ?1", [id])?.pop())
}

fn sites_of(c: &Connection, client: i64) -> rusqlite::Result<Vec<i64>> {
    c.prepare_cached("SELECT id FROM sites WHERE client_id = ?1 ORDER BY id")?
        .query_map([client], |r| r.get(0))?
        .collect()
}

/// An email channel: its settings and whether it is on.
fn account(
    c: &Connection,
    id: Option<i64>,
) -> rusqlite::Result<Option<(channels::Settings, bool)>> {
    c.prepare_cached(
        "SELECT settings, on_since IS NOT NULL FROM channels WHERE id = ?1 AND kind = 'email'",
    )?
    .query_row([id], |r| {
        let s: String = r.get(0)?;
        Ok((serde_json::from_str(&s).unwrap_or_default(), r.get(1)?))
    })
    .optional()
}

/// What a review is good for: these people, from this account. `None` without either.
fn who(c: &Connection, channel: Option<i64>, m: &Mail) -> rusqlite::Result<Option<String>> {
    let mut to: Vec<String> = m.to.iter().map(|a| a.to_ascii_lowercase()).collect();
    to.sort();
    Ok(account(c, channel)?
        .filter(|_| !to.is_empty())
        .map(|(s, _)| serde_json::json!([channel, s.host, s.user, s.from, to, m.copy]).to_string()))
}

impl Plan {
    fn new(email: &str) -> Self {
        Self {
            on_since: None,
            day: 1,
            hour: 9,
            send: false,
            channel: None,
            mail: Mail {
                to: channels::address(email)
                    .map(|a| a.to_string())
                    .into_iter()
                    .collect(),
                copy: true,
                subject: SUBJECT.into(),
                message: MESSAGE.into(),
            },
            reviewed: None,
        }
    }

    /// The last review, while it still fits.
    fn review(&self, c: &Connection) -> rusqlite::Result<Option<&Reviewed>> {
        let now = who(c, self.channel, &self.mail)?;
        Ok(self
            .reviewed
            .as_ref()
            .filter(|r| Some(&r.who) == now.as_ref()))
    }

    /// When the report about `m` is due. An hour the clock skips is the one right after; of one
    /// that comes twice it is the first.
    fn due(&self, m: Month, tz: &TimeZone) -> i64 {
        let on = m.plus(1);
        let hour = if self.day == 1 {
            self.hour.max(FIRST_HOUR)
        } else {
            self.hour
        };
        jiff::civil::Date::new(on.y as i16, on.m as i8, self.day)
            .and_then(|d| d.at(hour, 0, 0, 0).to_zoned(tz.clone()))
            .map_or(i64::MAX, |z| z.timestamp().as_second())
    }

    /// The newest month whose report is due.
    fn newest(&self, now: &Zoned) -> Month {
        let m = month_before(now);
        if self.due(m, now.time_zone()) <= now.timestamp().as_second() {
            m
        } else {
            m.before()
        }
    }
}

fn month_before(now: &Zoned) -> Month {
    let m = Month {
        y: now.year().into(),
        m: now.month() as u32,
    };
    m.before()
}

fn says(m: Month) -> String {
    format!("{} {}", m.name(), m.y)
}

fn month_words(month: &str) -> String {
    Month::parse(month).map_or_else(|| month.into(), says)
}

/// Put the words in, once: a client called "{month}" stays that.
fn fill(text: &str, client: &str, month: &str, business: &str) -> Result<String, SiteError> {
    let (mut out, mut rest) = (String::new(), text);
    while let Some((before, after)) = rest.split_once('{') {
        let Some((name, then)) = after.split_once('}') else {
            break;
        };
        out.push_str(before);
        out.push_str(match name {
            "client" => client,
            "month" => month,
            "business" => business,
            _ => {
                return Err(plain(format!(
                    "{{{}}} means nothing here. Use {{client}}, {{month}} or {{business}}.",
                    tidy(name, 30)
                )));
            }
        });
        rest = then;
    }
    out.push_str(rest);
    Ok(out)
}

/// Check and tidy what the window sent. Nothing in it is trusted.
fn checked(m: &Mail) -> Result<Mail, SiteError> {
    let mut seen = HashSet::new();
    let mut to = vec![];
    for a in m.to.iter().filter(|a| !a.trim().is_empty()) {
        let a = channels::address(a).map_err(plain)?.to_string();
        if seen.insert(a.to_ascii_lowercase()) {
            to.push(a);
        }
    }
    if to.len() > MAX_TO {
        return Err(plain(format!("{MAX_TO} addresses at most.")));
    }
    let subject = tidy(&m.subject, 200);
    if subject.is_empty() {
        return Err(plain("Write a subject."));
    }
    if m.message.chars().count() > LONGEST {
        return Err(plain(format!(
            "The message is too long: {LONGEST} letters at most."
        )));
    }
    let keep = |c: &char| !c.is_control() || matches!(c, '\n' | '\t');
    Ok(Mail {
        to,
        copy: m.copy,
        subject,
        message: m.message.chars().filter(keep).collect(),
    })
}

fn sha(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let sum = Sha256::digest(bytes);
    sum.iter().map(|b| format!("{b:02x}")).collect()
}

fn too_large(bytes: u64) -> Option<String> {
    (bytes > MAX_FILE).then(|| {
        format!(
            "The file is {} MB, too large for most mailboxes. Save it and share it another way.",
            bytes.div_ceil(1024 * 1024)
        )
    })
}

/// The alert for what waits for a person: (since when, title, body).
pub(crate) fn waiting(c: &Connection) -> rusqlite::Result<Option<(i64, String, String)>> {
    let all = runs(
        c,
        "r.goes = 0 AND r.state IN ('ready', 'failed', 'unsure')",
        [],
    )?;
    if all.is_empty() {
        return Ok(None);
    }
    // Twenty reports made one after another are one notice, when the last one is there.
    let more: bool = c.query_row(
        "SELECT EXISTS (SELECT 1 FROM report_runs WHERE state = 'making' AND message = '')",
        [],
        |r| r.get(0),
    )?;
    let since: i64 = if more {
        let told = c
            .query_row(
                "SELECT stage FROM alerts WHERE key = 'report' AND resolved_at IS NULL",
                [],
                |r| r.get(0),
            )
            .optional()?;
        match told {
            Some(stage) => stage,
            None => return Ok(None),
        }
    } else {
        c.query_row(
            "SELECT coalesce(max(wants_at), 0) FROM report_runs WHERE goes = 0 AND state IN ('ready', 'failed', 'unsure')",
            [],
            |r| r.get(0),
        )?
    };
    let n = all.len();
    let ready = all.iter().all(|r| r.run.state == "ready");
    let title = match (n, ready) {
        (1, true) => "1 report is ready to review".into(),
        (_, true) => format!("{n} reports are ready to review"),
        (1, false) => "1 report needs you".into(),
        _ => format!("{n} reports need you"),
    };
    let line = |r: &Row| {
        let about = format!(
            "{}, {}",
            tidy(&r.run.client, NAME),
            month_words(&r.run.month)
        );
        match &*r.run.state {
            "unsure" => format!("{about}: not sure it was sent."),
            "failed" if r.run.report_id.is_none() => format!("{about}: couldn't be made."),
            "failed" => format!("{about}: couldn't be sent."),
            _ => format!("{about}."),
        }
    };
    let mut body: Vec<String> = all.iter().take(3).map(line).collect();
    if n > 3 {
        body.push(format!("And {} more.", n - 3));
    }
    Ok(Some((since, title, body.join(" "))))
}

impl Core {
    pub(crate) fn reports_changed(&self) {
        let _ = self.changed.send(Changed::Reports);
        self.evaluate_alerts();
    }

    /// At start: nobody knows what became of a report that was going out when the app ended.
    pub fn reports_at_start(&self) {
        let now = self.clock.now().timestamp().as_second();
        let n = self.db(|c| {
            c.execute(
                "UPDATE report_runs SET state = 'unsure', goes = 0, next_at = NULL, message = ?1,
                     maybe_at = coalesce(tried_at, ?2), wants_at = ?2
                 WHERE state = 'sending'",
                params![STOPPED, now],
            )
        });
        if n.is_ok_and(|n| n > 0) {
            self.reports_changed();
        }
    }

    fn business(&self, client: i64) -> Result<String, SiteError> {
        Ok(tidy(&self.report_branding(Some(client))?.0.name, 120))
    }

    /// Every client with their schedule, or the one a new schedule starts from.
    pub fn schedules(&self) -> Result<Vec<Schedule>, SiteError> {
        self.clients()?.iter().map(|c| self.schedule(c)).collect()
    }

    fn schedule(&self, client: &crate::business::Client) -> Result<Schedule, SiteError> {
        let zoned = self.clock.now();
        let (now, tz) = (zoned.timestamp().as_second(), zoned.time_zone());
        let business = self.business(client.id)?;
        self.db(|c| {
            let found = plan_of(c, client.id)?;
            let saved = found.is_some();
            let p = found.unwrap_or_else(|| Plan::new(&client.email));
            let reviewed = p.review(c)?.is_some();
            let has: HashSet<String> = c
                .prepare_cached("SELECT month FROM report_runs WHERE client_id = ?1")?
                .query_map([client.id], |r| r.get(0))?
                .collect::<Result<_, _>>()?;
            let last = month_before(&zoned);
            let (mut next, mut missed) = (None, vec![]);
            if let Some(since) = p.on_since {
                let mut m = last;
                while p.due(m, tz) <= now || has.contains(&m.to_string()) {
                    m = m.plus(1);
                }
                next = Some(Next {
                    month: m.to_string(),
                    at: p.due(m, tz),
                });
                // The newest one that is due is made by itself.
                let mut m = p.newest(&zoned).before();
                while p.due(m, tz) > since && missed.len() < 24 {
                    if !has.contains(&m.to_string()) {
                        missed.push(m.to_string());
                    }
                    m = m.before();
                }
            }
            Ok(Schedule {
                client_id: client.id,
                client: client.name.clone(),
                email: client.email.clone(),
                sites: sites_of(c, client.id)?.len(),
                saved,
                on: p.on_since.is_some(),
                day: p.day,
                hour: p.hour,
                send: p.send && reviewed,
                channel_id: p.channel,
                mail: p.mail,
                reviewed,
                business,
                next,
                missed,
                last_month: Some(last.to_string()).filter(|m| !has.contains(m)),
                last_sent: c.query_row(
                    "SELECT max(sent_at) FROM report_runs WHERE client_id = ?1",
                    [client.id],
                    |r| r.get(0),
                )?,
            })
        })
    }

    /// Save a client's schedule. "Send it by itself" is only kept while the last report a person
    /// looked at went to the same people from the same account.
    pub fn schedule_save(&self, e: &Edit) -> Result<Schedule, SiteError> {
        let client = self
            .clients()?
            .into_iter()
            .find(|c| c.id == e.client_id)
            .ok_or_else(|| plain("That client is gone."))?;
        if !(1..=28).contains(&e.day) || !(0..=23).contains(&e.hour) {
            return Err(plain("Pick a day from 1 to 28 and an hour."));
        }
        let mail = checked(&e.mail)?;
        fill(&mail.subject, "", "", "")?;
        fill(&mail.message, "", "", "")?;
        let hour = if e.day == 1 {
            e.hour.max(FIRST_HOUR)
        } else {
            e.hour
        };
        let now = self.clock.now().timestamp().as_second();
        let json = serde_json::to_string(&mail).expect("plain struct");
        self.db(|c| {
            let tx = c.unchecked_transaction()?;
            if e.channel_id.is_some() && account(&tx, e.channel_id)?.is_none() {
                return Ok(Err(plain("That email channel is gone.")));
            }
            let was = plan_of(&tx, e.client_id)?;
            let now_goes_to = who(&tx, e.channel_id, &mail)?;
            let reviewed = was
                .as_ref()
                .and_then(|w| w.reviewed.as_ref())
                .filter(|r| Some(&r.who) == now_goes_to.as_ref());
            // Another day or hour counts from now, so saving never makes or sends one at once.
            let since = was
                .as_ref()
                .filter(|w| (w.day, w.hour) == (e.day, hour))
                .and_then(|w| w.on_since)
                .unwrap_or(now);
            tx.execute(
                "INSERT INTO report_schedules (client_id, on_since, day, hour, send, channel_id, mail, reviewed)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT (client_id) DO UPDATE SET on_since = ?2, day = ?3, hour = ?4, send = ?5,
                     channel_id = ?6, mail = ?7, reviewed = ?8",
                params![
                    e.client_id,
                    e.on.then_some(since),
                    e.day,
                    hour,
                    e.send && reviewed.is_some(),
                    e.channel_id,
                    json,
                    reviewed.map_or(String::new(), |r| serde_json::to_string(r).expect("plain struct")),
                ],
            )?;
            // A report on its way to somebody else, or written for them, waits for a new look.
            if let Some(w) = &was
                && who(&tx, w.channel, &w.mail)? != now_goes_to
            {
                tx.execute(
                    "UPDATE report_runs SET mail = '', next_at = NULL, wants_at = iif(goes > 0, ?2, wants_at), goes = 0
                     WHERE client_id = ?1 AND state IN ('ready', 'failed')",
                    [e.client_id, now],
                )?;
            }
            tx.commit()?;
            Ok(Ok(()))
        })??;
        // What was to go out by itself is looked at again with the new schedule.
        self.reports.wake.notify_one();
        self.reports_changed();
        self.schedule(&client)
    }

    /// What was made and isn't settled: to look at, on its way, or failed.
    pub fn report_runs(&self) -> Result<Vec<Run>, SiteError> {
        let all = self.db(|c| runs(c, "r.state NOT IN ('sent', 'dismissed')", []))?;
        Ok(all.into_iter().map(|r| r.run).collect())
    }

    fn run_row(&self, id: i64) -> Result<Row, SiteError> {
        self.db(|c| run_of(c, id))?.ok_or_else(|| plain(GONE))
    }

    fn run(&self, id: i64) -> Result<Run, SiteError> {
        Ok(self.run_row(id)?.run)
    }

    /// Write down what the schedules ask for now, one row for a client and month.
    fn reports_due(&self) {
        let now = self.clock.now();
        let new = self.db(|c| {
            let tx = c.unchecked_transaction()?;
            let all: Vec<(i64, Plan)> = tx
                .prepare_cached(&format!(
                    "SELECT {PLAN}, client_id FROM report_schedules WHERE on_since IS NOT NULL"
                ))?
                .query_map([], |r| Ok((r.get(7)?, plan(r)?)))?
                .collect::<Result<_, _>>()?;
            let mut new = 0;
            for (client, p) in all {
                let m = p.newest(&now);
                if p.on_since.is_none_or(|s| p.due(m, now.time_zone()) <= s)
                    || sites_of(&tx, client)?.is_empty()
                {
                    continue;
                }
                new += tx.execute(
                    "INSERT OR IGNORE INTO report_runs (client_id, month, state, goes) VALUES (?1, ?2, 'making', ?3)",
                    params![client, m.to_string(), p.send],
                )?;
            }
            tx.commit()?;
            Ok(new)
        });
        if new.is_ok_and(|n| n > 0) {
            self.reports_changed();
        }
    }

    /// Make what is due, and send what may go.
    pub async fn report_round(self: &Arc<Self>) {
        // A core without a window makes and sends nothing.
        if self.headless {
            return;
        }
        let unwritten = std::mem::take(&mut *self.reports.unwritten.lock().unwrap());
        for e in unwritten {
            let _ = self.run_ended(e);
        }
        // Before the first checks nobody knows which sites are well, or whether this computer is online.
        let early = self.starting.load(Ordering::SeqCst) > 0;
        if !early {
            self.reports_due();
        }
        let offline = self.is_offline();
        let Ok(making) = self.db(|c| runs(c, "r.state = 'making'", [])) else {
            return;
        };
        let mut set = tokio::task::JoinSet::new();
        for r in making {
            if early && r.goes == 1 {
                continue;
            }
            if offline {
                self.run_says(&r.run, OFFLINE);
                continue;
            }
            let core = self.clone();
            set.spawn(async move {
                let id = r.run.id;
                if let Some(_busy) = core.reports.take(id) {
                    let Ok(_turn) = core.reports.turns.acquire().await else {
                        return;
                    };
                    core.make_run(id).await;
                }
            });
        }
        while set.join_next().await.is_some() {}
        if early || offline {
            return;
        }
        let now = self.clock.now().timestamp().as_second();
        let which = "r.goes > 0 AND r.state IN ('ready', 'failed')";
        let Ok(waiting) = self.db(|c| runs(c, which, [])) else {
            return;
        };
        for r in waiting {
            if channels::is_due(r.run.next_at, now, LATEST) {
                let _ = self.send_run(r.run.id, None).await;
            }
        }
    }

    fn run_says(&self, r: &Run, message: &str) {
        if r.message != message {
            let _ = self.db(|c| {
                c.execute(
                    "UPDATE report_runs SET message = ?2 WHERE id = ?1 AND state = 'making'",
                    params![r.id, message],
                )
            });
            self.reports_changed();
        }
    }

    /// A backup or a restore that runs on one of the sites goes first.
    fn run_gives_way(&self, sites: &[Site]) -> Option<String> {
        let restores: HashSet<i64> = self
            .db(|c| {
                c.prepare_cached("SELECT site_id FROM restores WHERE state = 'running'")?
                    .query_map([], |r| r.get(0))?
                    .collect()
            })
            .unwrap_or_default();
        sites.iter().find_map(|s| {
            let what = if restores.contains(&s.id) {
                "restore"
            } else if self.backup_runs(s.id) {
                "backup"
            } else {
                return None;
            };
            Some(format!(
                "Waits until the {what} of {} is done.",
                tidy(&s.name, NAME)
            ))
        })
    }

    fn sites_for(&self, client: i64) -> Result<Vec<Site>, SiteError> {
        let all = self.sites()?;
        Ok(all
            .into_iter()
            .filter(|s| s.client_id == Some(client))
            .collect())
    }

    async fn make_run(self: &Arc<Self>, id: i64) {
        let Ok(row) = self.run_row(id) else { return };
        if row.run.state != "making" {
            return;
        }
        let sites = self.sites_for(row.run.client_id).unwrap_or_default();
        if let Some(why) = self.run_gives_way(&sites) {
            self.run_says(&row.run, &why);
            return;
        }
        self.run_says(&row.run, "");
        if let Err(e) = self.make_run_inner(&row).await {
            self.run_failed(id, &e);
        }
        self.reports_changed();
    }

    /// Its report couldn't be made.
    fn run_failed(&self, id: i64, why: &SiteError) {
        let now = self.clock.now().timestamp().as_second();
        let _ = self.db(|c| {
            c.execute(
                "UPDATE report_runs SET state = 'failed', goes = 0, message = ?2, wants_at = ?3
                 WHERE id = ?1 AND state = 'making'",
                params![id, why.to_string(), now],
            )
        });
    }

    async fn make_run_inner(self: &Arc<Self>, row: &Row) -> Result<(), SiteError> {
        let client = row.run.client_id;
        let zone = self.clock.now();
        let zone = zone.time_zone().iana_name().and_then(zone_in);
        let ask = ReportAsk {
            client_id: Some(client),
            month: row.run.month.clone(),
            zone: zone.unwrap_or_default(),
            ..Default::default()
        };
        let o = self.report_open(&ask, None, |_, _| {}).await?;
        let mut choices = o.choices.clone();
        let branding = o.branding.clone();
        let sites = self.sites_for(client)?;
        let holes = self.report_holes(client, &sites, &o.facts)?;
        let ids: Vec<i64> = sites.iter().map(|s| s.id).collect();
        let held = self.db(|c| self.run_held(c, row, &ids))?;
        let goes = row.goes == 1 && holes.is_empty() && held.is_none();
        // Nobody will read it before the client does, so it doesn't repeat last month's words.
        if goes && !self.report_next_is_for(client, &ask.month)? {
            choices.next.clear();
        }
        let why = held.filter(|_| row.goes == 1 && holes.is_empty());
        let put = Put {
            choices,
            branding,
            sites: ids,
            holes,
            goes,
            message: why.unwrap_or_default(),
        };
        self.run_put(row.run.id, o, put).await
    }

    /// Lay the report out, save it in the data folder, and let its run wait or go.
    async fn run_put(self: &Arc<Self>, id: i64, o: Opened, p: Put) -> Result<(), SiteError> {
        let core = self.clone();
        let put = move || {
            let root = core.reports_dir();
            let dir = root.join(o.ask.client_id.unwrap_or(0).to_string());
            let folder = |e: std::io::Error| plain(format!("Couldn't save the report: {e}"));
            paths::ensure_private_dir(&root).map_err(folder)?;
            paths::ensure_private_dir(&dir).map_err(folder)?;
            let made = core.report_make(&o, &p.choices, &p.branding, &dir)?;
            let sum = sha(&made.bytes);
            let pages = Pages {
                sha: sum.clone(),
                pages: made.pages,
                summary: made.summary,
            };
            let pages = serde_json::to_vec(&pages).expect("plain struct");
            let large = too_large(made.bytes.len() as u64);
            let now = core.clock.now().timestamp().as_second();
            let goes = p.goes && large.is_none();
            let saved = std::fs::write(pages_file(&dir, id), pages)
                .map_err(folder)
                .and_then(|()| {
                    core.db(|c| {
                        c.execute(
                            "UPDATE report_runs SET state = 'ready', goes = ?2, report_id = ?3, sha = ?4, sites = ?5,
                                 holes = ?6, message = ?7, made_at = ?8, wants_at = iif(?2, NULL, ?8), tries = 0, next_at = NULL
                             WHERE id = ?1 AND state = 'making'",
                            params![
                                id,
                                goes,
                                made.saved.id,
                                sum,
                                serde_json::json!(p.sites).to_string(),
                                serde_json::json!(p.holes).to_string(),
                                large.unwrap_or(p.message),
                                now
                            ],
                        )
                    })
                });
            // The client was deleted, or a person doesn't want it: no file for nobody.
            if !matches!(saved, Ok(1)) {
                let _ =
                    core.db(|c| c.execute("DELETE FROM reports WHERE id = ?1", [made.saved.id]));
                for f in [&made.saved.pdf, &made.saved.html] {
                    let _ = std::fs::remove_file(f);
                }
            }
            saved.map(drop)
        };
        tokio::task::spawn_blocking(put)
            .await
            .map_err(|e| plain(e.to_string()))?
    }

    fn reports_dir(&self) -> PathBuf {
        // Windows opens no file by its long name (\\?\C:\...), and these are opened by a person.
        let home = self.home.to_string_lossy();
        let home = home
            .strip_prefix(r"\\?\")
            .filter(|h| h.as_bytes().get(1) == Some(&b':'))
            .map_or_else(|| self.home.clone(), PathBuf::from);
        home.join("reports")
    }

    /// What the report can't say, or not for the whole month. A part a site never has is no hole.
    fn report_holes(
        &self,
        client: i64,
        sites: &[Site],
        f: &Facts,
    ) -> Result<Vec<String>, SiteError> {
        let month = f.month.name();
        let mut out: Vec<String> = vec![];
        for s in sites {
            let name = tidy(&s.name, NAME);
            if s.never_signed_in() || s.sign_in_again {
                out.push(format!("{name} needs you to sign in again."));
            } else if s.health == Health::Down {
                out.push(format!("{name} is down."));
            } else if s.health == Health::Warning {
                out.push(format!(
                    "{name} needs a look: {}",
                    tidy(&s.health_detail, 200)
                ));
            }
        }
        let troubled = out.clone();
        for m in words::misses(f) {
            // Said already, with what to do about it.
            if troubled
                .iter()
                .any(|t| t.starts_with(&format!("{} ", tidy(&m.site, NAME))))
            {
                continue;
            }
            let (name, why) = (tidy(&m.site, NAME), tidy(&m.why, 200));
            out.push(match &*m.what {
                "published" => format!("{name} couldn't be read: {why}"),
                what => format!("{name}: {what} couldn't be read. {why}"),
            });
        }
        for s in &f.sites {
            if s.posts.got().is_some_and(|p| p.more) {
                let name = tidy(&s.name, NAME);
                out.push(format!(
                    "{name}: not everything it published could be read."
                ));
            }
        }
        let halfway: Vec<i64> = self.db(|c| {
            c.prepare_cached(
                "SELECT site_id FROM restores WHERE ended_at IS NULL AND state <> 'ready'",
            )?
            .query_map([], |r| r.get(0))?
            .collect()
        })?;
        for s in sites {
            let name = tidy(&s.name, NAME);
            if halfway.contains(&s.id) {
                out.push(format!("A restore of {name} isn't finished."));
            }
            if s.added_at >= f.end {
                out.push(format!("{name} was added after {month}."));
                continue;
            }
            let (days, scans) = self.db(|c| {
                Ok((
                    history::days(c, s.id, &f.month.to_string())?,
                    history::scans(c, s.id, f.start, f.end)?.count,
                ))
            })?;
            let from = f.start.max(s.added_at);
            let mut at = from;
            let mut gap = 0;
            for d in &days {
                gap = gap.max(d.first_at - at);
                at = d.last_at;
            }
            gap = gap.max(f.end - at);
            if days.is_empty() {
                out.push(format!("{name} wasn't checked in {month}."));
            } else if gap > DAY {
                out.push(format!(
                    "{name} wasn't checked for {} in {month}.",
                    lasted(gap)
                ));
            }
            if scans == 0 {
                out.push(format!("{name} had no security scan in {month}."));
            }
        }
        let ids: Vec<i64> = sites.iter().map(|s| s.id).collect();
        let last = self.db(|c| Ok(plan_of(c, client)?.and_then(|p| p.reviewed)))?;
        if last.is_some_and(|r| r.sites != ids) || f.sites.len() != ids.len() {
            out.push("The sites changed since you last reviewed.".into());
        }
        Ok(out)
    }

    /// Why a run may not go out by the schedule now. `sites`: the ones in its report.
    fn run_held(
        &self,
        c: &Connection,
        row: &Row,
        sites: &[i64],
    ) -> rusqlite::Result<Option<String>> {
        let no = |s: &str| Ok(Some(s.to_string()));
        let Some(p) = plan_of(c, row.run.client_id)?.filter(|p| p.on_since.is_some()) else {
            return no("Its schedule is off.");
        };
        let Some(reviewed) = p.review(c)?.filter(|_| p.send) else {
            return no(LOOK_FIRST);
        };
        if account(c, p.channel)?.is_none_or(|a| !a.1) {
            return no(EMAIL_OFF);
        }
        if reviewed.sites != sites || sites_of(c, row.run.client_id)? != sites {
            return no("The sites changed since you last reviewed.");
        }
        if row.run.sent_at.is_some() || row.run.maybe_at.is_some() {
            return no("It was sent before.");
        }
        let later: bool = c.query_row(
            "SELECT EXISTS (SELECT 1 FROM report_runs WHERE client_id = ?1 AND month > ?2)",
            params![row.run.client_id, row.run.month],
            |r| r.get(0),
        )?;
        if later || row.run.month != month_before(&self.clock.now()).to_string() {
            return no("It isn't about last month any more.");
        }
        Ok(None)
    }

    /// Send a run's file: with `press` because a person pressed Send, without it by itself. Returns
    /// the run as it is after that.
    pub async fn send_run(
        self: &Arc<Self>,
        id: i64,
        press: Option<Press>,
    ) -> Result<Run, SiteError> {
        // Held before `sending` is saved: a core that is closing then doesn't begin one.
        let _work = self.working().await;
        let mut row = self.run_row(id)?;
        if press.is_some() {
            row.tries = 0;
        }
        let client = row.run.client_id;
        let by_person = press.is_some() || row.goes == 2;
        let (month, business) = (month_words(&row.run.month), self.business(client)?);
        let plan = self
            .db(|c| plan_of(c, client))?
            .ok_or_else(|| plain("This client has no schedule."))?;
        let mail = match (&press, &row.mail) {
            (Some(p), _) => {
                if p.sha != row.sha {
                    return Err(plain(
                        "The report was made again. Look at it before you send it.",
                    ));
                }
                if !p.again && (row.run.sent_at.is_some() || row.run.maybe_at.is_some()) {
                    return Err(plain("It was sent before, or may have been."));
                }
                checked(&p.mail)
            }
            (None, Some(m)) if by_person => Ok(m.clone()),
            (None, _) => plan.mail.filled(&row.run.client, &month, &business),
        };
        let mail = mail.and_then(|m| match m.to.is_empty() {
            true => Err(plain("Say who gets it.")),
            false => Ok(m),
        });
        let file = self.run_file(&row);
        let (mail, bytes) = match (mail, file) {
            (Ok(m), Ok(f)) => (m, f),
            (Err(e), _) | (_, Err(e)) => {
                self.run_waits(id, &e.to_string());
                return Err(e);
            }
        };
        let now = self.clock.now().timestamp().as_second();
        let json = serde_json::to_string(&mail).expect("plain struct");
        // Checked and taken in one go. Only one caller gets a row.
        let taken = self.db(|c| {
            let tx = c.unchecked_transaction()?;
            let plan = plan_of(&tx, client)?;
            let channel = plan.as_ref().and_then(|p| p.channel);
            let reviewed = plan.and_then(|p| p.reviewed).map(|r| r.who);
            let stops = match account(&tx, channel)? {
                None => Some(NO_EMAIL.to_string()),
                Some((_, false)) => Some(EMAIL_OFF.to_string()),
                Some(_) if by_person => None,
                Some(_) => match run_of(&tx, id)? {
                    // Saved with other people in it since the email was written.
                    _ if reviewed != who(&tx, channel, &mail)? => Some(LOOK_FIRST.into()),
                    Some(row) => self.run_held(&tx, &row, &row.sites)?,
                    None => Some(GONE.into()),
                },
            };
            if let Some(why) = stops {
                return Ok(Err(why));
            }
            let who = who(&tx, channel, &mail)?;
            // ?4: a person knows it was sent before. ?7: a person pressed.
            let n = tx.execute(
                "UPDATE report_runs SET state = 'sending', goes = ?5, mail = ?6, tried_at = ?3, message = '', next_at = NULL
                 WHERE id = ?1 AND sha = ?2 AND (?4 OR (sent_at IS NULL AND maybe_at IS NULL))
                   AND iif(?7, state IN ('ready', 'failed', 'unsure', 'sent'), state IN ('ready', 'failed') AND goes > 0)",
                params![
                    id,
                    row.sha,
                    now,
                    press.as_ref().is_some_and(|p| p.again),
                    if by_person { 2 } else { 1 },
                    json,
                    press.is_some()
                ],
            )?;
            let from = account(&tx, channel)?.map(|a| a.0.from);
            tx.commit()?;
            Ok(Ok((n == 1).then_some((channel, who, from))))
        })?;
        let (channel, who, from) = match taken {
            Ok(Some(t)) => t,
            Ok(None) => return Err(plain("It is on its way already.")),
            Err(why) => {
                self.run_waits(id, &why);
                return Err(plain(why));
            }
        };
        let _ = self.changed.send(Changed::Reports);
        let month_of = Month::parse(&row.run.month).unwrap_or_default();
        // The whole name reaches the client: a mail cuts it at 100 letters.
        let name: String = stem(&row.run.client, month_of);
        let name = match name.chars().count() {
            0..=90 => name,
            _ => stem("", month_of),
        };
        let letter = Letter {
            to: &mail.to,
            copy: from.as_deref().filter(|_| mail.copy),
            from: if business.is_empty() {
                from.as_deref().unwrap_or_default()
            } else {
                &business
            },
            subject: &mail.subject,
            text: &mail.message,
            files: vec![channels::File {
                name: format!("{name}.pdf"),
                mime: "application/pdf".into(),
                bytes,
            }],
        };
        let sent = match self.send_email(channel.unwrap_or(0), letter).await {
            Ok(sent) => sent,
            Err(e) => Mailed::Refused(e.to_string()),
        };
        let sent = match sent {
            Mailed::NoAnswer(why) => {
                let online = crate::monitor::any_answers(&self.http, &self.feeds.online).await;
                Mailed::NoAnswer(if online { why } else { OFFLINE.into() })
            }
            sent => sent,
        };
        let review = who.filter(|_| by_person).map(|who| Reviewed {
            who,
            sites: row.sites.clone(),
        });
        let at = self.clock.now();
        self.run_ended(Ended {
            row,
            mail,
            review,
            sent,
            at,
        })?;
        self.run(id)
    }

    /// Write down what became of an email and tell it. When that fails, each round tries again:
    /// until then the run says it is on its way, and nobody can send it a second time.
    fn run_ended(&self, e: Ended) -> Result<(), SiteError> {
        if let Err(why) = self.run_settle(&e) {
            self.reports.unwritten.lock().unwrap().push(e);
            return Err(why);
        }
        let month = month_words(&e.row.run.month);
        let what = format!(
            "Sent the {month} report to {}",
            tidy(&e.row.run.client, NAME)
        );
        let (outcome, detail) = match &e.sent {
            Mailed::Sent { refused } => (Outcome::Done, refused_words(refused)),
            Mailed::NotSent(why)
            | Mailed::Refused(why)
            | Mailed::NoAnswer(why)
            | Mailed::Unknown(why) => (Outcome::Failed, why.clone()),
        };
        self.record(Actor::Human, None, &what, outcome, &detail);
        self.reports_changed();
        Ok(())
    }

    fn run_settle(&self, e: &Ended) -> Result<(), SiteError> {
        let Ended {
            row,
            mail,
            review,
            sent,
            at: zoned,
        } = e;
        let id = row.run.id;
        let now = zoned.timestamp().as_second();
        // Sent before, or maybe: whatever happens now, a person decides.
        let once = row.run.sent_at.is_none() && row.run.maybe_at.is_none();
        self.db(|c| {
            let tx = c.unchecked_transaction()?;
            match sent {
                Mailed::Sent { refused } => {
                    let got: Vec<&str> = mail
                        .to
                        .iter()
                        .filter(|a| !refused.contains(a))
                        .map(String::as_str)
                        .collect();
                    let got = got.join(", ");
                    let n = tx.execute(
                        "UPDATE report_runs SET state = 'sent', goes = 0, sent_at = ?2, sent_to = ?3, message = ?4,
                             maybe_at = NULL, tries = 0 WHERE id = ?1 AND state = 'sending'",
                        params![id, now, got, refused_words(refused)],
                    )?;
                    if n > 0 {
                        tx.execute(
                            "UPDATE reports SET sent_at = ?2, sent_to = ?3 WHERE id = ?1",
                            params![row.run.report_id, now, got],
                        )?;
                    }
                    review_done(&tx, row.run.client_id, review.clone())?;
                }
                Mailed::NotSent(why) => {
                    let tries = row.tries + 1;
                    let next = match tries {
                        _ if !once => None,
                        1 => Some(now + 3600),
                        2 => Some(next_morning(zoned)),
                        _ => None,
                    };
                    tx.execute(
                        "UPDATE report_runs SET state = 'failed', message = ?2, tries = ?3, next_at = ?4,
                             goes = iif(?4 IS NULL, 0, goes), wants_at = iif(?4 IS NULL, ?5, wants_at)
                         WHERE id = ?1 AND state = 'sending'",
                        params![id, why, tries, next, now],
                    )?;
                }
                Mailed::Refused(why) => {
                    tx.execute(
                        "UPDATE report_runs SET state = 'failed', goes = 0, message = ?2, wants_at = ?3
                         WHERE id = ?1 AND state = 'sending'",
                        params![id, why, now],
                    )?;
                }
                // Nothing left this computer, so it doesn't count as a try.
                Mailed::NoAnswer(why) => {
                    tx.execute(
                        "UPDATE report_runs SET state = 'ready', message = ?2, goes = iif(?3, goes, 0),
                             wants_at = iif(?3, wants_at, ?4) WHERE id = ?1 AND state = 'sending'",
                        params![id, why, once, now],
                    )?;
                }
                Mailed::Unknown(why) => {
                    tx.execute(
                        "UPDATE report_runs SET state = 'unsure', goes = 0, message = ?2, maybe_at = ?3, wants_at = ?3
                         WHERE id = ?1 AND state = 'sending'",
                        params![id, format!("{why} Look in your Sent folder or ask the client."), now],
                    )?;
                }
            }
            tx.commit()
        })
    }

    /// It can't go now, and why: from here on it waits for a person.
    fn run_waits(&self, id: i64, why: &str) {
        let now = self.clock.now().timestamp().as_second();
        let n = self.db(|c| {
            c.execute(
                "UPDATE report_runs SET wants_at = iif(goes > 0, ?3, wants_at), goes = 0, next_at = NULL, message = ?2
                 WHERE id = ?1 AND state IN ('ready', 'failed')",
                params![id, why, now],
            )
        });
        if n.is_ok_and(|n| n > 0) {
            self.reports_changed();
        }
    }

    /// The PDF of a run, if it is still the one that was made.
    fn run_file(&self, row: &Row) -> Result<Vec<u8>, SiteError> {
        let path = row
            .pdf
            .as_deref()
            .ok_or_else(|| plain("There is no file yet. Make it again."))?;
        let bytes = std::fs::read(path).map_err(|_| plain(CHANGED))?;
        if row.sha.is_empty() || sha(&bytes) != row.sha {
            return Err(plain(CHANGED));
        }
        match too_large(bytes.len() as u64) {
            Some(why) => Err(plain(why)),
            None => Ok(bytes),
        }
    }

    /// The pages of the very file that will be sent, and the email it goes with.
    pub fn run_look(&self, id: i64) -> Result<Look, SiteError> {
        let row = self.run_row(id)?;
        let dir = self.reports_dir().join(row.run.client_id.to_string());
        let pages: Pages = std::fs::read(pages_file(&dir, id))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .filter(|p: &Pages| !row.sha.is_empty() && p.sha == row.sha)
            .ok_or_else(|| plain(CHANGED))?;
        let plan = self.db(|c| plan_of(c, row.run.client_id))?;
        let plan = plan.unwrap_or_else(|| Plan::new(""));
        let account = self.db(|c| account(c, plan.channel))?;
        let mail = match &row.mail {
            Some(m) => m.clone(),
            None => plan.mail.filled(
                &row.run.client,
                &month_words(&row.run.month),
                &self.business(row.run.client_id)?,
            )?,
        };
        let stops = match (&account, self.run_file(&row)) {
            (_, Err(e)) => Some(e.to_string()),
            (None, _) => Some(NO_EMAIL.into()),
            (Some((_, false)), _) => Some(EMAIL_OFF.into()),
            _ => None,
        };
        Ok(Look {
            run: row.run,
            pages: pages.pages,
            summary: pages.summary,
            sha: pages.sha,
            mail,
            from: account.map(|a| a.0.from),
            stops,
        })
    }

    /// Make the report of a month that is over, because a person asks for it.
    pub fn run_make(&self, client: i64, month: &str) -> Result<(), SiteError> {
        let m = Month::parse(month)
            .filter(|m| *m <= month_before(&self.clock.now()))
            .ok_or_else(|| plain("Pick a month that is over."))?;
        if self.sites_for(client)?.is_empty() {
            return Err(plain(
                "This client has no sites yet. Give them one on Clients.",
            ));
        }
        let had = self.db(|c| {
            if plan_of(c, client)?.is_none() {
                return Ok(Err(plain("Save the schedule first.")));
            }
            let n = c.execute(
                "INSERT OR IGNORE INTO report_runs (client_id, month, state) VALUES (?1, ?2, 'making')",
                params![client, m.to_string()],
            )?;
            if n > 0 {
                return Ok(Ok(None));
            }
            let id = c.query_row(
                "SELECT id FROM report_runs WHERE client_id = ?1 AND month = ?2",
                params![client, m.to_string()],
                |r| r.get::<_, i64>(0),
            )?;
            Ok(Ok(Some(id)))
        })??;
        if let Some(id) = had {
            return self.run_make_again(id);
        }
        self.reports.wake.notify_one();
        self.reports_changed();
        Ok(())
    }

    /// Read the sites and make the file once more. From here on it waits for a person.
    pub fn run_make_again(&self, id: i64) -> Result<(), SiteError> {
        if !self.run_begins(id)? {
            return Err(plain("It is being made or sent now."));
        }
        self.reports.wake.notify_one();
        self.reports_changed();
        Ok(())
    }

    fn run_begins(&self, id: i64) -> Result<bool, SiteError> {
        let n = self.db(|c| {
            c.execute(
                "UPDATE report_runs SET state = 'making', goes = 0, report_id = NULL, sha = '', holes = '[]',
                     mail = '', message = '', tries = 0, next_at = NULL
                 WHERE id = ?1 AND state NOT IN ('making', 'sending')",
                [id],
            )
        })?;
        Ok(n == 1)
    }

    /// A person changed the report itself: a new file, to look at before it is sent.
    pub async fn run_use(
        self: &Arc<Self>,
        id: i64,
        o: &Opened,
        choices: Choices,
        branding: Branding,
    ) -> Result<(), SiteError> {
        let row = self.run_row(id)?;
        let same = o.ask.client_id == Some(row.run.client_id)
            && o.ask.month == row.run.month
            && o.ask.site_ids.is_empty();
        if !same {
            return Err(plain("That is another client's or another month's report."));
        }
        let busy = || plain("It is being made or sent now.");
        let _busy = self.reports.take(id).ok_or_else(busy)?;
        let sites = self.sites_for(row.run.client_id)?;
        let holes = self.report_holes(row.run.client_id, &sites, &o.facts)?;
        let ids = sites.iter().map(|s| s.id).collect();
        if !self.run_begins(id)? {
            return Err(busy());
        }
        let put = Put {
            choices,
            branding,
            sites: ids,
            holes,
            goes: false,
            message: String::new(),
        };
        let made = self.run_put(id, o.clone(), put).await;
        if let Err(e) = &made {
            self.run_failed(id, e);
        }
        self.reports_changed();
        made
    }

    /// Don't send it, or with `undo` take that back.
    pub fn run_dismiss(&self, id: i64, undo: bool) -> Result<Run, SiteError> {
        let now = self.clock.now().timestamp().as_second();
        let n = self.db(|c| {
            if undo {
                return c.execute(
                    "UPDATE report_runs SET wants_at = ?2, state = CASE WHEN report_id IS NULL THEN 'making'
                         WHEN maybe_at IS NOT NULL THEN 'unsure' ELSE 'ready' END
                     WHERE id = ?1 AND state = 'dismissed'",
                    [id, now],
                );
            }
            c.execute(
                "UPDATE report_runs SET state = iif(sent_at IS NULL, 'dismissed', 'sent'), goes = 0, next_at = NULL
                 WHERE id = ?1 AND state IN ('making', 'ready', 'failed', 'unsure')",
                [id],
            )
        })?;
        if n == 0 {
            return Err(plain("It is on its way, or settled already."));
        }
        if undo {
            self.reports.wake.notify_one();
        }
        self.reports_changed();
        self.run(id)
    }

    /// A person knows that the client has it.
    pub fn run_mark_sent(&self, id: i64) -> Result<(), SiteError> {
        let row = self.run_row(id)?;
        let now = self.clock.now().timestamp().as_second();
        let n = self.db(|c| {
            let tx = c.unchecked_transaction()?;
            let plan = plan_of(&tx, row.run.client_id)?;
            let tried = row.mail.as_ref().filter(|_| row.run.maybe_at.is_some());
            let at = row.run.maybe_at.unwrap_or(now);
            let to = tried.map(|m| m.to.join(", ")).unwrap_or_default();
            let n = tx.execute(
                "UPDATE report_runs SET state = 'sent', goes = 0, next_at = NULL, message = '', sent_at = ?2, sent_to = ?3,
                     maybe_at = NULL WHERE id = ?1 AND report_id IS NOT NULL AND state IN ('ready', 'failed', 'unsure')",
                params![id, at, to],
            )?;
            if n > 0 {
                tx.execute(
                    "UPDATE reports SET sent_at = ?2, sent_to = ?3 WHERE id = ?1",
                    params![row.run.report_id, at, to],
                )?;
                // One that nobody pressed Send on wasn't looked at, so it is no review.
                if let (Some(p), Some(tried)) = (&plan, tried)
                    && let Some(who) = who(&tx, p.channel, tried)?
                {
                    let review = Reviewed { who, sites: row.sites.clone() };
                    review_done(&tx, row.run.client_id, Some(review))?;
                }
            }
            tx.commit()?;
            Ok(n)
        })?;
        if n == 0 {
            return Err(plain("It is on its way, or settled already."));
        }
        self.reports_changed();
        Ok(())
    }

    /// A copy of the PDF in `dir`, for a person to share another way.
    pub fn run_save(&self, id: i64, dir: &Path) -> Result<String, SiteError> {
        let row = self.run_row(id)?;
        let path = row.pdf.ok_or_else(|| plain(CHANGED))?;
        let bytes = std::fs::read(&path).map_err(|_| plain(CHANGED))?;
        let name = Path::new(&path)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let to = paths::save_new(dir, &name, &bytes)
            .map_err(|e| plain(format!("Couldn't save the report: {e}")))?;
        Ok(to.display().to_string())
    }
}

impl Mail {
    fn filled(&self, client: &str, month: &str, business: &str) -> Result<Mail, SiteError> {
        let client = tidy(client, 120);
        let fill = |t: &str| fill(t, &client, month, business);
        checked(&Mail {
            subject: fill(&self.subject)?,
            message: fill(&self.message)?.trim_end().into(),
            ..self.clone()
        })
    }
}

fn pages_file(dir: &Path, id: i64) -> PathBuf {
    dir.join(format!("pages-{id}.json"))
}

fn refused_words(refused: &[String]) -> String {
    if refused.is_empty() {
        return String::new();
    }
    format!("The mail server didn't take it for {}.", refused.join(", "))
}

/// The next time it is nine in the morning, at least an hour from now.
fn next_morning(now: &Zoned) -> i64 {
    let soon = now.timestamp().as_second() + 3600;
    let nine = |d: jiff::civil::Date| {
        d.at(MORNING, 0, 0, 0)
            .to_zoned(now.time_zone().clone())
            .map_or(soon, |z| z.timestamp().as_second())
    };
    let today = nine(now.date());
    if today >= soon {
        today
    } else {
        now.date().tomorrow().map_or(soon, nine)
    }
}

/// A person looked at a report and it went out. It counts for the schedule only when it went
/// where the schedule sends.
fn review_done(c: &Connection, client: i64, review: Option<Reviewed>) -> rusqlite::Result<()> {
    let (Some(r), Some(p)) = (review, plan_of(c, client)?) else {
        return Ok(());
    };
    if who(c, p.channel, &p.mail)?.as_ref() == Some(&r.who) {
        c.execute(
            "UPDATE report_schedules SET reviewed = ?2 WHERE client_id = ?1",
            params![client, serde_json::to_string(&r).expect("plain struct")],
        )?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "report_schedule_tests.rs"]
mod tests;
