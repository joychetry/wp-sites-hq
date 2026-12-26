// SPDX-License-Identifier: GPL-3.0-or-later
//! What is known about a client's sites for one month, before any of it is put in
//! words. The core fills this from its database and the sites; `words` reads it.

use serde::{Deserialize, Serialize};

use crate::doc::Logo;

/// A moment on the person's own clock.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub y: i32,
    pub m: u32,
    pub d: u32,
    pub h: u32,
    pub min: u32,
    /// The same in unix seconds, for how long things took.
    pub at: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Month {
    pub y: i32,
    pub m: u32,
}

const NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

impl Month {
    /// "2026-11".
    pub fn parse(s: &str) -> Option<Self> {
        let (y, m) = s.split_once('-')?;
        let ok = s.len() == 7 && s.bytes().all(|b| b.is_ascii_digit() || b == b'-');
        let (y, m) = (y.parse().ok()?, m.parse().ok()?);
        (ok && (2000..=2100).contains(&y) && (1..=12).contains(&m)).then_some(Self { y, m })
    }
    pub fn name(self) -> &'static str {
        NAMES[(self.m.clamp(1, 12) - 1) as usize]
    }
    pub fn days(self) -> u32 {
        match self.m {
            2 if self.y % 4 == 0 && (self.y % 100 != 0 || self.y % 400 == 0) => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        }
    }
    pub fn before(self) -> Self {
        self.plus(-1)
    }
    pub fn plus(self, n: i32) -> Self {
        let all = self.y * 12 + self.m as i32 - 1 + n;
        Self {
            y: all.div_euclid(12),
            m: all.rem_euclid(12) as u32 + 1,
        }
    }
    pub fn has(self, s: &Stamp) -> bool {
        (s.y, s.m) == (self.y, self.m)
    }
}

impl std::fmt::Display for Month {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{:04}-{:02}", self.y, self.m)
    }
}

/// One day's checks. A day without any isn't in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checked {
    pub day: u32,
    pub checks: i64,
    pub up: i64,
    /// Response times of the checks that found it up, added together, in milliseconds.
    pub ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outage {
    pub from: Stamp,
    /// `None`: it is still down.
    pub to: Option<Stamp>,
    /// Checks stopped while it was down, at `to`.
    pub cut: bool,
    pub why: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    WordPress,
    Plugin,
    Theme,
}

/// What came of a change, by the app's own record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fate {
    Done,
    /// It broke the site, so the version before was put back at once.
    PutBack,
    Failed,
    /// It ended badly, yet the site runs the new version.
    Unsure,
    /// A person put the version before back: `to` is that version.
    Restored,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Update {
    pub kind: Kind,
    pub id: String,
    pub name: String,
    pub from: Option<String>,
    pub to: Option<String>,
    pub on: Stamp,
    pub fate: Fate,
    /// An AI agent proposed it and a person confirmed it.
    pub by_ai: bool,
}

/// The WordPress update a site is offered.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    /// `None`: the site has none.
    pub version: Option<String>,
    /// How many known problems that version has; `None`: nobody could say.
    pub left: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    /// WordPress itself: one problem, however many the lists have for its version.
    #[serde(default)]
    pub wordpress: bool,
    /// For WordPress still open; `None`: the site can't say.
    #[serde(default)]
    pub offer: Option<Offer>,
    pub item: String,
    pub name: String,
    pub title: String,
    pub severity: Option<String>,
    pub installed: String,
    pub fixed_in: Option<String>,
    pub found: Stamp,
    /// It wasn't already there when the record began.
    pub is_new: bool,
    pub gone: Option<Stamp>,
    /// The version without it; `None` when it was removed.
    pub gone_to: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Security {
    pub scans: i64,
    pub first: Option<Stamp>,
    pub last: Option<Stamp>,
    /// Scans in which part of what the site runs got no answer.
    pub partial: i64,
    /// Scans by a version of the app that didn't compare WordPress itself.
    pub without_wordpress: i64,
    /// Things whose files differ from WordPress.org's copy, the last time that was
    /// compared. Never in the report: see `words::differs`.
    pub changed: Vec<String>,
    /// Problems the site had at some point in the month.
    pub problems: Vec<Problem>,
}

