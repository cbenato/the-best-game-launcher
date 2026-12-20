//! The controller's Home button (PS). Over a game, it opens the overlay and, pressed again, the launcher;
//! without a game, it brings up the launcher, even with another launcher in front. Windows+1 does the same.
//!
//! Steam and others react to the same button, and no program can keep it from them. So the launcher
//! reads the controller by itself and, for a moment after the press, takes the front back from whoever gets it.

use crate::{overlay, system};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use windows_sys::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP, VK_1, VK_CONTROL, VK_LBUTTON, VK_LWIN,
    VK_RWIN, VK_SHIFT, VK_TAB,
};
use windows_sys::Win32::UI::Input::{
    GetRawInputData, GetRawInputDeviceInfoW, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RIDEV_DEVNOTIFY,
    RIDEV_INPUTSINK, RIDI_DEVICEINFO, RID_DEVICE_INFO, RID_INPUT, RIM_TYPEHID,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DispatchMessageW, GetClassNameW, GetForegroundWindow, GetMessageW, GetWindowLongPtrW, GetWindowThreadProcessId,
    SetForegroundWindow, SetWindowsHookExW, ShowWindowAsync, GWL_EXSTYLE, HC_ACTION, HWND_MESSAGE, KBDLLHOOKSTRUCT, LLKHF_ALTDOWN, MSG,
    SW_SHOWMINNOACTIVE, WH_KEYBOARD_LL, WM_INPUT, WM_INPUT_DEVICE_CHANGE, WM_KEYDOWN, WM_SYSKEYDOWN, WS_EX_TOPMOST,
};

/// How long the launcher holds the front after the button. Big Picture takes a while to appear.
const HOLD: Duration = Duration::from_secs(4);
const CHECK: Duration = Duration::from_millis(50);

const SONY: u32 = 0x054c;
/// DualSense and DualSense Edge.
const DUALSENSE: [u32; 2] = [0x0ce6, 0x0df2];
/// DualShock 4, both versions.
const DUALSHOCK: [u32; 2] = [0x05c4, 0x09cc];

/// Whether the PS button is down in a controller report. `None` if the report does not tell.
fn ps_down(product: u32, report: &[u8]) -> Option<bool> {
    let at = match (report.first()?, DUALSENSE.contains(&product)) {
        // Over Bluetooth, the simple report arrives padded to the size of the largest one.
        (0x01, true) if report.len() == 64 => 10,
        (0x01, _) => 7,
        // The full Bluetooth report. It may carry only sound, without the buttons.
        (0x31, true) if report.get(1)? & 1 != 0 => 11,
        (0x11, false) => 9,
        _ => return None,
    };
    Some(report.get(at)? & 1 != 0)
}

/// Battery of the last controller heard: percentage and whether it is charging.
static BATTERY: Mutex<Option<(u8, bool)>> = Mutex::new(None);

/// Battery in a full DualSense report; the others do not tell.
fn read_battery(product: u32, report: &[u8]) -> Option<(u8, bool)> {
    let at = match (report.first()?, DUALSENSE.contains(&product)) {
        (0x01, true) if report.len() == 64 => 53,
        (0x31, true) if report.get(1)? & 1 != 0 => 54,
        _ => return None,
    };
    let state = *report.get(at)?;
    Some((((state & 0xf) * 10 + 5).min(100), matches!(state >> 4, 1 | 2)))
}

pub fn battery() -> Option<(u8, bool)> {
    *BATTERY.lock().unwrap_or_else(|e| e.into_inner())
}

struct Hold {
    until: Instant,
    /// The window to keep in front.
    window: &'static str,
}

/// With a value, the thread that watches the front is running.
static HELD: Mutex<Option<Hold>> = Mutex::new(None);

fn held() -> MutexGuard<'static, Option<Hold>> {
    HELD.lock().unwrap_or_else(|e| e.into_inner())
}

