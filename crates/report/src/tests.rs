// SPDX-License-Identifier: GPL-3.0-or-later
//! The design's own demo months (tests/facts), and months that try to mislead.

use crate::doc::{Doc, Part, plain};
use crate::facts::*;
use crate::{lay_out, words};

#[derive(serde::Deserialize, Clone)]
struct Case {
    facts: Facts,
    choices: Choices,
    branding: Branding,
}

fn case(name: &str) -> Case {
    let json = match name {
        "base" => include_str!("../tests/facts/base.json"),
        "fresh" => include_str!("../tests/facts/fresh.json"),
        "rough" => include_str!("../tests/facts/rough.json"),
        "many" => include_str!("../tests/facts/many.json"),
        _ => unreachable!(),
    };
    serde_json::from_str(json).unwrap()
}

impl Case {
    fn doc(&self) -> Doc {
        words::write(&self.facts, &self.choices, &self.branding)
    }
    fn site(&mut self) -> &mut Site {
        &mut self.facts.sites[0]
    }
    fn summary(&self) -> Vec<String> {
        match &self.doc().summary.groups[0][0] {
            Part::Lead { lines } => lines.iter().map(|l| plain(l)).collect(),
            _ => unreachable!(),
        }
    }
    fn figures(&self) -> Vec<(String, String)> {
        let d = self.doc();
        let value = |f: &crate::doc::Figure| f.value.iter().map(|v| v.t.as_str()).collect();
        d.figures
            .iter()
            .map(|f| (value(f), f.before.clone()))
            .collect()
    }
    /// The words of one section of the first site, tables and all.
    fn section(&self, title: &str) -> Option<String> {
        let d = self.doc();
        let s = d.sites[0].sections.iter().find(|s| s.title == title)?;
        Some(text_of(&serde_json::to_value(s).unwrap()))
    }
    fn method(&self) -> String {
        let d = self.doc();
        let s = d.back.iter().find(|s| s.title.starts_with("How")).unwrap();
        text_of(&serde_json::to_value(s).unwrap())
    }
}

fn text_of(v: &serde_json::Value) -> String {
    use serde_json::Value::*;
    match v {
        String(s) => s.clone(),
        Array(a) => a.iter().map(text_of).collect::<Vec<_>>().join(" "),
        Object(o) => o
            .iter()
            .filter(|(k, _)| *k != "kind" && *k != "mark" && *k != "alt")
            .map(|(_, v)| text_of(v))
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
        _ => std::string::String::new(),
    }
}

fn stamp(m: u32, d: u32, h: u32, min: u32, base: &Facts) -> Stamp {
    // November's start is known; other months only need the right order.
    let days = i64::from(m) * 30 + i64::from(d) - (11 * 30 + 1);
    Stamp {
        y: 2026,
        m,
        d,
        h,
        min,
        at: base.start + days * 86_400 + i64::from(h) * 3600 + i64::from(min) * 60,
    }
}

#[test]
fn the_designs_month_reads_as_the_design_wrote_it() {
    let c = case("base");
    assert_eq!(
        c.summary(),
        [
            "Both sites were up for 99.92% of the 16,944 checks we made in November. Each was down once, for 25 and 40 minutes.",
            "We made 23 updates, and every one of them worked.",
            "We found two security problems. Both are fixed.",
            "The shop took £8,428.00 from 215 paid orders, up from £7,365.60 in October.",
        ]
    );
    let two = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(
        c.figures(),
        [
            two("99.92%", "99.81% in October"),
            two("23", "18 in October"),
            two("2 found, 0 open", "1 in October, fixed"),
            two("0.99 seconds", "1.27 seconds in October"),
        ]
    );
    let d = c.doc();
    assert_eq!(d.title, "Corner Bakery: website report, November 2026");
    assert_eq!(
        d.covers,
        "Covers two sites: cornerbakery.example and shop.cornerbakery.example"
    );
    let up = c.section("Uptime").unwrap();
    assert!(
        up.contains("99.94%") && up.contains("of 8,472 checks. In October it was 99.86%."),
        "{up}"
    );
    assert!(
        up.contains("Tue 17 Nov") && up.contains("03:10 to 03:35.") && up.contains("25 minutes"),
        "{up}"
    );
    let how = c.method();
    assert!(how.contains("That made 8,472 checks per site from 1 to 30 November. It was off for part of 8 November."), "{how}");
    assert!(how.contains("London time."));

    let c = case("rough");
    assert_eq!(
        c.summary(),
        [
            "One security problem is still open. It is in Member Notes. No fixed version is listed yet.",
            "The site was up for 99.29% of the 8,472 checks we made in November. It was down twice, for 5 hours in all.",
            "We made 6 updates. One more failed, and we put the old version back.",
            "We also found and fixed one other security problem.",
        ]
    );
    assert!(
        c.section("Updates")
            .unwrap()
            .contains("Class Timetable 5.3.0 failed, so we put 5.2.0 back")
    );
    assert!(
        c.section("Uptime")
            .unwrap()
            .contains("21:05 to 01:20 the next day.")
    );
    let sales = c.section("Shop sales").unwrap();
    assert!(
        sales.contains("We couldn't read November's sales."),
        "{sales}"
    );
    assert!(
        !sales.contains("sign in"),
        "what the site answered is for the person, not the client"
    );
    assert_eq!(
        words::misses(&c.facts)[0].why,
        "The site asked to sign in again."
    );

    let c = case("fresh");
    assert_eq!(
        c.summary(),
        [
            "The site was up for 100% of the 1,044 checks we made since 27\u{a0}November.",
            "We made 3 updates, and every one of them worked.",
            "We found no known security problems.",
        ]
    );
    assert_eq!(c.figures()[0].1, "Not measured in October");
    assert_eq!(c.figures()[1].1, "We started on 27 November");
    assert!(
        c.section("Speed")
            .unwrap()
            .contains("so it starts in December's report")
    );
    assert_eq!(c.section("Published"), None, "nothing to say, so not there");

    let c = case("many");
    let s = c.summary();
    assert!(
        s[0].starts_with("One security problem is still open. It is in Room Notes on The Fox."),
        "{s:?}"
    );
    assert!(
        s[1].contains("Two of them went down, for 1\u{a0}h 20\u{a0}min in all."),
        "{s:?}"
    );
    let g = c.doc().glance.unwrap();
    assert_eq!(g.rows.len(), 13);
    assert_eq!(
        plain(&g.say),
        "The Fox has a security problem still open. The Bell and The Wheatsheaf went down during the month."
    );
}

#[test]
fn one_none_and_many_are_said_as_people_say_them() {
    let mut c = case("fresh");
    c.site().updates.truncate(1);
    assert_eq!(c.summary()[1], "We made 1 update, and it worked.");
    c.site().updates.clear();
    assert!(!c.summary().iter().any(|l| l.contains("update")));
    assert_eq!(c.section("Updates"), None);
    // Nothing found is not "0 found, 0 open".
    assert_eq!(c.figures()[2].0, "None found");
    c.site().posts = Read::Got(Posts::default());
    assert_eq!(c.section("Published"), None);
    let live = words::live(&c.facts);
    let why = |p: &str| {
        live.iter()
            .find(|l| l.part == p)
            .map(|l| (l.live, l.why.as_str()))
    };
    assert_eq!(why("store"), Some((false, "No shop")));
    assert_eq!(why("published"), Some((false, "Nothing new")));
    assert_eq!(why("uptime"), Some((true, "")));
}

#[test]
fn a_month_nobody_or_half_measured_says_so() {
    let mut c = case("base");
    c.facts.sites.truncate(1);
    // The computer was only on for the first half of the month.
    c.site().days.truncate(14);
    let s = c.summary();
    assert!(
        s[0].contains("We could check on 14 of the 30 days."),
        "{s:?}"
    );
    let up = c.section("Uptime").unwrap();
    assert!(up.contains("on 14 of the 30 days"), "{up}");
    assert!(
        c.method().contains("It was off on 16 days."),
        "{}",
        c.method()
    );
    c.site().outages.clear();
    c.site().days.iter_mut().for_each(|d| d.up = d.checks);
    let up = c.section("Uptime").unwrap();
    assert!(
        up.contains("up every time we checked") && !up.contains("didn't go down"),
        "{up}"
    );
    // Not at all.
    c.site().days.clear();
    c.site().security = Security::default();
    let s = c.summary();
    assert_eq!(
        s[0],
        "We have no checks of the site in November, so this report can't say how long it was up."
    );
    assert!(!s.iter().any(|l| l.contains("no known security")), "{s:?}");
    let f = c.figures();
    assert_eq!(
        (f[0].0.as_str(), f[2].0.as_str(), f[3].0.as_str()),
        ("Not measured", "Not checked", "Not measured")
    );
    assert_eq!(c.section("Speed"), None);
    // October half measured, or not at all: the figure says how much it is of.
    let mut c = case("base");
    c.facts.sites.truncate(1);
    c.site().days_before.retain(|d| d.day >= 28);
    assert!(
        c.figures()[0].1.ends_with("since 28 October"),
        "{:?}",
        c.figures()
    );
    c.site().days_before = vec![];
    assert_eq!(c.figures()[0].1, "Not measured in October");
    // Two sites, one new in November: together they have no October.
    let mut c = case("base");
    c.facts.sites[1].days_before.clear();
    assert_eq!(c.figures()[0].1, "Not every site was measured in October");
}

#[test]
fn a_site_down_all_month_is_not_rounded_away() {
    let mut c = case("base");
    c.facts.sites.truncate(1);
    let (from, made) = (stamp(10, 28, 9, 0, &c.facts), c.facts.made);
    let s = c.site();
    s.days.iter_mut().for_each(|d| (d.up, d.ms) = (0, 0));
    s.outages = vec![Outage {
        from,
        to: None,
        cut: false,
        why: "The server didn't answer.".into(),
    }];
    let l = c.summary();
    assert_eq!(
        l[0],
        "The site was still down when we made this report on 1 December. It went down on 28 October at 09:00."
    );
    assert_eq!(
        l[1],
        "The site was down at every one of the 8,472 checks we made in November."
    );
    assert_eq!(c.figures()[0].0, "0%");
    let up = c.section("Uptime").unwrap();
    assert!(
        up.contains("Down at every check") && up.contains("and still down on 1 December"),
        "{up}"
    );
    assert!(
        up.contains("at least 30 days") && up.contains("in November"),
        "{up}"
    );
    assert!(c.section("Speed").unwrap().contains("never answered"));
    // One good check is not "0%", and one bad one is not "100%".
    let c2 = |ok, all| words::percent(ok, all);
    assert_eq!(
        (c2(1, 100_000), c2(99_999, 100_000)),
        ("under 0.01%".into(), "99.99%".into())
    );
    assert_eq!((c2(5, 5), c2(0, 5)), ("100%".into(), "0%".into()));
    // Checks stopped while it was down: how long is only known in part.
    let to = Some(stamp(11, 4, 10, 0, &c.facts));
    c.site().outages = vec![Outage {
        from: stamp(11, 4, 9, 0, &c.facts),
        to,
        cut: true,
        why: String::new(),
    }];
    c.site().days[10].up = 200;
    c.facts.made = made;
    let up = c.section("Uptime").unwrap();
    assert!(
        up.contains("still down at 10:00, when our checks stopped")
            && up.contains("at least 1 hour"),
        "{up}"
    );
    assert!(
        c.summary()[0].contains("for at least 1 hour"),
        "{:?}",
        c.summary()
    );
}

