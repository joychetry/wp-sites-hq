// SPDX-License-Identifier: GPL-3.0-or-later
//! Live acceptance driver for Studio sites. Uses the same core API as the app.
//!
//!   MONKS_HOME=<data folder> cargo run -p monks-core --example acceptance -- <command>
//!
//! The data folder is the app's default (~/.local/share/com.goodmonks.wpsiteshq)
//! for the sites that stay connected, or a throwaway folder for tests that break a
//! connection on purpose (corrupt, remove).
//!
//!   connect-oauth <url> <studio site path>   sign in as the site's admin, tick "operator"
//!   sign-in-again <url> <studio site path>
//!   connect-basic <url> <user> <password file>
//!   list | check
//!   burst <url>          expire the access token, then 20 parallel calls
//!   corrupt <url>        damage the saved secret
//!   remove <url>
//!   forget-key           delete this data folder's keychain item
//!   inventory            read every site's plugins and themes, list plugins
//!   update-plugin <plugin file> <url>...   one job: update the plugin on those sites
//!   check-pages <url> <path>...            the pages checked around each update
//!   job <url> <actions JSON>               one job with any actions, as the window sends them
//!   pictures <job> <folder>              how that job's pages looked before and after, and the pictures as files
//!   rule <plugin|theme|core> <package> <ignore|no_wait> [version]   an update rule for every site
//!   rules-clear | update-wait <days> | window <from> <to> | window off
//!   queue <url> <actions JSON>             start a job and leave; prints when each change is queued for
//!   run-queue <job>                        keep the queue going until that job is finished
//!   changes <plugin|theme|core> <package> <from> <to>   what's new between two versions
//!   versions <url> <plugin file>           versions the site can roll back to
//!   rollback <url> <plugin file> <version> a job that rolls the plugin back
//!   types <url>                            post types and their taxonomies (JSON)
//!   posts <url> [post type]                first page of entries (JSON)
//!   ability <url> <tool> [json]            call any Classic Monks ability as the operator (prints its output)
//!   site-tools <url> links [warnings] | emails [status] | tasks [hook] | snippets   the Site tools page's lists (JSON)
//!   site-tools <url> replace <old link> <new link> [undo] | rescan <old link>
//!   site-tools <url> resend <subject> | run <hook> | delete <hook> [undo]   each on the first row that has it
//!   get <url> <post type> <id>             one entry with its blocks (JSON)
//!   create <url> <post type> <draft JSON>  add an entry (JSON back)
//!   edit <url> <post type> <id> <draft JSON>
//!   import <url> <image link> <alt text>   add an image to the media library
//!   media <url> [query JSON]               a page of the media library (JSON)
//!   media-upload <url> <file> [details JSON]   upload a file as the window does (chunked)
//!   media-details <url> <id> <details JSON>    alt, title, caption, description
//!   media-replace <url> <id> <file> [keep]     replace the file; `keep` uses the new file's name
//!   media-restore <url> <id>                   put the file from before the last replace back
//!   acf <url> <post id> | acf-save <url> <post id> <fields JSON>   prints the Undo row
//!   users <url> [search]                   a page of users with the roles offered (JSON)
//!   add-user <url> <new user JSON>
//!   set-role <url> <user id> <role>
//!   delete-user <url> <user id> <reassign to id>
//!   reset <url> <user id>                  email a password reset (Classic Monks M7)
//!   comments <url> [pending|approved|spam|trash]
//!   moderate <url> <comment id> <approve|unapprove|spam|trash>
//!   reply <url> <comment id> <post id> <text>
//!   login-check <url>   make a login link and use it like a browser: who it signs in,
//!                       and that it works once (the link itself is never printed)
//!   agent <url> <tool>  the same tool called as an AI agent on the socket would
//!   features <url> [word]                  Classic Monks features matching a word
//!   set-feature <url> <option name> <on|off>   prints the activity row that undoes it
//!   undo <url> <activity row id>
//!   activity <url> | approvals <url> | settings <url>
//!   agent-access <url> <studio site path>  give AI agents their own connection:
//!                       the consent form with "operator" left unticked
//!   agent-access-off <url>
//!   plans | log        agents' plans waiting for a person; WP Sites HQ's activity log
//!   confirm-plan <id> | decline-plan <id>  the person's Confirm or Decline, as the window
//!                       does; confirm waits for the job
//!   security [url]     scan one site (or all) for vulnerabilities, abandoned plugins
//!                      and changed files, and print what each scan found
//!   monitors           load every home page, look up domains, print each site's monitors
//!   pagespeed <url>    Google PageSpeed for a public site
//!   publish <title> <body file> <url>...   one job: publish the same post on those sites
//!   search <words>     posts and pages on every site
//!   client <name> <url>...                 make the client (or find it) and give it the sites
//!   report <month> <out dir> <client name> a client's monthly report as HTML and PDF
//!   monthly <client name> set-up <port> <to> | auto | make <month> | round | show | send [again]
//!                       the report made each month, sent to a mail server on this computer's <port>: its schedule on
//!                       the 1st, sending by itself, making one, what the app does every 15 minutes (MONKS_CLOCK_AHEAD),
//!                       what waits, and a person's Review and send
//!   cm-reports <url> | store <url>         Classic Monks' reports; the store and its products
//!   zip <url> <zip file> <plugin|theme>    stage a zip and install it (off) as a job
//!   plugins            which plugin runs each site's connector, and the connector's version
//!   plugin-download <dir>   the WP Sites HQ plugin from its latest release, checksum checked
//!                       (MONKS_PLUGIN_RELEASE points at another releases/latest address)
//!   back-up <url> [folder]  back the site up, or go on with a stopped one, into that folder;
//!                       prints what the app says of it, the time and the memory it needed
//!   check-backup <url>  read the newest backup back
//!   leave-out <all|url> [lists JSON | null]   what backups leave out, of every site or of one; null: it has none of its own
//!   look <url> [lists JSON]  what a backup would have and leave out; then the same with other lists of its own, without
//!                       asking the site
//!   left-out <url> <file>  the first names of what the newest backup left out, and all of them in that file
//!   recovery-key <file> write the recovery key to a new file only this user can read
//!   plan-backups <url> <hour> <days>  back it up every day at that hour, and keep those of so many days
//!   run-schedule <url>  what the app does every 30 seconds, once; prints the backup it made, or that none was due.
//!                       MONKS_CLOCK_AHEAD: this computer's clock, so many hours on
//!   open-folder <folder> <recovery key file> [take]  look at another computer's backup folder, or take it over
//!   restore <url> look | start <everything|files|database> | continue | undo | keep | discard | gained | show
//!                       the newest backup back onto the site, one step of it at a time; prints what the app says of it
//!   restore <url> by-hand <everything|files|database|continue|undo|keep|discard> <site folder> [site|backup|<login file>]
//!                       the same for a site that can't be asked. Puts the restore file into that folder instead of a
//!                       person, agrees to what it finds, and names that database; the login file is JSON with name,
//!                       user, password and host
//! These are for scripts/backup-proof.sh and scripts/restore-proof.sh; those that take a url refuse a site that isn't on 127.0.0.1.
//!
//! This one needs no core and no site, only the backup and its recovery key:
//!   rebuild <folder> <recovery key file> <out>   the newest backup as files and out/db.sql
//!
//! These two need no core of their own, so they also run while the app is open:
//!   approve <studio site path> <approve url>   the person approves on the site's
//!                       own approve page, signed in as the site's admin
//!   socket <method> [params JSON]   call the running core's socket, as an agent does
//!
//! MONKS_FOLDER=<user>:<password> adds the site behind that folder password
//! (connect-oauth, connect-basic; the consent browser sends it too). MONKS_WP=<wp-cli
//! command> makes the login cookie with that instead of `studio wp`.
//!
//! MONKS_KEY_FILE=<file> keeps the master key in that file and leaves the system's keychain
//! alone. For throwaway data folders only.
//!
//! The browser step is played by this program: a login cookie made with
//! `studio wp` (no password is handled), then the site's real consent form,
//! submitted with every tool group, Full access and "This is my WP Sites HQ app
//! (operator)" ticked when shown. Cookies
//! and tokens are never printed.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use monks_core::backup::leave::LeaveOut;
use monks_core::fleet::{Action, Change, Job};
use monks_core::oauth::Tokens;
use monks_core::rules::Rule;
use monks_core::{Core, Options, connect::SiteError, paths, vault};
use reqwest::header::{COOKIE, LOCATION};
use serde_json::json;

