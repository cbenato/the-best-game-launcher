//! Themes and extensions the person puts in the launcher's folder, and the new version notice.
//! Nothing comes from the internet, and an extension only runs after being turned on in Settings.

use crate::{extras, open, paths, UserData};
use clauncher_core::pack::{self, Event, Extension, Theme};
use clauncher_core::{Item, Launch};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, State, WebviewWindow};

const ENABLED: &str = "extensions";
const UPDATES: &str = "update-folder";

pub fn dir(app: &AppHandle, kind: &str) -> Result<PathBuf, String> {
    if !["themes", "extensions"].contains(&kind) {
        return Err("Unknown folder".into());
    }
    let dir = paths::data(app)?.join(kind);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create the folder: {e}"))?;
    Ok(dir)
}

#[tauri::command(async)]
pub fn open_pack_folder(app: AppHandle, kind: String) -> Result<(), String> {
    let target = dir(&app, &kind)?.to_string_lossy().into_owned();
    open::open(&Launch { target, ..Launch::default() })
}

#[tauri::command(async)]
pub fn get_themes(app: AppHandle) -> Result<Vec<Theme>, String> {
    Ok(pack::themes(&dir(&app, "themes")?))
}

#[derive(serde::Serialize)]
pub struct ThemeStyle {
    css: String,
    folder: PathBuf,
}

#[tauri::command(async)]
pub fn get_theme_style(app: AppHandle, id: String) -> Result<ThemeStyle, String> {
    let dir = dir(&app, "themes")?;
    Ok(ThemeStyle { css: pack::theme_css(&dir, &id)?, folder: dir.join(id) })
}

/// Installs a .zip chosen by the person. `None` if they cancel.
#[tauri::command(async)]
pub fn install_theme(window: WebviewWindow, app: AppHandle) -> Result<Option<String>, String> {
    let Some(file) = open::pick_file(&window, "theme")? else { return Ok(None) };
    pack::install_theme(Path::new(&file), &dir(&app, "themes")?).map(Some)
}

/// Writes a commented example to copy. Does not replace existing files.
#[tauri::command(async)]
pub fn create_example(app: AppHandle, kind: String) -> Result<(), String> {
    let files: &[(&str, &str)] = match kind.as_str() {
        "themes" => &[("theme.json", include_str!("../examples/theme.json")), ("theme.css", include_str!("../examples/theme.css"))],
        _ if cfg!(windows) => &[("extension.json", include_str!("../examples/extension.json")), ("log-played.bat", include_str!("../examples/log-played.bat"))],
        _ => &[("extension.json", include_str!("../examples/extension.json")), ("log-played.sh", include_str!("../examples/log-played.sh"))],
    };
    let target = dir(&app, &kind)?.join("example");
    let err = |e: std::io::Error| format!("Could not create the example: {e}");
    std::fs::create_dir_all(&target).map_err(err)?;
    for (name, text) in files {
        let path = target.join(name);
        if !path.exists() {
            let text = text.replace("\r\n", "\n");
            // .bat files need Windows line breaks.
            #[cfg(windows)]
            std::fs::write(path, text.replace('\n', "\r\n")).map_err(err)?;
            #[cfg(not(windows))]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::write(&path, text.replace("log-played.bat", "log-played.sh")).map_err(err)?;
                if name.ends_with(".sh") {
                    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).map_err(err)?;
                }
            }
        }
    }
    Ok(())
}

fn enabled(data: &UserData) -> BTreeSet<String> {
    let json = data.with(|db| db.setting(ENABLED)).ok().flatten().unwrap_or_default();
    serde_json::from_str(&json).unwrap_or_default()
}

#[derive(serde::Serialize)]
pub struct ExtensionView {
    #[serde(flatten)]
    extension: Extension,
    enabled: bool,
}

#[tauri::command(async)]
pub fn get_extensions(app: AppHandle, data: State<UserData>) -> Result<Vec<ExtensionView>, String> {
    let on = enabled(&data);
    let all = pack::extensions(&dir(&app, "extensions")?);
    Ok(all.into_iter().map(|e| ExtensionView { enabled: on.contains(&e.signature()), extension: e }).collect())
}

