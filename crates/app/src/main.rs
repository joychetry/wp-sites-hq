// SPDX-License-Identifier: GPL-3.0-or-later
//! WP Sites HQ desktop app. The window is the only operator (plan D6): it
//! reaches the core through Tauri commands, never through the local socket.

// No console window on Windows release builds; `wpshq` is the console program.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::BTreeMap;
use std::sync::Arc;

use monks_core::activity::{Actor, Entry};
use monks_core::alerts::{Alert, Notice};
use monks_core::business::{AppSettings, Client, Cost, Imported};
use monks_core::changes::Changes;
use monks_core::channels::telegram::{Bot, Looked};
use monks_core::channels::{Channel, Edit};
use monks_core::check;
use monks_core::connect::{AppPassword, Removed, SiteError};
use monks_core::content::{
    AcfSaved, Draft, Found as ContentFound, Listing, Post, PostType, Query, Revision, Term,
};
use monks_core::control::{Activity, Approval, CmReports, Controls};
use monks_core::fleet::{Change, Found, Job, SiteInventory};
use monks_core::ipc::{self, Role};
use monks_core::media::{self, Details, Library, Media, MediaQuery, Moved};
use monks_core::monitor::{Monitor, PageSpeed};
use monks_core::onboarding::{Line, Onboarding};
use monks_core::packages::{Bundle, PluginZip, Staged};
use monks_core::people::{Comments, NewUser, User, Users};
use monks_core::pictures::{Kept, SitePictures};
use monks_core::rules::{AllRules, Rule, Window};
use monks_core::safe_update::CheckPages;
use monks_core::security::{Advisory, Report};
use monks_core::seo::GscStatus;
use monks_core::shop::{Overview, ProductQuery, Products};
use monks_core::sites::{Mode, Site};
#[cfg(target_os = "linux")]
use monks_core::surroundings;
use monks_core::wporg::Kind;
use monks_core::{Core, Options, paths, vault};
use serde_json::Value;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_notification::NotificationExt;

mod backups;
mod reports;
mod schedules;
mod site_tools;
mod update;

/// The in-process core, or why it couldn't start (shown in the window).
struct AppCore(Result<Arc<Core>, String>);

type Res<T> = Result<T, String>;

fn core(state: &State<'_, AppCore>) -> Res<Arc<Core>> {
    state.0.clone()
}

/// Disk work off the threads that answer the window.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}

/// Only web pages open: a site's sign-in details or links can't start another app
/// (smb:, file:, search-ms: and the like).
fn browser(url: &str) -> std::io::Result<()> {
    if !is_web(url) {
        return Err(std::io::Error::other("WP Sites HQ only opens web links."));
    }
    open_detached(url.as_ref())
}

/// Hand a link, file or folder to the system's default app, without waiting for it.
#[cfg(target_os = "linux")]
fn open_detached(target: &std::ffi::OsStr) -> std::io::Result<()> {
    hand_over(
        open::commands(target),
        std::time::Duration::from_millis(250),
    )
}

/// The first of these programs that starts and doesn't fail while we `look` has it. Not the `open` crate's own
/// way: that hands on what this app's AppImage set for itself.
#[cfg(target_os = "linux")]
fn hand_over(ways: Vec<std::process::Command>, look: std::time::Duration) -> std::io::Result<()> {
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;
    use std::time::Instant;
    let mut last = std::io::Error::other("There is no program to open it with.");
    for mut c in ways {
        surroundings::as_before(&mut c);
        // A group of its own: it stays when this app ends.
        c.process_group(0).stdin(Stdio::null());
        let started = c.stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        let mut child = match started {
            Ok(child) => child,
            Err(e) => {
                last = e;
                continue;
            }
        };
        let until = Instant::now() + look;
        loop {
            match child.try_wait()? {
                Some(s) if s.success() => return Ok(()),
                Some(s) => {
                    last =
                        std::io::Error::other(format!("The program to open it with failed ({s})."));
                    break;
                }
                None if Instant::now() < until => {
                    std::thread::sleep(std::time::Duration::from_millis(10))
                }
                None => {
                    std::thread::spawn(move || child.wait());
                    return Ok(());
                }
            }
        }
    }
    Err(last)
}

#[cfg(target_os = "macos")]
fn open_detached(target: &std::ffi::OsStr) -> std::io::Result<()> {
    open::that_detached(target)
}

/// Windows: ShellExecuteW directly. The `open` crate also carries a PowerShell
/// script (for WSL) that antivirus heuristics flag in an unsigned exe.
#[cfg(windows)]
fn open_detached(target: &std::ffi::OsStr) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide = |s: &std::ffi::OsStr| s.encode_wide().chain([0]).collect::<Vec<u16>>();
    let (verb, file) = (wide("open".as_ref()), wide(target));
    // SAFETY: both strings are NUL-terminated and outlive the call; the rest may be null.
    let r = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // Values above 32 mean success (documented ShellExecute contract).
    if r as usize > 32 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

