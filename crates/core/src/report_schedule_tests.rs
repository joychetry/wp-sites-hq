// SPDX-License-Identifier: GPL-3.0-or-later
//! With a clock the tests set and a mail server on this computer. What counts is how many
//! emails that server took, not what the rows say.

use super::*;
use crate::Options;
use crate::business::Client;
use crate::channels::tests::{PASSWORD, Smtp, smtp};
use crate::security::Feeds;
use crate::testsite::TestSite;
use serde_json::json;

/// Longer than anything takes on a busy computer.
const PATIENCE: Duration = Duration::from_secs(60);

const DECEMBER: &str = "2026-12";
const ANNA: &str = "anna@bakery.example";

struct World {
    home: tempfile::TempDir,
    core: Arc<Core>,
    opts: Options,
    clock: Arc<Mutex<Zoned>>,
    mail: Arc<Mutex<Smtp>>,
    client: i64,
    channel: i64,
}

fn browser(url: &str) -> std::io::Result<()> {
    let url = url.to_string();
    tokio::spawn(async move { reqwest::get(url).await });
    Ok(())
}

async fn start(home: &Path, opts: &Options) -> Arc<Core> {
    // The core before it lets go of the folder a moment after it is dropped.
    for _ in 0..500 {
        if let Ok(core) = Core::start(home, opts.clone()).await {
            return core;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the core before this one never ended")
}

impl World {
    /// One client with an email account to send from, on 15 December 2026.
    async fn new() -> Self {
        Self::with(|_| {}).await
    }

    async fn with(change: impl FnOnce(&mut Options)) -> Self {
        let (clock, set) = crate::rules::Clock::fake("2026-12-15T12:00:00+01:00[Europe/Berlin]");
        let (mail, at) = smtp("smtp.example.com").await;
        let web = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let online = format!("http://{}", web.local_addr().unwrap());
        let app = axum::Router::new().fallback(|| async { "ok" });
        tokio::spawn(async move { axum::serve(web, app).await.unwrap() });
        let mut opts = Options {
            keychain: Ok(keyring_core::mock::Store::new().unwrap()),
            clock,
            feeds: Feeds {
                online: vec![online],
                mail: Some(at),
                ..Default::default()
            },
            ..Default::default()
        };
        change(&mut opts);
        let home = tempfile::tempdir().unwrap();
        let core = start(home.path(), &opts).await;
        let mut w = World {
            home,
            core,
            opts,
            clock: set,
            mail,
            client: 0,
            channel: 0,
        };
        w.client = w.add_client("Corner Bakery");
        w.channel = w.add_channel("joe@studio.example").await;
        w
    }

    fn add_client(&self, name: &str) -> i64 {
        let c = Client {
            id: 0,
            name: name.into(),
            email: ANNA.into(),
            notes: String::new(),
        };
        self.core.save_client(&c).unwrap().id
    }

    async fn add_channel(&self, from: &str) -> i64 {
        self.save_channel(None, from).await;
        self.core.channels_list().unwrap().last().unwrap().id
    }

    async fn save_channel(&self, id: Option<i64>, from: &str) {
        let e = channels::Edit {
            id,
            kind: "email".into(),
            name: String::new(),
            settings: channels::Settings {
                host: "smtp.example.com".into(),
                port: 587,
                user: "joe".into(),
                from: from.into(),
                to: vec!["joe@studio.example".into()],
                ..Default::default()
            },
            kinds: vec!["down".into()],
        };
        let secret = Some(PASSWORD.to_string());
        self.core.channel_save(e, secret, false).await.unwrap();
    }

    /// A site that was well and checked all of December.
    async fn add_site(&self) -> (TestSite, i64) {
        let t = TestSite::start().await;
        let s = self.core.add_site_oauth(&t.url, browser).await.unwrap();
        self.core.set_site_client(s.id, Some(self.client)).unwrap();
        self.well(s.id, DECEMBER);
        (t, s.id)
    }

    /// Checked on every day of a month, and scanned.
    fn well(&self, site: i64, month: &str) {
        let days = Month::parse(month).unwrap().days();
        self.db(|c| {
            let (start, end) = history::month_span(c, month)?;
            c.execute(
                "UPDATE sites SET added_at = min(added_at, ?2) WHERE id = ?1",
                [site, start - 90 * DAY],
            )?;
            for d in 0..i64::from(days) {
                let from = start + d * DAY;
                c.execute(
                    "INSERT INTO site_days (site_id, day, checks, up, ms, first_at, last_at) VALUES (?1, ?2, 288, 288, 100000, ?3, ?4)",
                    params![site, format!("{month}-{:02}", d + 1), from + 60, (from + DAY - 60).min(end - 60)],
                )?;
            }
            c.execute(
                "INSERT INTO security_scans (site_id, at, missed, wordpress) VALUES (?1, ?2, 0, 1)",
                [site, start + 5 * DAY],
            )
        });
    }

    fn db<T>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> T {
        self.core.db(f).unwrap()
    }

    fn at(&self, t: &str) {
        *self.clock.lock().unwrap() = format!("{t}[Europe/Berlin]").parse().unwrap();
    }

    fn pass(&self, minutes: i64) {
        let mut c = self.clock.lock().unwrap();
        *c = c
            .checked_add(jiff::SignedDuration::from_mins(minutes))
            .unwrap();
    }

    fn edit(&self, send: bool) -> Edit {
        Edit {
            client_id: self.client,
            on: true,
            day: 1,
            hour: 9,
            send,
            channel_id: Some(self.channel),
            mail: Mail {
                to: vec![ANNA.into()],
                copy: false,
                subject: SUBJECT.into(),
                message: MESSAGE.into(),
            },
        }
    }

    fn save(&self, e: &Edit) -> Schedule {
        self.core.schedule_save(e).unwrap()
    }

    /// As if a person had looked at a report and sent it: these people, this account, these sites.
    fn reviewed(&self) {
        self.db(|c| {
            let p = plan_of(c, self.client)?.unwrap();
            let r = Reviewed {
                who: who(c, p.channel, &p.mail)?.unwrap(),
                sites: sites_of(c, self.client)?,
            };
            review_done(c, self.client, Some(r))
        });
    }

    /// A schedule that sends by itself, since 15 December.
    fn sends_by_itself(&self) {
        self.save(&self.edit(false));
        self.reviewed();
        assert!(self.save(&self.edit(true)).send);
    }

    /// A report that is made and waits, without reading any site.
    fn ready(&self, month: &str, goes: i64) -> i64 {
        self.ready_with(month, goes, b"%PDF-1.7 a report")
    }

    fn ready_with(&self, month: &str, goes: i64, pdf: &[u8]) -> i64 {
        let dir = self.core.reports_dir().join(self.client.to_string());
        paths::ensure_private_dir(&dir).unwrap();
        let file = paths::save_new(&dir, "report.pdf", pdf).unwrap();
        self.db(|c| {
            c.execute(
                "INSERT INTO reports (client_id, client_name, month, pdf, html, ask, figures) VALUES (?1, 'x', ?2, ?3, '', '{}', '[]')",
                params![self.client, month, file.display().to_string()],
            )?;
            let report = c.last_insert_rowid();
            let sites = json!(sites_of(c, self.client)?).to_string();
            c.execute(
                "INSERT INTO report_runs (client_id, month, state, goes, report_id, sha, sites, wants_at) VALUES (?1, ?2, 'ready', ?3, ?4, ?5, ?6, 1)",
                params![self.client, month, goes, report, sha(pdf), sites],
            )?;
            let id = c.last_insert_rowid();
            let pages = json!({ "sha": sha(pdf), "pages": ["<svg/>"], "summary": ["All was well."] });
            std::fs::write(pages_file(&dir, id), pages.to_string()).unwrap();
            Ok(id)
        })
    }

    fn run(&self, id: i64) -> Run {
        self.core.run(id).unwrap()
    }

    /// The only run of a month.
    fn of(&self, month: &str) -> Option<Run> {
        let which = "r.client_id = ?1 AND r.month = ?2";
        let mut all = self.db(|c| runs(c, which, params![self.client, month]));
        all.pop().map(|r| r.run)
    }

    async fn press(&self, id: i64) -> Result<Run, SiteError> {
        self.press_with(id, |_| {}).await
    }

    async fn press_with(&self, id: i64, change: impl FnOnce(&mut Press)) -> Result<Run, SiteError> {
        let look = self.core.run_look(id)?;
        let mut p = Press {
            mail: look.mail,
            sha: look.sha,
            again: false,
        };
        change(&mut p);
        self.core.send_run(id, Some(p)).await
    }

    fn answers(&self, a: &[(&'static str, &'static str)]) {
        self.mail.lock().unwrap().answers = a.to_vec();
    }

    /// How many emails the server has taken.
    fn took(&self) -> usize {
        self.mail.lock().unwrap().mails.len()
    }

    /// The app ends without a word, and starts again.
    async fn killed(mut self) -> Self {
        drop(self.core);
        self.core = start(self.home.path(), &self.opts).await;
        self.core.reports_at_start();
        self
    }

    async fn round(&self) {
        self.core.report_round().await;
    }

    /// The titles of the open alerts about reports.
    fn alert(&self) -> Option<(String, String)> {
        let all = self.core.alerts(false).unwrap();
        let mut of = all.into_iter().filter(|a| a.kind == "report");
        let one = of.next().map(|a| (a.title, a.body));
        assert!(of.next().is_none(), "one alert for all of them");
        one
    }
}

fn plan_for(day: i8, hour: i8) -> Plan {
    Plan {
        day,
        hour,
        ..Plan::new("")
    }
}

#[test]
fn a_report_is_due_on_its_day_and_hour_by_the_persons_clock() {
    let due = |day, hour, month: &str, tz: &str| {
        let tz = TimeZone::get(tz).unwrap();
        let at = plan_for(day, hour).due(Month::parse(month).unwrap(), &tz);
        let z = jiff::Timestamp::from_second(at).unwrap().to_zoned(tz);
        z.strftime("%Y-%m-%d %H:%M %:z").to_string()
    };
    let berlin = "Europe/Berlin";
    assert_eq!(due(1, 9, "2026-12", berlin), "2027-01-01 09:00 +01:00");
    // The last day of the month is complete.
    assert_eq!(due(1, 0, "2026-12", berlin), "2027-01-01 06:00 +01:00");
    assert_eq!(due(2, 0, "2026-12", berlin), "2027-01-02 00:00 +01:00");
    assert_eq!(due(28, 23, "2027-01", berlin), "2027-02-28 23:00 +01:00");
    // The clock goes from 2:00 to 3:00 on 28 March 2027, and from 3:00 back to 2:00 on 31 October
    // (not a day that can be picked), so for the hour that comes twice somewhere it does.
    assert_eq!(due(28, 2, "2027-02", berlin), "2027-03-28 03:00 +02:00");
    assert_eq!(
        due(7, 1, "2027-10", "America/New_York"),
        "2027-11-07 01:00 -04:00",
        "the first of the two"
    );
    let newest = |day, hour, now: &str| {
        let now: Zoned = format!("{now}[Europe/Berlin]").parse().unwrap();
        plan_for(day, hour).newest(&now).to_string()
    };
    assert_eq!(newest(1, 9, "2027-01-01T08:59:59+01:00"), "2026-11");
    assert_eq!(newest(1, 9, "2027-01-01T09:00:00+01:00"), "2026-12");
    assert_eq!(newest(28, 9, "2027-02-28T09:00:00+01:00"), "2027-01");
    // The second try is on a morning, not in five minutes.
    let morning = |now: &str| {
        let now: Zoned = format!("{now}[Europe/Berlin]").parse().unwrap();
        let at = jiff::Timestamp::from_second(next_morning(&now)).unwrap();
        at.to_zoned(now.time_zone().clone())
            .strftime("%d %H:%M")
            .to_string()
    };
    assert_eq!(morning("2027-01-01T10:15:00+01:00"), "02 09:00");
    assert_eq!(morning("2027-01-01T00:15:00+01:00"), "01 09:00");
    assert_eq!(morning("2027-01-01T08:55:00+01:00"), "02 09:00");
}

#[test]
fn words_are_filled_in_once_and_unknown_ones_are_a_mistake() {
    let f = |t: &str| fill(t, "{month} & Sons", "December 2026", "Studio");
    assert_eq!(
        f("{client}: {month}, {business}").unwrap(),
        "{month} & Sons: December 2026, Studio"
    );
    assert_eq!(f("5 { 3").unwrap(), "5 { 3");
    for bad in ["{moth}", "{}", "{Client}", "{{client}}"] {
        assert!(f(bad).is_err(), "{bad}");
    }
}

#[tokio::test]
async fn a_schedule_makes_a_report_reviews_it_and_then_sends_by_itself_once_a_month() {
    let mut w = World::new().await;
    let settings = crate::business::AppSettings {
        report_name: "Studio North".into(),
        ..Default::default()
    };
    w.core.save_app_settings(&settings).unwrap();
    let (_site, site) = w.add_site().await;
    // Sending without a person isn't there yet, whatever the window asks for.
    let s = w.save(&w.edit(true));
    assert_eq!((s.on, s.send, s.reviewed), (true, false, false));
    let next = s.next.unwrap();
    assert_eq!(next.month, DECEMBER, "made on the 15th: not at once");
    assert_eq!(s.last_month.as_deref(), Some("2026-11"), "Make it now");
    assert!(s.missed.is_empty());
    w.round().await;
    w.at("2027-01-01T08:59:00+01:00");
    w.round().await;
    assert!(w.core.report_runs().unwrap().is_empty());

    w.at("2027-01-01T09:00:00+01:00");
    w.round().await;
    let r = w.of(DECEMBER).unwrap();
    assert_eq!((&*r.state, &r.holes[..], r.goes), ("ready", &[][..], false));
    assert_eq!(w.took(), 0);
    assert_eq!(
        w.alert().unwrap(),
        (
            "1 report is ready to review".into(),
            "Corner Bakery, December 2026.".into()
        )
    );
    let look = w.core.run_look(r.id).unwrap();
    assert!(look.pages[0].starts_with("<svg") && look.stops.is_none());
    assert_eq!(look.mail.subject, "Website report for December 2026");
    let past = w.core.reports().unwrap();
    assert_eq!((past.len(), past[0].here, past[0].sent_at), (1, true, None));
    let folder = w.home.path().join("reports");
    let pdf = Path::new(&past[0].pdf).canonicalize().unwrap();
    assert!(pdf.starts_with(folder.canonicalize().unwrap()));
    // Windows opens no file by its long name.
    assert!(!past[0].pdf.starts_with(r"\\?\"), "{}", past[0].pdf);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&folder).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }

    let sent = w.press(r.id).await.unwrap();
    assert_eq!((&*sent.state, &*sent.sent_to), ("sent", ANNA));
    assert_eq!(w.took(), 1);
    let mail = w.mail.lock().unwrap().mails[0].clone();
    assert!(mail.contains("Studio North") && !mail.contains("WP Sites HQ"));
    assert!(mail.contains("corner-bakery-december-2026.pdf"));
    let text = mail.replace("=\r\n", "");
    assert!(text.contains("Reply to this email if you have questions."));
    let pdf = std::fs::read(&past[0].pdf).unwrap();
    use base64::Engine as _;
    let packed: String = mail.split_whitespace().collect();
    let whole = base64::engine::general_purpose::STANDARD.encode(&pdf);
    assert!(packed.contains(&whole), "the very file that was shown");
    assert_eq!(w.core.reports().unwrap()[0].sent_to, ANNA);
    assert!(w.alert().is_none());

    // Now it may be chosen. January goes out by itself, and once.
    let s = w.save(&w.edit(true));
    assert!(s.send && s.reviewed);
    w.well(site, "2027-01");
    w.at("2027-02-01T09:05:00+01:00");
    w.round().await;
    let r = w.of("2027-01").unwrap();
    assert_eq!((&*r.state, &*r.message), ("sent", ""), "{r:?}");
    assert_eq!(w.took(), 2);
    assert!(w.alert().is_none());

    // Never twice, whatever is changed.
    let rename = |name: &str| Client {
        id: w.client,
        name: name.into(),
        email: ANNA.into(),
        notes: String::new(),
    };
    w.core.save_client(&rename("The Corner Bakery")).unwrap();
    w.round().await;
    w.save(&Edit {
        on: false,
        ..w.edit(true)
    });
    w.round().await;
    w.save(&w.edit(true));
    w.round().await;
    w.pass(60);
    for (day, hour) in [(1, 11), (2, 0), (1, 9)] {
        w.save(&Edit {
            day,
            hour,
            ..w.edit(true)
        });
        w.pass(24 * 60);
        w.round().await;
    }
    // The clock set back, over the day, the month and the year, and right again.
    for t in [
        "2027-01-31T23:00:00+01:00",
        "2027-02-01T08:00:00+01:00",
        "2027-02-01T09:00:00+01:00",
        "2026-12-31T09:00:00+01:00",
        "2027-01-01T09:00:00+01:00",
        "2027-02-20T09:00:00+01:00",
    ] {
        w.at(t);
        w.round().await;
        w = w.killed().await;
        w.round().await;
    }
    assert_eq!(w.took(), 2);
    // Made again it waits, and a person has to say that they know.
    let id = w.of("2027-01").unwrap().id;
    w.core.run_make_again(id).unwrap();
    w.round().await;
    let r = w.run(id);
    assert_eq!(
        (&*r.state, r.goes, r.sent_at.is_some()),
        ("ready", false, true)
    );
    w.round().await;
    assert_eq!(w.took(), 2);
    assert!(w.press(id).await.is_err());
    assert_eq!(w.took(), 2);
    // Not wanted after all: it is what it was, sent.
    assert_eq!(w.core.run_dismiss(id, false).unwrap().state, "sent");
    w.core.run_make_again(id).unwrap();
    w.round().await;
    let r = w.press_with(id, |p| p.again = true).await.unwrap();
    assert_eq!((&*r.state, w.took()), ("sent", 3));

    // Deleted and made again it is another client; the old one's reports stay in the list.
    w.core.delete_client(w.client).unwrap();
    assert_eq!(
        w.db(|c| c.query_row(
            "SELECT (SELECT count(*) FROM report_runs) + (SELECT count(*) FROM report_schedules)",
            [],
            |r| r.get::<_, i64>(0)
        )),
        0
    );
    let past = w.core.reports().unwrap();
    assert!(past.len() >= 3 && past.iter().all(|p| p.here));
}

#[tokio::test]
async fn what_ends_while_sending_is_never_sent_again_by_itself() {
    // Before `sending` is saved: nothing was handed over, so it goes, once.
    let mut w = World::new().await;
    w.sends_by_itself();
    w.at("2027-01-05T10:00:00+01:00");
    let id = w.ready(DECEMBER, 1);
    w = w.killed().await;
    w.round().await;
    w.round().await;
    assert_eq!((w.took(), &*w.run(id).state), (1, "sent"));

    // After it, before the server has anything; with the mail half told; after the server's yes.
    for (answer, took) in [
        (("hello", "wait"), 0),
        (("DATA", "wait"), 0),
        (("end", "wait"), 1),
        (("QUIT", "wait"), 1),
    ] {
        let mut w = World::new().await;
        w.sends_by_itself();
        w.at("2027-01-05T10:00:00+01:00");
        let id = w.ready(DECEMBER, 1);
        w.answers(&[answer]);
        let core = w.core.clone();
        let going = tokio::spawn(async move { core.report_round().await });
        let word = if answer.0 == "end" { "DATA" } else { answer.0 };
        for _ in 0..500 {
            let heard = {
                let m = w.mail.lock().unwrap();
                m.heard.iter().any(|l| l.starts_with(word)) && m.mails.len() == took
            };
            if w.run(id).state == "sending" && (heard || answer.0 == "hello") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(w.run(id).state, "sending", "{answer:?}");
        going.abort();
        let _ = going.await;
        w.answers(&[]);
        w = w.killed().await;
        let r = w.run(id);
        assert_eq!((&*r.state, r.goes, &*r.message), ("unsure", false, STOPPED));
        for _ in 0..4 {
            w.pass(26 * 60);
            w.round().await;
            w = w.killed().await;
        }
        assert_eq!(w.took(), took, "{answer:?}");
        assert_eq!(
            w.alert().unwrap().1,
            "Corner Bakery, December 2026: not sure it was sent."
        );
        // Made again it is still not known, and pressing Send alone isn't enough.
        let no = w.press(id).await.unwrap_err().to_string();
        assert!(no.starts_with("It was sent before"), "{no}");
        let r = w.press_with(id, |p| p.again = true).await.unwrap();
        assert_eq!((&*r.state, w.took()), ("sent", took + 1));
    }
}

#[tokio::test]
async fn two_at_once_send_one() {
    let w = World::new().await;
    w.sends_by_itself();
    w.at("2027-01-05T10:00:00+01:00");
    let id = w.ready(DECEMBER, 1);
    let look = w.core.run_look(id).unwrap();
    let press = || Press {
        mail: look.mail.clone(),
        sha: look.sha.clone(),
        again: true,
    };
    // Slow enough that they overlap.
    let (a, b, c, d) = tokio::join!(
        w.core.send_run(id, Some(press())),
        w.core.send_run(id, Some(press())),
        w.core.report_round(),
        w.core.send_run(id, None),
    );
    let _ = (a, b, c, d);
    assert_eq!(w.took(), 1);

    // Another program with the same folder took it first.
    let id = w.ready("2026-11", 2);
    let other = Connection::open(paths::database(w.home.path())).unwrap();
    other
        .execute(
            "UPDATE report_runs SET state = 'sending' WHERE id = ?1",
            [id],
        )
        .unwrap();
    w.round().await;
    assert!(w.core.send_run(id, Some(press())).await.is_err());
    assert_eq!(w.took(), 1);
}

#[tokio::test]
async fn a_clear_no_is_tried_again_after_an_hour_and_in_the_morning_and_then_waits() {
    let w = World::new().await;
    w.sends_by_itself();
    w.at("2027-01-05T10:00:00+01:00");
    let id = w.ready(DECEMBER, 1);
    let auths = || {
        let m = w.mail.lock().unwrap();
        m.heard.iter().filter(|l| l.starts_with("DATA")).count()
    };
    w.answers(&[("end", "452 mailbox full\r\n")]);
    w.round().await;
    let r = w.run(id);
    assert_eq!((&*r.state, r.goes, auths()), ("failed", true, 1));
    assert!(w.alert().is_none(), "it is tried again first");
    w.pass(59);
    w.round().await;
    assert_eq!(auths(), 1);
    w.pass(1);
    w.round().await;
    assert_eq!(auths(), 2);
    let next = jiff::Timestamp::from_second(w.run(id).next_at.unwrap()).unwrap();
    let next = next.to_zoned(TimeZone::get("Europe/Berlin").unwrap());
    assert_eq!(next.strftime("%d %H:%M").to_string(), "06 09:00");
    w.at("2027-01-06T08:55:00+01:00");
    w.round().await;
    assert_eq!(auths(), 2);
    w.at("2027-01-06T09:01:00+01:00");
    w.round().await;
    assert_eq!(auths(), 3);
    let r = w.run(id);
    assert_eq!((&*r.state, r.goes, r.next_at), ("failed", false, None));
    assert_eq!(w.alert().unwrap().0, "1 report needs you");
    w.at("2027-01-20T09:01:00+01:00");
    w.round().await;
    assert_eq!(auths(), 3);

    // A person's own press is tried again the same way, and it counts as a review.
    w.db(|c| c.execute("UPDATE report_schedules SET reviewed = ''", []));
    assert_eq!(w.press(id).await.unwrap().state, "failed");
    assert_eq!(auths(), 4);
    w.answers(&[]);
    w.mail.lock().unwrap().mails.clear();
    w.pass(61);
    w.round().await;
    assert_eq!((&*w.run(id).state, w.took()), ("sent", 1));
    assert!(w.core.schedules().unwrap()[0].reviewed);
}

#[tokio::test]
async fn a_no_for_good_and_no_answer_after_the_mail_wait_at_once() {
    for (answer, state, tries) in [
        (("AUTH", "535 no\r\n"), "failed", 1),
        (("RCPT", "550 nobody\r\n"), "failed", 1),
        (("end", ""), "unsure", 1),
    ] {
        let w = World::new().await;
        w.sends_by_itself();
        w.at("2027-01-05T10:00:00+01:00");
        let id = w.ready(DECEMBER, 1);
        w.answers(&[answer]);
        for _ in 0..4 {
            w.round().await;
            w.pass(26 * 60);
        }
        let r = w.run(id);
        assert_eq!((&*r.state, r.goes, r.next_at), (state, false, None));
        assert_eq!(r.maybe_at.is_some(), state == "unsure");
        let heard = w.mail.lock().unwrap().heard.clone();
        let auth = heard.iter().filter(|l| l.starts_with("AUTH")).count();
        assert_eq!(auth, tries, "{answer:?}");
        assert!(w.alert().is_some());
    }
}

#[tokio::test]
async fn some_who_didnt_get_it_are_named_and_nobody_gets_it_again() {
    let w = World::new().await;
    let mut e = w.edit(false);
    e.mail.to.push("ben@bakery.example".into());
    e.mail.copy = true;
    w.save(&e);
    w.at("2027-01-05T10:00:00+01:00");
    let id = w.ready(DECEMBER, 0);
    w.answers(&[("RCPT TO:<ben", "550 nobody\r\n")]);
    let r = w.press(id).await.unwrap();
    assert_eq!((&*r.state, &*r.sent_to), ("sent", ANNA));
    assert!(r.message.contains("ben@bakery.example"), "{}", r.message);
    w.pass(26 * 60);
    w.round().await;
    assert_eq!(w.took(), 1);
    // The copy goes along unseen.
    let m = w.mail.lock().unwrap();
    assert!(m.heard.contains(&"RCPT TO:<joe@studio.example>".into()));
    let head = m.mails[0].split("\r\n\r\n").next().unwrap();
    let to: Vec<&str> = head.lines().filter(|l| l.contains("bakery")).collect();
    assert!(to[0].starts_with("To: ") && !to[0].contains("joe"));
    assert!(!head.contains("cc:") && !head.contains("Bcc"));
}

#[tokio::test]
async fn offline_waits_and_isnt_a_failed_try() {
    let gone = {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        l.local_addr().unwrap()
    };
    let mut w = World::with(|o| {
        o.feeds.online = vec![format!("http://{gone}")];
        o.feeds.mail.as_mut().unwrap().0 = gone;
    })
    .await;
    w.sends_by_itself();
    w.at("2027-01-05T10:00:00+01:00");
    let id = w.ready(DECEMBER, 1);
    for _ in 0..5 {
        w.round().await;
        w.pass(15);
    }
    let r = w.run(id);
    assert_eq!((&*r.state, r.goes, &*r.message), ("ready", true, OFFLINE));
    let tries: i64 = w.db(|c| c.query_row("SELECT tries FROM report_runs", [], |r| r.get(0)));
    assert_eq!(tries, 0);
    assert!(w.alert().is_none());
    // Online again, and still last month: it goes.
    let (mail, at) = smtp("smtp.example.com").await;
    w.opts.feeds.mail = Some(at);
    w.mail = mail;
    w = w.killed().await;
    w.round().await;
    assert_eq!((w.took(), &*w.run(id).state), (1, "sent"));

    // Offline until the next month began: it is old news, and a person decides.
    w.at("2027-02-01T07:00:00+01:00");
    let old = w.ready("2026-11", 1);
    w.round().await;
    assert_eq!((w.took(), w.run(old).goes), (1, false));
}

#[tokio::test]
async fn only_what_was_reviewed_goes_by_itself() {
    // Asked for in the database, without any review: the core still doesn't send it.
    let w = World::new().await;
    w.save(&w.edit(false));
    w.db(|c| c.execute("UPDATE report_schedules SET send = 1", []));
    w.at("2027-01-05T10:00:00+01:00");
    let id = w.ready(DECEMBER, 1);
    w.round().await;
    let r = w.run(id);
    assert_eq!(
        (&*r.state, r.goes, &*r.message),
        ("ready", false, LOOK_FIRST)
    );
    assert_eq!(w.took(), 0);

    // Each of these takes the review back, at saving and at sending.
    let other = w.add_channel("other@studio.example").await;
    type Change = fn(&mut Edit, i64);
    let changes: [(&str, Change); 3] = [
        ("recipient", |e, _| {
            e.mail.to = vec!["new@bakery.example".into()]
        }),
        ("copy", |e, _| e.mail.copy = true),
        ("channel", |e, other| e.channel_id = Some(other)),
    ];
    for (what, change) in changes {
        w.sends_by_itself();
        w.db(|c| c.execute("DELETE FROM report_runs", []));
        let id = w.ready(DECEMBER, 1);
        let mut e = w.edit(true);
        change(&mut e, other);
        let s = w.save(&e);
        assert_eq!((s.send, s.reviewed), (false, false), "{what}");
        w.round().await;
        assert!(!w.run(id).goes, "{what}");
        // And back again is not reviewed either.
        let s = w.save(&w.edit(true));
        assert!(!s.send && !s.reviewed, "{what}");
        assert_eq!(w.took(), 0, "{what}");
    }
    // Another subject or hour is the same people.
    w.sends_by_itself();
    let mut e = w.edit(true);
    (e.mail.subject, e.hour) = ("Hello".into(), 12);
    assert!(w.save(&e).send);

    // The channel's own mail account is another one now.
    w.sends_by_itself();
    w.db(|c| c.execute("DELETE FROM report_runs", []));
    let id = w.ready(DECEMBER, 1);
    w.save_channel(Some(w.channel), "jane@studio.example").await;
    assert!(!w.core.schedules().unwrap()[0].send);
    w.round().await;
    assert_eq!((w.took(), w.run(id).goes), (0, false));

    // Sent to somebody else for once: that isn't a review of these.
    w.press_with(id, |p| p.mail.to = vec!["me@studio.example".into()])
        .await
        .unwrap();
    assert_eq!(
        (w.took(), w.core.schedules().unwrap()[0].reviewed),
        (1, false)
    );
    // Nor does it take back the review there is.
    w.reviewed();
    let id = w.ready("2026-10", 0);
    w.press_with(id, |p| p.mail.to = vec!["me@studio.example".into()])
        .await
        .unwrap();
    assert!(w.core.schedules().unwrap()[0].reviewed);
    w.mail.lock().unwrap().mails.pop();
    w.db(|c| c.execute("UPDATE report_schedules SET reviewed = ''", []));
    // Marked as sent without a look at it is none; after somebody pressed Send it is one.
    let id = w.ready("2026-11", 0);
    w.core.run_mark_sent(id).unwrap();
    assert!(!w.core.schedules().unwrap()[0].reviewed, "nobody looked");
    let id = w.ready("2026-08", 0);
    let mail = serde_json::to_string(&w.core.run_look(id).unwrap().mail).unwrap();
    w.db(|c| {
        c.execute(
            "UPDATE report_runs SET state = 'unsure', mail = ?2, maybe_at = 5 WHERE id = ?1",
            rusqlite::params![id, mail],
        )
    });
    w.core.run_mark_sent(id).unwrap();
    assert!(w.core.schedules().unwrap()[0].reviewed);
    assert_eq!((w.took(), &*w.run(id).state), (1, "sent"));
}

#[tokio::test]
async fn an_email_channel_that_is_off_or_gone_holds_it() {
    let w = World::new().await;
    w.sends_by_itself();
    w.at("2027-01-05T10:00:00+01:00");
    let id = w.ready(DECEMBER, 1);
    w.core.channel_set_on(w.channel, false).unwrap();
    w.round().await;
    let r = w.run(id);
    assert_eq!(
        (&*r.state, r.goes, &*r.message),
        ("ready", false, EMAIL_OFF)
    );
    assert_eq!(
        w.core.run_look(id).unwrap().stops.as_deref(),
        Some(EMAIL_OFF)
    );
    assert!(w.press(id).await.is_err());
    w.core.channel_set_on(w.channel, true).unwrap();
    w.round().await;
    assert_eq!(w.took(), 0, "it waits for a person now");
    w.core.channel_delete(w.channel).unwrap();
    w.db(|c| c.execute("UPDATE report_runs SET goes = 1", []));
    w.round().await;
    assert!(w.press(id).await.is_err());
    let s = w.core.schedules().unwrap().remove(0);
    assert_eq!((w.took(), s.channel_id, s.send), (0, None, false));
    assert_eq!(w.run(id).message, NO_EMAIL);
}

#[tokio::test]
async fn a_file_that_changed_is_gone_or_too_large_isnt_sent() {
    let w = World::new().await;
    w.sends_by_itself();
    w.at("2027-01-05T10:00:00+01:00");
    let pdf = |id: i64| w.db(|c| run_of(c, id)).unwrap().pdf.unwrap();
    for how in ["changed", "gone"] {
        w.db(|c| c.execute("DELETE FROM report_runs", []));
        let id = w.ready(DECEMBER, 1);
        let look = w.core.run_look(id).unwrap();
        match how {
            "changed" => std::fs::write(pdf(id), b"%PDF-1.7 another").unwrap(),
            _ => std::fs::remove_file(pdf(id)).unwrap(),
        }
        w.round().await;
        let r = w.run(id);
        assert_eq!((&*r.state, r.goes, &*r.message), ("ready", false, CHANGED));
        let press = Press {
            mail: look.mail,
            sha: look.sha,
            again: true,
        };
        assert!(w.core.send_run(id, Some(press)).await.is_err(), "{how}");
    }
    w.db(|c| c.execute("DELETE FROM report_runs", []));
    let id = w.ready_with(DECEMBER, 1, &vec![b'x'; MAX_FILE as usize + 1]);
    w.round().await;
    assert!(
        w.run(id)
            .message
            .starts_with("The file is 11 MB, too large")
    );
    assert!(w.press(id).await.is_err());
    let copy = w.core.run_save(id, w.home.path()).unwrap();
    assert_eq!(std::fs::metadata(copy).unwrap().len(), MAX_FILE + 1);
    // One byte less goes.
    w.db(|c| c.execute("DELETE FROM report_runs", []));
    assert!(too_large(MAX_FILE).is_none());

    // Made again since it was looked at: what is pressed is about the old one.
    let id = w.ready(DECEMBER, 0);
    let r = w.press_with(id, |p| p.sha = sha(b"the old one")).await;
    assert!(r.unwrap_err().to_string().contains("made again"));
    assert_eq!(w.took(), 0);
}

#[tokio::test]
async fn names_and_words_from_outside_stay_in_their_place() {
    let w = World::new().await;
    let mut e = w.edit(false);
    for bad in [
        "a@b.example\r\nBcc: x@y.example",
        "nobody",
        "a@b.example, c@d.example",
    ] {
        e.mail.to = vec![bad.into()];
        assert!(w.core.schedule_save(&e).is_err(), "{bad}");
    }
    e.mail.to = (0..6).map(|i| format!("a{i}@b.example")).collect();
    assert!(w.core.schedule_save(&e).is_err(), "5 at most");
    e.mail.to = vec![ANNA.into(), ANNA.to_uppercase(), String::new()];
    assert_eq!(w.save(&e).mail.to, [ANNA]);
    e.mail.message = "Hello {name}".into();
    assert!(w.core.schedule_save(&e).is_err());
    e.mail.message = "Hello {client}\r\n.\r\nMAIL FROM:<x@y.example>\u{7}".into();
    e.mail.subject = "{client}\r\nBcc: x@y.example".into();
    let kept = w.save(&e).mail;
    assert_eq!(kept.subject, "{client} Bcc: x@y.example");
    assert!(!kept.message.contains(['\r', '\u{7}']));
    assert!(
        w.core
            .schedule_save(&Edit {
                day: 29,
                ..w.edit(false)
            })
            .is_err()
    );
    assert_eq!(
        w.save(&Edit {
            hour: 3,
            ..w.edit(false)
        })
        .hour,
        FIRST_HOUR
    );
    w.save(&e);

    let odd = format!("Bakery\r\nX-Bad: 1 {}", "é".repeat(90));
    w.db(|c| c.execute("UPDATE clients SET name = ?1", [&odd]));
    let id = w.ready(DECEMBER, 0);
    w.press_with(id, |p| {
        p.mail.subject = "Hi\r\nBcc: x@y.example\u{0}".into()
    })
    .await
    .unwrap();
    let m = w.mail.lock().unwrap();
    assert_eq!(
        (
            m.mails.len(),
            m.heard.iter().filter(|l| l.starts_with("RCPT")).count()
        ),
        (1, 1)
    );
    let mail = &m.mails[0];
    assert!(
        mail.contains("Subject: Hi Bcc: x@y.example\r\n"),
        "{}",
        &mail[..500]
    );
    assert!(!mail.contains("\r\nX-Bad") && !mail.contains("\r\nBcc"));
    assert!(mail.contains(".pdf"), "a long name keeps its end");
    assert!(mail.contains("december-2026.pdf"), "and says the month");
}

#[tokio::test]
async fn every_hole_keeps_it_back_and_says_which() {
    let w = World::new().await;
    let (t, site) = w.add_site().await;
    w.sends_by_itself();
    w.at("2027-01-05T10:00:00+01:00");
    let (start, end) = w.db(|c| history::month_span(c, DECEMBER));
    let sql = |s: &str| w.db(|c| c.execute_batch(s));
    let holes: [(&str, String, String); 11] = [
        ("needs you to sign in again", "UPDATE sites SET sign_in_again = 1".into(), "UPDATE sites SET sign_in_again = 0".into()),
        ("is down", "UPDATE sites SET health = 'down'".into(), "UPDATE sites SET health = 'ok'".into()),
        ("needs a look: Odd", "UPDATE sites SET health = 'warning', health_detail = 'Odd'".into(), "UPDATE sites SET health = 'ok'".into()),
        ("wasn't checked in December", "CREATE TABLE kept AS SELECT * FROM site_days; DELETE FROM site_days".into(), "INSERT INTO site_days SELECT * FROM kept".into()),
        ("wasn't checked for 2 days", "DELETE FROM site_days WHERE day <= '2026-12-02'".into(), "INSERT OR IGNORE INTO site_days SELECT * FROM kept".into()),
        ("wasn't checked for 1 day", "DELETE FROM site_days WHERE day = '2026-12-31'".into(), "INSERT OR IGNORE INTO site_days SELECT * FROM kept".into()),
        ("wasn't checked for 3 days", "DELETE FROM site_days WHERE day BETWEEN '2026-12-10' AND '2026-12-12'".into(), "INSERT OR IGNORE INTO site_days SELECT * FROM kept".into()),
        ("had no security scan", format!("UPDATE security_scans SET at = {end}"), format!("UPDATE security_scans SET at = {start}")),
        ("was added after December", format!("UPDATE sites SET added_at = {end}"), format!("UPDATE sites SET added_at = {start} - 1")),
        ("isn't finished", "INSERT INTO restores (backup_at, site_id, what, work, state, started_at) SELECT 1, id, 'files', 'w', 'stopped', 1 FROM sites".into(), "DELETE FROM restores".into()),
        ("changed since you last reviewed", "INSERT INTO sites (id, url, name, mode, api_url, added_at, client_id) SELECT 900, 'http://127.0.0.1:1', 'New', mode, 'http://127.0.0.1:1/wp-json/', added_at, client_id FROM sites".into(), "DELETE FROM sites WHERE id = 900".into()),
    ];
    for (says, breaks, mends) in holes {
        w.db(|c| c.execute("DELETE FROM report_runs", []));
        sql(&breaks);
        w.round().await;
        let r = w.of(DECEMBER).unwrap();
        assert_eq!((&*r.state, r.goes), ("ready", false), "{says}");
        assert!(
            r.holes.iter().any(|h| h.contains(says)),
            "{says}: {:?}",
            r.holes
        );
        sql(&mends);
    }
    // The site doesn't answer when it is read.
    w.db(|c| c.execute("DELETE FROM report_runs", []));
    t.state().fail_tool = Some("get-posts".into());
    w.round().await;
    let r = w.of(DECEMBER).unwrap();
    assert!(!r.goes && r.holes[0].contains("couldn't be read"), "{r:?}");
    t.state().fail_tool = None;
    assert_eq!(w.took(), 0);

    // Added in the month, and checked from that day: whole.
    w.db(|c| c.execute("DELETE FROM report_runs", []));
    w.db(|c| {
        c.execute("DELETE FROM site_days WHERE day < '2026-12-10'", [])?;
        c.execute(
            "UPDATE sites SET added_at = ?2 WHERE id = ?1",
            [site, start + 9 * DAY],
        )
    });
    w.round().await;
    let r = w.of(DECEMBER).unwrap();
    assert_eq!(
        (&*r.state, r.holes.len(), w.took()),
        ("sent", 0, 1),
        "{r:?}"
    );
}

#[tokio::test]
async fn a_basic_mode_site_has_no_hole_for_what_it_never_has() {
    let w = World::new().await;
    let t = TestSite::start().await;
    let s = w
        .core
        .add_site_basic(&t.url, "admin", "abcd efgh ijkl mnop qrst uvwx")
        .await
        .unwrap();
    w.core.set_site_client(s.id, Some(w.client)).unwrap();
    w.well(s.id, DECEMBER);
    w.sends_by_itself();
    w.at("2027-01-01T10:00:00+01:00");
    w.round().await;
    let r = w.of(DECEMBER).unwrap();
    assert_eq!((&*r.state, &r.holes[..], w.took()), ("sent", &[][..], 1));
}

#[tokio::test]
async fn months_the_app_was_off_are_named_and_only_the_newest_is_made() {
    let w = World::new().await;
    let (_t, _) = w.add_site().await;
    w.save(&w.edit(false));
    w.at("2027-04-10T10:00:00+02:00");
    w.round().await;
    let all = w.core.report_runs().unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].month, "2027-03");
    let s = w.core.schedules().unwrap().remove(0);
    assert_eq!(s.missed, ["2027-02", "2027-01", DECEMBER]);
    assert_eq!(s.next.unwrap().month, "2027-04");
    w.core.run_make(w.client, DECEMBER).unwrap();
    w.round().await;
    let r = w.of(DECEMBER).unwrap();
    assert_eq!((&*r.state, r.goes), ("ready", false));
    assert_eq!(w.core.schedules().unwrap()[0].missed.len(), 2);
    assert_eq!(w.alert().unwrap().0, "2 reports are ready to review");
    assert!(
        w.core.run_make(w.client, "2027-04").is_err(),
        "not over yet"
    );
    assert!(w.core.run_make(w.client, "x").is_err());

    // Another day counts from now: nothing is due at once.
    w.db(|c| c.execute("DELETE FROM report_runs", []));
    w.save(&Edit {
        day: 5,
        ..w.edit(false)
    });
    w.round().await;
    assert!(w.core.report_runs().unwrap().is_empty());
    // A client without sites is left out.
    w.at("2027-05-05T10:00:00+02:00");
    w.db(|c| c.execute("UPDATE sites SET client_id = NULL", []));
    w.round().await;
    assert!(w.core.report_runs().unwrap().is_empty());
    assert_eq!(w.core.schedules().unwrap()[0].sites, 0);
    assert!(w.core.run_make(w.client, "2027-04").is_err());
}

#[tokio::test]
async fn a_core_without_a_window_makes_and_sends_nothing() {
    let mut w = World::new().await;
    let (_t, _) = w.add_site().await;
    w.sends_by_itself();
    w.at("2027-01-05T10:00:00+01:00");
    let id = w.ready("2026-11", 2);
    w.opts.headless = true;
    w = w.killed().await;
    w.round().await;
    assert_eq!((w.took(), w.of(DECEMBER)), (0, None));
    assert_eq!(w.run(id).state, "ready");
}

#[tokio::test]
async fn what_became_of_an_email_is_written_down_as_soon_as_it_can_be() {
    let w = World::new().await;
    w.save(&w.edit(false));
    w.at("2027-01-05T10:00:00+01:00");
    let id = w.ready(DECEMBER, 0);
    // The disk is full between the mail and the note about it.
    w.db(|c| {
        c.execute_batch(
            "CREATE TRIGGER full BEFORE UPDATE OF state ON report_runs WHEN NEW.state = 'sent'
             BEGIN SELECT RAISE(ABORT, 'database or disk is full'); END",
        )
    });
    w.press(id).await.unwrap_err();
    assert_eq!((w.took(), &*w.run(id).state), (1, "sending"));
    w.pass(1);
    w.round().await;
    assert_eq!(w.run(id).state, "sending", "still full");
    let no = w.press(id).await.unwrap_err().to_string();
    assert_eq!(no, "It is on its way already.");
    w.db(|c| c.execute_batch("DROP TRIGGER full"));
    w.pass(1);
    w.round().await;
    let r = w.run(id);
    let sent_at = "2027-01-05T10:00:00+01:00".parse::<jiff::Timestamp>();
    assert_eq!(
        (&*r.state, r.sent_at),
        ("sent", Some(sent_at.unwrap().as_second())),
        "when it went out"
    );
    let told = w.core.activity_log(None).unwrap();
    assert!(
        told[0].what.starts_with("Sent the December 2026"),
        "{told:?}"
    );
    w.round().await;
    assert_eq!(w.took(), 1, "one email");
    assert_eq!(w.core.activity_log(None).unwrap().len(), told.len());
}

#[tokio::test]
async fn it_gives_way_to_a_restore_and_two_clients_are_read_at_once() {
    let w = World::new().await;
    let (_t, _) = w.add_site().await;
    w.save(&w.edit(false));
    w.at("2027-01-05T10:00:00+01:00");
    w.db(|c| c.execute("INSERT INTO restores (backup_at, site_id, what, work, state, started_at) SELECT 1, id, 'files', 'w', 'running', 1 FROM sites", []));
    w.round().await;
    let r = w.of(DECEMBER).unwrap();
    assert_eq!(r.state, "making", "it waits and doesn't fail");
    assert!(r.message.starts_with("Waits until the restore of"), "{r:?}");
    w.db(|c| c.execute("DELETE FROM restores", []));

    let turns = w
        .core
        .reports
        .turns
        .acquire_many(AT_ONCE as u32)
        .await
        .unwrap();
    assert!(w.core.reports.turns.try_acquire().is_err(), "2 at most");
    let core = w.core.clone();
    let round = tokio::spawn(async move { core.report_round().await });
    let begun = || w.core.reports.busy.lock().unwrap().contains(&r.id);
    tokio::time::timeout(PATIENCE, async {
        while !begun() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the first look has it");
    assert_eq!(w.run(r.id).state, "making", "two others are being read");
    // A second look meanwhile doesn't make it twice, and so waits for nothing.
    tokio::time::timeout(PATIENCE, w.round())
        .await
        .expect("a second look leaves it to the first");
    drop(turns);
    round.await.unwrap();
    assert_eq!(w.run(r.id).state, "ready");
    assert_eq!(w.core.reports().unwrap().len(), 1);
}

#[tokio::test]
async fn last_months_suggestions_dont_go_out_unseen() {
    let w = World::new().await;
    let (_t, site) = w.add_site().await;
    let ask = |month: &str| ReportAsk {
        client_id: Some(w.client),
        month: month.into(),
        ..Default::default()
    };
    let choices = Choices {
        next: vec![monks_report::facts::Suggestion {
            title: "Renew the oven page".into(),
            why: String::new(),
        }],
        ..Default::default()
    };
    let keep = |month: &str| {
        w.core
            .report_keep(&ask(month), &choices, &Branding::default())
            .unwrap()
    };
    keep("2026-11");
    // Looking at December without changing a word doesn't make them December's.
    keep(DECEMBER);
    w.sends_by_itself();
    w.at("2027-01-01T10:00:00+01:00");
    w.round().await;
    let html = |month: &str| {
        let past = w.core.reports().unwrap();
        let p = past.iter().find(|p| p.month == month).unwrap();
        std::fs::read_to_string(&p.html).unwrap()
    };
    assert_eq!(w.of(DECEMBER).unwrap().state, "sent");
    assert!(!html(DECEMBER).contains("oven"));
    // One that waits for a person shows them.
    w.save(&w.edit(false));
    w.well(site, "2027-01");
    w.at("2027-02-01T10:00:00+01:00");
    w.round().await;
    assert_eq!(w.of("2027-01").unwrap().state, "ready");
    assert!(html("2027-01").contains("oven"));

    // Changed by a person: another file, to look at first; the one looked at before isn't sent.
    let r = w.of("2027-01").unwrap();
    let before = w.core.run_look(r.id).unwrap();
    let o = w
        .core
        .report_open(&ask("2027-01"), None, |_, _| {})
        .await
        .unwrap();
    let c = Choices {
        note: "A quiet month.".into(),
        ..o.choices.clone()
    };
    w.core
        .run_use(r.id, &o, c, o.branding.clone())
        .await
        .unwrap();
    let after = w.core.run_look(r.id).unwrap();
    assert!(before.sha != after.sha && html("2027-01").contains("A quiet month."));
    let press = Press {
        mail: before.mail,
        sha: before.sha,
        again: false,
    };
    assert!(w.core.send_run(r.id, Some(press)).await.is_err());
    let other = w
        .core
        .report_open(&ask(DECEMBER), None, |_, _| {})
        .await
        .unwrap();
    let used = w
        .core
        .run_use(r.id, &other, other.choices.clone(), other.branding.clone());
    assert!(used.await.is_err(), "another month's");
    assert_eq!(w.took(), 1);
}

#[tokio::test]
async fn what_a_person_doesnt_want_is_left_and_can_be_taken_back() {
    let w = World::new().await;
    w.sends_by_itself();
    w.at("2027-01-05T10:00:00+01:00");
    let id = w.ready(DECEMBER, 1);
    assert_eq!(w.core.run_dismiss(id, false).unwrap().state, "dismissed");
    w.round().await;
    assert!(w.core.report_runs().unwrap().is_empty() && w.alert().is_none());
    assert!(w.press(id).await.is_err(), "not without taking it back");
    let r = w.core.run_dismiss(id, true).unwrap();
    assert_eq!((&*r.state, r.goes), ("ready", false));
    w.round().await;
    assert_eq!(w.took(), 0);
    assert!(w.core.run_dismiss(id, true).is_err());
    assert_eq!(w.alert().unwrap().0, "1 report is ready to review");
    // Made in another way while it was being made: nothing is left of it.
    w.core.run_make_again(id).unwrap();
    assert!(w.core.run_make_again(id).is_err(), "it is being made");
    let s = w.core.run_mark_sent(id);
    assert!(s.is_err(), "there is nothing to have sent yet");

    // On its way, it can't be made again or put away.
    let id = w.ready("2026-11", 0);
    w.db(|c| {
        c.execute(
            "UPDATE report_runs SET state = 'sending' WHERE id = ?1",
            [id],
        )
    });
    assert!(w.core.run_make_again(id).is_err());
    assert!(w.core.run_dismiss(id, false).is_err());
    assert!(w.core.run_mark_sent(id).is_err());
    assert_eq!(w.run(id).state, "sending");
}

#[tokio::test]
async fn what_changed_since_it_was_made_holds_it() {
    let w = World::new().await;
    let (_t, site) = w.add_site().await;
    w.sends_by_itself();
    w.at("2027-01-05T10:00:00+01:00");
    // The client got another site, or lost one.
    let id = w.ready(DECEMBER, 1);
    w.db(|c| c.execute("UPDATE sites SET client_id = NULL WHERE id = ?1", [site]));
    w.round().await;
    let r = w.run(id);
    assert_eq!((w.took(), r.goes), (0, false));
    assert!(r.message.starts_with("The sites changed"), "{r:?}");
    w.core.set_site_client(site, Some(w.client)).unwrap();

    // Sent before, whatever else the row says.
    for was in ["sent_at", "maybe_at"] {
        w.db(|c| c.execute("DELETE FROM report_runs", []));
        let id = w.ready(DECEMBER, 1);
        w.db(|c| c.execute(&format!("UPDATE report_runs SET {was} = 1"), []));
        w.round().await;
        let r = w.run(id);
        assert_eq!((w.took(), r.goes), (0, false));
        assert_eq!(r.message, "It was sent before.");
    }

    // A person sends it again and the server says not now: it isn't tried again without them.
    w.answers(&[("end", "452 mailbox full\r\n")]);
    let id = w.of(DECEMBER).unwrap().id;
    let r = w.press_with(id, |p| p.again = true).await.unwrap();
    assert_eq!((&*r.state, r.goes, r.next_at), ("failed", false, None));
    w.answers(&[]);
    // The server above keeps what it says no to.
    w.mail.lock().unwrap().mails.clear();
    w.pass(26 * 60);
    w.round().await;
    assert_eq!(w.took(), 0);

    // Written for Anna, and the schedule now says somebody else: the new ones are in the email.
    w.db(|c| c.execute("DELETE FROM report_runs", []));
    let id = w.ready(DECEMBER, 0);
    w.answers(&[("end", "452 mailbox full\r\n")]);
    assert!(w.press(id).await.unwrap().goes, "tried again in an hour");
    w.mail.lock().unwrap().mails.clear();
    w.answers(&[]);
    let mut e = w.edit(false);
    e.mail.to = vec!["new@bakery.example".into()];
    w.save(&e);
    w.pass(61);
    w.round().await;
    assert_eq!((w.took(), w.run(id).goes), (0, false));
    assert_eq!(w.core.run_look(id).unwrap().mail.to, ["new@bakery.example"]);
}

#[tokio::test]
async fn before_the_first_checks_nothing_goes_by_itself() {
    let w = World::new().await;
    let (_t, site) = w.add_site().await;
    w.sends_by_itself();
    w.at("2027-01-05T10:00:00+01:00");
    w.core.reports_due();
    let old = w.ready("2026-11", 2);
    w.core.starting.store(1, Ordering::SeqCst);
    w.round().await;
    assert_eq!(w.of(DECEMBER).unwrap().state, "making");
    assert_eq!((w.took(), &*w.run(old).state), (0, "ready"));
    w.core.starting.store(0, Ordering::SeqCst);
    // Offline: it stays to be made, and says why.
    w.core.watch.lock().unwrap().offline.insert(site);
    w.round().await;
    let r = w.of(DECEMBER).unwrap();
    assert_eq!((&*r.state, r.goes, &*r.message), ("making", true, OFFLINE));
    assert_eq!((w.took(), &*w.run(old).state), (0, "ready"));
    w.core.watch.lock().unwrap().offline.clear();
    w.round().await;
    assert_eq!(w.of(DECEMBER).unwrap().state, "sent");
    assert_eq!(w.took(), 2);
}

#[tokio::test]
async fn a_report_for_nobody_leaves_no_file_and_not_all_posts_is_a_hole() {
    let w = World::new().await;
    let (_t, _) = w.add_site().await;
    w.save(&w.edit(false));
    let ask = ReportAsk {
        client_id: Some(w.client),
        month: DECEMBER.into(),
        ..Default::default()
    };
    let mut o = w.core.report_open(&ask, None, |_, _| {}).await.unwrap();
    let put = Put {
        choices: o.choices.clone(),
        branding: o.branding.clone(),
        sites: vec![],
        holes: vec![],
        goes: false,
        message: String::new(),
    };
    // Its run went while it was laid out.
    w.core.run_put(77, o.clone(), put).await.unwrap();
    assert!(w.core.reports().unwrap().is_empty());
    let dir = w.core.reports_dir().join(w.client.to_string());
    let left = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path());
    let left: Vec<_> = left
        .filter(|f| f.extension().is_some_and(|e| e != "json"))
        .collect();
    assert!(left.is_empty(), "{left:?}");

    let sites = w.core.sites_for(w.client).unwrap();
    let holes = |f: &Facts| w.core.report_holes(w.client, &sites, f).unwrap().join(" ");
    assert!(!holes(&o.facts).contains("not everything"));
    o.facts.sites[0].posts = monks_report::facts::Read::Got(monks_report::facts::Posts {
        more: true,
        ..Default::default()
    });
    assert!(holes(&o.facts).contains("not everything it published"));
}
