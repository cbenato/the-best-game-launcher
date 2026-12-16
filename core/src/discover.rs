//! Games outside the known stores. Only reads file names and internet shortcuts,
//! and the result is a suggestion: it joins the library when the user chooses it.

use crate::emulators;
use crate::xbox::Package;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

/// Games with their own program, without typical game engine files that give them away.
const KNOWN: &[(&str, &str)] = &[
    ("tibia", "Tibia"),
    ("rubinot", "RubinOT"),
    ("eveonline", "EVE Online"),
    ("minecraftlauncher", "Minecraft"),
    ("osu", "osu!"),
    ("worldofwarcraft", "World of Warcraft"),
    ("worldoftanks", "World of Tanks"),
    ("genshinimpact", "Genshin Impact"),
    ("honkaistarrail", "Honkai: Star Rail"),
    ("wutheringwaves", "Wuthering Waves"),
    ("escapefromtarkov", "Escape from Tarkov"),
    ("oldschoolrunescape", "Old School RuneScape"),
    ("runelite", "RuneLite"),
    ("ragnarokonline", "Ragnarok Online"),
];

/// Microsoft Store games that do not ship the Xbox game file.
const STORE: &[&str] = &["microsoft.microsoftsolitairecollection", "microsoft.minecraft", "king.com.", "robloxcorporation."];

/// Files that come with the most common game engines.
const ENGINE: &[&str] = &["unityplayer.dll", "steam_api64.dll", "steam_api.dll", "gameassembly.dll", "data.win"];

/// Parts of names of executables that ship with games but are not the game.
const NOT_GAME: &[&str] = &[
    "unins", "setup", "install", "crash", "report", "redist", "launcher", "update", "helper", "overlay", "service",
    "anticheat", "battleye", "easyanti", "dxwebsetup", "vc_", "webview", "webengine", "subprocess", "cefprocess", "config",
];

/// Folders without loose games: system, caches and stores that have a connector.
const SKIP: &[&str] = &[
    "windowsapps", "modifiablewindowsapps", "common files", "packages", "package cache", "temp", "cache", "node_modules",
    "steam", "steamapps", "steamlibrary", "riot games", "epic games", "xboxgames", "nuget", "npm-cache", "programs",
];

const MAX_DEPTH: usize = 4;
const MAX_FILES: usize = 20_000;

#[derive(Debug, Default)]
pub struct Places {
    /// Folders whose subfolders are one program each, like `C:\Program Files`.
    pub programs: Vec<PathBuf>,
    /// Folders with shortcuts: Desktop and Start menu.
    pub shortcuts: Vec<PathBuf>,
    /// Executables Windows has already recognized as games.
    pub played: Vec<PathBuf>,
    pub packages: Vec<Package>,
    /// Folders of games already in the library.
    pub skip: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Found {
    /// The target in lowercase: stable from one search to the next.
    pub id: String,
    pub name: String,
    /// Where it came from, for the user to recognize.
    pub detail: String,
    pub installed: bool,
    /// Certainly an installed game: comes already checked on screen.
    pub confident: bool,
    #[serde(skip)]
    pub target: String,
    #[serde(skip)]
    pub args: String,
    #[serde(skip)]
    pub cwd: String,
}

impl Found {
    pub fn new(name: String, target: String, detail: String, installed: bool, confident: bool) -> Self {
        Self { id: target.to_lowercase(), name, detail, installed, confident, target, args: String::new(), cwd: String::new() }
    }
}

/// Only letters and digits, to compare names written in different ways.
pub fn squash(name: &str) -> String {
    name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

fn known(name: &str) -> Option<&'static str> {
    let name = squash(name);
    // "RubinOT 2.0" and "RubinOT" are the same game.
    let name = name.trim_end_matches(|c: char| c.is_ascii_digit());
    KNOWN.iter().find(|(key, _)| *key == name).map(|(_, title)| *title)
}

fn lower(path: &Path) -> String {
    path.to_string_lossy().to_lowercase().replace('/', "\\")
}

fn inside(path: &Path, dir: &Path) -> bool {
    let (path, dir) = (lower(path), lower(dir));
    path.strip_prefix(dir.trim_end_matches('\\')).is_some_and(|rest| rest.is_empty() || rest.starts_with('\\'))
}

fn stem(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn is_game_exe(path: &Path) -> bool {
    let name = stem(path).to_lowercase();
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        && (known(&name).is_some() || !NOT_GAME.iter().any(|w| name.contains(w)))
        && !emulators::is_emulator(path)
}

struct Walk {
    /// Executable and depth.
    exes: Vec<(PathBuf, usize)>,
    engine: bool,
}

fn walk(dir: &Path, skip: &[PathBuf]) -> Walk {
    let mut found = Walk { exes: Vec::new(), engine: false };
    let mut stack = vec![(dir.to_path_buf(), 0)];
    let mut seen = 0;
    while let Some((dir, depth)) = stack.pop() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            seen += 1;
            if seen > MAX_FILES {
                return found;
            }
            // `file_type` does not follow links, so there is no infinite loop.
            let Ok(kind) = entry.file_type() else { continue };
            let path = entry.path();
            let name = file_name(&path).to_lowercase();
            if kind.is_dir() {
                // A store's or studio's program ships the same files as a game.
                if depth < MAX_DEPTH && !name.contains("launcher") && !SKIP.contains(&name.as_str()) && !skip.iter().any(|s| inside(&path, s)) {
                    stack.push((path, depth + 1));
                }
            } else if ENGINE.contains(&name.as_str()) || name.ends_with("-win64-shipping.exe") {
                found.engine = true;
                if is_game_exe(&path) {
                    found.exes.push((path, depth));
                }
            } else if is_game_exe(&path) {
                found.exes.push((path, depth));
            }
        }
    }
    found
}

