//! Opens games, shortcuts and addresses through the system, as a double click would.

use std::sync::atomic::{AtomicBool, Ordering};
use clauncher_core::Launch;

static PRACTICE: AtomicBool = AtomicBool::new(false);

/// The demo version shows everything, but does not open games or shut down the PC.
pub fn set_practice(identifier: &str) {
    PRACTICE.store(identifier.ends_with(".demo"), Ordering::SeqCst);
}

pub fn practice() -> bool {
    PRACTICE.load(Ordering::SeqCst)
}

#[cfg(windows)]
pub fn open(launch: &Launch) -> Result<(), String> {
    crate::home::release();
    if practice() {
        return Ok(());
    }
    use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let verb = wide(if launch.admin { "runas" } else { "open" });
    let target = wide(&launch.target);
    let args = wide(&launch.args);
    let cwd = launch.cwd.as_deref().map(wide);

    // Own thread: ShellExecute requires COM, and the administrator prompt may take a while.
    let code = std::thread::spawn(move || unsafe {
        let com = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let code = ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            args.as_ptr(),
            cwd.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
            SW_SHOWNORMAL,
        ) as isize;
        if com >= 0 {
            CoUninitialize();
        }
        code
    })
    .join()
    .map_err(|_| "Could not open it".to_string())?;

    // Above 32 is success (ShellExecute documentation).
    match code {
        33.. => Ok(()),
        2 | 3 => Err(format!("File not found: {}", launch.target)),
        5 => Err("Windows denied access, or the administrator request was declined".into()),
        31 => Err("No installed program can open this item".into()),
        n => Err(format!("Windows could not open the item (code {n})")),
    }
}

#[cfg(not(windows))]
pub fn open(launch: &Launch) -> Result<(), String> {
    use clauncher_core::program;
    use std::path::Path;

    if practice() {
        return Ok(());
    }
    let mac = cfg!(target_os = "macos");
    let path = Path::new(&launch.target);
    if path.is_absolute() && !path.exists() {
        return Err(format!("File not found: {}", launch.target));
    }
    let args = program::split_args(&launch.args);
    let runs = program::is_runnable(path);
    let mut command = if runs {
        let mut command = crate::extras::command(path);
        command.args(args);
        command
    } else {
        let mut command = crate::extras::command(Path::new(if mac { "/usr/bin/open" } else { "xdg-open" }));
        if program::is_app_bundle(path) {
            command.arg("-a").arg(path).arg("--args").args(args);
        } else {
            command.arg(&launch.target);
        }
        command
    };
    if let Some(cwd) = launch.cwd.as_deref().filter(|c| Path::new(c).is_dir()) {
        command.current_dir(cwd);
    }
    let mut child = command.spawn().map_err(|e| format!("Could not run {}: {e}", launch.target))?;
    if !runs {
        // The system's opener answers soon when nothing can open the item.
        for _ in 0..15 {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => return Ok(()),
                Ok(Some(_)) => return Err("No installed program can open this item".into()),
                _ => std::thread::sleep(std::time::Duration::from_millis(100)),
            }
        }
    }
    // Waiting releases the process entry when the program closes.
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// File picker. Uses the classic API because it returns the .lnk itself,
/// and not the program it points to, which would lose the arguments.
#[cfg(windows)]
pub fn pick_file(window: &tauri::WebviewWindow, what: &str) -> Result<Option<String>, String> {
    file_dialog(window, what, None)
}

/// Asks where to save a backup. Windows confirms before replacing an existing file.
#[cfg(windows)]
pub fn save_file(window: &tauri::WebviewWindow, name: &str) -> Result<Option<String>, String> {
    file_dialog(window, "backup", Some(name.to_string()))
}

