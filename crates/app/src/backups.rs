// SPDX-License-Identifier: GPL-3.0-or-later
//! The window's backup commands. There is no other way to them: not the socket, not the CLI, not an AI app.

use monks_core::backup::{Look, Overview};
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

/// The system's own dialog: the page never names a folder. False when it was closed without choosing.
#[tauri::command]
pub async fn backup_choose_folder(app: AppHandle, state: State<'_, AppCore>) -> Res<bool> {
    let core = core(&state)?;
    let mut dialog = app.dialog().file().set_title("Choose a folder for backups");
    if let Some(window) = app.get_webview_window("main") {
        dialog = dialog.set_parent(&window);
    }
    blocking(move || {
        let Some(picked) = dialog.blocking_pick_folder() else {
            return Ok(false);
        };
        let picked = picked.into_path().map_err(|e| e.to_string())?;
        core.set_backup_folder(&picked).map_err(|e| e.to_string())?;
        Ok(true)
    })
    .await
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
