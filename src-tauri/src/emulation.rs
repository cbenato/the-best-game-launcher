//! Commands of the Emulators section: folders, scan and each console's emulator.

use crate::{open, UserData};
use clauncher_core::emulators::{self, CustomConsole, Profile, Rom, Runner, CONSOLES};
use clauncher_core::program::is_runnable;
use clauncher_core::Item;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, State, WebviewWindow};

/// Common game folders, in English and Portuguese, offered when there are none yet.
const USUAL_FOLDERS: &[&str] = &["Games", "Jogos", "Emulators", "Emuladores", "ROMs"];

/// A console from the catalog or from the user.
struct Entry {
    id: String,
    name: String,
    cores: &'static [&'static str],
    exts: Vec<String>,
    icon: Option<String>,
    /// Created by the user.
    own: bool,
}

fn catalog(data: &UserData) -> Result<Vec<Entry>, String> {
    let custom = data.with(|db| db.custom_consoles())?;
    let known = CONSOLES.iter().map(|c| Entry {
        id: c.id.into(),
        name: c.name.into(),
        cores: c.cores,
        exts: c.extensions().into_iter().map(String::from).collect(),
        icon: None,
        own: false,
    });
    let own = custom.into_iter().map(|c| Entry { id: c.id, name: c.name, cores: &[], exts: c.exts, icon: c.icon, own: true });
    Ok(known.chain(own).collect())
}

fn runners(data: &UserData) -> Result<HashMap<String, Runner>, String> {
    let (found, profiles) = data.with(|db| Ok((db.emulators()?, db.profiles()?)))?;
    let auto = Profile::default();
    Ok(catalog(data)?
        .into_iter()
        .filter_map(|c| {
            let runner = Runner::resolve(&c.id, c.cores, profiles.get(&c.id).unwrap_or(&auto), &found)?;
            Some((c.id, runner))
        })
        .collect())
}

fn names(data: &UserData) -> Result<HashMap<String, String>, String> {
    Ok(catalog(data)?.into_iter().map(|c| (c.id, c.name)).collect())
}

pub fn items(data: &UserData) -> Result<Vec<Item>, String> {
    let names = names(data)?;
    let roms = data.with(|db| db.roms())?;
    Ok(roms.iter().map(|r| r.to_item(None, names.get(&r.console).cloned())).collect())
}

/// A console game with its name, without the command.
pub fn rom_item(data: &UserData, rom: &Rom) -> Item {
    rom.to_item(None, names(data).ok().and_then(|mut n| n.remove(&rom.console)))
}

pub fn find_rom(data: &UserData, id: &str) -> Option<Rom> {
    data.with(|db| db.roms()).ok()?.into_iter().find(|r| r.id == id)
}

fn dir_size(dir: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            match entry.file_type() {
                Ok(t) if t.is_dir() => stack.push(entry.path()),
                Ok(t) if t.is_file() => total += entry.metadata().map_or(0, |m| m.len()),
                _ => {}
            }
        }
    }
    total
}

#[derive(serde::Serialize)]
pub struct Space {
    id: String,
    bytes: u64,
    /// Disk, like `C:`, or where it is mounted.
    drive: String,
}

/// How much each game takes up. Only reads sizes; may take a while in large folders.
#[tauri::command(async)]
pub fn get_storage(data: State<UserData>) -> Result<Vec<Space>, String> {
    let (detected, roms) = data.with(|db| Ok((db.detected()?, db.roms()?)))?;
    let games = detected.into_iter().filter(|(_, installed)| *installed).filter_map(|(item, _)| {
        let dir = PathBuf::from(item.install_dir?);
        Some((item.id, item.size_bytes.unwrap_or_else(|| dir_size(&dir)), dir))
    });
    let roms = roms.into_iter().map(|r| {
        let path = PathBuf::from(&r.path);
        // An extracted Wii U game is the folder above `code`.
        let bytes = match path.parent().and_then(Path::parent) {
            Some(dir) if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("rpx")) => dir_size(dir),
            _ => path.metadata().map_or(0, |m| m.len()),
        };
        (r.id, bytes, path)
    });
    #[cfg(windows)]
    let drive = |p: &Path| p.components().next().map(|c| c.as_os_str().to_string_lossy().to_uppercase()).unwrap_or_default();
    #[cfg(not(windows))]
    let disks = crate::system::get_drives();
    #[cfg(not(windows))]
    let drive = |p: &Path| crate::system::drive_of(&disks, p);
    Ok(games.chain(roms).map(|(id, bytes, path)| Space { id, bytes, drive: drive(&path) }).collect())
}