type Res<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[tokio::main]
async fn main() -> Res<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "rebuild") {
        return rebuild(&args[1], &args[2], Path::new(&args[3]));
    }
    let home = paths::data_dir()?;
    if std::env::var_os("MONKS_HOME").is_none() {
        return Err("set MONKS_HOME to the data folder to use".into());
    }
    match args.first().map(String::as_str) {
        Some("approve") => return approve(&args[1], &args[2]).await,
        Some("socket") => {
            let params = match args.get(2) {
                Some(p) => serde_json::from_str(p)?,
                None => serde_json::Value::Null,
            };
            match monks_core::ipc::call(&home, &args[1], params).await {
                Ok(v) => println!("{}", serde_json::to_string_pretty(&v)?),
                Err(monks_core::ipc::ClientError::Rpc(e)) => {
                    println!("refused: {} ({})", e.message, e.code)
                }
                Err(e) => println!("failed: {e}"),
            }
            return Ok(());
        }
        _ => {}
    }
    let keychain = match std::env::var("MONKS_KEY_FILE") {
        Ok(file) => Ok(key_file(&home, Path::new(&file))?),
        Err(_) => vault::os_keychain().map_err(|e| e.to_string()),
    };
    if args.first().map(String::as_str) == Some("forget-key") {
        paths::ensure_private_dir(&home)?;
        let account = vault::keychain_account(&home.canonicalize()?);
        let kc = keychain?;
        kc.build(vault::KEYCHAIN_SERVICE, &account, None)?
            .delete_credential()?;
        println!("deleted keychain item {account}");
        return Ok(());
    }
    let mut feeds = monks_core::security::Feeds::default();
    // The plugin repository has no public release yet: a local stand-in serves one.
    if let Ok(url) = std::env::var("MONKS_PLUGIN_RELEASE") {
        feeds.plugin_release = url;
    }
    let core = Core::start(
        &home,
        Options {
            // Only the app itself backs up or makes reports on a schedule.
            headless: args
                .first()
                .is_none_or(|a| a != "run-schedule" && a != "monthly"),
            clock: match std::env::var("MONKS_CLOCK_AHEAD") {
                Ok(hours) => monks_core::rules::Clock::ahead(hours.parse()?),
                Err(_) => Default::default(),
            },
            keychain,
            feeds,
            ..Default::default()
        },
    )
    .await?;
    let arg = |i: usize| args.get(i).map(String::as_str).ok_or("missing argument");
    match arg(0)? {
        "connect-oauth" => {
            let browser = browser(&core, arg(2)?)?;
            report(core.add_site_oauth_folder(arg(1)?, folder(), browser).await)
        }
        "sign-in-again" => {
            let id = site_id(&core, arg(1)?)?;
            let browser = browser(&core, arg(2)?)?;
            report(core.sign_in_again_oauth(id, browser).await)
        }
        "connect-basic" => {
            let password = std::fs::read_to_string(arg(3)?)?;
            report(
                core.add_site_basic_folder(arg(1)?, arg(2)?, password.trim(), folder())
                    .await,
            )
        }
        "plugin-download" => show(&core.save_plugin(Path::new(arg(1)?)).await?),
        "plugins" => {
            for s in core.sites()? {
                let c = &s.capabilities;
                println!(
                    "{:<22} {:?}  plugin {} {}  connector {}  copies {}",
                    s.name,
                    s.mode,
                    c["plugin"]["name"].as_str().unwrap_or("(not named)"),
                    s.cm_version.as_deref().unwrap_or("-"),
                    c["connector"]["version"].as_str().unwrap_or("-"),
                    c["connector"]["hosts"]
                );
            }
            Ok(())
        }
        "list" => {
            list(&core)?;
            Ok(())
        }
        "check" => {
            core.check_all().await;
            list(&core)?;
            Ok(())
        }
        "burst" => {
            let id = site_id(&core, arg(1)?)?;
            expire(&core, id)?;
            let before = core.refreshes.load(Ordering::SeqCst);
            let calls: Vec<_> = (0..20)
                .map(|_| {
                    let core = core.clone();
                    tokio::spawn(
                        async move { core.call_ability(id, "get-hq-status", json!({})).await },
                    )
                })
                .collect();
            let mut ok = 0;
            for c in calls {
                match c.await? {
                    Ok(_) => ok += 1,
                    Err(e) => println!("call failed: {e}"),
                }
            }
            let n = core.refreshes.load(Ordering::SeqCst) - before;
            println!(
                "20 parallel get-hq-status calls with an expired access token: {ok} ok, {n} refresh(es) sent"
            );
            Ok(())
        }
        "corrupt" => {
            let id = site_id(&core, arg(1)?)?;
            {
                let store = core.store.lock().unwrap();
                let name = format!("site:{id}");
                let mut blob: Vec<u8> = store.conn().query_row(
                    "SELECT blob FROM credentials WHERE name = ?1",
                    [&name],
                    |r| r.get(0),
                )?;
                blob[31] ^= 0xff;
                store.conn().execute(
                    "UPDATE credentials SET blob = ?1 WHERE name = ?2",
                    rusqlite::params![blob, name],
                )?;
            }
            println!("damaged the saved secret (one byte flipped)");
            match core.call_ability(id, "get-hq-status", json!({})).await {
                Err(e @ SiteError::SignInAgain) => println!("call: {e}"),
                other => println!("call: unexpected {other:?}"),
            }
            list(&core)?;
            Ok(())
        }
        "back-up" => {
            let id = site_id(&core, local(arg(1)?)?)?;
            // Again after a stop: it is that one already.
            if let Ok(folder) = arg(2)
                && core.backups()?.folder != folder
            {
                std::fs::create_dir_all(folder)?;
                core.set_backup_folder(Path::new(folder))?;
            }
            let began = std::time::Instant::now();
            let run = core.back_up(id)?;
            // The proof kills it from here on.
            println!("began");
            wait_for_backup(&core, run, began).await
        }
        "check-backup" => {
            let id = site_id(&core, local(arg(1)?)?)?;
            let newest = *core.backup_ids(id)?.first().ok_or("no backup")?;
            let began = std::time::Instant::now();
            core.check_backup(newest)?;
            wait_for_backup(&core, newest, began).await
        }
        "leave-out" => {
            let lists = args
                .get(2)
                .map(|l| serde_json::from_str::<Option<LeaveOut>>(l));
            let lists = lists.transpose()?;
            let kept = match (arg(1)?, lists) {
                ("all", None) => core.backups()?.leave_out,
                ("all", Some(l)) => core.set_leave_out(&l.unwrap_or_default())?,
                (url, l) => {
                    let id = site_id(&core, local(url)?)?;
                    core.set_leave_out_of(id, l.ok_or("which lists?")?.as_ref())?
                }
            };
            println!("{}", json!(kept));
            Ok(())
        }
        "look" => {
            let id = site_id(&core, local(arg(1)?)?)?;
            println!("{}", json!(core.look_at_backup(id).await?));
            if let Some(lists) = args.get(2) {
                core.set_leave_out_of(id, Some(&serde_json::from_str(lists)?))?;
                println!("{}", json!(core.look_again(id)?));
            }
            Ok(())
        }
        "left-out" => {
            let id = site_id(&core, local(arg(1)?)?)?;
            let newest = *core.backup_ids(id)?.first().ok_or("no backup")?;
            core.save_left_out(newest, false, Path::new(arg(2)?))?;
            println!("{}", json!(core.left_out_of_backup(newest, 0, false)?));
            Ok(())
        }
        "restore" if arg(2)? == "by-hand" => by_hand(&core, &home, &args).await,
        "restore" => {
            use monks_core::backup::{Restore, What};
            let id = site_id(&core, local(arg(1)?)?)?;
            let backup = || -> Res<i64> { Ok(*core.backup_ids(id)?.first().ok_or("no backup")?) };
            let newest = || -> Res<Restore> {
                let mut all = core.restores()?.into_iter();
                Ok(all.find(|r| r.site_id == id).ok_or("no restore")?)
            };
            let line = |v: serde_json::Value| {
                println!("{v}");
                Ok(())
            };
            let began = std::time::Instant::now();
            match arg(2)? {
                "look" => return line(json!(core.look_at_restore(backup()?).await?)),
                "undo-look" => {
                    let id = newest()?.id;
                    let look = core.look_at_undo(id).await?;
                    let changed = core.look_at_undo_files(id, look.since).await.ok();
                    return line(json!({ "gained": look.gained, "changed": changed }));
                }
                "show" => return line(json!(newest()?)),
                "start" => {
                    let what: What = serde_json::from_value(json!(arg(3)?))?;
                    let name = core.site(id)?.name;
                    core.start_restore(backup()?, what, false, &name)?;
                }
                "continue" => core.continue_restore(newest()?.id)?,
                "undo" => core.undo_restore(newest()?.id)?,
                "keep" => core.keep_restore(newest()?.id)?,
                "discard" => core.discard_restore(newest()?.id)?,
                other => return Err(format!("restore: unknown {other}").into()),
            }
            // The proof kills it from here on.
            println!("began");
            let mut steps = vec![];
            loop {
                let r = newest()?;
                if steps.last() != Some(&r.step) {
                    steps.push(r.step.clone());
                }
                if r.busy.is_none() {
                    let mut out = json!(r);
                    out["seconds"] = json!((began.elapsed().as_secs_f64() * 10.0).round() / 10.0);
                    out["peak_mb"] = json!(peak_mb());
                    out["steps"] = json!(steps);
                    return line(out);
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }
        "plan-backups" => {
            use monks_core::backup::plan::{Every, Keep, Plan};
            let id = site_id(&core, local(arg(1)?)?)?;
            let keep = Keep {
                days: arg(3)?.parse()?,
                weeks: 0,
                months: 0,
                updates: 1,
            };
            core.set_backup_keep(keep, core.backups_to_go(keep, None)?)?;
            let plan = Plan {
                every: Every::Day,
                hour: arg(2)?.parse()?,
                weekday: 1,
            };
            core.set_backup_plan(id, plan, core.backups_to_go(None, Some(id))?)?;
            println!("{}", json!(core.backups()?.plans));
            Ok(())
        }
        "run-schedule" => {
            local(arg(1)?)?;
            let began = std::time::Instant::now();
            core.run_backup_schedule();
            let Some(run) = core.backups()?.busy.first().map(|b| b.id) else {
                println!("none was due");
                return Ok(());
            };
            wait_for_backup(&core, run, began).await
        }
        "open-folder" => {
            let key = std::fs::read_to_string(arg(2)?)?;
            let seen = core.open_backup_folder(Path::new(arg(1)?), Some(&key))?;
            println!("{}", serde_json::to_string(&seen)?);
            if args.get(3).is_some_and(|a| a == "take") {
                core.take_over_backups()?;
                println!("{}", json!({ "backups": core.backups()?.backups.len() }));
            }
            Ok(())
        }
        "recovery-key" => {
            write_private(Path::new(arg(1)?), core.recovery_key()?.as_bytes())?;
            println!("wrote the recovery key");
            Ok(())
        }
        "remove" => {
            let id = site_id(&core, arg(1)?)?;
            let removed = core.remove_site(id).await?;
            println!(
                "signed out on the site: {}. {}",
                removed.signed_out, removed.message
            );
            Ok(())
        }
        "inventory" => {
            for s in core.sites()? {
                match core.refresh_inventory(s.id).await {
                    Ok(inv) => {
                        let updates = inv.plugins.iter().filter(|p| p.update.is_some()).count();
                        println!(
                            "{}: {} plugins ({} active, {} with an update), {} themes, WordPress update {}, updates known {}",
                            s.name,
                            inv.plugins.len(),
                            inv.plugins.iter().filter(|p| p.active).count(),
                            updates,
                            inv.themes.len(),
                            inv.wordpress_update.as_deref().unwrap_or("none"),
                            inv.updates_known
                        );
                        for p in inv
                            .plugins
                            .iter()
                            .filter(|p| p.id.starts_with("woocommerce/"))
                        {
                            println!(
                                "  {} {} active {} update {}",
                                p.id,
                                p.version,
                                p.active,
                                p.update.as_deref().unwrap_or("none")
                            );
                        }
                    }
                    Err(e) => println!("{}: not read: {e}", s.name),
                }
            }
            Ok(())
        }
        "update-plugin" => {
            let plugin = arg(1)?.to_string();
            let mut changes = Vec::new();
            for url in &args[2..] {
                changes.push(Change {
                    site_id: site_id(&core, url)?,
                    action: Action::UpdatePlugin {
                        plugin: plugin.clone(),
                    },
                });
            }
            let job = core
                .start_job(
                    &format!("Update {plugin} on {} sites", changes.len()),
                    changes,
                )
                .await?;
            print_job(&wait(&core, job.id).await?);
            Ok(())
        }
        "check-pages" => {
            let id = site_id(&core, arg(1)?)?;
            show(&core.set_check_pages(id, &args[2..]).await?.not_added)
        }
        "job" => {
            let id = site_id(&core, arg(1)?)?;
            let actions: Vec<Action> = serde_json::from_str(arg(2)?)?;
            let changes = actions
                .into_iter()
                .map(|action| Change {
                    site_id: id,
                    action,
                })
                .collect();
            let job = core.start_job("Live job", changes).await?;
            print_job(&wait(&core, job.id).await?);
            Ok(())
        }
        "pictures" => {
            use base64::Engine;
            let (job, dir) = (arg(1)?.parse()?, Path::new(arg(2)?));
            std::fs::create_dir_all(dir)?;
            for p in core.pictures_of(job)?.into_iter().flat_map(|s| s.pages) {
                println!(
                    "  {}  {:?}  {} areas  {} {}",
                    p.path,
                    p.looks,
                    p.areas.len(),
                    p.note,
                    p.gone
                );
                for (after, which) in [(false, "before"), (true, "after")] {
                    if let Some(data) = core.picture(p.id, after, false) {
                        let data = data.rsplit(',').next().unwrap_or_default();
                        let bytes = base64::engine::general_purpose::STANDARD.decode(data)?;
                        std::fs::write(dir.join(format!("{job}-{}-{which}.png", p.id)), bytes)?;
                    }
                }
            }
            Ok(())
        }
        "rule" => {
            let list = core.rule_add(&Rule {
                id: 0,
                site_id: None,
                kind: arg(1)?.into(),
                package: arg(2)?.into(),
                rule: arg(3)?.into(),
                version: args.get(4).cloned(),
                name: arg(2)?.into(),
                created_at: 0,
            })?;
            println!("{} rules", list.rules.len());
            Ok(())
        }
        "rules-clear" => {
            for r in core.rules_list()?.rules {
                core.rule_remove(r.id)?;
            }
            Ok(())
        }
        "update-wait" => {
            let mut s = core.app_settings()?;
            s.update_wait = arg(1)?.parse()?;
            core.save_app_settings(&s)?;
            Ok(())
        }
        "window" => {
            let mut s = core.app_settings()?;
            s.update_window.on = arg(1)? != "off";
            if s.update_window.on {
                s.update_window.from = arg(1)?.into();
                s.update_window.to = arg(2)?.into();
            }
            core.save_app_settings(&s)?;
            Ok(())
        }
        "queue" => {
            let site_id = site_id(&core, arg(1)?)?;
            let actions: Vec<Action> = serde_json::from_str(arg(2)?)?;
            let changes = actions
                .into_iter()
                .map(|action| Change { site_id, action })
                .collect();
            let job = core.start_job("Queued job", changes).await?;
            for i in &job.items {
                println!(
                    "  {:?}  {}  queued for {:?}",
                    i.state, i.label, i.queued_for
                );
            }
            println!("job {}", job.id);
            Ok(())
        }
        "run-queue" => {
            // What the app does while it runs, only more often.
            let id = arg(1)?.parse()?;
            let start = std::time::Instant::now();
            while core.job(id)?.finished_at.is_none() {
                if start.elapsed().as_secs() > 240 {
                    print_job(&core.job(id)?);
                    return Err("the queue didn't run it in 4 minutes".into());
                }
                core.run_queue();
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            }
            println!("finished after {} s", start.elapsed().as_secs());
            print_job(&core.job(id)?);
            Ok(())
        }
        "changes" => show(
            &core
                .package_changes(arg(1)?, arg(2)?, arg(3)?, arg(4)?)
                .await?,
        ),
        "versions" => {
            let id = site_id(&core, arg(1)?)?;
            let v = core.plugin_versions(id, arg(2)?).await?;
            let list: Vec<&str> = v["versions"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v["version"].as_str())
                .take(8)
                .collect();
            println!(
                "installed {}, newest versions offered: {}",
                v["installed"].as_str().unwrap_or("?"),
                list.join(", ")
            );
            Ok(())
        }
        "rollback" => {
            let id = site_id(&core, arg(1)?)?;
            let job = core
                .start_job(
                    "Roll back",
                    vec![Change {
                        site_id: id,
                        action: Action::RollbackPlugin {
                            plugin: arg(2)?.into(),
                            version: arg(3)?.into(),
                        },
                    }],
                )
                .await?;
            print_job(&wait(&core, job.id).await?);
            Ok(())
        }
        "types" => show(&core.post_types(site_id(&core, arg(1)?)?).await?),
        "posts" => {
            let q = monks_core::content::Query {
                post_type: std::env::args().nth(3).unwrap_or_else(|| "post".into()),
                ..Default::default()
            };
            show(&core.posts(site_id(&core, arg(1)?)?, &q).await?)
        }
        "get" => show(
            &core
                .post(site_id(&core, arg(1)?)?, arg(2)?, arg(3)?.parse()?)
                .await?,
        ),
        "create" => show(
            &core
                .create_post(
                    site_id(&core, arg(1)?)?,
                    arg(2)?,
                    serde_json::from_str(arg(3)?)?,
                )
                .await?,
        ),
        "edit" => show(
            &core
                .edit_post(
                    site_id(&core, arg(1)?)?,
                    arg(2)?,
                    arg(3)?.parse()?,
                    serde_json::from_str(arg(4)?)?,
                )
                .await?,
        ),
        "media" => show(
            &core
                .media(
                    site_id(&core, arg(1)?)?,
                    &serde_json::from_str(args.get(2).map_or("{}", String::as_str))?,
                )
                .await?,
        ),
        "media-upload" => {
            let path = Path::new(arg(2)?);
            let name = path.file_name().ok_or("no file name")?.to_string_lossy();
            let details = serde_json::from_str(args.get(3).map_or("{}", String::as_str))?;
            let stop = std::sync::atomic::AtomicBool::new(false);
            let shown = |done: u64, all: u64| eprintln!("sent {done} of {all} bytes");
            show(
                &core
                    .upload_media(
                        site_id(&core, arg(1)?)?,
                        &name,
                        &std::fs::read(path)?,
                        &details,
                        &shown,
                        &stop,
                    )
                    .await?,
            )
        }
        "media-details" => show(
            &core
                .update_media(
                    site_id(&core, arg(1)?)?,
                    arg(2)?.parse()?,
                    &serde_json::from_str(arg(3)?)?,
                )
                .await?,
        ),
        "media-replace" => {
            let path = Path::new(arg(3)?);
            let name = path.file_name().ok_or("no file name")?.to_string_lossy();
            let stop = std::sync::atomic::AtomicBool::new(false);
            let shown = |done: u64, all: u64| eprintln!("sent {done} of {all} bytes");
            show(
                &core
                    .replace_media(
                        site_id(&core, arg(1)?)?,
                        arg(2)?.parse()?,
                        &name,
                        &std::fs::read(path)?,
                        args.get(4).is_some_and(|k| k == "keep"),
                        &shown,
                        &stop,
                    )
                    .await?,
            )
        }
        "media-restore" => show(
            &core
                .restore_replaced_media(site_id(&core, arg(1)?)?, arg(2)?.parse()?)
                .await?,
        ),
        "acf" => show(
            &core
                .acf_fields(site_id(&core, arg(1)?)?, arg(2)?.parse()?)
                .await?,
        ),
        "acf-save" => show(
            &core
                .save_acf(
                    site_id(&core, arg(1)?)?,
                    arg(2)?.parse()?,
                    serde_json::from_str(arg(3)?)?,
                )
                .await?,
        ),
        "import" => show(
            &core
                .import_media(site_id(&core, arg(1)?)?, arg(2)?, arg(3)?)
                .await?,
        ),
        "users" => show(
            &core
                .users(
                    site_id(&core, arg(1)?)?,
                    args.get(2).map_or("", String::as_str),
                    1,
                )
                .await?,
        ),
        "add-user" => show(
            &core
                .create_user(site_id(&core, arg(1)?)?, serde_json::from_str(arg(2)?)?)
                .await?,
        ),
        "set-role" => {
            core.set_role(site_id(&core, arg(1)?)?, arg(2)?.parse()?, arg(3)?)
                .await?;
            println!("role set");
            Ok(())
        }
        "delete-user" => {
            core.delete_user(site_id(&core, arg(1)?)?, arg(2)?.parse()?, arg(3)?.parse()?)
                .await?;
            println!("deleted");
            Ok(())
        }
        "reset" => {
            let to = core
                .send_password_reset(site_id(&core, arg(1)?)?, arg(2)?.parse()?)
                .await?;
            println!("reset email sent to {to}");
            Ok(())
        }
        "comments" => show(
            &core
                .comments(
                    site_id(&core, arg(1)?)?,
                    args.get(2).map_or("pending", String::as_str),
                )
                .await?,
        ),
        "moderate" => {
            core.moderate(site_id(&core, arg(1)?)?, arg(2)?.parse()?, arg(3)?)
                .await?;
            println!("{} done", arg(3)?);
            Ok(())
        }
        "reply" => {
            core.reply(
                site_id(&core, arg(1)?)?,
                arg(2)?.parse()?,
                arg(3)?.parse()?,
                arg(4)?,
            )
            .await?;
            println!("replied");
            Ok(())
        }
        "login-check" => login_check(&core, arg(1)?).await,
        "agent-access" => {
            let id = site_id(&core, arg(1)?)?;
            let s = core
                .add_agent_access(id, browser_as(&core, arg(2)?, false)?)
                .await?;
            println!("{}: AI agent access {}", s.name, s.agent_access);
            Ok(())
        }
        "agent-access-off" => {
            let s = core.remove_agent_access(site_id(&core, arg(1)?)?).await?;
            println!("{}: AI agent access {}", s.name, s.agent_access);
            Ok(())
        }
        "plans" => show(&core.waiting_plans()?),
        "confirm-plan" => {
            let job = core.confirm_plan(arg(1)?.parse()?).await?;
            print_job(&wait(&core, job.id).await?);
            Ok(())
        }
        "decline-plan" => {
            let job = core.decline_plan(arg(1)?.parse()?)?;
            println!("declined \"{}\"", job.title);
            Ok(())
        }
        "security" => {
            match args.get(1) {
                Some(url) => drop(core.scan_security(site_id(&core, url)?).await?),
                None => core.scan_all_security(false).await,
            }
            for r in core.security_reports()? {
                let name = core.site(r.site_id)?.name;
                println!(
                    "{name}: {} vulnerabilities, {} abandoned, checksums {}",
                    r.vulnerabilities.len(),
                    r.abandoned.len(),
                    r.checksums
                        .as_ref()
                        .map_or("not compared".into(), |c| format!(
                            "{} compared, {} differ, {} not verifiable",
                            c.checked,
                            c.changed.len(),
                            c.not_verifiable.len()
                        ))
                );
                for v in &r.vulnerabilities {
                    println!(
                        "  {} {} {}: {} ({}; fixed in {})",
                        v.kind,
                        v.name,
                        v.installed,
                        v.title,
                        v.severity.as_deref().unwrap_or("not rated"),
                        v.fixed_in.as_deref().unwrap_or("no fix yet")
                    );
                }
                for a in &r.abandoned {
                    println!(
                        "  abandoned {} {}: closed {} last release {:?}",
                        a.name, a.version, a.closed, a.last_updated
                    );
                }
                for c in r.checksums.iter().flat_map(|c| &c.changed) {
                    println!(
                        "  differs {}: {:?} {:?} {:?}",
                        c.name, c.modified, c.missing, c.added
                    );
                }
                for n in &r.notes {
                    println!("  note: {n}");
                }
            }
            Ok(())
        }
        "monitors" => {
            core.check_monitors(true).await;
            for m in core.monitors()? {
                println!(
                    "{}: up {:?} status {} in {} ms, uptime 24h {:?}, certificate expires {:?}, domain {:?} expires {:?} {}",
                    core.site(m.site_id)?.name,
                    m.up,
                    m.status,
                    m.ms,
                    m.uptime_day,
                    m.cert_expires,
                    m.domain,
                    m.domain_expires,
                    m.domain_note
                );
            }
            Ok(())
        }
        "pagespeed" => show(&core.run_pagespeed(site_id(&core, arg(1)?)?).await?),
        "log" => {
            for e in core.activity_log(None)?.iter().rev() {
                println!(
                    "  #{:<4} {:<16} {:<20} {:<9} {}{}",
                    e.id,
                    format!("{:?}", e.actor),
                    if e.site_name.is_empty() {
                        "-"
                    } else {
                        &e.site_name
                    },
                    format!("{:?}", e.outcome),
                    e.what,
                    if e.detail.is_empty() {
                        String::new()
                    } else {
                        format!("  ({})", e.detail)
                    }
                );
            }
            Ok(())
        }
        "agent" => {
            match core.agent_call(arg(1)?, arg(2)?, json!({})).await {
                Ok(_) => println!("agent call ran"),
                Err(e) => println!("agent call refused: {e}"),
            }
            Ok(())
        }
        "features" => {
            let word = args.get(2).map_or("", String::as_str);
            let c = core.controls(site_id(&core, arg(1)?)?).await?;
            for (tab, card) in c.tabs.iter().flat_map(|t| {
                t.subtabs
                    .iter()
                    .flat_map(move |s| s.cards.iter().map(move |c| (t, c)))
            }) {
                for t in card.toggles.iter().filter(|t| t.name.contains(word)) {
                    println!(
                        "{} / {}: {} ({}){}",
                        tab.label,
                        t.label,
                        if t.on { "on" } else { "off" },
                        t.name,
                        if t.locked { ", locked" } else { "" }
                    );
                }
            }
            Ok(())
        }
        "set-feature" => {
            let undo = core
                .set_feature(site_id(&core, arg(1)?)?, arg(2)?, arg(3)? == "on")
                .await?;
            println!("set {} {}; undo row {:?}", arg(2)?, arg(3)?, undo);
            Ok(())
        }
        "undo" => {
            core.undo(site_id(&core, arg(1)?)?, arg(2)?.parse()?)
                .await?;
            println!("undone");
            Ok(())
        }
        "activity" => show(&core.activity(site_id(&core, arg(1)?)?, 1).await?),
        "ability" => {
            let args: serde_json::Value =
                serde_json::from_str(args.get(3).map_or("{}", String::as_str))?;
            show(
                &core
                    .call_ability(site_id(&core, arg(1)?)?, arg(2)?, args)
                    .await?,
            )
        }
        "site-tools" => site_tools(&core, site_id(&core, arg(1)?)?, &args[2..]).await,
        "approvals" => show(&core.approvals(site_id(&core, arg(1)?)?).await?),
        "settings" => show(&core.controls(site_id(&core, arg(1)?)?).await?),
        "publish" => {
            let body = std::fs::read_to_string(arg(2)?)?;
            let action = Action::PublishPost {
                post_type: "post".into(),
                title: arg(1)?.into(),
                body,
                status: "publish".into(),
                date: None,
                terms: Default::default(),
            };
            let mut changes = Vec::new();
            for url in &args[3..] {
                changes.push(Change {
                    site_id: site_id(&core, url)?,
                    action: action.clone(),
                });
            }
            let job = core
                .start_job(
                    &format!("Publish {} on {} sites", arg(1)?, changes.len()),
                    changes,
                )
                .await?;
            print_job(&wait(&core, job.id).await?);
            Ok(())
        }
        "search" => show(&core.search_content(arg(1)?).await?),
        "client" => {
            let name = arg(1)?;
            let c = match core
                .clients()?
                .into_iter()
                .find(|c| c.name.eq_ignore_ascii_case(name))
            {
                Some(c) => c,
                None => core.save_client(&monks_core::business::Client {
                    id: 0,
                    name: name.into(),
                    email: String::new(),
                    notes: String::new(),
                })?,
            };
            for url in &args[2..] {
                core.set_site_client(site_id(&core, url)?, Some(c.id))?;
            }
            println!(
                "client {} has {} sites",
                c.name,
                core.sites()?
                    .iter()
                    .filter(|s| s.client_id == Some(c.id))
                    .count()
            );
            Ok(())
        }
        "report" => {
            let name = arg(3)?;
            let c = core
                .clients()?
                .into_iter()
                .find(|c| c.name.eq_ignore_ascii_case(name))
                .ok_or("no such client")?;
            let ask = monks_core::report::ReportAsk {
                client_id: Some(c.id),
                month: arg(1)?.into(),
                // As the window names it.
                zone: monks_core::report::system_zone().unwrap_or_default(),
                ..Default::default()
            };
            let o = core
                .report_open(&ask, None, |id, what| eprintln!("site {id}: {what}"))
                .await?;
            let r = core.report_save(&o, &o.choices, &o.branding, Path::new(arg(2)?))?;
            println!(
                "sites {}\nhtml {}\npdf {}\nmissing {:?}",
                o.facts.sites.len(),
                r.html,
                r.pdf,
                monks_report::words::misses(&o.facts)
            );
            Ok(())
        }
        "monthly" => monthly(&core, &args[1..]).await,
        "cm-reports" => show(&core.cm_reports(site_id(&core, arg(1)?)?, 30).await?),
        "store" => {
            let id = site_id(&core, arg(1)?)?;
            show(&core.store_overview(id, 30, None).await?)?;
            show(&core.products(id, &Default::default()).await?)
        }
        "zip" => {
            let file = Path::new(arg(2)?);
            let name = file
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or("bad file name")?;
            let staged = core.stage_zip(name, &std::fs::read(file)?)?;
            let change = Change {
                site_id: site_id(&core, arg(1)?)?,
                action: Action::InstallZip {
                    file: staged.file,
                    name: name.into(),
                    kind: arg(3)?.into(),
                    activate: false,
                    overwrite: false,
                },
            };
            let job = core
                .start_job(&format!("Install {name}"), vec![change])
                .await?;
            print_job(&wait(&core, job.id).await?);
            Ok(())
        }
        other => Err(format!("unknown command {other}").into()),
    }
}

/// Use a login link as a browser would, with no cookies of its own: a GET only
/// shows the form, the POST signs in, the dashboard says who, a second use fails.
async fn login_check(core: &Core, url: &str) -> Res<()> {
    let link = core.login_link(site_id(core, url)?).await?;
    let parsed = reqwest::Url::parse(&link)?;
    println!(
        "link: {}://{}{} (single-use token not shown)",
        parsed.scheme(),
        parsed.host_str().unwrap_or_default(),
        parsed.path()
    );
    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let get = http.get(&link).send().await?;
    // Every WordPress auth cookie the answer sets, as one Cookie header.
    let signed = |r: &reqwest::Response| {
        let all: Vec<String> = r
            .headers()
            .get_all(reqwest::header::SET_COOKIE)
            .iter()
            .filter_map(|c| c.to_str().ok())
            .filter(|c| c.starts_with("wordpress_") && !c.contains("=deleted"))
            .map(|c| c.split(';').next().unwrap_or_default().to_string())
            .collect();
        all.iter()
            .any(|c| c.starts_with("wordpress_logged_in_"))
            .then(|| all.join("; "))
    };
    println!(
        "GET: {} {}",
        get.status(),
        if signed(&get).is_some() {
            "signed in (wrong)"
        } else {
            "only the form, not signed in"
        }
    );
    let referrer = get
        .headers()
        .get("referrer-policy")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("none")
        .to_string();
    let token = parsed
        .query_pairs()
        .find(|(k, _)| k == "token")
        .map(|(_, v)| v.into_owned())
        .ok_or("no token")?;
    let post = http
        .post(&link)
        .form(&[("token", token.as_str())])
        .send()
        .await?;
    let to = post
        .headers()
        .get(LOCATION)
        .and_then(|l| l.to_str().ok())
        .unwrap_or_default()
        .to_string();
    let cookie = signed(&post).ok_or("the POST didn't sign in")?;
    println!(
        "POST: {} to {to} (Referrer-Policy: {referrer})",
        post.status()
    );
    let profile = http
        .get(absolute(&link, "/wp-admin/profile.php")?)
        .header(COOKIE, &cookie)
        .send()
        .await?
        .text()
        .await?;
    let login = profile
        .split("id=\"user_login\"")
        .nth(1)
        .and_then(|rest| attr(rest, "value"))
        .unwrap_or_else(|| "nobody".into());
    println!("dashboard profile says: signed in as {login}");
    let again = http
        .post(&link)
        .form(&[("token", token.as_str())])
        .send()
        .await?;
    println!(
        "second use: {} {}",
        again.status(),
        if signed(&again).is_some() {
            "signed in again (wrong)"
        } else {
            "refused"
        }
    );
    Ok(())
}

fn show(v: &impl serde::Serialize) -> Res<()> {
    println!("{}", serde_json::to_string_pretty(v)?);
    Ok(())
}

async fn wait(core: &Core, job: i64) -> Res<Job> {
    for _ in 0..600 {
        let j = core.job(job)?;
        if j.finished_at.is_some() {
            return Ok(j);
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    Err("the job didn't finish in 5 minutes".into())
}

fn print_job(job: &Job) {
    println!(
        "job {} \"{}\": {} changes",
        job.id,
        job.title,
        job.items.len()
    );
    for i in &job.items {
        println!(
            "  {:?}  {}, {}  {} -> {}  ({})",
            i.state,
            i.site_name,
            i.label,
            i.from_version.as_deref().unwrap_or("?"),
            i.to_version.as_deref().unwrap_or("?"),
            i.message
        );
    }
}

/// Plays the person in the browser: signed in as the site's admin, ticks operator.
fn browser(core: &Arc<Core>, wp_path: &str) -> Res<impl FnOnce(&str) -> std::io::Result<()>> {
    browser_as(core, wp_path, true)
}

/// The same, ticking "operator" or (for AI agents' connection) leaving it unticked.
fn browser_as(
    core: &Arc<Core>,
    wp_path: &str,
    operator: bool,
) -> Res<impl FnOnce(&str) -> std::io::Result<()> + use<>> {
    let cookie = login_cookie(wp_path)?;
    let c = core.clone();
    Ok(move |auth_url: &str| {
        let auth_url = auth_url.to_string();
        tokio::spawn(async move {
            if let Err(e) = consent(&auth_url, &cookie, operator).await {
                eprintln!("consent failed: {e}");
                c.cancel_sign_in();
            }
        });
        Ok(())
    })
}

fn report(r: Result<monks_core::sites::Site, SiteError>) -> Res<()> {
    match r {
        Ok(s) => {
            println!(
                "added {} ({}): {:?}, WordPress {}, Classic Monks {}, operator {}, degraded {}, {} abilities, health {:?} ({})",
                s.name,
                s.url,
                s.mode,
                s.wp_version.as_deref().unwrap_or("?"),
                s.cm_version.as_deref().unwrap_or("-"),
                s.capabilities["operator"],
                s.capabilities["degraded"],
                s.capabilities["abilities"].as_array().map_or(0, Vec::len),
                s.health,
                s.health_detail
            );
            Ok(())
        }
        Err(e) => {
            println!("refused: {e}");
            Ok(())
        }
    }
}

fn list(core: &Core) -> Res<()> {
    for s in core.sites()? {
        println!(
            "{:<22} {:<38} {:<13} WP {:<6} health {:<8} {}{}",
            s.name,
            s.url,
            format!("{:?}", s.mode),
            s.wp_version.as_deref().unwrap_or("?"),
            format!("{:?}", s.health),
            s.health_detail,
            if s.sign_in_again {
                "  [Sign in again]"
            } else {
                ""
            }
        );
    }
    Ok(())
}

/// MONKS_FOLDER as user and password.
fn folder() -> Option<monks_core::connect::AppPassword> {
    let f = std::env::var("MONKS_FOLDER").ok()?;
    let (username, password) = f.split_once(':')?;
    Some(monks_core::connect::AppPassword {
        username: username.into(),
        password: password.into(),
    })
}

fn site_id(core: &Core, url: &str) -> Res<i64> {
    let url = url.trim_end_matches('/');
    core.sites()?
        .into_iter()
        .find(|s| s.url == url)
        .map(|s| s.id)
        .ok_or_else(|| format!("{url} is not added").into())
}

/// Rewrite the saved grant with an expiry in the past (the vault API, so the
/// record stays sealed).
fn expire(core: &Arc<Core>, id: i64) -> Res<()> {
    let kc = vault::os_keychain()?;
    let v = vault::Vault::new(&vault::load_or_create_master_key(&*kc, &core.home)?);
    let store = core.store.lock().unwrap();
    let name = format!("site:{id}");
    let bytes = v.get(store.conn(), &name)?.ok_or("no secret")?;
    let mut t: Tokens = serde_json::from_slice(&bytes)?;
    t.expires_at = 0;
    v.put(store.conn(), &name, &serde_json::to_vec(&t)?)?;
    println!("access token marked expired");
    Ok(())
}

/// A WordPress login cookie for the site's first administrator, made by WP-CLI.
fn login_cookie(wp_path: &str) -> Res<String> {
    let php = r#"$u = get_users( array( 'role' => 'administrator', 'number' => 1, 'orderby' => 'ID' ) )[0];
$exp = time() + 900;
$t = WP_Session_Tokens::get_instance( $u->ID )->create( $exp );
echo "\n", SECURE_AUTH_COOKIE, '=', wp_generate_auth_cookie( $u->ID, $exp, 'secure_auth', $t ), "\n";
echo AUTH_COOKIE, '=', wp_generate_auth_cookie( $u->ID, $exp, 'auth', $t ), "\n";
echo LOGGED_IN_COOKIE, '=', wp_generate_auth_cookie( $u->ID, $exp, 'logged_in', $t ), "\n";"#;
    // WP-CLI itself takes only --path=<dir>; `studio wp` takes --path <dir>.
    let (wp, path) = match std::env::var("MONKS_WP") {
        Ok(wp) => (wp, vec![format!("--path={wp_path}")]),
        Err(_) => ("studio wp".into(), vec!["--path".into(), wp_path.into()]),
    };
    let mut wp = wp.split_whitespace();
    let out = std::process::Command::new(wp.next().ok_or("MONKS_WP is empty")?)
        .args(wp)
        .args(path)
        .args(["eval", php])
        .output()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let cookies: Vec<&str> = text
        .lines()
        .filter(|l| l.starts_with("wordpress_"))
        .collect();
    // secure_auth for https, auth for http, and logged_in.
    if cookies.len() != 3 {
        return Err(format!("no login cookie from {}", Path::new(wp_path).display()).into());
    }
    Ok(cookies.join("; "))
}

/// Load the consent page as the signed-in admin, tick every tool group and
/// operator, press Connect,
/// then follow the redirect back to the app's loopback.
async fn consent(auth_url: &str, cookie: &str, tick_operator: bool) -> Res<()> {
    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    // The browser's own folder password prompt, answered.
    let behind = |rb: reqwest::RequestBuilder| match folder() {
        Some(f) => rb.basic_auth(f.username, Some(f.password)),
        None => rb,
    };
    let mut url = auth_url.to_string();
    let page = loop {
        let r = behind(http.get(&url)).header(COOKIE, cookie).send().await?;
        if !r.status().is_success() && !r.status().is_redirection() {
            return Err(
                format!("consent page answered {}: {}", r.status(), r.text().await?).into(),
            );
        }
        match r.headers().get(LOCATION) {
            Some(l) => url = absolute(&url, l.to_str()?)?,
            None => break r.text().await?,
        }
    };
    let shown = page.contains("name=\"operator\"");
    let operator = shown && tick_operator;
    if operator {
        println!("consent page: shows \"This is my WP Sites HQ app (operator)\"; ticking it");
    } else if shown {
        println!(
            "consent page: shows \"This is my WP Sites HQ app (operator)\"; leaving it unticked"
        );
    } else {
        println!("consent page: no operator checkbox (this Classic Monks predates it)");
    }
    let action =
        attr(&page[page.find("<form").ok_or("no form")?..], "action").ok_or("no form action")?;
    let fields = inputs(&page);
    let mut form: Vec<(String, String)> = fields
        .iter()
        .filter(|(t, _, _)| t == "hidden")
        .map(|(_, n, v)| (n.clone(), v.clone()))
        .collect();
    // Like a person who wants everything: every tool group and the widest access.
    let groups: Vec<_> = fields
        .iter()
        .filter(|(t, n, _)| t == "checkbox" && n == "toolsets[]")
        .map(|(_, n, v)| (n.clone(), v.clone()))
        .collect();
    println!("consent page: ticking all {} tool groups", groups.len());
    form.extend(groups);
    if fields
        .iter()
        .any(|(t, n, v)| t == "radio" && n == "scope" && v == "full")
    {
        form.push(("scope".into(), "full".into()));
    }
    if operator {
        form.push(("operator".into(), "1".into()));
    }
    form.push(("decision".into(), "approve".into()));
    let r = behind(http.post(absolute(&url, &action)?))
        .header(COOKIE, cookie)
        .form(&form)
        .send()
        .await?;
    let back = r
        .headers()
        .get(LOCATION)
        .ok_or_else(|| format!("consent answered {} without a redirect", r.status()))?
        .to_str()?
        .to_string();
    // Back to the app, without the site's cookie.
    reqwest::get(back).await?;
    Ok(())
}

/// The person opens the site's approve page, signed in as the admin, and presses Approve.
async fn approve(wp_path: &str, approve_url: &str) -> Res<()> {
    let cookie = login_cookie(wp_path)?;
    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let page = http
        .get(approve_url)
        .header(COOKIE, &cookie)
        .send()
        .await?
        .text()
        .await?;
    let at = page
        .find("value=\"cm_ai_decide\"")
        .ok_or("the approve page has no decision form (already decided, or expired?)")?;
    let start = page[..at].rfind("<form").ok_or("no form")?;
    let form_html = &page[start..start + page[start..].find("</form>").ok_or("no form end")?];
    let action = attr(form_html, "action").ok_or("no form action")?;
    let mut form: Vec<(String, String)> = inputs(form_html)
        .into_iter()
        .filter(|(t, _, _)| t == "hidden")
        .map(|(_, n, v)| (n, v))
        .collect();
    let what = page
        .find("cm-ai-approve__json")
        .map(|i| &page[i..])
        .and_then(|p| p.find('>').map(|j| &p[j + 1..]))
        .and_then(|p| p.find("</pre>").map(|k| unescape(&p[..k])))
        .unwrap_or_default();
    println!(
        "approve page: asks to approve {}",
        what.split_whitespace().collect::<Vec<_>>().join(" ")
    );
    form.push(("decision".into(), "approve".into()));
    let r = http
        .post(absolute(approve_url, &action)?)
        .header(COOKIE, &cookie)
        .form(&form)
        .send()
        .await?;
    println!(
        "approve page: pressed Approve, the site answered {}",
        r.status()
    );
    Ok(())
}

fn absolute(base: &str, href: &str) -> Res<String> {
    Ok(reqwest::Url::parse(base)?.join(&unescape(href))?.into())
}

fn unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let tag = &tag[..tag.find('>')?];
    let start = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    let end = start + tag[start..].find('"')?;
    Some(unescape(&tag[start..end]))
}

/// (type, name, value) of every `<input>`.
fn inputs(html: &str) -> Vec<(String, String, String)> {
    html.match_indices("<input")
        .filter_map(|(i, _)| {
            let tag = &html[i..];
            Some((
                attr(tag, "type")?,
                attr(tag, "name")?,
                attr(tag, "value").unwrap_or_default(),
            ))
        })
        .collect()
}

/// A site that is certainly on this computer: the backup steps run on nothing else.
fn local(url: &str) -> Res<&str> {
    let host = reqwest::Url::parse(url)?.host_str().map(str::to_owned);
    match host.as_deref() {
        Some("127.0.0.1" | "localhost" | "[::1]") => Ok(url),
        _ => Err(format!("{url} is not on this computer").into()),
    }
}

/// A new file only this user can read.
fn write_private(path: &Path, bytes: &[u8]) -> Res<()> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    Ok(std::io::Write::write_all(&mut o.open(path)?, bytes)?)
}

/// A keychain in memory with this folder's master key from a file, made on first use.
fn key_file(home: &Path, file: &Path) -> Res<Arc<keyring_core::CredentialStore>> {
    paths::ensure_private_dir(home)?;
    let store: Arc<keyring_core::CredentialStore> = keyring_core::mock::Store::new()?;
    let home = home.canonicalize()?;
    let entry = store.build(
        vault::KEYCHAIN_SERVICE,
        &vault::keychain_account(&home),
        None,
    )?;
    if file.exists() {
        entry.set_secret(&std::fs::read(file)?)?;
    } else {
        vault::load_or_create_master_key(&*store, &home)?;
        write_private(file, &entry.get_secret()?)?;
    }
    Ok(store)
}

/// The most memory this process has had, as Linux says it; elsewhere it stays 0.
fn peak_mb() -> u64 {
    let peak = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let peak = peak.lines().find_map(|l| l.strip_prefix("VmHWM:"));
    let peak = peak.and_then(|l| l.split_whitespace().next()?.parse::<u64>().ok());
    peak.unwrap_or(0) / 1024
}

/// Wait for a backup or a check to end and print it as one line of JSON.
async fn wait_for_backup(core: &Arc<Core>, id: i64, began: std::time::Instant) -> Res<()> {
    loop {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let all = core.backups()?;
        if all.busy.iter().any(|b| b.id == id) {
            continue;
        }
        let b = all
            .backups
            .iter()
            .find(|b| b.id == id)
            .ok_or("no such backup")?;
        let mut out = serde_json::to_value(b)?;
        out["seconds"] = json!((began.elapsed().as_secs_f64() * 10.0).round() / 10.0);
        out["peak_mb"] = json!(peak_mb());
        out["on_disk"] = json!(all.used.get(&b.folder));
        println!("{out}");
        return Ok(());
    }
}

/// A restore through a file. This plays the person: it uploads the file, agrees, and types the password.
async fn by_hand(core: &Arc<Core>, home: &Path, args: &[String]) -> Res<()> {
    use monks_core::backup::Typed;
    let arg = |i: usize| args.get(i).map(String::as_str).ok_or("missing argument");
    let (url, what, folder) = (local(arg(1)?)?, arg(3)?, Path::new(arg(4)?));
    let which = args.get(5).filter(|w| matches!(&***w, "site" | "backup"));
    let login = args.get(5).filter(|_| which.is_none());
    let login: Option<serde_json::Value> = login
        .map(|f| -> Res<_> { Ok(serde_json::from_slice(&std::fs::read(f)?)?) })
        .transpose()?;
    let of = |k: &str| {
        login
            .as_ref()
            .and_then(|l| l[k].as_str())
            .unwrap_or_default()
            .to_owned()
    };
    let typed = || {
        login
            .is_some()
            .then(|| Typed::new(of("name"), of("user"), of("password"), of("host")))
    };
    let same = |other: &str| other.trim_end_matches('/') == url.trim_end_matches('/');
    let newest = || -> Res<_> {
        let mut all = core.restores()?.into_iter();
        Ok(all.find(|r| same(&r.site_url)).ok_or("no restore")?)
    };
    let began = std::time::Instant::now();
    match what {
        "continue" | "undo" | "keep" | "discard" => {
            let r = newest()?;
            // One that waits is gone on with by answering it.
            match what {
                "continue" if r.state == "waiting" => {}
                "continue" => core.continue_restore(r.id)?,
                "undo" => core.undo_restore(r.id)?,
                "keep" => core.keep_restore(r.id)?,
                _ => core.discard_restore(r.id)?,
            }
        }
        _ => {
            let all = core.backups()?.backups.into_iter();
            let b = all
                .filter(|b| b.state == "complete" && same(&b.site_url))
                .max_by_key(|b| b.id);
            let b = b.ok_or("no backup")?;
            let look = json!(core.look_at_restore(b.id).await?);
            println!(
                "{}",
                json!({ "by_hand": look["by_hand"], "reason": look["reason"], "network": look["network"], "left_out": look["left_out"] })
            );
            let what = serde_json::from_value(json!(what))?;
            core.start_restore_by_hand(b.id, what, false, &b.site_name)
                .await?;
        }
    }
    // The proof kills it from here on.
    println!("began");
    let (mut steps, mut uploads, mut logins) = (vec![], 0, 0);
    let r = loop {
        let r = newest()?;
        if steps.last() != Some(&r.step) {
            steps.push(r.step.clone());
        }
        if r.busy.is_some() {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            continue;
        }
        match (&*r.state, &*r.waits) {
            ("waiting", "upload") if uploads < 2 => {
                uploads += 1;
                // Saved here and uploaded from here: the app deletes the copy it saved.
                let saved = home.join("saved");
                std::fs::create_dir_all(&saved)?;
                let file = core.new_restore_file(r.id)?;
                core.save_restore_file(r.id, &file, &saved)?;
                std::fs::copy(saved.join(&file.name), folder.join(&file.name))?;
                core.restore_uploaded(r.id)?;
            }
            ("waiting", "confirm") => {
                let look = core.look_at_hand(r.id, which.cloned(), typed()).await?;
                println!("{}", json!(look));
                let Some(d) = look.database else { break r };
                core.confirm_restore(r.id, &d.name, &d.host)?;
            }
            ("waiting", "login") if login.is_some() && logins < 2 => {
                logins += 1;
                core.restore_password(r.id, of("password"))?;
            }
            _ => break r,
        }
    };
    let mut out = json!(r);
    out["seconds"] = json!((began.elapsed().as_secs_f64() * 10.0).round() / 10.0);
    out["peak_mb"] = json!(peak_mb());
    out["steps"] = json!(steps);
    out["uploads"] = json!(uploads);
    println!("{out}");
    Ok(())
}

/// Files and database of the newest backup in a folder, from the folder and the recovery key alone.
fn rebuild(folder: &str, key: &str, out: &Path) -> Res<()> {
    use monks_core::backup::{keys::BackupKey, keys::Kind, store::SiteStore};
    use std::io::Write;
    let key = Arc::new(BackupKey::from_recovery(&std::fs::read_to_string(key)?)?);
    let site = std::fs::read_dir(folder)?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.join("about.json").is_file())
        .ok_or("no site in that folder")?;
    let mut store = SiteStore::look(&site, key)?;
    // The last one written: the proof makes some with the clock ahead, so their own dates don't say.
    let newest = std::fs::read_dir(site.join("backups"))?
        .flatten()
        .filter_map(|f| {
            let name = f.file_name().to_string_lossy().into_owned();
            let name = name.strip_suffix(".list")?.to_owned();
            Some((f.metadata().ok()?.modified().ok()?, name))
        })
        .max()
        .ok_or("no whole backup in that folder")?;
    let list = store.read_list(&newest.1)?;
    // The site's own names, checked: nothing may be written outside `out`.
    let place = |root: &str, path: &str| -> Res<std::path::PathBuf> {
        #[cfg(unix)]
        let path: std::path::PathBuf = {
            use base64::Engine;
            let bytes = match path.strip_prefix("b64:") {
                Some(b) => base64::engine::general_purpose::STANDARD.decode(b)?,
                None => path.as_bytes().to_vec(),
            };
            <std::ffi::OsString as std::os::unix::ffi::OsStringExt>::from_vec(bytes).into()
        };
        #[cfg(not(unix))]
        let path = std::path::PathBuf::from(path);
        let path = Path::new(root).join(path);
        if path
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            return Err(format!("a name that leads elsewhere: {}", path.display()).into());
        }
        Ok(out.join(path))
    };
    std::fs::create_dir_all(out)?;
    let mut sql = std::io::BufWriter::new(std::fs::File::create(out.join("db.sql"))?);
    for s in list.database["session"].as_array().into_iter().flatten() {
        writeln!(sql, "{};", s.as_str().unwrap_or_default())?;
    }
    for t in &list.tables {
        writeln!(sql, "{};", t.structure)?;
        for p in &t.pieces {
            sql.write_all(&store.piece(&list.packs, Kind::Rows, p)?)?;
        }
    }
    sql.flush()?;
    for f in &list.folders {
        std::fs::create_dir_all(place(&f.root, &f.path)?)?;
    }
    for f in &list.files {
        let to = place(&f.root, &f.path)?;
        std::fs::create_dir_all(to.parent().ok_or("no folder")?)?;
        let mut h = std::fs::File::create(&to)?;
        for p in &f.pieces {
            h.write_all(&store.piece(&list.packs, Kind::File, p)?)?;
        }
        h.set_modified(
            std::time::UNIX_EPOCH + std::time::Duration::from_secs(f.mtime.max(0) as u64),
        )?;
        #[cfg(unix)]
        h.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(f.mode))?;
    }
    #[cfg(unix)]
    for f in list.folders.iter().rev() {
        let mode = std::os::unix::fs::PermissionsExt::from_mode(f.mode);
        std::fs::set_permissions(place(&f.root, &f.path)?, mode)?;
    }
    println!(
        "{}",
        json!({ "files": list.files.len(), "folders": list.folders.len(), "tables": list.tables.len(), "rows": list.tables.iter().map(|t| t.rows).sum::<u64>() })
    );
    Ok(())
}

