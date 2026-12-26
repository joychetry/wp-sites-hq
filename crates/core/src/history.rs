// SPDX-License-Identifier: GPL-3.0-or-later
//! What a month's client report is made from, after the raw checks and the last scan
//! are gone: a summary of each day, every time a site was down, and when each security
//! problem was found and gone. Days are cut in this computer's own time zone, by SQLite.

use rusqlite::{Connection, OptionalExtension, params};

use crate::fleet::Inventory;
use crate::monitor::UPTIME_EVERY;
use crate::security::{Report, Vulnerability, version_cmp};
use crate::sites::Mode;

/// So long without a check, nobody can say what the site did. (0014 has the same number.)
pub(crate) const GAP: i64 = 4 * UPTIME_EVERY.as_secs() as i64;
/// A vulnerability the list no longer has, on a version that didn't change, is taken back
/// only when a later answer agrees. Answers are kept a day (`security::LOOKUP_FOR`).
const TAKEN_BACK_AFTER: i64 = 24 * 3600;
/// Two years, and the month being written about.
const KEEP: &str = "-25 months";

/// One day of one site's checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayRow {
    /// "2026-11-03", in this computer's time zone.
    pub day: String,
    pub checks: i64,
    pub up: i64,
    /// Response times of the checks that found it up, added together.
    pub ms: i64,
    pub first_at: i64,
    pub last_at: i64,
}

/// A time a site was down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Down {
    pub started: i64,
    /// `None`: it still is.
    pub ended: Option<i64>,
    pub last_down: i64,
    /// Checks stopped after `last_down`, so it may have been longer.
    pub cut: bool,
    pub reason: String,
}

/// A known vulnerability a site had.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub kind: String,
    /// Plugin file or theme folder; empty for WordPress.
    pub item: String,
    pub name: String,
    pub title: String,
    pub severity: Option<String>,
    pub installed: String,
    pub fixed_in: Option<String>,
    pub found_at: i64,
    /// Not already there when this history began.
    pub is_new: bool,
    pub gone_at: Option<i64>,
    /// The version without it; `None` when the plugin or theme was removed.
    pub gone_to: Option<String>,
}

/// The security scans of a month, together.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scans {
    pub count: i64,
    pub first_at: Option<i64>,
    pub last_at: Option<i64>,
    /// Scans in which something the site runs got no answer.
    pub partial: i64,
    /// What differs from WordPress.org's copy, by the last scan of any month that compared;
    /// `None`: none did.
    pub changed: Option<Vec<String>>,
}

/// Checks not in a day's row yet, one row a day.
const BY_DAY: &str =
    "SELECT date(at, 'unixepoch', 'localtime') AS day, count(*) AS checks, sum(up) AS up,
        sum(iif(up, ms, 0)) AS ms, min(at) AS first_at, max(at) AS last_at
     FROM uptime WHERE site_id = ?1
       AND at > coalesce((SELECT max(last_at) FROM site_days WHERE site_id = ?1), 0)
     GROUP BY day";

/// Write the days that are over, and drop what is older than a report can ask for.
pub fn close_days(c: &Connection, site: i64) -> rusqlite::Result<()> {
    // A day that already has a row gets the new checks added: the time zone changed.
    let wrote = c.execute(
        &format!(
            "INSERT INTO site_days (site_id, day, checks, up, ms, first_at, last_at)
             SELECT ?1, day, checks, up, ms, first_at, last_at FROM ({BY_DAY})
             WHERE day < date('now', 'localtime')
             ON CONFLICT (site_id, day) DO UPDATE SET checks = checks + excluded.checks,
                 up = up + excluded.up, ms = ms + excluded.ms, last_at = excluded.last_at"
        ),
        [site],
    )?;
    if wrote > 0 {
        c.execute(
            "DELETE FROM site_days WHERE site_id = ?1 AND day < date('now', 'localtime', ?2)",
            params![site, KEEP],
        )?;
        for old in [
            "DELETE FROM downtime WHERE site_id = ?1 AND ended < unixepoch('now', ?2)",
            "DELETE FROM security_scans WHERE site_id = ?1 AND at < unixepoch('now', ?2)",
            "DELETE FROM security_found WHERE site_id = ?1 AND gone_at < unixepoch('now', ?2)",
        ] {
            c.execute(old, params![site, KEEP])?;
        }
    }
    Ok(())
}

