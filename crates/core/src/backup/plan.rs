// SPDX-License-Identifier: GPL-3.0-or-later
//! When a site is backed up by itself, which of its backups go, and what a person is told when that doesn't work.
//!
//! Backups go only right after a new complete one of the same site, never because time went by. The rungs count days,
//! weeks and months that have a backup, not days on a calendar, so a computer that was off, or a clock that jumps, makes
//! nothing old.

use std::collections::{BTreeSet, HashSet};
use std::path::Path;
use std::sync::Arc;

use jiff::{Timestamp, ToSpan, Zoned};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use super::store::{self, Lists, SiteStore, StoreError};
use super::{Backup, DAY, NEEDS_PLUGIN, save_settings, select, settings};
use crate::Core;
use crate::activity::{Actor, Outcome};
use crate::alerts::{NAME, count, lasted, site_name};
use crate::connect::{SiteError, plain};
use crate::sites::Mode;

const HOUR: i64 = 3600;
/// A backup that failed is tried once more after this long.
const RETRY: i64 = HOUR;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Every {
    Off,
    Day,
    Week,
}

/// When a site is backed up, in this computer's time zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub every: Every,
    pub hour: i8,
    /// 1 is Monday; only for every week.
    pub weekday: i8,
}

#[derive(Debug, Clone, Serialize)]
pub struct SitePlan {
    pub site_id: i64,
    #[serde(flatten)]
    pub plan: Plan,
    /// The next time it is due.
    pub next: Option<i64>,
}

/// How many backups of a site stay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Keep {
    /// All backups of the last so many days that have one.
    pub days: u32,
    /// Then the last one of each of so many weeks, and months.
    pub weeks: u32,
    pub months: u32,
    /// Those made before an update, in days.
    pub updates: u32,
}

impl Default for Keep {
    fn default() -> Self {
        Self {
            days: 7,
            weeks: 4,
            months: 3,
            updates: 7,
        }
    }
}

impl Keep {
    fn checked(self) -> Result<Self, SiteError> {
        let fine = (1..=90).contains(&self.days)
            && self.weeks <= 52
            && self.months <= 60
            && (1..=90).contains(&self.updates);
        if fine {
            Ok(self)
        } else {
            Err(plain(
                "Keep 1 to 90 days, up to 52 weeks and 60 months, and those from before an update 1 to 90 days.",
            ))
        }
    }

    /// Lets more go than the other one.
    fn fewer_than(&self, o: &Self) -> bool {
        self.days < o.days
            || self.weeks < o.weeks
            || self.months < o.months
            || self.updates < o.updates
    }
}

impl Plan {
    /// The last time at or before `now` it should run, and the next one.
    fn around(&self, now: &Zoned) -> Option<(i64, i64)> {
        if self.every == Every::Off {
            return None;
        }
        let t = now.timestamp().as_second();
        let (mut last, mut next) = (None, None);
        for n in -8..=8 {
            let day = now.date().checked_add(n.days()).ok()?;
            if self.every == Every::Week && day.weekday().to_monday_one_offset() != self.weekday {
                continue;
            }
            // An hour the clocks skip is the one after it; one that comes twice is the first.
            let at = day.at(self.hour, 0, 0, 0).to_zoned(now.time_zone().clone());
            let at = at.ok()?.timestamp().as_second();
            if at <= t {
                last = Some(at);
            } else if next.is_none() {
                next = Some(at);
            }
        }
        Some((last?, next?))
    }
}

/// A site's row in `backup_plans`.
struct Due {
    site: i64,
    plan: Plan,
    slot: i64,
    /// 0: tried again already.
    retry_at: Option<i64>,
}

impl Due {
    /// The time it should have run and nobody dealt with, however many went by.
    fn is(&self, now: &Zoned) -> Option<i64> {
        let (last, _) = self.plan.around(now)?;
        let t = now.timestamp().as_second();
        // One from the future: the clock was set back since.
        if self.slot < last || self.slot > t {
            return Some(last);
        }
        self.retry_at
            .filter(|&at| at > 0 && (t >= at || at - t > RETRY))
            .map(|_| last)
    }
}