#[cfg(windows)]
fn file_dialog(window: &tauri::WebviewWindow, what: &str, save_as: Option<String>) -> Result<Option<String>, String> {
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, GetSaveFileNameW, OFN_OVERWRITEPROMPT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_NODEREFERENCELINKS, OPENFILENAMEW,
    };

    let owner = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
    let filter = match what {
        "image" => "Images\0*.jpg;*.jpeg;*.png;*.webp\0\0",
        "script" => "Programs\0*.exe;*.bat;*.cmd\0\0",
        "manual" => "PDF manual\0*.pdf\0\0",
        "theme" => "Launcher theme\0*.zip\0\0",
        "backup" => "The Best Game Launcher backup\0*.clbackup\0\0",
        _ => "Programs and shortcuts\0*.exe;*.lnk;*.bat;*.cmd;*.url\0\0",
    };
    std::thread::spawn(move || {
        let filter: Vec<u16> = filter.encode_utf16().collect();
        let mut file = vec![0u16; 32768];
        let extension: Vec<u16> = "clbackup\0".encode_utf16().collect();
        for (slot, c) in file.iter_mut().zip(save_as.iter().flat_map(|n| n.encode_utf16())) {
            *slot = c;
        }
        // SAFETY: the zeroed structure is valid, and the buffers live until the end of the call.
        let picked = unsafe {
            let mut dialog: OPENFILENAMEW = std::mem::zeroed();
            dialog.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
            dialog.hwndOwner = owner as _;
            dialog.lpstrFilter = filter.as_ptr();
            dialog.lpstrFile = file.as_mut_ptr();
            dialog.nMaxFile = file.len() as u32;
            dialog.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_NODEREFERENCELINKS;
            if save_as.is_some() {
                dialog.Flags = OFN_EXPLORER | OFN_OVERWRITEPROMPT | OFN_NOCHANGEDIR;
                dialog.lpstrDefExt = extension.as_ptr();
                GetSaveFileNameW(&mut dialog) != 0
            } else {
                GetOpenFileNameW(&mut dialog) != 0
            }
        };
        let end = file.iter().position(|c| *c == 0).unwrap_or(0);
        picked.then(|| String::from_utf16_lossy(&file[..end]))
    })
    .join()
    .map_err(|_| "Could not open the file picker".into())
}

/// Windows folder picker.
#[cfg(windows)]
pub fn pick_folder(window: &tauri::WebviewWindow) -> Result<Option<String>, String> {
    use windows_sys::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows_sys::Win32::UI::Shell::{
        SHBrowseForFolderW, SHGetPathFromIDListW, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW,
    };

    let owner = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
    std::thread::spawn(move || {
        let title: Vec<u16> = "Folder with games or emulators\0".encode_utf16().collect();
        let mut path = [0u16; 260];
        // SAFETY: the zeroed structure is valid, and the title and path live until the end of the calls.
        let picked = unsafe {
            let com = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
            let mut info: BROWSEINFOW = std::mem::zeroed();
            info.hwndOwner = owner as _;
            info.lpszTitle = title.as_ptr();
            info.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;
            let list = SHBrowseForFolderW(&info);
            let ok = !list.is_null() && SHGetPathFromIDListW(list, path.as_mut_ptr()) != 0;
            CoTaskMemFree(list as _);
            if com >= 0 {
                CoUninitialize();
            }
            ok
        };
        let end = path.iter().position(|c| *c == 0).unwrap_or(0);
        picked.then(|| String::from_utf16_lossy(&path[..end]))
    })
    .join()
    .map_err(|_| "Could not open the folder picker".into())
}

#[cfg(not(windows))]
fn dialog(window: &tauri::WebviewWindow) -> tauri_plugin_dialog::FileDialogBuilder<tauri::Wry> {
    use tauri_plugin_dialog::DialogExt;
    window.dialog().file().set_parent(window)
}

#[cfg(not(windows))]
fn picked(path: Option<tauri_plugin_dialog::FilePath>) -> Result<Option<String>, String> {
    let path = path.map(|p| p.into_path()).transpose().map_err(|e| e.to_string())?;
    Ok(path.map(|p| p.to_string_lossy().into_owned()))
}

#[cfg(not(windows))]
pub fn pick_folder(window: &tauri::WebviewWindow) -> Result<Option<String>, String> {
    picked(dialog(window).blocking_pick_folder())
}

#[cfg(not(windows))]
pub fn save_file(window: &tauri::WebviewWindow, name: &str) -> Result<Option<String>, String> {
    picked(dialog(window).set_file_name(name).blocking_save_file())
}

#[cfg(not(windows))]
pub fn pick_file(window: &tauri::WebviewWindow, what: &str) -> Result<Option<String>, String> {
    let dialog = dialog(window);
    let dialog = match what {
        "image" => dialog.add_filter("Images", &["jpg", "jpeg", "png", "webp"]),
        "manual" => dialog.add_filter("PDF manual", &["pdf"]),
        "theme" => dialog.add_filter("Launcher theme", &["zip"]),
        "backup" => dialog.add_filter("The Best Game Launcher backup", &["clbackup"]),
        // Programs have no extension of their own outside Windows.
        _ => dialog,
    };
    picked(dialog.blocking_pick_file())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn missing_file_gives_clear_error() {
        let launch = Launch::uri(r"C:\does\not\exist\game.exe".into());
        assert!(open(&launch).unwrap_err().starts_with("File not found"));
    }
}