#[test]
fn times_across_a_clock_change_say_why_they_look_wrong() {
    let mut c = case("base");
    c.facts.sites.truncate(1);
    let from = stamp(11, 5, 1, 50, &c.facts);
    // 20 minutes later the clock says 01:10.
    let to = Stamp {
        h: 1,
        min: 10,
        at: from.at + 1200,
        ..from
    };
    c.site().outages = vec![Outage {
        from,
        to: Some(to),
        cut: false,
        why: String::new(),
    }];
    let up = c.section("Uptime").unwrap();
    assert!(
        up.contains("01:50 to 01:10, as the clocks went back.") && up.contains("20 minutes"),
        "{up}"
    );
    let to = Stamp {
        h: 3,
        min: 10,
        at: from.at + 1200,
        ..from
    };
    c.site().outages[0].to = Some(to);
    assert!(
        c.section("Uptime")
            .unwrap()
            .contains("as the clocks went forward")
    );
}

#[test]
fn an_update_that_did_not_last_is_not_counted_as_made() {
    let mut c = case("fresh");
    let first = c.site().updates[0].clone();
    let on = |d, f: &Facts| stamp(11, d, 9, 0, f);
    let u = |fate, to: &str, on| Update {
        kind: Kind::Plugin,
        id: "x".into(),
        name: "Class Timetable".into(),
        from: Some("5.2.0".into()),
        to: Some(to.into()),
        on,
        fate,
        by_ai: false,
    };
    let f = c.facts.clone();
    // Updated, then a person put the old version back.
    c.site().updates = vec![
        first.clone(),
        u(Fate::Done, "5.3.0", on(27, &f)),
        u(Fate::Restored, "5.2.0", on(28, &f)),
    ];
    assert_eq!(
        c.summary()[1],
        "We made 1 update. One more went in, and we later put the old version back."
    );
    let s = c.section("Updates").unwrap();
    assert!(s.contains("We put Class Timetable back to 5.2.0"), "{s}");
    assert!(
        s.contains(
            "We had updated it to 5.3.0 on 27 November. We put the old version back on 28 November."
        ),
        "{s}"
    );
    assert_eq!(words::in_place(&c.site().updates), 1);
    // It failed twice, then went in: only that is worth a word.
    c.site().updates = vec![
        u(Fate::Failed, "5.3.0", on(27, &f)),
        u(Fate::Failed, "5.3.0", on(28, &f)),
        u(Fate::Done, "5.3.0", on(29, &f)),
    ];
    assert_eq!(c.summary()[1], "We made 1 update, and it worked.");
    c.site().updates.pop();
    assert_eq!(
        c.summary()[1],
        "We tried one update. It isn't in place now."
    );
    assert!(
        c.section("Updates")
            .unwrap()
            .contains("We tried it twice, last on 28 November.")
    );
    // It broke the site and could not be put back.
    c.site().updates = vec![first, u(Fate::Unsure, "5.3.0", on(27, &f))];
    assert_eq!(
        c.summary()[1],
        "We made 1 update. One more is in place, but didn't end cleanly."
    );
    // An AI planned it and a person said yes.
    c.site().updates = vec![Update {
        by_ai: true,
        ..u(Fate::Done, "5.3.0", on(27, &f))
    }];
    assert!(
        c.method().contains(
            "One of them was planned by an AI assistant and approved by a person before it ran."
        ),
        "{}",
        c.method()
    );
}

#[test]
fn security_never_says_more_than_was_looked_at() {
    let mut c = case("fresh");
    c.site().security.partial = c.site().security.scans;
    assert!(
        !c.summary().iter().any(|l| l.contains("no known")),
        "the lists never answered"
    );
    assert_eq!(c.figures()[2].0, "Not checked");
    let mut c = case("fresh");
    // Files that differ are for the agency, not the client: the report is the same without.
    let without = c.doc();
    c.site().security.changed = vec!["WordPress".into()];
    assert_eq!(c.doc(), without);
    let name = c.site().name.clone();
    assert_eq!(words::differs(&c.facts), [(name, "WordPress".into())]);
    // One from before, fixed by somebody else.
    let mut c = case("base");
    c.facts.sites.truncate(1);
    c.site().updates.clear();
    c.site().security.problems[0].is_new = false;
    let l = c.summary();
    assert_eq!(
        l[1],
        "One security problem from before November is now fixed."
    );
    let s = c.section("Security").unwrap();
    assert!(
        s.contains("One problem from before November, now fixed."),
        "{s}"
    );
    assert!(!s.contains("We updated"), "not ours to claim: {s}");
    assert_eq!(c.figures()[2].0, "0 found, 0 open");
    // Removed, not fixed.
    c.site().security.problems[0].gone_to = None;
    assert!(c.section("Security").unwrap().contains("Gone."));
}

#[test]
fn a_month_that_is_not_over_is_not_compared_as_if_it_were() {
    let mut c = case("base");
    c.facts.made = stamp(11, 14, 12, 0, &c.facts);
    c.facts.sites.iter_mut().for_each(|s| s.days.truncate(14));
    let d = c.doc();
    assert_eq!(d.month, "1 to 14 November 2026");
    let s = c.summary();
    assert!(
        s[0].contains("in November so far") && !s[0].contains("We could check"),
        "{s:?}"
    );
    assert_eq!(
        s[3],
        "The shop took £8,428.00 from 215 paid orders in November so far."
    );
    assert_eq!(c.figures()[1].1, "18 in all of October");
    let Part::Strip { days, .. } = &d.sites[0].sections[0].groups[0][1] else {
        panic!()
    };
    assert_eq!(
        days[13..16],
        [
            crate::doc::Day::Up,
            crate::doc::Day::Later,
            crate::doc::Day::Later
        ]
    );
}

#[test]
fn a_shop_without_decimals_or_orders_or_a_readable_amount() {
    let mut c = case("base");
    c.facts.sites.remove(0);
    let sales = |c: &mut Case, now: &str, orders, before: &str, cur: &str| {
        let s = |revenue: &str, orders| Sales {
            currency: cur.into(),
            revenue: revenue.into(),
            orders,
        };
        c.site().store = Read::Got(Store {
            now: s(now, orders),
            before: Some(s(before, 2)),
            out_of_stock: 0,
        });
    };
    sales(&mut c, "125000", 3, "100000", "JPY");
    let s = c.section("Shop sales").unwrap();
    assert!(
        s.contains("¥125,000")
            && s.contains("+¥25,000")
            && s.contains("25.0%")
            && s.contains("¥41,667"),
        "{s}"
    );
    sales(&mut c, "0.00", 0, "50.00", "EUR");
    assert!(
        c.summary()
            .last()
            .unwrap()
            .contains("took no paid orders in November")
    );
    assert!(
        c.section("Shop sales").unwrap().contains("down  100.0%"),
        "{}",
        c.section("Shop sales").unwrap()
    );
    sales(&mut c, "lots", 3, "50.00", "EUR");
    assert!(
        c.section("Shop sales")
            .unwrap()
            .contains("We couldn't read November's sales.")
    );
    // Another currency last month is not a rise or a fall.
    sales(&mut c, "10.00", 1, "50.00", "EUR");
    if let Read::Got(s) = &mut c.site().store {
        s.before.as_mut().unwrap().currency = "GBP".into();
    }
    let s = c.section("Shop sales").unwrap();
    assert!(
        !s.contains("GBP") && !s.contains("£") && s.contains("The shop took  €10.00"),
        "{s}"
    );
    // On a phone the web page never cuts an amount in two: "£8,428.0" over "0" is another one.
    let h = crate::html(&case("base").doc());
    assert!(
        h.contains("<td class=\"r\">£8,428.00</td>") && h.contains(".r,.n{white-space:nowrap}")
    );
}

#[test]
fn a_report_made_again_says_which_figures_changed() {
    let c = case("base");
    let old = words::figures(&c.facts);
    let mut f = c.facts.clone();
    f.sites[0].updates.pop();
    f.sites.iter_mut().for_each(|s| s.name.push('!'));
    let new = words::figures(&f);
    assert_eq!(
        words::changed(&old, &new),
        [("Updates made".into(), "23".into(), "22".into())]
    );
    assert!(words::changed(&old, &old).is_empty());
}

// ---- Every sentence with a number, a list or a range, for none, one, two and many

const N: [usize; 4] = [0, 1, 2, 5];

/// One site with a whole, quiet November behind it.
fn quiet() -> Case {
    let mut c = case("base");
    c.facts.sites.truncate(1);
    let s = c.site();
    s.name = "Bakery".into();
    s.days
        .iter_mut()
        .for_each(|d| (d.checks, d.up) = (288, 288));
    s.outages.clear();
    s.updates.clear();
    s.security.problems.clear();
    s.security_before.problems.clear();
    (s.posts, s.store, s.search) = (Read::Off, Read::Off, Read::Off);
    c
}

/// `n` checks of a site added on 26 November, on that day.
fn young(n: usize) -> Case {
    let mut c = quiet();
    let f = c.facts.clone();
    c.facts.made = stamp(11, 26, 12, 0, &f);
    c.site().added = stamp(11, 26, 9, 0, &f);
    c.site().days_before.clear();
    c.site().days = few(26, n);
    c
}

fn few(day: u32, n: usize) -> Vec<Checked> {
    let checks = n as i64;
    let one = Checked {
        day,
        checks,
        up: checks,
        ms: checks * 500,
    };
    if n == 0 { vec![] } else { vec![one] }
}

/// `n` sites, each as `make` leaves it.
fn sites(n: usize, make: impl Fn(usize, &mut Site)) -> Case {
    let mut c = quiet();
    let s = c.facts.sites.remove(0);
    for i in 0..n {
        let mut s = s.clone();
        s.name = [
            "Ash", "Birch", "Cedar", "Dogwood", "Elm", "Fir", "Gorse", "Hazel",
        ][i]
            .into();
        s.url = format!("https://{}.example", s.name.to_lowercase());
        make(i, &mut s);
        c.facts.sites.push(s);
    }
    c
}

fn down(n: usize, mins: i64) -> Vec<Outage> {
    let f = case("base").facts;
    (0..n as u32)
        .map(|i| {
            let from = stamp(11, 3 + i, 9, 0, &f);
            let to = Stamp {
                h: 9 + (mins / 60) as u32,
                min: (mins % 60) as u32,
                at: from.at + mins * 60,
                ..from
            };
            Outage {
                from,
                to: Some(to),
                cut: false,
                why: String::new(),
            }
        })
        .collect()
}

fn tried(n: usize, kind: Kind, fate: Fate) -> Vec<Update> {
    let f = case("base").facts;
    (0..n)
        .map(|i| Update {
            kind,
            id: format!("p{i}"),
            name: format!("Thing {i}"),
            from: Some("1".into()),
            to: Some("2".into()),
            on: stamp(11, 9, 9, 0, &f),
            fate,
            by_ai: true,
        })
        .collect()
}

