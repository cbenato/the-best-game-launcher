//! Games found outside the stores: gathers the places to look and stores the chosen ones.

use crate::UserData;
use clauncher_core::discover::{self, squash, Found, Places};
use clauncher_core::program::is_runnable;
use clauncher_core::shortcut::Shortcut;
use clauncher_core::steam;
use clauncher_core::xbox::Package;
use clauncher_core::{ItemKind, Source};
use std::collections::HashSet;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};

/// Where to look for the usual folders: the drives or, outside Windows, the user's folder.
pub fn drives() -> Vec<PathBuf> {
    if !cfg!(windows) {
        return std::env::var_os("HOME").map(PathBuf::from).into_iter().collect();
    }
    ('C'..='Z').map(|d| PathBuf::from(format!("{d}:\\"))).filter(|p| p.is_dir()).collect()
}

/// Xbox game folders on every drive, including the default one.
#[cfg(windows)]
pub fn xbox_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = drives()
        .iter()
        .flat_map(|d| clauncher_core::xbox::gaming_roots(d).into_iter().chain([d.join("XboxGames")]))
        .filter(|p| p.is_dir())
        .collect();
    roots.sort();
    roots.dedup();
    roots
}

/// This user's Microsoft Store packages, from the Windows registry.
#[cfg(windows)]
pub fn packages() -> Vec<Package> {
    const KEY: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
    let Ok(all) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(KEY) else { return Vec::new() };
    all.enum_keys()
        .flatten()
        .filter_map(|full_name| {
            let key = all.open_subkey(&full_name).ok()?;
            Some(Package {
                name: key.get_value("DisplayName").unwrap_or_default(),
                root: PathBuf::from(key.get_value::<String, _>("PackageRootFolder").ok()?),
                apps: key.enum_keys().flatten().collect(),
                full_name,
            })
        })
        .collect()
}

/// Executables Windows recognized as games when they were opened.
#[cfg(windows)]
fn played() -> Vec<PathBuf> {
    let Ok(all) =
        winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(r"System\GameConfigStore\Children")
    else {
        return Vec::new();
    };
    all.enum_keys()
        .flatten()
        .filter_map(|k| all.open_subkey(k).ok()?.get_value::<String, _>("MatchedExeFullPath").ok())
        .map(PathBuf::from)
        .collect()
}

#[cfg(not(windows))]
pub fn packages() -> Vec<Package> {
    Vec::new()
}

#[cfg(not(windows))]
fn played() -> Vec<PathBuf> {
    Vec::new()
}

/// The same program with other arguments is another game (e.g. an emulator).
fn key(target: &str, args: &str) -> String {
    if args.is_empty() { target.to_lowercase() } else { format!("{}|{args}", target.to_lowercase()) }
}

/// "Non-Steam" shortcuts already registered in Steam.
fn foreign() -> Vec<Found> {
    steam::foreign_shortcuts(&crate::steam_root())
        .into_iter()
        // Outside Windows, Steam may open a Windows program through Proton; the launcher cannot.
        .filter(|s| cfg!(windows) || is_runnable(std::path::Path::new(&s.target)))
        .map(|s| {
            let installed = std::path::Path::new(&s.target).is_file();
            let detail = format!("Shortcut added to Steam: {}", s.target);
            let found = Found::new(s.name, s.target, detail, installed, installed);
            Found { id: key(&found.target, &s.args), args: s.args, cwd: s.cwd, ..found }
        })
        .collect()
}

/// Extra game folders.
fn folders(data: &UserData) -> Vec<PathBuf> {
    let json = data.with(|db| db.setting(FOLDERS)).ok().flatten().unwrap_or_default();
    serde_json::from_str(&json).unwrap_or_default()
}

const FOLDERS: &str = "game_folders";

#[tauri::command(async)]
pub fn get_game_folders(data: State<UserData>) -> Vec<PathBuf> {
    folders(&data)
}

