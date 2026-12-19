//! The overlay the Home button opens over a running game: back to the game, the launcher,
//! music, volume, a screenshot and closing the game.
//!
//! It is a window of ours above the game, and nothing is injected into it: anti-cheats have nothing to
//! object to. A game in exclusive full screen minimizes when it appears, like with any other window.

use crate::{home, media, music, play, system, UserData};
use serde::Serialize;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, GetMonitorInfoW, MonitorFromWindow, ReleaseDC,
    SelectObject, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, MONITORINFO, MONITOR_DEFAULTTOPRIMARY, SRCCOPY,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetWindowDisplayAffinity, SetWindowPos,
    ShowWindowAsync, HWND_TOPMOST, SWP_NOACTIVATE, SW_RESTORE, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
};

pub const WINDOW: &str = "overlay";
static SHOWN: AtomicBool = AtomicBool::new(false);

pub fn shown() -> bool {
    SHOWN.load(Ordering::SeqCst)
}

/// Creates the window, hidden, as soon as a game opens: then the button shows it at once.
pub fn prepare(app: &AppHandle) -> Option<WebviewWindow> {
    if let Some(window) = app.get_webview_window(WINDOW) {
        return Some(window);
    }
    let mut window = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::default())
        .title("The Best Game Launcher")
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        // It is created while the game opens, and must not take the focus from it.
        .focused(false)
        .visible(false);
    // The same data folder as the main window: they share the language.
    if let Some(dir) = crate::paths::portable() {
        window = window.data_directory(dir.join("window"));
    }
    window.build().inspect_err(|e| crate::log::write(app, &format!("Overlay: {e}"))).ok()
}

/// The last game closed: the window goes away with it.
pub fn retire(app: &AppHandle) {
    if app.state::<play::Running>().latest().is_some() {
        return;
    }
    hide(app);
    if let Some(window) = app.get_webview_window(WINDOW) {
        window.destroy().ok();
    }
}

struct Search {
    pids: HashSet<u32>,
    best: HWND,
    area: i64,
}

unsafe extern "system" fn visit(window: HWND, search: LPARAM) -> i32 {
    // SAFETY: `game_window` passes its own structure, which lives until the end of the search.
    unsafe {
        let search = &mut *(search as *mut Search);
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        if IsWindowVisible(window) != 0 && search.pids.contains(&pid) {
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(window, &mut r);
            // A minimized window is tiny, but it is still the game's if there is no other.
            let area = i64::from(r.right - r.left) * i64::from(r.bottom - r.top) + 1;
            if area > search.area {
                search.best = window;
                search.area = area;
            }
        }
    }
    1
}

/// The game's window: the one in front, if it is the game's, or its largest.
fn game_window(app: &AppHandle, id: &str) -> Option<HWND> {
    let pids = app.state::<play::Running>().pids(id);
    // SAFETY: the functions only read the system's windows; the structure lives until the end of the search.
    unsafe {
        let front = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(front, &mut pid);
        if pids.contains(&pid) {
            return Some(front);
        }
        let mut search = Search { pids, best: std::ptr::null_mut(), area: 0 };
        EnumWindows(Some(visit), &raw mut search as LPARAM);
        (!search.best.is_null()).then_some(search.best)
    }
}

/// Covers the monitor where the game is.
fn place(app: &AppHandle, window: &WebviewWindow, id: &str) {
    let Ok(hwnd) = window.hwnd() else { return };
    // SAFETY: the structure declares its own size; a null window falls on the main monitor.
    unsafe {
        let monitor = MonitorFromWindow(game_window(app, id).unwrap_or(std::ptr::null_mut()), MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..std::mem::zeroed() };
        if GetMonitorInfoW(monitor, &mut info) != 0 {
            let r = info.rcMonitor;
            // Twice: moving to a monitor with another scale resizes the window.
            for _ in 0..2 {
                SetWindowPos(hwnd.0 as HWND, HWND_TOPMOST, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE);
            }
        }
    }
}

/// Opens over the game. The caller brings it to the front.
pub fn show(app: &AppHandle, id: &str) -> bool {
    let Some(window) = prepare(app) else { return false };
    place(app, &window, id);
    SHOWN.store(true, Ordering::SeqCst);
    // The first reading only starts the meter.
    media::load();
    app.emit_to(WINDOW, "overlay", true).ok();
    true
}

pub fn hide(app: &AppHandle) {
    if !SHOWN.swap(false, Ordering::SeqCst) {
        return;
    }
    home::release();
    if let Some(window) = app.get_webview_window(WINDOW) {
        window.hide().ok();
    }
    app.emit_to(WINDOW, "overlay", false).ok();
    music::rest(app);
}

/// From the overlay to the launcher, in full screen.
pub fn leave(app: &AppHandle) {
    hide(app);
    if let Some(window) = app.get_webview_window("main") {
        window.set_fullscreen(true).ok();
    }
    home::hold(app, "main");
}