/// Something was opened from the launcher: the front belongs to it.
pub fn release() {
    if let Some(hold) = held().as_mut() {
        hold.until = Instant::now();
    }
}

/// The front is being held for one of our windows.
pub fn holding() -> bool {
    held().as_ref().is_some_and(|h| h.until > Instant::now())
}

/// Program in front. Zero for a moment, when the front goes from one window to another.
fn front_pid() -> u32 {
    let mut pid = 0;
    // SAFETY: the number lives until the end of the call; an invalid window leaves it at zero.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut pid) };
    pid
}

/// Whether one of our windows is in front.
fn in_front() -> bool {
    front_pid() == std::process::id()
}

/// Whether another program is in front.
pub fn elsewhere() -> bool {
    !matches!(front_pid(), 0) && !in_front()
}

/// Whether a program belongs to Windows itself, by its path.
fn of_windows(exe: &Path, root: &Path) -> bool {
    let parts = |p: &Path| p.components().map(|c| c.as_os_str().to_ascii_lowercase()).collect::<Vec<_>>();
    parts(exe).starts_with(&parts(root))
}

/// Whether the window in front is a part of Windows, like the Alt+Tab list, the Start menu or the taskbar.
/// They stay above the others too, and minimizing one breaks it until Windows restarts it.
fn windows_in_front() -> bool {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    // In doubt, it is left alone.
    crate::play::program_path(front_pid()).is_none_or(|exe| of_windows(&exe, Path::new(&root)))
}

/// Whether the list of Alt+Tab or Windows+Tab is open: the person is choosing a window.
fn choosing() -> bool {
    let mut name = [0u16; 64];
    // SAFETY: the buffer lives until the end of the call, which receives its size.
    let length = unsafe { GetClassNameW(GetForegroundWindow(), name.as_mut_ptr(), name.len() as i32) };
    let name = String::from_utf16_lossy(&name[..length.max(0) as usize]);
    matches!(name.as_str(), "XamlExplorerHostIslandWindow" | "ForegroundStaging" | "MultitaskingViewFrame")
}

