//! The controller's Home button (PS) brings up the launcher, even with a game or another launcher in front.
//!
//! Steam and others react to the same button, and no program can keep it from them. So the launcher
//! reads the controller by itself and, for a moment after the press, takes the front back from whoever gets it.

use crate::system;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use windows_sys::Win32::Foundation::{HANDLE, HWND};
use windows_sys::Win32::UI::Input::{
    GetRawInputData, GetRawInputDeviceInfoW, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RIDEV_DEVNOTIFY,
    RIDEV_INPUTSINK, RIDI_DEVICEINFO, RID_DEVICE_INFO, RID_INPUT, RIM_TYPEHID,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindowLongPtrW, GetWindowThreadProcessId, SetForegroundWindow,
    ShowWindowAsync, GWL_EXSTYLE, HWND_MESSAGE, MSG, SW_SHOWMINNOACTIVE, WM_INPUT, WM_INPUT_DEVICE_CHANGE, WS_EX_TOPMOST,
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

/// Until when the launcher holds the front. With a value, the thread that watches it is running.
static HELD: Mutex<Option<Instant>> = Mutex::new(None);

fn held() -> MutexGuard<'static, Option<Instant>> {
    HELD.lock().unwrap_or_else(|e| e.into_inner())
}

/// Something was opened from the launcher: the front belongs to it.
pub fn release() {
    if let Some(until) = held().as_mut() {
        *until = Instant::now();
    }
}

fn pid_of(window: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: the number lives until the end of the call; an invalid window leaves it at zero.
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    pid
}

fn in_front() -> bool {
    // SAFETY: the function takes nothing.
    pid_of(unsafe { GetForegroundWindow() }) == std::process::id()
}

fn bring(app: &AppHandle) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_MOUSE};
    let Some(window) = app.get_webview_window("main") else { return };
    window.show().ok();
    window.unminimize().ok();
    if let Ok(hwnd) = window.hwnd() {
        // SAFETY: the zeroed input is a mouse that did not move, and it lives until the end of the call.
        unsafe {
            // A window that stays above all the others would cover the launcher even without the focus.
            let front = GetForegroundWindow();
            if !in_front() && GetWindowLongPtrW(front, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0 {
                ShowWindowAsync(front, SW_SHOWMINNOACTIVE);
            }
            // Windows only lets the program that got the last input come to the front.
            let input = INPUT { r#type: INPUT_MOUSE, ..std::mem::zeroed() };
            SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
            SetForegroundWindow(hwnd.0 as HWND);
        }
    }
    window.set_focus().ok();
}

/// Brings up the launcher and keeps it in front for a moment.
fn hold(app: &AppHandle) {
    let watching = held().replace(Instant::now() + HOLD).is_some();
    if watching {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        bring(&app);
        loop {
            std::thread::sleep(CHECK);
            let mut until = held();
            if until.is_none_or(|t| Instant::now() >= t) {
                *until = None;
                return;
            }
            drop(until);
            if !in_front() {
                bring(&app);
            }
        }
    });
}

fn on_button(app: &AppHandle, down: bool) {
    if down {
        if system::settings(app).home_button {
            hold(app);
        }
    } else if let Some(until) = held().as_mut().filter(|t| **t > Instant::now()) {
        // Some launchers only react when the button is released.
        *until = Instant::now() + HOLD;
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
    let app = app.clone();
    std::thread::spawn(move || {
        let mut down: HashMap<usize, bool> = HashMap::new();
        let done = listen(|device, product, report| {
            let Some(now) = ps_down(product, report) else { return };
            if down.insert(device as usize, now).unwrap_or(false) != now {
                on_button(&app, now);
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