#[tauri::command(async)]
pub fn set_extension(app: AppHandle, data: State<UserData>, id: String, on: bool) -> Result<(), String> {
    let all = pack::extensions(&dir(&app, "extensions")?);
    let chosen = all.iter().find(|e| e.id == id).ok_or("This extension is no longer in the folder")?.signature();
    let mut set = enabled(&data);
    // Leftovers from old versions go along.
    set.retain(|s| *s != chosen && all.iter().any(|e| e.signature() == *s));
    if on {
        set.insert(chosen);
    }
    let json = serde_json::to_string(&set).map_err(|e| e.to_string())?;
    data.with(|db| db.set_setting(ENABLED, &json))
}

/// Runs a command extension, chosen in Ctrl+K.
#[tauri::command(async)]
pub fn run_extension(app: AppHandle, data: State<UserData>, id: String) -> Result<(), String> {
    let on = enabled(&data);
    let all = pack::extensions(&dir(&app, "extensions")?);
    let found = all.into_iter().find(|e| e.id == id && e.event == Event::Command && on.contains(&e.signature()));
    start(&found.ok_or("This extension is not turned on")?, None)
}

/// Runs the extensions turned on for an event. They run alongside: none holds the game.
pub fn notify(app: &AppHandle, data: &UserData, event: Event, item: Option<&Item>) {
    let on = enabled(data);
    if on.is_empty() {
        return;
    }
    let Ok(dir) = dir(app, "extensions") else { return };
    for extension in pack::extensions(&dir).iter().filter(|e| e.event == event && on.contains(&e.signature())) {
        if let Err(e) = start(extension, item) {
            crate::log::write(app, &format!("Extension {}: {e}", extension.name));
        }
    }
}

fn start(extension: &Extension, item: Option<&Item>) -> Result<(), String> {
    let mut command = extras::command(&extension.program);
    command.current_dir(extension.program.parent().unwrap_or(Path::new(".")));
    if let Some(item) = item {
        for (name, value) in [("GAME_ID", item.id.as_str()), ("GAME_NAME", &item.name), ("GAME_FOLDER", item.install_dir.as_deref().unwrap_or_default())] {
            command.env(name, pack::safe_value(value));
        }
    }
    command.spawn().map(|_| ()).map_err(|e| format!("Could not run {}: {e}", extension.name))
}

#[derive(serde::Serialize)]
pub struct Update {
    current: String,
    portable: bool,
    /// Where the person keeps the installers.
    folder: Option<String>,
    /// Newest version found in it.
    found: Option<String>,
}

/// Looks for a newer installer in the chosen folder. Queries no server.
#[tauri::command(async)]
pub fn get_update(app: AppHandle, data: State<UserData>) -> Result<Update, String> {
    let folder = data.with(|db| db.setting(UPDATES))?.filter(|f| !f.is_empty());
    let current = app.package_info().version.to_string();
    let newest = folder
        .iter()
        .flat_map(|f| std::fs::read_dir(f).into_iter().flatten().flatten())
        .filter_map(|e| pack::installer_version(&e.file_name().to_string_lossy()))
        .max()
        .filter(|v| Some(*v) > pack::version(&current));
    let found = newest.map(|[a, b, c]| format!("{a}.{b}.{c}"));
    Ok(Update { current, portable: paths::portable().is_some(), folder, found })
}

#[tauri::command(async)]
pub fn pick_update_folder(window: WebviewWindow, data: State<UserData>) -> Result<bool, String> {
    let Some(folder) = open::pick_folder(&window)? else { return Ok(false) };
    data.with(|db| db.set_setting(UPDATES, &folder)).map(|()| true)
}

/// Shows the folder: the person installs it, with the launcher closed.
#[tauri::command(async)]
pub fn open_update_folder(data: State<UserData>) -> Result<(), String> {
    let folder = data.with(|db| db.setting(UPDATES))?.filter(|f| Path::new(f).is_dir());
    open::open(&Launch { target: folder.ok_or("The installers folder no longer exists")?, ..Launch::default() })
}