/// A check is about to be recorded: open, carry on or end the time the site was down.
/// `first_failed` is the first failed try behind a "down".
pub fn checked(
    c: &Connection,
    site: i64,
    now: i64,
    up: bool,
    reason: &str,
    first_failed: Option<i64>,
) -> rusqlite::Result<()> {
    let open: Option<(i64, i64)> = c
        .query_row(
            "SELECT id, last_down FROM downtime WHERE site_id = ?1 AND ended IS NULL ORDER BY id DESC LIMIT 1",
            [site],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let mut going = false;
    if let Some((id, last_down)) = open {
        let cut = now - last_down > GAP;
        going = !up && !cut;
        if going {
            c.execute(
                "UPDATE downtime SET last_down = ?2 WHERE id = ?1",
                params![id, now],
            )?;
        } else {
            c.execute(
                "UPDATE downtime SET ended = ?2, cut = ?3 WHERE id = ?1",
                params![id, if cut { last_down } else { now }, cut],
            )?;
        }
    }
    if !up && !going {
        c.execute(
            "INSERT INTO downtime (site_id, started, last_down, reason) VALUES (?1, ?2, ?3, ?4)",
            params![site, first_failed.unwrap_or(now), now, reason],
        )?;
    }
    Ok(())
}

/// The start of the month after "2026-11", as SQLite writes days.
const NEXT: &str = "date(?2 || '-01', '+1 month')";

/// The unix seconds a month starts and ends at, in this computer's time zone.
pub fn month_span(c: &Connection, month: &str) -> rusqlite::Result<(i64, i64)> {
    c.query_row(
        "SELECT unixepoch(?1 || '-01', 'utc'), unixepoch(?1 || '-01', '+1 month', 'utc')",
        [month],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
}

/// The days of a month ("2026-11") a site was checked on, today's checks so far included.
pub fn days(c: &Connection, site: i64, month: &str) -> rusqlite::Result<Vec<DayRow>> {
    close_days(c, site)?;
    let mut st = c.prepare_cached(&format!(
        "SELECT day, checks, up, ms, first_at, last_at FROM site_days
         WHERE site_id = ?1 AND day >= ?2 || '-01' AND day < {NEXT}
         UNION ALL
         SELECT day, checks, up, ms, first_at, last_at FROM ({BY_DAY})
         WHERE day >= ?2 || '-01' AND day < {NEXT}
         ORDER BY day"
    ))?;
    st.query_map(params![site, month], |r| {
        Ok(DayRow {
            day: r.get(0)?,
            checks: r.get(1)?,
            up: r.get(2)?,
            ms: r.get(3)?,
            first_at: r.get(4)?,
            last_at: r.get(5)?,
        })
    })?
    .collect()
}

/// The times a site was down at some point between `start` and `end`, oldest first.
pub fn downs(c: &Connection, site: i64, start: i64, end: i64) -> rusqlite::Result<Vec<Down>> {
    let mut st = c.prepare_cached(
        "SELECT started, ended, last_down, cut, reason FROM downtime
         WHERE site_id = ?1 AND started < ?3 AND coalesce(ended, last_down) >= ?2 ORDER BY started",
    )?;
    st.query_map(params![site, start, end], |r| {
        Ok(Down {
            started: r.get(0)?,
            ended: r.get(1)?,
            last_down: r.get(2)?,
            cut: r.get(3)?,
            reason: r.get(4)?,
        })
    })?
    .collect()
}

/// What the site has now of one plugin, theme or WordPress (`kind`, `id`): its version,
/// `Some(None)` when it was removed, `None` when the inventory can't say.
pub fn runs(inv: &Inventory, mode: Mode, kind: &str, id: &str) -> Option<Option<String>> {
    let list = match kind {
        // It can't be removed: no version means it couldn't be read.
        "wordpress" => return inv.wordpress.clone().map(Some),
        "plugin" => &inv.plugins,
        _ => &inv.themes,
    };
    // Every site has a theme, and one connected through a plugin has that plugin.
    if list.is_empty() && (kind != "plugin" || mode == Mode::ClassicMonks) {
        return None;
    }
    Some(list.iter().find(|i| i.id == id).map(|i| i.version.clone()))
}

/// The site's plugins and themes were read again: what was removed, or is past the version
/// that fixes it, is no longer a problem. Returns whether anything was.
pub fn inventoried(
    c: &Connection,
    site: i64,
    now: i64,
    runs: impl Fn(&str, &str) -> Option<Option<String>>,
) -> rusqlite::Result<bool> {
    let open: Vec<(i64, String, String, Option<String>)> = c
        .prepare_cached(
            "SELECT id, kind, item, fixed_in FROM security_found WHERE site_id = ?1 AND gone_at IS NULL",
        )?
        .query_map([site], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?
        .collect::<Result<_, _>>()?;
    let mut any = false;
    for (id, kind, item, fixed_in) in open {
        let gone_to = match runs(&kind, &item) {
            None => continue,
            Some(Some(v)) if !fixed_in.is_some_and(|f| version_cmp(&v, &f).is_ge()) => continue,
            Some(to) => to,
        };
        c.execute(
            "UPDATE security_found SET gone_at = ?2, gone_to = ?3 WHERE id = ?1",
            params![id, now, gone_to],
        )?;
        any = true;
    }
    Ok(any)
}

/// The vulnerabilities still open, as (site, problem): what every screen, alert and report means by that.
pub fn open_problems(
    c: &Connection,
    site: Option<i64>,
) -> rusqlite::Result<Vec<(i64, Vulnerability)>> {
    let mut st = c.prepare_cached(
        "SELECT site_id, kind, item, name, installed, title, severity, fixed_in, link FROM security_found
         WHERE gone_at IS NULL AND (?1 IS NULL OR site_id = ?1) ORDER BY site_id, id",
    )?;
    st.query_map([site], |r| {
        Ok((
            r.get(0)?,
            Vulnerability {
                kind: r.get(1)?,
                id: r.get(2)?,
                name: r.get(3)?,
                installed: r.get(4)?,
                title: r.get(5)?,
                severity: r.get(6)?,
                fixed_in: r.get(7)?,
                link: r.get(8)?,
            },
        ))
    })?
    .collect()
}

/// A security scan is done: keep what it found, and what the one before found that is gone.
/// `missed` are the (kind, id) that got no answer; `runs` is what the site has now.
pub fn scanned(
    c: &Connection,
    r: &Report,
    missed: &[(String, String)],
    runs: impl Fn(&str, &str) -> Option<Option<String>>,
) -> rusqlite::Result<()> {
    let changed = r.checksums.as_ref().map(|s| {
        let names: Vec<&str> = s.changed.iter().map(|d| d.name.as_str()).collect();
        serde_json::to_string(&names).expect("plain words")
    });
    c.execute(
        "INSERT INTO security_scans (site_id, at, missed, changed) VALUES (?1, ?2, ?3, ?4)",
        params![r.site_id, r.checked_at, missed.len() as i64, changed],
    )?;
    type Open = (
        i64,
        String,
        String,
        String,
        String,
        Option<String>,
        Option<i64>,
    );
    let open: Vec<Open> = c
        .prepare_cached(
            "SELECT id, kind, item, title, installed, fixed_in, missing_since FROM security_found
             WHERE site_id = ?1 AND gone_at IS NULL ORDER BY id",
        )?
        .query_map([r.site_id], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
            ))
        })?
        .collect::<Result<_, _>>()?;
    let same = |o: &Open, v: &Vulnerability| o.1 == v.kind && o.2 == v.id && o.3 == v.title;
    let mut new: Vec<&Vulnerability> = r
        .vulnerabilities
        .iter()
        .filter(|v| !open.iter().any(|o| same(o, v)))
        .collect();
    let save = |id: i64, v: &Vulnerability| {
        c.execute(
            "UPDATE security_found SET title = ?2, name = ?3, severity = ?4, installed = ?5, fixed_in = ?6,
                 link = ?7, missing_since = NULL WHERE id = ?1",
            params![id, v.title, v.name, v.severity, v.installed, v.fixed_in, v.link],
        )
    };
    for o in &open {
        let (id, kind, item, _, was, fixed_in, missing_since) = o;
        if let Some(v) = r.vulnerabilities.iter().find(|v| same(o, v)) {
            save(*id, v)?;
            continue;
        }
        let Some(version) = runs(kind, item) else {
            continue;
        };
        if version.is_some() && missed.iter().any(|(k, i)| k == kind && i == item) {
            continue; // Nobody answered for it: not fixed, not known.
        }
        let fixed = match (&version, fixed_in) {
            (None, _) => true,
            (Some(v), Some(f)) => version_cmp(v, f).is_ge(),
            (Some(v), None) => v != was,
        };
        if fixed {
            c.execute(
                "UPDATE security_found SET gone_at = ?2, gone_to = ?3 WHERE id = ?1",
                params![id, r.checked_at, version],
            )?;
        } else if let Some(i) = new.iter().position(|v| v.kind == *kind && v.id == *item) {
            // A version that still has it, under other words: the list reworded it.
            save(*id, new.remove(i))?;
        } else if missing_since.is_some_and(|t| r.checked_at - t >= TAKEN_BACK_AFTER) {
            // Two answers a day apart took it back: it never was one.
            c.execute("DELETE FROM security_found WHERE id = ?1", [id])?;
        } else {
            // Once can be a list that answered with nothing: it stays open until the next answer.
            c.execute(
                "UPDATE security_found SET missing_since = min(coalesce(missing_since, ?2), ?2) WHERE id = ?1",
                params![id, r.checked_at],
            )?;
        }
    }
    for v in new {
        c.execute(
            "INSERT INTO security_found (site_id, kind, item, name, title, severity, installed, fixed_in, found_at, link)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![r.site_id, v.kind, v.id, v.name, v.title, v.severity, v.installed, v.fixed_in, r.checked_at, v.link],
        )?;
    }
    Ok(())
}