/// Reports made each month, as the window drives them.
async fn monthly(core: &Arc<Core>, args: &[String]) -> Res<()> {
    use monks_core::{channels, report_schedule as rs};
    let arg = |i: usize| args.get(i).map(String::as_str).ok_or("missing argument");
    let find = || -> Res<rs::Schedule> {
        let name = arg(0)?;
        let all = core.schedules()?;
        let found = all
            .into_iter()
            .find(|s| s.client.eq_ignore_ascii_case(name));
        Ok(found.ok_or("no such client")?)
    };
    let s = find()?;
    let save = |s: rs::Schedule, send: bool| {
        core.schedule_save(&rs::Edit {
            client_id: s.client_id,
            on: true,
            day: 1,
            hour: 9,
            send,
            channel_id: s.channel_id,
            mail: s.mail,
        })
    };
    match arg(1)? {
        "set-up" => {
            let me = "studio@example.test";
            let edit = channels::Edit {
                id: None,
                kind: "email".into(),
                name: String::new(),
                settings: channels::Settings {
                    host: "127.0.0.1".into(),
                    port: arg(2)?.parse()?,
                    from: me.into(),
                    to: vec![me.into()],
                    ..Default::default()
                },
                kinds: vec!["report".into()],
            };
            core.channel_save(edit, None, false).await?;
            let mail = rs::Mail {
                to: vec![arg(3)?.into()],
                ..s.mail.clone()
            };
            let channel_id = core.channels_list()?.last().map(|c| c.id);
            let s = rs::Schedule {
                channel_id,
                mail,
                ..s
            };
            save(s, false)?;
        }
        "auto" => println!("by itself: {}", save(s, true)?.send),
        "make" => core.run_make(s.client_id, arg(2)?)?,
        "round" => {
            core.reports_at_start();
            core.report_round().await;
        }
        "show" => {}
        "send" => {
            let runs = core.report_runs()?;
            let run = runs
                .iter()
                .find(|r| r.client_id == s.client_id)
                .ok_or("nothing to send")?;
            let look = core.run_look(run.id)?;
            println!("looked at {} pages of {}", look.pages.len(), look.sha);
            let press = rs::Press {
                mail: look.mail,
                sha: look.sha,
                again: args.get(2).is_some(),
            };
            show(&core.send_run(run.id, Some(press)).await?)?;
        }
        _ => return Err("unknown command".into()),
    }
    let s = find()?;
    let (next, last) = (&s.next, s.last_sent);
    println!(
        "{}",
        json!({ "runs": core.report_runs()?, "next": next, "last_sent": last, "missed": s.missed })
    );
    Ok(())
}

