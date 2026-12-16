//! Where the launcher keeps its data. With a `portable.txt` beside the program, everything lives
//! in the `data` folder, next to it; without the file, in the system's user folders.

use std::path::PathBuf;
use std::sync::OnceLock;
use tauri::{AppHandle, Manager};

pub fn portable() -> Option<&'static PathBuf> {
    static ROOT: OnceLock<Option<PathBuf>> = OnceLock::new();
    ROOT.get_or_init(|| {
        let exe = std::env::current_exe().ok()?;
        let dir = exe.parent()?;
        dir.join("portable.txt").is_file().then(|| dir.join("data"))
    })
    .as_ref()
}

/// What the person created: database, chosen covers, themes and extensions.
pub fn data(app: &AppHandle) -> Result<PathBuf, String> {
    match portable() {
        Some(dir) => Ok(dir.clone()),
        None => app.path().app_data_dir().map_err(|e| format!("The data folder is not available: {e}")),
    }
}

/// What can be downloaded again.
pub fn cache(app: &AppHandle) -> Result<PathBuf, String> {
    match portable() {
        Some(dir) => Ok(dir.join("cache")),
        None => app.path().app_local_data_dir().map_err(|e| format!("The data folder is not available: {e}")),
    }
}

pub fn logs(app: &AppHandle) -> Result<PathBuf, String> {
    match portable() {
        Some(dir) => Ok(dir.join("logs")),
        None => app.path().app_log_dir().map_err(|e| format!("The log folder is not available: {e}")),
    }
}