/// Problems a site had at some point between `start` and `end`, oldest first.
pub fn found(c: &Connection, site: i64, start: i64, end: i64) -> rusqlite::Result<Vec<Found>> {
    let mut st = c.prepare_cached(
        "SELECT kind, name, title, severity, installed, fixed_in, found_at, is_new, gone_at, gone_to, item
         FROM security_found WHERE site_id = ?1 AND found_at < ?3 AND (gone_at IS NULL OR gone_at >= ?2)
         ORDER BY found_at, id",
    )?;
    st.query_map(params![site, start, end], |r| {
        Ok(Found {
            kind: r.get(0)?,
            name: r.get(1)?,
            title: r.get(2)?,
            severity: r.get(3)?,
            installed: r.get(4)?,
            fixed_in: r.get(5)?,
            found_at: r.get(6)?,
            is_new: r.get(7)?,
            gone_at: r.get(8)?,
            gone_to: r.get(9)?,
            item: r.get(10)?,
        })
    })?
    .collect()
}

pub fn scans(c: &Connection, site: i64, start: i64, end: i64) -> rusqlite::Result<Scans> {
    let changed: Option<String> = c
        .query_row(
            "SELECT changed FROM security_scans WHERE site_id = ?1 AND changed IS NOT NULL
             ORDER BY at DESC LIMIT 1",
            [site],
            |r| r.get(0),
        )
        .optional()?;
    c.query_row(
        "SELECT count(*), min(at), max(at), coalesce(sum(missed > 0), 0) FROM security_scans
         WHERE site_id = ?1 AND at >= ?2 AND at < ?3",
        params![site, start, end],
        |r| {
            Ok(Scans {
                count: r.get(0)?,
                first_at: r.get(1)?,
                last_at: r.get(2)?,
                partial: r.get(3)?,
                changed: changed.and_then(|c| serde_json::from_str(&c).ok()),
            })
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    fn db() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open(&dir.path().join("monks.db")).unwrap();
        s.conn()
            .execute_batch(
                "INSERT INTO sites (id, url, name, mode, api_url) VALUES (1, 'https://a.test', 'A', 'basic', 'x')",
            )
            .unwrap();
        (dir, s)
    }

    /// Unix seconds of a local time.
    fn at(c: &Connection, local: &str) -> i64 {
        c.query_row("SELECT unixepoch(?1, 'utc')", [local], |r| r.get(0))
            .unwrap()
    }

    fn check(c: &Connection, t: i64, up: bool, ms: i64) {
        checked(c, 1, t, up, "The server didn't answer.", None).unwrap();
        c.execute(
            "INSERT INTO uptime (site_id, at, up, status, ms) VALUES (1, ?1, ?2, 200, ?3)",
            params![t, up, ms],
        )
        .unwrap();
    }

    /// Runs `f` with the computer in `zone`. The zone is a process's own, so in a new one.
    #[cfg(unix)]
    fn in_zone(zone: &str, test: &str, f: impl Fn(&Connection)) {
        if std::env::var("HQ_TEST_ZONE").as_deref() == Ok(zone) {
            return f(db().1.conn());
        }
        if std::env::var_os("HQ_TEST_ZONE").is_some() {
            return;
        }
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("history::tests::{test}")])
            .env("TZ", zone)
            .env("HQ_TEST_ZONE", zone)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{zone}: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }

    #[cfg(unix)]
    #[test]
    fn months_and_days_are_cut_in_the_computers_own_time_zone() {
        let test = "months_and_days_are_cut_in_the_computers_own_time_zone";
        // 25 hours on 25 October 2026 and 23 on 29 March, in London.
        in_zone("Europe/London", test, |c| {
            let day = |d: &str, e: &str| at(c, e) - at(c, d);
            assert_eq!(day("2026-10-25", "2026-10-26"), 25 * 3600);
            assert_eq!(day("2026-03-29", "2026-03-30"), 23 * 3600);
            let (from, to) = month_span(c, "2026-10").unwrap();
            assert_eq!(to - from, (31 * 24 + 1) * 3600);
            // A check every five minutes of the long day: 300, all on that day.
            let start = at(c, "2026-10-25");
            for i in -1..=300 {
                check(c, start + i * 300, true, 100);
            }
            let d = days(c, 1, "2026-10").unwrap();
            let n: Vec<(&str, i64)> = d.iter().map(|d| (d.day.as_str(), d.checks)).collect();
            assert_eq!(
                n,
                [("2026-10-24", 1), ("2026-10-25", 300), ("2026-10-26", 1)]
            );
        });
        in_zone("Asia/Kolkata", test, |c| {
            // Half past midnight on the 1st there is still the 30th in UTC.
            let t = at(c, "2026-12-01 00:30:00");
            check(c, t, true, 100);
            check(c, t - 3600, true, 100);
            assert_eq!(days(c, 1, "2026-12").unwrap().len(), 1);
            assert_eq!(days(c, 1, "2026-11").unwrap()[0].day, "2026-11-30");
            let (from, to) = month_span(c, "2026-12").unwrap();
            assert!(from <= t && t < to);
        });
    }

    #[test]
    fn a_day_is_written_once_when_it_is_over_and_outlives_its_checks() {
        let (_d, s) = db();
        let c = s.conn();
        let (oct, nov) = (at(c, "2026-10-31 23:50:00"), at(c, "2026-11-01 00:05:00"));
        for (t, up, ms) in [(oct, true, 100), (oct + 300, false, 9000), (nov, true, 300)] {
            check(c, t, up, ms);
        }
        let d = days(c, 1, "2026-10").unwrap();
        assert_eq!(
            (d[0].checks, d[0].up, d[0].ms),
            (2, 1, 100),
            "a failed try is not a speed"
        );
        assert_eq!((d[0].first_at, d[0].last_at), (oct, oct + 300));
        // The raw checks go; asking again neither loses nor doubles the days.
        c.execute("DELETE FROM uptime", []).unwrap();
        assert_eq!(days(c, 1, "2026-10").unwrap(), d);
        assert_eq!(days(c, 1, "2026-11").unwrap().len(), 1);
        // The computer was off for days: those days have no row.
        check(c, at(c, "2026-11-09 09:00:00"), true, 100);
        let d = days(c, 1, "2026-11").unwrap();
        let n: Vec<&str> = d.iter().map(|d| d.day.as_str()).collect();
        assert_eq!(n, ["2026-11-01", "2026-11-09"]);
        // The day flown east: more checks land on a day that already has a row.
        c.execute(
            "UPDATE site_days SET last_at = last_at - 7200 WHERE day = '2026-11-09'",
            [],
        )
        .unwrap();
        c.execute("DELETE FROM uptime", []).unwrap();
        c.execute(
            "INSERT INTO uptime (site_id, at, up, status, ms) VALUES (1, ?1, 1, 200, 50)",
            [at(c, "2026-11-09 10:00:00")],
        )
        .unwrap();
        assert_eq!(days(c, 1, "2026-11").unwrap()[1].checks, 2);
    }

    #[test]
    fn today_is_read_from_its_checks_and_old_days_are_dropped() {
        let (_d, s) = db();
        let c = s.conn();
        let now: i64 = c.query_row("SELECT unixepoch()", [], |r| r.get(0)).unwrap();
        let month: String = c
            .query_row("SELECT strftime('%Y-%m', 'now', 'localtime')", [], |r| {
                r.get(0)
            })
            .unwrap();
        check(c, now, true, 100);
        assert_eq!(days(c, 1, &month).unwrap().last().unwrap().checks, 1);
        let kept: i64 = c
            .query_row("SELECT count(*) FROM site_days", [], |r| r.get(0))
            .unwrap();
        assert_eq!(kept, 0, "today isn't over");
        c.execute(
            "INSERT INTO site_days VALUES (1, '2020-01-05', 1, 1, 1, 1, 1)",
            [],
        )
        .unwrap();
        c.execute("UPDATE uptime SET at = at - 172800", []).unwrap();
        close_days(c, 1).unwrap();
        let old: i64 = c
            .query_row(
                "SELECT count(*) FROM site_days WHERE day < '2021'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(old, 0);
    }

    /// 0014 makes the same spans of old checks as `checked` makes of new ones.
    #[test]
    fn old_checks_become_the_same_downtime_as_new_ones() {
        // (seconds, up): down twice, once over a night without checks, and still down.
        let story = [
            (0, true),
            (300, false),
            (600, false),
            (900, true),
            (1200, false),
            (40_000, false),
            (40_300, true),
            (40_600, false),
            (80_000, true),
            (80_300, false),
        ];
        let (_d, s) = db();
        for (t, up) in story {
            check(s.conn(), 1_000_000 + t, up, 1);
        }
        let new = downs(s.conn(), 1, 0, i64::MAX).unwrap();
        let brief: Vec<(i64, Option<i64>, bool)> = new
            .iter()
            .map(|d| (d.started - 1_000_000, d.ended.map(|e| e - 1_000_000), d.cut))
            .collect();
        assert_eq!(
            brief,
            [
                (300, Some(900), false),
                (1200, Some(1200), true),
                (40_000, Some(40_300), false),
                (40_600, Some(40_600), true),
                (80_300, None, false),
            ]
        );
        let c = s.conn();
        c.execute("DELETE FROM downtime", []).unwrap();
        c.execute(
            "UPDATE uptime SET error = 'The server didn''t answer.' WHERE NOT up",
            [],
        )
        .unwrap();
        let sql = include_str!("../migrations/0014_report_history.sql");
        let from = sql.find("INSERT INTO downtime").unwrap();
        let to = from + sql[from..].find(';').unwrap();
        c.execute_batch(&sql[from..to]).unwrap();
        assert_eq!(downs(c, 1, 0, i64::MAX).unwrap(), new);
    }

    #[test]
    fn downtime_starts_at_the_first_failed_try_and_months_share_a_long_one() {
        let (_d, s) = db();
        let c = s.conn();
        checked(c, 1, 1000, false, "The home page answered 503.", Some(940)).unwrap();
        checked(c, 1, 1300, true, "", None).unwrap();
        let d = downs(c, 1, 0, 5000).unwrap();
        assert_eq!((d[0].started, d[0].ended), (940, Some(1300)));
        assert_eq!(d[0].reason, "The home page answered 503.");
        assert_eq!(
            downs(c, 1, 0, 1000).unwrap(),
            downs(c, 1, 1000, 2000).unwrap()
        );
        assert!(downs(c, 1, 1301, 2000).unwrap().is_empty());
    }

    fn vuln(id: &str, version: &str, title: &str) -> Vulnerability {
        Vulnerability {
            kind: "plugin".into(),
            id: id.into(),
            name: id.to_uppercase(),
            installed: version.into(),
            title: title.into(),
            severity: Some("high".into()),
            fixed_in: Some("2.0".into()),
            link: None,
        }
    }

    #[test]
    fn a_new_inventory_ends_what_was_removed_or_updated_past_the_fix() {
        let (_d, s) = db();
        let c = s.conn();
        let r = Report {
            site_id: 1,
            checked_at: 10,
            vulnerabilities: vec![
                vuln("a", "1.0", "Hole"),
                vuln("b", "1.0", "Hole"),
                Vulnerability {
                    fixed_in: None,
                    ..vuln("c", "1.0", "Hole")
                },
            ],
            ..Default::default()
        };
        let item = |id: &str, version: &str| crate::fleet::Item {
            id: id.into(),
            version: version.into(),
            ..Default::default()
        };
        let inv = |plugins: Vec<crate::fleet::Item>| Inventory {
            plugins,
            ..Default::default()
        };
        let before = inv(vec![item("a", "1.0"), item("b", "1.0"), item("c", "1.0")]);
        scanned(c, &r, &[], |k, i| runs(&before, Mode::ClassicMonks, k, i)).unwrap();
        let read = |t: i64, inv: &Inventory, mode: Mode| {
            inventoried(c, 1, t, |k, i| runs(inv, mode, k, i)).unwrap();
            let open = open_problems(c, Some(1)).unwrap();
            open.into_iter().map(|(_, v)| v.id).collect::<Vec<_>>()
        };
        assert_eq!(read(20, &before, Mode::ClassicMonks), ["a", "b", "c"]);
        // The plugin list couldn't be read: nothing was removed.
        assert_eq!(read(25, &inv(vec![]), Mode::ClassicMonks), ["a", "b", "c"]);
        // Updated, but not far enough; updated to the fix; and to a version nobody asked about yet.
        let after = inv(vec![item("a", "1.9"), item("b", "2.0"), item("c", "3.0")]);
        assert_eq!(read(30, &after, Mode::ClassicMonks), ["a", "c"]);
        // Removed.
        assert_eq!(
            read(40, &inv(vec![item("c", "3.0")]), Mode::ClassicMonks),
            ["c"]
        );
        assert!(
            read(50, &inv(vec![]), Mode::Basic).is_empty(),
            "its last plugin"
        );
        let f = found(c, 1, 0, i64::MAX).unwrap();
        let gone: Vec<_> = f
            .iter()
            .map(|f| (f.gone_at, f.gone_to.as_deref()))
            .collect();
        assert_eq!(
            gone,
            [(Some(40), None), (Some(30), Some("2.0")), (Some(50), None)]
        );
    }

    #[test]
    fn a_problem_is_only_fixed_when_the_version_changed_and_somebody_answered() {
        let (_d, s) = db();
        let c = s.conn();
        let scan = |t: i64, v: Vec<Vulnerability>, missed: &[&str], runs: &[(&str, &str)]| {
            let r = Report {
                site_id: 1,
                checked_at: t,
                vulnerabilities: v,
                ..Default::default()
            };
            let missed: Vec<_> = missed
                .iter()
                .map(|m| ("plugin".into(), m.to_string()))
                .collect();
            scanned(c, &r, &missed, |_, id| {
                Some(runs.iter().find(|x| x.0 == id).map(|x| x.1.to_string()))
            })
            .unwrap();
            found(c, 1, 0, i64::MAX).unwrap()
        };
        let f = scan(10, vec![vuln("a", "1.0", "Hole")], &[], &[("a", "1.0")]);
        assert_eq!((f.len(), f[0].found_at, f[0].gone_at), (1, 10, None));
        // No answer about it: still open, not fixed.
        let f = scan(20, vec![], &["a"], &[("a", "1.0")]);
        assert_eq!(f[0].gone_at, None);
        // The list gave it another title: the same problem, found the same day.
        let f = scan(
            30,
            vec![vuln("a", "1.0", "Hole (CVE-1)")],
            &[],
            &[("a", "1.0")],
        );
        assert_eq!(
            (f.len(), f[0].title.as_str(), f[0].found_at),
            (1, "Hole (CVE-1)", 10)
        );
        // Updated.
        let f = scan(40, vec![], &[], &[("a", "2.0")]);
        assert_eq!(
            (f[0].gone_at, f[0].gone_to.as_deref()),
            (Some(40), Some("2.0"))
        );
        assert_eq!(f[0].installed, "1.0");
        // Put back to the old version: it is a problem again, beside the fixed one.
        let f = scan(
            50,
            vec![vuln("a", "1.0", "Hole (CVE-1)")],
            &[],
            &[("a", "1.0")],
        );
        assert_eq!(f.len(), 2);
        // Removed, even though nobody was asked about it.
        let f = scan(60, vec![vuln("b", "1.0", "Other")], &["a"], &[("b", "1.0")]);
        assert_eq!((f[1].gone_at, f[1].gone_to.as_deref()), (Some(60), None));
        // An empty answer once: the problem stays open.
        let f = scan(70, vec![], &[], &[("b", "1.0")]);
        assert_eq!((f.len(), f[2].gone_at), (3, None));
        // It is back in the list: the days without it start over.
        let day = 86_400;
        scan(day, vec![vuln("b", "1.0", "Other")], &[], &[("b", "1.0")]);
        assert_eq!(scan(day + 80, vec![], &[], &[("b", "1.0")]).len(), 3);
        // The next answer agrees, a day later: it never was one.
        assert_eq!(scan(2 * day + 80, vec![], &[], &[("b", "1.0")]).len(), 2);
        let s = scans(c, 1, 0, 65).unwrap();
        assert_eq!(
            (s.count, s.first_at, s.last_at, s.partial),
            (6, Some(10), Some(60), 2)
        );
        assert_eq!(s.changed, None, "never compared");
        // It is about now, whichever month the rest is about.
        for (at, changed) in [(80, r#"["WordPress"]"#), (90, "[]")] {
            c.execute(
                "INSERT INTO security_scans (site_id, at, missed, changed) VALUES (1, ?1, 0, ?2)",
                params![at, changed],
            )
            .unwrap();
            let now = scans(c, 1, 0, 65).unwrap().changed.unwrap();
            assert_eq!(now.len(), usize::from(at == 80));
        }
        assert_eq!(found(c, 1, 0, 10).unwrap().len(), 0);
    }
}
