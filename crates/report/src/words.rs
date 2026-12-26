// SPDX-License-Identifier: GPL-3.0-or-later
//! Facts to sentences. Every figure here comes from the facts, and what wasn't measured,
//! couldn't be read or doesn't cover the month is said to be so.

use crate::doc::{
    Brand, Cell, Day, Doc, Figure, Glance, Part, Rich, Section, SiteDoc, Table, Value, bold, soft,
    text,
};
use crate::facts::{
    Branding, Checked, Choices, Facts, Fate, Kind, Outage, Problem, Read, Sales, Security, Site,
    Stamp, Store, Update,
};
use crate::{money, tidy};

/// Over this many sites: a table of all of them first, and no new page for each.
const MANY: usize = 6;
/// Rows a table lists before it says how many more there are.
const ROWS: usize = 30;
const OUTAGES: usize = 12;
/// A chart of fewer days says nothing.
const CHART: usize = 7;

pub(crate) fn int(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::from(if n < 0 { "−" } else { "" });
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn word(n: usize) -> String {
    const WORDS: [&str; 10] = [
        "no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
    ];
    WORDS
        .get(n)
        .map_or_else(|| int(n as i64), |w| (*w).to_string())
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

fn many(n: usize, one: &str) -> String {
    format!("{} {one}{}", int(n as i64), if n == 1 { "" } else { "s" })
}

/// "once", "twice", "3 times".
fn times(n: i64) -> String {
    match n {
        1 => "once".into(),
        2 => "twice".into(),
        n => format!("{} times", int(n)),
    }
}

/// "both" or "all", for more than one.
fn every(n: usize) -> &'static str {
    if n == 2 { "both" } else { "all" }
}

fn list(a: &[String]) -> String {
    match a {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Rounded down, so a month with a failed check never reads 100%, and one with a good
/// check never 0%.
pub(crate) fn percent(ok: i64, all: i64) -> String {
    match ok {
        _ if ok == all => "100%".into(),
        0 => "0%".into(),
        _ => match ok * 10_000 / all {
            0 => "under 0.01%".into(),
            p => format!("{}.{:02}%", p / 100, p % 100),
        },
    }
}

fn seconds(ms: f64) -> String {
    format!("{:.2} s", ms / 1000.0)
}

/// "25 minutes", "4 h 15 min", "3 days 2 h".
fn long(secs: i64) -> String {
    let m = ((secs + 30) / 60).max(1);
    let (d, h) = (m / 1440, m / 60);
    if m < 60 {
        many(m as usize, "minute")
    } else if d >= 2 {
        let h = (m % 1440) / 60;
        if h == 0 {
            many(d as usize, "day")
        } else {
            format!("{d} days {h}\u{a0}h")
        }
    } else if m % 60 == 0 {
        many(h as usize, "hour")
    } else {
        format!("{h}\u{a0}h {}\u{a0}min", m % 60)
    }
}

fn clock(s: &Stamp) -> String {
    format!("{:02}:{:02}", s.h, s.min)
}

/// Days since 1970 (Howard Hinnant's days_from_civil), for weekdays and gaps.
fn day_number(y: i32, m: u32, d: u32) -> i64 {
    let y = i64::from(if m <= 2 { y - 1 } else { y });
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((i64::from(m) + 9) % 12) + 2) / 5 + i64::from(d) - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// How much of a month was measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cover {
    None,
    Full,
    /// Every day from this one on.
    Since(u32),
    /// So many days, with gaps.
    Some(usize),
}

/// `last` is the last day to expect; `open` when that day isn't over.
fn cover(days: &[Checked], last: u32, open: bool) -> Cover {
    let Some(first) = days.first().map(|d| d.day) else {
        return Cover::None;
    };
    let n = days.len() as u32;
    let end = days.last().map_or(0, |d| d.day);
    if n == end - first + 1 && (end == last || (open && end + 1 == last)) {
        if first == 1 {
            Cover::Full
        } else {
            Cover::Since(first)
        }
    } else {
        Cover::Some(days.len())
    }
}

fn totals(days: &[Checked]) -> (i64, i64) {
    days.iter()
        .fold((0, 0), |(c, u), d| (c + d.checks, u + d.up))
}

/// The average of each day's average: a day with more checks doesn't count for more.
fn speed(days: &[Checked]) -> Option<f64> {
    let a: Vec<f64> = daily(days).iter().map(|d| d.1).collect();
    (!a.is_empty()).then(|| a.iter().sum::<f64>() / a.len() as f64)
}

fn daily(days: &[Checked]) -> Vec<(u32, f64)> {
    days.iter()
        .filter(|d| d.up > 0)
        .map(|d| (d.day, d.ms as f64 / d.up as f64))
        .collect()
}

fn mean(a: impl Iterator<Item = f64>) -> Option<f64> {
    let a: Vec<f64> = a.collect();
    (!a.is_empty()).then(|| a.iter().sum::<f64>() / a.len() as f64)
}

/// A site's updates by what is true now, not by what was tried.
struct Work<'a> {
    good: Vec<&'a Update>,
    /// Tried and not in place: put back at once, put back later, or never finished.
    /// With how many times it was tried, and a later update that worked.
    bad: Vec<(&'a Update, Bad<'a>, usize, Option<&'a Update>)>,
}

#[derive(Clone, Copy, PartialEq)]
enum Bad<'a> {
    PutBack,
    Failed,
    /// In place, but it didn't end as it should.
    Unsure,
    /// Undone by a person: the update it undid, when that was this month.
    Undone(Option<&'a Update>),
}

fn work(updates: &[Update]) -> Work<'_> {
    let mut good: Vec<&Update> = vec![];
    let mut bad: Vec<(&Update, Bad, usize, Option<&Update>)> = vec![];
    for u in updates {
        let same = |o: &Update| o.kind == u.kind && o.id == u.id;
        match u.fate {
            Fate::Done => {
                // It went in after all, so an earlier try that didn't is not worth a word.
                bad.retain(|(b, how, ..)| !(same(b) && matches!(how, Bad::Failed | Bad::Unsure)));
                for b in bad.iter_mut().filter(|b| same(b.0)) {
                    b.3 = Some(u);
                }
                good.push(u);
            }
            Fate::Restored => {
                let undid = good.iter().rposition(|o| same(o)).map(|i| good.remove(i));
                bad.push((u, Bad::Undone(undid), 1, None));
            }
            Fate::PutBack | Fate::Failed | Fate::Unsure => {
                let how = match u.fate {
                    Fate::PutBack => Bad::PutBack,
                    Fate::Failed => Bad::Failed,
                    _ => Bad::Unsure,
                };
                if let Some(b) = bad
                    .iter_mut()
                    .find(|b| same(b.0) && b.1 == how && b.0.to == u.to)
                {
                    (b.0, b.2) = (u, b.2 + 1);
                } else {
                    bad.push((u, how, 1, None));
                }
            }
        }
    }
    Work { good, bad }
}

fn open(p: &Problem) -> bool {
    p.gone.is_none()
}

struct Writer<'a> {
    f: &'a Facts,
    c: &'a Choices,
    b: &'a Branding,
    /// "November" and "October".
    month: &'static str,
    prev: &'static str,
}

fn section(title: &str, parts: Vec<Part>) -> Section {
    let mut groups: Vec<Vec<Part>> = vec![];
    for p in parts {
        match groups.last_mut() {
            // The first sentence stays with what it is about.
            Some(g) if groups_with(g, &p) => g.push(p),
            _ => groups.push(vec![p]),
        }
    }
    Section {
        title: title.into(),
        groups,
        ..Default::default()
    }
}

fn groups_with(g: &[Part], p: &Part) -> bool {
    matches!(g, [Part::Say { .. }]) && matches!(p, Part::Problem { .. } | Part::Words { .. })
}

fn say(runs: Rich) -> Part {
    Part::Say { runs }
}
fn words(s: impl Into<String>) -> Part {
    Part::Words {
        runs: vec![text(s)],
    }
}
fn table(kind: &str, head: &[&str], rows: Vec<Vec<Cell>>) -> Option<Table> {
    Some(Table {
        kind: kind.into(),
        head: head.iter().map(|h| h.to_string()).collect(),
        rows,
    })
}
fn cell(t: impl Into<String>) -> Cell {
    Cell::of(text(t))
}
fn small(r: crate::doc::Run, small: String) -> Cell {
    Cell::Text {
        runs: vec![r],
        small,
        mark: String::new(),
    }
}
fn marked(r: crate::doc::Run, mark: &str) -> Cell {
    Cell::Text {
        runs: vec![r],
        small: String::new(),
        mark: mark.into(),
    }
}

/// An address as people write it.
fn bare(url: &str) -> String {
    tidy::line(
        url.trim_start_matches("https://")
            .trim_start_matches("http://")
            .trim_end_matches('/'),
    )
}