fn holes(n: usize, open: usize, is_new: bool) -> Vec<Problem> {
    let f = case("base").facts;
    (0..n)
        .map(|i| Problem {
            wordpress: false,
            offer: None,
            item: format!("p{i}"),
            name: format!("Thing {i}"),
            title: "A hole".into(),
            severity: None,
            installed: "1".into(),
            fixed_in: Some("2".into()),
            found: stamp(if is_new { 11 } else { 10 }, 9, 9, 0, &f),
            is_new,
            gone: (i >= open).then(|| stamp(11, 10, 9, 0, &f)),
            gone_to: Some("2".into()),
        })
        .collect()
}

/// The sentences of one section, without its tables and charts.
fn said(c: &Case, title: &str) -> String {
    let d = c.doc();
    let s = d.sites[0].sections.iter().find(|s| s.title == title);
    let parts = s.into_iter().flat_map(|s| s.groups.iter().flatten());
    let lines = parts.filter_map(|p| match p {
        Part::Say { runs } | Part::Words { runs } => Some(plain(runs)),
        Part::Problem { title, plain, .. } if s.unwrap().title == "Updates" => {
            Some(format!("{title}: {plain}"))
        }
        _ => None,
    });
    lines.collect::<Vec<_>>().join(" ")
}

/// How one thing was measured, on the last page.
fn how(c: &Case, title: &str) -> String {
    let back = c.doc().back;
    let parts = back.iter().flat_map(|s| s.groups.iter().flatten());
    let mut rows = parts.filter_map(|p| match p {
        Part::Method { what, how } if what == title => Some(how.clone()),
        _ => None,
    });
    rows.next().unwrap_or_default()
}

fn figure(c: &Case, i: usize) -> String {
    let (now, before) = c.figures().swap_remove(i);
    format!("{now} / {before}")
}

/// What no count, list or range may read like.
fn odd(t: &str) -> Option<String> {
    let w: Vec<&str> = t
        .split(|c: char| c.is_whitespace())
        .map(|w| w.trim_matches(['.', ',', ':', '(', ')']))
        .collect();
    let plural = |x: &str| x.len() > 2 && x.ends_with('s') && !["was", "has", "is"].contains(&x);
    let bad = |i: usize| {
        let at = |k: usize| w.get(i + k).copied().unwrap_or("");
        (["1", "one", "One"].contains(&at(0)) && (plural(at(1)) || at(1) == "were"))
            || (at(0) == "from" && at(2) == "to" && at(1) == at(3) && !at(1).is_empty())
            || (at(0) == "the" && at(1) == "1")
            || (at(0) == "0" && plural(at(1)))
            || (at(0) == "all" && ["1", "2", "one", "two"].contains(&at(1)))
            || (["2", "5"].contains(&at(0)) && ["check", "time", "day", "update"].contains(&at(1)))
    };
    (0..w.len())
        .find(|i| bad(*i))
        .map(|i| w[i..w.len().min(i + 5)].join(" "))
}

#[test]
fn less_than_a_day_of_checks_makes_no_percentage_or_average() {
    // A day at every 5 minutes is 288, and at every 10 minutes 144.
    for (every, day) in [(5, 288), (10, 144)] {
        for (n, is) in [(day - 1, false), (day, true)] {
            let mut c = young(n);
            c.facts.every = every;
            // The month before is held to the same.
            c.site().days_before = few(30, n);
            let uptime = figure(&c, 0);
            assert_eq!(uptime.contains('%'), is, "{n} at {every}: {uptime}");
            assert_eq!(uptime.matches('%').count(), if is { 2 } else { 0 });
            assert_eq!(
                figure(&c, 3).matches("0.50 seconds").count(),
                if is { 2 } else { 0 }
            );
            let all = [c.summary().join(" "), said(&c, "Uptime"), said(&c, "Speed")];
            assert_eq!(all[0].contains('%'), is, "{all:?}");
            assert_eq!(
                all[1].matches('%').count(),
                if is { 2 } else { 0 },
                "{all:?}"
            );
            assert_eq!(all[2].contains("0.50 s"), is, "{all:?}");
        }
    }
    // Each site on its own: two halves of a day are not a day, and neither is in the total.
    let c = sites(7, |i, s| {
        if i < 6 {
            s.days = few(26, 200);
            s.outages = down((i == 0) as usize, 25);
        }
    });
    let rows = c.doc().glance.unwrap().rows;
    let row = |i: usize| text_of(&serde_json::to_value(&rows[i]).unwrap());
    assert!(
        row(0).contains("Too few checks to say down 25 minutes"),
        "{}",
        row(0)
    );
    assert!(row(0).ends_with('–') && !row(1).contains('%'), "{}", row(0));
    assert!(
        row(6).contains("100%") && row(7).contains("100%"),
        "{}",
        row(7)
    );
    assert!(
        row(6).contains("0.91 s") && row(7).contains("0.91 s"),
        "{}",
        row(7)
    );

    // Down for real on its first day: told, with its times.
    let mut c = young(12);
    c.site().days[0].up = 7;
    c.site().outages = down(1, 25);
    let up = c.section("Uptime").unwrap();
    assert!(
        up.contains("09:00 to 09:25.") && up.contains("25 minutes"),
        "{up}"
    );
    assert!(!up.contains('%') && !up.contains("up at every"), "{up}");
    c.site().days[0].up = 0;
    assert!(c.summary()[0].ends_with("It was down at every check so far."));
    // The words sit where a percentage would, in line with the name of the row.
    let at = |c: &Case, t: &str| {
        let pages = check("young", &c.doc()).placed();
        let hit = pages[0].iter().find(|p| p.0.trim() == t);
        hit.unwrap_or_else(|| panic!("no {t:?} in {:?}", pages[0]))
            .2
    };
    let (c, whole) = (young(1), young(288));
    assert!((at(&c, "Too early to say") - at(&whole, "100%")).abs() < 0.5);
    assert!((at(&c, "Updates made") - at(&whole, "Updates made")).abs() < 0.5);
}

