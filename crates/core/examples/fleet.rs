// SPDX-License-Identifier: GPL-3.0-or-later
//! 300 made-up sites, to measure how the core copes with them (docs/speed.md has the numbers).
//! Everything is on 127.0.0.1; nothing outside this computer is asked. Build it with --release.
//!
//!   fleet serve                 the sites themselves, on ports 21000 and up, until it is stopped
//!   fleet make <folder>         a data folder with a year behind it (needs `serve`)
//!   fleet time <folder>         how long the start and each list of the main screens takes
//!   fleet run <folder> <hours>  that many hours of checks one right after the other (needs `serve`):
//!                               memory, processor, and how long the window would wait meanwhile.
//!                               0 hours are the first 15 minutes
//!   fleet idle <folder> <secs>  the background work as the app does it, by the real clock
//!
//! FLEET_SITES=<n> makes another number of sites, FLEET_ANSWER_MS=<n> is how long a site takes.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use axum::extract::Request;
use axum::http::{Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use monks_core::security::Feeds;
use monks_core::{Core, Options, paths, vault};
use rusqlite::params;
use serde::Serialize;
use serde_json::{Value, json};

type Res<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

const PORT: u16 = 21000;
const FEED: u16 = PORT - 1;
const PLUGINS: usize = 40;
const CLIENTS: usize = 60;
const PASSWORD: &str = "abcd efgh ijkl mnop qrst uvwx";
/// One of them, so a data folder of its own never needs a keychain.
const KEY: [u8; 32] = [7; 32];

fn number(name: &str, otherwise: usize) -> usize {
    let set = std::env::var(name).ok().and_then(|v| v.parse().ok());
    set.unwrap_or(otherwise)
}

fn sites() -> usize {
    number("FLEET_SITES", 300)
}

/// Every third site is in Basic mode.
fn basic(n: usize) -> bool {
    n % 3 == 2
}

#[tokio::main]
async fn main() -> Res<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["serve"] => serve().await,
        ["make", home] => make(Path::new(home)).await,
        ["time", home] => time(Path::new(home)).await,
        ["run", home, hours] => run(Path::new(home), hours.parse()?).await,
        ["idle", home, secs] => idle(Path::new(home), secs.parse()?).await,
        _ => Err("fleet serve | make <folder> | time <folder> | run <folder> <hours> | idle <folder> <seconds>".into()),
    }
}

// ---- The sites ----

fn plugin(site: usize, n: usize) -> Value {
    // Most sites share most plugins, and one in ten has an update waiting.
    let id = if n < 30 { n } else { n + site % 50 };
    json!({
        "plugin": format!("made-up-plugin-{id}/made-up-plugin-{id}.php"), "name": format!("Made-up Plugin {id}"),
        "version": "1.4.2", "active": n % 7 != 6, "auto_update": n.is_multiple_of(5),
        "update": if (site + n).is_multiple_of(10) { json!("1.5.0") } else { Value::Null },
        "status": if n % 7 == 6 { "inactive" } else { "active" },
    })
}

fn tool(name: &str, site: usize) -> Value {
    match name {
        "get-hq-status" => json!({
            "plugin": { "name": "Classic Monks Pro", "version": "3.0.0" }, "connector": { "version": "2.0.0", "hosts": [] },
            "wordpress": { "version": "7.1.3", "environment": "production" }, "php": { "version": "8.4.1" },
            "mcp": { "approvals": true }, "modules": { "ai": true }, "connection": { "operator": true, "scope": "full" },
            "pending_approvals": 0,
        }),
        "get-site-snapshot" => json!({
            "core": { "version": "7.1.3", "update": if site.is_multiple_of(4) { json!("7.1.4") } else { Value::Null } },
            "plugins": (0..PLUGINS).map(|n| plugin(site, n)).collect::<Vec<_>>(),
            "themes": (0..3).map(|n| json!({ "stylesheet": format!("made-up-theme-{n}"), "name": format!("Made-up Theme {n}"),
                "version": "2.0", "active": n == 0, "auto_update": false, "update": null })).collect::<Vec<_>>(),
            "updates": { "translations": [] }, "filesystem": { "needs_credentials": false },
        }),
        _ => {
            json!({ "verifiable": true, "files_checked": 100, "modified": [], "missing": [], "added": [] })
        }
    }
}

