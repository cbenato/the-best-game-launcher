//! The app on Windows: tray, global shortcut and start with the system,
//! what to do when a game opens, backup, power and disks.

use crate::{open, user_cover_dir, UserData};
use clauncher_core::backup;
use clauncher_core::db::Db;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Monitor, PhysicalPosition, State, WebviewWindow, Window, WindowEvent};
use tauri_plugin_global_shortcut::GlobalShortcutExt;

const KEY: &str = "system";
/// Corner of the monitor the window was on, to open on it again.
const MONITOR: &str = "monitor";
/// If the screen does not report it is ready, the window appears anyway.
const READY_LIMIT: Duration = Duration::from_secs(6);
const TRAY: &str = "main";
/// Argument when opened along with Windows: starts in the tray.
pub const HIDDEN_ARG: &str = "--tray";

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OnLaunch {
    #[default]
    Keep,
    Minimize,
    Tray,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct System {
    /// Closing the window leaves the app in the tray.
    tray: bool,
    on_launch: OnLaunch,
    /// Open in a window. The default is full screen.
    windowed: bool,
    /// Global shortcut keys, like `Ctrl+Alt+J`.
    hotkey: Option<String>,
    /// Back up saves with Ludusavi when the game closes.
    pub auto_saves: bool,
    /// Interface language; here it applies to the tray menu and the texts fetched from the internet.
    language: Option<String>,
}

impl System {
    pub fn english(&self) -> bool {
        self.language.as_deref() != Some("pt-BR")
    }
}

pub fn settings(app: &AppHandle) -> System {
    let json = app.state::<UserData>().with(|db| db.setting(KEY)).ok().flatten().unwrap_or_default();
    serde_json::from_str(&json).unwrap_or_default()
}

/// The window is ready to open but waits for the first screen: this way it does not flash empty.
#[derive(Default)]
pub struct Opening(AtomicBool);

/// Puts the window, still hidden, on the last monitor used and in full screen.
fn place(app: &AppHandle, s: &System) {
    let Some(window) = app.get_webview_window("main") else { return };
    let saved = app.state::<UserData>().with(|db| db.setting(MONITOR)).ok().flatten();
    let monitors = window.available_monitors().unwrap_or_default();
    let last = monitors.into_iter().find(|m| saved.as_deref() == Some(&corner(m)));
    if let Some(m) = last.or_else(|| window.primary_monitor().ok().flatten()) {
        let (at, room) = (m.position(), m.size());
        // The first position changes the window's scale to the monitor's; only then is the size right.
        window.set_position(*at).ok();
        let size = window.outer_size().unwrap_or_default();
        let middle = |start: i32, room: u32, size: u32| start + (room.saturating_sub(size) / 2) as i32;
        window.set_position(PhysicalPosition::new(middle(at.x, room.width, size.width), middle(at.y, room.height, size.height))).ok();
    }
    if !s.windowed {
        window.set_fullscreen(true).ok();
    }
}

fn corner(m: &Monitor) -> String {
    format!("{},{}", m.position().x, m.position().y)
}

fn remember_monitor(window: &Window) {
    let Ok(Some(monitor)) = window.current_monitor() else { return };
    let now = corner(&monitor);
    let data = window.state::<UserData>();
    if data.with(|db| db.setting(MONITOR)).ok().flatten().as_deref() != Some(&now) {
        data.with(|db| db.set_setting(MONITOR, &now)).ok();
    }
}

/// The first screen is drawn.
#[tauri::command(async)]
pub fn window_ready(app: AppHandle) {
    if app.state::<Opening>().0.swap(false, Ordering::SeqCst) {
        show(&app);
    }
}

pub fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        window.show().ok();
        window.unminimize().ok();
        window.set_focus().ok();
    }
}

fn toggle(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else { return };
    let front = window.is_visible().unwrap_or(false) && window.is_focused().unwrap_or(false);
    // Without the tray icon, hiding would leave the window with no visible way back.
    match (front, settings(app).tray) {
        (true, true) => window.hide().ok(),
        (true, false) => window.minimize().ok(),
        _ => {
            show(app);
            None
        }
    };
}

fn menu(app: &AppHandle, s: &System) -> tauri::Result<Menu<tauri::Wry>> {
    let (open, quit) = if s.english() { ("Open The Best Game Launcher", "Quit") } else { ("Abrir o The Best Game Launcher", "Sair") };
    Menu::with_items(
        app,
        &[&MenuItem::with_id(app, "open", open, true, None::<&str>)?, &MenuItem::with_id(app, "quit", quit, true, None::<&str>)?],
    )
}

/// The icon only appears for those who use the tray.
fn update_tray(app: &AppHandle, s: &System) {
    if let Some(tray) = app.tray_by_id(TRAY) {
        if let Ok(menu) = menu(app, s) {
            tray.set_menu(Some(menu)).ok();
        }
        let opening = app.state::<Opening>().0.load(Ordering::SeqCst);
        let hidden = !opening && app.get_webview_window("main").is_some_and(|w| !w.is_visible().unwrap_or(true));
        tray.set_visible(s.tray || s.on_launch == OnLaunch::Tray || hidden).ok();
    }
}

