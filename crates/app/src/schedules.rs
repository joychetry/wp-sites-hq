// SPDX-License-Identifier: GPL-3.0-or-later
//! Client reports made each month, and sending them. Only the window has these: an agent can
//! neither schedule a report nor send one.

use monks_core::paths;
use monks_core::report_schedule::{Edit, Look, Press, Run, Schedule};
use tauri::State;

use super::reports::{Edits, OpenReport, said};
use super::{AppCore, Res, blocking, core, done};

#[tauri::command]
pub fn schedules_list(state: State<'_, AppCore>) -> Res<Vec<Schedule>> {
    core(&state)?.schedules().map_err(said)
}

#[tauri::command]
pub fn schedule_save(state: State<'_, AppCore>, edit: Edit) -> Res<Schedule> {
    let core = core(&state)?;
    let r = core.schedule_save(&edit);
    done(&core, None, "Saved when a client's report is made", r)
}

#[tauri::command]
pub fn runs_list(state: State<'_, AppCore>) -> Res<Vec<Run>> {
    core(&state)?.report_runs().map_err(said)
}

#[tauri::command]
pub async fn run_look(state: State<'_, AppCore>, id: i64) -> Res<Look> {
    let core = core(&state)?;
    blocking(move || core.run_look(id).map_err(said)).await
}

/// The core writes this one down itself.
#[tauri::command]
pub async fn run_send(state: State<'_, AppCore>, id: i64, press: Press) -> Res<Run> {
    let core = core(&state)?;
    core.send_run(id, Some(press)).await.map_err(said)
}

#[tauri::command]
pub fn run_make(state: State<'_, AppCore>, client: i64, month: String) -> Res<()> {
    core(&state)?.run_make(client, &month).map_err(said)
}

#[tauri::command]
pub fn run_make_again(state: State<'_, AppCore>, id: i64) -> Res<()> {
    core(&state)?.run_make_again(id).map_err(said)
}

/// The open report, as a person changed it, becomes the file to look at and send.
#[tauri::command]
pub async fn run_use(
    state: State<'_, AppCore>,
    open: State<'_, OpenReport>,
    run: i64,
    id: u64,
    edits: Edits,
) -> Res<()> {
    let (core, o) = (core(&state)?, open.opened(id)?);
    let Edits { choices, branding } = edits;
    core.run_use(run, &o, choices, branding).await.map_err(said)
}

#[tauri::command]
pub fn run_dismiss(state: State<'_, AppCore>, id: i64, undo: bool) -> Res<Run> {
    core(&state)?.run_dismiss(id, undo).map_err(said)
}

#[tauri::command]
pub fn run_mark_sent(state: State<'_, AppCore>, id: i64) -> Res<()> {
    let core = core(&state)?;
    let r = core.run_mark_sent(id);
    done(&core, None, "Marked a client's report as sent", r)
}

/// A copy of the PDF in Downloads.
#[tauri::command]
pub async fn run_save(state: State<'_, AppCore>, id: i64) -> Res<String> {
    let core = core(&state)?;
    blocking(move || {
        let dir = paths::downloads().map_err(|e| e.to_string())?;
        core.run_save(id, &dir).map_err(said)
    })
    .await
}
