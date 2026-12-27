// SPDX-License-Identifier: GPL-3.0-or-later
//! Schedules and what they delete, in a whole app with real folders.
use std::collections::BTreeSet;
use std::sync::Arc;

use jiff::{ToSpan, Zoned};

use super::fake::Trick;
use super::plan::{Every, Keep, Plan};
use super::run_tests::{Setup, contents, idle, made, on_site};
use super::*;

const NIGHTLY: Plan = Plan {
    every: Every::Day,
    hour: 2,
    weekday: 1,
};

impl Setup {
    /// A site that is quick to back up.
    async fn small() -> (Self, Arc<Core>) {
        let (s, core) = Self::new().await;
        s.fake(|f| {
            f.files.retain(|p, _| !p.contains("uploads"));
            f.tables.retain(|t| t.0 != "big");
        });
        (s, core)
    }

    fn now(&self) -> Zoned {
        self.clock.1.lock().unwrap().clone()
    }

    /// Both clocks go on, and the schedule is looked at every hour.
    async fn hours(&self, core: &Arc<Core>, n: i64) {
        for _ in 0..n {
            let now = self.now().checked_add(1.hour()).unwrap();
            *self.clock.1.lock().unwrap() = now;
            self.fake(|f| f.now += 3600);
            core.run_backup_schedule();
            idle(core).await;
        }
    }

    /// Only this computer's clock is set.
    fn jump(&self, years: i64) {
        let now = self.now().checked_add(years.years()).unwrap();
        *self.clock.1.lock().unwrap() = now;
    }

    fn fails(&self) {
        self.before(|_, _, _| Trick::Refuse("monks_test", "The site can't."));
    }

    fn works(&self) {
        self.before(|_, _, _| Trick::None);
    }
}

fn days(core: &Core) -> Vec<String> {
    let mut rows = core.db(|c| select(c, "1", [])).unwrap();
    rows.sort_by_key(|b| b.started_at);
    let day = |b: &Backup| {
        let at = jiff::Timestamp::from_second(b.started_at).unwrap();
        at.to_zoned(jiff::tz::TimeZone::UTC)
            .strftime("%m-%d")
            .to_string()
    };
    rows.iter().map(day).collect()
}

fn open(core: &Core) -> Vec<(String, String)> {
    let all = core.alerts(false).unwrap().into_iter();
    all.filter(|a| a.kind == "backup")
        .map(|a| (a.title, a.body))
        .collect()
}

/// The names of the lists on the disk.
fn lists(core: &Core) -> BTreeSet<String> {
    let rows = core.db(|c| select(c, "1", [])).unwrap();
    let dirs: BTreeSet<&str> = rows
        .iter()
        .map(|b| &*b.folder)
        .filter(|d| !d.is_empty())
        .collect();
    let mut out = BTreeSet::new();
    for d in dirs {
        for f in std::fs::read_dir(std::path::Path::new(d).join("backups")).unwrap() {
            let name = f.unwrap().file_name().into_string().unwrap();
            out.extend(name.strip_suffix(".list").map(str::to_owned));
        }
    }
    out
}