fn set_hotkey(app: &AppHandle, keys: Option<&str>) -> Result<(), String> {
    let shortcuts = app.global_shortcut();
    shortcuts.unregister_all().map_err(|e| e.to_string())?;
    let Some(keys) = keys else { return Ok(()) };
    shortcuts.register(keys).map_err(|_| format!("Could not use {keys}: another program uses it, or Ctrl, Alt or Shift is missing"))
}

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let s = settings(app);
    let mut tray = TrayIconBuilder::with_id(TRAY)
        .tooltip("The Best Game Launcher")
        .menu(&menu(app, &s)?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "quit" => app.exit(0),
            _ => show(app),
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    if let Err(e) = set_hotkey(app, s.hotkey.as_deref()) {
        crate::log::write(app, &e);
    }
    place(app, &s);
    if !std::env::args().any(|a| a == HIDDEN_ARG) {
        app.state::<Opening>().0.store(true, Ordering::SeqCst);
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(READY_LIMIT);
            window_ready(app);
        });
    }
    update_tray(app, &s);
    Ok(())
}

pub fn on_shortcut(app: &AppHandle) {
    toggle(app);
}

pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if matches!(event, WindowEvent::Focused(false) | WindowEvent::CloseRequested { .. }) {
        remember_monitor(window);
    }
    if let WindowEvent::CloseRequested { api, .. } = event {
        if settings(window.app_handle()).tray {
            api.prevent_close();
            window.hide().ok();
        }
    }
}

/// After opening a game, gets out of the way as the user chose.
pub fn after_launch(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else { return };
    match settings(app).on_launch {
        OnLaunch::Keep => {}
        OnLaunch::Minimize => {
            window.minimize().ok();
        }
        OnLaunch::Tray => {
            window.hide().ok();
        }
    }
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "The Best Game Launcher";

#[cfg(windows)]
fn autostart() -> bool {
    winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey(RUN)
        .and_then(|k| k.get_value::<String, _>(RUN_NAME))
        .is_ok()
}

#[cfg(windows)]
fn set_autostart(on: bool) -> Result<(), String> {
    if on && cfg!(debug_assertions) {
        return Err("Starting with Windows only works in the installed app".into());
    }
    let err = |e: std::io::Error| format!("Could not change starting with Windows: {e}");
    let (run, _) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).create_subkey(RUN).map_err(err)?;
    if on {
        let exe = std::env::current_exe().map_err(err)?;
        run.set_value(RUN_NAME, &format!("\"{}\" {HIDDEN_ARG}", exe.display())).map_err(err)
    } else {
        run.delete_value(RUN_NAME).map_err(err)
    }
}

#[cfg(not(windows))]
fn autostart() -> bool {
    false
}

#[cfg(not(windows))]
fn set_autostart(_: bool) -> Result<(), String> {
    Err("Only works on Windows".into())
}

#[derive(Serialize, Deserialize)]
pub struct SystemView {
    #[serde(flatten)]
    system: System,
    autostart: bool,
}

#[tauri::command(async)]
pub fn get_system(app: AppHandle) -> SystemView {
    SystemView { system: settings(&app), autostart: autostart() }
}

#[tauri::command(async)]
pub fn set_system(app: AppHandle, data: State<UserData>, view: SystemView) -> Result<(), String> {
    let old = settings(&app);
    let new = view.system;
    if new.hotkey != old.hotkey {
        if let Err(e) = set_hotkey(&app, new.hotkey.as_deref()) {
            set_hotkey(&app, old.hotkey.as_deref()).ok();
            return Err(e);
        }
    }
    if view.autostart != autostart() {
        set_autostart(view.autostart)?;
    }
    let json = serde_json::to_string(&new).map_err(|e| e.to_string())?;
    data.with(|db| db.set_setting(KEY, &json))?;
    update_tray(&app, &new);
    Ok(())
}

/// Date and time suitable for a file name.
fn stamp(data: &UserData) -> String {
    data.with(|db| db.local_time()).unwrap_or_default().replace(':', "-").replace(' ', "_")
}

/// Saves the library to the file the user chooses. `None` if they cancel.
#[tauri::command(async)]
pub fn export_backup(window: WebviewWindow, app: AppHandle, data: State<UserData>) -> Result<Option<PathBuf>, String> {
    let name = format!("The-Best-Game-Launcher_{}.clbackup", stamp(&data));
    let Some(path) = open::save_file(&window, &name)? else { return Ok(None) };
    let path = PathBuf::from(path);
    let covers = user_cover_dir(&app)?;
    data.with(|db| backup::export(db, &covers, &path))?;
    Ok(Some(path))
}

/// Replaces the library with the backup's. The current one goes to a dated folder and nothing is lost.
/// Returns that folder, or `None` if the user cancels.
#[tauri::command(async)]
pub fn import_backup(window: WebviewWindow, app: AppHandle, data: State<UserData>) -> Result<Option<PathBuf>, String> {
    let Some(file) = open::pick_file(&window, "backup")? else { return Ok(None) };
    restore(&data, user_cover_dir(&app)?, Path::new(&file)).map(Some)
}