#[test]
fn every_count_list_and_range_reads_right_for_none_one_two_and_many() {
    type Read1 = fn(&Case) -> String;
    let top: Read1 = |c| {
        let usual = [
            "The site was up for 100% of the 8,640 checks we made in November.",
            "We found no known security problems.",
        ];
        let lines = c.summary().into_iter();
        let own = lines.filter(|l| !usual.contains(&l.replace('\u{a0}', " ").as_str()));
        own.collect::<Vec<_>>().join(" ")
    };
    let up: Read1 = |c| said(c, "Uptime");
    let speed: Read1 = |c| said(c, "Speed");
    let updates: Read1 = |c| said(c, "Updates");
    let safe: Read1 = |c| said(c, "Security");
    let posts: Read1 = |c| said(c, "Published");
    let shop: Read1 = |c| said(c, "Shop sales");
    let google: Read1 = |c| said(c, "Google search");
    let how_up: Read1 = |c| how(c, "Uptime");
    let how_updates: Read1 = |c| how(c, "Updates");
    let how_safe: Read1 = |c| how(c, "Security");
    let covers: Read1 = |c| c.doc().covers;
    let month: Read1 = |c| c.doc().month;
    let glance: Read1 = |c| plain(&c.doc().glance.unwrap().say);
    let row: Read1 = |c| {
        let g = c.doc().glance.unwrap();
        text_of(&serde_json::to_value(&g.rows[0][1..]).unwrap())
    };
    let alt: Read1 = |c| match &c.doc().sites[0].sections[0].groups[0][1] {
        Part::Strip { alt, .. } => alt.clone(),
        _ => unreachable!(),
    };
    let fig_up: Read1 = |c| figure(c, 0);
    let fig_updates: Read1 = |c| figure(c, 1);
    let fig_safe: Read1 = |c| figure(c, 2);
    let fig_speed: Read1 = |c| figure(c, 3);
    let differs: Read1 = |c| {
        let d = words::differs(&c.facts).into_iter();
        d.map(|(site, what)| format!("{what} on {site}")).collect()
    };
    let with = |set: fn(&mut Site, usize)| {
        move |n: usize| {
            let mut c = quiet();
            set(c.site(), n);
            c
        }
    };
    let sales = |orders: usize, out: usize| {
        let s = |orders: usize| Sales {
            currency: "GBP".into(),
            revenue: format!("{orders}0.00"),
            orders: orders as i64,
        };
        Read::Got(Store {
            now: s(orders),
            before: Some(s(1)),
            out_of_stock: out as i64,
        })
    };
    let found = |clicks: usize, shown: usize| {
        Read::Got(Search {
            clicks: clicks as i64,
            shown: shown as i64,
            before: None,
            top: vec![],
        })
    };
    type Row<'a> = (
        &'a str,
        Box<dyn Fn(usize) -> Case + 'a>,
        Read1,
        [&'a str; 4],
    );
    let table: Vec<Row> = vec![
        (
            "checks since a day ago, first page",
            Box::new(young),
            top,
            [
                "We have no checks of the site in November so far, so this report can't say how long it was up.",
                "We started checking the site on 26 November, too recently for an uptime figure. It was up at every check so far.",
                "We started checking the site on 26 November, too recently for an uptime figure. It was up at every check so far.",
                "We started checking the site on 26 November, too recently for an uptime figure. It was up at every check so far.",
            ],
        ),
        (
            "checks since a day ago, the site",
            Box::new(young),
            up,
            [
                "Not measured in November so far. We have no checks of this site from that time.",
                "We started checking the site on 26 November, too recently for an uptime figure. It was up at every check so far.",
                "We started checking the site on 26 November, too recently for an uptime figure. It was up at every check so far.",
                "We started checking the site on 26 November, too recently for an uptime figure. It was up at every check so far.",
            ],
        ),
        (
            "checks since a day ago, speed",
            Box::new(young),
            speed,
            [
                "",
                "We started checking the site on 26 November, too recently for an average speed. Google's PageSpeed test on a phone scored the page 86 out of 100 on 30 November.",
                "We started checking the site on 26 November, too recently for an average speed. Google's PageSpeed test on a phone scored the page 86 out of 100 on 30 November.",
                "We started checking the site on 26 November, too recently for an average speed. Google's PageSpeed test on a phone scored the page 86 out of 100 on 30 November.",
            ],
        ),
        (
            "checks since a day ago, uptime figure",
            Box::new(young),
            fig_up,
            [
                "Not measured / Not measured in October",
                "Too early to say / Not measured in October",
                "Too early to say / Not measured in October",
                "Too early to say / Not measured in October",
            ],
        ),
        (
            "checks since a day ago, speed figure",
            Box::new(young),
            fig_speed,
            [
                "Not measured / Not measured in October",
                "Too early to say / Not measured in October",
                "Too early to say / Not measured in October",
                "Too early to say / Not measured in October",
            ],
        ),
        (
            "checks since a day ago, method",
            Box::new(young),
            how_up,
            [
                "We load the home page every 5 minutes while our monitoring computer is on. A site counts as down only after three failed tries in a row.",
                "We load the home page every 5 minutes while our monitoring computer is on. That made 1 check on 26 November. A site counts as down only after three failed tries in a row.",
                "We load the home page every 5 minutes while our monitoring computer is on. That made 2 checks on 26 November. A site counts as down only after three failed tries in a row.",
                "We load the home page every 5 minutes while our monitoring computer is on. That made 5 checks on 26 November. A site counts as down only after three failed tries in a row.",
            ],
        ),
        (
            "few checks of an old site",
            Box::new(with(|s, n| s.days = few(26, n))),
            top,
            [
                "We have no checks of the site in November, so this report can't say how long it was up.",
                "We made too few checks of the site in November for an uptime figure. It was up at every check.",
                "We made too few checks of the site in November for an uptime figure. It was up at every check.",
                "We made too few checks of the site in November for an uptime figure. It was up at every check.",
            ],
        ),
        (
            "few checks of an old site, its part",
            Box::new(with(|s, n| s.days = few(26, n))),
            up,
            [
                "Not measured in November. We have no checks of this site from that time.",
                "We made too few checks of the site in November for an uptime figure. It was up at every check. In October it was 99.86%.",
                "We made too few checks of the site in November for an uptime figure. It was up at every check. In October it was 99.86%.",
                "We made too few checks of the site in November for an uptime figure. It was up at every check. In October it was 99.86%.",
            ],
        ),
        (
            "few checks of an old site, speed",
            Box::new(with(|s, n| s.days = few(26, n))),
            speed,
            [
                "",
                "We made too few checks of the site in November for an average speed. Google's PageSpeed test on a phone scored the page 86 out of 100 on 30 November.",
                "We made too few checks of the site in November for an average speed. Google's PageSpeed test on a phone scored the page 86 out of 100 on 30 November.",
                "We made too few checks of the site in November for an average speed. Google's PageSpeed test on a phone scored the page 86 out of 100 on 30 November.",
            ],
        ),
        (
            "few checks of an old site, figures",
            Box::new(with(|s, n| s.days = few(26, n))),
            fig_up,
            [
                "Not measured / 99.86% in October",
                "Too few checks to say / 99.86% in October",
                "Too few checks to say / 99.86% in October",
                "Too few checks to say / 99.86% in October",
            ],
        ),
        (
            "few checks the month before",
            Box::new(with(|s, n| s.days_before = few(26, n))),
            fig_up,
            [
                "100% / Not measured in October",
                "100% / Too few checks in October",
                "100% / Too few checks in October",
                "100% / Too few checks in October",
            ],
        ),
        (
            "few checks the month before, speed",
            Box::new(with(|s, n| s.days_before = few(26, n))),
            fig_speed,
            [
                "0.91 seconds / Not measured in October",
                "0.91 seconds / Too few checks in October",
                "0.91 seconds / Too few checks in October",
                "0.91 seconds / Too few checks in October",
            ],
        ),
        (
            "few checks the month before, the site",
            Box::new(with(|s, n| s.days_before = few(26, n))),
            up,
            [
                "Up for 100% of 8,640 checks. There is no October figure to compare with. The site didn't go down this month.",
                "Up for 100% of 8,640 checks. There is no October figure to compare with. The site didn't go down this month.",
                "Up for 100% of 8,640 checks. There is no October figure to compare with. The site didn't go down this month.",
                "Up for 100% of 8,640 checks. There is no October figure to compare with. The site didn't go down this month.",
            ],
        ),
        (
            "failed checks of twelve",
            Box::new(|n| {
                let mut c = young(12);
                c.site().days[0].up -= n as i64;
                c
            }),
            top,
            [
                "We started checking the site on 26 November, too recently for an uptime figure. It was up at every check so far.",
                "We started checking the site on 26 November, too recently for an uptime figure. It was down at 1 of the 12 checks so far.",
                "We started checking the site on 26 November, too recently for an uptime figure. It was down at 2 of the 12 checks so far.",
                "We started checking the site on 26 November, too recently for an uptime figure. It was down at 5 of the 12 checks so far.",
            ],
        ),
        (
            "outages of a site with few checks",
            Box::new(|n| {
                let mut c = young(12);
                c.site().days[0].up -= (n > 0) as i64;
                c.site().outages = down(n, 10);
                c
            }),
            top,
            [
                "We started checking the site on 26 November, too recently for an uptime figure. It was up at every check so far.",
                "We started checking the site on 26 November, too recently for an uptime figure. It was down once, for 10 minutes.",
                "We started checking the site on 26 November, too recently for an uptime figure. It was down twice, for 20 minutes in all.",
                "We started checking the site on 26 November, too recently for an uptime figure. It was down 5 times, for 50 minutes in all.",
            ],
        ),
        (
            "outages",
            Box::new(with(|s, n| s.outages = down(n, 10))),
            top,
            [
                "",
                "The site was up for 100% of the 8,640 checks we made in November. It was down once, for 10 minutes.",
                "The site was up for 100% of the 8,640 checks we made in November. It was down twice, for 20 minutes in all.",
                "The site was up for 100% of the 8,640 checks we made in November. It was down 5 times, for 50 minutes in all.",
            ],
        ),
        (
            "outages in the figures of days",
            Box::new(with(|s, n| s.days[..n].iter_mut().for_each(|d| d.up -= 1))),
            alt,
            [
                "Uptime for each day of November. No day had downtime.",
                "Uptime for each day of November. Down for some or all of 1 November.",
                "Uptime for each day of November. Down for some or all of 1 November and 2 November.",
                "Uptime for each day of November. Down for some or all of 1 November, 2 November, 3 November, 4 November and 5 November.",
            ],
        ),
        (
            "minutes down on each site",
            Box::new(|n| sites(2, |_, s| s.outages = down(1, n as i64))),
            top,
            [
                "Both sites were up for 100% of the 17,280 checks we made in November. Each was down once, for 1 minute.",
                "Both sites were up for 100% of the 17,280 checks we made in November. Each was down once, for 1 minute.",
                "Both sites were up for 100% of the 17,280 checks we made in November. Each was down once, for 2 minutes.",
                "Both sites were up for 100% of the 17,280 checks we made in November. Each was down once, for 5 minutes.",
            ],
        ),
        (
            "minutes down, not the same",
            Box::new(|n| sites(2, |i, s| s.outages = down(1, (n + i) as i64))),
            top,
            [
                "Both sites were up for 100% of the 17,280 checks we made in November. Each was down once, for 1 minute.",
                "Both sites were up for 100% of the 17,280 checks we made in November. Each was down once, for 1 and 2 minutes.",
                "Both sites were up for 100% of the 17,280 checks we made in November. Each was down once, for 2 and 3 minutes.",
                "Both sites were up for 100% of the 17,280 checks we made in November. Each was down once, for 5 and 6 minutes.",
            ],
        ),
        (
            "hours down",
            Box::new(|n| sites(1, |_, s| s.outages = down(1, 60 * n as i64))),
            top,
            [
                "The site was up for 100% of the 8,640 checks we made in November. It was down once, for 1 minute.",
                "The site was up for 100% of the 8,640 checks we made in November. It was down once, for 1 hour.",
                "The site was up for 100% of the 8,640 checks we made in November. It was down once, for 2 hours.",
                "The site was up for 100% of the 8,640 checks we made in November. It was down once, for 5 hours.",
            ],
        ),
        (
            "days measured",
            Box::new(with(|s, n| {
                s.days.drain(n..);
            })),
            top,
            [
                "We have no checks of the site in November, so this report can't say how long it was up.",
                "The site was up for 100% of the 288 checks we made in November. We could check on 1 of the 30 days.",
                "The site was up for 100% of the 576 checks we made in November. We could check on 2 of the 30 days.",
                "The site was up for 100% of the 1,440 checks we made in November. We could check on 5 of the 30 days.",
            ],
        ),
        (
            "days measured, the site",
            Box::new(with(|s, n| {
                s.days.drain(n..);
            })),
            up,
            [
                "Not measured in November. We have no checks of this site from that time.",
                "Up for 100% of 288 checks on 1 of the 30 days. In October it was 99.86%. The site was up every time we checked.",
                "Up for 100% of 576 checks on 2 of the 30 days. In October it was 99.86%. The site was up every time we checked.",
                "Up for 100% of 1,440 checks on 5 of the 30 days. In October it was 99.86%. The site was up every time we checked.",
            ],
        ),
        (
            "days not measured",
            Box::new(with(|s, n| {
                s.days.drain(9..9 + n);
            })),
            alt,
            [
                "Uptime for each day of November. No day had downtime.",
                "Uptime for each day of November. No day had downtime. 1 day was not measured.",
                "Uptime for each day of November. No day had downtime. 2 days were not measured.",
                "Uptime for each day of November. No day had downtime. 5 days were not measured.",
            ],
        ),
        (
            "days off",
            Box::new(with(|s, n| {
                s.days.drain(9..9 + n);
            })),
            how_up,
            [
                "We load the home page every 5 minutes while our monitoring computer is on. That made 8,640 checks from 1 to 30 November. A site counts as down only after three failed tries in a row.",
                "We load the home page every 5 minutes while our monitoring computer is on. That made 8,352 checks from 1 to 30 November. It was off on 10 November. A site counts as down only after three failed tries in a row.",
                "We load the home page every 5 minutes while our monitoring computer is on. That made 8,064 checks from 1 to 30 November. It was off on 10 and 11 November. A site counts as down only after three failed tries in a row.",
                "We load the home page every 5 minutes while our monitoring computer is on. That made 7,200 checks from 1 to 30 November. It was off on 10, 11, 12, 13 and 14 November. A site counts as down only after three failed tries in a row.",
            ],
        ),
        (
            "days off for a part",
            Box::new(with(|s, n| {
                s.days[9..9 + n]
                    .iter_mut()
                    .for_each(|d| (d.checks, d.up) = (100, 100))
            })),
            how_up,
            [
                "We load the home page every 5 minutes while our monitoring computer is on. That made 8,640 checks from 1 to 30 November. A site counts as down only after three failed tries in a row.",
                "We load the home page every 5 minutes while our monitoring computer is on. That made 8,452 checks from 1 to 30 November. It was off for part of 10 November. A site counts as down only after three failed tries in a row.",
                "We load the home page every 5 minutes while our monitoring computer is on. That made 8,264 checks from 1 to 30 November. It was off for part of 10 and 11 November. A site counts as down only after three failed tries in a row.",
                "We load the home page every 5 minutes while our monitoring computer is on. That made 7,700 checks from 1 to 30 November. It was off for part of 10, 11, 12, 13 and 14 November. A site counts as down only after three failed tries in a row.",
            ],
        ),
        (
            "last days measured",
            Box::new(with(|s, n| {
                s.days.drain(..30 - n);
            })),
            how_up,
            [
                "We load the home page every 5 minutes while our monitoring computer is on. A site counts as down only after three failed tries in a row.",
                "We load the home page every 5 minutes while our monitoring computer is on. That made 288 checks on 30 November. A site counts as down only after three failed tries in a row.",
                "We load the home page every 5 minutes while our monitoring computer is on. That made 576 checks from 29 to 30 November. A site counts as down only after three failed tries in a row.",
                "We load the home page every 5 minutes while our monitoring computer is on. That made 1,440 checks from 26 to 30 November. A site counts as down only after three failed tries in a row.",
            ],
        ),
        (
            "last days measured, first page",
            Box::new(with(|s, n| {
                s.days.drain(..30 - n);
            })),
            top,
            [
                "We have no checks of the site in November, so this report can't say how long it was up.",
                "The site was up for 100% of the 288 checks we made since 30 November.",
                "The site was up for 100% of the 576 checks we made since 29 November.",
                "The site was up for 100% of the 1,440 checks we made since 26 November.",
            ],
        ),
        (
            "days measured the month before",
            Box::new(with(|s, n| s.days_before.truncate(n))),
            fig_up,
            [
                "100% / Not measured in October",
                "100% / 100% on 1 day of October",
                "100% / 100% on 2 days of October",
                "100% / 100% on 5 days of October",
            ],
        ),
        (
            "days measured the month before, speed",
            Box::new(with(|s, n| s.days_before.truncate(n))),
            fig_speed,
            [
                "0.91 seconds / Not measured in October",
                "0.91 seconds / 1.18 seconds on 1 day of October",
                "0.91 seconds / 1.18 seconds on 2 days of October",
                "0.91 seconds / 1.18 seconds on 5 days of October",
            ],
        ),
        (
            "minutes between checks",
            Box::new(|n| {
                let mut c = quiet();
                c.facts.every = n.max(1) as i64;
                c
            }),
            how_up,
            [
                "We load the home page every minute while our monitoring computer is on. That made 8,640 checks from 1 to 30 November. It was off for part of 30 days. A site counts as down only after three failed tries in a row.",
                "We load the home page every minute while our monitoring computer is on. That made 8,640 checks from 1 to 30 November. It was off for part of 30 days. A site counts as down only after three failed tries in a row.",
                "We load the home page every 2 minutes while our monitoring computer is on. That made 8,640 checks from 1 to 30 November. It was off for part of 30 days. A site counts as down only after three failed tries in a row.",
                "We load the home page every 5 minutes while our monitoring computer is on. That made 8,640 checks from 1 to 30 November. A site counts as down only after three failed tries in a row.",
            ],
        ),
        (
            "sites",
            Box::new(|n| sites(n + 1, |_, _| ())),
            top,
            [
                "",
                "Both sites were up for 100% of the 17,280 checks we made in November.",
                "All 3 sites were up for 100% of the 25,920 checks we made in November.",
                "All 6 sites were up for 100% of the 51,840 checks we made in November.",
            ],
        ),
        (
            "sites covered",
            Box::new(|n| sites(n + 1, |_, _| ())),
            covers,
            [
                "Covers ash.example",
                "Covers two sites: ash.example and birch.example",
                "Covers three sites: ash.example, birch.example and cedar.example",
                "Covers six sites: ash.example, birch.example, cedar.example, dogwood.example, elm.example and fir.example",
            ],
        ),
        (
            "sites with few checks beside one with enough",
            Box::new(|n| {
                sites(n + 1, |i, s| {
                    if i > 0 {
                        s.days = few(26, 9)
                    }
                })
            }),
            top,
            [
                "",
                "Ash was up for 100% of the 8,640 checks we made in November. We made too few checks of Birch in November for an uptime figure. It was up at every check.",
                "Ash was up for 100% of the 8,640 checks we made in November. We made too few checks of Birch and Cedar in November for an uptime figure. They were up at every check.",
                "Ash was up for 100% of the 8,640 checks we made in November. We made too few checks of five of the 6 sites in November for an uptime figure. They were up at every check.",
            ],
        ),
        (
            "sites with few checks and no other",
            Box::new(|n| sites(n + 1, |_, s| s.days = few(26, 9))),
            top,
            [
                "We made too few checks of the site in November for an uptime figure. It was up at every check.",
                "We made too few checks of both sites in November for an uptime figure. They were up at every check.",
                "We made too few checks of all 3 sites in November for an uptime figure. They were up at every check.",
                "We made too few checks of all 6 sites in November for an uptime figure. They were up at every check.",
            ],
        ),
        (
            "sites with no checks beside one with enough",
            Box::new(|n| {
                sites(n + 1, |i, s| {
                    if i > 0 {
                        s.days.clear()
                    }
                })
            }),
            top,
            [
                "",
                "Ash was up for 100% of the 8,640 checks we made in November. We have no checks of the other one.",
                "Ash was up for 100% of the 8,640 checks we made in November. We have no checks of the others.",
                "Ash was up for 100% of the 8,640 checks we made in November. We have no checks of the others.",
            ],
        ),
        (
            "sites with no checks beside one with few",
            Box::new(|n| sites(n + 1, |i, s| s.days = few(26, (i == 0) as usize))),
            top,
            [
                "We made too few checks of the site in November for an uptime figure. It was up at every check.",
                "We made too few checks of Ash in November for an uptime figure. It was up at every check. We have no checks of the other one.",
                "We made too few checks of Ash in November for an uptime figure. It was up at every check. We have no checks of the others.",
                "We made too few checks of Ash in November for an uptime figure. It was up at every check. We have no checks of the others.",
            ],
        ),
        (
            "sites that went down",
            Box::new(|n| sites(7, |i, s| s.outages = down((i < n) as usize, 10))),
            top,
            [
                "All 7 sites were up for 100% of the 60,480 checks we made in November.",
                "All 7 sites were up for 100% of the 60,480 checks we made in November. Ash was down once, for 10 minutes.",
                "All 7 sites were up for 100% of the 60,480 checks we made in November. Two of them went down, for 20 minutes in all.",
                "All 7 sites were up for 100% of the 60,480 checks we made in November. Five of them went down, for 50 minutes in all.",
            ],
        ),
        (
            "sites that went down, all at a glance",
            Box::new(|n| sites(7, |i, s| s.outages = down((i < n) as usize, 10))),
            glance,
            [
                "No site went down.",
                "Ash went down during the month.",
                "Ash and Birch went down during the month.",
                "Ash, Birch, Cedar, Dogwood and Elm went down during the month.",
            ],
        ),
        (
            "sites with a problem, all at a glance",
            Box::new(|n| {
                sites(7, |i, s| {
                    s.security.problems = holes((i < n) as usize, 1, true)
                })
            }),
            glance,
            [
                "No site went down.",
                "Ash has a security problem still open. No site went down.",
                "Ash and Birch have a security problem still open. No site went down.",
                "Ash, Birch, Cedar, Dogwood and Elm have a security problem still open. No site went down.",
            ],
        ),
        (
            "checks, all at a glance",
            Box::new(|n| sites(7, |_, s| s.days = few(26, n))),
            row,
            [
                "Not measured 0 None found –",
                "Too few checks to say 0 None found –",
                "Too few checks to say 0 None found –",
                "Too few checks to say 0 None found –",
            ],
        ),
        (
            "problems, all at a glance",
            Box::new(|n| sites(7, |_, s| s.security.problems = holes(n, 0, true))),
            row,
            [
                "100% 0 None found 0.91 s",
                "100% 0 1 fixed 0.91 s",
                "100% 0 2 fixed 0.91 s",
                "100% 0 5 fixed 0.91 s",
            ],
        ),
        (
            "updates",
            Box::new(with(|s, n| s.updates = tried(n, Kind::Plugin, Fate::Done))),
            top,
            [
                "",
                "We made 1 update, and it worked.",
                "We made 2 updates, and both worked.",
                "We made 5 updates, and every one of them worked.",
            ],
        ),
        (
            "plugin updates",
            Box::new(with(|s, n| s.updates = tried(n, Kind::Plugin, Fate::Done))),
            updates,
            [
                "",
                "1 plugin update.",
                "2 plugin updates.",
                "5 plugin updates.",
            ],
        ),
        (
            "theme updates beside a plugin's",
            Box::new(with(|s, n| {
                s.updates = tried(n, Kind::Theme, Fate::Done);
                s.updates.extend(tried(1, Kind::Plugin, Fate::Done));
            })),
            updates,
            [
                "1 plugin update.",
                "2 updates: 1 plugin update and 1 theme update.",
                "3 updates: 1 plugin update and 2 theme updates.",
                "6 updates: 1 plugin update and 5 theme updates.",
            ],
        ),
        (
            "WordPress updates",
            Box::new(with(|s, n| {
                s.updates = tried(n, Kind::WordPress, Fate::Done)
            })),
            updates,
            [
                "",
                "1 update: WordPress itself.",
                "2 updates: WordPress itself (twice).",
                "5 updates: WordPress itself (5 times).",
            ],
        ),
        (
            "updates put back, no other",
            Box::new(with(|s, n| {
                s.updates = tried(n, Kind::Plugin, Fate::PutBack)
            })),
            top,
            [
                "",
                "We tried one update. It failed, and we put the old version back.",
                "We tried two updates. Both failed, and we put the old versions back.",
                "We tried five updates. All of them failed, and we put the old versions back.",
            ],
        ),
        (
            "updates that failed, no other",
            Box::new(with(|s, n| {
                s.updates = tried(n, Kind::Plugin, Fate::Failed)
            })),
            top,
            [
                "",
                "We tried one update. It isn't in place now.",
                "We tried two updates. Neither is in place now.",
                "We tried five updates. None of them is in place now.",
            ],
        ),
        (
            "updates put back beside one",
            Box::new(with(|s, n| {
                s.updates = tried(n, Kind::Plugin, Fate::PutBack);
                s.updates.extend(tried(1, Kind::Theme, Fate::Done));
            })),
            top,
            [
                "We made 1 update, and it worked.",
                "We made 1 update. One more failed, and we put the old version back.",
                "We made 1 update. Two more failed, and we put the old versions back.",
                "We made 1 update. Five more failed, and we put the old versions back.",
            ],
        ),
        (
            "updates that failed beside one",
            Box::new(with(|s, n| {
                s.updates = tried(n, Kind::Plugin, Fate::Failed);
                s.updates.extend(tried(1, Kind::Theme, Fate::Done));
            })),
            top,
            [
                "We made 1 update, and it worked.",
                "We made 1 update. One more didn't go in.",
                "We made 1 update. Two more didn't go in.",
                "We made 1 update. Five more didn't go in.",
            ],
        ),
        (
            "updates undone beside one",
            Box::new(with(|s, n| {
                s.updates = tried(n, Kind::Plugin, Fate::Done);
                s.updates.extend(tried(n, Kind::Plugin, Fate::Restored));
                s.updates.extend(tried(1, Kind::Theme, Fate::Done));
            })),
            top,
            [
                "We made 1 update, and it worked.",
                "We made 1 update. One more went in, and we later put the old version back.",
                "We made 1 update. Two more went in, and we later put the old versions back.",
                "We made 1 update. Five more went in, and we later put the old versions back.",
            ],
        ),
        (
            "updates that ended badly beside one",
            Box::new(with(|s, n| {
                s.updates = tried(n, Kind::Plugin, Fate::Unsure);
                s.updates.extend(tried(1, Kind::Theme, Fate::Done));
            })),
            top,
            [
                "We made 1 update, and it worked.",
                "We made 1 update. One more is in place, but didn't end cleanly.",
                "We made 1 update. Two more are in place, but didn't end cleanly.",
                "We made 1 update. Five more are in place, but didn't end cleanly.",
            ],
        ),
        (
            "tries of one update",
            Box::new(with(|s, n| {
                s.updates = tried(n, Kind::Plugin, Fate::Failed);
                s.updates.iter_mut().for_each(|u| u.id = "same".into());
            })),
            updates,
            [
                "",
                "No update from November is in place. Thing 0 2 didn't go in: We tried it on 9 November.",
                "No update from November is in place. Thing 1 2 didn't go in: We tried it twice, last on 9 November.",
                "No update from November is in place. Thing 4 2 didn't go in: We tried it 5 times, last on 9 November.",
            ],
        ),
        (
            "updates an AI planned",
            Box::new(with(|s, n| s.updates = tried(n, Kind::Plugin, Fate::Done))),
            how_updates,
            [
                "Updates we made. Updates someone else made on the site are not counted.",
                "Updates we made. Updates someone else made on the site are not counted. One of them was planned by an AI assistant and approved by a person before it ran.",
                "Updates we made. Updates someone else made on the site are not counted. Two of them were planned by an AI assistant and approved by a person before they ran.",
                "Updates we made. Updates someone else made on the site are not counted. Five of them were planned by an AI assistant and approved by a person before they ran.",
            ],
        ),
        (
            "updates the month before",
            Box::new(with(|s, n| s.updates_before = n as i64)),
            fig_updates,
            [
                "0 / 0 in October",
                "0 / 1 in October",
                "0 / 2 in October",
                "0 / 5 in October",
            ],
        ),
        (
            "problems fixed",
            Box::new(with(|s, n| s.security.problems = holes(n, 0, true))),
            top,
            [
                "",
                "We found one security problem. It is fixed.",
                "We found two security problems. Both are fixed.",
                "We found five security problems. All are fixed.",
            ],
        ),
        (
            "problems fixed, the site",
            Box::new(with(|s, n| s.security.problems = holes(n, 0, true))),
            safe,
            [
                "No known problems. We compared every plugin, the theme and WordPress with public lists of known problems each day.",
                "One problem found, now fixed.",
                "Two problems found, both fixed.",
                "Five problems found, all fixed.",
            ],
        ),
        (
            "problems open",
            Box::new(with(|s, n| s.security.problems = holes(n, n, true))),
            top,
            [
                "",
                "One security problem is still open. It is in Thing 0. Version 2 fixes it.",
                "Two security problems are still open. They are in Thing 0 and Thing 1.",
                "Five security problems are still open. They are in 5 plugins, themes or WordPress versions.",
            ],
        ),
        (
            "problems open, the site",
            Box::new(with(|s, n| s.security.problems = holes(n, n, true))),
            safe,
            [
                "No known problems. We compared every plugin, the theme and WordPress with public lists of known problems each day.",
                "One problem found and still open.",
                "Two problems found, both still open.",
                "Five problems found, all still open.",
            ],
        ),
        (
            "problems open of five",
            Box::new(with(|s, n| s.security.problems = holes(5, n, true))),
            top,
            [
                "We found five security problems. All are fixed.",
                "One security problem is still open. It is in Thing 0. Version 2 fixes it. We also found and fixed four other security problems.",
                "Two security problems are still open. They are in Thing 0 and Thing 1. We also found and fixed three other security problems.",
                "Five security problems are still open. They are in 5 plugins, themes or WordPress versions.",
            ],
        ),
        (
            "problems open of five, the site",
            Box::new(with(|s, n| s.security.problems = holes(5, n, true))),
            safe,
            [
                "Five problems found, all fixed.",
                "Five problems found, one still open.",
                "Five problems found, two still open.",
                "Five problems found, all still open.",
            ],
        ),
        (
            "problems from before",
            Box::new(with(|s, n| s.security.problems = holes(n, 0, false))),
            top,
            [
                "",
                "One security problem from before November is now fixed.",
                "Two security problems from before November are now fixed.",
                "Five security problems from before November are now fixed.",
            ],
        ),
        (
            "problems from before, the site",
            Box::new(with(|s, n| s.security.problems = holes(n, 0, false))),
            safe,
            [
                "No known problems. We compared every plugin, the theme and WordPress with public lists of known problems each day.",
                "One problem from before November, now fixed.",
                "Two problems from before November, both fixed.",
                "Five problems from before November, all fixed.",
            ],
        ),
        (
            "problems from before beside one",
            Box::new(with(|s, n| {
                s.security.problems = holes(n, 0, false);
                s.security.problems.extend(holes(1, 0, true));
            })),
            safe,
            [
                "One problem found, now fixed.",
                "Two problems found, one from before November, both fixed.",
                "Three problems found, two from before November, all fixed.",
                "Six problems found, five from before November, all fixed.",
            ],
        ),
        (
            "problems the month before, fixed",
            Box::new(with(|s, n| {
                s.security_before.problems = holes(n, 0, false)
                    .into_iter()
                    .map(|p| Problem { is_new: true, ..p })
                    .collect()
            })),
            fig_safe,
            [
                "None found / None in October",
                "None found / 1 in October, fixed",
                "None found / 2 in October, both fixed",
                "None found / 5 in October, all fixed",
            ],
        ),
        (
            "problems the month before, open",
            Box::new(with(|s, n| {
                s.security_before.problems = holes(n, n, false)
                    .into_iter()
                    .map(|p| Problem { is_new: true, ..p })
                    .collect()
            })),
            fig_safe,
            [
                "None found / None in October",
                "None found / 1 in October, still open",
                "None found / 2 in October, both still open",
                "None found / 5 in October, all still open",
            ],
        ),
        (
            "sites scanned of three",
            Box::new(|n| {
                sites(3, |i, s| {
                    if i >= n {
                        s.security.scans = 0
                    }
                })
            }),
            top,
            [
                "All 3 sites were up for 100% of the 25,920 checks we made in November.",
                "All 3 sites were up for 100% of the 25,920 checks we made in November. We found no known security problems on the one site we checked.",
                "All 3 sites were up for 100% of the 25,920 checks we made in November. We found no known security problems on the two sites we checked.",
                "All 3 sites were up for 100% of the 25,920 checks we made in November.",
            ],
        ),
        (
            "sites scanned of three, method",
            Box::new(|n| {
                sites(3, |i, s| {
                    if i >= n {
                        s.security.scans = 0
                    }
                })
            }),
            how_safe,
            [
                "",
                "Versions on one of the three sites compared each day with public lists of known problems. The last check was on 30 November.",
                "Versions on two of the three sites compared each day with public lists of known problems. The last check was on 30 November.",
                "Versions on each site compared each day with public lists of known problems. The last check was on 30 November.",
            ],
        ),
        (
            "scans",
            Box::new(with(|s, n| s.security.scans = n as i64)),
            safe,
            [
                "We have no record of a security check in November.",
                "No known problems. We compared every plugin, the theme and WordPress with public lists of known problems once in November.",
                "No known problems. We compared every plugin, the theme and WordPress with public lists of known problems twice in November.",
                "No known problems. We compared every plugin, the theme and WordPress with public lists of known problems 5 times in November.",
            ],
        ),
        (
            "scans, method",
            Box::new(with(|s, n| s.security.scans = n as i64)),
            how_safe,
            [
                "",
                "Versions on the site compared once in November with public lists of known problems. The last check was on 30 November.",
                "Versions on the site compared twice in November with public lists of known problems. The last check was on 30 November.",
                "Versions on the site compared 5 times in November with public lists of known problems. The last check was on 30 November.",
            ],
        ),
        (
            "scans of one site, one of the other",
            Box::new(|n| {
                sites(2, |i, s| {
                    s.security.scans = if i == 0 { 1 } else { n as i64 }
                })
            }),
            how_safe,
            [
                "Versions on one of the two sites compared once in November with public lists of known problems. The last check was on 30 November.",
                "Versions on each site compared once in November with public lists of known problems. The last check was on 30 November.",
                "Versions on each site compared once or twice in November with public lists of known problems. The last check was on 30 November.",
                "Versions on each site compared 1 to 5 times in November with public lists of known problems. The last check was on 30 November.",
            ],
        ),
        (
            "scans on the first of the month",
            Box::new(|n| {
                let mut c = quiet();
                let f = c.facts.clone();
                c.facts.made = stamp(11, 1, 12, 0, &f);
                c.site().days.truncate(1);
                c.site().security.scans = n as i64;
                c
            }),
            safe,
            [
                "We have no record of a security check in November so far.",
                "No known problems. We compared every plugin, the theme and WordPress with public lists of known problems once in November so far.",
                "No known problems. We compared every plugin, the theme and WordPress with public lists of known problems twice in November so far.",
                "No known problems. We compared every plugin, the theme and WordPress with public lists of known problems 5 times in November so far.",
            ],
        ),
        (
            "scans without an answer, of five",
            Box::new(with(|s, n| {
                (s.security.scans, s.security.partial) = (5, n as i64)
            })),
            how_safe,
            [
                "Versions on the site compared 5 times in November with public lists of known problems. The last check was on 30 November.",
                "Versions on the site compared 5 times in November with public lists of known problems. The last check was on 30 November. In one of them the lists didn't answer for everything.",
                "Versions on the site compared 5 times in November with public lists of known problems. The last check was on 30 November. In two of them the lists didn't answer for everything.",
                "Versions on the site compared 5 times in November with public lists of known problems. The last check was on 30 November. The lists didn't answer for everything.",
            ],
        ),
        (
            "days of the month so far",
            Box::new(|n| {
                let mut c = quiet();
                let f = c.facts.clone();
                c.facts.made = stamp(11, n.max(1) as u32, 12, 0, &f);
                c.site().days.truncate(n.max(1));
                c
            }),
            month,
            [
                "1 November 2026",
                "1 November 2026",
                "1 to 2 November 2026",
                "1 to 5 November 2026",
            ],
        ),
        (
            "posts",
            Box::new(with(|s, n| {
                s.posts = Read::Got(Posts {
                    list: vec![
                        Post {
                            y: 2026,
                            m: 11,
                            d: 3,
                            title: "T".into()
                        };
                        n
                    ],
                    more: false,
                })
            })),
            posts,
            [
                "",
                "1 new post went live.",
                "2 new posts went live.",
                "5 new posts went live.",
            ],
        ),
        (
            "posts, not all read",
            Box::new(with(|s, n| {
                s.posts = Read::Got(Posts {
                    list: vec![
                        Post {
                            y: 2026,
                            m: 11,
                            d: 3,
                            title: "T".into()
                        };
                        n
                    ],
                    more: n > 0,
                })
            })),
            posts,
            [
                "",
                "At least 1 new post went live.",
                "At least 2 new posts went live.",
                "At least 5 new posts went live.",
            ],
        ),
        (
            "paid orders",
            Box::new(|n| {
                let mut c = quiet();
                c.site().store = sales(n, 0);
                c
            }),
            top,
            [
                "The shop took no paid orders in November.",
                "The shop took £10.00 from 1 paid order, the same as in October.",
                "The shop took £20.00 from 2 paid orders, up from £10.00 in October.",
                "The shop took £50.00 from 5 paid orders, up from £10.00 in October.",
            ],
        ),
        (
            "products out of stock",
            Box::new(|n| {
                let mut c = quiet();
                c.site().store = sales(1, n);
                c
            }),
            shop,
            [
                "Sales were the same as in October.",
                "Sales were the same as in October. One product was out of stock when we made this report on 1 December.",
                "Sales were the same as in October. Two products were out of stock when we made this report on 1 December.",
                "Sales were the same as in October. Five products were out of stock when we made this report on 1 December.",
            ],
        ),
        (
            "times shown on Google",
            Box::new(|n| {
                let mut c = quiet();
                c.site().search = found(0, n);
                c
            }),
            google,
            [
                "Google didn't show the site in any search in November. Google's figures run two or three days behind, so the last days may be missing.",
                "Google showed the site once in November, and nobody clicked through. Google's figures run two or three days behind, so the last days may be missing.",
                "Google showed the site twice in November, and nobody clicked through. Google's figures run two or three days behind, so the last days may be missing.",
                "Google showed the site 5 times in November, and nobody clicked through. Google's figures run two or three days behind, so the last days may be missing.",
            ],
        ),
        (
            "clicks from Google",
            Box::new(|n| {
                let mut c = quiet();
                c.site().search = found(n, 10);
                c
            }),
            google,
            [
                "Google showed the site 10 times in November, and nobody clicked through. Google's figures run two or three days behind, so the last days may be missing.",
                "People clicked through from Google once in November. Google showed the site 10 times, and 10.0% of those led to a click. Google's figures run two or three days behind, so the last days may be missing.",
                "People clicked through from Google twice in November. Google showed the site 10 times, and 20.0% of those led to a click. Google's figures run two or three days behind, so the last days may be missing.",
                "People clicked through from Google 5 times in November. Google showed the site 10 times, and 50.0% of those led to a click. Google's figures run two or three days behind, so the last days may be missing.",
            ],
        ),
        (
            "times shown, each a click",
            Box::new(|n| {
                let mut c = quiet();
                c.site().search = found(n, n);
                c
            }),
            google,
            [
                "Google didn't show the site in any search in November. Google's figures run two or three days behind, so the last days may be missing.",
                "People clicked through from Google once in November. Google showed the site once. Google's figures run two or three days behind, so the last days may be missing.",
                "People clicked through from Google twice in November. Google showed the site twice, and 100.0% of those led to a click. Google's figures run two or three days behind, so the last days may be missing.",
                "People clicked through from Google 5 times in November. Google showed the site 5 times, and 100.0% of those led to a click. Google's figures run two or three days behind, so the last days may be missing.",
            ],
        ),
        (
            "clicks AgentedSEO counted",
            Box::new(with(|s, n| s.seo_clicks = Some(n as i64))),
            google,
            [
                "AgentedSEO counted no clicks from Google in the 30 days before this report was made on 1 December, which is not the same as November.",
                "AgentedSEO counted 1 click from Google in the 30 days before this report was made on 1 December, which is not the same as November.",
                "AgentedSEO counted 2 clicks from Google in the 30 days before this report was made on 1 December, which is not the same as November.",
                "AgentedSEO counted 5 clicks from Google in the 30 days before this report was made on 1 December, which is not the same as November.",
            ],
        ),
        (
            "things whose files differ",
            Box::new(with(|s, n| {
                s.security.changed = (0..n).map(|i| format!("Thing {i}")).collect()
            })),
            differs,
            [
                "",
                "Thing 0 on Bakery",
                "Thing 0 and Thing 1 on Bakery",
                "Thing 0, Thing 1, Thing 2, Thing 3 and Thing 4 on Bakery",
            ],
        ),
        (
            "sites added a day ago",
            Box::new(|n| {
                let f = quiet().facts;
                sites(n + 1, |_, s| {
                    s.added = stamp(11, 29, 9, 0, &f);
                    s.days = few(29, 9);
                })
            }),
            top,
            [
                "We started checking the site on 29 November, too recently for an uptime figure. It was up at every check.",
                "We started checking both sites on 29 November, too recently for an uptime figure. They were up at every check.",
                "We started checking all 3 sites on 29 November, too recently for an uptime figure. They were up at every check.",
                "We started checking all 6 sites on 29 November, too recently for an uptime figure. They were up at every check.",
            ],
        ),
        (
            "sites added a day ago beside one with enough",
            Box::new(|n| {
                let f = quiet().facts;
                sites(n + 1, |i, s| {
                    if i > 0 {
                        s.added = stamp(11, 29, 9, 0, &f);
                        s.days = few(29, 9);
                    }
                })
            }),
            top,
            [
                "",
                "Ash was up for 100% of the 8,640 checks we made in November. We started checking Birch on 29 November, too recently for an uptime figure. It was up at every check.",
                "Ash was up for 100% of the 8,640 checks we made in November. We started checking Birch and Cedar on 29 November, too recently for an uptime figure. They were up at every check.",
                "Ash was up for 100% of the 8,640 checks we made in November. We started checking five of the 6 sites on 29 November, too recently for an uptime figure. They were up at every check.",
            ],
        ),
        (
            "sites added on different days",
            Box::new(|n| {
                let f = quiet().facts;
                sites(n + 1, |i, s| {
                    let d = 29 + (i as u32 % 2);
                    s.added = stamp(11, d, 9, 0, &f);
                    s.days = few(d, 9);
                })
            }),
            top,
            [
                "We started checking the site on 29 November, too recently for an uptime figure. It was up at every check.",
                "We made too few checks of both sites in November for an uptime figure. They were up at every check.",
                "We made too few checks of all 3 sites in November for an uptime figure. They were up at every check.",
                "We made too few checks of all 6 sites in November for an uptime figure. They were up at every check.",
            ],
        ),
        (
            "days down",
            Box::new(|n| sites(1, |_, s| s.outages = down(1, 1440 * n as i64))),
            top,
            [
                "The site was up for 100% of the 8,640 checks we made in November. It was down once, for 1 minute.",
                "The site was up for 100% of the 8,640 checks we made in November. It was down once, for 24 hours.",
                "The site was up for 100% of the 8,640 checks we made in November. It was down once, for 2 days.",
                "The site was up for 100% of the 8,640 checks we made in November. It was down once, for 5 days.",
            ],
        ),
        (
            "days since a site with few checks was added",
            Box::new(|n| {
                let mut c = young(9);
                let f = c.facts.clone();
                c.facts.made = stamp(11, 26 + n as u32, 12, 0, &f);
                c
            }),
            top,
            [
                "We started checking the site on 26 November, too recently for an uptime figure. It was up at every check so far.",
                "We started checking the site on 26 November, too recently for an uptime figure. It was up at every check so far.",
                "We made too few checks of the site in November so far for an uptime figure. It was up at every check so far.",
                "We made too few checks of the site in November so far for an uptime figure. It was up at every check so far.",
            ],
        ),
    ];
    let mut wrong = String::new();
    for (name, make, read, want) in &table {
        for (n, want) in N.iter().zip(want) {
            let c = make(*n);
            let got = read(&c).replace('\u{a0}', " ");
            if got != *want {
                wrong += &format!("{name}, {n}:\n  got  {got}\n  want {want}\n");
            }
            // And nothing else in that report reads wrong either.
            let all = if c.facts.sites.is_empty() {
                got
            } else {
                text_of(&serde_json::to_value(c.doc()).unwrap()).replace('\u{a0}', " ")
            };
            if let Some(bad) = odd(&all) {
                wrong += &format!("{name}, {n}: \"{bad}\"\n");
            }
        }
    }
    assert!(wrong.is_empty(), "\n{wrong}");
}

