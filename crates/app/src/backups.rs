// SPDX-License-Identifier: GPL-3.0-or-later
//! The window's backup commands. There is no other way to them: not the socket, not the CLI, not an AI app.

use std::path::PathBuf;
use std::sync::Mutex;

use monks_core::backup::leave::LeaveOut;
use monks_core::backup::{
    BigFolders, First, HandLook, Keep, LeftPage, Look, Opened, Overview, Plan, Restore,
    RestoreLook, SiteBackups, Typed, UndoLook, What,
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
pub async fn backups_of(state: State<'_, AppCore>, id: i64) -> Res<SiteBackups> {
    let core = core(&state)?;
    blocking(move || core.backups_of(id).map_err(|e| e.to_string())).await
}

#[tauri::command]
pub async fn backup_look(state: State<'_, AppCore>, id: i64) -> Res<Look> {
    core(&state)?
        .look_at_backup(id)
        .await
        .map_err(|e| e.to_string())
}

/// The look before this one with the lists as they are now. The site isn't asked, so it answers at once.
#[tauri::command]
pub async fn backup_look_again(state: State<'_, AppCore>, id: i64) -> Res<Look> {
    let core = core(&state)?;
    blocking(move || core.look_again(id).map_err(|e| e.to_string())).await
}

/// What backups leave out, of every site without lists of its own. Answers as the lists are kept.
#[tauri::command]
pub async fn backups_leave_out(state: State<'_, AppCore>, lists: LeaveOut) -> Res<LeaveOut> {
    core(&state)?
        .set_leave_out(&lists)
        .map_err(|e| e.to_string())
}

/// A site's own lists. `None`: it goes by those of all sites again. Answers with the ones that count for it now.
#[tauri::command]
pub async fn backup_leave_out(
    state: State<'_, AppCore>,
    id: i64,
    lists: Option<LeaveOut>,
) -> Res<LeaveOut> {
    core(&state)?
        .set_leave_out_of(id, lists.as_ref())
        .map_err(|e| e.to_string())
}

/// The largest folders of the site's newest backup, to pick from. Reads a list that can be long, so not where the window waits.
#[tauri::command]
pub async fn backup_big_folders(state: State<'_, AppCore>, id: i64) -> Res<BigFolders> {
    let core = core(&state)?;
    blocking(move || core.big_folders(id).map_err(|e| e.to_string())).await
}

/// The person was told that .zip files in this site's uploads stay out. It is said once.
#[tauri::command]
pub async fn backup_zips_said(state: State<'_, AppCore>, id: i64) -> Res<()> {
    core(&state)?.zips_said(id).map_err(|e| e.to_string())
}

/// The files that lists left out of a backup, a hundred at a time. `gone`: only those that weren't on the site any more.
#[tauri::command]
pub async fn backup_left(
    state: State<'_, AppCore>,
    id: i64,
    from: usize,
    gone: bool,
) -> Res<LeftPage> {
    let core = core(&state)?;
    blocking(move || {
        core.left_out_of_backup(id, from, gone)
            .map_err(|e| e.to_string())
    })
    .await
}

/// All of them in a text file. Asks where it goes. False: closed without choosing.
#[tauri::command]
pub async fn backup_left_save(
    app: AppHandle,
    state: State<'_, AppCore>,
    id: i64,
    gone: bool,
) -> Res<bool> {
    let core = core(&state)?;
    let mut dialog = app
        .dialog()
        .file()
        .set_title("Save the list of files")
        .set_file_name("files-not-in-the-backup.txt")
        .add_filter("Text file", &["txt"]);
    if let Some(window) = app.get_webview_window("main") {
        dialog = dialog.set_parent(&window);
    }
    blocking(move || {
        let Some(picked) = dialog.blocking_save_file() else {
            return Ok(false);
        };
        let path = picked.into_path().map_err(|e| e.to_string())?;
        core.save_left_out(id, gone, &path)
            .map_err(|e| e.to_string())?;
        Ok(true)
    })
    .await
}

/// Closed, stopped, or another site was chosen.
#[tauri::command]
pub fn backup_look_stop(state: State<'_, AppCore>, id: i64) -> Res<()> {
    core(&state)?.stop_backup_look(id);
    Ok(())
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

/// `name`: what the person typed. The core compares it with the site's. `by_hand`: they were told that the site can't be
/// asked. The core asks it once more, and says no if it can.
#[tauri::command]
pub async fn restore_start(
    state: State<'_, AppCore>,
    id: i64,
    what: What,
    config: bool,
    name: String,
    by_hand: bool,
) -> Res<i64> {
    let core = core(&state)?;
    match by_hand {
        true => core.start_restore_by_hand(id, what, config, &name).await,
        false => core.start_restore(id, what, config, &name),
    }
    .map_err(|e| e.to_string())
}

/// Ask where the restore file goes on this computer, and save it there under its own name. False: closed without choosing.
#[tauri::command]
pub async fn restore_save_file(app: AppHandle, state: State<'_, AppCore>, id: i64) -> Res<bool> {
    let core = core(&state)?;
    let file = core.new_restore_file(id).map_err(|e| e.to_string())?;
    let mut dialog = app
        .dialog()
        .file()
        .set_title("Save the restore file")
        .set_file_name(&file.name)
        .add_filter("PHP file", &["php"]);
    if let Ok(downloads) = app.path().download_dir() {
        dialog = dialog.set_directory(downloads);
    }
    if let Some(window) = app.get_webview_window("main") {
        dialog = dialog.set_parent(&window);
    }
    blocking(move || {
        let Some(picked) = dialog.blocking_save_file() else {
            return Ok(false);
        };
        let path = picked.into_path().map_err(|e| e.to_string())?;
        // Its name is part of the address the app asks, so another one that was typed here isn't used.
        let folder = path.parent().ok_or("This isn't a folder.")?;
        core.save_restore_file(id, &file, folder)
            .map_err(|e| e.to_string())?;
        Ok(true)
    })
    .await
}

#[tauri::command]
pub async fn restore_uploaded(state: State<'_, AppCore>, id: i64) -> Res<()> {
    core(&state)?
        .restore_uploaded(id)
        .map_err(|e| e.to_string())
}

/// The login of a database as the page sends it. It isn't kept in this form.
#[derive(serde::Deserialize)]
pub struct Login {
    name: String,
    user: String,
    password: String,
    host: String,
}

/// What the restore file found: the databases and what is in them.
#[tauri::command]
pub async fn restore_hand_look(
    state: State<'_, AppCore>,
    id: i64,
    which: Option<String>,
    typed: Option<Login>,
) -> Res<HandLook> {
    let typed = typed.map(|t| Typed::new(t.name, t.user, t.password, t.host));
    core(&state)?
        .look_at_hand(id, which, typed)
        .await
        .map_err(|e| e.to_string())
}

/// `database` and `host`: what the person saw.
#[tauri::command]
pub async fn restore_confirm(
    state: State<'_, AppCore>,
    id: i64,
    database: String,
    host: String,
) -> Res<()> {
    core(&state)?
        .confirm_restore(id, &database, &host)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn restore_password(state: State<'_, AppCore>, id: i64, password: String) -> Res<()> {
    core(&state)?
        .restore_password(id, password)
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

/// What the site got since the switch, which Undo loses.
#[tauri::command]
pub async fn restore_undo_look(state: State<'_, AppCore>, id: i64) -> Res<UndoLook> {
    core(&state)?
        .look_at_undo(id)
        .await
        .map_err(|e| e.to_string())
}

/// What changed since the switch, which Undo leaves as it is. `since`: as `restore_undo_look` said.
#[tauri::command]
pub async fn restore_undo_files(
    state: State<'_, AppCore>,
    id: i64,
    since: i64,
) -> Res<Vec<String>> {
    core(&state)?
        .look_at_undo_files(id, since)
        .await
        .map_err(|e| e.to_string())
}

/// End either of the two.
#[tauri::command]
pub fn restore_undo_look_stop(state: State<'_, AppCore>, id: i64) -> Res<()> {
    core(&state)?.stop_undo_look(id);
    Ok(())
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