fn every(s: &str) -> Every {
    match s {
        "day" => Every::Day,
        "week" => Every::Week,
        _ => Every::Off,
    }
}

fn due(r: &Row) -> rusqlite::Result<Due> {
    Ok(Due {
        site: r.get(0)?,
        plan: Plan {
            every: every(&r.get::<_, String>(1)?),
            hour: r.get(2)?,
            weekday: r.get(3)?,
        },
        slot: r.get(4)?,
        retry_at: r.get(5)?,
    })
}

fn plans(c: &Connection) -> rusqlite::Result<Vec<Due>> {
    c.prepare_cached(
        "SELECT site_id, every, hour, weekday, slot, retry_at FROM backup_plans WHERE every <> 'off' ORDER BY slot, site_id",
    )?
    .query_map([], due)?
    .collect()
}

/// What decides about one backup.
#[derive(Debug, Clone)]
pub(super) struct One {
    pub id: i64,
    pub at: i64,
    /// Complete, and all of it reads back.
    pub good: bool,
    pub keep: bool,
    pub update: bool,
    /// Its date can't be trusted.
    pub odd: bool,
}

/// Which backups of a site go, now that it has a new complete one. `scheduled`: the rungs count. Without a schedule only
/// those from before an update go, and what a person started stays until they delete it.
///
/// The newest complete one always stays, the newest by its number and the newest by its date, so a clock that jumped can't
/// name the wrong one. One from the future is left alone and counts for nothing. What isn't complete has rungs of its own,
/// so it never takes the place of a good one.
pub(super) fn to_go(all: &[One], n: &Keep, scheduled: bool, now: &Zoned) -> Vec<i64> {
    let t = now.timestamp().as_second();
    let good = || all.iter().filter(|o| o.good);
    let mut stay: HashSet<i64> = HashSet::new();
    stay.extend(good().map(|o| o.id).max());
    stay.extend(good().max_by_key(|o| (o.at, o.id)).map(|o| o.id));
    let mine = all.iter().filter(|o| !o.keep && !o.odd && o.at <= t + DAY);
    let (update, mut rest): (Vec<&One>, Vec<&One>) = mine.partition(|o| o.update);
    let mut go: Vec<i64> = update
        .iter()
        .filter(|o| o.at < t - n.updates as i64 * DAY)
        .map(|o| o.id)
        .collect();
    if scheduled {
        rest.sort_by_key(|o| std::cmp::Reverse((o.at, o.id)));
        for good in [true, false] {
            let (mut days, mut weeks, mut months) = <(Vec<_>, Vec<_>, Vec<_>)>::default();
            for o in rest.iter().filter(|o| o.good == good) {
                let at =
                    Timestamp::from_second(o.at).map(|at| at.to_zoned(now.time_zone().clone()));
                let Ok(at) = at else {
                    stay.insert(o.id);
                    continue;
                };
                let day = at.date();
                let week = day.iso_week_date();
                let mut new = false;
                if !days.contains(&day) {
                    days.push(day);
                }
                new |= days.len() <= n.days as usize;
                let week = (week.year(), week.week());
                if !weeks.contains(&week) {
                    weeks.push(week);
                    new |= weeks.len() <= n.weeks as usize;
                }
                let month = (day.year(), day.month());
                if !months.contains(&month) {
                    months.push(month);
                    new |= months.len() <= n.months as usize;
                }
                if new {
                    stay.insert(o.id);
                }
            }
        }
        go.extend(rest.iter().map(|o| o.id));
    }
    go.retain(|id| !stay.contains(id));
    go
}

