// SPDX-License-Identifier: GPL-3.0-or-later
//! The window's backup commands. There is no other way to them: not the socket, not the CLI, not an AI app.

use std::path::PathBuf;
use std::sync::Mutex;

use monks_core::backup::{
    First, Keep, Look, Opened, Overview, Plan, Restore, RestoreLook, UndoLook, What,
};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

use crate::{AppCore, Res, blocking, core};

#[tauri::command]
pub async fn backups_list(state: State<'_, AppCore>) -> Res<Overview> {
    let core = core(&state)?;
    blocking(move || core.backups().map_err(|e| e.to_string())).await
}

#[tauri::command]
pub async fn backup_look(state: State<'_, AppCore>, id: i64) -> Res<Look> {
    core(&state)?
        .look_at_backup(id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn backup_start(state: State<'_, AppCore>, id: i64) -> Res<i64> {
    core(&state)?.back_up(id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn backup_stop(state: State<'_, AppCore>, id: i64) -> Res<()> {
    core(&state)?.stop_backup(id);
    Ok(())
}

#[tauri::command]
pub async fn backup_check(state: State<'_, AppCore>, id: i64) -> Res<()> {
    core(&state)?.check_backup(id).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn backup_delete(state: State<'_, AppCore>, id: i64) -> Res<()> {
    let core = core(&state)?;
    blocking(move || core.delete_backup(id).map_err(|e| e.to_string())).await
}

#[tauri::command]
pub async fn backup_recovery_key(state: State<'_, AppCore>) -> Res<String> {
    let key = core(&state)?.recovery_key().map_err(|e| e.to_string())?;
    Ok(key.to_string())
}

#[tauri::command]
pub async fn backup_key_saved(state: State<'_, AppCore>) -> Res<()> {
    core(&state)?
        .recovery_key_saved()
        .map_err(|e| e.to_string())
}

/// The system's own dialog: the page never names a folder. `None` when it was closed without choosing.
async fn pick_folder(app: &AppHandle, title: &str) -> Res<Option<PathBuf>> {
    let mut dialog = app.dialog().file().set_title(title);
    if let Some(window) = app.get_webview_window("main") {
        dialog = dialog.set_parent(&window);
    }
    blocking(move || {
        let picked = dialog.blocking_pick_folder();
        let path = picked.map(|p| p.into_path().map_err(|e| e.to_string()));
        path.transpose()
    })
    .await
}

/// Where backups go from now on. The ones there are move there, which goes on after this answers.
#[tauri::command]
pub async fn backup_choose_folder(app: AppHandle, state: State<'_, AppCore>) -> Res<bool> {
    let core = core(&state)?;
    let Some(picked) = pick_folder(&app, "Choose a folder for backups").await? else {
        return Ok(false);
    };
    blocking(move || core.set_backup_folder(&picked).map_err(|e| e.to_string())).await?;
    Ok(true)
}

#[tauri::command]
pub async fn backup_plan(state: State<'_, AppCore>, id: i64, plan: Plan, agreed: usize) -> Res<()> {
    core(&state)?
        .set_backup_plan(id, plan, agreed)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn backup_keep(state: State<'_, AppCore>, id: i64, on: bool) -> Res<()> {
    let core = core(&state)?;
    blocking(move || core.keep_backup(id, on).map_err(|e| e.to_string())).await
}

/// How many backups would be deleted with these numbers, or if this site had a schedule.
#[tauri::command]
pub async fn backups_to_go(
    state: State<'_, AppCore>,
    keep: Option<Keep>,
    id: Option<i64>,
) -> Res<usize> {
    core(&state)?
        .backups_to_go(keep, id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn backups_keep(state: State<'_, AppCore>, keep: Keep, agreed: usize) -> Res<()> {
    core(&state)?
        .set_backup_keep(keep, agreed)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn backups_before_update(state: State<'_, AppCore>, first: First) -> Res<()> {
    core(&state)?
        .set_backup_first(first)
        .map_err(|e| e.to_string())
}

/// The folder a person opened, for when they type its key after that.
static PICKED: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Look into a backup folder of another computer. Without a key it asks for the folder. `None`: closed without one.
#[tauri::command]
pub async fn backup_folder_open(
    app: AppHandle,
    state: State<'_, AppCore>,
    key: Option<String>,
) -> Res<Option<Opened>> {
    let core = core(&state)?;
    if key.is_none() {
        let picked = pick_folder(&app, "Open a backup folder").await?;
        if picked.is_none() {
            return Ok(None);
        }
        *PICKED.lock().unwrap() = picked;
    }
    let Some(folder) = PICKED.lock().unwrap().clone() else {
        return Err("Choose the folder again.".into());
    };
    blocking(move || {
        core.open_backup_folder(&folder, key.as_deref())
            .map(Some)
            .map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn backup_folder_take(state: State<'_, AppCore>) -> Res<()> {
    let core = core(&state)?;
    blocking(move || core.take_over_backups().map_err(|e| e.to_string())).await
}

/// Restores that aren't finished, and those that ended in the last day.
#[tauri::command]
pub async fn restore_list(state: State<'_, AppCore>) -> Res<Vec<Restore>> {
    core(&state)?.restores().map_err(|e| e.to_string())
}

/// What a restore of this backup would lose, before anything is sent.
#[tauri::command]
pub async fn restore_look(state: State<'_, AppCore>, id: i64) -> Res<RestoreLook> {
    core(&state)?
        .look_at_restore(id)
        .await
        .map_err(|e| e.to_string())
}

/// `name`: what the person typed. The core compares it with the site's.
#[tauri::command]
pub async fn restore_start(
    state: State<'_, AppCore>,
    id: i64,
    what: What,
    config: bool,
    name: String,
) -> Res<i64> {
    core(&state)?
        .start_restore(id, what, config, &name)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn restore_stop(state: State<'_, AppCore>, id: i64) -> Res<()> {
    core(&state)?.stop_restore(id).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn restore_continue(state: State<'_, AppCore>, id: i64) -> Res<()> {
    core(&state)?
        .continue_restore(id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn restore_undo(state: State<'_, AppCore>, id: i64) -> Res<()> {
    core(&state)?.undo_restore(id).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn restore_keep(state: State<'_, AppCore>, id: i64) -> Res<()> {
    core(&state)?.keep_restore(id).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn restore_discard(state: State<'_, AppCore>, id: i64) -> Res<()> {
    core(&state)?.discard_restore(id).map_err(|e| e.to_string())
}

/// What the site got since the switch, which Undo loses, and what Undo leaves as it is.
#[tauri::command]
pub async fn restore_undo_look(state: State<'_, AppCore>, id: i64) -> Res<UndoLook> {
    core(&state)?
        .look_at_undo(id)
        .await
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    /// Dialogs and files of this computer are for Rust alone.
    #[test]
    fn the_page_may_open_no_dialog_and_no_file() {
        let caps: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        assert_eq!(caps["permissions"], serde_json::json!(["core:default"]));
        assert_eq!(std::fs::read_dir("capabilities").unwrap().count(), 1);
    }
}