/// The game ready to open directly in the emulator. The command comes from the scan and the database, never from the interface.
pub fn ready_item(data: &UserData, rom: &Rom) -> Result<Item, String> {
    let name = names(data)?.remove(&rom.console).unwrap_or_else(|| "console".into());
    let runner = runners(data)?
        .remove(rom.console.as_str())
        .ok_or_else(|| format!("Choose the emulator for {name} in Settings first"))?;
    if !runner.exe.is_file() {
        return Err(format!("The emulator no longer exists: {}", runner.exe.display()));
    }
    if !Path::new(&rom.path).is_file() {
        return Err(format!("The game file no longer exists: {}", rom.path));
    }
    Ok(rom.to_item(Some(&runner), Some(name)))
}

#[derive(serde::Serialize)]
pub struct ConsoleInfo {
    id: String,
    name: String,
    exts: Vec<String>,
    icon: Option<String>,
    /// Created by the user.
    own: bool,
    folders: Vec<PathBuf>,
    games: usize,
    /// Emulator in use, or `None` if it still needs setup.
    emulator: Option<String>,
    /// Arguments in use.
    args: Option<String>,
    /// The user chose the emulator or the arguments.
    custom: bool,
}

#[derive(serde::Serialize)]
pub struct Emulation {
    folders: Vec<PathBuf>,
    suggestions: Vec<PathBuf>,
    consoles: Vec<ConsoleInfo>,
}

#[tauri::command(async)]
pub fn get_emulation(data: State<UserData>) -> Result<Emulation, String> {
    let mut runners = runners(&data)?;
    let (folders, roms, profiles, assigned) =
        data.with(|db| Ok((db.emulator_folders()?, db.roms()?, db.profiles()?, db.console_folders()?)))?;
    let consoles = catalog(&data)?
        .into_iter()
        .map(|c| {
            let runner = runners.remove(&c.id);
            ConsoleInfo {
                folders: assigned.iter().filter(|f| f.console == c.id).map(|f| f.path.clone()).collect(),
                games: roms.iter().filter(|r| r.console == c.id).count(),
                emulator: runner.as_ref().map(|r| r.exe.to_string_lossy().into_owned()),
                args: runner.map(|r| r.args),
                custom: profiles.get(&c.id).is_some_and(|p| *p != Profile::default()),
                id: c.id,
                name: c.name,
                exts: c.exts,
                icon: c.icon,
                own: c.own,
            }
        })
        .collect();
    let suggestions = if folders.is_empty() {
        crate::found::drives()
            .iter()
            .flat_map(|d| USUAL_FOLDERS.iter().map(move |f| d.join(f)))
            .filter(|p| p.is_dir())
            .collect()
    } else {
        Vec::new()
    };
    Ok(Emulation { folders, suggestions, consoles })
}

/// Scans the folders and stores the result. Returns whether there was anything to scan.
#[tauri::command(async)]
pub fn scan_emulators(data: State<UserData>) -> Result<bool, String> {
    let (folders, assigned, custom) =
        data.with(|db| Ok((db.emulator_folders()?, db.console_folders()?, db.custom_consoles()?)))?;
    // The scan takes a while: the database is only locked when writing.
    let mut scan = emulators::scan(&folders, &assigned, &custom)?;
    let known = std::mem::take(&mut scan.emulators);
    scan.emulators = known.iter().cloned().chain(emulators::installed().into_iter().filter(|e| !known.contains(e))).collect();
    data.with(|db| db.replace_scan(&scan))?;
    Ok(!folders.is_empty() || !assigned.is_empty())
}

