//! The app on the system: tray, global shortcut and start with the system,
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
/// Argument when opened along with the system: starts in the tray.
pub const HIDDEN_ARG: &str = "--tray";

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OnLaunch {
    #[default]
    Keep,
    Minimize,
    Tray,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct System {
    /// Closing the window leaves the app in the tray.
    tray: bool,
    on_launch: OnLaunch,
    /// Open in a window. The default is full screen.
    windowed: bool,
    /// Global shortcut keys, like `Ctrl+Alt+J`.
    hotkey: Option<String>,
    /// The controller's Home button brings up the launcher. Only on Windows.
    pub home_button: bool,
    /// Windows+1 does the same as that button.
    pub home_key: bool,
    /// Over a game, they open the overlay first.
    pub overlay: bool,
    /// Back up saves with Ludusavi when the game closes.
    pub auto_saves: bool,
    /// Interface language; here it applies to the tray menu and the texts fetched from the internet.
    language: Option<String>,
}

impl Default for System {
    fn default() -> Self {
        Self { tray: false, on_launch: OnLaunch::Keep, windowed: false, hotkey: None, home_button: true, home_key: true, overlay: true, auto_saves: false, language: None }
    }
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
        let mut size = window.outer_size().unwrap_or_default();
        // On Linux, a window not shown yet has no size: uses the one it will open with.
        if let Some(c) = app.config().app.windows.first().filter(|_| size.width < 100) {
            size = tauri::LogicalSize::new(c.width, c.height).to_physical(m.scale_factor());
        }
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
    #[cfg(windows)]
    {
        crate::home::set_shortcut(s.home_key);
        crate::home::start(app);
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
    if window.label() != "main" {
        #[cfg(windows)]
        on_helper_event(window, event);
        return;
    }
    // The hidden windows do not keep the app open.
    if matches!(event, WindowEvent::Destroyed) {
        window.app_handle().exit(0);
    }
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

/// The overlay and the music site: closing them only hides them.
#[cfg(windows)]
fn on_helper_event(window: &Window, event: &WindowEvent) {
    use crate::{home, music, overlay};
    let app = window.app_handle();
    let overlay = window.label() == overlay::WINDOW;
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            if overlay {
                overlay::hide(app);
            } else {
                window.hide().ok();
                music::rest(app);
            }
        }
        // The person went to another window. Between one window and the next there may be none in front.
        WindowEvent::Focused(false) if overlay && overlay::shown() && !home::holding() => {
            let app = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(250));
                if overlay::shown() && !home::holding() && home::elsewhere() {
                    overlay::hide(&app);
                }
            });
        }
        _ => {}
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

#[cfg(windows)]
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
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
        return Err("Starting with the system only works in the installed app".into());
    }
    let err = |e: std::io::Error| format!("Could not change starting with the system: {e}");
    let (run, _) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).create_subkey(RUN).map_err(err)?;
    if on {
        let exe = std::env::current_exe().map_err(err)?;
        run.set_value(RUN_NAME, &format!("\"{}\" {HIDDEN_ARG}", exe.display())).map_err(err)
    } else {
        run.delete_value(RUN_NAME).map_err(err)
    }
}

/// File that starts the app with the session, and its text.
#[cfg(not(windows))]
fn autostart_file() -> Option<(PathBuf, String)> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    // An AppImage runs from a temporary folder: what opens it again is the file itself.
    let exe = std::env::var_os("APPIMAGE").map(PathBuf::from).or_else(|| std::env::current_exe().ok())?;
    let exe = exe.to_str()?;
    if cfg!(target_os = "macos") {
        let exe = exe.replace('&', "&amp;").replace('<', "&lt;");
        let text = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict><key>Label</key><string>dev.clauncher.app</string>\
             <key>ProgramArguments</key><array><string>{exe}</string><string>{HIDDEN_ARG}</string></array>\
             <key>RunAtLoad</key><true/></dict></plist>\n"
        );
        return Some((home.join("Library/LaunchAgents/dev.clauncher.app.plist"), text));
    }
    let exe = exe.replace('\\', r"\\\\").replace('"', r#"\\""#).replace('$', r"\\$").replace('`', r"\\`").replace('%', "%%");
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(".config"));
    let text = format!("[Desktop Entry]\nType=Application\nName=The Best Game Launcher\nExec=\"{exe}\" {HIDDEN_ARG}\n");
    Some((config.join("autostart/dev.clauncher.app.desktop"), text))
}

#[cfg(not(windows))]
fn autostart() -> bool {
    autostart_file().is_some_and(|(path, _)| path.is_file())
}