fn is_web(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

/// A report or export WP Sites HQ saved: right in the Downloads folder, or in its list
/// of past reports.
fn saved_by_us(core: Option<&Core>, p: &std::path::Path) -> bool {
    paths::downloads().is_ok_and(|d| p.parent() == Some(d.as_path()))
        || core.is_some_and(|c| c.report_files().contains(p))
}

/// Record a change the person made in the window (plan 5.8), and hand its result on.
fn done<T>(core: &Core, site: Option<i64>, what: &str, r: Result<T, SiteError>) -> Res<T> {
    core.record_result(Actor::Human, site, what, r)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn core_status(state: State<'_, AppCore>) -> Res<Value> {
    let core = core(&state)?;
    let mut status = ipc::status(&core, Role::Operator);
    status["home"] = core.home.display().to_string().into();
    Ok(status)
}

#[tauri::command]
fn sites_list(state: State<'_, AppCore>) -> Res<Vec<Site>> {
    core(&state)?.sites().map_err(|e| e.to_string())
}

/// The site's icon as a `data:` URL, or null.
#[tauri::command]
fn site_icon(state: State<'_, AppCore>, id: i64) -> Res<Option<String>> {
    Ok(core(&state)?.site_icon(id))
}

/// The pictures of a job's pages from before and after its updates, and how they compare.
#[tauri::command]
fn pictures_of(state: State<'_, AppCore>, job: i64) -> Res<Vec<SitePictures>> {
    core(&state)?.pictures_of(job).map_err(|e| e.to_string())
}

/// One of them as a `data:` URL, or null.
#[tauri::command]
async fn picture(
    state: State<'_, AppCore>,
    id: i64,
    after: bool,
    small: bool,
) -> Res<Option<String>> {
    let core = core(&state)?;
    blocking(move || Ok(core.picture(id, after, small))).await
}

/// The browser that takes them, and the room they use.
#[tauri::command]
async fn pictures_browser(state: State<'_, AppCore>) -> Res<Kept> {
    let core = core(&state)?;
    blocking(move || Ok(core.pictures_browser())).await
}

#[tauri::command]
fn pictures_seen(state: State<'_, AppCore>, job: i64, site: i64) -> Res<()> {
    core(&state)?
        .pictures_seen(job, site)
        .map_err(|e| e.to_string())
}

/// Open the page a picture shows in the default browser.
#[tauri::command]
fn picture_open_page(state: State<'_, AppCore>, id: i64) -> Res<()> {
    let url = core(&state)?.picture_page(id).map_err(|e| e.to_string())?;
    browser(&url).map_err(|e| e.to_string())
}

#[tauri::command]
async fn pictures_delete(state: State<'_, AppCore>) -> Res<Kept> {
    let core = core(&state)?;
    blocking(move || core.pictures_delete().map_err(|e| e.to_string())).await
}

/// A plugin's icon or a theme's screenshot from WordPress.org as a `data:` URL, or null.
#[tauri::command]
fn package_icon(state: State<'_, AppCore>, kind: Kind, slug: String) -> Res<Option<String>> {
    Ok(core(&state)?.package_icon(kind, &slug))
}

/// Every cached WordPress.org image, `plugin/akismet` to when it was saved.
#[tauri::command]
fn package_icons(state: State<'_, AppCore>) -> Res<BTreeMap<String, i64>> {
    Ok(core(&state)?.package_icons())
}

#[tauri::command]
fn groups_list(state: State<'_, AppCore>) -> Res<Vec<String>> {
    core(&state)?.groups().map_err(|e| e.to_string())
}

/// A site just connected: check its home page now, not at the next round. Its
/// retries can take a minute, so nobody waits for them.
fn check_home(core: &Arc<Core>, r: &Result<Site, SiteError>) {
    if let Ok(site) = r {
        let (core, id) = (core.clone(), site.id);
        tauri::async_runtime::spawn(async move {
            let _ = core.check_monitor(id).await;
        });
    }
}

#[tauri::command]
async fn site_add_oauth(
    state: State<'_, AppCore>,
    url: String,
    folder: Option<AppPassword>,
) -> Res<Site> {
    let core = core(&state)?;
    let r = core.add_site_oauth_folder(&url, folder, browser).await;
    check_home(&core, &r);
    done(&core, None, &format!("Added {url}"), r)
}

#[tauri::command]
async fn site_add_basic(
    state: State<'_, AppCore>,
    url: String,
    username: String,
    password: String,
    folder: Option<AppPassword>,
) -> Res<Site> {
    let core = core(&state)?;
    let r = core
        .add_site_basic_folder(&url, &username, &password, folder)
        .await;
    check_home(&core, &r);
    done(&core, None, &format!("Added {url} in Basic mode"), r)
}

#[tauri::command]
fn sign_in_cancel(state: State<'_, AppCore>) -> Res<()> {
    core(&state)?.cancel_sign_in();
    Ok(())
}

#[tauri::command]
async fn site_sign_in_again(
    state: State<'_, AppCore>,
    id: i64,
    username: Option<String>,
    password: Option<String>,
) -> Res<Site> {
    let core = core(&state)?;
    let site = core.site(id).map_err(|e| e.to_string())?;
    let r = match site.mode {
        Mode::ClassicMonks => core.sign_in_again_oauth(id, browser).await,
        Mode::Basic => {
            core.sign_in_again_basic(
                id,
                username.as_deref().unwrap_or_default(),
                password.as_deref().unwrap_or_default(),
            )
            .await
        }
    };
    check_home(&core, &r);
    done(&core, Some(id), "Signed in again", r)
}

/// Switch a site to the connection of the plugin installed on it (from Basic mode),
/// keeping its group, tags and notes.
#[tauri::command]
async fn site_connect_plugin(state: State<'_, AppCore>, id: i64) -> Res<Site> {
    let core = core(&state)?;
    let r = core.sign_in_again_oauth(id, browser).await;
    check_home(&core, &r);
    done(&core, Some(id), "Connected through the site's plugin", r)
}

/// The WP Sites HQ plugin's newest release, checksum checked, saved in Downloads
/// for the site's Upload Plugin page.
#[tauri::command]
async fn plugin_download(
    app: AppHandle,
    state: State<'_, AppCore>,
    id: Option<i64>,
) -> Res<PluginZip> {
    let core = core(&state)?;
    let dir = app.path().download_dir().map_err(|e| e.to_string())?;
    let r = core.save_plugin(&dir).await;
    done(&core, id, "Saved the WP Sites HQ plugin in Downloads", r)
}

/// Starts a connection check; each step is told in `check-step`, with everything so far.
#[tauri::command]
async fn check_start(
    app: AppHandle,
    state: State<'_, AppCore>,
    url: Option<String>,
    site_id: Option<i64>,
    folder: Option<AppPassword>,
    basic: Option<bool>,
) -> Res<u64> {
    let ask = check::Ask {
        url,
        site_id,
        folder,
        basic: basic.unwrap_or_default(),
    };
    core(&state)?
        .check_start(ask, move |c| {
            let _ = app.emit("check-step", c);
        })
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn check_stop(state: State<'_, AppCore>, id: u64) -> Res<()> {
    core(&state)?.check_stop(id);
    Ok(())
}

#[tauri::command]
async fn check_report(state: State<'_, AppCore>, id: u64) -> Res<String> {
    core(&state)?.check_report(id).map_err(|e| e.to_string())
}

#[tauri::command]
async fn site_remove(state: State<'_, AppCore>, id: i64) -> Res<Removed> {
    let core = core(&state)?;
    let name = core.site(id).map(|s| s.name).unwrap_or_default();
    let r = core.remove_site(id).await;
    done(&core, None, &format!("Removed {name}"), r)
}

/// Remove a site, and its backups if the person ticked that.
#[tauri::command]
async fn site_remove_with_backups(state: State<'_, AppCore>, id: i64) -> Res<Removed> {
    let ids = core(&state)?.backup_ids(id).map_err(|e| e.to_string())?;
    let mut removed = site_remove(state.clone(), id).await?;
    let core = core(&state)?;
    let gone = blocking(move || core.delete_backups(&ids).map_err(|e| e.to_string())).await;
    if let Err(e) = gone {
        removed.message += &format!(" Its backups couldn't be deleted: {e}");
        removed.signed_out = false;
    }
    Ok(removed)
}

/// Check one site, or every site when `id` is missing.
#[tauri::command]
async fn site_check(state: State<'_, AppCore>, id: Option<i64>) -> Res<()> {
    let core = core(&state)?;
    match id {
        Some(id) => core.check_site(id).await,
        None => core.check_all().await,
    }
    Ok(())
}

/// Open the site's home page in the default browser.
#[tauri::command]
fn site_open(state: State<'_, AppCore>, id: i64) -> Res<()> {
    let site = core(&state)?.site(id).map_err(|e| e.to_string())?;
    browser(&site.url).map_err(|e| e.to_string())
}

#[tauri::command]
fn site_set_group(state: State<'_, AppCore>, id: i64, group: Option<String>) -> Res<Site> {
    core(&state)?
        .set_group(id, group.as_deref())
        .map_err(|e| e.to_string())
}

/// Set or (with null) remove the hosting's folder password for a site.
#[tauri::command]
fn site_set_folder(state: State<'_, AppCore>, id: i64, folder: Option<AppPassword>) -> Res<Site> {
    core(&state)?
        .set_folder_password(id, folder.as_ref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn site_set_tags(state: State<'_, AppCore>, id: i64, tags: Vec<String>) -> Res<Site> {
    core(&state)?.set_tags(id, &tags).map_err(|e| e.to_string())
}

/// Save the pages to check around updates; new ones that don't answer are left out.
#[tauri::command]
async fn site_set_check_pages(
    state: State<'_, AppCore>,
    id: i64,
    pages: Vec<String>,
) -> Res<CheckPages> {
    let core = core(&state)?;
    core.set_check_pages(id, &pages)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn site_add_note(state: State<'_, AppCore>, id: i64, body: String) -> Res<Site> {
    core(&state)?.add_note(id, &body).map_err(|e| e.to_string())
}

#[tauri::command]
fn site_delete_note(state: State<'_, AppCore>, id: i64, note_id: i64) -> Res<Site> {
    core(&state)?
        .delete_note(id, note_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn inventory_list(state: State<'_, AppCore>) -> Res<Vec<SiteInventory>> {
    core(&state)?.inventories().map_err(|e| e.to_string())
}

/// Read one site's plugins and themes again, or every site's.
#[tauri::command]
async fn inventory_refresh(state: State<'_, AppCore>, id: Option<i64>) -> Res<()> {
    let core = core(&state)?;
    let ids = match id {
        Some(id) => vec![id],
        None => core
            .sites()
            .map_err(|e| e.to_string())?
            .iter()
            .map(|s| s.id)
            .collect(),
    };
    let mut first_error = None;
    for id in ids {
        if let Err(e) = core.refresh_inventory(id).await {
            first_error.get_or_insert(e.to_string());
        }
    }
    first_error.map_or(Ok(()), Err)
}

#[tauri::command]
async fn plugin_versions(state: State<'_, AppCore>, id: i64, plugin: String) -> Res<Value> {
    let core = core(&state)?;
    core.plugin_versions(id, &plugin)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn plugin_search(state: State<'_, AppCore>, query: String) -> Res<Vec<Found>> {
    let core = core(&state)?;
    core.search_plugins(&query).await.map_err(|e| e.to_string())
}

#[tauri::command]
fn rules_list(state: State<'_, AppCore>) -> Res<AllRules> {
    core(&state)?.rules_list().map_err(|e| e.to_string())
}

/// The person ignores an update, or lets a version through without its wait.
#[tauri::command]
fn rule_add(state: State<'_, AppCore>, rule: Rule) -> Res<AllRules> {
    core(&state)?.rule_add(&rule).map_err(|e| e.to_string())
}

#[tauri::command]
fn rule_remove(state: State<'_, AppCore>, id: i64) -> Res<AllRules> {
    core(&state)?.rule_remove(id).map_err(|e| e.to_string())
}

/// One site's own wait and update window; none is as in Settings.
#[tauri::command]
fn site_set_rules(
    state: State<'_, AppCore>,
    id: i64,
    wait: Option<u32>,
    window: Option<Window>,
) -> Res<Site> {
    core(&state)?
        .set_site_rules(id, wait, window.as_ref())
        .map_err(|e| e.to_string())
}

/// What changed between two versions, as plain text.
#[tauri::command]
async fn package_changes(
    state: State<'_, AppCore>,
    kind: String,
    package: String,
    from: String,
    to: String,
) -> Res<Changes> {
    core(&state)?
        .package_changes(&kind, &package, &from, &to)
        .await
        .map_err(|e| e.to_string())
}

/// The person runs a queued job outside the update window.
#[tauri::command]
async fn job_run_now(state: State<'_, AppCore>, id: i64) -> Res<Job> {
    core(&state)?.job_run_now(id).map_err(|e| e.to_string())
}

#[tauri::command]
fn job_cancel(state: State<'_, AppCore>, id: i64) -> Res<Job> {
    core(&state)?.job_cancel(id).map_err(|e| e.to_string())
}

/// The human confirmed these changes in the window: run them.
#[tauri::command]
async fn job_start(
    state: State<'_, AppCore>,
    title: String,
    changes: Vec<Change>,
    backup: Option<monks_core::backup::First>,
    pictures: Option<bool>,
) -> Res<Job> {
    core(&state)?
        .start_job_with(&title, changes, backup, pictures)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn job_get(state: State<'_, AppCore>, id: i64) -> Res<Job> {
    core(&state)?.job(id).map_err(|e| e.to_string())
}

#[tauri::command]
async fn jobs_list(state: State<'_, AppCore>) -> Res<Vec<Job>> {
    let core = core(&state)?;
    blocking(move || core.jobs(20).map_err(|e| e.to_string())).await
}

#[tauri::command]
async fn content_types(state: State<'_, AppCore>, id: i64) -> Res<Vec<PostType>> {
    let core = core(&state)?;
    core.post_types(id).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn content_list(state: State<'_, AppCore>, id: i64, query: Query) -> Res<Listing> {
    let core = core(&state)?;
    core.posts(id, &query).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn content_get(
    state: State<'_, AppCore>,
    id: i64,
    post_type: String,
    post_id: i64,
) -> Res<Post> {
    let core = core(&state)?;
    core.post(id, &post_type, post_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn content_terms(
    state: State<'_, AppCore>,
    id: i64,
    taxonomy: String,
    search: String,
) -> Res<Vec<Term>> {
    let core = core(&state)?;
    core.terms(id, &taxonomy, &search)
        .await
        .map_err(|e| e.to_string())
}

/// The human pressed Save in the editor.
#[tauri::command]
async fn content_create(
    state: State<'_, AppCore>,
    id: i64,
    post_type: String,
    draft: Draft,
) -> Res<Post> {
    let core = core(&state)?;
    let what = format!(
        "Added a {post_type}: {}",
        draft.title.as_deref().unwrap_or("")
    );
    let r = core.create_post(id, &post_type, draft).await;
    done(&core, Some(id), &what, r)
}

#[tauri::command]
async fn content_edit(
    state: State<'_, AppCore>,
    id: i64,
    post_type: String,
    post_id: i64,
    draft: Draft,
) -> Res<Post> {
    let core = core(&state)?;
    let r = core.edit_post(id, &post_type, post_id, draft).await;
    let what = match &r {
        Ok(p) => format!("Edited {post_type} {post_id}: {}", p.title),
        Err(_) => format!("Edited {post_type} {post_id}"),
    };
    done(&core, Some(id), &what, r)
}

/// The human confirmed moving it to the trash.
#[tauri::command]
async fn content_trash(
    state: State<'_, AppCore>,
    id: i64,
    post_type: String,
    post_id: i64,
) -> Res<()> {
    let core = core(&state)?;
    let r = core.trash_post(id, &post_type, post_id).await;
    done(
        &core,
        Some(id),
        &format!("Moved {post_type} {post_id} to the trash"),
        r,
    )
}

#[tauri::command]
async fn content_revisions(state: State<'_, AppCore>, id: i64, post_id: i64) -> Res<Vec<Revision>> {
    core(&state)?
        .revisions(id, post_id)
        .await
        .map_err(|e| e.to_string())
}

/// The human picked a saved version to put back.
#[tauri::command]
async fn content_restore_revision(
    state: State<'_, AppCore>,
    id: i64,
    post_id: i64,
    revision_id: i64,
) -> Res<String> {
    let core = core(&state)?;
    let r = core.restore_revision(id, revision_id).await;
    done(
        &core,
        Some(id),
        &format!("Restored an earlier version of entry {post_id}"),
        r,
    )
}

#[tauri::command]
async fn content_untrash(state: State<'_, AppCore>, id: i64, post_id: i64) -> Res<String> {
    let core = core(&state)?;
    let r = core.untrash_post(id, post_id).await;
    done(
        &core,
        Some(id),
        &format!("Brought entry {post_id} back from the trash"),
        r,
    )
}

/// The entry's ACF field groups and values; null when the site has no ACF.
#[tauri::command]
async fn content_acf(state: State<'_, AppCore>, id: i64, post_id: i64) -> Res<Option<Value>> {
    let core = core(&state)?;
    core.acf_fields(id, post_id)
        .await
        .map_err(|e| e.to_string())
}

/// The human saved ACF fields in the editor.
#[tauri::command]
async fn content_acf_save(
    state: State<'_, AppCore>,
    id: i64,
    post_id: i64,
    fields: serde_json::Map<String, Value>,
) -> Res<AcfSaved> {
    let core = core(&state)?;
    let r = core.save_acf(id, post_id, fields).await;
    done(
        &core,
        Some(id),
        &format!("Saved ACF fields of entry {post_id}"),
        r,
    )
}

#[tauri::command]
async fn media_list(state: State<'_, AppCore>, id: i64, query: MediaQuery) -> Res<Library> {
    let core = core(&state)?;
    core.media(id, &query).await.map_err(|e| e.to_string())
}

/// One item with the number of entries using it.
#[tauri::command]
async fn media_get(state: State<'_, AppCore>, id: i64, media_id: i64) -> Res<Media> {
    let core = core(&state)?;
    core.media_item(id, media_id)
        .await
        .map_err(|e| e.to_string())
}

/// Uploads and replaces under way, by the window's key, so Stop can reach them.
#[derive(Default)]
struct Sending(std::sync::Mutex<BTreeMap<String, Arc<std::sync::atomic::AtomicBool>>>);

impl Sending {
    fn start(&self, key: &str) -> Arc<std::sync::atomic::AtomicBool> {
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.0.lock().unwrap().insert(key.into(), stop.clone());
        stop
    }
    fn end(&self, key: &str) {
        self.0.lock().unwrap().remove(key);
    }
}

/// `media-progress` events for the window: bytes sent of all, by key.
fn progress(app: &AppHandle, key: &str) -> impl Fn(u64, u64) + Send + Sync + use<> {
    let (app, key) = (app.clone(), key.to_string());
    move |sent, total| {
        let _ = app.emit(
            "media-progress",
            serde_json::json!({ "key": key, "sent": sent, "total": total }),
        );
    }
}

/// A file the person picked or dropped in the window, as base64. Never a path.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn media_upload(
    app: AppHandle,
    state: State<'_, AppCore>,
    sending: State<'_, Sending>,
    id: i64,
    key: String,
    name: String,
    data: String,
    details: Details,
) -> Res<Media> {
    let core = core(&state)?;
    let stop = sending.start(&key);
    let r = match media::decode_file(&data) {
        Ok(bytes) => {
            drop(data);
            core.upload_media(id, &name, &bytes, &details, &progress(&app, &key), &stop)
                .await
        }
        Err(e) => Err(e),
    };
    sending.end(&key);
    done(&core, Some(id), &format!("Uploaded {name}"), r)
}

/// Put a picked file in place of an item's file (same ID and, unless `keep_name`, address).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn media_replace(
    app: AppHandle,
    state: State<'_, AppCore>,
    sending: State<'_, Sending>,
    id: i64,
    media_id: i64,
    key: String,
    name: String,
    data: String,
    keep_name: bool,
) -> Res<Media> {
    let core = core(&state)?;
    let stop = sending.start(&key);
    let r = match media::decode_file(&data) {
        Ok(bytes) => {
            drop(data);
            let tell = progress(&app, &key);
            core.replace_media(id, media_id, &name, &bytes, keep_name, &tell, &stop)
                .await
        }
        Err(e) => Err(e),
    };
    sending.end(&key);
    done(
        &core,
        Some(id),
        &format!("Replaced the file of media item {media_id} with {name}"),
        r,
    )
}

/// Stop an upload or replace between chunks.
#[tauri::command]
fn media_stop(sending: State<'_, Sending>, key: String) {
    if let Some(stop) = sending.0.lock().unwrap().get(&key) {
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

#[tauri::command]
async fn media_update(
    state: State<'_, AppCore>,
    id: i64,
    media_id: i64,
    details: Details,
) -> Res<Media> {
    let core = core(&state)?;
    let r = core.update_media(id, media_id, &details).await;
    done(
        &core,
        Some(id),
        &format!("Changed the details of media item {media_id}"),
        r,
    )
}

/// Put back the file an item had before its last replace.
#[tauri::command]
async fn media_restore_file(state: State<'_, AppCore>, id: i64, media_id: i64) -> Res<Media> {
    let core = core(&state)?;
    let r = core.restore_replaced_media(id, media_id).await;
    done(
        &core,
        Some(id),
        &format!("Put back the earlier file of media item {media_id}"),
        r,
    )
}

/// Move items to the media trash, or bring them back (`back`).
#[tauri::command]
async fn media_trash(state: State<'_, AppCore>, id: i64, ids: Vec<i64>, back: bool) -> Res<Moved> {
    let core = core(&state)?;
    let r = core.trash_media(id, &ids, back).await;
    let what = match (back, ids.len()) {
        (false, 1) => "Moved 1 media item to the trash".to_string(),
        (false, n) => format!("Moved {n} media items to the trash"),
        (true, 1) => "Brought 1 media item back from the trash".to_string(),
        (true, n) => format!("Brought {n} media items back from the trash"),
    };
    done(&core, Some(id), &what, r)
}

#[tauri::command]
async fn media_import(state: State<'_, AppCore>, id: i64, url: String, alt: String) -> Res<Media> {
    let core = core(&state)?;
    let r = core.import_media(id, &url, &alt).await;
    done(&core, Some(id), &format!("Added an image from {url}"), r)
}

#[tauri::command]
async fn users_list(state: State<'_, AppCore>, id: i64, search: String, page: u32) -> Res<Users> {
    let core = core(&state)?;
    core.users(id, &search, page)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn user_create(state: State<'_, AppCore>, id: i64, user: NewUser) -> Res<User> {
    let core = core(&state)?;
    let what = format!("Added the user {} as {}", user.username, user.role);
    let r = core.create_user(id, user).await;
    done(&core, Some(id), &what, r)
}

#[tauri::command]
async fn user_set_role(state: State<'_, AppCore>, id: i64, user_id: i64, role: String) -> Res<()> {
    let core = core(&state)?;
    let r = core.set_role(id, user_id, &role).await;
    done(&core, Some(id), &format!("Made user {user_id} {role}"), r)
}

/// The human confirmed deleting the user and who gets their content.
#[tauri::command]
async fn user_delete(state: State<'_, AppCore>, id: i64, user_id: i64, reassign: i64) -> Res<()> {
    let core = core(&state)?;
    let r = core.delete_user(id, user_id, reassign).await;
    let what = format!("Deleted user {user_id}, content to user {reassign}");
    done(&core, Some(id), &what, r)
}

/// Returns the address the email went to.
#[tauri::command]
async fn user_reset(state: State<'_, AppCore>, id: i64, user_id: i64) -> Res<String> {
    let core = core(&state)?;
    let r = core.send_password_reset(id, user_id).await;
    done(
        &core,
        Some(id),
        &format!("Emailed user {user_id} a password reset"),
        r,
    )
}

#[tauri::command]
async fn comments_list(state: State<'_, AppCore>, id: i64, status: String) -> Res<Comments> {
    let core = core(&state)?;
    core.comments(id, &status).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn comment_moderate(
    state: State<'_, AppCore>,
    id: i64,
    comment_id: i64,
    action: String,
) -> Res<()> {
    let core = core(&state)?;
    let r = core.moderate(id, comment_id, &action).await;
    done(
        &core,
        Some(id),
        &format!("Comment {comment_id}: {action}"),
        r,
    )
}

#[tauri::command]
async fn comment_reply(
    state: State<'_, AppCore>,
    id: i64,
    comment_id: i64,
    post_id: i64,
    text: String,
) -> Res<()> {
    let core = core(&state)?;
    let r = core.reply(id, comment_id, post_id, &text).await;
    done(
        &core,
        Some(id),
        &format!("Replied to comment {comment_id}"),
        r,
    )
}

/// Sign into the site's wp-admin in the browser, as the connected user.
#[tauri::command]
async fn site_login(state: State<'_, AppCore>, id: i64) -> Res<()> {
    let core = core(&state)?;
    let r = core.login_link(id).await;
    let link = done(&core, Some(id), "Logged in to the dashboard", r)?;
    browser(&link).map_err(|e| e.to_string())
}

#[tauri::command]
async fn cm_controls(state: State<'_, AppCore>, id: i64) -> Res<Controls> {
    let core = core(&state)?;
    core.controls(id).await.map_err(|e| e.to_string())
}

/// Returns the activity row that undoes the change, if the site has one.
#[tauri::command]
async fn cm_set_feature(
    state: State<'_, AppCore>,
    id: i64,
    name: String,
    on: bool,
    label: Option<String>,
) -> Res<Option<i64>> {
    let core = core(&state)?;
    let r = core.set_feature(id, &name, on).await;
    let what = format!(
        "Turned {} {}",
        if on { "on" } else { "off" },
        label.unwrap_or(name)
    );
    done(&core, Some(id), &what, r)
}

#[tauri::command]
async fn cm_set_setting(
    state: State<'_, AppCore>,
    id: i64,
    name: String,
    value: Value,
    label: Option<String>,
) -> Res<Option<i64>> {
    let core = core(&state)?;
    let shown = value
        .as_str()
        .map_or_else(|| value.to_string(), String::from);
    let what = format!("Set {} to {shown}", label.as_deref().unwrap_or(&name));
    let r = core.set_setting(id, &name, value).await;
    done(&core, Some(id), &what, r)
}

#[tauri::command]
async fn cm_activity(state: State<'_, AppCore>, id: i64, page: u32) -> Res<Activity> {
    let core = core(&state)?;
    core.activity(id, page).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn cm_undo(state: State<'_, AppCore>, id: i64, row: i64) -> Res<()> {
    let core = core(&state)?;
    let r = core.undo(id, row).await;
    done(
        &core,
        Some(id),
        &format!("Undid Classic Monks change #{row}"),
        r,
    )
}

#[tauri::command]
async fn cm_reports(state: State<'_, AppCore>, id: i64, days: u32) -> Res<CmReports> {
    let core = core(&state)?;
    core.cm_reports(id, days).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn store_products(state: State<'_, AppCore>, id: i64, query: ProductQuery) -> Res<Products> {
    let core = core(&state)?;
    core.products(id, &query).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn store_overview(state: State<'_, AppCore>, id: i64, days: u32) -> Res<Overview> {
    let core = core(&state)?;
    core.store_overview(id, days, None)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn cm_approvals(state: State<'_, AppCore>, id: i64) -> Res<Vec<Approval>> {
    let core = core(&state)?;
    core.approvals(id).await.map_err(|e| e.to_string())
}

/// Open the site's own page to approve or decline a waiting change.
#[tauri::command]
async fn cm_approval_open(state: State<'_, AppCore>, id: i64, op: i64) -> Res<()> {
    let core = core(&state)?;
    let link = core
        .approval_link(id, op)
        .await
        .map_err(|e| e.to_string())?;
    browser(&link).map_err(|e| e.to_string())
}

/// Give AI agents their own grant on the site: the person signs in in the
/// browser and leaves "operator" unticked.
#[tauri::command]
async fn agent_access_on(state: State<'_, AppCore>, id: i64) -> Res<Site> {
    let core = core(&state)?;
    let r = core.add_agent_access(id, browser).await;
    done(&core, Some(id), "Turned on AI agent access", r)
}

#[tauri::command]
async fn agent_access_off(state: State<'_, AppCore>, id: i64) -> Res<Site> {
    let core = core(&state)?;
    let r = core.remove_agent_access(id).await;
    done(&core, Some(id), "Turned off AI agent access", r)
}

/// AI agents' plans waiting for the person.
#[tauri::command]
fn plans_waiting(state: State<'_, AppCore>) -> Res<Vec<Job>> {
    core(&state)?.waiting_plans().map_err(|e| e.to_string())
}

/// The person pressed Confirm on an agent's plan: only the window can.
#[tauri::command]
async fn plan_confirm(state: State<'_, AppCore>, id: i64) -> Res<Job> {
    core(&state)?
        .confirm_plan(id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn plan_decline(state: State<'_, AppCore>, id: i64) -> Res<Job> {
    core(&state)?.decline_plan(id).map_err(|e| e.to_string())
}

#[tauri::command]
fn activity_list(state: State<'_, AppCore>, before: Option<i64>) -> Res<Vec<Entry>> {
    core(&state)?
        .activity_log(before)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn clients_list(state: State<'_, AppCore>) -> Res<Vec<Client>> {
    core(&state)?.clients().map_err(|e| e.to_string())
}

#[tauri::command]
fn client_save(state: State<'_, AppCore>, client: Client) -> Res<Client> {
    core(&state)?
        .save_client(&client)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn client_delete(state: State<'_, AppCore>, id: i64) -> Res<()> {
    core(&state)?.delete_client(id).map_err(|e| e.to_string())
}

#[tauri::command]
fn site_set_client(state: State<'_, AppCore>, id: i64, client: Option<i64>) -> Res<()> {
    core(&state)?
        .set_site_client(id, client)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn costs_list(state: State<'_, AppCore>) -> Res<Vec<Cost>> {
    core(&state)?.costs().map_err(|e| e.to_string())
}

#[tauri::command]
fn cost_save(state: State<'_, AppCore>, cost: Cost) -> Res<Cost> {
    core(&state)?.save_cost(&cost).map_err(|e| e.to_string())
}

#[tauri::command]
fn cost_delete(state: State<'_, AppCore>, id: i64) -> Res<()> {
    core(&state)?.delete_cost(id).map_err(|e| e.to_string())
}

#[tauri::command]
fn app_settings_get(state: State<'_, AppCore>) -> Res<AppSettings> {
    core(&state)?.app_settings().map_err(|e| e.to_string())
}

#[tauri::command]
fn app_settings_save(state: State<'_, AppCore>, settings: AppSettings) -> Res<AppSettings> {
    core(&state)?
        .save_app_settings(&settings)
        .map_err(|e| e.to_string())
}

/// Current version, last check, the version found and its download.
#[tauri::command]
fn app_update_status(app: AppHandle) -> update::Status {
    update::status(&app)
}

/// Look for a newer WP Sites HQ on GitHub Releases now.
#[tauri::command]
async fn app_update_check(app: AppHandle, state: State<'_, AppCore>) -> Res<update::Status> {
    update::check(&app, core(&state).ok()).await
}

/// Install the new version (its signature checked against the public key in
/// tauri.conf.json) and restart. `false`: not now, nothing was installed.
#[tauri::command]
async fn app_update_install(
    app: AppHandle,
    state: State<'_, AppCore>,
    when_idle: bool,
) -> Res<bool> {
    update::install(&app, core(&state).ok(), when_idle).await
}

/// Save to the Downloads folder and return where it went.
fn save_download(name: &str, bytes: &[u8]) -> Res<String> {
    paths::downloads()
        .and_then(|d| paths::save_new(&d, name, bytes))
        .map(|p| p.display().to_string())
        .map_err(|e| format!("Couldn't save {name} in Downloads: {e}"))
}

/// Every site, client and cost as JSON, or the site list as CSV, into Downloads.
#[tauri::command]
fn sites_export(state: State<'_, AppCore>, csv: bool) -> Res<String> {
    let text = core(&state)?.export(csv).map_err(|e| e.to_string())?;
    let today = paths::day(monks_core::oauth::now());
    let ext = if csv { "csv" } else { "json" };
    save_download(&format!("wp-sites-hq-sites-{today}.{ext}"), text.as_bytes())
}

#[tauri::command]
fn file_open(state: State<'_, AppCore>, path: String) -> Res<()> {
    let p = std::path::Path::new(&path);
    // Only the reports and exports WP Sites HQ wrote.
    let ours = saved_by_us(core(&state).ok().as_deref(), p);
    let kind = p.extension().and_then(|e| e.to_str());
    if !ours || !matches!(kind, Some("html" | "pdf")) {
        return Err("WP Sites HQ only opens the reports it saved.".into());
    }
    open_detached(p.as_ref()).map_err(|e| e.to_string())
}

#[tauri::command]
fn gsc_status(state: State<'_, AppCore>) -> Res<GscStatus> {
    core(&state)?.gsc_status().map_err(|e| e.to_string())
}

#[tauri::command]
fn gsc_set_client(state: State<'_, AppCore>, id: String, secret: String) -> Res<GscStatus> {
    core(&state)?
        .gsc_set_client(&id, &secret)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn gsc_connect(state: State<'_, AppCore>) -> Res<GscStatus> {
    let core = core(&state)?;
    let r = core.gsc_connect(browser).await;
    done(&core, None, "Connected Google Search Console", r)
}

#[tauri::command]
fn gsc_forget(state: State<'_, AppCore>) -> Res<GscStatus> {
    let core = core(&state)?;
    let r = core.gsc_forget();
    done(
        &core,
        None,
        "Removed the Google Search Console connection",
        r,
    )
}

#[tauri::command]
fn sites_import(state: State<'_, AppCore>, text: String) -> Res<Imported> {
    core(&state)?.import(&text).map_err(|e| e.to_string())
}

/// The sites in a CSV file or a MainWP export. Nothing is added yet.
#[tauri::command]
fn site_list_read(state: State<'_, AppCore>, text: String) -> Res<Vec<Line>> {
    core(&state)?
        .read_site_list(&text)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn site_list_add(state: State<'_, AppCore>, list: Vec<Line>) -> Res<usize> {
    let core = core(&state)?;
    let r = core.add_site_list(&list);
    let what = match &r {
        Ok(1) => "Added 1 site from a file".to_string(),
        Ok(n) => format!("Added {n} sites from a file"),
        Err(_) => "Add sites from a file".into(),
    };
    done(&core, None, &what, r)
}

#[tauri::command]
fn onboarding_get(state: State<'_, AppCore>) -> Res<Onboarding> {
    core(&state)?.onboarding().map_err(|e| e.to_string())
}

#[tauri::command]
fn onboarding_save(state: State<'_, AppCore>, at: Onboarding) -> Res<Onboarding> {
    core(&state)?
        .save_onboarding(&at)
        .map_err(|e| e.to_string())
}

/// Show a saved file in the file manager.
#[tauri::command]
fn file_show(state: State<'_, AppCore>, path: String) -> Res<()> {
    let p = std::path::Path::new(&path);
    if !saved_by_us(core(&state).ok().as_deref(), p) {
        return Err("WP Sites HQ only shows the files it saved.".into());
    }
    let folder = p
        .parent()
        .filter(|_| p.is_file())
        .ok_or("That file isn't there any more.")?;
    open_detached(folder.as_ref()).map_err(|e| e.to_string())
}

#[tauri::command]
async fn content_search(state: State<'_, AppCore>, query: String) -> Res<ContentFound> {
    core(&state)?
        .search_content(&query)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn bundles_list(state: State<'_, AppCore>) -> Res<Vec<Bundle>> {
    core(&state)?.bundles().map_err(|e| e.to_string())
}

#[tauri::command]
fn bundle_save(state: State<'_, AppCore>, bundle: Bundle) -> Res<Bundle> {
    core(&state)?
        .save_bundle(&bundle)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn bundle_delete(state: State<'_, AppCore>, id: i64) -> Res<()> {
    core(&state)?.delete_bundle(id).map_err(|e| e.to_string())
}

/// A zip the person picked, kept for an install job.
#[tauri::command]
fn zip_stage(state: State<'_, AppCore>, name: String, data: String) -> Res<Staged> {
    core(&state)?
        .stage_zip_base64(&name, &data)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn monitors_list(state: State<'_, AppCore>) -> Res<Vec<Monitor>> {
    let core = core(&state)?;
    blocking(move || core.monitors().map_err(|e| e.to_string())).await
}

/// Check every home page and look up every domain now; with `id`, only that site's.
/// Answers once each home page is settled, retries included.
#[tauri::command]
async fn monitors_check(state: State<'_, AppCore>, id: Option<i64>) -> Res<()> {
    match id {
        Some(id) => core(&state)?
            .check_monitor(id)
            .await
            .map_err(|e| e.to_string()),
        None => {
            core(&state)?.check_monitors(true).await;
            Ok(())
        }
    }
}

#[tauri::command]
async fn pagespeed_run(state: State<'_, AppCore>, id: i64) -> Res<PageSpeed> {
    core(&state)?
        .run_pagespeed(id)
        .await
        .map_err(|e| e.to_string())
}

/// Open a link from an outside feed (a vulnerability report) in the browser.
#[tauri::command]
fn link_open(state: State<'_, AppCore>, url: String, site: Option<i64>) -> Res<()> {
    if !link_scheme_ok(&url, site) {
        return Err("Only https links open from WP Sites HQ.".into());
    }
    // A site's own link must point at that site.
    if let Some(id) = site {
        core(&state)?
            .link_on_site(id, &url)
            .map_err(|e| e.to_string())?;
    }
    browser(&url).map_err(|e| e.to_string())
}

/// https, or http for a local test site.
fn link_scheme_ok(url: &str, site: Option<i64>) -> bool {
    // A typed address follows the same rule as adding it: plain http only on this computer or network.
    url.starts_with("https://")
        || (url.starts_with("http://")
            && (site.is_some() || monks_core::sites::normalize_url(url).is_ok()))
}

/// The window only ever shows the app's own pages: a link in site content can't take it elsewhere.
fn app_page(url: &tauri::Url) -> bool {
    match (url.scheme(), url.host_str()) {
        ("tauri", Some("localhost")) => true,
        ("http" | "https", Some("tauri.localhost")) => true, // Windows
        ("http", Some("localhost")) => cfg!(debug_assertions) && url.port() == Some(1420), // devUrl
        _ => url.as_str() == "about:blank",
    }
}

#[tauri::command]
fn security_list(state: State<'_, AppCore>) -> Res<Vec<Report>> {
    core(&state)?.security_reports().map_err(|e| e.to_string())
}

/// Everything known about one version of WordPress.
#[tauri::command]
async fn security_wordpress(state: State<'_, AppCore>, version: String) -> Res<Vec<Advisory>> {
    core(&state)?
        .wordpress_problems(&version)
        .await
        .map_err(|e| e.to_string())
}

/// Scan one site, or every site.
#[tauri::command]
async fn security_scan(state: State<'_, AppCore>, id: Option<i64>) -> Res<()> {
    let core = core(&state)?;
    match id {
        Some(id) => core
            .scan_security(id)
            .await
            .map(drop)
            .map_err(|e| e.to_string()),
        None => {
            core.scan_all_security(false).await;
            Ok(())
        }
    }
}

/// Whether the system starts WP Sites HQ with this computer. Always the system's
/// own answer: people change it there too.
#[tauri::command(async)]
fn autostart_get(app: AppHandle) -> Res<bool> {
    let on = app.autolaunch().is_enabled().map_err(|e| {
        format!(
            "Couldn't read whether WP Sites HQ starts with this computer. Your system said: {e}"
        )
    })?;
    // The plugin only looks for the entry; GNOME and KDE keep it and mark it off.
    #[cfg(target_os = "linux")]
    let on = on
        && !app.path().home_dir().is_ok_and(|home| {
            let entry = format!(".config/autostart/{}.desktop", app.package_info().name);
            std::fs::read_to_string(home.join(entry)).is_ok_and(|e| marked_off(&e))
        });
    Ok(on)
}

/// Whether a desktop's own startup settings switched this autostart entry off.
#[cfg(target_os = "linux")]
fn marked_off(entry: &str) -> bool {
    entry.lines().any(|l| {
        let l = l.replace(' ', "").to_lowercase();
        l == "hidden=true" || l == "x-gnome-autostart-enabled=false"
    })
}

/// Answers with what the system says after the change.
#[tauri::command(async)]
fn autostart_set(app: AppHandle, on: bool) -> Res<bool> {
    let auto = app.autolaunch();
    let said = if on { auto.enable() } else { auto.disable() };
    said.map_err(|e| {
        let what = if on { "turn on" } else { "turn off" };
        format!("Couldn't {what} starting with this computer. Your system said: {e}")
    })?;
    match autostart_get(app.clone())? {
        now if now == on => Ok(now),
        _ => Err(
            "Your system didn't keep the change. Look for WP Sites HQ in its startup apps.".into(),
        ),
    }
}

/// How the system starts the app: in the tray, without its window.
const HIDDEN: &str = "--hidden";

/// Left in the data folder when an update restarts the app with its window open:
/// the restart repeats `--hidden`, and the window should still come back.
fn window_mark() -> Option<std::path::PathBuf> {
    paths::data_dir().ok().map(|d| d.join("show-window"))
}

/// Whether this desktop shows tray icons now. Adding an icon works without one, so ask.
#[cfg(target_os = "linux")]
fn tray_shown() -> bool {
    const WATCHER: &str = "org.kde.StatusNotifierWatcher";
    const PATH: &str = "/StatusNotifierWatcher";
    const HOST: &str = "IsStatusNotifierHostRegistered";
    const GET: &str = "org.freedesktop.DBus.Properties.Get";
    let asks: [(&str, &[&str]); 2] = [
        (
            "busctl",
            &["--user", "get-property", WATCHER, PATH, WATCHER, HOST],
        ),
        (
            "gdbus",
            &[
                "call",
                "--session",
                "--timeout",
                "2",
                "--dest",
                WATCHER,
                "--object-path",
                PATH,
                "--method",
                GET,
                WATCHER,
                HOST,
            ],
        ),
    ];
    asks.iter().any(|(cmd, args)| {
        let mut c = std::process::Command::new(cmd);
        surroundings::as_before(&mut c);
        c.args(*args).output().is_ok_and(|o| {
            o.status.success() && String::from_utf8_lossy(&o.stdout).contains("true")
        })
    })
}

#[cfg(not(target_os = "linux"))]
fn tray_shown() -> bool {
    true
}

/// Started in the tray: give the desktop time to draw one after sign-in, and
/// open the window when it has none, so the app is never out of reach.
fn window_unless_tray(app: AppHandle) {
    std::thread::spawn(move || {
        for _ in 0..20 {
            if app.tray_by_id("main").is_some() && tray_shown() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
        show_window(&app);
    });
}

/// The "still watching from the tray" notice was shown this run.
struct TrayHinted;

/// The tray's status line, changed as checks come in.
struct TrayStatus(MenuItem<tauri::Wry>);

fn show_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// The tray agent: closing the window leaves WP Sites HQ watching the
/// sites from here; Quit stops it. Linux trays show only the menu, so the
/// menu opens the window too.
fn tray(app: &AppHandle, core: Arc<Core>) -> tauri::Result<()> {
    let status = MenuItem::with_id(app, "status", "Checking your sites", false, None::<&str>)?;
    let open = MenuItem::with_id(app, "open", "Open WP Sites HQ", true, None::<&str>)?;
    let check = MenuItem::with_id(app, "check", "Load every home page now", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit WP Sites HQ", true, None::<&str>)?;
    let line = PredefinedMenuItem::separator(app)?;
    let line2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&status, &line, &open, &check, &line2, &quit])?;
    let icon = app
        .default_window_icon()
        .cloned()
        .ok_or(tauri::Error::InvalidIcon(std::io::Error::other(
            "no window icon",
        )))?;
    tauri::tray::TrayIconBuilder::with_id("main")
        .icon(icon)
        .tooltip("WP Sites HQ")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let tauri::tray::TrayIconEvent::Click {
                button: tauri::tray::MouseButton::Left,
                button_state: tauri::tray::MouseButtonState::Up,
                ..
            } = event
            {
                show_window(tray.app_handle());
            }
        })
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "open" => show_window(app),
            "check" => {
                let core = core.clone();
                tauri::async_runtime::spawn(async move { core.check_monitors(true).await });
            }
            "quit" => {
                let (core, app) = (core.clone(), app.clone());
                may_leave(&app.clone(), Some(&core.clone()), move || {
                    // Let in-flight site work finish, then go.
                    tauri::async_runtime::spawn(async move {
                        core.finish().await;
                        app.exit(0);
                    });
                });
            }
            _ => {}
        })
        .build(app)?;
    app.manage(TrayStatus(status));
    Ok(())
}

/// A site is being switched to its backup: closing the app then leaves it halfway, so a person is asked first.
fn may_leave(app: &AppHandle, core: Option<&Core>, go: impl FnOnce() + Send + 'static) {
    let Some(site) = core.and_then(Core::switching) else {
        return go();
    };
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    app.dialog()
        .message(format!(
            "{site} is being switched to its backup, which takes a few minutes. If you quit now, its visitors may see a maintenance page until you open WP Sites HQ again."
        ))
        .title("Quit during a restore?")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Quit anyway".into(),
            "Wait until it is done".into(),
        ))
        .show(move |quit| {
            if quit {
                go();
            }
        });
}

/// The tray line, changed as checks come in.
fn monitors_changed(app: &AppHandle, core: &Core) {
    let (Ok(monitors), Ok(sites)) = (core.monitors(), core.sites()) else {
        return;
    };
    let names: Vec<(i64, &str)> = sites.iter().map(|s| (s.id, s.name.as_str())).collect();
    let line = monks_core::monitor::tray_line(&monitors, &names);
    if let Some(status) = app.try_state::<TrayStatus>() {
        let _ = status.0.set_text(&line);
    }
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(format!("WP Sites HQ: {line}")));
    }
}

/// What is new since the last notice, handed to `show`. The core saved it as told first, so
/// closing the app in between loses one notice and never repeats one.
fn tell(core: &Core, show: impl FnOnce(Notice)) {
    if let Some(n) = core.alerts_to_tell() {
        show(n);
    }
}

fn show_notice(app: &AppHandle, n: Notice) -> tauri_plugin_notification::Result<()> {
    app.notification()
        .builder()
        .title(n.title)
        .body(n.body)
        .show()
}

/// Whether something on this desktop shows notices. The notification plugin shows them in the
/// background and never says when nothing did. `None`: no way to ask.
#[cfg(target_os = "linux")]
fn notices_shown() -> Option<bool> {
    const NAME: &str = "org.freedesktop.Notifications";
    const PATH: &str = "/org/freedesktop/Notifications";
    let method = format!("{NAME}.GetServerInformation");
    let asks: [(&str, &[&str]); 2] = [
        (
            "busctl",
            &[
                "--user",
                "--timeout=3",
                "call",
                NAME,
                PATH,
                NAME,
                "GetServerInformation",
            ],
        ),
        (
            "gdbus",
            &[
                "call",
                "--session",
                "--timeout",
                "3",
                "--dest",
                NAME,
                "--object-path",
                PATH,
                "--method",
                &method,
            ],
        ),
    ];
    asks.iter()
        .filter_map(|(cmd, args)| {
            let mut c = std::process::Command::new(cmd);
            surroundings::as_before(&mut c);
            c.args(*args).output().ok()
        })
        .map(|o| o.status.success())
        .reduce(|a, b| a || b)
}

#[cfg(not(target_os = "linux"))]
fn notices_shown() -> Option<bool> {
    None
}

const BLOCKED: &str =
    "Your system blocks notices from WP Sites HQ. Allow them in its notification settings.";

/// The test notice, or why the person won't see it.
fn test_notice<E>(shown: Option<bool>, show: impl FnOnce(Notice) -> Result<(), E>) -> Res<()> {
    let notice = Notice {
        title: "WP Sites HQ".into(),
        body: "WP Sites HQ can reach you. This is a test.".into(),
    };
    if shown == Some(false) || show(notice).is_err() {
        return Err(BLOCKED.into());
    }
    Ok(())
}

#[tauri::command(async)]
fn notice_test(app: AppHandle) -> Res<()> {
    test_notice(notices_shown(), |n| show_notice(&app, n))
}

/// The program with this system's notification settings, or None when there is no known way in.
#[cfg(target_os = "linux")]
fn notice_settings() -> Option<std::process::Command> {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let (cmd, page) = match desktop.to_uppercase() {
        d if d.contains("GNOME") => ("gnome-control-center", "notifications"),
        d if d.contains("KDE") => ("systemsettings", "kcm_notifications"),
        _ => return None,
    };
    let paths = std::env::var_os("PATH")?;
    let found = std::env::split_paths(&paths).any(|d| d.join(cmd).is_file());
    let mut c = std::process::Command::new(cmd);
    surroundings::as_before(&mut c);
    c.arg(page);
    found.then_some(c)
}

/// Whether the system's notification settings can be opened from here; `open` opens them.
#[tauri::command(async)]
fn notice_settings_open(open: bool) -> Res<bool> {
    #[cfg(target_os = "linux")]
    {
        let Some(mut c) = notice_settings() else {
            return Ok(false);
        };
        if open {
            let mut child = c.spawn().map_err(|e| format!("They didn't open: {e}"))?;
            std::thread::spawn(move || child.wait());
        }
    }
    #[cfg(not(target_os = "linux"))]
    if open {
        const PAGE: &str = if cfg!(windows) {
            "ms-settings:notifications"
        } else {
            "x-apple.systempreferences:com.apple.Notifications-Settings.extension"
        };
        open_detached(PAGE.as_ref()).map_err(|e| format!("They didn't open: {e}"))?;
    }
    Ok(true)
}

/// The open alerts, or with `past` the ones that are over.
#[tauri::command]
fn alerts_list(state: State<'_, AppCore>, past: bool) -> Res<Vec<Alert>> {
    core(&state)?.alerts(past).map_err(|e| e.to_string())
}

#[tauri::command]
fn alerts_seen(state: State<'_, AppCore>) -> Res<()> {
    core(&state)?.alerts_seen().map_err(|e| e.to_string())
}

/// "Don't remind me", or its undo.
#[tauri::command]
fn alert_hide(state: State<'_, AppCore>, id: i64, on: bool) -> Res<()> {
    core(&state)?.hide_alert(id, on).map_err(|e| e.to_string())
}

/// Where alerts go outside the app. Never with a password, a webhook address or a bot's token.
#[tauri::command]
fn channels_list(state: State<'_, AppCore>) -> Res<Vec<Channel>> {
    core(&state)?.channels_list().map_err(|e| e.to_string())
}

/// With `test` it is saved only when a test went out. Without `secret` the saved one stays.
#[tauri::command]
async fn channel_save(
    state: State<'_, AppCore>,
    channel: Edit,
    secret: Option<String>,
    test: bool,
) -> Res<()> {
    let core = core(&state)?;
    core.channel_save(channel, secret, test)
        .await
        .map_err(|e| e.to_string())?;
    done(&core, None, "Saved where alerts are sent", Ok(()))
}

#[tauri::command]
async fn channel_test(state: State<'_, AppCore>, id: i64) -> Res<()> {
    let core = core(&state)?;
    core.channel_test(id).await.map_err(|e| e.to_string())
}

#[tauri::command]
fn channel_set_on(state: State<'_, AppCore>, id: i64, on: bool) -> Res<()> {
    let core = core(&state)?;
    let r = core.channel_set_on(id, on);
    let what = if on {
        "Turned on a place alerts are sent to"
    } else {
        "Turned off a place alerts are sent to"
    };
    done(&core, None, what, r)
}

#[tauri::command]
fn channel_delete(state: State<'_, AppCore>, id: i64) -> Res<()> {
    let core = core(&state)?;
    let r = core.channel_delete(id);
    done(&core, None, "Deleted a place alerts are sent to", r)
}

/// Check a Telegram bot. The core keeps its token until the channel is saved or the dialog closes.
#[tauri::command]
async fn telegram_start(
    state: State<'_, AppCore>,
    token: Option<String>,
    id: Option<i64>,
) -> Res<Bot> {
    let core = core(&state)?;
    core.telegram_start(token, id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn telegram_wait(state: State<'_, AppCore>) -> Res<Looked> {
    let core = core(&state)?;
    core.telegram_wait().await.map_err(|e| e.to_string())
}

#[tauri::command]
fn telegram_stop(state: State<'_, AppCore>) -> Res<()> {
    core(&state)?.telegram_stop();
    Ok(())
}

const TITLE_BAR: f64 = 40.0;

/// The window's size on a screen with this much room, all in logical pixels: what the first
/// steps are drawn for, or as much of it as fits under the title bar.
fn window_size(width: f64, height: f64) -> (f64, f64) {
    (width.min(1280.0), (height - TITLE_BAR).min(800.0))
}

fn fit_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main")
        && let Ok(Some(screen)) = w.primary_monitor()
    {
        let scale = screen.scale_factor();
        let room = screen.work_area().size.to_logical::<f64>(scale);
        let corner = screen.work_area().position.to_logical::<f64>(scale);
        let (width, height) = window_size(room.width, room.height);
        let _ = w.set_size(tauri::LogicalSize::new(width, height));
        // Not `center()`: on Linux a window that was never shown has no size yet to centre by.
        let _ = w.set_position(tauri::LogicalPosition::new(
            corner.x + (room.width - width) / 2.0,
            corner.y + ((room.height - height) / 2.0 - TITLE_BAR / 2.0).max(0.0),
        ));
    }
}

fn main() {
    let updated = window_mark().is_some_and(|m| std::fs::remove_file(m).is_ok());
    let hidden = std::env::args().any(|a| a == HIDDEN) && !updated;
    let core = tauri::async_runtime::block_on(async {
        let home = paths::data_dir().map_err(|e| e.to_string())?;
        let opts = Options {
            headless: false,
            keychain: vault::os_keychain().map_err(|e| e.to_string()),
            ..Default::default()
        };
        // A headless core (`wpshq core`, or one the CLI started) finishes and hands over.
        Core::start_or_take_over(&home, opts)
            .await
            .map_err(|e| e.to_string())
    });
    // Already running: that one shows its window, and this one goes. The system's own
    // start changes nothing.
    if core.is_err()
        && let Ok(home) = paths::data_dir()
    {
        let ask = if hidden { "status" } else { "app.show" };
        let open = ipc::call(&home, ask, Value::Null);
        // A core without a window (the command line tool's) can't show one: say so in ours.
        if tauri::async_runtime::block_on(open).is_ok_and(|s| s["headless"] != true) {
            return;
        }
    }
    let background = core.clone().ok();
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::Builder::new().arg(HIDDEN).build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri::plugin::Builder::<tauri::Wry>::new("stay-in-app")
                .on_navigation(|_, url| app_page(url))
                .build(),
        )
        .manage(AppCore(core))
        .manage(Sending::default())
        .manage(reports::OpenReport::default())
        .manage(update::Updates::default())
        .on_window_event(|window, event| {
            // With a tray, closing the window keeps the sites watched.
            if let WindowEvent::CloseRequested { api, .. } = event
                && window.app_handle().tray_by_id("main").is_some()
            {
                api.prevent_close();
                let _ = window.hide();
                let app = window.app_handle();
                if app.try_state::<TrayHinted>().is_none() {
                    app.manage(TrayHinted);
                    let none = self::core(&app.state::<AppCore>())
                        .is_ok_and(|c| c.sites().is_ok_and(|s| s.is_empty()));
                    let (title, body) = if none {
                        (
                            "WP Sites HQ is still open",
                            "Open it again from the tray. To close it, choose Quit in the tray menu.",
                        )
                    } else {
                        (
                            "WP Sites HQ is still watching your sites",
                            "It keeps checking them from the tray. To stop, choose Quit in the tray menu.",
                        )
                    };
                    let _ = app.notification().builder().title(title).body(body).show();
                }
            } else if let WindowEvent::CloseRequested { api, .. } = event {
                // No tray: closing the window quits.
                let app = window.app_handle().clone();
                let core = self::core(&app.state::<AppCore>()).ok();
                if core.as_ref().is_some_and(|c| c.switching().is_some()) {
                    api.prevent_close();
                    may_leave(&app.clone(), core.as_deref(), move || app.exit(0));
                }
            }
        })
        .setup(move |app| {
            let watching = background.is_some();
            // New versions: at start, then every six hours, window open or not.
            let handle = app.handle().clone();
            let core = background.clone();
            tauri::async_runtime::spawn(update::every(update::EVERY, move || {
                let (app, core) = (handle.clone(), core.clone());
                async move {
                    // Offline: quiet, the next round tries again.
                    let _ = update::check(&app, core).await;
                }
            }));
            if let Some(core) = background {
                // Before the window asks for them: it says which changes the last run was in the middle of.
                let _ = core.close_unfinished_jobs();
                let handle = app.handle().clone();
                // No tray (no tray host on this desktop): closing the window quits, as before.
                if let Err(e) = tray(&handle, core.clone()) {
                    eprintln!("WP Sites HQ couldn't add its tray icon: {e}");
                }
                tauri::async_runtime::spawn(async move {
                    let mut changed = core.subscribe();
                    // Renew every grant, then check sites every 15 minutes.
                    core.start_background();
                    use monks_core::Changed;
                    use tokio::sync::broadcast::error::RecvError;
                    loop {
                        let events = match changed.recv().await {
                            Ok(c) => vec![c],
                            // Missed some: reload everything.
                            Err(RecvError::Lagged(_)) => {
                                vec![
                                    Changed::Sites,
                                    Changed::Inventory,
                                    Changed::Jobs,
                                    Changed::Activity,
                                    Changed::Security,
                                    Changed::Monitors,
                                    Changed::Alerts,
                                    Changed::Channels,
                                    Changed::Backups,
                                    Changed::Reports,
                                ]
                            }
                            Err(RecvError::Closed) => break,
                        };
                        for c in events {
                            if c == Changed::Show {
                                show_window(&handle);
                                continue;
                            }
                            if c == Changed::Monitors {
                                monitors_changed(&handle, &core);
                            }
                            if matches!(c, Changed::Monitors | Changed::Alerts) {
                                tell(&core, |n| drop(show_notice(&handle, n)));
                            }
                            let _ = handle.emit(c.event(), ());
                        }
                    }
                });
            }
            fit_window(app.handle());
            // Hidden only with a core that runs: a problem at start is shown.
            if hidden && watching {
                window_unless_tray(app.handle().clone());
            } else {
                show_window(app.handle());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            core_status,
            sites_list,
            site_icon,
            pictures_of,
            picture,
            pictures_browser,
            pictures_seen,
            pictures_delete,
            picture_open_page,
            package_icon,
            package_icons,
            groups_list,
            site_add_oauth,
            site_add_basic,
            sign_in_cancel,
            site_sign_in_again,
            site_connect_plugin,
            plugin_download,
            check_start,
            check_stop,
            check_report,
            site_remove,
            site_remove_with_backups,
            backups::backups_list,
            backups::backups_of,
            backups::backup_look,
            backups::backup_look_again,
            backups::backup_look_stop,
            backups::backups_leave_out,
            backups::backup_leave_out,
            backups::backup_zips_said,
            backups::backup_big_folders,
            backups::backup_left,
            backups::backup_left_save,
            backups::backup_start,
            backups::backup_stop,
            backups::backup_check,
            backups::backup_delete,
            backups::backup_recovery_key,
            backups::backup_key_saved,
            backups::backup_choose_folder,
            backups::backup_plan,
            backups::backup_keep,
            backups::backups_to_go,
            backups::backups_keep,
            backups::backups_before_update,
            backups::backup_folder_open,
            backups::backup_folder_take,
            backups::restore_list,
            backups::restore_look,
            backups::restore_start,
            backups::restore_save_file,
            backups::restore_uploaded,
            backups::restore_hand_look,
            backups::restore_confirm,
            backups::restore_password,
            backups::restore_stop,
            backups::restore_continue,
            backups::restore_undo,
            backups::restore_keep,
            backups::restore_discard,
            backups::restore_undo_look,
            backups::restore_undo_files,
            backups::restore_undo_look_stop,
            site_check,
            site_open,
            site_set_group,
            site_set_tags,
            site_set_check_pages,
            site_set_folder,
            site_add_note,
            site_delete_note,
            inventory_list,
            inventory_refresh,
            plugin_versions,
            plugin_search,
            job_start,
            job_run_now,
            job_cancel,
            rules_list,
            rule_add,
            rule_remove,
            site_set_rules,
            package_changes,
            job_get,
            jobs_list,
            content_types,
            content_list,
            content_get,
            content_terms,
            content_create,
            content_edit,
            content_trash,
            content_revisions,
            content_restore_revision,
            content_untrash,
            content_acf,
            content_acf_save,
            media_list,
            media_get,
            media_upload,
            media_replace,
            media_stop,
            media_update,
            media_restore_file,
            media_trash,
            media_import,
            clients_list,
            client_save,
            client_delete,
            site_set_client,
            costs_list,
            cost_save,
            cost_delete,
            app_settings_get,
            app_settings_save,
            app_update_status,
            app_update_check,
            app_update_install,
            sites_export,
            sites_import,
            site_list_read,
            site_list_add,
            onboarding_get,
            onboarding_save,
            file_show,
            content_search,
            bundles_list,
            bundle_save,
            bundle_delete,
            zip_stage,
            users_list,
            user_create,
            user_set_role,
            user_delete,
            user_reset,
            comments_list,
            comment_moderate,
            comment_reply,
            site_login,
            cm_controls,
            cm_set_feature,
            cm_set_setting,
            cm_activity,
            cm_undo,
            cm_approvals,
            cm_reports,
            reports::report_open,
            reports::report_draw,
            reports::report_page,
            reports::report_save,
            reports::reports_list,
            reports::report_own_branding,
            reports::report_logo,
            reports::report_example,
            reports::report_branding,
            schedules::schedules_list,
            schedules::schedule_save,
            schedules::runs_list,
            schedules::run_look,
            schedules::run_send,
            schedules::run_make,
            schedules::run_make_again,
            schedules::run_use,
            schedules::run_dismiss,
            schedules::run_mark_sent,
            schedules::run_save,
            site_tools::links_list,
            site_tools::link_replace,
            site_tools::link_undo,
            site_tools::links_rescan,
            site_tools::emails_list,
            site_tools::email_resend,
            site_tools::tasks_list,
            site_tools::task_run,
            site_tools::task_delete,
            site_tools::task_undo,
            site_tools::snippets_list,
            site_tools::snippet_open,
            site_tools::site_tools_left,
            file_open,
            gsc_status,
            gsc_set_client,
            gsc_connect,
            gsc_forget,
            store_products,
            store_overview,
            cm_approval_open,
            agent_access_on,
            agent_access_off,
            plans_waiting,
            plan_confirm,
            plan_decline,
            activity_list,
            security_list,
            security_scan,
            security_wordpress,
            link_open,
            monitors_list,
            monitors_check,
            pagespeed_run,
            alerts_list,
            alerts_seen,
            alert_hide,
            channels_list,
            channel_save,
            channel_test,
            channel_set_on,
            channel_delete,
            telegram_start,
            telegram_wait,
            telegram_stop,
            notice_test,
            notice_settings_open,
            autostart_get,
            autostart_set,
        ])
        .build(tauri::generate_context!())
        .expect("WP Sites HQ couldn't open its window")
        .run(|app, event| match event {
            // However the app closes, the browser that takes pictures goes with it.
            tauri::RunEvent::Exit => {
                if let Ok(core) = self::core(&app.state::<AppCore>()) {
                    core.end_pictures();
                }
            }
            // macOS starts no second copy: opening the app again says so here.
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => show_window(app),
            _ => {}
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// More than a busy computer needs for what these tests start.
    #[cfg(target_os = "linux")]
    const LONG: std::time::Duration = std::time::Duration::from_secs(60);

    /// Runs this test again as a program inside an AppImage, with a list the start of that one added to.
    #[cfg(target_os = "linux")]
    #[test]
    fn what_opens_a_link_has_nothing_of_the_appimage() {
        const SAID: &str = "WPSHQ_TEST_SAID";
        if std::env::var_os(SAID).is_some() {
            let mut c = std::process::Command::new("/bin/sh");
            c.args([
                "-c",
                "echo \"$XDG_CONFIG_DIRS|$APPDIR|\" > \"$WPSHQ_TEST_SAID\"",
            ]);
            return hand_over(vec![c], LONG).unwrap();
        }
        let dir = tempfile::tempdir().unwrap();
        let said = dir.path().join("said");
        let exe = std::env::current_exe().unwrap();
        let mount = exe.parent().unwrap();
        let ran = std::process::Command::new(&exe)
            .args([
                "--exact",
                "tests::what_opens_a_link_has_nothing_of_the_appimage",
            ])
            .env("APPDIR", mount)
            .env(
                "XDG_CONFIG_DIRS",
                format!("{}/etc:/etc/mine", mount.display()),
            )
            .env(SAID, &said)
            .output()
            .unwrap();
        assert!(ran.status.success(), "{ran:?}");
        assert_eq!(std::fs::read_to_string(&said).unwrap(), "/etc/mine||\n");
    }

    /// What opens a link: one that isn't there and one that refuses give way to the next, and that one gets no more of
    /// this app than its surroundings from before.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_link_goes_to_the_first_program_that_takes_it() {
        let dir = tempfile::tempdir().unwrap();
        let sh = |script: &str| {
            let mut c = std::process::Command::new("/bin/sh");
            c.args(["-c", script]).current_dir(dir.path());
            c
        };
        let gone = || std::process::Command::new("/nowhere/opener");
        let ways = vec![
            gone(),
            sh("touch refused; exit 3"),
            sh("touch took"),
            sh("touch too_many"),
        ];
        hand_over(ways, LONG).unwrap();
        let is = |name: &str| dir.path().join(name).exists();
        assert_eq!(
            (is("refused"), is("took"), is("too_many")),
            (true, true, false)
        );
        // One that stays, as a browser does, isn't waited for.
        let since = std::time::Instant::now();
        hand_over(vec![sh("exec sleep 90")], Default::default()).unwrap();
        assert!(since.elapsed() < LONG);
        let e = hand_over(vec![gone(), sh("exit 3")], LONG).unwrap_err();
        assert!(e.to_string().contains("exit status: 3"), "{e}");
        assert!(hand_over(vec![], LONG).is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn an_autostart_entry_the_desktop_switched_off_is_off() {
        let entry = "[Desktop Entry]\nType=Application\nExec=wp-sites-hq --hidden\n";
        assert!(!marked_off(entry));
        assert!(!marked_off(&format!(
            "{entry}X-GNOME-Autostart-enabled=true"
        )));
        assert!(marked_off(&format!(
            "{entry}X-GNOME-Autostart-enabled=false"
        )));
        assert!(marked_off(&format!("{entry}Hidden=true")));
    }

    /// No test shows a real notice: what would show one is passed in.
    #[test]
    fn a_test_notice_says_when_the_system_shows_none() {
        let mut seen = None;
        let show = |n: Notice| {
            seen = Some(n.body);
            Ok::<_, ()>(())
        };
        assert_eq!(test_notice(Some(true), show), Ok(()));
        assert_eq!(
            seen.as_deref(),
            Some("WP Sites HQ can reach you. This is a test.")
        );
        assert_eq!(test_notice(None, |_| Ok::<_, ()>(())), Ok(()));
        assert_eq!(test_notice(None, |_| Err(())), Err(BLOCKED.into()));
        let never = |_| -> Result<(), ()> { panic!("nobody would see it") };
        assert_eq!(test_notice(Some(false), never), Err(BLOCKED.into()));
    }

    #[test]
    fn the_window_fits_small_screens() {
        assert_eq!(window_size(2560.0, 1400.0), (1280.0, 800.0));
        // 1280 x 720, with and without a 48 px panel.
        assert_eq!(window_size(1280.0, 720.0), (1280.0, 680.0));
        assert_eq!(window_size(1280.0, 672.0), (1280.0, 632.0));
        assert_eq!(window_size(1024.0, 768.0), (1024.0, 728.0));
    }

    #[test]
    fn the_window_stays_on_the_apps_own_pages() {
        let page = |u: &str| app_page(&u.parse().unwrap());
        assert!(page("tauri://localhost/index.html") && page("http://tauri.localhost/"));
        for away in [
            "https://evil.example/",
            "https://mc-a.local/wp-admin/",
            "tauri://evil/",
            "file:///etc/passwd",
            "http://localhost:8787/",
        ] {
            assert!(!page(away), "{away}");
        }
        assert_eq!(page("http://localhost:1420/"), cfg!(debug_assertions));
    }

    #[test]
    fn http_links_open_only_for_a_sites_own_address() {
        assert!(link_scheme_ok("https://x.test/", None));
        assert!(!link_scheme_ok("http://example.com/", None));
        assert!(link_scheme_ok("http://mc-a.local/wp-admin/", None));
        assert!(link_scheme_ok(
            "http://mc-a.local/?p=1&preview=true",
            Some(1)
        ));
        assert!(!link_scheme_ok("javascript:alert(1)", Some(1)));
    }

    #[test]
    fn only_web_links_and_our_own_files_open() {
        for bad in [
            "smb://host/x",
            "file:///etc/passwd",
            "search-ms:query=x",
            "javascript:1",
        ] {
            assert!(browser(bad).is_err(), "{bad}");
        }
        assert!(is_web("https://mc-a.local/wp-admin/") && is_web("http://localhost:8881"));
        let d = paths::downloads().unwrap();
        assert!(saved_by_us(None, &d.join("report.pdf")));
        assert!(!saved_by_us(None, &d.join("sub").join("report.pdf")));
        assert!(!saved_by_us(None, std::path::Path::new("/etc/passwd")));
    }
}