#[tauri::command(async)]
pub fn add_emulator_folder(data: State<UserData>, path: String) -> Result<(), String> {
    if !Path::new(&path).is_dir() {
        return Err("The folder does not exist".into());
    }
    data.with(|db| db.add_emulator_folder(&path))
}

#[tauri::command(async)]
pub fn remove_emulator_folder(data: State<UserData>, path: String) -> Result<(), String> {
    data.with(|db| db.remove_emulator_folder(&path))
}

/// Changes a console's emulator or arguments. `None` goes back to automatic.
#[tauri::command(async)]
pub fn set_console(
    data: State<UserData>,
    console: String,
    emulator: Option<String>,
    args: Option<String>,
) -> Result<(), String> {
    if !catalog(&data)?.iter().any(|c| c.id == console) {
        return Err("Unknown console".into());
    }
    if let Some(exe) = emulator.as_deref().map(Path::new) {
        if cfg!(windows) && !exe.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) || !is_runnable(exe) {
            return Err(if cfg!(windows) { "The emulator must be an .exe file" } else { "Use a program with permission to run" }.into());
        }
    }
    let args = args.map(|a| a.trim().to_string()).filter(|a| !a.is_empty());
    if args.as_ref().is_some_and(|a| !a.contains("{rom}")) {
        return Err("The arguments must include {rom}, which becomes the game path".into());
    }
    data.with(|db| db.set_profile(&console, &Profile { emulator, args }))
}

/// Links or unlinks a console's game folder.
#[tauri::command(async)]
pub fn set_console_folder(data: State<UserData>, console: String, path: String, on: bool) -> Result<(), String> {
    if !on {
        return data.with(|db| db.remove_console_folder(&console, &path));
    }
    if !catalog(&data)?.iter().any(|c| c.id == console) {
        return Err("Unknown console".into());
    }
    if !Path::new(&path).is_dir() {
        return Err("The folder does not exist".into());
    }
    data.with(|db| db.add_console_folder(&console, &path))
}

/// Creates or changes a user console and returns the id.
#[tauri::command(async)]
pub fn save_console(
    app: AppHandle,
    data: State<UserData>,
    id: Option<String>,
    name: String,
    exts: String,
    icon: Option<String>,
) -> Result<String, String> {
    let name = name.trim().to_string();
    let exts: Vec<String> = exts
        .split([',', ';', ' '])
        .map(|e| e.trim().trim_start_matches(['*', '.']).to_lowercase())
        .filter(|e| !e.is_empty())
        .collect();
    if name.is_empty() || exts.is_empty() || !exts.iter().all(|e| e.chars().all(char::is_alphanumeric)) {
        return Err("Enter the name and the game file extensions, such as zip, rom".into());
    }
    let all = data.with(|db| db.custom_consoles())?;
    if catalog(&data)?.iter().any(|c| c.name.eq_ignore_ascii_case(&name) && Some(&c.id) != id.as_ref()) {
        return Err(format!("There is already a console called {name}"));
    }
    let old = id.as_ref().and_then(|id| all.iter().find(|c| c.id == *id));
    let id = old.map_or_else(|| format!("custom{}", crate::play::now()), |c| c.id.clone());
    let before = old.and_then(|c| c.icon.clone());
    let changed = icon != before;
    let icon = if changed { icon.map(|i| crate::import_cover(&app, Path::new(&i))).transpose()? } else { icon };
    data.with(|db| db.save_custom_console(&CustomConsole { id: id.clone(), name, exts, icon }))?;
    if changed {
        crate::remove_cover(&app, before.as_deref());
    }
    Ok(id)
}

#[tauri::command(async)]
pub fn delete_console(app: AppHandle, data: State<UserData>, id: String) -> Result<(), String> {
    let icon = data.with(|db| db.custom_consoles())?.into_iter().find(|c| c.id == id).and_then(|c| c.icon);
    data.with(|db| db.delete_custom_console(&id))?;
    crate::remove_cover(&app, icon.as_deref());
    Ok(())
}

#[tauri::command(async)]
pub fn pick_folder(window: WebviewWindow) -> Result<Option<String>, String> {
    open::pick_folder(&window)
}