fn names(core: &Core) -> BTreeSet<String> {
    let rows = core.db(|c| select(c, "1", [])).unwrap();
    rows.into_iter().map(|b| b.list).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn sixty_days_of_a_real_schedule() {
    let (s, core) = Setup::small().await;
    core.set_backup_plan(s.id, NIGHTLY, 0).unwrap();
    s.hours(&core, 15).await;
    assert!(days(&core).is_empty(), "not before it is time");
    let mut made = 0;
    for day in 0..60 {
        let text = format!("post of day {day}").into_bytes();
        s.fake(|f| f.put("wp-content/today.txt", text));
        s.hours(&core, 24).await;
        made += 1;
        let newest = core.db(|c| select(c, "1", [])).unwrap().remove(0);
        assert_eq!(
            (newest.id, newest.state.as_str(), newest.why.as_str()),
            (made, "complete", "schedule")
        );
    }
    // 2 March to 30 April: seven days, then the last of a week, and of a month.
    let want = [
        "03-31", "04-11", "04-18", "04-24", "04-25", "04-26", "04-27", "04-28", "04-29", "04-30",
    ];
    assert_eq!(days(&core), want);
    assert_eq!(names(&core), lists(&core), "the disk has the same ones");
    // Every one that is left is whole, though most packs they share were written by ones that are gone.
    for b in core.db(|c| select(c, "1", [])).unwrap() {
        core.check_backup(b.id).unwrap();
        idle(&core).await;
        assert!(!core.backup_row(b.id).unwrap().damaged, "{}", b.id);
    }
    let newest = core.db(|c| select(c, "1", [])).unwrap().remove(0);
    assert_eq!(contents(&core, &newest), on_site(&s));
    assert!(open(&core).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_clock_a_year_off_deletes_nothing_and_says_so() {
    for years in [-1, 1] {
        let (s, core) = Setup::small().await;
        let few = Keep {
            days: 1,
            weeks: 0,
            months: 0,
            updates: 1,
        };
        core.set_backup_plan(s.id, NIGHTLY, 0).unwrap();
        s.hours(&core, 24 * 3).await;
        core.set_backup_keep(few, 9).unwrap();
        let before = names(&core);
        assert_eq!(before.len(), 3);
        s.jump(years);
        // It isn't silent for a year, and what it makes meanwhile pushes nothing out.
        s.hours(&core, 1).await;
        assert_eq!(names(&core).len(), 4, "{years}");
        s.hours(&core, 24 * 2).await;
        assert!(names(&core).is_superset(&before), "{years}");
        let odd = core.backup_row(6).unwrap();
        assert!(odd.odd_clock && odd.notes.iter().any(|n| n.title.contains("clock")));
        // Right again: the rule goes on, and the ones with a wrong date stay for a person to look at.
        s.jump(-years);
        s.hours(&core, 24).await;
        let left = core.db(|c| select(c, "1", [])).unwrap();
        let newest = left.iter().max_by_key(|b| b.id).unwrap();
        assert!(!newest.odd_clock, "{years}");
        assert_eq!(left.iter().filter(|b| !b.odd_clock).count(), 1, "{years}");
        assert!(left.len() > 3);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn kept_ones_stay_and_nothing_goes_while_a_list_is_missing() {
    let (s, core) = Setup::small().await;
    let few = Keep {
        days: 1,
        weeks: 0,
        months: 0,
        updates: 1,
    };
    core.set_backup_plan(s.id, NIGHTLY, 0).unwrap();
    s.hours(&core, 24 * 4).await;
    core.keep_backup(1, true).unwrap();
    // Fewer: how many go is said first, and nothing happens without that number.
    assert_eq!(core.backups_to_go(few, None).unwrap(), 2);
    let e = core.set_backup_keep(few, 0).unwrap_err().to_string();
    assert!(e.contains("2 backups would be deleted"), "{e}");
    assert_eq!(core.backups().unwrap().keep, Keep::default());
    core.set_backup_keep(few, 2).unwrap();
    assert_eq!(names(&core).len(), 4, "only after the next one");
    // Somebody deleted one by hand, or the disk lost it: nobody knows what else.
    let two = core.backup_row(2).unwrap();
    let list = std::path::Path::new(&two.folder)
        .join("backups")
        .join(format!("{}.list", two.list));
    let bytes = std::fs::read(&list).unwrap();
    std::fs::remove_file(&list).unwrap();
    s.hours(&core, 24).await;
    assert_eq!(names(&core).len(), 5);
    assert!(core.backup_row(2).unwrap().damaged);
    std::fs::write(&list, bytes).unwrap();
    // A failed one deletes nothing either.
    s.fails();
    s.hours(&core, 24).await;
    assert_eq!(lists(&core).len(), 5);
    s.works();
    s.hours(&core, 24).await;
    let left: Vec<i64> = core
        .db(|c| select(c, "state = 'complete'", []))
        .unwrap()
        .iter()
        .map(|b| b.id)
        .collect();
    assert_eq!(
        left.len(),
        3,
        "the kept one, the newest, and the damaged one on its own rung: {left:?}"
    );
    assert!(left.contains(&1));
    // The mark is on the disk too, and can be taken back.
    core.db(|c| c.execute("UPDATE backups SET keep = 0", []))
        .unwrap();
    s.hours(&core, 24).await;
    assert!(core.backup_row(1).is_ok());
    core.keep_backup(1, false).unwrap();
    s.hours(&core, 24).await;
    assert!(core.backup_row(1).is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_schedule_what_a_person_made_stays() {
    let (s, core) = Setup::small().await;
    for _ in 0..12 {
        made(&core, s.id).await;
        s.later(3);
    }
    assert_eq!(names(&core).len(), 12);
    // Turning one on says what will go with it.
    let n = core.backups_to_go(Keep::default(), Some(s.id)).unwrap();
    assert!(n > 0);
    assert!(core.set_backup_plan(s.id, NIGHTLY, 0).is_err());
    assert!(core.backups().unwrap().plans.is_empty());
    core.set_backup_plan(s.id, NIGHTLY, n).unwrap();
    s.hours(&core, 24).await;
    assert!(names(&core).len() <= 13 - n + 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_week_off_is_one_backup_and_one_calm_notice() {
    let (s, core) = Setup::small().await;
    core.set_backup_plan(s.id, NIGHTLY, 0).unwrap();
    s.hours(&core, 48).await;
    assert_eq!(names(&core).len(), 2);
    s.later(7);
    core.evaluate_alerts();
    let told = open(&core);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].0, "Backups are catching up");
    s.hours(&core, 3).await;
    assert_eq!(names(&core).len(), 3, "one, not seven");
    assert!(open(&core).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn failing_ones_are_tried_once_more_and_told_once() {
    let (s, core) = Setup::small().await;
    core.set_backup_plan(s.id, NIGHTLY, 0).unwrap();
    s.hours(&core, 24).await;
    s.fails();
    s.before(|f, _, _| {
        f.problems.clear();
        Trick::Refuse("monks_test", "The site can't.")
    });
    s.hours(&core, 16).await;
    assert!(open(&core).is_empty(), "once isn't a problem yet");
    s.hours(&core, 1).await;
    let told = open(&core);
    assert_eq!(told.len(), 1);
    assert!(told[0].0.ends_with("isn't being backed up"), "{told:?}");
    let fails = |core: &Core| {
        core.db(|c| c.query_row("SELECT fails FROM backup_plans", [], |r| r.get::<_, i64>(0)))
            .unwrap()
    };
    assert_eq!(fails(&core), 2);
    s.hours(&core, 7).await;
    assert_eq!(fails(&core), 2, "not again before its next time");
    s.hours(&core, 24 * 3).await;
    assert_eq!(
        core.alerts(true).unwrap().len() + open(&core).len(),
        1,
        "one alert for all of it"
    );
    s.works();
    s.hours(&core, 24).await;
    assert!(open(&core).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_disk_that_is_away_is_one_alert_and_nothing_is_missed() {
    let (s, core) = Setup::small().await;
    let disk = tempfile::tempdir().unwrap();
    let (here, away) = (disk.path().join("backups"), disk.path().join("away"));
    std::fs::create_dir(&here).unwrap();
    core.set_backup_folder(&here).unwrap();
    core.set_backup_plan(s.id, NIGHTLY, 0).unwrap();
    s.hours(&core, 24).await;
    std::fs::rename(&here, &away).unwrap();
    s.hours(&core, 24 * 4).await;
    let told = open(&core);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].0, "The backup folder isn't there");
    assert!(
        !told[0].1.contains("tmp"),
        "no path of this computer leaves it"
    );
    assert_eq!(names(&core).len(), 1, "no row of failures");
    std::fs::rename(&away, &here).unwrap();
    s.hours(&core, 1).await;
    assert_eq!(names(&core).len(), 2);
    assert!(open(&core).is_empty());
}