#[cfg(not(windows))]
fn set_autostart(on: bool) -> Result<(), String> {
    if on && cfg!(debug_assertions) {
        return Err("Starting with the system only works in the installed app".into());
    }
    let err = |e: std::io::Error| format!("Could not change starting with the system: {e}");
    let (path, text) = autostart_file().ok_or("The data folder is not available")?;
    if !on {
        return std::fs::remove_file(path).map_err(err);
    }
    std::fs::create_dir_all(path.parent().unwrap_or(Path::new("/"))).map_err(err)?;
    std::fs::write(path, text).map_err(err)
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
    #[cfg(windows)]
    crate::home::set_shortcut(new.home_key);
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
    let out = std::process::Command::new("df").arg("-Pk").env("LC_ALL", "C").output();
    parse_df(&out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default())
}

/// `df -Pk` lines: device, total, used, free, percentage and where it is mounted.
#[cfg(not(windows))]
fn parse_df(text: &str) -> Vec<Drive> {
    let internal = ["/System/", "/boot", "/snap/", "/private/", "/Library/"];
    text.lines()
        .filter(|l| l.starts_with("/dev/") && !l.starts_with("/dev/loop"))
        .filter_map(|l| {
            let parts: Vec<&str> = l.split_whitespace().collect();
            let name = parts.get(5..)?.join(" ");
            Some(Drive { total: parts[1].parse::<u64>().ok()? * 1024, free: parts[3].parse::<u64>().ok()? * 1024, name })
        })
        .filter(|d| d.name.starts_with('/') && !internal.iter().any(|i| d.name.starts_with(i)))
        .collect()
}

/// The disk a file is on: the deepest mount point above it.
#[cfg(not(windows))]
pub fn drive_of(drives: &[Drive], path: &Path) -> String {
    let above = drives.iter().filter(|d| path.starts_with(&d.name));
    above.max_by_key(|d| d.name.len()).map(|d| d.name.clone()).unwrap_or_default()
}

/// Power menu of full-screen mode. The interface always asks for confirmation first.
#[tauri::command(async)]
pub fn power(action: String) -> Result<(), String> {
    if open::practice() {
        return Ok(());
    }
    if !["sleep", "shutdown", "restart"].contains(&action.as_str()) {
        return Err("Unknown action".into());
    }
    power_off(&action)
}

#[cfg(windows)]
fn power_off(action: &str) -> Result<(), String> {
    // Without `/f`: a program with unsaved work can still hold the shutdown.
    let args = match action {
        "sleep" => return sleep(),
        "shutdown" => ["/s", "/t", "0"],
        _ => ["/r", "/t", "0"],
    };
    let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    std::process::Command::new(Path::new(&system).join(r"System32\shutdown.exe"))
        .args(args)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("The system refused: {e}"))
}

#[cfg(not(windows))]
fn power_off(action: &str) -> Result<(), String> {
    let mut command = if cfg!(target_os = "macos") {
        let verb = match action {
            "sleep" => "sleep",
            "shutdown" => "shut down",
            _ => "restart",
        };
        let mut command = std::process::Command::new("/usr/bin/osascript");
        command.arg("-e").arg(format!("tell application \"System Events\" to {verb}"));
        command
    } else {
        let mut command = std::process::Command::new("systemctl");
        command.arg(match action {
            "sleep" => "suspend",
            "shutdown" => "poweroff",
            _ => "reboot",
        });
        command
    };
    let out = command.output().map_err(|e| format!("The system refused: {e}"))?;
    if out.status.success() { Ok(()) } else { Err(format!("The system refused: {}", String::from_utf8_lossy(&out.stderr).trim())) }
}

#[cfg(windows)]
fn sleep() -> Result<(), String> {
    // SAFETY: the function only takes three options and stores nothing.
    let ok = unsafe { windows_sys::Win32::System::Power::SetSuspendState(false, false, false) };
    if ok { Ok(()) } else { Err("The system refused to sleep".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn finds_the_disk_of_a_file() {
        let disks = parse_df(
            "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/sda1 100 40 60 40% /\ntmpfs 9 0 9 0% /run\n\
             /dev/loop1 5 5 0 100% /snap/x\n/dev/sdb1 200 50 150 25% /mnt/My Games\n",
        );
        assert_eq!(disks.iter().map(|d| (d.name.as_str(), d.free)).collect::<Vec<_>>(), [("/", 60 * 1024), ("/mnt/My Games", 150 * 1024)]);
        assert_eq!(drive_of(&disks, Path::new("/mnt/My Games/a.iso")), "/mnt/My Games");
        assert_eq!(drive_of(&disks, Path::new("/mnt/Other/a.iso")), "/");
    }

    #[test]
    fn home_button_is_on_until_turned_off() {
        let read = |json: &str| serde_json::from_str::<System>(json).unwrap().home_button;
        assert!(read(r#"{"tray":true}"#), "settings saved before the option existed");
        assert!(!read(r#"{"home_button":false}"#));
    }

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