fn restore(data: &UserData, covers: PathBuf, file: &Path) -> Result<PathBuf, String> {
    let home = covers.parent().ok_or("The data folder is not available")?.to_path_buf();
    let staged = home.join(format!("restoring-{}", crate::play::now()));
    if let Err(e) = backup::unpack(file, &staged, &covers) {
        std::fs::remove_dir_all(&staged).ok();
        return Err(e);
    }
    let old = home.join("before-restore").join(stamp(data));
    let db = home.join("clauncher.db");
    let err = |e: std::io::Error| format!("Could not replace the library: {e}");
    std::fs::create_dir_all(&old).map_err(err)?;
    std::fs::create_dir_all(&covers).map_err(err)?;
    std::fs::create_dir_all(staged.join("covers")).map_err(err)?;
    data.replace(|| {
        let moves = [
            (db.clone(), old.join("clauncher.db")),
            (covers.clone(), old.join("covers")),
            (staged.join("clauncher.db"), db.clone()),
            (staged.join("covers"), covers.clone()),
        ];
        for (n, (from, to)) in moves.iter().enumerate() {
            if let Err(e) = std::fs::rename(from, to) {
                // Reverts what already changed: the previous library stays intact.
                for (from, to) in moves[..n].iter().rev() {
                    std::fs::rename(to, from).ok();
                }
                return (Db::open(&db), Err(err(e)));
            }
        }
        (Db::open(&db), Ok(()))
    })?;
    std::fs::remove_dir_all(&staged).ok();
    Ok(old)
}

#[derive(Serialize)]
pub struct Drive {
    name: String,
    total: u64,
    free: u64,
}

#[cfg(windows)]
#[tauri::command(async)]
pub fn get_drives() -> Vec<Drive> {
    use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW};
    const FIXED: u32 = 3;
    ('A'..='Z')
        .filter_map(|letter| {
            let root: Vec<u16> = format!("{letter}:\\").encode_utf16().chain([0]).collect();
            let (mut total, mut free) = (0u64, 0u64);
            // SAFETY: the path ends in zero, and the numbers live until the end of the call.
            let ok = unsafe {
                GetDriveTypeW(root.as_ptr()) == FIXED
                    && GetDiskFreeSpaceExW(root.as_ptr(), std::ptr::null_mut(), &mut total, &mut free) != 0
            };
            ok.then(|| Drive { name: format!("{letter}:"), total, free })
        })
        .collect()
}

#[cfg(not(windows))]
#[tauri::command(async)]
pub fn get_drives() -> Vec<Drive> {
    Vec::new()
}

/// Power menu of full-screen mode. The interface always asks for confirmation first.
#[tauri::command(async)]
pub fn power(action: String) -> Result<(), String> {
    if open::practice() {
        return Ok(());
    }
    let args: &[&str] = match action.as_str() {
        "sleep" => return sleep(),
        // Without `/f`: a program with unsaved work can still hold the shutdown.
        "shutdown" => &["/s", "/t", "0"],
        "restart" => &["/r", "/t", "0"],
        _ => return Err("Unknown action".into()),
    };
    let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    std::process::Command::new(Path::new(&system).join(r"System32\shutdown.exe"))
        .args(args)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Windows refused: {e}"))
}

#[cfg(windows)]
fn sleep() -> Result<(), String> {
    // SAFETY: the function only takes three options and stores nothing.
    let ok = unsafe { windows_sys::Win32::System::Power::SetSuspendState(false, false, false) };
    if ok { Ok(()) } else { Err("Windows refused to sleep".into()) }
}

#[cfg(not(windows))]
fn sleep() -> Result<(), String> {
    Err("Only works on Windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_keeps_the_old_library() {
        let home = std::env::temp_dir().join(format!("clauncher-restore-{}", std::process::id()));
        std::fs::create_dir_all(home.join("covers")).unwrap();
        let data = UserData(std::sync::Mutex::new(Db::open(&home.join("clauncher.db"))));
        let file = home.join("b.clbackup");
        std::fs::write(home.join("covers/a.png"), b"cover").unwrap();
        data.with(|db| db.set_setting("test", "old")).unwrap();
        data.with(|db| backup::export(db, &home.join("covers"), &file)).unwrap();
        data.with(|db| db.set_setting("test", "new")).unwrap();

        let old = restore(&data, home.join("covers"), &file).unwrap();
        assert_eq!(data.with(|db| db.setting("test")).unwrap().as_deref(), Some("old"));
        let before = Db::open(&old.join("clauncher.db")).unwrap();
        assert_eq!(before.setting("test").unwrap().as_deref(), Some("new"));
        drop(before);

        // An arbitrary file replaces nothing.
        std::fs::write(&file, b"nothing").unwrap();
        assert!(restore(&data, home.join("covers"), &file).is_err());
        assert_eq!(data.with(|db| db.setting("test")).unwrap().as_deref(), Some("old"));
        drop(data);
        std::fs::remove_dir_all(home).ok();
    }
}
