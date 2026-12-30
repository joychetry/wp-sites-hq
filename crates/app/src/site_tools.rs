// SPDX-License-Identifier: GPL-3.0-or-later
//! The Site tools page: Classic Monks Pro's lists and the few changes to them. Only the
//! window has these, and there is no command that runs just any tool. The core writes each
//! change down itself.

use monks_core::site_tools::{Changed, Emails, LinkRow, List, SnippetRow, Tasks};
use tauri::State;

use super::reports::said;
use super::{AppCore, Res, browser, core};

#[tauri::command]
pub async fn links_list(
    state: State<'_, AppCore>,
    site: i64,
    warnings: bool,
    offset: u32,
) -> Res<List<LinkRow>> {
    let list = core(&state)?.links_list(site, warnings, offset).await;
    list.map_err(said)
}

#[tauri::command]
pub async fn link_replace(state: State<'_, AppCore>, id: u64, new_url: String) -> Res<Changed> {
    let done = core(&state)?.link_replace(id, &new_url).await;
    done.map_err(said)
}

#[tauri::command]
pub async fn link_undo(state: State<'_, AppCore>, undo: u64) -> Res<()> {
    core(&state)?.link_undo(undo).await.map_err(said)
}

#[tauri::command]
pub async fn links_rescan(state: State<'_, AppCore>, id: u64) -> Res<u64> {
    core(&state)?.links_rescan(id).await.map_err(said)
}

#[tauri::command]
pub async fn emails_list(
    state: State<'_, AppCore>,
    site: i64,
    status: String,
    search: String,
) -> Res<Emails> {
    let list = core(&state)?.emails_list(site, &status, &search).await;
    list.map_err(said)
}

#[tauri::command]
pub async fn email_resend(state: State<'_, AppCore>, id: u64) -> Res<()> {
    core(&state)?.email_resend(id).await.map_err(said)
}

#[tauri::command]
pub async fn tasks_list(state: State<'_, AppCore>, site: i64, search: String) -> Res<Tasks> {
    let list = core(&state)?.tasks_list(site, &search).await;
    list.map_err(said)
}

#[tauri::command]
pub async fn task_run(state: State<'_, AppCore>, id: u64) -> Res<()> {
    core(&state)?.task_run(id).await.map_err(said)
}

#[tauri::command]
pub async fn task_delete(state: State<'_, AppCore>, id: u64) -> Res<Changed> {
    core(&state)?.task_delete(id).await.map_err(said)
}

#[tauri::command]
pub async fn task_undo(state: State<'_, AppCore>, undo: u64) -> Res<()> {
    core(&state)?.task_undo(undo).await.map_err(said)
}

#[tauri::command]
pub async fn snippets_list(
    state: State<'_, AppCore>,
    site: i64,
    search: String,
) -> Res<List<SnippetRow>> {
    let list = core(&state)?.snippets_list(site, &search).await;
    list.map_err(said)
}

/// Open a snippet in the site's own Code Manager.
#[tauri::command]
pub async fn snippet_open(state: State<'_, AppCore>, site: i64, file: String) -> Res<()> {
    let url = core(&state)?.code_manager(site, &file).await;
    browser(&url.map_err(said)?).map_err(|e| e.to_string())
}

/// The page is closed: the core forgets what it listed.
#[tauri::command]
pub fn site_tools_left(state: State<'_, AppCore>) -> Res<()> {
    core(&state)?.site_tools_left();
    Ok(())
}