/// The Site tools page's lists and changes, each change to a row it was just shown.
async fn site_tools(core: &Core, site: i64, args: &[String]) -> Res<()> {
    let arg = |i: usize| args.get(i).map(String::as_str).unwrap_or_default();
    let undo = args.last().is_some_and(|a| a == "undo");
    match arg(0) {
        "links" => show(&core.links_list(site, arg(1) == "warnings", 0).await?),
        "emails" => show(&core.emails_list(site, arg(1), "").await?),
        "tasks" => show(&core.tasks_list(site, arg(1)).await?),
        "snippets" => show(&core.snippets_list(site, "").await?),
        what @ ("replace" | "rescan") => {
            let rows = core.links_list(site, false, 0).await?.rows;
            let row = rows
                .iter()
                .find(|r| r.url == arg(1))
                .ok_or("no such link")?;
            if what == "rescan" {
                return show(&core.links_rescan(row.id).await?);
            }
            let done = core.link_replace(row.id, arg(2)).await?;
            show(&done)?;
            if undo {
                core.link_undo(done.undo.ok_or("no undo offered")?).await?;
                println!("undone");
            }
            Ok(())
        }
        "resend" => {
            let rows = core.emails_list(site, "failed", "").await?.list.rows;
            let row = rows
                .iter()
                .find(|r| r.subject == arg(1))
                .ok_or("no such email")?;
            let (one, two) = tokio::join!(core.email_resend(row.id), core.email_resend(row.id));
            println!("first click: {one:?}\nsecond click: {two:?}");
            Ok(())
        }
        what @ ("run" | "delete") => {
            let rows = core.tasks_list(site, arg(1)).await?.list.rows;
            let row = rows
                .iter()
                .find(|r| r.hook == arg(1))
                .ok_or("no such task")?;
            println!("{} {}", row.hook, row.args);
            if what == "run" {
                core.task_run(row.id).await?;
                println!("ran");
                return Ok(());
            }
            let done = core.task_delete(row.id).await?;
            show(&done)?;
            if undo {
                core.task_undo(done.undo.ok_or("no undo offered")?).await?;
                println!("undone");
            }
            Ok(())
        }
        other => Err(format!("site-tools can't {other}").into()),
    }
}