// ---- On pages

/// Everything on the pages is inside them, headings have company, charts are whole.
fn check(name: &str, d: &Doc) -> crate::Pages {
    let p = lay_out(d).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert!(p.missing.is_empty(), "{name}: {:?}", p.missing);
    p.accessible().unwrap_or_else(|e| panic!("{name}: {e}"));
    let (w, h) = p.size();
    let mm = 72.0 / 25.4;
    let titles: Vec<&str> = [&d.summary]
        .into_iter()
        .chain(&d.note)
        .chain(d.sites.iter().flat_map(|s| &s.sections))
        .chain(&d.back)
        .map(|s| s.title.as_str())
        .collect();
    let heads: Vec<&str> = d.sites.iter().map(|s| s.name.as_str()).collect();
    let mut charts = 0;
    for (n, page) in p.placed().iter().enumerate() {
        let at = format!("{name}, page {}", n + 1);
        let foot = h - 15.0 * mm;
        for (t, x, y, end) in page {
            let blank = t.trim().is_empty();
            assert!(
                blank || (*x > 19.9 * mm && *end < w - 19.8 * mm),
                "{at}: {t:?} is off the side, {x} to {end}"
            );
            assert!(*y < h - 5.0 * mm, "{at}: {t:?} is off the page");
            assert!(
                blank || *y < h - 19.5 * mm || *y > foot,
                "{at}: {t:?} touches the foot"
            );
        }
        let body: Vec<_> = page
            .iter()
            .filter(|t| t.2 < foot && t.2 > 14.0 * mm)
            .collect();
        assert!(!body.is_empty(), "{at} is empty");
        // The lowest line of the page is not a title waiting for its section.
        let low = body.iter().map(|t| t.2).fold(0.0, f64::max);
        let last: String = body
            .iter()
            .filter(|t| low - t.2 < 1.0)
            .map(|t| t.0.as_str())
            .collect();
        assert!(
            !titles.contains(&last.as_str()) && !heads.contains(&last.as_str()),
            "{at} ends with {last:?}"
        );
        let all: String = page.iter().map(|t| t.0.as_str()).collect();
        for (a, b) in [
            ("Uptime by day", "Up at every check"),
            ("Time for the home page to answer", " s"),
        ] {
            assert_eq!(
                all.matches(a).count() > 0,
                all.contains(a) && all.contains(b),
                "{at}: a chart is split"
            );
            charts += all.matches(a).count();
        }
        if all.contains("What") && all.contains("Last on") {
            assert!(!last.contains("Last on"), "{at}: a table's head is alone");
        }
    }
    assert!(charts > 0 || d.sites.is_empty(), "{name} has no chart");
    p
}

