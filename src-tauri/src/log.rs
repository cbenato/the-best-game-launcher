//! Local error log. Stays only on this PC.

use crate::UserData;
use std::io::Write;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

const MAX_SIZE: u64 = 1024 * 1024;

fn dir(app: &AppHandle) -> Result<PathBuf, String> {
    crate::paths::logs(app)
}

/// Records an error with the time. Failing here must not disturb the caller.
pub fn write(app: &AppHandle, text: &str) {
    let Ok(dir) = dir(app) else { return };
    let path = dir.join("clauncher.log");
    std::fs::create_dir_all(&dir).ok();
    if path.metadata().is_ok_and(|m| m.len() > MAX_SIZE) {
        std::fs::rename(&path, dir.join("clauncher.old.log")).ok();
    }
    let when = app.state::<UserData>().with(|db| db.local_time()).unwrap_or_default();
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        writeln!(file, "{when} {}", text.replace(['\r', '\n'], " ")).ok();
    }
}

#[tauri::command(async)]
pub fn open_log_folder(app: AppHandle) -> Result<(), String> {
    let dir = dir(&app)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    crate::open::open(&clauncher_core::Launch { target: dir.to_string_lossy().into_owned(), ..Default::default() })
}