impl Writer<'_> {
    fn on(&self, s: &Stamp) -> String {
        let month = crate::facts::Month { y: s.y, m: s.m }.name();
        if s.y == self.f.month.y {
            format!("{} {month}", s.d)
        } else {
            format!("{} {month} {}", s.d, s.y)
        }
    }
    /// "10 November", for a day of the report's month.
    fn day(&self, d: u32) -> String {
        format!("{d}\u{a0}{}", self.month)
    }
    fn weekday(&self, y: i32, m: u32, d: u32) -> String {
        const WD: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
        let short = &crate::facts::Month { y, m }.name()[..3];
        let wd = WD[day_number(y, m, d).rem_euclid(7) as usize];
        format!("{wd} {d} {short}")
    }
    fn when(&self) -> String {
        if self.f.so_far() {
            format!("in {} so far", self.month)
        } else {
            format!("in {}", self.month)
        }
    }
    fn cover(&self, s: &Site) -> Cover {
        cover(&s.days, self.f.last_day(), self.f.so_far())
    }
    fn cover_before(&self, s: &Site) -> Cover {
        let days = self.enough(&s.days_before);
        cover(days, self.f.month.before().days(), false)
    }
    /// A percentage or an average of less than a day of checks says nothing.
    fn few(&self, days: &[Checked]) -> bool {
        totals(days).0 < self.f.day_of_checks()
    }
    /// The days to make a percentage or an average of: none when they are too few.
    fn enough<'a>(&self, days: &'a [Checked]) -> &'a [Checked] {
        if self.few(days) { &[] } else { days }
    }
    /// The day checks of a site began, when that is why there are few of them.
    fn began(&self, s: &Site) -> Option<String> {
        let end = self.f.made.at.min(self.f.end);
        let first = s.days.first().filter(|_| self.f.month.has(&s.added));
        let on = Stamp {
            d: first.map_or(s.added.d, |f| f.day),
            ..s.added
        };
        (end - s.added.at < 2 * 86_400).then(|| self.on(&on))
    }
    /// Why there is no `figure` ("an uptime figure") of sites that were checked.
    fn too_few(&self, sites: &[&Site], who: &str, figure: &str) -> String {
        let began: Vec<_> = sites.iter().map(|s| self.began(s)).collect();
        match &began[0] {
            Some(d) if began.iter().all(|b| *b == began[0]) => {
                format!("We started checking {who} on {d}, too recently for {figure}.")
            }
            _ => format!(
                "We made too few checks of {who} {} for {figure}.",
                self.when()
            ),
        }
    }
    /// What the few checks of these sites did show. Outages are told on their own.
    fn seen(&self, sites: &[&Site]) -> String {
        let (checks, up) = sites.iter().fold((0, 0), |(c, u), s| {
            let t = totals(&s.days);
            (c + t.0, u + t.1)
        });
        let was = if sites.len() == 1 {
            "It was"
        } else {
            "They were"
        };
        let far = if self.f.so_far() { " so far" } else { "" };
        if up == 0 {
            format!(" {was} down at every check{far}.")
        } else if sites.iter().any(|s| !s.outages.is_empty()) {
            String::new()
        } else if up == checks {
            format!(" {was} up at every check{far}.")
        } else {
            format!(
                " {was} down at {} of the {} checks{far}.",
                int(checks - up),
                int(checks)
            )
        }
    }
    /// In place of a figure these sites have too few checks for, or none.
    fn no_figure(&self, sites: &[Site]) -> &'static str {
        let mut seen = sites.iter().filter(|s| !s.days.is_empty()).peekable();
        if seen.peek().is_none() {
            "Not measured"
        } else if seen.all(|s| self.began(s).is_some()) {
            "Too early to say"
        } else {
            "Too few checks to say"
        }
    }
    /// "in October", or how much of October a figure is about.
    fn before_span(&self, c: Cover) -> String {
        match c {
            Cover::Full | Cover::None => format!("in {}", self.prev),
            Cover::Since(d) => format!("since {d} {}", self.prev),
            Cover::Some(n) => format!("on {} of {}", many(n, "day"), self.prev),
        }
    }
    /// The part of an outage inside the month, in seconds.
    fn inside(&self, o: &Outage) -> i64 {
        let to = o.to.map_or(self.f.made.at, |t| t.at).min(self.f.end);
        (to - o.from.at.max(self.f.start)).max(0)
    }

    // ---- The first page

    fn summary(&self) -> Vec<Rich> {
        let sites = &self.f.sites;
        let two = sites.len() > 1;
        let mut lines: Vec<Rich> = vec![];
        for s in sites {
            if let Some(o) = s.outages.iter().find(|o| o.to.is_none()) {
                let who = if two { s.name.as_str() } else { "The site" };
                lines.push(vec![
                    bold(format!(
                        "{who} was still down when we made this report on {}.",
                        self.on(&self.f.made)
                    )),
                    text(format!(
                        " It went down on {} at {}.",
                        self.on(&o.from),
                        clock(&o.from)
                    )),
                ]);
            }
        }
        let all: Vec<(&Site, &Problem)> = sites
            .iter()
            .flat_map(|s| s.security.problems.iter().map(move |p| (s, p)))
            .collect();
        let opened: Vec<_> = all.iter().filter(|(_, p)| open(p)).collect();
        if let [(s, p), ..] = opened[..] {
            let n = opened.len();
            let mut names: Vec<String> = vec![];
            for (_, p) in &opened {
                if !names.contains(&p.name) {
                    names.push(p.name.clone());
                }
            }
            let place = if n == 1 {
                let on = if two {
                    format!(" on {}", s.name)
                } else {
                    String::new()
                };
                let fix = match (&p.offer, &p.fixed_in) {
                    (None, _) if p.wordpress => String::new(),
                    (Some(o), _) => match &o.version {
                        Some(v) => format!("We suggest updating to {v}."),
                        None => "No update is offered yet.".into(),
                    },
                    (_, Some(v)) => format!("Version {v} fixes it."),
                    _ => "No fixed version is listed yet.".into(),
                };
                format!(" It is in {}{on}. {fix}", p.name).trim_end().into()
            } else if names.len() <= 4 {
                format!(" They are in {}.", list(&names))
            } else {
                format!(
                    " They are in {} plugins, themes or WordPress versions.",
                    names.len()
                )
            };
            lines.push(vec![
                bold(format!(
                    "{} security problem{} still open.",
                    cap(&word(n)),
                    if n == 1 { " is" } else { "s are" }
                )),
                text(place),
            ]);
        }
        lines.push(vec![text(self.uptime_line())]);
        lines.extend(self.updates_line().map(|l| vec![text(l)]));
        lines.extend(self.security_line(&all).map(|l| vec![text(l)]));
        if self.c.on("store") {
            let shops: Vec<_> = sites
                .iter()
                .filter_map(|s| Some((s, s.store.got()?)))
                .collect();
            for (s, st) in &shops {
                let who = if shops.len() == 1 {
                    "The shop"
                } else {
                    s.name.as_str()
                };
                lines.extend(self.sales_line(who, st).map(|l| vec![text(l)]));
            }
        }
        lines.truncate(5);
        lines
    }

    fn uptime_line(&self) -> String {
        let sites = &self.f.sites;
        let two = sites.len() > 1;
        let seen: Vec<&Site> = sites.iter().filter(|s| !s.days.is_empty()).collect();
        if seen.is_empty() {
            return format!(
                "We have no checks of {} {}, so this report can't say how long {} up.",
                if two { "these sites" } else { "the site" },
                self.when(),
                if two { "they were" } else { "it was" }
            );
        }
        let (early, full): (Vec<&Site>, Vec<&Site>) = seen.iter().partition(|s| self.few(&s.days));
        let covers: Vec<Cover> = full.iter().map(|s| self.cover(s)).collect();
        let mut line = String::new();
        if !full.is_empty() {
            let (checks, up) = full.iter().fold((0, 0), |(c, u), s| {
                let t = totals(&s.days);
                (c + t.0, u + t.1)
            });
            let who = match (full.len(), sites.len()) {
                (_, 1) => "The site was".into(),
                (2, 2) => "Both sites were".into(),
                (a, b) if a == b => format!("All {b} sites were"),
                (1, _) => format!("{} was", full[0].name),
                (a, b) => format!("{} of the {b} sites were", cap(&word(a))),
            };
            let since = match covers[0] {
                Cover::Since(d) if covers.iter().all(|c| *c == covers[0]) => {
                    format!("since {}", self.day(d))
                }
                _ => self.when(),
            };
            line = if up == 0 {
                format!(
                    "{who} down at every one of the {} checks we made {since}.",
                    int(checks)
                )
            } else {
                format!(
                    "{who} up for {} of the {} checks we made {since}.",
                    percent(up, checks),
                    int(checks)
                )
            };
        }
        if !early.is_empty() {
            let names = || early.iter().map(|s| s.name.clone()).collect::<Vec<_>>();
            let who = match (early.len(), sites.len()) {
                (_, 1) => "the site".into(),
                (2, 2) => "both sites".into(),
                (a, b) if a == b => format!("all {b} sites"),
                (a, _) if a <= 3 => list(&names()),
                (a, b) => format!("{} of the {b} sites", word(a)),
            };
            if !line.is_empty() {
                line.push(' ');
            }
            line += &self.too_few(&early, &who, "an uptime figure");
            line += &self.seen(&early);
        }
        if seen.len() < sites.len() {
            line += &format!(
                " We have no checks of {}.",
                if sites.len() - seen.len() == 1 {
                    "the other one"
                } else {
                    "the others"
                }
            );
        }
        let out: Vec<&Outage> = sites.iter().flat_map(|s| &s.outages).collect();
        if seen.iter().any(|s| totals(&s.days).1 > 0) && !out.is_empty() {
            let total: i64 = out.iter().map(|o| self.inside(o)).sum();
            let unsure = out.iter().any(|o| o.cut || o.to.is_none());
            let hit: Vec<&Site> = sites.iter().filter(|s| !s.outages.is_empty()).collect();
            let short = out.iter().all(|o| self.inside(o) < 3570) && !unsure;
            line +=
                &if two && sites.len() < 4 && short && sites.iter().all(|s| s.outages.len() == 1) {
                    let long: Vec<String> = out.iter().map(|o| long(self.inside(o))).collect();
                    if long.iter().all(|l| *l == long[0]) {
                        format!(" Each was down once, for {}.", long[0])
                    } else {
                        // "25 and 40 minutes".
                        let mins: Vec<String> = long
                            .iter()
                            .map(|l| l.split(' ').next().unwrap_or(l).into())
                            .collect();
                        format!(" Each was down once, for {} minutes.", list(&mins))
                    }
                } else {
                    let who = if hit.len() > 1 && sites.len() > MANY {
                        format!("{} of them went down", cap(&word(hit.len())))
                    } else {
                        let who = if !two {
                            "It was".into()
                        } else if hit.len() == 1 {
                            format!("{} was", hit[0].name)
                        } else {
                            "They were".to_string()
                        };
                        format!("{who} down {}", times(out.len() as i64))
                    };
                    format!(
                        " {who}, for {}{}{}.",
                        if unsure { "at least " } else { "" },
                        long(total),
                        if out.len() > 1 { " in all" } else { "" }
                    )
                };
        }
        // Checks only run while the app does: with days missing, the share is of less.
        let last = self.f.last_day();
        let gaps: Vec<usize> = covers
            .iter()
            .filter_map(|c| match c {
                Cover::Some(n) if (*n as u32) * 10 < last * 9 => Some(*n),
                _ => None,
            })
            .collect();
        if let [n, ..] = gaps[..] {
            line += &if gaps.len() == covers.len() && gaps.iter().all(|g| *g == n) {
                format!(" We could check on {n} of the {last} days.")
            } else {
                " We couldn't check every site on every day.".into()
            };
        }
        line
    }

    fn updates_line(&self) -> Option<String> {
        let works: Vec<Work> = self.f.sites.iter().map(|s| work(&s.updates)).collect();
        let good: usize = works.iter().map(|w| w.good.len()).sum();
        let count = |is: fn(&Bad) -> bool| -> usize {
            works
                .iter()
                .flat_map(|w| &w.bad)
                .filter(|b| is(&b.1))
                .count()
        };
        let back = count(|b| *b == Bad::PutBack);
        let failed = count(|b| *b == Bad::Failed);
        let undone = count(|b| matches!(b, Bad::Undone(Some(_))));
        let unsure = count(|b| *b == Bad::Unsure);
        let bad = back + failed + undone + unsure;
        let s = |n: usize| if n == 1 { "" } else { "s" };
        if good == 0 {
            return (bad > 0).then(|| {
                format!("We tried {} update{}. ", word(bad), s(bad))
                    + &if back == bad {
                        format!(
                            "{} failed, and we put the old version{} back.",
                            match bad {
                                1 => "It",
                                2 => "Both",
                                _ => "All of them",
                            },
                            s(bad)
                        )
                    } else if unsure > 0 {
                        "Not all of it went well.".into()
                    } else if bad == 1 {
                        "It isn't in place now.".to_string()
                    } else if bad == 2 {
                        "Neither is in place now.".into()
                    } else {
                        "None of them is in place now.".into()
                    }
            });
        }
        let mut line = format!("We made {}", many(good, "update"));
        if bad == 0 {
            line += match good {
                1 => ", and it worked.",
                2 => ", and both worked.",
                _ => ", and every one of them worked.",
            };
            return Some(line);
        }
        line.push('.');
        if back > 0 {
            line += &format!(
                " {} more failed, and we put the old version{} back.",
                cap(&word(back)),
                s(back)
            );
        }
        if undone > 0 {
            line += &format!(
                " {} more went in, and we later put the old version{} back.",
                cap(&word(undone)),
                s(undone)
            );
        }
        if failed > 0 {
            line += &format!(" {} more didn't go in.", cap(&word(failed)));
        }
        if unsure > 0 {
            line += &format!(
                " {} more {} in place, but didn't end cleanly.",
                cap(&word(unsure)),
                if unsure == 1 { "is" } else { "are" }
            );
        }
        Some(line)
    }

    /// Whether a site's scans answered for everything at least once.
    fn scanned(s: &Security) -> bool {
        s.scans > s.partial
    }

    /// Said after "None found": WordPress itself wasn't in every check of these sites.
    fn without<'b>(all: impl IntoIterator<Item = &'b Security>) -> &'static str {
        if all.into_iter().any(|s| s.without_wordpress > 0) {
            " in plugins and themes"
        } else {
            ""
        }
    }

    fn is_new(&self, p: &Problem) -> bool {
        p.is_new && p.found.at >= self.f.start
    }

    fn security_line(&self, all: &[(&Site, &Problem)]) -> Option<String> {
        let sites = &self.f.sites;
        if all.is_empty() {
            let clear = sites.iter().filter(|s| Self::scanned(&s.security)).count();
            let none = format!(
                "We found no known security problems{}",
                Self::without(sites.iter().map(|s| &s.security))
            );
            return match clear {
                0 => None,
                n if n == sites.len() => Some(format!("{none}.")),
                1 => Some(format!("{none} on the one site we checked.")),
                n => Some(format!("{none} on the {} sites we checked.", word(n))),
            };
        }
        let fixed: Vec<_> = all.iter().filter(|(_, p)| !open(p)).collect();
        let new = fixed.iter().filter(|(_, p)| self.is_new(p)).count();
        let old = fixed.len() - new;
        let any_open = fixed.len() < all.len();
        let s = |n: usize| if n == 1 { "" } else { "s" };
        let mut line = match new {
            0 => String::new(),
            n if any_open => format!(
                "We also found and fixed {} other security problem{}.",
                word(n),
                s(n)
            ),
            n => format!(
                "We found {} security problem{}. {} fixed.",
                word(n),
                s(n),
                match n {
                    1 => "It is",
                    2 => "Both are",
                    _ => "All are",
                }
            ),
        };
        if old > 0 {
            line += &format!(
                "{}{} security problem{} from before {} {} now fixed.",
                if line.is_empty() { "" } else { " " },
                cap(&word(old)),
                s(old),
                self.month,
                if old == 1 { "is" } else { "are" }
            );
        }
        (!line.is_empty()).then_some(line)
    }

    fn sales_line(&self, who: &str, s: &Store) -> Option<String> {
        let (now, before) = self.sales(s)?;
        let c = &s.now.currency;
        if s.now.orders == 0 {
            return Some(format!("{who} took no paid orders {}.", self.when()));
        }
        let took = format!(
            "{who} took {} from {}",
            money::show(now, c),
            many(s.now.orders as usize, "paid order")
        );
        Some(match before {
            Some(b) if now == b => format!("{took}, the same as in {}.", self.prev),
            Some(b) => format!(
                "{took}, {} from {} in {}.",
                if now > b { "up" } else { "down" },
                money::show(b, c),
                self.prev
            ),
            None => format!("{took} {}.", self.when()),
        })
    }

    /// What it took, and the month before when the two can be compared: the same
    /// currency, and a month that is over.
    fn sales(&self, s: &Store) -> Option<(i64, Option<i64>)> {
        let amount = |x: &Sales| money::parse(&x.revenue, &x.currency);
        let before = s
            .before
            .as_ref()
            .filter(|b| b.currency == s.now.currency && !self.f.so_far())
            .and_then(amount);
        Some((amount(&s.now)?, before))
    }

    fn figures(&self) -> Vec<Figure> {
        let sites = &self.f.sites;
        let big = |t: String| vec![Value { t, big: true }];
        let little = |t: &str| Value {
            t: t.into(),
            big: false,
        };
        let row = |name: &str, value, before| Figure {
            name: name.into(),
            value,
            before,
        };
        let not = |what: &str| format!("{what} in {}", self.prev);

        // A month before is only compared when every site was measured in it.
        let covers: Vec<Cover> = sites.iter().map(|s| self.cover_before(s)).collect();
        let before = if covers.contains(&Cover::None) {
            None
        } else if covers.iter().all(|c| *c == covers[0]) {
            Some(self.before_span(covers[0]))
        } else {
            Some(format!("on the days we checked in {}", self.prev))
        };
        let some = covers.iter().any(|c| *c != Cover::None);
        let unmeasured = || {
            if some {
                format!("Not every site was measured in {}", self.prev)
            } else if sites.iter().any(|s| !s.days_before.is_empty()) {
                not("Too few checks")
            } else {
                not("Not measured")
            }
        };
        let add = |f: fn(&Site) -> &Vec<Checked>| {
            sites.iter().fold((0, 0), |(c, u), s| {
                let t = totals(self.enough(f(s)));
                (c + t.0, u + t.1)
            })
        };
        let (checks, up) = add(|s| &s.days);
        let (old_checks, old_up) = add(|s| &s.days_before);
        let mut out = vec![row(
            "Uptime",
            if checks == 0 {
                vec![little(self.no_figure(sites))]
            } else {
                big(percent(up, checks))
            },
            before.as_ref().map_or_else(unmeasured, |b| {
                format!("{} {b}", percent(old_up, old_checks))
            }),
        )];

        let good: usize = sites.iter().map(|s| work(&s.updates).good.len()).sum();
        let new_since = sites.iter().map(|s| &s.added).min_by_key(|a| a.at);
        out.push(row(
            "Updates made",
            big(int(good as i64)),
            match new_since {
                Some(a) if a.at >= self.f.start => format!("We started on {}", self.on(a)),
                _ => format!(
                    "{} in {}{}",
                    int(sites.iter().map(|s| s.updates_before).sum()),
                    if self.f.so_far() { "all of " } else { "" },
                    self.prev
                ),
            },
        ));

        let all: Vec<&Problem> = sites.iter().flat_map(|s| &s.security.problems).collect();
        let scans = |f: fn(&Site) -> &Security| sites.iter().all(|s| Self::scanned(f(s)));
        let looked = scans(|s| &s.security);
        let part = Self::without(sites.iter().map(|s| &s.security));
        let value = if all.is_empty() {
            if looked {
                vec![
                    Value {
                        t: "None".into(),
                        big: true,
                    },
                    little(&format!(" found{part}")),
                ]
            } else if sites.iter().any(|s| Self::scanned(&s.security)) {
                vec![
                    Value {
                        t: "None".into(),
                        big: true,
                    },
                    little(&format!(" found{part}, not every site checked")),
                ]
            } else {
                vec![little("Not checked")]
            }
        } else {
            let n = |n: usize| Value {
                t: n.to_string(),
                big: true,
            };
            vec![
                n(all.iter().filter(|p| self.is_new(p)).count()),
                little(" found, "),
                n(all.iter().filter(|p| open(p)).count()),
                little(" open"),
            ]
        };
        let old: Vec<&Problem> = sites
            .iter()
            .flat_map(|s| &s.security_before.problems)
            .filter(|p| p.is_new && p.found.at < self.f.start)
            .collect();
        let old_open = old.iter().filter(|p| open(p)).count();
        out.push(row(
            "Security problems",
            value,
            match old.len() {
                0 if scans(|s| &s.security_before) => not(&format!(
                    "None{}",
                    Self::without(sites.iter().map(|s| &s.security_before))
                )),
                0 => not("Not checked"),
                1 if old_open == 1 => format!("1 in {}, still open", self.prev),
                n if old_open == n => format!("{n} in {}, {} still open", self.prev, every(n)),
                n if old_open > 0 => format!("{n} in {}, {old_open} still open", self.prev),
                1 => format!("1 in {}, fixed", self.prev),
                n => format!("{n} in {}, {} fixed", self.prev, every(n)),
            },
        ));

        let took = mean(sites.iter().filter_map(|s| speed(self.enough(&s.days))));
        let old = mean(
            sites
                .iter()
                .filter_map(|s| speed(self.enough(&s.days_before))),
        );
        out.push(row(
            "Home page speed",
            took.map_or_else(
                || {
                    vec![little(if checks == 0 {
                        self.no_figure(sites)
                    } else {
                        "Not measured"
                    })]
                },
                |t| {
                    vec![
                        Value {
                            t: format!("{:.2}", t / 1000.0),
                            big: true,
                        },
                        little(" seconds"),
                    ]
                },
            ),
            before.zip(old).map_or_else(unmeasured, |(b, o)| {
                format!("{:.2} seconds {b}", o / 1000.0)
            }),
        ));
        out
    }

    fn glance(&self) -> Glance {
        let sites = &self.f.sites;
        let names = |is: &dyn Fn(&Site) -> bool| -> Option<(String, usize)> {
            let a: Vec<String> = sites
                .iter()
                .filter(|s| is(s))
                .map(|s| s.name.clone())
                .collect();
            match a.len() {
                0 => None,
                n if n > 5 => Some((format!("{} sites", cap(&word(n))), n)),
                n => Some((list(&a), n)),
            }
        };
        let mut say = vec![];
        if let Some((who, n)) = names(&|s| s.security.problems.iter().any(open)) {
            let have = if n == 1 { "has" } else { "have" };
            say.push(bold(format!(
                "{who} {have} a security problem still open. "
            )));
        }
        say.push(text(match names(&|s| !s.outages.is_empty()) {
            Some((who, _)) => format!("{who} went down during the month."),
            None if sites.iter().all(|s| self.cover(s) == Cover::Full) => {
                "No site went down.".into()
            }
            None => "No site was down when we checked.".into(),
        }));
        let state = |p: &[&Problem], s: bool| {
            let o = p.iter().filter(|p| open(p)).count();
            match (o, p.len()) {
                (0, 0) if s => Cell::of(soft("None found")),
                (0, 0) => Cell::of(soft("Not checked")),
                (0, n) => marked(text(format!("{n} fixed")), "fixed"),
                (o, _) => marked(bold(format!("{o} still open")), "open"),
            }
        };
        let mut rows: Vec<Vec<Cell>> = sites
            .iter()
            .map(|s| {
                let (checks, up) = totals(self.enough(&s.days));
                let down: i64 = s.outages.iter().map(|o| self.inside(o)).sum();
                vec![
                    small(bold(&s.name), bare(&s.url)),
                    small(
                        if checks == 0 {
                            soft(self.no_figure(std::slice::from_ref(s)))
                        } else {
                            text(percent(up, checks))
                        },
                        if s.outages.is_empty() {
                            String::new()
                        } else {
                            format!("down {}", long(down))
                        },
                    ),
                    cell(int(work(&s.updates).good.len() as i64)),
                    state(
                        &s.security.problems.iter().collect::<Vec<_>>(),
                        Self::scanned(&s.security),
                    ),
                    cell(speed(self.enough(&s.days)).map_or_else(|| "–".into(), seconds)),
                ]
            })
            .collect();
        let f = self.figures();
        let all: Vec<&Problem> = sites.iter().flat_map(|s| &s.security.problems).collect();
        let o = all.iter().filter(|p| open(p)).count();
        let counts: Vec<String> = [(o, "open"), (all.len() - o, "fixed")]
            .iter()
            .filter(|c| c.0 > 0)
            .map(|c| format!("{} {}", c.0, c.1))
            .collect();
        let shown = |i: usize| -> String { f[i].value.iter().map(|v| v.t.as_str()).collect() };
        rows.push(vec![
            Cell::of(bold(format!("All {} sites", sites.len()))),
            Cell::of(bold(shown(0))),
            Cell::of(bold(shown(1))),
            Cell::of(bold(if counts.is_empty() {
                shown(2)
            } else {
                list(&counts)
            })),
            Cell::of(bold(
                mean(sites.iter().filter_map(|s| speed(self.enough(&s.days))))
                    .map_or_else(|| "–".into(), seconds),
            )),
        ]);
        Glance {
            say,
            head: ["Site", "Uptime", "Updates", "Security problems", "Speed"]
                .map(String::from)
                .into(),
            rows,
        }
    }

    // ---- One site

    fn uptime(&self, s: &Site) -> Section {
        let (checks, up) = totals(&s.days);
        let c = self.cover(s);
        let last = self.f.last_day();
        if checks == 0 {
            return section(
                "Uptime",
                vec![say(vec![
                    bold(format!("Not measured {}.", self.when())),
                    text(" We have no checks of this site from that time."),
                ])],
            );
        }
        let since = match c {
            Cover::Since(d)
                if (s.added.y, s.added.m, s.added.d) == (self.f.month.y, self.f.month.m, d) =>
            {
                format!(" since {}, when we started watching it", self.day(d))
            }
            Cover::Since(d) => format!(" since {}", self.day(d)),
            Cover::Some(n) => format!(" on {n} of the {last} days"),
            _ => String::new(),
        };
        let before = match self.cover_before(s) {
            Cover::None => format!(" There is no {} figure to compare with.", self.prev),
            c => {
                let (n, u) = totals(self.enough(&s.days_before));
                let p = percent(u, n);
                match c {
                    Cover::Full => format!(" In {} it was {p}.", self.prev),
                    c => format!(" It was {p} {}.", self.before_span(c)),
                }
            }
        };
        let few = self.few(&s.days);
        let first = if few {
            let mut t = self.too_few(&[s], "the site", "an uptime figure") + &self.seen(&[s]);
            if self.cover_before(s) != Cover::None {
                t += &before;
            }
            vec![text(t)]
        } else if up == 0 {
            vec![
                bold(format!("Down at every one of {} checks", int(checks))),
                text(format!("{since}.{before}")),
            ]
        } else {
            vec![
                text("Up for "),
                bold(percent(up, checks)),
                text(format!(" of {} checks{since}.{before}", int(checks))),
            ]
        };
        let state = |d: u32| match s.days.iter().find(|x| x.day == d) {
            Some(x) if x.up < x.checks => Day::Down,
            Some(_) => Day::Up,
            None if d > last || (self.f.so_far() && d == last) => Day::Later,
            None => Day::None,
        };
        let days: Vec<Day> = (1..=self.f.month.days()).map(state).collect();
        let down: Vec<&Checked> = s.days.iter().filter(|d| d.up < d.checks).collect();
        let none = days.iter().filter(|d| **d == Day::None).count();
        let whole = down.iter().filter(|d| d.up == 0).count();
        let mut alt = format!("Uptime for each day of {}. ", self.month);
        alt += &match down.len() {
            0 => "No day had downtime.".to_string(),
            n if n <= 8 => format!(
                "Down for some or all of {}.",
                list(&down.iter().map(|d| self.day(d.day)).collect::<Vec<_>>())
            ),
            n => format!("Down for some or all of {n} days."),
        };
        if none > 0 {
            alt += &format!(
                " {} {} not measured.",
                many(none, "day"),
                if none == 1 { "was" } else { "were" }
            );
        }
        let strip = Part::Strip {
            days,
            sub: format!("one bar per day, {} {}", self.month, self.f.month.y),
            down: if whole == 0 {
                "Down for part of the day"
            } else if whole == down.len() {
                "Down at every check"
            } else {
                "Down for some or all of the day"
            }
            .into(),
            alt,
        };
        let mut out = section("Uptime", vec![]);
        out.groups.push(vec![say(first), strip]);
        if s.outages.is_empty() {
            if down.is_empty() && !few {
                out.groups[0].push(words(match c {
                    Cover::Full if !self.f.so_far() => "The site didn't go down this month.",
                    Cover::Full => "The site hasn't gone down this month.",
                    Cover::Since(_) => "The site didn't go down in that time.",
                    _ => "The site was up every time we checked.",
                }));
            }
            return out;
        }
        let mut shown: Vec<&Outage> = s.outages.iter().collect();
        if shown.len() > OUTAGES {
            shown.sort_by_key(|o| std::cmp::Reverse(self.inside(o)));
            shown.truncate(OUTAGES);
            shown.sort_by_key(|o| o.from.at);
            out.groups[0].push(words(format!(
                "It went down {} times. The {OUTAGES} longest are listed.",
                s.outages.len()
            )));
        }
        out.table = table(
            "outages",
            &["Down on", "From and to", "For"],
            shown.iter().map(|o| self.outage(o)).collect(),
        );
        out
    }

    fn outage(&self, o: &Outage) -> Vec<Cell> {
        let a = &o.from;
        let mut span = clock(a);
        match &o.to {
            None => {
                span += &format!(", and still down on {}", self.on(&self.f.made));
            }
            Some(b) => {
                let gap = day_number(b.y, b.m, b.d) - day_number(a.y, a.m, a.d);
                let day = match gap {
                    0 => String::new(),
                    1 => " the next day".into(),
                    _ => format!(" on {}", self.on(b)),
                };
                span += &if o.cut {
                    format!(", still down at {}{day}, when our checks stopped", clock(b))
                } else {
                    format!(" to {}{day}", clock(b))
                };
                // The clock changed in between, so the times alone look wrong.
                let wall = gap * 86_400
                    + (i64::from(b.h) - i64::from(a.h)) * 3600
                    + (i64::from(b.min) - i64::from(a.min)) * 60;
                let moved = wall - (b.at - a.at);
                if moved.abs() >= 1500 {
                    span += if moved > 0 {
                        ", as the clocks went forward"
                    } else {
                        ", as the clocks went back"
                    };
                }
            }
        }
        let part = o.from.at < self.f.start || o.to.is_some_and(|t| t.at > self.f.end);
        let mut lasted = long(self.inside(o));
        if o.cut || o.to.is_none() {
            lasted = format!("at least {lasted}");
        }
        let mut runs = vec![text(format!("{span}."))];
        if !o.why.is_empty() {
            runs.push(soft(format!(" {}", o.why)));
        }
        vec![
            cell(self.weekday(a.y, a.m, a.d)),
            Cell::Text {
                runs,
                small: String::new(),
                mark: String::new(),
            },
            small(
                text(lasted),
                if part {
                    format!("in {}", self.month)
                } else {
                    String::new()
                },
            ),
        ]
    }

    fn speed(&self, s: &Site) -> Option<Section> {
        let avg = speed(&s.days);
        let Some(avg) = avg else {
            return (!s.days.is_empty()).then(|| {
                section(
                    "Speed",
                    vec![say(vec![text(
                        "The home page never answered, so there is no speed to give.",
                    )])],
                )
            });
        };
        let phone = s.phone.as_ref().map(|(n, on)| {
            format!(
                "Google's PageSpeed test on a phone scored the page {n} out of 100 on {}.",
                self.on(on)
            )
        });
        if self.few(&s.days) {
            let mut parts = vec![say(vec![text(self.too_few(
                &[s],
                "the site",
                "an average speed",
            ))])];
            parts.extend(phone.map(words));
            return Some(section("Speed", parts));
        }
        let pts = daily(&s.days);
        let mut runs = vec![
            text("The home page answered in "),
            bold(seconds(avg)),
            text(" on average"),
        ];
        if pts.len() < CHART {
            // A new site gets its first chart next month; for one with gaps nobody can say.
            let next = match self.cover(s) {
                Cover::Since(_) if !self.f.so_far() => {
                    format!(", so it starts in {}'s report", self.f.month.plus(1).name())
                }
                _ => String::new(),
            };
            runs.push(text(format!(
                ". A chart needs at least a week of checks{next}."
            )));
            let mut parts = vec![say(runs)];
            parts.extend(phone.map(words));
            return Some(section("Speed", parts));
        }
        let c = self.cover_before(s);
        let before = speed(self.enough(&s.days_before));
        match (before, c) {
            (Some(b), Cover::Full) => {
                let d = ((b / 10.0).round() - (avg / 10.0).round()) / 100.0;
                runs.push(text(if d == 0.0 {
                    format!(", the same as in {}.", self.prev)
                } else {
                    format!(
                        ", {:.2} s {} than in\u{a0}{}.",
                        d.abs(),
                        if d > 0.0 { "faster" } else { "slower" },
                        self.prev
                    )
                }));
            }
            (Some(b), c) => runs.push(text(format!(
                ". It was {} {}.",
                seconds(b),
                self.before_span(c)
            ))),
            _ => runs.push(text(".")),
        }
        let find = |better: fn(f64, f64) -> bool| {
            pts.iter()
                .fold(pts[0], |a, p| if better(p.1, a.1) { *p } else { a })
        };
        let (slow, fast) = (find(|a, b| a > b), find(|a, b| a < b));
        let last = pts[pts.len() - 1];
        // A few days are no average of a month to draw a line for.
        let line = before.filter(|_| daily(&s.days_before).len() >= CHART);
        let chart = Part::Line {
            points: pts.iter().map(|p| (p.0, p.1 / 1000.0)).collect(),
            days: self.f.month.days(),
            before: line.map(|b| b / 1000.0),
            before_name: format!("{} average", self.prev),
            before_text: line.map(seconds).unwrap_or_default(),
            last_name: self.day(last.0),
            last_text: seconds(last.1),
            alt: format!(
                "Line chart. Average {}. Fastest {} on {}, slowest {} on {}.",
                seconds(avg),
                seconds(fast.1),
                self.day(fast.0),
                seconds(slow.1),
                self.day(slow.0)
            ),
        };
        let mut more = if seconds(slow.1) == seconds(fast.1) {
            "Lower is better. It was the same every day.".to_string()
        } else {
            format!(
                "Lower is better. The slowest day was {} ({}) and the fastest was {} ({}).",
                self.day(slow.0),
                seconds(slow.1),
                self.day(fast.0),
                seconds(fast.1)
            )
        };
        if let Some(p) = phone {
            more += &format!(" {p}");
        }
        Some(Section {
            title: "Speed".into(),
            groups: vec![vec![say(runs), chart, words(more)]],
            ..Default::default()
        })
    }

    fn updates(&self, s: &Site) -> Option<Section> {
        let w = work(&s.updates);
        if w.good.is_empty() && w.bad.is_empty() {
            return None;
        }
        let of = |k: Kind| w.good.iter().filter(|u| u.kind == k).count();
        let mut kinds = vec![];
        match of(Kind::WordPress) {
            0 => {}
            1 => kinds.push("WordPress itself".to_string()),
            n => kinds.push(format!("WordPress itself ({})", times(n as i64))),
        }
        for (k, name) in [
            (Kind::Plugin, "plugin update"),
            (Kind::Theme, "theme update"),
        ] {
            if of(k) > 0 {
                kinds.push(many(of(k), name));
            }
        }
        let mut parts = vec![say(if w.good.is_empty() {
            vec![bold(format!("No update from {} is in place.", self.month))]
        } else if kinds.len() == 1 && of(Kind::WordPress) == 0 {
            // Not "1 update: 1 plugin update."
            vec![bold(format!("{}.", kinds[0]))]
        } else {
            vec![
                bold(many(w.good.len(), "update")),
                text(format!(": {}.", list(&kinds))),
            ]
        })];
        for (u, how, tries, later) in &w.bad {
            let to = u.to.as_deref().map_or(String::new(), |v| format!(" {v}"));
            let on = self.on(&u.on);
            let tried = if *tries == 1 {
                format!("We tried it on {on}.")
            } else {
                format!("We tried it {}, last on {on}.", times(*tries as i64))
            };
            let (title, mut plain) = match how {
                Bad::PutBack => (
                    format!(
                        "{}{to} failed, so we put {} back",
                        u.name,
                        u.from.as_deref().unwrap_or("the old version")
                    ),
                    format!(
                        "{tried} The site had a problem straight after it, so the old version went back at once."
                    ),
                ),
                Bad::Failed => (format!("{}{to} didn't go in", u.name), tried),
                Bad::Unsure => (
                    format!("{}{to} didn't end cleanly", u.name),
                    format!(
                        "{tried} The site runs the new version, but had a problem or was interrupted during the update."
                    ),
                ),
                Bad::Undone(did) => (
                    format!("We put {} back to{to}", u.name)
                        .trim_end_matches(" to")
                        .to_string(),
                    match did.and_then(|d| Some((d, d.to.as_ref()?))) {
                        Some((d, v)) => format!(
                            "We had updated it to {v} on {}. We put the old version back on {on}.",
                            self.on(&d.on)
                        ),
                        None => format!("We put the old version back on {on}."),
                    },
                ),
            };
            if let Some(l) = later {
                plain += &format!(
                    " An update{} worked on {}.",
                    l.to.as_deref()
                        .map_or(String::new(), |v| format!(" to {v}")),
                    self.on(&l.on)
                );
            }
            parts.push(Part::Problem {
                title,
                plain,
                open: None,
                state: vec![],
            });
        }
        let mut out = section("Updates", parts);
        // One row for each thing, from the version it had to the one it has.
        let mut rows: Vec<(&Update, &Update, usize)> = vec![];
        for u in &w.good {
            match rows
                .iter_mut()
                .find(|r| r.0.kind == u.kind && r.0.id == u.id)
            {
                Some(r) => (r.1, r.2) = (u, r.2 + 1),
                None => rows.push((u, u, 1)),
            }
        }
        rows.sort_by_key(|(a, _, n)| (a.kind as u8, std::cmp::Reverse(*n), a.name.to_lowercase()));
        if !rows.is_empty() {
            out.table = table(
                "updates",
                &["What", "From and to", "Updates", "Last on"],
                rows.iter()
                    .map(|(a, b, n)| {
                        vec![
                            Cell::of(bold(&b.name)),
                            match (&a.from, &b.to) {
                                (Some(from), Some(to)) if from != to => Cell::Version {
                                    from: from.clone(),
                                    to: to.clone(),
                                },
                                (_, Some(v)) => cell(v),
                                _ => Cell::of(soft("Not recorded")),
                            },
                            cell(int(*n as i64)),
                            cell(format!("{} {}", b.on.d, &self.month[..3])),
                        ]
                    })
                    .collect(),
            );
        }
        Some(out)
    }

    /// "each day in November", "12 times in November".
    fn how_often(&self, scans: i64) -> String {
        let days = i64::from(self.f.last_day());
        if days > 1 && scans > 1 && scans * 10 >= days * 9 {
            "each day".into()
        } else {
            format!("{} {}", times(scans), self.when())
        }
    }

    fn security(&self, s: &Site) -> Section {
        let x = &s.security;
        if x.problems.is_empty() {
            let line = if x.scans == 0 {
                format!("We have no record of a security check {}.", self.when())
            } else if !Self::scanned(x) {
                format!(
                    "We found no known problems, but the public lists never answered for everything on the site {}.",
                    self.when()
                )
            } else if x.without_wordpress > 0 {
                format!(
                    "No known problems in plugins and themes. We compared every one with public lists of known problems {}. {}",
                    self.how_often(x.scans),
                    Self::not_wordpress(x)
                )
            } else {
                format!(
                    "No known problems. We compared every plugin, the theme and WordPress with public lists of known problems {}.",
                    self.how_often(x.scans)
                )
            };
            return section("Security", vec![say(vec![text(line)])]);
        }
        if let [p] = &x.problems[..]
            && p.wordpress
        {
            return section("Security", vec![say(vec![text(self.wordpress(s, p))])]);
        }
        let n = x.problems.len();
        let o = x.problems.iter().filter(|p| open(p)).count();
        let old = x.problems.iter().filter(|p| !self.is_new(p)).count();
        let s_ = if n == 1 { "" } else { "s" };
        let was = if old == n {
            format!("from before {}", self.month)
        } else if old > 0 {
            format!("found, {} from before {}", word(old), self.month)
        } else {
            "found".into()
        };
        let mut parts = vec![say(vec![bold(if o > 0 {
            format!(
                "{} problem{s_} {was}, {} still open.",
                cap(&word(n)),
                if o == n && n > 1 {
                    every(n).into()
                } else if o == n {
                    "and".into()
                } else {
                    word(o)
                }
            )
            .replace(", and still", " and still")
        } else {
            format!(
                "{} problem{s_} {was}, {} fixed.",
                cap(&word(n)),
                if n == 1 { "now" } else { every(n) }
            )
        })])];
        parts.extend(x.problems.iter().map(|p| match p.wordpress {
            true => say(vec![text(self.wordpress(s, p))]),
            false => self.problem(s, p),
        }));
        section("Security", parts)
    }

    fn not_wordpress(s: &Security) -> &'static str {
        if s.without_wordpress == s.scans {
            "WordPress itself was not part of these checks."
        } else {
            "WordPress itself was not part of all of these checks."
        }
    }

    /// The update this app made that ended a problem. Only that one is ours to claim.
    fn ours<'b>(s: &'b Site, p: &Problem) -> Option<&'b Update> {
        let (gone, to) = (p.gone.as_ref()?, p.gone_to.as_ref()?);
        s.updates.iter().rfind(|u| {
            u.id == p.item
                && u.fate == Fate::Done
                && u.to.as_ref() == Some(to)
                && (p.found.at..=gone.at).contains(&u.on.at)
        })
    }

    /// WordPress itself: what was done or is suggested, in one sentence, and never the list.
    fn wordpress(&self, s: &Site, p: &Problem) -> String {
        let was = &p.installed;
        if let Some(gone) = &p.gone {
            let to = p.gone_to.as_deref().unwrap_or("a newer version");
            return match Self::ours(s, p) {
                Some(u) => format!(
                    "We updated WordPress from {was} to {to} on {}, which settled the known security problems of {was}.",
                    self.on(&u.on)
                ),
                None => format!(
                    "WordPress went from {was} to {to} by {}, which settled the known security problems of {was}.",
                    self.on(gone)
                ),
            };
        }
        let offer = p.offer.as_ref();
        match offer.map(|o| (o.version.as_deref(), o.left)) {
            Some((Some(v), Some(0))) => format!(
                "We suggest updating WordPress from {was} to {v}, which has no known security problems."
            ),
            Some((Some(v), Some(_))) => format!(
                "We suggest updating WordPress from {was} to {v}, which settles some of its known security problems."
            ),
            Some((Some(v), None)) => format!(
                "We suggest updating WordPress from {was} to {v}, because {was} has known security problems."
            ),
            Some((None, _)) => format!(
                "WordPress {was} has known security problems, and the site isn't offered an update yet."
            ),
            None => {
                format!("WordPress {was} has known security problems, and we suggest updating it.")
            }
        }
    }

    fn problem(&self, s: &Site, p: &Problem) -> Part {
        // The lists write "Contact Form 7 < 5.3.2 - Unrestricted File Upload".
        let what = p
            .title
            .strip_prefix(&p.name)
            .and_then(|r| r.split_once(" - "))
            .map_or(p.title.as_str(), |r| r.1);
        let mut plain = match p.severity.as_deref() {
            Some(v @ ("critical" | "high" | "medium" | "low")) => {
                format!("The public list of known problems rates it {v}.")
            }
            _ => String::new(),
        };
        let found = if p.is_new {
            format!("Found on {}.", self.on(&p.found))
        } else {
            format!(
                "Already there on {}, when our record begins.",
                self.on(&p.found)
            )
        };
        let state = match (&p.gone, &p.gone_to) {
            (None, _) => {
                plain += &match &p.fixed_in {
                    Some(v) => format!(" Version {v} fixes it."),
                    None => " No fixed version is listed yet.".into(),
                };
                vec![bold("Still open."), text(format!(" {found}"))]
            }
            (Some(g), Some(v)) => {
                let how = match Self::ours(s, p) {
                    Some(u) if (u.on.m, u.on.d) == (p.found.m, p.found.d) => {
                        format!("We updated to {v} the same day.")
                    }
                    Some(u) => format!("We updated to {v} on {}.", self.on(&u.on)),
                    None => format!("The site had {v}, without it, by {}.", self.on(g)),
                };
                vec![bold("Fixed."), text(format!(" {found} {how}"))]
            }
            (Some(g), None) => vec![
                bold("Gone."),
                text(format!(
                    " {found} {} was removed by {}.",
                    p.name,
                    self.on(g)
                )),
            ],
        };
        Part::Problem {
            title: format!("{} {}: {what}", p.name, p.installed),
            plain: plain.trim().into(),
            open: Some(open(p)),
            state,
        }
    }

    fn failed(&self, title: &str, what: &str, who: &str) -> Section {
        section(
            title,
            vec![say(vec![
                bold(format!("We couldn't read {what}.")),
                text(format!(
                    " {who} didn't give {} when we made this report on {}.",
                    if title == "Published" { "it" } else { "them" },
                    self.on(&self.f.made)
                )),
            ])],
        )
    }

    fn published(&self, s: &Site) -> Option<Section> {
        let p = match &s.posts {
            Read::Off => return None,
            Read::Failed(_) => {
                return Some(self.failed(
                    "Published",
                    &format!("what was published in {}", self.month),
                    "The site",
                ));
            }
            Read::Got(p) if p.list.is_empty() => return None,
            Read::Got(p) => p,
        };
        let n = p.list.len();
        let mut runs = vec![
            bold(format!(
                "{}{}",
                if p.more { "At least " } else { "" },
                many(n, "new post")
            )),
            text(" went live."),
        ];
        if n > ROWS {
            runs.push(text(format!(" The newest {ROWS} are listed.")));
        }
        let mut out = section("Published", vec![say(runs)]);
        out.table = table(
            "posts",
            &["Date", "Title"],
            p.list[n.saturating_sub(ROWS)..]
                .iter()
                .map(|p| {
                    vec![
                        cell(self.weekday(p.y, p.m, p.d)),
                        if p.title.is_empty() {
                            Cell::of(soft("No title"))
                        } else {
                            cell(&p.title)
                        },
                    ]
                })
                .collect(),
        );
        Some(out)
    }

    fn store(&self, s: &Site) -> Option<Section> {
        let failed =
            || Some(self.failed("Shop sales", &format!("{}'s sales", self.month), "The shop"));
        let st = match &s.store {
            Read::Off => return None,
            Read::Failed(_) => return failed(),
            Read::Got(s) => s,
        };
        let Some((now, before)) = self.sales(st) else {
            return failed();
        };
        let c = &st.now.currency;
        let mut line = vec![];
        match before {
            Some(b) if b > 0 => {
                let tenths = ((now - b) as f64 / b as f64 * 1000.0).round() as i64;
                if tenths == 0 {
                    line.push(text(format!("Sales were the same as in {}.", self.prev)));
                } else {
                    line.push(text(format!(
                        "Sales were {} ",
                        if tenths > 0 { "up" } else { "down" }
                    )));
                    line.push(bold(format!(
                        "{}.{}%",
                        int(tenths.abs() / 10),
                        tenths.abs() % 10
                    )));
                    line.push(text(format!(" on {}.", self.prev)));
                }
            }
            _ if st.now.orders == 0 => {
                line.push(text(format!("There were no paid orders {}.", self.when())));
            }
            _ => {
                line.push(text("The shop took "));
                line.push(bold(money::show(now, c)));
                line.push(text(format!(" {}.", self.when())));
            }
        }
        if st.out_of_stock > 0 {
            let n = st.out_of_stock as usize;
            line.push(text(format!(
                " {} out of stock when we made this report on {}.",
                if n == 1 {
                    "One product was".into()
                } else {
                    format!("{} products were", cap(&word(n)))
                },
                self.on(&self.f.made)
            )));
        }
        let mut out = section("Shop sales", vec![say(line)]);
        let average = |sum: i64, n: i64| (n > 0).then(|| (sum * 2 + n) / (n * 2));
        let show = |v: Option<i64>| v.map_or_else(|| "–".into(), |v| money::show(v, c));
        let then = st.before.as_ref().filter(|_| before.is_some());
        let row = |name: &str, now: String, old: String, change: String| {
            let mut r = vec![Cell::of(bold(name)), cell(now)];
            if then.is_some() {
                r.extend([Cell::of(soft(old)), cell(change)]);
            } else {
                r.extend([Cell::Empty, Cell::Empty]);
            }
            r
        };
        let signed = |d: i64, f: &dyn Fn(i64) -> String| {
            let sign = match d {
                0 => "",
                1.. => "+",
                _ => "−",
            };
            format!("{sign}{}", f(d.abs()))
        };
        let cash = |v: i64| money::show(v, c);
        let (b, bn) = (before.unwrap_or(0), then.map_or(0, |t| t.orders));
        let (a, ba) = (average(now, st.now.orders), average(b, bn));
        let head = if then.is_some() {
            ["", self.month, self.prev, "Change"]
        } else {
            ["", self.month, "", ""]
        };
        out.table = table(
            "compare",
            &head,
            vec![
                row("Sales", cash(now), cash(b), signed(now - b, &cash)),
                row(
                    "Paid orders",
                    int(st.now.orders),
                    int(bn),
                    signed(st.now.orders - bn, &int),
                ),
                row(
                    "Average order",
                    show(a),
                    show(ba),
                    a.zip(ba)
                        .map_or_else(|| "–".into(), |(a, b)| signed(a - b, &cash)),
                ),
            ],
        );
        Some(out)
    }

    fn search(&self, s: &Site) -> Option<Section> {
        let seo = s.seo_clicks.map(|n| {
            words(format!(
                "AgentedSEO counted {} from Google in the 30 days before this report was made on {}, which is not the same as {}.",
                match n {
                    ..=0 => "no clicks".into(),
                    n => many(n as usize, "click"),
                },
                self.on(&self.f.made),
                self.month
            ))
        });
        let x = match &s.search {
            Read::Off => {
                return seo.map(|p| section("Google search", vec![p]));
            }
            Read::Failed(_) => {
                let mut out = self.failed(
                    "Google search",
                    &format!("{}'s search numbers", self.month),
                    "Google",
                );
                out.groups.extend(seo.map(|p| vec![p]));
                return Some(out);
            }
            Read::Got(x) => x,
        };
        let line = if x.shown == 0 {
            vec![text(format!(
                "Google didn't show the site in any search {}.",
                self.when()
            ))]
        } else if x.clicks == 0 {
            vec![
                text("Google showed the site "),
                bold(times(x.shown)),
                text(format!(" {}, and nobody clicked through.", self.when())),
            ]
        } else {
            let change = match x.before.filter(|_| !self.f.so_far()) {
                Some(b) if b == x.clicks => format!(", the same as in {}.", self.prev),
                Some(b) => format!(
                    ", {} from {} in {}.",
                    if x.clicks > b { "up" } else { "down" },
                    int(b),
                    self.prev
                ),
                None => format!(" {}.", self.when()),
            };
            vec![
                text("People clicked through from Google "),
                bold(times(x.clicks)),
                text(format!(
                    "{change} Google showed the site {}{}.",
                    times(x.shown),
                    if x.shown == 1 {
                        String::new()
                    } else {
                        let share = x.clicks as f64 / x.shown as f64 * 100.0;
                        format!(", and {share:.1}% of those led to a click")
                    }
                )),
            ]
        };
        let mut parts = vec![say(line)];
        // Search Console's figures arrive two or three days late.
        if self.f.made.at < self.f.end + 3 * 86_400 {
            parts.push(words(
                "Google's figures run two or three days behind, so the last days may be missing.",
            ));
        }
        let mut out = section("Google search", parts);
        if !x.top.is_empty() {
            out.table = table(
                "searches",
                &["Top searches", "Clicks", "Average position"],
                x.top
                    .iter()
                    .take(5)
                    .map(|q| {
                        vec![
                            cell(&q.words),
                            cell(int(q.clicks)),
                            cell(format!("{:.1}", q.position)),
                        ]
                    })
                    .collect(),
            );
        }
        Some(out)
    }

    // ---- The last page

    fn method(&self) -> Section {
        let sites = &self.f.sites;
        let two = sites.len() > 1;
        let mut rows: Vec<(&str, String)> = vec![];
        let last = self.f.last_day();
        let checks: Vec<i64> = sites.iter().map(|s| totals(&s.days).0).collect();
        let total: i64 = checks.iter().sum();
        if self.c.on("uptime") {
            let mut t = format!(
                "We load {} home page every {} while our monitoring computer is on.",
                if two { "each" } else { "the" },
                match self.f.every {
                    1 => "minute".into(),
                    n => many(n.max(0) as usize, "minute"),
                }
            );
            let first = sites
                .iter()
                .filter_map(|s| s.days.first())
                .map(|d| d.day)
                .min()
                .unwrap_or(1);
            if total > 0 {
                let each = two && checks.iter().all(|c| *c == checks[0]);
                t += &format!(
                    " That made {}{} {} {}.",
                    many(if each { checks[0] } else { total } as usize, "check"),
                    if each { " per site" } else { "" },
                    if first == last {
                        format!("on {last}")
                    } else {
                        format!("from {first} to {last}")
                    },
                    self.month
                );
                t += &self.quiet(first, last);
            }
            t += " A site counts as down only after three failed tries in a row.";
            rows.push(("Uptime", t));
        }
        if self.c.on("speed") && total > 0 {
            rows.push((
                "Speed",
                "How long the home page took to answer our checks. Phones on mobile data will be slower."
                    .into(),
            ));
        }
        if self.c.on("updates") {
            let mut t = "Updates we made. Updates someone else made on the site are not counted."
                .to_string();
            let ai = sites
                .iter()
                .flat_map(|s| work(&s.updates).good)
                .filter(|u| u.by_ai)
                .count();
            if ai > 0 {
                t += &format!(
                    " {} of them {} planned by an AI assistant and approved by a person before {} ran.",
                    cap(&word(ai)),
                    if ai == 1 { "was" } else { "were" },
                    if ai == 1 { "it" } else { "they" }
                );
            }
            rows.push(("Updates", t));
        }
        let scans: Vec<&Security> = sites
            .iter()
            .map(|s| &s.security)
            .filter(|s| s.scans > 0)
            .collect();
        if self.c.on("security") && !scans.is_empty() {
            let (least, most) = (
                scans.iter().map(|s| s.scans).min().unwrap_or(0),
                scans.iter().map(|s| s.scans).max().unwrap_or(0),
            );
            let often = if self.how_often(least) == self.how_often(most) {
                self.how_often(least)
            } else if (least, most) == (1, 2) {
                format!("once or twice {}", self.when())
            } else {
                format!("{least} to {most} times {}", self.when())
            };
            let mut t = format!(
                "Versions on {} compared {often} with public lists of known problems.",
                match (scans.len(), sites.len()) {
                    (_, 1) => "the site".into(),
                    (a, b) if a == b => "each site".into(),
                    (a, b) => format!("{} of the {} sites", word(a), word(b)),
                }
            );
            if let Some(l) = scans.iter().filter_map(|s| s.last).max_by_key(|l| l.at) {
                t += &format!(" The last check was on {}.", self.on(&l));
            }
            let partial: i64 = scans.iter().map(|s| s.partial).sum();
            if partial == scans.iter().map(|s| s.scans).sum::<i64>() {
                t += " The lists didn't answer for everything.";
            } else if partial > 0 {
                t += &format!(
                    " In {} of them the lists didn't answer for everything.",
                    word(partial as usize)
                );
            }
            if scans.iter().any(|s| s.without_wordpress > 0) {
                t += " WordPress itself was not part of every check.";
            }
            rows.push(("Security", t));
        }
        if self.c.on("store") && sites.iter().any(|s| s.store.got().is_some()) {
            rows.push((
                "Shop sales",
                "Paid orders in WooCommerce, by the shop's own dates.".into(),
            ));
        }
        if self.c.on("search") && sites.iter().any(|s| s.search.got().is_some()) {
            rows.push((
                "Google search",
                "Google Search Console, for searches on Google only.".into(),
            ));
        }
        let place = self
            .f
            .zone
            .rsplit('/')
            .next()
            .unwrap_or("")
            .replace('_', " ");
        rows.push((
            "Dates and times",
            if self.f.zone.contains('/') {
                format!("{place} time.")
            } else {
                format!("{place}.")
            },
        ));
        let mut out = section(
            "How we measured this",
            rows.into_iter()
                .map(|(what, how)| Part::Method {
                    what: what.into(),
                    how,
                })
                .collect(),
        );
        out.whole = true;
        out
    }

    /// The days no site was checked, or hardly.
    fn quiet(&self, first: u32, last: u32) -> String {
        let sites = &self.f.sites;
        let on = |d: u32| -> i64 {
            sites
                .iter()
                .filter_map(|s| s.days.iter().find(|x| x.day == d))
                .map(|x| x.checks)
                .max()
                .unwrap_or(0)
        };
        let ends = |d: u32| (self.f.so_far() && d == last) || d == first && first > 1;
        let days = || (first..=last).filter(|d| !ends(*d));
        let none: Vec<String> = days()
            .filter(|d| on(*d) == 0)
            .map(|d| d.to_string())
            .collect();
        let full = self.f.day_of_checks();
        let few: Vec<String> = days()
            .filter(|d| (1..full * 3 / 4).contains(&on(*d)))
            .map(|d| d.to_string())
            .collect();
        let name = |a: &[String]| {
            if a.len() > 5 {
                format!("{} days", a.len())
            } else {
                format!("{} {}", list(a), self.month)
            }
        };
        let mut t = String::new();
        if !none.is_empty() {
            t += &format!(" It was off on {}.", name(&none));
        }
        if !few.is_empty() {
            t += &format!(" It was off for part of {}.", name(&few));
        }
        t
    }

    fn site(&self, s: &Site) -> SiteDoc {
        let mut sections = vec![];
        for part in self.c.ordered() {
            if !self.c.on(part) {
                continue;
            }
            sections.extend(match part {
                "uptime" => Some(self.uptime(s)),
                "speed" => self.speed(s),
                "updates" => self.updates(s),
                "security" => Some(self.security(s)),
                "published" => self.published(s),
                "store" => self.store(s),
                _ => self.search(s),
            });
        }
        let runs: Vec<String> = [("WordPress", &s.wordpress), ("PHP", &s.php)]
            .iter()
            .filter_map(|(n, v)| v.as_ref().map(|v| format!("{n} {v}")))
            .collect();
        let link = s.url.starts_with("https://") || s.url.starts_with("http://");
        let mut address = vec![crate::doc::Run {
            accent: true,
            href: if link { s.url.clone() } else { String::new() },
            ..text(bare(&s.url))
        }];
        if !runs.is_empty() {
            // The versions are today's: an older month may have had others.
            let late = self.f.made.at > self.f.end + 45 * 86_400;
            address.push(text(format!(
                ", {}running {}",
                if late { "now " } else { "" },
                list(&runs)
            )));
        }
        SiteDoc {
            name: s.name.clone(),
            address,
            sections,
        }
    }

    fn doc(&self) -> Doc {
        let sites = &self.f.sites;
        let plenty = sites.len() > MANY;
        let year = self.f.month.y;
        let month = if self.f.so_far() {
            match self.f.made.d {
                1 => format!("1 {} {year}", self.month),
                d => format!("1 to {d} {} {year}", self.month),
            }
        } else {
            format!("{} {year}", self.month)
        };
        let client = if self.f.client.is_empty() {
            match &sites[..] {
                [one] => one.name.clone(),
                _ => "Your websites".into(),
            }
        } else {
            self.f.client.clone()
        };
        let urls: Vec<String> = sites.iter().map(|s| bare(&s.url)).collect();
        let covers = if plenty {
            format!("Covers {} sites, listed on the next page", sites.len())
        } else if sites.len() == 1 {
            format!("Covers {}", urls[0])
        } else {
            format!("Covers {} sites: {}", word(sites.len()), list(&urls))
        };
        let b = self.b;
        let note = (self.c.on("note") && !self.c.note.trim().is_empty()).then(|| {
            section(
                &if b.name.is_empty() {
                    "A note".into()
                } else {
                    format!("A note from {}", b.name)
                },
                self.c
                    .note
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                    .map(|l| Part::Note { text: l.into() })
                    .collect(),
            )
        });
        let next: Vec<Part> = self
            .c
            .next
            .iter()
            .filter(|n| !n.title.is_empty())
            .map(|n| Part::Next {
                title: n.title.clone(),
                why: n.why.clone(),
            })
            .collect();
        let mut back = vec![];
        if self.c.on("next") && !next.is_empty() {
            back.push(section("What we suggest next", next));
        }
        back.push(self.method());
        // The line may be an address, or words of their own ("Thank you for your trust").
        let address = !b.contact.contains(' ') && b.contact.contains(['@', '.']);
        let mut contact = vec![text("Reply to the email this came with")];
        if address {
            let to = crate::doc::Run {
                accent: true,
                href: if b.contact.contains('@') {
                    format!("mailto:{}", b.contact.replace('\u{200b}', ""))
                } else {
                    String::new()
                },
                ..bold(&b.contact)
            };
            contact.extend([text(", or write to "), to, text(".")]);
        } else {
            contact.push(text("."));
            if !b.contact.is_empty() {
                contact.push(text(format!(" {}", b.contact)));
            }
        }
        let mut last = vec![say(contact)];
        if !b.white_label {
            last.push(Part::Made);
        }
        back.push(Section {
            title: "Questions".into(),
            groups: vec![last],
            ..Default::default()
        });
        Doc {
            title: format!("{client}: website report, {month}"),
            client,
            month,
            covers,
            letter: self.c.letter,
            brand: Brand {
                name: b.name.clone(),
                accent: b.accent.clone(),
                logo: b.logo.clone(),
            },
            summary: section(
                "Summary",
                vec![Part::Lead {
                    lines: self.summary(),
                }],
            ),
            figures: if self.c.on("figures") {
                self.figures()
            } else {
                vec![]
            },
            note,
            glance: plenty.then(|| self.glance()),
            sites: sites.iter().map(|s| self.site(s)).collect(),
            back,
            foot: [&b.name, &b.contact]
                .iter()
                .filter(|x| !x.is_empty())
                .map(|x| x.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        }
    }
}