#[test]
fn every_page_of_every_month_is_whole() {
    for name in ["base", "fresh", "rough", "many"] {
        for letter in [false, true] {
            let mut c = case(name);
            c.choices.letter = letter;
            let p = check(name, &c.doc());
            let size = if letter {
                (612.0, 792.0)
            } else {
                (595.28, 841.89)
            };
            assert!((p.size().0 - size.0).abs() < 0.1 && (p.size().1 - size.1).abs() < 0.1);
        }
    }
    assert_eq!(lay_out(&case("base").doc()).unwrap().count(), 6);
}

#[test]
fn thirty_sites_and_long_names_stay_on_their_pages() {
    let mut c = case("many");
    let mut sites = vec![];
    for i in 0..30 {
        let mut s = c.facts.sites[i % 12].clone();
        s.name = match i % 5 {
            0 => format!(
                "Donaudampfschifffahrtsgesellschaft Passau und Söhne Ausflugsfahrten GmbH & Co. KG {i}"
            ),
            1 => "W".repeat(90),
            _ => format!("{} {i}", s.name),
        };
        s.url = format!("https://{}.example", "very-long-address-".repeat(1 + i % 6));
        s.updates[0].name = "A plugin with a name that never seems to end, for WooCommerce and Elementor and everything".into();
        s.updates[0].to = Some("2026.11.30-beta.12+build.4711".into());
        s.outages.extend((0..15).map(|d| Outage {
            from: stamp(11, 1 + d, 9, 0, &case("base").facts),
            to: Some(stamp(11, 1 + d, 9, 10, &case("base").facts)),
            cut: false,
            why: "The home page answered 503 (service unavailable).".into(),
        }));
        s.outages.sort_by_key(|o| o.from.at);
        s.posts = Read::Got(Posts {
            list: (1..=40)
                .map(|n| Post {
                    y: 2026,
                    m: 11,
                    d: 1 + n % 30,
                    title: format!("Post {n} {}", "word ".repeat(n as usize)),
                })
                .collect(),
            more: true,
        });
        sites.push(s);
    }
    c.facts.sites = sites;
    c.facts.client = "Y".repeat(200);
    c.branding.name = "Agency ".repeat(20);
    c.branding.contact = format!("{}@example.test", "long".repeat(30));
    c.choices.note = "A long note. ".repeat(400);
    c.choices.next = (0..5)
        .map(|i| Suggestion {
            title: format!("Do {i} {}", "and more ".repeat(20)),
            why: "Because. ".repeat(60),
        })
        .collect();
    check("thirty", &c.doc());
}