/// The game in a program folder, if there is one.
fn game_in(dir: &Path, places: &Places) -> Option<Found> {
    let folder = file_name(dir);
    let Walk { mut exes, engine } = walk(dir, &places.skip);
    let played = |p: &Path| places.played.iter().any(|g| lower(g) == lower(p));
    let title = known(&folder).or_else(|| exes.iter().filter(|(_, d)| *d == 0).find_map(|(p, _)| known(&stem(p))));
    let was_played = exes.iter().any(|(p, _)| played(p));
    if title.is_none() && !engine && !was_played {
        return None;
    }
    exes.sort_by_key(|(p, depth)| {
        let size = fs::metadata(p).map_or(0, |m| m.len());
        (known(&stem(p)).is_none(), *depth, squash(&stem(p)) != squash(&folder), !played(p), std::cmp::Reverse(size))
    });
    let exe = exes.into_iter().next()?.0;
    let name = title.map_or(folder, String::from);
    let path = exe.to_string_lossy().into_owned();
    Some(Found::new(name, path.clone(), path, true, title.is_some() || was_played))
}

/// Store addresses an internet shortcut can open.
fn store_of(url: &str) -> Option<&'static str> {
    [
        ("com.epicgames.launcher://apps/", "Epic"),
        ("steam://rungameid/", "Steam"),
        ("uplay://launch/", "Ubisoft"),
        ("origin2://game/launch", "EA"),
        ("battlenet://", "Battle.net"),
        ("goggalaxy://", "GOG"),
        ("amazon-games://play/", "Amazon"),
    ]
    .iter()
    .find(|(prefix, _)| url.to_lowercase().starts_with(prefix))
    .map(|(_, store)| *store)
}

fn read_url_file(path: &Path) -> Option<Found> {
    let bytes = fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let value = |key: &str| text.lines().find_map(|l| l.trim().strip_prefix(key)).map(str::trim);
    let url = value("URL=")?;
    let store = store_of(url)?;
    // The shortcut's icon is in the game folder: if that is gone, the game was uninstalled.
    let installed = value("IconFile=").is_some_and(|i| Path::new(i).is_file());
    let detail = if installed { format!("{store} shortcut") } else { format!("{store}: not installed") };
    Some(Found::new(stem(path), url.to_string(), detail, installed, installed))
}

fn url_files(dir: &Path, depth: usize, out: &mut Vec<Found>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        let path = entry.path();
        if kind.is_dir() && depth > 0 {
            url_files(&path, depth - 1, out);
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("url")) {
            out.extend(read_url_file(&path));
        }
    }
}