/// Whether the button should open the overlay now, and for which game.
pub fn wanted(app: &AppHandle) -> Option<String> {
    app.state::<play::Running>().latest().map(|(id, _)| id).filter(|_| system::settings(app).overlay)
}

#[derive(Serialize)]
pub struct Info {
    shown: bool,
    /// The game in question and when it opened, in seconds since 1970.
    id: Option<String>,
    started: i64,
    media: Option<media::Playing>,
    volume: Option<(u8, bool)>,
    load: media::Load,
    /// Controller battery, in percentage, and whether it is charging.
    battery: Option<(u8, bool)>,
}

#[tauri::command(async)]
pub fn overlay_info(app: AppHandle) -> Info {
    let (id, started) = app.state::<play::Running>().latest().unzip();
    Info {
        shown: shown(),
        id,
        started: started.unwrap_or(0),
        media: media::playing(),
        volume: media::volume(),
        load: media::load(),
        battery: home::battery(),
    }
}

/// Goes back to the game, from the overlay or from the launcher.
#[tauri::command(async)]
pub fn resume_game(app: AppHandle, ids: Vec<String>) -> Result<(), String> {
    let open = app.state::<play::Running>().ids();
    let id = ids.iter().find(|id| open.contains(*id)).ok_or("The game is no longer open")?;
    let window = game_window(&app, id);
    hide(&app);
    // The launcher may still be holding the front, from the button that brought it.
    home::release();
    let window = window.ok_or("The game has no window to show")?;
    // SAFETY: a window that closed in the meantime is only ignored.
    unsafe {
        if IsIconic(window) != 0 {
            ShowWindowAsync(window, SW_RESTORE);
        }
    }
    home::to_front(window);
    Ok(())
}

/// Opens the launcher, on the game's page if it is given.
#[tauri::command(async)]
pub fn overlay_launcher(app: AppHandle, page: Option<String>) {
    if let Some(id) = page {
        app.emit_to("main", "open-page", id).ok();
    }
    leave(&app);
}

#[tauri::command(async)]
pub fn overlay_close_game(app: AppHandle, id: String) -> Result<(), String> {
    play::close_game(app.clone(), app.state(), vec![id])?;
    leave(&app);
    Ok(())
}

/// Name suitable for a folder.
fn folder_name(name: &str) -> String {
    let clean: String = name.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c }).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean = clean.trim_end_matches('.').trim();
    if clean.is_empty() { "Game".into() } else { clean.into() }
}

/// Photographs the monitor under the overlay and saves it in the Pictures folder.
#[tauri::command(async)]
pub fn overlay_screenshot(app: AppHandle, name: String) -> Result<PathBuf, String> {
    let window = app.get_webview_window(WINDOW).ok_or("The game is no longer open")?;
    let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as HWND;
    let stamp = app.state::<UserData>().with(|db| db.local_time())?.replace(':', "-");
    let dir = app.path().picture_dir().map_err(|e| e.to_string())?.join("The Best Game Launcher").join(folder_name(&name));
    // SAFETY: the window is ours. Outside the capture, the overlay can be recorded like any window.
    let shot = unsafe {
        SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        // Windows needs to draw the screen again without it.
        std::thread::sleep(std::time::Duration::from_millis(120));
        let shot = capture(hwnd);
        SetWindowDisplayAffinity(hwnd, WDA_NONE);
        shot
    };
    let (width, height, pixels) = shot.ok_or("Could not take the screenshot")?;
    let err = |e: &dyn std::fmt::Display| format!("Could not save the screenshot: {e}");
    std::fs::create_dir_all(&dir).map_err(|e| err(&e))?;
    let path = dir.join(format!("{stamp}.png"));
    image::save_buffer(&path, &pixels, width, height, image::ColorType::Rgb8).map_err(|e| err(&e))?;
    Ok(path)
}

/// The screen area the window covers, in RGB.
unsafe fn capture(window: HWND) -> Option<(u32, u32, Vec<u8>)> {
    // SAFETY: each object is checked and freed here, and the buffer has the size the header declares.
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(window, &mut r);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w <= 0 || h <= 0 {
            return None;
        }
        let none = std::ptr::null_mut();
        let screen = GetDC(none);
        let memory = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(memory, bitmap);
        let copied = BitBlt(memory, 0, 0, w, h, screen, r.left, r.top, SRCCOPY) != 0;
        SelectObject(memory, old);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            // Negative: from top to bottom.
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..std::mem::zeroed()
        };
        let mut pixels = vec![0u8; w as usize * h as usize * 4];
        let lines = GetDIBits(memory, bitmap, 0, h as u32, pixels.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS);
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(none, screen);
        (copied && lines == h).then(|| (w as u32, h as u32, pixels.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect()))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn folder_names() {
        assert_eq!(super::folder_name("God of War: Ragnarök"), "God of War Ragnarök");
        assert_eq!(super::folder_name("..\\..\\x"), ".. .. x");
        assert_eq!(super::folder_name("..."), "Game");
    }
}