#[test]
fn any_writing_shows_and_none_of_it_is_markup() {
    let mut c = case("base");
    let nasty = "#panic(\"x\") $x^2$ *b* _i_ <a> @cite [c] \\ `r` // no /* no */ #let y = 1";
    c.facts.client = nasty.into();
    c.branding.name = "<script>alert(1)</script> & \"Sons\"".into();
    c.choices.note = format!("{nasty}\n= Not a heading\n- not a list\u{0}\u{8}");
    c.site().name = "</text><script>alert(2)</script>".into();
    c.site().updates[0].name = "#image(\"/etc/passwd\")".into();
    c.site().posts = Read::Got(Posts {
        list: [
            "evil\u{202e}fdp.exe",
            "श्री अन्नपूर्णा",
            "مخبز الزاوية, 12",
            "街角のパン屋",
            "Fresh 🥐",
            "",
        ]
        .iter()
        .map(|t| Post {
            y: 2026,
            m: 11,
            d: 3,
            title: (*t).into(),
        })
        .collect(),
        more: false,
    });
    let d = c.doc();
    let p = lay_out(&d).unwrap();
    // The letters a test machine has no font for are named, never a silent "?".
    let words: String = p.placed().concat().iter().map(|t| t.0.as_str()).collect();
    let flat = |s: &str| s.replace([' ', '\u{200b}'], "");
    assert!(flat(&words).contains(&flat(nasty)), "{words}");
    assert!(words.contains("= Not a heading") && words.contains("evilfdp.exe"));
    for svg in p.svgs() {
        assert!(
            !svg.contains("<script") && !svg.contains("passwd"),
            "a page drew markup"
        );
    }
    let h = crate::html(&d);
    assert!(
        !h.contains("<script") && h.contains("&lt;script&gt;alert(1)") && h.contains("evilfdp.exe")
    );
    assert!(h.contains("No title"));
}