impl Core {
    /// When each site is backed up by itself. Those without a schedule aren't in it.
    pub(super) fn backup_plans(&self) -> Result<Vec<SitePlan>, SiteError> {
        let now = self.clock.now();
        let plans = self.db(plans)?.into_iter().map(|d| SitePlan {
            site_id: d.site,
            plan: d.plan,
            next: d.plan.around(&now).map(|(_, next)| next),
        });
        Ok(plans.collect())
    }

    /// How many backups would go with these numbers, or if this site had a schedule, each site's after its next one.
    /// `None`: with the numbers there are.
    pub fn backups_to_go(
        &self,
        keep: impl Into<Option<Keep>>,
        site: Option<i64>,
    ) -> Result<usize, SiteError> {
        let keep = match keep.into() {
            Some(k) => k,
            None => self.db(settings)?.keep,
        };
        let now = self.clock.now();
        let rows = self.db(|c| select(c, "state IN ('complete', 'incomplete')", []))?;
        let plans: HashSet<i64> = self.db(plans)?.into_iter().map(|d| d.site).collect();
        let mut folders: BTreeSet<&str> = rows.iter().map(|b| &*b.folder).collect();
        if let Some(site) = site {
            let mine = rows.iter().filter(|b| b.site_id == Some(site));
            folders = mine.map(|b| &*b.folder).collect();
        }
        let mut n = 0;
        for f in folders {
            let here: Vec<&Backup> = rows.iter().filter(|b| b.folder == f).collect();
            let of = here.iter().find_map(|b| b.site_id);
            let scheduled = of.is_some_and(|s| plans.contains(&s) || site == Some(s));
            if of.is_none() {
                continue;
            }
            let all: Vec<One> = here.iter().map(|b| one(b, false)).collect();
            n += to_go(&all, &keep, scheduled, &now).len();
        }
        Ok(n)
    }

    /// Keep so many. `agreed`: how many the person was told would go; with more than that nothing is saved.
    pub fn set_backup_keep(&self, keep: Keep, agreed: usize) -> Result<(), SiteError> {
        let keep = keep.checked()?;
        let was = self.db(settings)?.keep;
        if keep.fewer_than(&was) {
            self.agreed(self.backups_to_go(keep, None)?, agreed)?;
        }
        self.db(|c| {
            let s = super::Settings {
                keep,
                ..settings(c)?
            };
            save_settings(c, &s)
        })?;
        self.record(
            Actor::Human,
            None,
            "Changed how many backups are kept",
            Outcome::Done,
            &format!(
                "{}, {}, {}, before an update {}.",
                count(keep.days as usize, "day"),
                count(keep.weeks as usize, "week"),
                count(keep.months as usize, "month"),
                count(keep.updates as usize, "day")
            ),
        );
        self.backups_changed();
        Ok(())
    }

    fn agreed(&self, go: usize, agreed: usize) -> Result<(), SiteError> {
        if go <= agreed {
            return Ok(());
        }
        Err(plain(format!(
            "{} would be deleted. Nothing was changed.",
            count(go, "backup")
        )))
    }

    /// Back a site up by itself from now on, or stop doing that. `agreed` as above.
    pub fn set_backup_plan(
        &self,
        site_id: i64,
        plan: Plan,
        agreed: usize,
    ) -> Result<(), SiteError> {
        let site = self.site(site_id)?;
        if !(0..=23).contains(&plan.hour) || !(1..=7).contains(&plan.weekday) {
            return Err(plain("Pick an hour and a day."));
        }
        if plan.every != Every::Off {
            if site.mode != Mode::ClassicMonks {
                return Err(plain(NEEDS_PLUGIN));
            }
            let on = self.db(plans)?.iter().any(|d| d.site == site_id);
            if !on {
                self.agreed(self.backups_to_go(None, Some(site_id))?, agreed)?;
            }
        }
        let now = self.clock.now();
        // What went by before isn't missed.
        let slot = plan.around(&now).map_or(0, |(last, _)| last);
        let word = match plan.every {
            Every::Off => "off",
            Every::Day => "day",
            Every::Week => "week",
        };
        self.db(|c| {
            c.execute(
                "INSERT INTO backup_plans (site_id, every, hour, weekday, since, slot) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (site_id) DO UPDATE SET every = ?2, hour = ?3, weekday = ?4, since = ?5, slot = ?6, retry_at = NULL,
                     fails = iif(?2 = 'off', 0, fails)",
                params![site_id, word, plan.hour, plan.weekday, now.timestamp().as_second(), slot],
            )
        })?;
        self.record(
            Actor::Human,
            Some(site_id),
            &match plan.every {
                Every::Off => "Turned off scheduled backups".into(),
                Every::Day => format!("Backs up every day at {:02}:00", plan.hour),
                Every::Week => format!("Backs up every week at {:02}:00", plan.hour),
            },
            Outcome::Done,
            &site.name,
        );
        self.backups_changed();
        self.problems_changed();
        Ok(())
    }