pub fn find(places: &Places) -> Vec<Found> {
    let mut found = Vec::new();
    let mut dirs = Vec::new();
    for dir in places.programs.iter().filter_map(|p| fs::read_dir(p).ok()).flatten().flatten() {
        let path = dir.path();
        let name = file_name(&path).to_lowercase();
        let system = SKIP.contains(&name.as_str()) || name.starts_with("windows") || name.starts_with("microsoft");
        if !path.is_dir() || system || places.skip.iter().any(|s| inside(&path, s)) {
            continue;
        }
        if let Some(game) = game_in(&path, places) {
            found.push(game);
            dirs.push(path);
        }
    }
    // Games already opened that are outside the usual folders.
    for exe in &places.played {
        let in_store = lower(exe).split('\\').any(|part| part == "steamapps");
        let covered = dirs.iter().chain(&places.skip).any(|d| inside(exe, d));
        if in_store || covered || !is_game_exe(exe) || !exe.is_file() {
            continue;
        }
        let name = known(&stem(exe)).map_or_else(|| stem(exe), String::from);
        let path = exe.to_string_lossy().into_owned();
        found.push(Found::new(name, path.clone(), path, true, true));
    }
    for dir in &places.shortcuts {
        url_files(dir, 3, &mut found);
    }
    for package in &places.packages {
        let identity = package.identity().to_lowercase();
        if STORE.iter().any(|s| identity.starts_with(s)) && !package.name.contains("ms-resource:") {
            if let Some(target) = package.apps.first().and_then(|a| package.app_target(a)) {
                found.push(Found::new(package.name.clone(), target, "Microsoft Store".into(), true, false));
            }
        }
    }
    // The same shortcut is often on the Desktop and in the Start menu.
    found.sort_by(|a, b| a.id.cmp(&b.id));
    found.dedup_by(|a, b| a.id == b.id);
    found.sort_by_key(|f| (!f.confident, !f.installed, f.name.to_lowercase()));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, file: &str, text: &str) -> PathBuf {
        let path = file.split('/').fold(root.to_path_buf(), |p, part| p.join(part));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    #[cfg(windows)]
    #[test]
    fn finds_games_and_ignores_the_rest() {
        let root = std::env::temp_dir().join(format!("clauncher-search-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        let apps = root.join("Programs");
        let rubin = put(&apps, "RubinOT 2.0/RubinOT.exe", "");
        put(&apps, "RubinOT 2.0/unins000.exe", "");
        let unity = put(&apps, "My Game/My Game.exe", "");
        put(&apps, "My Game/UnityPlayer.dll", "");
        put(&apps, "My Game/UnityCrashHandler64.exe", "much larger");
        put(&apps, "Studio/REDlauncher/REDlauncher.exe", "");
        put(&apps, "Studio/REDlauncher/QtWebEngineProcess.exe", "");
        put(&apps, "Studio/REDlauncher/steam_api64.dll", "");
        put(&apps, "Editor/editor.exe", "");
        put(&apps, "Steam/game.exe", "");
        put(&apps, "Already Mine/UnityPlayer.dll", "");
        put(&apps, "Already Mine/game.exe", "");
        let inner = put(&apps, "Arcadia/bin/client.exe", "");
        let outer = put(&apps, "Arcadia/Arcadia.exe", "");
        let loose = put(&root, "loose/Loose Game.exe", "");
        let emulator = put(&root, "loose/retroarch.exe", "");
        let steam = put(&root, "steamapps/common/X/x.exe", "");
        let links = root.join("Shortcuts");
        put(&links, "old/Control.url", "[InternetShortcut]\r\nURL=com.epicgames.launcher://apps/x?action=launch\r\nIconFile=Z:\\nothing.exe\r\n");
        put(&links, "Site.url", "[InternetShortcut]\r\nURL=https://example.com\r\n");

        let found = find(&Places {
            programs: vec![apps.clone()],
            shortcuts: vec![links.clone(), links],
            played: vec![inner, loose.clone(), emulator, steam],
            packages: vec![Package {
                full_name: "Microsoft.MicrosoftSolitaireCollection_1_x64__8wekyb3d8bbwe".into(),
                name: "Solitaire".into(),
                apps: vec!["App".into()],
                ..Package::default()
            }],
            skip: vec![apps.join("Already Mine")],
        });
        let list: Vec<_> = found.iter().map(|f| (f.name.as_str(), f.target.as_str(), f.installed, f.confident)).collect();
        let text = |p: &Path| p.to_string_lossy().into_owned();
        assert_eq!(
            list,
            [
                ("Arcadia", text(&outer).as_str(), true, true),
                ("Loose Game", text(&loose).as_str(), true, true),
                ("RubinOT", text(&rubin).as_str(), true, true),
                ("My Game", text(&unity).as_str(), true, false),
                ("Solitaire", r"shell:AppsFolder\Microsoft.MicrosoftSolitaireCollection_8wekyb3d8bbwe!App", true, false),
                ("Control", "com.epicgames.launcher://apps/x?action=launch", false, false),
            ]
        );
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn known_names() {
        assert_eq!(known("eve-online"), Some("EVE Online"));
        assert_eq!(known("RubinOT 2.0"), Some("RubinOT"));
        assert_eq!(known("Tibia Maps"), None);
    }
}