async fn site(n: usize, req: Request) -> Response {
    let base = format!("http://127.0.0.1:{}", PORT + n as u16);
    let path = req.uri().path().to_string();
    if req.method() == Method::POST && path.ends_with("/mcp") {
        let Ok(body) = axum::body::to_bytes(req.into_body(), 1 << 20).await else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        let ask: Value = serde_json::from_slice(&body).unwrap_or_default();
        let result = if ask["method"] == "tools/list" {
            let names = [
                "get-hq-status",
                "get-site-snapshot",
                "get-posts",
                "update-plugin",
                "update-core",
                "verify-core-checksums",
                "get-http-status",
                "get-error-log-since",
            ];
            let more = (0..60).map(|i| format!("made-up-tool-{i}"));
            let all = names.iter().map(|n| n.to_string()).chain(more);
            json!({ "tools": all.map(|n| json!({ "name": n, "annotations": { "readOnlyHint": n.starts_with("get-") } })).collect::<Vec<_>>() })
        } else {
            let out = tool(ask["params"]["name"].as_str().unwrap_or_default(), n);
            json!({ "content": [{ "type": "text", "text": out.to_string() }], "structuredContent": out })
        };
        return Json(json!({ "jsonrpc": "2.0", "id": ask["id"], "result": result }))
            .into_response();
    }
    match path.as_str() {
        // One site in 60 is down.
        "/" if n % 60 == 59 => (StatusCode::SERVICE_UNAVAILABLE, "down").into_response(),
        "/" => ([(header::LINK, format!("<{base}/wp-json/>; rel=\"https://api.w.org/\""))], "<html>home</html>".repeat(500)).into_response(),
        "/wp-json/" => Json(json!({ "name": format!("Made-up Site {n}"), "namespaces": ["wp/v2", "wp-abilities/v1"], "routes": {} })).into_response(),
        "/wp-json/wp/v2/users/me" => Json(json!({ "id": 1, "username": "admin", "name": "admin", "roles": ["administrator"],
            "capabilities": { "manage_options": true, "activate_plugins": true, "install_plugins": true, "edit_posts": true } })).into_response(),
        "/wp-json/wp-abilities/v1/abilities/core/get-environment-info/run" =>
            Json(json!({ "environment": "production", "php_version": "8.4.1", "wp_version": "7.1.3" })).into_response(),
        "/wp-json/wp/v2/plugins" => {
            let all = (0..PLUGINS).map(|i| {
                let mut p = plugin(n, i);
                p["plugin"] = p["plugin"].as_str().unwrap_or_default().trim_end_matches(".php").into();
                p
            });
            Json(all.collect::<Vec<_>>()).into_response()
        }
        "/wp-json/wp/v2/themes" => Json(json!([{ "stylesheet": "made-up-theme-0", "name": { "rendered": "Made-up Theme 0" }, "version": "2.0", "status": "active" }])).into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn serve() -> Res<()> {
    let wait = Duration::from_millis(number("FLEET_ANSWER_MS", 30) as u64);
    let (now, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let mut all = tokio::task::JoinSet::new();
    for n in 0..sites() {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", PORT + n as u16)).await?;
        let (now, most) = (now.clone(), most.clone());
        let app = Router::new().fallback(move |req: Request| {
            let (now, most) = (now.clone(), most.clone());
            async move {
                most.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                tokio::time::sleep(wait).await;
                let r = site(n, req).await;
                now.fetch_sub(1, Ordering::SeqCst);
                r
            }
        });
        all.spawn(async move { axum::serve(listener, app).await });
    }
    // The list of known vulnerabilities: one plugin has a hole. `/most` says how many requests came at once.
    let feed = Router::new().fallback(move |req: Request| {
        let most = most.clone();
        async move {
            match req.uri().path() {
                "/most" => most.swap(0, Ordering::SeqCst).to_string().into_response(),
                "/plugin/made-up-plugin-3/" => Json(json!({ "error": 0, "data": { "name": "Made-up Plugin 3", "latest": "1", "closed": 0, "vulnerability": [
                    { "name": "Made-up Plugin 3 < 1.5", "operator": { "max_version": "1.5.0", "max_operator": "lt", "unfixed": "0" }, "source": [] }] } })).into_response(),
                p if p.starts_with("/plugin/") || p.starts_with("/theme/") || p.starts_with("/core/") =>
                    Json(json!({ "error": 0, "data": { "name": null, "vulnerability": null } })).into_response(),
                _ => StatusCode::NOT_FOUND.into_response(),
            }
        }
    });
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", FEED)).await?;
    all.spawn(async move { axum::serve(listener, feed).await });
    println!("{} sites answer on 127.0.0.1:{PORT} and up", sites());
    while let Some(r) = all.join_next().await {
        r??;
    }
    Ok(())
}

// ---- The data folder ----

fn keychain(home: &Path) -> Res<Arc<monks_core::CredentialStore>> {
    let kc: Arc<monks_core::CredentialStore> = keyring_core::mock::Store::new()?;
    kc.build(
        vault::KEYCHAIN_SERVICE,
        &vault::keychain_account(home),
        None,
    )?
    .set_secret(&KEY)?;
    Ok(kc)
}

async fn open(home: &Path) -> Res<Arc<Core>> {
    paths::ensure_private_dir(home)?;
    let home = home.canonicalize()?;
    let kc = keychain(&home)?;
    let feed = format!("http://127.0.0.1:{FEED}");
    let feeds = Feeds {
        vulnerabilities: feed.clone(),
        rdap: feed.clone(),
        pagespeed: feed.clone(),
        google_auth: feed.clone(),
        google_token: feed.clone(),
        search_console: feed.clone(),
        wordpress_org: feed.clone(),
        wordpress_org_images: Some(feed.clone()),
        plugin_release: feed.clone(),
        online: vec![feed.clone()],
        slack: vec![],
        discord: vec![],
        telegram: feed,
        mail: None,
    };
    let opts = Options {
        headless: true,
        keychain: Ok(kc),
        feeds,
        ..Default::default()
    };
    Ok(Core::start(&home, opts).await?)
}

async fn make(home: &Path) -> Res<()> {
    let core = open(home).await?;
    let key = vault::load_or_create_master_key(&*keychain(&core.home)?, &core.home)?;
    let safe = vault::Vault::new(&key);
    {
        let store = core.store.lock().map_err(|e| e.to_string())?;
        let c = store.conn();
        c.execute_batch("BEGIN")?;
        for n in 1..=CLIENTS {
            c.execute(
                "INSERT INTO clients (id, name, email) VALUES (?1, ?2, ?3)",
                params![
                    n as i64,
                    format!("Made-up Client {n}"),
                    format!("client{n}@example.com")
                ],
            )?;
        }
        for n in 0..sites() {
            let (id, url) = (
                n as i64 + 1,
                format!("http://127.0.0.1:{}", PORT + n as u16),
            );
            let (mode, api, oauth, user, secret) = if basic(n) {
                (
                    "basic",
                    format!("{url}/wp-json/"),
                    None,
                    Some("admin"),
                    json!({ "username": "admin", "password": PASSWORD }),
                )
            } else {
                let o = format!("{url}/wp-json/classic-monks/v1/oauth");
                let oauth = json!({ "issuer": url, "token_endpoint": format!("{o}/token"), "revocation_endpoint": format!("{o}/revoke"), "client_id": "cmc_made_up" });
                let far = 4_000_000_000_i64;
                (
                    "classic_monks",
                    format!("{url}/wp-json/classic-monks/v1/mcp"),
                    Some(oauth.to_string()),
                    None,
                    json!({ "access_token": "made-up", "refresh_token": "made-up", "expires_at": far }),
                )
            };
            c.execute("INSERT INTO sites (id, url, name, mode, api_url, oauth, username, client_id, added_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, unixepoch() - 31536000)",
                params![id, url, format!("Made-up Site {n}"), mode, api, oauth, user, (n % CLIENTS) as i64 + 1])?;
            if !basic(n) {
                let tools = json!({ "abilities": ["get-hq-status", "get-site-snapshot", "verify-core-checksums", "update-plugin", "update-core"] });
                c.execute(
                    "UPDATE sites SET capabilities = ?2 WHERE id = ?1",
                    params![id, tools.to_string()],
                )?;
            }
            c.execute(
                "INSERT INTO site_tags (site_id, tag) VALUES (?1, ?2)",
                params![id, ["shop", "blog", "care plan"][n % 3]],
            )?;
            safe.put(c, &format!("site:{id}"), secret.to_string().as_bytes())?;
        }
        c.execute_batch("COMMIT")?;
    }
    // What the app reads from a site is read from the made-up ones, so it is as large as it really is.
    core.check_all().await;
    core.scan_all_security(false).await;
    let store = core.store.lock().map_err(|e| e.to_string())?;
    // The rest is a year behind it: checks for as long as they are kept, days, jobs, alerts, backups, reports.
    store.conn().execute_batch(YEAR)?;
    println!("{}: {} MB", core.home.display(), size(&core.home));
    Ok(())
}

const YEAR: &str = "
PRAGMA temp_store = MEMORY;
PRAGMA cache_size = -1000000;
PRAGMA synchronous = OFF;
BEGIN;
DELETE FROM uptime;
CREATE TEMP TABLE n (i INTEGER PRIMARY KEY);
INSERT INTO n WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i < 17855) SELECT i FROM n;
-- 62 days, every five minutes, in the order they were made.
INSERT INTO uptime (site_id, at, up, status, ms, error)
SELECT s.id, unixepoch() - (17856 - n.i) * 300, (n.i + s.id * 37) % 4000 > 3, iif((n.i + s.id * 37) % 4000 > 3, 200, 503), 150 + (n.i * 7 + s.id) % 400,
       iif((n.i + s.id * 37) % 4000 > 3, '', 'The home page answered 503.')
FROM n CROSS JOIN sites s;
INSERT INTO site_days SELECT s.id, date('now', 'localtime', -n.i || ' days'), 288, 287, 60000, unixepoch() - n.i * 86400 - 86400, unixepoch() - n.i * 86400
FROM n CROSS JOIN sites s WHERE n.i BETWEEN 1 AND 365;
DELETE FROM downtime;
INSERT INTO downtime (site_id, started, last_down, ended, reason) SELECT s.id, unixepoch() - n.i * 1000000, unixepoch() - n.i * 1000000 + 600, unixepoch() - n.i * 1000000 + 900, 'The home page answered 503.'
FROM n CROSS JOIN sites s WHERE n.i BETWEEN 1 AND 30;
INSERT INTO security_scans (site_id, at, missed, wordpress) SELECT s.id, unixepoch() - n.i * 86400, 0, 1 FROM n CROSS JOIN sites s WHERE n.i BETWEEN 1 AND 365;
INSERT INTO security_found (site_id, kind, item, name, title, installed, found_at, gone_at, gone_to)
SELECT s.id, 'plugin', 'made-up-plugin-5/made-up-plugin-5.php', 'Made-up Plugin 5', 'A hole that was mended', '1.0', unixepoch() - n.i * 2000000, unixepoch() - n.i * 2000000 + 90000, '1.1'
FROM n CROSS JOIN sites s WHERE n.i BETWEEN 1 AND 12;
-- Two jobs a day on 30 sites each; the newest ones on every site, and half of the changes failed.
INSERT INTO jobs (title, created_at, confirmed_at, finished_at, backup) SELECT 'Update 2 plugins', unixepoch() - (730 - i) * 43200, unixepoch() - (730 - i) * 43200, unixepoch() - (730 - i) * 43200 + 600, 'never' FROM n WHERE i < 730;
INSERT INTO job_items (job_id, site_id, site_name, action, label, from_version, to_version, state, message, done_at)
SELECT j.id, s.id, s.name, '{\"do\":\"update_plugin\",\"plugin\":\"made-up-plugin-3/made-up-plugin-3.php\"}', 'Update Made-up Plugin 3', '1.4.1', '1.4.2',
       iif((j.id + s.id) % 2, 'done', 'failed'), iif((j.id + s.id) % 2, 'Updated. The site works after the update.', 'The update could not be installed.'), j.finished_at
FROM jobs j CROSS JOIN sites s WHERE j.id > 725 OR (j.id + s.id) % 10 = 0;
INSERT INTO activity (at, actor, site_id, site_name, what, outcome, detail) SELECT done_at, 'human', site_id, site_name, label, state, message FROM job_items;
INSERT INTO alerts (key, kind, site_id, severity, title, body, opened_at, told_at, resolved_at) SELECT 'down:' || s.id || ':' || n.i, 'down', s.id, 'danger', s.name || ' is down', 'The home page answered 503.', unixepoch() - n.i * 600000, unixepoch() - n.i * 600000, unixepoch() - n.i * 600000 + 900
FROM n CROSS JOIN sites s WHERE n.i BETWEEN 1 AND 12;
INSERT INTO backups (site_id, site_name, site_url, folder, list, why, state, files, tables, rows, bytes, new_bytes, started_at, ended_at, checked_at, notes)
SELECT s.id, s.name, s.url, 'site-' || s.id, 'list-' || s.id || '-' || n.i, 'schedule', 'complete', 12000, 40, 90000, 900000000, 9000000, unixepoch() - n.i * 86400, unixepoch() - n.i * 86400 + 400, unixepoch() - n.i * 86400 + 500, '[]'
FROM n CROSS JOIN sites s WHERE n.i BETWEEN 1 AND 30;
INSERT INTO backup_plans (site_id, every, hour, since, slot) SELECT id, 'day', (CAST(strftime('%H', 'now', 'localtime') AS INTEGER) + 12) % 24, unixepoch(), unixepoch() FROM sites;
INSERT INTO reports (client_id, client_name, month, made_at, pdf, html, ask, figures, sent_at, sent_to)
SELECT c.id, c.name, strftime('%Y-%m', 'now', 'start of month', -n.i || ' months'), unixepoch() - n.i * 2592000, '/reports/' || c.id || '-' || n.i || '.pdf', '/reports/' || c.id || '-' || n.i || '.html',
       json_object('client_id', c.id, 'site_ids', json('[]'), 'month', strftime('%Y-%m', 'now', 'start of month', -n.i || ' months')), '[]', unixepoch() - n.i * 2592000, c.email FROM n CROSS JOIN clients c WHERE n.i BETWEEN 1 AND 12;
INSERT INTO report_schedules (client_id, on_since, day, hour, send) SELECT id, unixepoch(), 28, 9, 0 FROM clients;
INSERT INTO report_runs (client_id, month, state, report_id, made_at, sent_at) SELECT client_id, month, 'sent', id, made_at, sent_at FROM reports;
COMMIT;
DROP TABLE n;
";

fn size(home: &Path) -> u64 {
    let of = |name: &str| std::fs::metadata(home.join(name)).map_or(0, |m| m.len());
    (of("monks.db") + of("monks.db-wal")) / 1_000_000
}

// ---- What it takes ----

fn ms(since: Instant) -> f64 {
    (since.elapsed().as_secs_f64() * 10_000.0).round() / 10.0
}

/// The middle of five times, with what the window has to read: (name, milliseconds, KB).
fn timed<T: Serialize, E: std::fmt::Display>(
    name: &'static str,
    f: impl Fn() -> Result<T, E>,
) -> Res<(&'static str, f64, usize)> {
    let mut took = vec![];
    let mut kb = 0;
    for _ in 0..5 {
        let since = Instant::now();
        let v = f().map_err(|e| format!("{name}: {e}"))?;
        kb = serde_json::to_vec(&v)?.len() / 1000;
        took.push(ms(since));
    }
    took.sort_by(f64::total_cmp);
    Ok((name, took[2], kb))
}

async fn time(home: &Path) -> Res<()> {
    let since = Instant::now();
    let core = open(home).await?;
    monks_core::ipc::call(home, "status", Value::Null).await?;
    println!(
        "start, until it answers: {} ms; database {} MB",
        ms(since),
        size(home)
    );
    let c = &core;
    let mut all = vec![
        timed("sites_list", || c.sites())?,
        timed("inventory_list", || c.inventories())?,
        timed("monitors_list", || c.monitors())?,
        timed("security_list", || c.security_reports())?,
        timed("jobs_list", || c.jobs(20))?,
        timed("plans_waiting", || c.waiting_plans())?,
        timed("alerts_list", || c.alerts(false))?,
        timed("alerts_list, past", || c.alerts(true))?,
        timed("rules_list", || c.rules_list())?,
        timed("clients_list", || c.clients())?,
        timed("costs_list", || c.costs())?,
        timed("backups_list", || c.backups())?,
        timed("restore_list", || c.restores())?,
        timed("reports_list", || c.reports())?,
        timed("schedules_list", || c.schedules())?,
        timed("runs_list", || c.report_runs())?,
        timed("activity_list", || c.activity_log(None))?,
        timed("channels_list", || c.channels_list())?,
        timed("package_icons", || Ok::<_, String>(c.package_icons()))?,
        timed("app_settings_get", || c.app_settings())?,
        timed("onboarding_get", || c.onboarding())?,
        timed("(alerts brought up to date)", || {
            c.evaluate_alerts();
            Ok::<_, String>(())
        })?,
    ];
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (name, ms, kb) in all {
        println!("{name:<30}{ms:>8} ms{kb:>8} KB");
    }
    Ok(())
}

/// Memory now in MB, and processor time so far in seconds. Only Linux says it this way.
fn used() -> (u64, f64) {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let rss = status.lines().find_map(|l| l.strip_prefix("VmRSS:"));
    let rss = rss.and_then(|l| l.split_whitespace().next()?.parse::<u64>().ok());
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let after = stat.rsplit(") ").next().unwrap_or_default().split(' ');
    let ticks: f64 = after
        .skip(11)
        .take(2)
        .filter_map(|t| t.parse::<f64>().ok())
        .sum();
    (rss.unwrap_or(0) / 1024, ticks / 100.0)
}

async fn run(home: &Path, hours: usize) -> Res<()> {
    let core = open(home).await?;
    let ask = async || -> Res<String> {
        Ok(reqwest::get(format!("http://127.0.0.1:{FEED}/most"))
            .await?
            .text()
            .await?)
    };
    ask().await?;
    println!("start: {} MB", used().0);
    // As in the app: the tray and the window read the monitors at every change that is told. How
    // long does the window's own thread wait meanwhile for something small?
    let stop = Arc::new(AtomicBool::new(false));
    let told = Arc::new(AtomicBool::new(false));
    {
        let (told, mut changes) = (told.clone(), core.subscribe());
        tokio::spawn(async move {
            while let Ok(c) = changes.recv().await {
                if c == monks_core::Changed::Monitors {
                    told.store(true, Ordering::SeqCst);
                }
            }
        });
    }
    let small = {
        let (core, stop) = (core.clone(), stop.clone());
        std::thread::spawn(move || {
            let mut waits: Vec<(f64, &str)> = vec![];
            while !stop.load(Ordering::SeqCst) {
                let since = Instant::now();
                let _ = core.app_settings();
                waits.push((ms(since), "app_settings_get"));
                std::thread::sleep(Duration::from_millis(20));
            }
            waits
        })
    };
    let window = {
        let (core, stop) = (core.clone(), stop.clone());
        std::thread::spawn(move || {
            let mut waits: Vec<(f64, &str)> = vec![];
            while !stop.load(Ordering::SeqCst) {
                if told.swap(false, Ordering::SeqCst) {
                    for _ in 0..2 {
                        let since = Instant::now();
                        let _ = core.monitors();
                        waits.push((ms(since), "monitors_list"));
                    }
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            waits
        })
    };
    let (began, cpu) = (Instant::now(), used().1);
    for hour in 1..=hours.max(1) {
        for quarter in 0..if hours == 0 { 1 } else { 4 } {
            for round in 0..3 {
                let since = Instant::now();
                core.check_monitors(false).await;
                if hour == 1 && quarter == 0 {
                    println!(
                        "round {} of home pages: {} s",
                        round + 1,
                        ms(since) / 1000.0
                    );
                }
            }
            core.check_all().await;
            core.scan_all_security(true).await;
            if hour == 1 && quarter == 0 {
                println!("after the first 15 minutes of checks: {} MB", used().0);
            }
        }
        println!(
            "after {} h of checks: {} MB, {} s",
            hour.min(hours),
            used().0,
            began.elapsed().as_secs()
        );
    }
    stop.store(true, Ordering::SeqCst);
    let mut waits = window.join().map_err(|_| "the window's thread ended")?;
    waits.extend(small.join().map_err(|_| "the window's thread ended")?);
    waits.sort_by(|a, b| b.0.total_cmp(&a.0));
    for name in ["app_settings_get", "monitors_list"] {
        let of: Vec<f64> = waits.iter().filter(|w| w.1 == name).map(|w| w.0).collect();
        println!(
            "{name} meanwhile: longest {} ms, 1 in 100 over {} ms, middle {} ms ({} times)",
            of[0],
            of[of.len() / 100],
            of[of.len() / 2],
            of.len()
        );
    }
    println!(
        "processor: {:.1} s for all of it (with what the window asked)",
        used().1 - cpu
    );
    println!("requests at once, at most: {}", ask().await?);
    Ok(())
}

async fn idle(home: &Path, secs: u64) -> Res<()> {
    let core = open(home).await?;
    println!("start: {} MB", used().0);
    core.start_background();
    let began = Instant::now();
    let mut last = used().1;
    while began.elapsed().as_secs() < secs {
        tokio::time::sleep(Duration::from_secs(secs.min(60))).await;
        let (mb, cpu) = used();
        println!(
            "{:>5} s: {mb} MB, {:.2} s of processor in the last {} s",
            began.elapsed().as_secs(),
            cpu - last,
            secs.min(60)
        );
        last = cpu;
    }
    Ok(())
}