/// Something read from the site or a service while the report is made.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Read<T> {
    /// Not asked for; why, in a few words ("No shop").
    #[default]
    Off,
    Failed(String),
    Got(T),
}

impl<T> Read<T> {
    pub fn got(&self) -> Option<&T> {
        match self {
            Read::Got(t) => Some(t),
            _ => None,
        }
    }
    pub fn failed(&self) -> Option<&str> {
        match self {
            Read::Failed(why) => Some(why),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Post {
    pub y: i32,
    pub m: u32,
    pub d: u32,
    pub title: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Posts {
    pub list: Vec<Post>,
    /// The site has more, from earlier in the month, that weren't read.
    pub more: bool,
}

/// Amounts as the shop gave them: "8428.00".
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sales {
    pub currency: String,
    pub revenue: String,
    pub orders: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Store {
    pub now: Sales,
    /// The month before. `None`: it couldn't be read.
    pub before: Option<Sales>,
    /// While the report was made, not at the month's end.
    pub out_of_stock: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Query {
    pub words: String,
    pub clicks: i64,
    pub position: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Search {
    pub clicks: i64,
    pub shown: i64,
    pub before: Option<i64>,
    pub top: Vec<Query>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Site {
    pub name: String,
    pub url: String,
    pub wordpress: Option<String>,
    pub php: Option<String>,
    /// When it was added to the app: nothing is known from before.
    pub added: Stamp,
    pub days: Vec<Checked>,
    pub days_before: Vec<Checked>,
    /// Oldest first; the ones that touch the month.
    pub outages: Vec<Outage>,
    /// Oldest first.
    pub updates: Vec<Update>,
    pub updates_before: i64,
    pub security: Security,
    pub security_before: Security,
    pub posts: Read<Posts>,
    pub store: Read<Store>,
    pub search: Read<Search>,
    /// Clicks AgentedSEO counted in the 30 days before the report was made. It can't
    /// say what a month had.
    pub seo_clicks: Option<i64>,
    /// Google's phone score, when it was measured in the month.
    pub phone: Option<(u8, Stamp)>,
}

/// Everything known about the sites of one report. Read once; the words around it can
/// change as often as somebody types.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Facts {
    /// Empty for a report on picked sites.
    pub client: String,
    pub month: Month,
    pub made: Stamp,
    /// When the month starts and ends, in unix seconds.
    pub start: i64,
    pub end: i64,
    /// "Europe/London", as the computer calls its time zone, or "UTC+1".
    pub zone: String,
    /// Minutes between checks of a home page.
    pub every: i64,
    pub sites: Vec<Site>,
}

impl Facts {
    /// The last day of the month the report can speak for: the month may not be over.
    pub fn last_day(&self) -> u32 {
        if self.month.has(&self.made) {
            self.made.d
        } else {
            self.month.days()
        }
    }
    /// How often a site is checked in a whole day.
    pub fn day_of_checks(&self) -> i64 {
        1440 / self.every.max(1)
    }
    pub fn so_far(&self) -> bool {
        self.month.has(&self.made)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Suggestion {
    pub title: String,
    pub why: String,
}

/// What a person chose to put in, and the words they wrote.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choices {
    /// Parts left out: figures, note, next, or one of [`PARTS`].
    pub off: Vec<String>,
    /// The order of [`PARTS`]; the ones it doesn't name follow in their usual order.
    pub order: Vec<String>,
    pub note: String,
    pub next: Vec<Suggestion>,
    pub letter: bool,
}

/// The parts of a site, in their usual order.
pub const PARTS: [&str; 7] = [
    "uptime",
    "speed",
    "updates",
    "security",
    "published",
    "store",
    "search",
];

impl Choices {
    pub fn on(&self, part: &str) -> bool {
        !self.off.iter().any(|p| p == part)
    }
    /// Every part once, in the chosen order.
    pub fn ordered(&self) -> Vec<&'static str> {
        let mut out: Vec<&'static str> = vec![];
        let chosen = self.order.iter().map(String::as_str);
        for p in chosen.chain(PARTS) {
            if let Some(p) = PARTS.iter().find(|x| **x == p)
                && !out.contains(p)
            {
                out.push(p);
            }
        }
        out
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Branding {
    pub name: String,
    /// At the foot of every page, and under Questions.
    pub contact: String,
    pub accent: String,
    pub white_label: bool,
    pub logo: Option<Logo>,
}
