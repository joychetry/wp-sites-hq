// SPDX-License-Identifier: GPL-3.0-or-later
//! Schedules and what they delete, in a whole app with real folders.
use std::collections::BTreeSet;
use std::sync::Arc;

use jiff::{ToSpan, Zoned};

use super::fake::Trick;
use super::plan::{Every, Keep, Plan};
use super::run_tests::{PATIENCE, Setup, contents, idle, made, on_site};
use super::*;

const NIGHTLY: Plan = Plan {
    every: Every::Day,
    hour: 2,
    weekday: 1,
};

impl Setup {
    /// A site that is quick to back up.
    pub(super) async fn small() -> (Self, Arc<Core>) {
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
pub(super) fn lists(core: &Core) -> BTreeSet<String> {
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

pub(super) fn names(core: &Core) -> BTreeSet<String> {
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

// --- Before an update

use crate::fleet::{Action, Change, ItemState, Job};

const WOO: &str = "woocommerce/woocommerce.php";

fn update(site_id: i64) -> Vec<Change> {
    let plugin = WOO.into();
    vec![Change {
        site_id,
        action: Action::UpdatePlugin { plugin },
    }]
}

async fn over(core: &Core, job: i64) -> Job {
    let since = Instant::now();
    while since.elapsed() < PATIENCE {
        let j = core.job(job).unwrap();
        if j.finished_at.is_some() {
            return j;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("the job didn't finish");
}

impl Setup {
    async fn updates(&self, core: &Arc<Core>, first: Option<First>) -> (ItemState, String, bool) {
        let was = self.site.state().plugins.clone();
        let job = core.start_job_with("Test", update(self.id), first, None);
        let mut job = over(core, job.await.unwrap().id).await;
        // So that there is something to update the next time.
        self.site.state().plugins = was;
        core.refresh_inventory(self.id).await.unwrap();
        let i = job.items.remove(0);
        (i.state, i.message, i.no_backup)
    }

    fn sent(&self) -> usize {
        let calls = &self.site.state().calls;
        calls.iter().filter(|c| c.0 == "update-plugin").count()
    }
}

fn whys(core: &Core) -> Vec<String> {
    let mut rows = core.db(|c| select(c, "1", [])).unwrap();
    rows.sort_by_key(|b| b.id);
    rows.into_iter().map(|b| b.why).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_update_waits_for_a_backup_that_is_missing() {
    let (s, core) = Setup::small().await;
    core.refresh_inventory(s.id).await.unwrap();
    // Nobody ever backed it up: an update doesn't begin with hours of copying.
    let (state, m, _) = s.updates(&core, None).await;
    assert_eq!(state, ItemState::Done, "{m}");
    assert!(whys(&core).is_empty());
    made(&core, s.id).await;
    s.updates(&core, None).await;
    assert_eq!(whys(&core), ["you"], "one of today is enough");
    s.later(2);
    // The backup is whole before anything of the update reaches the site.
    let (site, before) = (s.site.url.clone(), s.sent());
    assert!(!site.is_empty());
    let c = Arc::downgrade(&core);
    s.before(move |_, _, _| {
        let job = c.upgrade().unwrap().jobs(1).unwrap().remove(0);
        assert_eq!(job.items[0].state, ItemState::Waiting);
        assert_eq!(job.items[0].message, "Backing up the site first.");
        Trick::None
    });
    assert_eq!(s.updates(&core, None).await.0, ItemState::Done);
    assert_eq!(s.sent(), before + 1);
    assert_eq!(whys(&core), ["you", "update"]);
    s.works();
    s.updates(&core, Some(First::Always)).await;
    assert_eq!(whys(&core).len(), 3);
    s.later(2);
    s.updates(&core, Some(First::Never)).await;
    assert_eq!(whys(&core).len(), 3);
    core.set_backup_first(First::Never).unwrap();
    s.updates(&core, None).await;
    assert_eq!(whys(&core).len(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_its_backup_an_update_does_not_run_unless_a_person_says_so() {
    let (s, core) = Setup::small().await;
    core.refresh_inventory(s.id).await.unwrap();
    made(&core, s.id).await;
    s.later(2);
    s.fails();
    let (state, m, no_backup) = s.updates(&core, None).await;
    assert_eq!((state, no_backup), (ItemState::Skipped, true));
    assert!(
        m.starts_with("Not run: the backup before it failed."),
        "{m}"
    );
    assert_eq!(s.sent(), 0);
    let told = open(&core);
    assert_eq!(told.len(), 1);
    assert!(told[0].0.ends_with("wasn't updated"), "{told:?}");
    // One that a person stops counts as none.
    let c = Arc::downgrade(&core);
    s.before(move |f, tool, _| {
        if tool == "backup-read-rows" && f.count(tool) == 1 {
            c.upgrade().unwrap().stop_backup(2);
        }
        Trick::None
    });
    let (state, m, _) = s.updates(&core, None).await;
    assert_eq!(state, ItemState::Skipped);
    assert!(m.ends_with("was stopped."), "{m}");
    assert_eq!(s.sent(), 0);
    s.fails();
    let (state, m, no_backup) = s.updates(&core, Some(First::Never)).await;
    assert_eq!((state, no_backup), (ItemState::Done, false), "{m}");
    assert_eq!(s.sent(), 1);
    s.works();
    made(&core, s.id).await;
    assert!(open(&core).is_empty());
}

/// An AI agent's plan can't start, skip or change a backup, and its confirmed plan does what the person set up.
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_plan_has_no_say_in_backups() {
    use serde_json::json;
    let (s, core) = Setup::small().await;
    core.refresh_inventory(s.id).await.unwrap();
    made(&core, s.id).await;
    s.later(2);
    let name = core.site(s.id).unwrap().name;
    let change = json!({ "site": name, "action": { "do": "update_plugin", "plugin": WOO, "backup": "never" }, "backup": "never" });
    let ask = json!({ "title": "Quick", "changes": [change], "backup": "never", "first": "never", "no_backup": true });
    let plan = crate::ipc::call(&core.home, "plan.create", ask)
        .await
        .unwrap();
    assert!(!plan.to_string().contains("backup"), "{plan}");
    let id = plan["id"].as_i64().unwrap();
    idle(&core).await;
    assert_eq!(whys(&core), ["you"], "proposing starts none");
    core.confirm_plan(id).await.unwrap();
    let job = over(&core, id).await;
    assert_eq!(job.items[0].state, ItemState::Done);
    assert_eq!(
        whys(&core),
        ["you", "update"],
        "it had its backup all the same"
    );
    // And with one that fails it doesn't run.
    s.later(2);
    s.fails();
    let change = json!({ "site": name, "action": { "do": "update_core" } });
    let ask = json!({ "changes": [change], "backup": "never" });
    let plan = crate::ipc::call(&core.home, "plan.create", ask)
        .await
        .unwrap();
    let id = plan["id"].as_i64().unwrap();
    core.confirm_plan(id).await.unwrap();
    let job = over(&core, id).await;
    assert!(job.items[0].no_backup && job.items[0].state == ItemState::Skipped);
    // Nor is there a change that makes, keeps or deletes one, or a schedule.
    for what in [
        "back_up",
        "backup",
        "backup_start",
        "delete_backup",
        "set_backup_plan",
    ] {
        let change = json!({ "site": name, "action": { "do": what } });
        let ask = json!({ "changes": [change] });
        assert!(
            crate::ipc::call(&core.home, "plan.create", ask)
                .await
                .is_err()
        );
    }
}

/// Two backups at a time overall, whoever wants them, and one that runs is waited for, not doubled.
#[tokio::test(flavor = "multi_thread")]
async fn never_more_than_two_at_once_and_none_twice() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let (s, core) = Setup::small().await;
    let mut all = vec![];
    let most = Arc::new(AtomicUsize::new(0));
    for _ in 0..4 {
        let site = crate::testsite::TestSite::start().await;
        let (c, most) = (Arc::downgrade(&core), most.clone());
        let mut f = super::fake::Site::default();
        f.files.retain(|p, _| !p.contains("uploads"));
        f.before = Some(Box::new(move |_, _, _| {
            let core = c.upgrade().unwrap();
            let busy = core.backups.busy.lock().unwrap();
            let at_work = busy.values().filter(|b| b.doing != "waiting");
            let ids: Vec<i64> = at_work.map(|b| b.id).collect();
            drop(busy);
            // One that is done gave its turn away a moment before it leaves that list.
            let runs = |id: &&i64| core.backup_row(**id).unwrap().state == "running";
            most.fetch_max(ids.iter().filter(runs).count(), Ordering::SeqCst);
            Trick::None
        }));
        site.state().backup = Some(f);
        let browser = |url: &str| {
            let url = url.to_string();
            tokio::spawn(async move { reqwest::get(url).await });
            Ok(())
        };
        let id = core.add_site_oauth(&site.url, browser).await.unwrap().id;
        core.refresh_inventory(id).await.unwrap();
        all.push((site, id));
    }
    for (_, id) in &all[..2] {
        core.back_up(*id).unwrap();
    }
    core.back_up(s.id).unwrap();
    let changes: Vec<Change> = all.iter().flat_map(|(_, id)| update(*id)).collect();
    let job = core
        .start_job_with("All", changes, Some(First::Always), None)
        .await
        .unwrap();
    let job = over(&core, job.id).await;
    assert!(
        job.items.iter().all(|i| i.state == ItemState::Done),
        "{:?}",
        job.items
    );
    assert_eq!(
        whys(&core).len(),
        5,
        "those that ran already weren't made again"
    );
    assert_eq!(most.load(Ordering::SeqCst), 2);
}