#[test]
fn a_saved_pdf_has_its_title_language_bookmarks_and_words() {
    let c = case("base");
    let p = lay_out(&c.doc()).unwrap();
    let pdf = String::from_utf8_lossy(&p.pdf().unwrap()).into_owned();
    for has in [
        "/Lang (en)",
        "/Outlines",
        "/StructTreeRoot",
        "pdfuaid",
        "/Type /Font",
        "ToUnicode",
    ] {
        assert!(pdf.contains(has), "{has}");
    }
    // The preview is the same pages.
    assert_eq!(
        p.svgs().len(),
        pdf.matches("/Type /Page\n").count().max(p.count())
    );
}

#[test]
fn every_accent_from_white_to_black_can_be_read() {
    for a in [
        "#ffffff", "#f3ecd2", "#00ff00", "#2743b8", "#12100e", "#000000", "nonsense",
    ] {
        let mut c = case("fresh");
        c.branding.accent = a.into();
        check(a, &c.doc());
        assert!(
            crate::colour::on_white(&crate::colour::words(&crate::colour::accent(a))) >= 4.5,
            "{a}"
        );
    }
}

#[test]
fn a_shop_with_no_month_before_has_its_pages() {
    let mut c = case("base");
    c.facts.sites.remove(0);
    c.site().store = Read::Got(Store {
        now: Sales {
            currency: "EUR".into(),
            revenue: "120.00".into(),
            orders: 3,
        },
        before: None,
        out_of_stock: 0,
    });
    check("shop-no-before", &c.doc());
}

#[test]
fn parts_can_be_left_out_and_put_in_another_order() {
    let mut c = case("base");
    c.choices.off = ["figures", "note", "next", "store"]
        .map(String::from)
        .into();
    c.choices.order = vec!["security".into(), "nonsense".into(), "uptime".into()];
    let d = c.doc();
    assert!(d.figures.is_empty() && d.note.is_none());
    let t: Vec<&str> = d.sites[1]
        .sections
        .iter()
        .map(|s| s.title.as_str())
        .collect();
    assert_eq!(t, ["Security", "Uptime", "Speed", "Updates", "Published"]);
    assert!(!c.summary().iter().any(|l| l.contains("shop")));
    assert_eq!(d.back.len(), 2);
    c.branding.white_label = true;
    assert!(!format!("{:?}", c.doc()).contains("Made"));
    // 0.7.0's footer line could be anything.
    c.branding.contact = "Thank you for your trust".into();
    let h = crate::html(&c.doc());
    assert!(h.contains("Reply to the email this came with. Thank you for your trust"));
}

#[test]
fn a_logo_of_any_shape_starts_at_the_margin_and_stays_in_its_place() {
    for (w, h) in [(10, 40), (30, 30), (400, 20)] {
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\"><rect width=\"{w}\" height=\"{h}\"/></svg>"
        );
        let mut c = case("fresh");
        c.branding.logo = Some(crate::logo::clean(svg.as_bytes()).unwrap());
        let pages = lay_out(&c.doc()).unwrap().placed();
        let mm = 72.0 / 25.4;
        // The first picture on the page; the rest are the charts' and the credit's.
        let (_, x, _, end) = pages[0].iter().find(|t| t.0.is_empty()).unwrap();
        assert!((x - 20.0 * mm).abs() < 0.5, "{w} by {h} starts at {x}");
        assert!(end - x <= 80.1 * mm, "{w} by {h} is {} wide", end - x);
    }
}

/// WordPress itself with known problems, as one problem.
fn old_wordpress(gone: bool, offer: Option<Offer>) -> Problem {
    Problem {
        wordpress: true,
        offer,
        item: String::new(),
        name: "WordPress".into(),
        title: "Known vulnerabilities in this version of WordPress".into(),
        installed: "7.1.3".into(),
        fixed_in: None,
        gone_to: gone.then(|| "7.2".into()),
        ..holes(1, usize::from(!gone), true).remove(0)
    }
}

#[test]
fn a_vulnerable_wordpress_is_one_calm_sentence() {
    let to = |v: Option<&str>, left| {
        Some(Offer {
            version: v.map(String::from),
            left,
        })
    };
    for (offer, says) in [
        (
            to(Some("7.2"), Some(0)),
            "We suggest updating WordPress from 7.1.3 to 7.2, which has no known security problems.",
        ),
        (
            to(Some("7.1.4"), Some(24)),
            "We suggest updating WordPress from 7.1.3 to 7.1.4, which settles some of its known security problems.",
        ),
        (
            to(Some("7.1.4"), None),
            "We suggest updating WordPress from 7.1.3 to 7.1.4, because 7.1.3 has known security problems.",
        ),
        (
            to(None, None),
            "WordPress 7.1.3 has known security problems, and the site isn't offered an update yet.",
        ),
        (
            None,
            "WordPress 7.1.3 has known security problems, and we suggest updating it.",
        ),
    ] {
        let mut c = case("base");
        c.facts.sites.truncate(1);
        c.site().security.problems = vec![old_wordpress(false, offer)];
        assert_eq!(said(&c, "Security"), says);
        let s = c.summary();
        assert!(
            s.iter()
                .any(|l| l.starts_with("One security problem is still open. It is in WordPress")),
            "{s:?}"
        );
        assert_eq!(c.figures()[2].0, "1 found, 1 open", "one thing to do");
    }
    // Updated by us, by somebody else, and beside another problem.
    let mut c = case("base");
    c.site().security.problems = vec![old_wordpress(true, None)];
    c.site().updates = vec![];
    let other = "WordPress went from 7.1.3 to 7.2 by 10 November, which settled the known security problems of 7.1.3.";
    assert_eq!(said(&c, "Security"), other);
    let mut ours = tried(1, Kind::WordPress, Fate::Done).remove(0);
    (ours.id, ours.to) = (String::new(), Some("7.2".into()));
    c.site().updates = vec![ours];
    assert_eq!(
        said(&c, "Security"),
        "We updated WordPress from 7.1.3 to 7.2 on 9 November, which settled the known security problems of 7.1.3."
    );
    c.site().security.problems.extend(holes(1, 0, true));
    assert!(said(&c, "Security").contains("Two problems found, both fixed."));
}

#[test]
fn a_scan_that_left_wordpress_out_claims_nothing_about_it() {
    let mut c = case("base");
    c.facts.sites.truncate(1);
    c.site().security.problems = vec![];
    c.site().security_before.problems = vec![];
    let scans = c.site().security.scans;
    assert!(scans > 1);
    for (without, says) in [(1, "all of these checks"), (scans, "these checks")] {
        c.site().security.without_wordpress = without;
        let s = said(&c, "Security");
        assert!(
            s.starts_with("No known problems in plugins and themes. We compared every one with "),
            "{s}"
        );
        assert!(
            s.ends_with(&format!("WordPress itself was not part of {says}.")),
            "{s}"
        );
        assert!(
            c.summary().contains(
                &"We found no known security problems in plugins and themes.".to_string()
            )
        );
        assert_eq!(c.figures()[2].0, "None found in plugins and themes");
        assert!(how(&c, "Security").ends_with("WordPress itself was not part of every check."));
    }
    c.site().security.without_wordpress = 0;
    c.site().security_before.without_wordpress = 1;
    assert_eq!(c.figures()[2].1, "None in plugins and themes in October");
    assert!(said(&c, "Security").contains("every plugin, the theme and WordPress"));
}
