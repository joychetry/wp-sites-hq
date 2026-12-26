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
            .contains("We tried it 2 times, last on 28 November.")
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
    c.site().security.changed = vec!["WordPress".into()];
    assert!(!c.summary().iter().any(|l| l.contains("no known")));
    assert!(
        c.section("Security")
            .unwrap()
            .contains("Files of WordPress differ")
    );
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
