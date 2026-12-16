//! Game status and sessions, for the stats.

use crate::UserData;
use clauncher_core::db::{Session, Status};
use tauri::{AppHandle, Emitter, State};

#[tauri::command(async)]
pub fn set_status(data: State<UserData>, id: String, status: Option<Status>, finished: Option<i64>) -> Result<(), String> {
    data.with(|db| db.set_status(&id, status, finished))
}

/// All sessions, from newest to oldest.
#[tauri::command(async)]
pub fn get_sessions(data: State<UserData>) -> Result<Vec<Session>, String> {
    data.with(|db| db.all_sessions())
}

/// Creates (id zero) or corrects a session by hand.
#[tauri::command(async)]
pub fn save_session(app: AppHandle, data: State<UserData>, session: Session) -> Result<(), String> {
    data.with(|db| db.save_session(&session))?;
    app.emit("played", &session.item_id).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn delete_session(app: AppHandle, data: State<UserData>, id: i64) -> Result<(), String> {
    data.with(|db| db.delete_session(id))?;
    app.emit("played", id).map_err(|e| e.to_string())
}