/// How many of these updates are still in place.
pub fn in_place(updates: &[Update]) -> usize {
    work(updates).good.len()
}

/// Turn what is known, what was chosen and the branding into the report.
pub fn write(f: &Facts, c: &Choices, b: &Branding) -> Doc {
    let (f, c, b) = tidy::all(f, c, b);
    writer(&f, &c, &b).doc()
}

fn writer<'a>(f: &'a Facts, c: &'a Choices, b: &'a Branding) -> Writer<'a> {
    Writer {
        month: f.month.name(),
        prev: f.month.before().name(),
        f,
        c,
        b,
    }
}

/// One part of a site, and whether this month has anything for it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Live {
    pub part: String,
    pub live: bool,
    /// Why not, in a few words.
    pub why: String,
}

pub fn live(f: &Facts) -> Vec<Live> {
    let any = |is: &dyn Fn(&Site) -> bool| f.sites.iter().any(is);
    crate::facts::PARTS
        .iter()
        .map(|p| {
            let (live, why) = match *p {
                "speed" => (any(&|s| !s.days.is_empty()), "Not measured"),
                "updates" => (any(&|s| !s.updates.is_empty()), "None made"),
                "published" => (
                    any(&|s| {
                        s.posts.failed().is_some()
                            || s.posts.got().is_some_and(|p| !p.list.is_empty())
                    }),
                    "Nothing new",
                ),
                "store" => (any(&|s| s.store != Read::Off), "No shop"),
                "search" => (
                    any(&|s| s.search != Read::Off || s.seo_clicks.is_some()),
                    "Off in Settings",
                ),
                _ => (true, ""),
            };
            Live {
                part: (*p).into(),
                live,
                why: if live { "" } else { why }.into(),
            }
        })
        .collect()
}