    /// Mark a backup to stay, whatever the numbers say.
    pub fn keep_backup(&self, id: i64, on: bool) -> Result<(), SiteError> {
        let _one = self.backups.choosing.lock().unwrap();
        if self.backups_move() {
            return Err(plain(super::MOVES));
        }
        let b = self.backup_row(id)?;
        if !b.finished() {
            return Err(plain("Only a finished backup can be kept."));
        }
        // Noted beside the backup too, so it holds on another computer.
        store::keep_mark(Path::new(&b.folder), &b.list, on)?;
        self.db(|c| {
            c.execute(
                "UPDATE backups SET keep = ?2 WHERE id = ?1",
                params![id, on],
            )
        })?;
        self.backups_changed();
        Ok(())
    }

    /// Start the backup that is due the longest, if any. One at a time, so a person never waits for a whole row of
    /// them; what was missed while this computer was off is caught up with once, not once for each time.
    pub fn run_backup_schedule(self: &Arc<Self>) {
        if self.headless {
            return;
        }
        let now = self.clock.now();
        let Ok(all) = self.db(plans) else { return };
        let due: Vec<(Due, i64)> = all
            .into_iter()
            .filter_map(|d| d.is(&now).map(|slot| (d, slot)))
            .collect();
        let gone = !due.is_empty() && !self.folder_there().unwrap_or(false);
        let was = self.db(|c| {
            let s = settings(c)?;
            if s.gone != gone {
                save_settings(c, &super::Settings { gone, ..s.clone() })?;
            }
            Ok(s.gone)
        });
        if was.is_ok_and(|was| was != gone) || !due.is_empty() {
            self.problems_changed();
        }
        // They are due until the disk is back.
        if due.is_empty() || gone || self.is_offline() {
            return;
        }
        for (d, slot) in due {
            {
                let busy = self.backups.busy.lock().unwrap();
                if busy.values().any(|b| b.scheduled || b.doing == "move") {
                    return;
                }
                if busy.values().any(|b| b.site_id == Some(d.site)) {
                    continue;
                }
            }
            let Ok(site) = self.site(d.site) else {
                continue;
            };
            if site.mode != Mode::ClassicMonks || site.sign_in_again
                || self.job_runs_on(d.site)
                // It is due until the restore is finished.
                || self.restore_open(d.site)
            {
                continue;
            }
            // The first try of its time leaves room for a second one, that one doesn't.
            let first = d.slot != slot;
            let _ = self.db(|c| {
                c.execute(
                    "UPDATE backup_plans SET slot = ?2, retry_at = ?3 WHERE site_id = ?1",
                    params![d.site, slot, if first { None } else { Some(0) }],
                )
            });
            match self.begin_backup(d.site, Some(super::Why::Schedule)) {
                Ok(_) => return,
                Err(e) => {
                    self.record(
                        Actor::Human,
                        Some(d.site),
                        "Made a backup on its schedule",
                        Outcome::Failed,
                        &e.to_string(),
                    );
                    self.backup_over(d.site, "failed");
                }
            }
        }
    }