#[tauri::command(async)]
pub fn set_game_folder(data: State<UserData>, path: PathBuf, on: bool) -> Result<(), String> {
    let mut all = folders(&data);
    all.retain(|p| *p != path);
    if on {
        if !path.is_dir() {
            return Err("The folder does not exist".into());
        }
        all.push(path);
    }
    let json = serde_json::to_string(&all).map_err(|e| e.to_string())?;
    data.with(|db| db.set_setting(FOLDERS, &json))
}

/// Searches again and removes what is already in the library.
fn search(app: &AppHandle, data: &UserData) -> Result<Vec<Found>, String> {
    let env = |name: &str| std::env::var(name).map(PathBuf::from).ok();
    let local = env("LOCALAPPDATA");
    let mut programs: Vec<PathBuf> = [env("ProgramFiles"), env("ProgramFiles(x86)"), local.clone()].into_iter().flatten().collect();
    programs.extend(local.map(|l| l.join("Programs")));
    for drive in drives() {
        programs.extend(["Games", "Jogos", "Program Files"].map(|n| drive.join(n)));
    }
    programs.extend(folders(data));
    // "C:\Program Files" is reached by two paths.
    let mut seen = HashSet::new();
    // The search recognizes Windows programs.
    programs.retain(|p| cfg!(windows) && p.is_dir() && seen.insert(p.to_string_lossy().to_lowercase()));

    let mut shortcuts: Vec<PathBuf> = [app.path().desktop_dir().ok(), env("PUBLIC").map(|p| p.join("Desktop"))].into_iter().flatten().collect();
    shortcuts.extend(
        [env("APPDATA"), env("PROGRAMDATA")].into_iter().flatten().map(|d| d.join(r"Microsoft\Windows\Start Menu")),
    );

    let library: Vec<_> = crate::connectors().iter().filter_map(|c| c.detect().ok()).flatten().collect();
    let manual = data.with(|db| db.shortcuts())?;
    let targets: HashSet<String> = library
        .iter()
        .map(|i| i.launch.target.to_lowercase())
        .chain(manual.iter().map(|s| s.target.to_lowercase()))
        .chain(manual.iter().map(|s| key(&s.target, &s.args)))
        .collect();
    // An old Steam or Epic shortcut may write the address differently: compares the name.
    let names: HashSet<String> =
        library.iter().filter(|i| i.source != Source::Emulator).map(|i| squash(&i.name)).collect();
    let emulators = data.with(|db| db.emulators())?;
    let skip = library
        .iter()
        .filter_map(|i| i.install_dir.as_ref().map(PathBuf::from))
        .chain(emulators.iter().filter_map(|e| e.parent().map(PathBuf::from)))
        .collect();

    let mut found = foreign();
    found.extend(discover::find(&Places { programs, shortcuts, played: played(), packages: packages(), skip }));
    let mut seen = HashSet::new();
    found.retain(|f| seen.insert(f.id.clone()));
    Ok(found.into_iter().filter(|f| !targets.contains(&f.id) && !names.contains(&squash(&f.name))).collect())
}

#[tauri::command(async)]
pub fn find_games(app: AppHandle, data: State<UserData>) -> Result<Vec<Found>, String> {
    search(&app, &data)
}

/// Stores the chosen ones as shortcuts. The interface only sends the ids; the target comes from the search.
#[tauri::command(async)]
pub fn add_found(app: AppHandle, data: State<UserData>, ids: Vec<String>) -> Result<usize, String> {
    let ids: HashSet<String> = ids.into_iter().collect();
    let chosen: Vec<Found> = search(&app, &data)?.into_iter().filter(|f| ids.contains(&f.id)).collect();
    for f in &chosen {
        let shortcut = Shortcut {
            id: 0,
            name: f.name.clone(),
            kind: ItemKind::Game,
            target: f.target.clone(),
            args: f.args.clone(),
            cwd: Some(f.cwd.clone()).filter(|c| std::path::Path::new(c).is_dir()).unwrap_or_default(),
            admin: false,
            cover: None,
        }
        .validated()?;
        data.with(|db| db.save_shortcut(&shortcut))?;
    }
    Ok(chosen.len())
}