/// Puts any window in front of the others.
pub fn to_front(window: HWND) {
    // SAFETY: the zeroed input is a mouse that did not move, and it lives until the end of the call.
    unsafe {
        // Windows only lets the program that got the last input come to the front.
        let input = INPUT { r#type: INPUT_MOUSE, ..std::mem::zeroed() };
        SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
        SetForegroundWindow(window);
    }
}

fn bring(app: &AppHandle, label: &str) {
    let Some(window) = app.get_webview_window(label) else { return };
    window.show().ok();
    window.unminimize().ok();
    if let Ok(hwnd) = window.hwnd() {
        // SAFETY: the functions only take the window; one that closed in the meantime is ignored.
        unsafe {
            // A window that stays above all the others would cover the launcher even without the focus.
            let front = GetForegroundWindow();
            if label == "main" && !in_front() && GetWindowLongPtrW(front, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0 && !windows_in_front() {
                ShowWindowAsync(front, SW_SHOWMINNOACTIVE);
            }
        }
        to_front(hwnd.0 as HWND);
    }
    window.set_focus().ok();
}

/// Whether the window is in front. For the launcher, its dialogs also count.
fn is_up(app: &AppHandle, label: &str) -> bool {
    let window = app.get_webview_window(label).and_then(|w| w.hwnd().ok()).map(|h| h.0 as HWND);
    // SAFETY: the function takes nothing.
    window == Some(unsafe { GetForegroundWindow() }) || (label == "main" && in_front() && !overlay::shown())
}

/// Brings up one of our windows and keeps it in front for a moment.
pub fn hold(app: &AppHandle, window: &'static str) {
    let watching = held().replace(Hold { until: Instant::now() + HOLD, window }).is_some();
    bring(app, window);
    if watching {
        return;
    }
    let app = app.clone();
    SWITCHING.store(false, Ordering::SeqCst);
    std::thread::spawn(move || loop {
        std::thread::sleep(CHECK);
        // The person chose another window: it is theirs, not of a launcher that barged in.
        if SWITCHING.swap(false, Ordering::SeqCst) || choosing() || (!in_front() && is_down(VK_LBUTTON)) {
            *held() = None;
            overlay::hide(&app);
            return;
        }
        let mut hold = held();
        let Some(window) = hold.as_ref().filter(|h| Instant::now() < h.until).map(|h| h.window) else {
            *hold = None;
            return;
        };
        drop(hold);
        if !is_up(&app, window) {
            bring(&app, window);
        }
    });
}

/// Alt+Tab or Windows+Tab was pressed.
static SWITCHING: AtomicBool = AtomicBool::new(false);
/// Windows+1 is ours.
static SHORTCUT: AtomicBool = AtomicBool::new(false);
static APP: OnceLock<AppHandle> = OnceLock::new();

pub fn set_shortcut(on: bool) {
    SHORTCUT.store(on, Ordering::SeqCst);
}

fn is_down(key: u16) -> bool {
    // SAFETY: the function only takes the key.
    unsafe { GetAsyncKeyState(i32::from(key)) < 0 }
}

/// Sees the keys before the taskbar, which owns Windows+1 and does not give it to a common shortcut.
/// It only looks for these combinations: nothing is stored, and every other key goes on.
unsafe extern "system" fn on_key(code: i32, event: WPARAM, data: LPARAM) -> LRESULT {
    /// The 1 that was taken, until it is released.
    static TAKEN: AtomicBool = AtomicBool::new(false);
    if code == HC_ACTION as i32 {
        // SAFETY: with this code, Windows passes a valid structure.
        let key = unsafe { &*(data as *const KBDLLHOOKSTRUCT) };
        let down = matches!(event as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let windows = is_down(VK_LWIN) || is_down(VK_RWIN);
        let alt = key.flags & LLKHF_ALTDOWN != 0;
        if key.vkCode == u32::from(VK_TAB) && down && (alt || windows) {
            SWITCHING.store(true, Ordering::SeqCst);
        }
        // A new combination. The release of the last 1 may have gone by unseen.
        if matches!(key.vkCode as u16, VK_LWIN | VK_RWIN) && down && !windows {
            TAKEN.store(false, Ordering::SeqCst);
        }
        if key.vkCode == u32::from(VK_1) {
            let others = alt || is_down(VK_CONTROL) || is_down(VK_SHIFT);
            if down && windows && !others && SHORTCUT.load(Ordering::SeqCst) {
                if !TAKEN.swap(true, Ordering::SeqCst) {
                    // Without another key, releasing Windows would open the Start menu.
                    unused_key();
                    if let Some(app) = APP.get() {
                        std::thread::spawn(move || press(app));
                    }
                }
                return 1;
            }
            if !down && TAKEN.swap(false, Ordering::SeqCst) {
                return 1;
            }
        }
    }
    // SAFETY: passes on what it received.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, event, data) }
}

/// Presses a key that does not exist on any keyboard.
fn unused_key() {
    const UNUSED: u16 = 0xe8;
    let key = |flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: UNUSED, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
    let keys = [key(0), key(KEYEVENTF_KEYUP)];
    // SAFETY: the two inputs live until the end of the call.
    unsafe { SendInput(2, keys.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
}

/// Apart from the controller's thread: Windows drops a slow key hook.
fn listen_keys(app: &AppHandle) {
    APP.set(app.clone()).ok();
    let app = app.clone();
    std::thread::spawn(move || {
        // SAFETY: the function lives as long as the program, and the messages belong to this thread.
        unsafe {
            if SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), GetModuleHandleW(std::ptr::null()), 0).is_null() {
                return crate::log::write(&app, &format!("Windows+1: {}", std::io::Error::last_os_error()));
            }
            let mut message: MSG = std::mem::zeroed();
            while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {}
        }
    });
}

/// The button was pressed, or the program was called again with `--home`.
pub fn press(app: &AppHandle) {
    if overlay::shown() {
        return overlay::leave(app);
    }
    if in_front() || !show_overlay(app) {
        hold(app, "main");
    }
}

/// Opens the overlay over the game that is open, if there is one.
pub fn show_overlay(app: &AppHandle) -> bool {
    let open = overlay::wanted(app).is_some_and(|game| overlay::show(app, &game));
    if open {
        hold(app, overlay::WINDOW);
    }
    open
}

fn on_button(app: &AppHandle, down: bool) {
    if down {
        if system::settings(app).home_button {
            // Apart: showing windows takes a while, and the reports keep arriving.
            let app = app.clone();
            std::thread::spawn(move || press(&app));
        }
    } else if let Some(hold) = held().as_mut().filter(|h| h.until > Instant::now()) {
        // Some launchers only react when the button is released.
        hold.until = Instant::now() + HOLD;
    }
}

/// Sony product of a controller, or zero for any other device.
fn product(device: HANDLE) -> u32 {
    let mut info = RID_DEVICE_INFO { cbSize: std::mem::size_of::<RID_DEVICE_INFO>() as u32, ..Default::default() };
    let mut size = info.cbSize;
    // SAFETY: the structure declares its own size, and the fields read are the ones of its type.
    unsafe {
        let read = GetRawInputDeviceInfoW(device, RIDI_DEVICEINFO, (&raw mut info).cast(), &mut size);
        if read == u32::MAX || info.dwType != RIM_TYPEHID || info.Anonymous.hid.dwVendorId != SONY {
            return 0;
        }
        let product = info.Anonymous.hid.dwProductId;
        if DUALSENSE.contains(&product) || DUALSHOCK.contains(&product) { product } else { 0 }
    }
}

/// Reads the controllers in the background. Windows hands each program its own copy of the reports,
/// so this does not disturb the game or Steam.
fn listen(mut on_report: impl FnMut(HANDLE, u32, &[u8])) -> Result<(), String> {
    let failed = |what: &str| format!("Home button: {what}: {}", std::io::Error::last_os_error());
    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    // SAFETY: the window belongs to this thread, and every buffer lives until the end of its call.
    unsafe {
        let null = std::ptr::null_mut();
        let window = CreateWindowExW(0, class.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null, null, std::ptr::null());
        if window.is_null() {
            return Err(failed("no window"));
        }
        // Joysticks and gamepads of the generic page.
        let devices = [4, 5].map(|usage| RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: usage,
            dwFlags: RIDEV_INPUTSINK | RIDEV_DEVNOTIFY,
            hwndTarget: window,
        });
        if RegisterRawInputDevices(devices.as_ptr(), 2, std::mem::size_of::<RAWINPUTDEVICE>() as u32) == 0 {
            return Err(failed("no controller input"));
        }
        let mut products: HashMap<usize, u32> = HashMap::new();
        // In u64 for the alignment the structure requires.
        let mut buffer = [0u64; 256];
        let header = std::mem::size_of::<RAWINPUTHEADER>();
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            match message.message {
                WM_INPUT => {
                    let mut size = std::mem::size_of_val(&buffer) as u32;
                    let read = GetRawInputData(message.lParam as HRAWINPUT, RID_INPUT, buffer.as_mut_ptr().cast(), &mut size, header as u32);
                    let raw = &*buffer.as_ptr().cast::<RAWINPUT>();
                    if read != u32::MAX && read as usize > header && raw.header.dwType == RIM_TYPEHID {
                        let device = raw.header.hDevice;
                        let product = *products.entry(device as usize).or_insert_with(|| product(device));
                        if product != 0 {
                            let hid = &raw.data.hid;
                            let start = (&raw const hid.bRawData).cast::<u8>();
                            let room = (buffer.as_ptr() as usize + read as usize).saturating_sub(start as usize);
                            let length = (hid.dwSizeHid as usize * hid.dwCount as usize).min(room);
                            for report in std::slice::from_raw_parts(start, length).chunks_exact((hid.dwSizeHid as usize).max(1)) {
                                on_report(device, product, report);
                            }
                        }
                    }
                }
                // Windows may give the same number to another controller.
                WM_INPUT_DEVICE_CHANGE => products.clear(),
                _ => {}
            }
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

pub fn start(app: &AppHandle) {
    listen_keys(app);
    let app = app.clone();
    std::thread::spawn(move || {
        let mut down: HashMap<usize, bool> = HashMap::new();
        let done = listen(|device, product, report| {
            let Some(now) = ps_down(product, report) else { return };
            if down.insert(device as usize, now).unwrap_or(false) != now {
                on_button(&app, now);
            }
            if let Some(battery) = read_battery(product, report) {
                *BATTERY.lock().unwrap_or_else(|e| e.into_inner()) = Some(battery);
            }
        });
        if let Err(e) = done {
            crate::log::write(&app, &e);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(id: u8, size: usize, at: usize) -> Vec<u8> {
        let mut r = vec![0; size];
        r[0] = id;
        r[at] = 1;
        r
    }

    #[test]
    fn finds_the_button_in_each_report() {
        let (sense, shock) = (DUALSENSE[0], DUALSHOCK[1]);
        assert_eq!(ps_down(sense, &report(0x01, 64, 10)), Some(true), "USB");
        assert_eq!(ps_down(sense, &report(0x01, 78, 7)), Some(true), "simple Bluetooth");
        let mut full = report(0x31, 78, 11);
        assert_eq!(ps_down(sense, &full), None, "only sound");
        full[1] = 0x11;
        assert_eq!(ps_down(sense, &full), Some(true), "full Bluetooth");
        full[11] = 0b110;
        assert_eq!(ps_down(sense, &full), Some(false), "touchpad and microphone are other buttons");
        assert_eq!(ps_down(shock, &report(0x01, 64, 7)), Some(true));
        assert_eq!(ps_down(shock, &report(0x11, 78, 9)), Some(true));
        assert_eq!(ps_down(sense, &[0x01]), None);
        assert_eq!(ps_down(sense, &[]), None);
        let mut usb = vec![0; 64];
        (usb[0], usb[53]) = (0x01, 0x18);
        assert_eq!(read_battery(sense, &usb), Some((85, true)));
        assert_eq!(read_battery(sense, &report(0x01, 78, 7)), None);
    }

    #[test]
    fn never_minimizes_windows_itself() {
        let root = Path::new(r"C:\WINDOWS");
        assert!(of_windows(Path::new(r"C:\Windows\explorer.exe"), root), "the Alt+Tab list");
        assert!(of_windows(Path::new(r"C:\Windows\SystemApps\x\SearchHost.exe"), root));
        assert!(!of_windows(Path::new(r"C:\Program Files (x86)\Steam\steamwebhelper.exe"), root));
        assert!(!of_windows(Path::new(r"C:\WindowsGames\game.exe"), root));
    }

    /// Shows what the connected controller sends, for 20 s:
    /// `cargo test --release -p clauncher -- --ignored controller_reports --nocapture`.
    #[ignore = "needs a controller"]
    #[test]
    fn controller_reports() {
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || listen(|_, product, report| drop(send.send((product, report.to_vec())))));
        let end = Instant::now() + Duration::from_secs(20);
        let (mut count, mut last) = (0, None);
        while let Ok((product, r)) = receive.recv_timeout(end.saturating_duration_since(Instant::now())) {
            count += 1;
            let now = (r[0], r.len(), ps_down(product, &r));
            if last.replace(now) != Some(now) {
                println!("{product:04x} {now:?} {:02x?}", &r[..12.min(r.len())]);
            }
        }
        println!("{count} reports");
    }
}