    /// A backup ended: what its schedule and the alerts make of it.
    pub(super) fn backup_over(&self, site: i64, state: &str) {
        let again = self.now() + RETRY;
        let _ = self.db(|c| {
            c.execute(
                "UPDATE backup_plans SET
                     fails = CASE ?2 WHEN 'complete' THEN 0 WHEN 'stopped' THEN fails ELSE fails + 1 END,
                     retry_at = CASE WHEN ?2 = 'failed' AND retry_at IS NULL THEN ?3 WHEN ?2 = 'failed' THEN 0 END
                 WHERE site_id = ?1",
                params![site, state, again],
            )
        });
        self.problems_changed();
    }

    /// Right after a new complete backup: which of the site's go now. Nothing does unless everything in the folder can be
    /// read, and everything this app knows of is in it.
    pub(super) fn let_go(&self, store: &SiteStore, made: i64) -> Result<(), StoreError> {
        let _one = self.backups.choosing.lock().unwrap();
        let look = || -> Result<_, SiteError> {
            let made = self.backup_row(made)?;
            let rows = self.db(|c| {
                let sql = "folder = ?1 AND state IN ('complete', 'incomplete')";
                select(c, sql, [&made.folder])
            })?;
            let on = self.db(|c| {
                let sql = "SELECT 1 FROM backup_plans WHERE site_id = ?1 AND every <> 'off'";
                let on: Option<i64> = c.query_row(sql, [made.site_id], |r| r.get(0)).optional()?;
                Ok(on.is_some())
            })?;
            Ok((
                rows,
                self.db(settings)?.keep,
                on,
                self.db(Self::restores_use)?,
            ))
        };
        let Ok((rows, keep, scheduled, used)) = look() else {
            return store.tidy();
        };
        let now = self.clock.now();
        let (mut away, mut lost) = (vec![], vec![]);
        let gone = store.thin(|there: &Lists| {
            let mut all = vec![];
            for b in &rows {
                if there.names.contains(&b.list) {
                    all.push(one(b, there.kept.contains(&b.list) || used.contains(&b.id)));
                } else if there.gone.contains(&b.list) {
                    away.push(b.id);
                } else if !b.damaged {
                    lost.push(b.id);
                }
            }
            if !lost.is_empty() || !all.iter().any(|o| o.id == made) {
                return vec![];
            }
            let go = to_go(&all, &keep, scheduled, &now);
            let names = rows.iter().filter(|b| go.contains(&b.id));
            names.map(|b| b.list.clone()).collect()
        })?;
        let _ = self.db(|c| {
            for id in &lost {
                c.execute("UPDATE backups SET damaged = 1 WHERE id = ?1", [id])?;
            }
            for id in &away {
                c.execute("DELETE FROM backups WHERE id = ?1", [id])?;
            }
            for name in &gone {
                c.execute("DELETE FROM backups WHERE list = ?1", [name])?;
            }
            Ok(())
        });
        if !gone.is_empty() {
            self.record(
                Actor::Human,
                rows[0].site_id,
                &format!("Deleted {}", count(gone.len(), "old backup")),
                Outcome::Done,
                "As set under Settings, Backups.",
            );
        }
        Ok(())
    }
}

fn one(b: &Backup, kept: bool) -> One {
    One {
        id: b.id,
        at: b.started_at,
        good: b.good(),
        keep: b.keep || kept,
        update: b.why == "update",
        odd: b.odd_clock,
    }
}

/// Something about backups a person should know of, for the alerts.
pub(crate) struct Trouble {
    pub key: String,
    pub site: Option<i64>,
    pub title: String,
    pub body: String,
    pub since: i64,
}