/// A figure that couldn't be read, for the person making the report.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Miss {
    pub site: String,
    pub what: String,
    pub why: String,
}

pub fn misses(f: &Facts) -> Vec<Miss> {
    f.sites
        .iter()
        .flat_map(|s| {
            [
                ("published", s.posts.failed()),
                ("sales", s.store.failed()),
                ("Google search", s.search.failed()),
            ]
            .into_iter()
            .filter_map(|(what, why)| {
                Some(Miss {
                    site: s.name.clone(),
                    what: what.into(),
                    why: why?.into(),
                })
            })
        })
        .collect()
}

/// What differs from WordPress.org's copy on each site: (site, what). For the person
/// making the report; a client can do nothing with it.
pub fn differs(f: &Facts) -> Vec<(String, String)> {
    let changed = f.sites.iter().filter(|s| !s.security.changed.is_empty());
    changed
        .map(|s| {
            let mut what = s.security.changed.clone();
            if what.len() > 5 {
                let more = what.split_off(4).len();
                what.push(format!("{more} more"));
            }
            (s.name.clone(), list(&what))
        })
        .collect()
}

/// The figures a report gives, by name, to compare with the ones it gives another time.
pub fn figures(f: &Facts) -> Vec<(String, String)> {
    let (c, b) = (Choices::default(), Branding::default());
    let w = writer(f, &c, &b);
    let mut out: Vec<(String, String)> = w
        .figures()
        .into_iter()
        .map(|x| (x.name, x.value.iter().map(|v| v.t.as_str()).collect()))
        .collect();
    let checks: i64 = f.sites.iter().map(|s| totals(&s.days).0).sum();
    out.push(("Checks".into(), int(checks)));
    for s in &f.sites {
        if let Some((n, _)) = s.store.got().and_then(|x| w.sales(x)) {
            let c = &s.store.got().expect("just read").now.currency;
            out.push((format!("{} sales", s.name), money::show(n, c)));
        }
        if let Some(x) = s.search.got() {
            out.push((format!("{} clicks from Google", s.name), int(x.clicks)));
        }
    }
    out
}

/// What a report made again says differently: (figure, before, now).
pub fn changed(
    old: &[(String, String)],
    new: &[(String, String)],
) -> Vec<(String, String, String)> {
    new.iter()
        .filter_map(|(name, now)| {
            let was = &old.iter().find(|o| o.0 == *name)?.1;
            (was != now).then(|| (name.clone(), was.clone(), now.clone()))
        })
        .collect()
}
