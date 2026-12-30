// SPDX-License-Identifier: GPL-3.0-or-later
//! Not compiled here: a test module that is put into an older version, which then fills a data
//! folder with everything it stores. README.md says how.
use super::*;
use crate::business::{AppSettings, Client, Cost, Every, Kind};
use crate::fleet::{Action, Change, ItemState};
use crate::testsite::TestSite;
use axum::response::IntoResponse;
use rusqlite::params;

fn browser(url: &str) -> std::io::Result<()> {
    let url = url.to_string();
    tokio::spawn(async move { reqwest::Client::new().get(url).basic_auth("staging", Some("made-up-folder")).send().await });
    Ok(())
}

async fn feeds() -> String {
    let app = axum::Router::new().route("/{kind}/{slug}/", axum::routing::get(
        |axum::extract::Path((kind, slug)): axum::extract::Path<(String, String)>| async move {
            let data = match (kind.as_str(), slug.as_str()) {
                ("plugin", "woocommerce") => json!({ "name": "WooCommerce", "latest": "1", "closed": 0, "vulnerability": [
                    { "name": "WooCommerce < 10.3", "operator": { "max_version": "10.3.0", "max_operator": "lt", "unfixed": "0" },
                      "source": [{ "id": "CVE-0000-1", "name": "Made up", "link": "https://example.com/hole" }] }] }),
                _ => json!({ "name": null, "vulnerability": null }),
            };
            axum::Json(json!({ "error": 0, "data": data })).into_response()
        }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

async fn ended(core: &Arc<Core>, id: i64) -> crate::fleet::Job {
    for _ in 0..400 {
        let j = core.job(id).unwrap();
        if j.finished_at.is_some() { return j; }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("job {id} never ended");
}

#[tokio::test]
async fn fill() {
    let out = std::path::PathBuf::from(std::env::var("SEED_OUT").unwrap());
    let home = out.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let kc = keyring_core::mock::Store::new().unwrap();
    let kc: Arc<keyring_core::CredentialStore> = kc;
    let account = crate::vault::keychain_account(&home.canonicalize().unwrap());
    kc.build(crate::vault::KEYCHAIN_SERVICE, &account, None).unwrap().set_secret(&[7u8; 32]).unwrap();
    let nowhere = "http://127.0.0.1:9".to_string();
    let opts = crate::Options {
        headless: true,
        keychain: Ok(kc),
        feeds: crate::security::Feeds {
            vulnerabilities: feeds().await, rdap: nowhere.clone(), pagespeed: nowhere.clone(),
            google_auth: nowhere.clone(), google_token: nowhere.clone(), search_console: nowhere,
            ..Default::default()
        },
        ..Default::default()
    };
    let core = Core::start(&home, opts).await.unwrap();
    let (a, b, c, d) = (TestSite::start().await, TestSite::start().await, TestSite::start().await, TestSite::start().await);
    b.state().folder_password = Some(("staging".into(), "made-up-folder".into()));
    b.state().new_connector = true;
    c.state().wp_version = "7.1.4".into();
    let folder = AppPassword { username: "staging".into(), password: "made-up-folder".into() };
    let sa = core.add_site_oauth(&a.url, browser).await.unwrap();
    let sb = core.add_site_oauth_folder(&b.url, Some(folder), browser).await.unwrap();
    let sc = core.add_site_basic(&c.url, "admin", "abcd efgh ijkl mnop qrst uvwx").await.unwrap();
    let sd = core.add_site_oauth(&d.url, browser).await.unwrap();
    core.add_agent_access(sa.id, browser).await.unwrap();

    core.set_group(sa.id, Some("Bakeries")).unwrap();
    core.set_tags(sa.id, &["shop".into(), "Käse".into()]).unwrap();
    core.set_tags(sc.id, &["shop".into()]).unwrap();
    core.add_note(sa.id, "Call Ana before a big update.\nShe is in from 9.").unwrap();
    core.add_note(sc.id, "It's the \"old\" host; moves in spring.").unwrap();
    let client = |name: &str, email: &str| Client { id: 0, name: name.into(), email: email.into(), notes: "Pays yearly.".into() };
    let ca = core.save_client(&client("Corner Bakery Ltd", "ana@example.com")).unwrap();
    let cb = core.save_client(&client("Bo's Bikes", "")).unwrap();
    core.set_site_client(sa.id, Some(ca.id)).unwrap();
    core.set_site_client(sb.id, Some(ca.id)).unwrap();
    core.set_site_client(sc.id, Some(cb.id)).unwrap();
    for (site, cl, kind, label, every, renews) in [
        (Some(sa.id), None, Kind::Cost, "Hosting", Every::Month, None),
        (Some(sc.id), None, Kind::Cost, "Domain", Every::Year, Some("2027-03-01")),
        (None, Some(ca.id), Kind::Charge, "Care plan", Every::Month, None),
        (None, Some(cb.id), Kind::Charge, "New site", Every::Once, None),
    ] {
        core.save_cost(&Cost { id: 0, site_id: site, client_id: cl, kind, label: label.into(), cents: 1250, currency: "EUR".into(), every, renews_on: renews.map(String::from) }).unwrap();
    }
    core.save_app_settings(&AppSettings { report_name: "Studio North".into(), report_footer: "hello@example.com".into(),
        report_accent: "#1f6feb".into(), white_label: true, search_console: false, agentedseo: true, auto_update: true }).unwrap();
    core.db(|c| c.execute("INSERT INTO bundles (name, plugins) VALUES ('Every site', '[\"classic-editor\"]')", [])).unwrap();

    for s in [sa.id, sb.id, sc.id, sd.id] {
        core.refresh_inventory(s).await.unwrap();
        core.scan_security(s).await.unwrap();
        core.check_monitor(s).await.unwrap();
    }
    d.state().home_status = 503;
    core.check_uptime(&core.site(sd.id).unwrap()).await.unwrap();
    core.check_site(sd.id).await;

    // Jobs: one that went well, one that failed, one of the site's own content.
    let woo = || Action::UpdatePlugin { plugin: "woocommerce/woocommerce.php".into() };
    let job = |site: i64, action: Action| vec![Change { site_id: site, action }];
    let j = core.start_job("Update WooCommerce", job(sa.id, woo())).await.unwrap();
    ended(&core, j.id).await;
    b.state().fail_tool = Some("update-plugin".into());
    b.state().no_safe_tools = true;
    let j = core.start_job("Update WooCommerce on staging", job(sb.id, woo())).await.unwrap();
    ended(&core, j.id).await;
    let post = Action::PublishPost { post_type: "post".into(), title: "Closed on Monday".into(), body: "<p>We're closed.</p>".into(),
        status: "publish".into(), date: None, terms: Default::default() };
    let j = core.start_job("Publish \"Closed on Monday\"", [sa.id, sc.id].iter().flat_map(|&s| job(s, post.clone())).collect()).await.unwrap();
    ended(&core, j.id).await;
    let word = Action::UpdateCore;
    let waits = core.propose_plan("Update WordPress on the bakery", job(sa.id, word.clone()), Some("Claude")).unwrap();
    let no = core.propose_plan("Update the bike shop", job(sc.id, word.clone()), Some("Cursor")).unwrap();
    core.decline_plan(no.id).unwrap();
    let old = core.propose_plan("Nobody answered this one", job(sc.id, word.clone()), None).unwrap();
    core.db(|c| c.execute("UPDATE jobs SET created_at = created_at - 20 * 86400 WHERE id = ?1", [old.id])).unwrap();
    let _ = waits;

    // Two days of home pages every five minutes, and what only a public site has: written the way the core does.
    core.db(|c| {
        for (site, down) in [(sa.id, 300..303), (sc.id, 0..0), (sd.id, 560..576)] {
            for n in (0..576).step_by(if site == sa.id { 1 } else { 3 }) {
                let up = !down.contains(&n);
                // A night this computer was off.
                if site == sa.id && (100..180).contains(&n) { continue; }
                c.execute("INSERT INTO uptime (site_id, at, up, status, ms, error) VALUES (?1, unixepoch() - (576 - ?2) * 300, ?3, ?4, ?5, ?6)",
                    params![site, n, up, if up { 200 } else { 503 }, 80 + n % 40, if up { "" } else { "The home page answered 503." }])?;
            }
        }
        c.execute("UPDATE monitors SET cert_expires = unixepoch() + 9 * 86400, domain = 'corner-bakery.example', domain_expires = unixepoch() + 200 * 86400,
                   domain_note = '', pagespeed = ?1, pagespeed_at = unixepoch() WHERE site_id = ?2",
            params![json!({ "score": 91, "lcp": "1.9 s", "cls": "0.01", "tbt": "40 ms", "at": now() }).to_string(), sa.id])?;
        c.execute("UPDATE sites SET sign_in_again = 1 WHERE id = ?1", [sd.id])
    }).unwrap();

    // Tokens anybody can read are made up. The first access token has ended, as after a night.
    let t = |who: &str, ends: i64| Tokens { access_token: format!("made-up-access-{who}"), refresh_token: format!("made-up-refresh-{who}"), expires_at: ends };
    // The job that is cut off uses the old ones, so they change right after it began.
    let j = core.start_job("Update everything", vec![
        Change { site_id: sc.id, action: Action::DeactivatePlugin { plugin: "woocommerce/woocommerce.php".into() } },
        Change { site_id: sc.id, action: word },
        Change { site_id: sa.id, action: woo() },
    ]).await.unwrap();
    while !core.job(j.id).unwrap().items.iter().any(|i| i.state == ItemState::Running) {
        tokio::task::yield_now().await;
    }
    core.save_secret(sa.id, &t("a", now() - 60)).unwrap();
    core.save_named(&Grant::Agent.secret(sa.id), &t("a-agent", now() + 3000)).unwrap();
    core.save_secret(sb.id, &t("b", now() - 60)).unwrap();
    core.save_secret(sd.id, &t("d", now() + 3000)).unwrap();
    core.db(|c| {
        c.execute("VACUUM INTO ?1", [out.join("monks.db").to_string_lossy()])
    }).unwrap();
    println!("urls {} {} {} {}", a.url, b.url, c.url, d.url);
    std::fs::write(out.join("urls"), [a.url.as_str(), &b.url, &c.url, &d.url].join("\n")).unwrap();
    std::process::exit(0);
}
fn now() -> i64 { crate::oauth::now() }