/// What is wrong with the schedules, from the database alone. What has one cause is one line: a folder that isn't
/// there, or a computer that was off.
pub(crate) fn troubles(c: &Connection, now: i64) -> rusqlite::Result<Vec<Trouble>> {
    let mut out = vec![];
    let mut st = c.prepare_cached(
        "SELECT p.site_id, s.name, s.url, s.sign_in_again, p.every, p.since, p.slot, p.fails,
                (SELECT max(started_at) FROM backups b WHERE b.site_id = p.site_id AND b.state = 'complete' AND NOT b.damaged
                 AND b.started_at <= ?1)
         FROM backup_plans p JOIN sites s ON s.id = p.site_id WHERE p.every <> 'off' ORDER BY p.site_id",
    )?;
    let mut rows = st.query([now])?;
    let (mut waits, mut oldest) = (0, now);
    while let Some(r) = rows.next()? {
        let (site, name, url): (i64, String, String) = (r.get(0)?, r.get(1)?, r.get(2)?);
        let (again, every): (bool, String) = (r.get(3)?, r.get(4)?);
        let (since, slot, fails): (i64, i64, i64) = (r.get(5)?, r.get(6)?, r.get(7)?);
        let good: Option<i64> = r.get(8)?;
        let between = if every == "week" { 7 * DAY } else { DAY };
        let last = good.unwrap_or(since).max(since);
        let late = now - last > 2 * between;
        // Nobody was there to begin it when it was time.
        let missed = now - slot > between + HOUR;
        let have = match good {
            Some(at) => format!("The last complete backup is {} old.", lasted(now - at)),
            None => "There is no complete backup of it yet.".into(),
        };
        let why = if fails >= 2 {
            let mut last = select(
                c,
                "site_id = ?1 AND state IN ('failed', 'incomplete')",
                [site],
            )?;
            let said = match last.drain(..).next() {
                Some(b) if b.state == "failed" => b.message,
                Some(_) => "Backups says what is missing.".into(),
                None => String::new(),
            };
            format!("The last {fails} backups failed or aren't complete. {said}")
        } else if late && again {
            "Sign in to the site again, then its backups go on.".into()
        } else if late && missed {
            (waits, oldest) = (waits + 1, oldest.min(last));
            continue;
        } else if late {
            "None of its backups got to the end lately.".into()
        } else {
            continue;
        };
        out.push(Trouble {
            key: format!("backup:{site}"),
            site: Some(site),
            title: format!("{} isn't being backed up", site_name(&name, &url, NAME)),
            body: format!("{} {have}", why.trim_end()),
            since: last,
        });
    }
    drop(rows);
    // Nobody may be there to read why an update didn't run in its window.
    let mut st = c.prepare_cached(
        "SELECT b.site_id, s.name, s.url, b.message, b.started_at FROM backups b JOIN sites s ON s.id = b.site_id
         WHERE b.why = 'update' AND b.state IN ('failed', 'incomplete') AND b.started_at > ?1 - 7 * 86400
           AND NOT EXISTS (SELECT 1 FROM backups n WHERE n.site_id = b.site_id AND n.id <> b.id
                           AND (n.started_at > b.started_at OR n.id > b.id) AND n.state IN ('complete', 'failed', 'incomplete'))",
    )?;
    let mut rows = st.query([now])?;
    while let Some(r) = rows.next()? {
        let (site, name, url): (i64, String, String) = (r.get(0)?, r.get(1)?, r.get(2)?);
        if out.iter().any(|t: &Trouble| t.site == Some(site)) {
            continue;
        }
        let why: String = r.get(3)?;
        out.push(Trouble {
            key: format!("backup:{site}"),
            site: Some(site),
            title: format!("{} wasn't updated", site_name(&name, &url, NAME)),
            body: format!("The backup before the update failed or isn't complete, so nothing was changed. {why}"),
            since: r.get(4)?,
        });
    }
    if waits > 0 {
        let sites = match waits {
            1 => "1 site waits".into(),
            n => format!("{n} sites wait"),
        };
        out.push(if settings(c)?.gone {
            Trouble {
                key: "backup:folder".into(),
                site: None,
                title: "The backup folder isn't there".into(),
                body: format!(
                    "{sites} for it. Connect its disk, or choose another folder under Backups. Nothing was deleted."
                ),
                since: oldest,
            }
        } else {
            Trouble {
                key: "backup:missed".into(),
                site: None,
                title: "Backups are catching up".into(),
                body: format!(
                    "This computer was off, asleep or offline, or WP Sites HQ wasn't running. {sites} for a backup, and they are made now, one after another."
                ),
                since: oldest,
            }
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> Zoned {
        s.parse().unwrap()
    }

    fn secs(z: &Zoned) -> i64 {
        z.timestamp().as_second()
    }

    /// Runs a site's schedule for so many days, hour by hour, and lets go what should.
    struct Site {
        now: Zoned,
        plan: Due,
        all: Vec<One>,
        next: i64,
        made: usize,
    }

    impl Site {
        fn new(start: &str, plan: Plan) -> Self {
            let now = at(start);
            let slot = plan.around(&now).unwrap().0;
            Self {
                now,
                plan: Due {
                    site: 1,
                    plan,
                    slot,
                    retry_at: None,
                },
                all: vec![],
                next: 1,
                made: 0,
            }
        }

        fn add(&mut self, good: bool, update: bool) -> i64 {
            let id = self.next;
            self.next += 1;
            let one = One {
                id,
                at: secs(&self.now),
                good,
                keep: false,
                update,
                odd: false,
            };
            self.all.push(one);
            if good {
                let go = to_go(&self.all, &Keep::default(), true, &self.now);
                self.all.retain(|o| !go.contains(&o.id));
            }
            id
        }

        fn hour(&mut self, good: bool) {
            self.now = self.now.checked_add(1.hour()).unwrap();
            if let Some(slot) = self.plan.is(&self.now) {
                self.plan.slot = slot;
                self.made += 1;
                self.add(good, false);
            }
        }

        fn days(&self) -> Vec<String> {
            let day = |o: &One| {
                let z = Timestamp::from_second(o.at)
                    .unwrap()
                    .to_zoned(self.now.time_zone().clone());
                z.strftime("%m-%d %H").to_string()
            };
            self.all.iter().map(day).collect()
        }
    }

    const DAILY: Plan = Plan {
        every: Every::Day,
        hour: 2,
        weekday: 1,
    };

    #[test]
    fn sixty_days_keep_exactly_the_right_ones() {
        // Over the night the clocks go forward: 02:00 on 28 March isn't there.
        let mut s = Site::new("2027-03-01T10:00:00[Europe/Berlin]", DAILY);
        for hour in 0..60 * 24 {
            s.hour(true);
            // Never fewer than there can be, on any day.
            assert_eq!(
                s.all.last().map_or(0, |o| o.id as usize),
                s.made,
                "hour {hour}"
            );
        }
        assert_eq!(s.made, 60);
        assert_eq!(
            s.days(),
            [
                "03-31 02", "04-11 02", "04-18 02", "04-24 02", "04-25 02", "04-26 02", "04-27 02",
                "04-28 02", "04-29 02", "04-30 02"
            ]
        );
    }

    /// Sixty days that end on 30 April, with one kept and one from before an update.
    fn sixty() -> Site {
        let mut s = Site::new("2027-03-01T10:00:00[Europe/Berlin]", DAILY);
        for hour in 0..60 * 24 {
            s.hour(true);
            if hour == 200 {
                s.all.last_mut().unwrap().keep = true;
            }
        }
        s
    }

    #[test]
    fn what_a_person_keeps_and_what_is_from_before_an_update_has_its_own_rule() {
        let mut s = sixty();
        assert_eq!(s.days()[0], "03-09 02", "kept");
        assert_eq!(s.all.len(), 11);
        s.add(true, true);
        for _ in 0..7 * 24 {
            s.hour(true);
        }
        assert!(s.all.iter().any(|o| o.update), "seven days");
        for _ in 0..24 {
            s.hour(true);
        }
        assert!(!s.all.iter().any(|o| o.update));
        // Without a schedule nothing else goes.
        let mut all: Vec<One> = s.all.clone();
        all.iter_mut().for_each(|o| o.at -= 900 * DAY);
        assert!(to_go(&all, &Keep::default(), false, &s.now).is_empty());
    }

    #[test]
    fn what_fails_never_pushes_out_what_is_good() {
        let mut s = sixty();
        let good = s.days();
        for _ in 0..90 * 24 {
            s.hour(false);
        }
        // Then a good one, and the bad ones have their own rungs.
        s.hour(true);
        s.add(true, false);
        let left: Vec<String> = {
            s.all.retain(|o| o.good);
            s.days()
        };
        // One new day, week and month: one goes from the days and one from the weeks, as with any good one.
        let mut want: Vec<String> = good.clone();
        want.retain(|d| d != "04-24 02" && d != "04-11 02");
        want.push("07-29 12".into());
        assert_eq!(left, want);
        // Nothing but failed ones after the last good one: it stays, however old.
        let one = |id, good| One {
            id,
            at: secs(&s.now) - 900 * DAY + id,
            good,
            keep: false,
            update: true,
            odd: false,
        };
        let all: Vec<One> = (1..50).map(|id| one(id, id == 1)).collect();
        let go = to_go(&all, &Keep::default(), true, &s.now);
        assert!(!go.contains(&1) && go.len() == 48);
    }

    #[test]
    fn a_clock_a_year_off_deletes_nothing() {
        for years in [-1, 1] {
            let mut s = sixty();
            let before: Vec<i64> = s.all.iter().map(|o| o.id).collect();
            s.now = s.now.checked_add(years.years()).unwrap();
            // It is due at once, not after a year.
            s.hour(true);
            assert_eq!(s.made, 61);
            let left: Vec<i64> = s.all.iter().map(|o| o.id).collect();
            // Forward, the days before still count as the newest: one new backup takes one place of each rung at most.
            let gone: Vec<&i64> = before.iter().filter(|id| !left.contains(id)).collect();
            assert!(gone.len() <= 3, "{years}: {gone:?}");
            // The one that was the newest is still there.
            assert!(left.contains(before.last().unwrap()));
            if years < 0 {
                assert!(gone.is_empty(), "all of them are from the future: {gone:?}");
            }
            // And back to the right time it goes on.
            s.now = s.now.checked_add((-years).years()).unwrap();
            for _ in 0..48 {
                s.hour(true);
            }
            assert!(s.all.iter().any(|o| o.id == *before.last().unwrap()));
        }
    }

    #[test]
    fn a_week_asleep_is_one_backup_and_a_failure_one_more_try() {
        let mut s = Site::new("2027-03-01T10:00:00[UTC]", DAILY);
        s.now = at("2027-03-08T10:00:00[UTC]");
        s.hour(true);
        s.hour(true);
        assert_eq!(s.made, 1);
        // One try more, an hour after it failed.
        s.plan.retry_at = Some(secs(&s.now) + RETRY);
        assert_eq!(s.plan.is(&s.now), None);
        let later = s.now.checked_add(1.hour()).unwrap();
        assert!(s.plan.is(&later).is_some());
        s.plan.retry_at = Some(0);
        assert_eq!(s.plan.is(&later), None);
        // Weekly, on a Thursday, seen from a Monday.
        let weekly = Plan {
            every: Every::Week,
            hour: 23,
            weekday: 4,
        };
        let (last, next) = weekly.around(&at("2027-03-08T10:00:00[UTC]")).unwrap();
        assert_eq!(last, secs(&at("2027-03-04T23:00:00[UTC]")));
        assert_eq!(next, secs(&at("2027-03-11T23:00:00[UTC]")));
    }
}
