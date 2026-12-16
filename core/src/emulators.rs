//! Emulators: finds emulators and console games in the chosen
//! folders and builds the command that opens the game directly, in full screen.
//! Read only: never moves, changes or deletes files in these folders.

use crate::connector::{Item, ItemKind, Launch, Source};
use crate::program;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

pub struct Console {
    pub id: &'static str,
    pub name: &'static str,
    /// Extensions only this console uses.
    exts: &'static [&'static str],
    /// Extensions shared by several: only valid inside a folder with the console's name.
    shared_exts: &'static [&'static str],
    /// Folder names, without spaces or punctuation.
    folders: &'static [&'static str],
    /// RetroArch cores, in order of preference.
    pub cores: &'static [&'static str],
}

impl Console {
    pub fn extensions(&self) -> Vec<&'static str> {
        self.exts.iter().chain(self.shared_exts).copied().collect()
    }
}

/// Console added by the user.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomConsole {
    pub id: String,
    pub name: String,
    /// In lowercase and without the dot.
    pub exts: Vec<String>,
    pub icon: Option<String>,
}

/// Game folder the user linked to a console.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ConsoleFolder {
    pub console: String,
    pub path: PathBuf,
}

macro_rules! console {
    ($id:literal, $name:literal, $exts:expr, $shared:expr, $folders:expr, $cores:expr) => {
        Console { id: $id, name: $name, exts: &$exts, shared_exts: &$shared, folders: &$folders, cores: &$cores }
    };
}

pub const CONSOLES: &[Console] = &[
    console!("nes", "NES", ["nes", "fds"], ["zip", "7z"], ["nes", "famicom"], ["mesen", "fceumm", "nestopia"]),
    console!("snes", "SNES", ["sfc", "smc"], ["zip", "7z"], ["snes", "superfamicom", "supernintendo"], ["snes9x", "bsnes", "snes9x2010"]),
    console!("n64", "Nintendo 64", ["z64", "n64", "v64"], ["zip", "7z"], ["n64", "nintendo64"], ["mupen64plus_next", "parallel_n64"]),
    console!("gc", "GameCube", ["gcm"], ["iso", "rvz", "ciso"], ["gc", "gamecube", "ngc"], ["dolphin"]),
    console!("wii", "Wii", ["wbfs"], ["iso", "rvz", "ciso"], ["wii"], ["dolphin"]),
    console!("wiiu", "Wii U", ["wua", "wud", "wux"], [], ["wiiu"], []),
    console!("switch", "Switch", ["nsp", "xci"], [], ["switch", "nintendoswitch", "nsw"], []),
    console!("gb", "Game Boy", ["gb"], ["zip", "7z"], ["gb", "gameboy"], ["gambatte", "sameboy", "mgba"]),
    console!("gbc", "Game Boy Color", ["gbc"], ["zip", "7z"], ["gbc", "gameboycolor"], ["gambatte", "sameboy", "mgba"]),
    console!("gba", "Game Boy Advance", ["gba"], ["zip", "7z"], ["gba", "gameboyadvance"], ["mgba", "vba_next"]),
    console!("nds", "Nintendo DS", ["nds"], ["zip", "7z"], ["ds", "nds", "nintendods"], ["melondsds", "melonds", "desmume"]),
    console!("3ds", "Nintendo 3DS", ["3ds", "cci", "cxi"], [], ["3ds", "nintendo3ds"], ["citra", "citra_canary"]),
    console!("ps1", "PS1", [], ["cue", "chd", "pbp", "m3u"], ["ps1", "psx", "playstation"], ["swanstation", "mednafen_psx_hw", "pcsx_rearmed"]),
    console!("ps2", "PS2", [], ["iso", "chd", "cso", "cue", "gz", "m3u"], ["ps2", "playstation2"], ["pcsx2"]),
    console!("psp", "PSP", [], ["iso", "cso", "pbp", "chd"], ["psp"], ["ppsspp"]),
    console!("ms", "Master System", ["sms"], ["zip", "7z"], ["mastersystem", "sms"], ["genesis_plus_gx", "picodrive"]),
    console!("md", "Mega Drive", ["smd"], ["md", "gen", "bin", "zip", "7z"], ["megadrive", "genesis", "md"], ["genesis_plus_gx", "picodrive"]),
    console!("saturn", "Saturn", [], ["cue", "chd", "m3u"], ["saturn", "segasaturn"], ["mednafen_saturn", "yabasanshiro"]),
    console!("dc", "Dreamcast", ["gdi", "cdi"], ["chd", "m3u"], ["dreamcast", "dc"], ["flycast"]),
    console!("ps3", "PS3", [], ["iso", "pkg"], ["ps3", "playstation3"], []),
    console!("xbox", "Xbox", ["xiso"], ["iso"], ["xbox", "xboxclassic", "originalxbox"], []),
    console!("xbox360", "Xbox 360", ["zar"], ["iso", "xex"], ["xbox360", "x360"], []),
    console!("gg", "Game Gear", [], ["gg", "zip", "7z"], ["gamegear", "gg"], ["genesis_plus_gx", "gearsystem"]),
    console!("segacd", "Sega CD", [], ["cue", "chd", "m3u"], ["segacd", "megacd"], ["genesis_plus_gx", "picodrive"]),
    console!("32x", "Sega 32X", ["32x"], ["zip", "7z"], ["32x", "sega32x"], ["picodrive"]),
    console!("vb", "Virtual Boy", [], ["vb", "zip", "7z"], ["virtualboy", "vb"], ["mednafen_vb"]),
    console!("ngp", "Neo Geo Pocket", ["ngp"], ["ngc", "zip", "7z"], ["neogeopocket", "neogeopocketcolor", "ngp", "ngpc"], ["mednafen_ngp", "race"]),
    console!("ws", "WonderSwan", ["wsc"], ["ws", "zip", "7z"], ["wonderswan", "wonderswancolor", "ws", "wsc"], ["mednafen_wswan"]),
    console!("atari7800", "Atari 7800", ["a78"], ["bin", "zip", "7z"], ["atari7800", "7800"], ["prosystem"]),
    console!("lynx", "Atari Lynx", ["lnx"], ["zip", "7z"], ["lynx", "atarilynx"], ["handy", "mednafen_lynx"]),
    console!("jaguar", "Atari Jaguar", ["j64", "jag"], ["zip", "7z"], ["jaguar", "atarijaguar"], ["virtualjaguar"]),
    console!("3do", "3DO", [], ["cue", "chd", "iso"], ["3do"], ["opera"]),
    console!("arcade", "Arcade", [], ["zip", "7z", "chd"], ["arcade", "mame", "fbneo"], ["fbneo", "mame"]),
    console!("neogeo", "Neo Geo", ["neo"], ["zip", "7z"], ["neogeo"], ["fbneo", "geolith"]),
    console!("atari2600", "Atari 2600", ["a26"], ["bin", "zip", "7z"], ["atari2600", "2600"], ["stella"]),
    console!("pce", "PC Engine", ["pce"], ["cue", "chd", "zip", "7z"], ["pcengine", "turbografx16", "pce"], ["mednafen_pce", "mednafen_pce_fast"]),
];

pub fn console(id: &str) -> Option<&'static Console> {
    CONSOLES.iter().find(|c| c.id == id)
}

struct EmulatorKind {
    /// Executable names, in lowercase and without `.exe`.
    files: &'static [&'static str],
    consoles: &'static [&'static str],
    /// `{rom}` becomes the game path and `{core}` the RetroArch core.
    args: &'static str,
}

/// Dedicated emulators first: for the same console, they beat RetroArch.
const EMULATORS: &[EmulatorKind] = &[
    EmulatorKind { files: &["cemu"], consoles: &["wiiu"], args: r#"-f -g "{rom}""# },
    EmulatorKind { files: &["eden", "citron", "sudachi", "suyu", "torzu", "yuzu"], consoles: &["switch"], args: r#"-f -g "{rom}""# },
    EmulatorKind { files: &["ryujinx"], consoles: &["switch"], args: r#"--fullscreen "{rom}""# },
    EmulatorKind { files: &["dolphin", "dolphin-emu"], consoles: &["gc", "wii"], args: r#"-b -C Dolphin.Display.Fullscreen=True -e "{rom}""# },
    EmulatorKind { files: &["pcsx2-qt", "pcsx2-qtx64", "pcsx2-qtx64-avx2", "pcsx2-v2"], consoles: &["ps2"], args: r#"-batch -fullscreen -- "{rom}""# },
    EmulatorKind { files: &["pcsx2", "pcsx2x64", "pcsx2x64-avx2"], consoles: &["ps2"], args: r#"--fullscreen --nogui "{rom}""# },
    EmulatorKind { files: &["duckstation-qt-x64-releaseltcg", "duckstation-qt", "duckstation"], consoles: &["ps1"], args: r#"-batch -fullscreen -- "{rom}""# },
    EmulatorKind { files: &["ppssppwindows64", "ppssppwindows", "ppssppsdl", "ppssppqt", "ppsspp"], consoles: &["psp"], args: r#"--fullscreen "{rom}""# },
    EmulatorKind { files: &["melonds"], consoles: &["nds"], args: r#"-f "{rom}""# },
    EmulatorKind { files: &["azahar", "lime3ds", "citra-qt"], consoles: &["3ds"], args: r#"-f "{rom}""# },
    EmulatorKind { files: &["mgba", "mgba-qt"], consoles: &["gba", "gbc", "gb"], args: r#"-f "{rom}""# },
    EmulatorKind { files: &["rpcs3"], consoles: &["ps3"], args: r#"--no-gui --fullscreen "{rom}""# },
    EmulatorKind { files: &["stella"], consoles: &["atari2600"], args: r#"-fullscreen 1 "{rom}""# },
    EmulatorKind { files: &["xemu"], consoles: &["xbox"], args: r#"-full-screen -dvd_path "{rom}""# },
    EmulatorKind { files: &["xenia_canary", "xenia", "xenia_edge"], consoles: &["xbox360"], args: r#"--fullscreen=true "{rom}""# },
    EmulatorKind { files: &["snes9x-x64", "snes9x", "snes9x-gtk"], consoles: &["snes"], args: r#"-fullscreen "{rom}""# },
    EmulatorKind { files: &["mesen"], consoles: &["nes", "snes", "gb", "gbc", "gba", "ms", "gg", "pce", "ws"], args: r#"--fullscreen "{rom}""# },
    EmulatorKind { files: &["ares"], consoles: &["n64", "nes", "snes", "md", "ms", "gg", "segacd", "32x", "gb", "gbc", "gba", "pce", "ngp", "ws"], args: r#"--fullscreen "{rom}""# },
    EmulatorKind { files: &["rmg"], consoles: &["n64"], args: r#"--fullscreen "{rom}""# },
    EmulatorKind { files: &["project64"], consoles: &["n64"], args: r#""{rom}""# },
    EmulatorKind { files: &["desmume"], consoles: &["nds"], args: r#""{rom}""# },
    EmulatorKind { files: &["fceux64", "fceux"], consoles: &["nes"], args: r#""{rom}""# },
    EmulatorKind { files: &["redream"], consoles: &["dc"], args: r#""{rom}""# },
    EmulatorKind { files: &["mednafen"], consoles: &["ps1", "saturn", "pce", "vb", "ngp", "ws", "lynx"], args: r#"-video.fs 1 "{rom}""# },
    EmulatorKind { files: &["flycast"], consoles: &["dc"], args: r#""{rom}""# },
    EmulatorKind {
        files: &["retroarch"],
        consoles: &[
            "nes", "snes", "n64", "gb", "gbc", "gba", "nds", "3ds", "ps1", "ps2", "psp", "gc", "wii", "ms", "md", "saturn", "dc", "arcade", "neogeo", "atari2600", "pce",
            "gg", "segacd", "32x", "vb", "ngp", "ws", "atari7800", "lynx", "jaguar", "3do",
        ],
        args: r#"-f -L "{core}" "{rom}""#,
    },
];

fn emulator_kind(exe: &Path) -> Option<(usize, &'static EmulatorKind)> {
    let name = exe.file_name()?.to_str()?.to_lowercase();
    let known = |matches: &dyn Fn(&str) -> bool| EMULATORS.iter().enumerate().find(|(_, k)| k.files.iter().any(|f| matches(f)));
    if cfg!(windows) {
        let stem = name.strip_suffix(".exe")?;
        return known(&|f| f == stem);
    }
    // AppImage names carry the version and the system: `pcsx2-v2.0.2-linux-x64.AppImage`.
    if let Some(stem) = name.strip_suffix(".appimage") {
        return known(&|f| stem.strip_prefix(f).is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric())));
    }
    // On Linux, `dolphin` is the KDE file manager.
    if cfg!(target_os = "linux") && name == "dolphin" {
        return None;
    }
    known(&|f| f == name)
}

/// Emulators installed on the system, outside the folders the user chose.
#[cfg(windows)]
pub fn installed() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn installed() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    for apps in [PathBuf::from("/Applications"), home.join("Applications")] {
        dirs.extend(fs::read_dir(&apps).into_iter().flatten().flatten().map(|e| e.path().join("Contents/MacOS")));
        dirs.push(apps);
    }
    let mut seen = HashSet::new();
    dirs.iter()
        .filter(|d| d.is_absolute())
        .flat_map(|d| files(d))
        .filter(|f| emulator_kind(f).is_some() && program::is_runnable(f))
        // `/bin` is often a link to `/usr/bin`.
        .filter(|f| seen.insert(f.canonicalize().unwrap_or_else(|_| f.clone())))
        .collect()
}

/// Is the file a known emulator?
pub fn is_emulator(exe: &Path) -> bool {
    emulator_kind(exe).is_some()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rom {
    pub id: String,
    pub console: String,
    pub name: String,
    pub path: String,
}

#[derive(Debug, Default, PartialEq)]
pub struct Scan {
    pub emulators: Vec<PathBuf>,
    pub roms: Vec<Rom>,
}

/// The user's choices for a console. Empty means "automatic".
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Profile {
    pub emulator: Option<String>,
    pub args: Option<String>,
}

/// Emulator and arguments of a console, already resolved.
#[derive(Debug, Clone, PartialEq)]
pub struct Runner {
    pub exe: PathBuf,
    /// Still with `{rom}`.
    pub args: String,
}

impl Runner {
    /// Uses the user's choice or, without one, the best emulator found.
    pub fn resolve(console: &str, cores: &[&str], profile: &Profile, found: &[PathBuf]) -> Option<Self> {
        let exe = match &profile.emulator {
            Some(path) => PathBuf::from(path),
            None => found
                .iter()
                .filter_map(|p| emulator_kind(p).map(|(rank, kind)| (rank, kind, p)))
                .filter(|(_, kind, p)| {
                    kind.consoles.contains(&console)
                        && (!kind.args.contains("{core}") || core_for(p, cores).is_some())
                })
                .min_by_key(|(rank, _, p)| (*rank, p.as_os_str().len()))
                .map(|(_, _, p)| p.clone())?,
        };
        let args = profile
            .args
            .clone()
            .or_else(|| emulator_kind(&exe).map(|(_, k)| k.args.to_string()))
            .unwrap_or_else(|| r#""{rom}""#.into());
        let args = if args.contains("{core}") {
            args.replace("{core}", &program::quotable(&core_for(&exe, cores)?.to_string_lossy()))
        } else {
            args
        };
        Some(Self { exe, args })
    }

    pub fn launch(&self, rom: &str) -> Launch {
        Launch {
            target: self.exe.to_string_lossy().into_owned(),
            // The name cannot break out of the template's quotes.
            args: self.args.replace("{rom}", &program::quotable(rom)),
            cwd: self.exe.parent().map(|p| p.to_string_lossy().into_owned()),
            admin: false,
        }
    }
}

fn core_for(retroarch: &Path, names: &[&str]) -> Option<PathBuf> {
    let mut dirs = vec![retroarch.parent()?.join("cores")];
    if !cfg!(windows) {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        dirs.extend([home.join(".config/retroarch/cores"), home.join("Library/Application Support/RetroArch/cores")]);
        dirs.extend(["/usr/lib/libretro", "/usr/lib/x86_64-linux-gnu/libretro", "/usr/lib64/libretro"].map(PathBuf::from));
    }
    names.iter().flat_map(|c| dirs.iter().map(move |d| d.join(format!("{c}_libretro{}", std::env::consts::DLL_SUFFIX)))).find(|p| p.is_file())
}

impl Rom {
    pub fn to_item(&self, runner: Option<&Runner>, console: Option<String>) -> Item {
        Item {
            id: self.id.clone(),
            source: Source::Emulator,
            kind: ItemKind::Game,
            name: self.name.clone(),
            install_dir: None,
            size_bytes: None,
            launch: runner.map(|r| r.launch(&self.path)).unwrap_or_default(),
            cover: None,
            icon: None,
            console,
        }
    }
}

/// Internal folders of emulators and the system, which never have games.
const SKIP: &[&str] = &[
    "nand", "sdmc", "shader", "shaders", "shadercache", "graphicpacks", "cache", "keys", "system", "assets",
    "node_modules", "$recycle.bin", "system volume information",
];

fn squash(name: &str) -> String {
    name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

fn console_of_folder(name: &str) -> Option<&'static Console> {
    let name = squash(name);
    CONSOLES.iter().find(|c| c.folders.contains(&name.as_str()))
}

fn console_of_file(ext: &str, folder: Option<&'static Console>) -> Option<&'static Console> {
    folder
        .filter(|c| c.exts.contains(&ext) || c.shared_exts.contains(&ext))
        .or_else(|| CONSOLES.iter().find(|c| c.exts.contains(&ext)))
}

/// Folder the scan is in.
struct Place {
    dir: PathBuf,
    console: Option<&'static Console>,
    /// First folder below the console's: the one that carries the game's name.
    game: Option<String>,
    depth: usize,
}

/// Searches the general folders and the ones the user linked to a console, which have the last word.
pub fn scan(folders: &[PathBuf], assigned: &[ConsoleFolder], custom: &[CustomConsole]) -> Result<Scan, String> {
    let mut result = Scan::default();
    let mut switch: Vec<(PathBuf, u64)> = Vec::new();
    for folder in folders {
        // A disconnected disk must not empty the library.
        if !folder.is_dir() {
            return Err(format!("Emulators: the folder {} is not available", folder.display()));
        }
        let console = folder.file_name().and_then(|n| console_of_folder(n.to_str()?));
        let mut stack = vec![Place { dir: folder.clone(), console, game: None, depth: 0 }];
        while let Some(place) = stack.pop() {
            scan_dir(&place, &mut stack, &mut result, &mut switch);
        }
        // Emulators are often beside the games folder: looks only one level.
        for dir in folder.parent().and_then(|p| fs::read_dir(p).ok()).into_iter().flatten().flatten() {
            result.emulators.extend(files(&dir.path()).into_iter().filter(|f| emulator_kind(f).is_some()));
        }
    }
    result.roms.extend(switch_games(std::mem::take(&mut switch)));
    for ConsoleFolder { console: id, path } in assigned {
        if !path.is_dir() {
            return Err(format!("Emulators: the folder {} is not available", path.display()));
        }
        result.roms.retain(|r| !Path::new(&r.path).starts_with(path));
        if let Some(c) = console(id) {
            let mut stack = vec![Place { dir: path.clone(), console: Some(c), game: None, depth: 0 }];
            while let Some(place) = stack.pop() {
                scan_dir(&place, &mut stack, &mut result, &mut switch);
            }
            result.roms.extend(switch_games(std::mem::take(&mut switch)));
        } else if let Some(c) = custom.iter().find(|c| c.id == *id) {
            scan_custom(c, path, 0, &mut result.roms);
        }
    }
    merge_discs(&mut result.roms);
    result.emulators.sort();
    result.emulators.dedup();
    result.roms.sort_by_cached_key(|r| r.id.clone());
    result.roms.dedup_by(|a, b| a.id == b.id);
    result.roms.sort_by_cached_key(|r| r.name.to_lowercase());
    Ok(result)
}

/// Disc number in the name tags: `(Disc 2)`, `(Disco 2 de 3)`, `[CD2]`.
fn disc_number(file: &str) -> Option<u32> {
    file.to_lowercase().split(['(', '[', ')', ']']).skip(1).find_map(|tag| {
        let rest = ["disc", "disk", "disco", "cd"].iter().filter_map(|p| tag.trim().strip_prefix(p)).last()?;
        rest.trim_start_matches(['o', ' ']).split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
    })
}

/// A multi-disc game appears once: through the `.m3u` list or, without one, the first disc.
fn merge_discs(roms: &mut Vec<Rom>) {
    let mut listed = HashSet::new();
    for r in roms.iter().filter(|r| r.path.to_lowercase().ends_with(".m3u")) {
        let dir = Path::new(&r.path).parent().unwrap_or(Path::new(""));
        let text = fs::read_to_string(&r.path).unwrap_or_default();
        listed.extend(text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(|l| dir.join(l)));
    }
    roms.retain(|r| !listed.contains(Path::new(&r.path)));
    let disc = |r: &Rom| disc_number(&Path::new(&r.path).file_name().unwrap_or_default().to_string_lossy());
    let first: HashSet<(String, String)> =
        roms.iter().filter(|r| disc(r) == Some(1)).map(|r| (r.console.clone(), r.name.clone())).collect();
    roms.retain(|r| disc(r).is_none_or(|n| n < 2) || !first.contains(&(r.console.clone(), r.name.clone())));
}

/// User console: any file with one of its extensions counts.
fn scan_custom(console: &CustomConsole, dir: &Path, depth: usize, roms: &mut Vec<Rom>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        let path = entry.path();
        if kind.is_dir() && depth < 8 {
            scan_custom(console, &path, depth + 1, roms);
        }
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if kind.is_file() && console.exts.contains(&ext) {
            roms.push(rom(&console.id, clean_name(&path.file_stem().unwrap_or_default().to_string_lossy()), &path));
        }
    }
}

fn files(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect()
}

fn scan_dir(place: &Place, stack: &mut Vec<Place>, result: &mut Scan, switch: &mut Vec<(PathBuf, u64)>) {
    if let Some(rpx) = wiiu_executable(&place.dir) {
        if let Some(name) = wiiu_name(place) {
            result.roms.push(rom("wiiu", name, &rpx));
        }
        return; // the rest of the folder is game content
    }
    let disc = place.dir.join("PS3_GAME").join("USRDIR").join("EBOOT.BIN");
    if place.console.is_some_and(|c| c.id == "ps3") && disc.is_file() {
        let name = place.game.clone().or_else(|| Some(place.dir.file_name()?.to_string_lossy().into_owned()));
        result.roms.push(rom("ps3", clean_name(&name.unwrap_or_default()), &disc));
        return;
    }

    let Ok(entries) = fs::read_dir(&place.dir) else { return };
    let mut dirs = Vec::new();
    let mut emulator_here = false;
    for entry in entries.flatten() {
        let path = entry.path();
        // file_type does not follow links, so there is no risk of a loop.
        match entry.file_type() {
            Ok(t) if t.is_dir() => dirs.push(path),
            Ok(t) if t.is_file() => {
                if emulator_kind(&path).is_some() {
                    emulator_here = true;
                    result.emulators.push(path);
                    continue;
                }
                let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
                match console_of_file(&ext, place.console) {
                    Some(c) if c.id == "switch" => switch.push((path, entry.metadata().map_or(0, |m| m.len()))),
                    // In an extracted Xbox 360 game, only `default.xex` opens.
                    Some(_) if ext == "xex" && !entry.file_name().eq_ignore_ascii_case("default.xex") => {}
                    Some(c) => {
                        let file = entry.file_name().to_string_lossy().into_owned();
                        let generic = ["eboot", "default", "disc", "game"].contains(&squash(&clean_name(&file)).as_str());
                        let name = place.game.as_ref().filter(|_| generic).unwrap_or(&file);
                        result.roms.push(rom(c.id, clean_name(name), &path));
                    }
                    None => {}
                }
            }
            _ => {}
        }
    }

    for dir in dirs {
        let Some(name) = dir.file_name().and_then(|n| n.to_str()).map(String::from) else { continue };
        let console = console_of_folder(&name);
        let rom_folder = console.is_some() || ["roms", "games", "jogos", "isos"].contains(&squash(&name).as_str());
        let skip = emulator_here || name.starts_with('.') || SKIP.contains(&name.to_lowercase().as_str());
        if place.depth >= 8 || (skip && !rom_folder) {
            continue;
        }
        let game = match (console, place.console) {
            (Some(_), _) | (None, None) => None,
            (None, Some(_)) => place.game.clone().or(Some(name)),
        };
        stack.push(Place { dir, console: console.or(place.console), game, depth: place.depth + 1 });
    }
}

fn rom(console: &str, name: String, path: &Path) -> Rom {
    let path = path.to_string_lossy().into_owned();
    // FNV-1a of the path: stable between scans, so the "hidden" flag and the cover remain valid.
    let hash = path
        .to_lowercase()
        .bytes()
        .fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    Rom { id: format!("emu:{console}:{hash:016x}"), console: console.into(), name, path }
}

/// Extracted Wii U game: folder with `content` and an `.rpx` in `code`.
fn wiiu_executable(dir: &Path) -> Option<PathBuf> {
    if !dir.join("content").is_dir() {
        return None;
    }
    files(&dir.join("code")).into_iter().find(|f| f.extension().is_some_and(|e| e.eq_ignore_ascii_case("rpx")))
}

/// Update or extra content folders: `Update v64`, `DLC`, `0005000e`…
fn is_extra(component: &str) -> bool {
    let c = component.to_lowercase();
    c == "0005000e"
        || c == "0005000c"
        || ["update", "dlc", "aoc"]
            .iter()
            .filter_map(|p| c.strip_prefix(p))
            .any(|rest| !rest.starts_with(|ch: char| ch.is_alphabetic()))
}

/// Game name, or `None` if the folder is an update or extra content.
fn wiiu_name(place: &Place) -> Option<String> {
    let meta = fs::read_to_string(place.dir.join("meta").join("meta.xml")).unwrap_or_default();
    let title_id = xml_text(&meta, "title_id").unwrap_or_default().to_lowercase();
    if title_id.starts_with("0005000e")
        || title_id.starts_with("0005000c")
        || place.dir.components().filter_map(|c| c.as_os_str().to_str()).any(is_extra)
    {
        return None;
    }
    // The folder name comes first: in converted games, meta.xml often belongs to another game.
    place
        .game
        .as_deref()
        .map(clean_name)
        .or_else(|| xml_text(&meta, "longname_en").map(|n| n.split_whitespace().collect::<Vec<_>>().join(" ")))
        .or_else(|| place.dir.file_name().map(|n| clean_name(&n.to_string_lossy())))
        .filter(|n| !n.is_empty())
}

fn xml_text(xml: &str, tag: &str) -> Option<String> {
    let rest = &xml[xml.find(&format!("<{tag}"))?..];
    let text = &rest[rest.find('>')? + 1..];
    let text = text[..text.find("</")?].trim();
    (!text.is_empty()).then(|| text.replace("&amp;", "&").replace("&apos;", "'"))
}

/// Title code in brackets, e.g. `[0100DCA0064A6000]`.
fn title_id(name: &str) -> Option<u64> {
    name.split(['[', ']'])
        .find(|p| p.len() == 16 && p.bytes().all(|b| b.is_ascii_hexdigit()))
        .and_then(|p| u64::from_str_radix(p, 16).ok())
}

/// Separates games from updates and DLCs, which on Switch are files just like the games.
/// By the code: a game ends in 000, an update in 800, and DLC is in the next range.
fn switch_games(all: Vec<(PathBuf, u64)>) -> Vec<Rom> {
    let mut roms = Vec::new();
    let mut groups: HashMap<u64, Vec<(PathBuf, u64, bool)>> = HashMap::new();
    let file_name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    for (path, size) in all {
        let name = file_name(&path);
        match title_id(&name) {
            None => roms.push(rom("switch", clean_name(&name), &path)),
            Some(id) if id & 0x1000 != 0 => {} // DLC
            Some(id) => {
                let is_base = id & 0xFFF == 0;
                // Some games come with the update's code, but version zero gives them away.
                if is_base || name.to_lowercase().contains("[v0]") {
                    groups.entry(id & !0x1FFF).or_default().push((path, size, is_base));
                }
            }
        }
    }
    for mut copies in groups.into_values() {
        // Prefers the right code, then the largest file; the path always breaks ties the same way.
        copies.sort_by(|a, b| (b.2, b.1, &a.0).cmp(&(a.2, a.1, &b.0)));
        let path = &copies[0].0;
        roms.push(rom("switch", clean_name(&file_name(path)), path));
    }
    roms
}

/// Display name: without extension, region, version and other tags in parentheses or brackets.
pub fn clean_name(file: &str) -> String {
    let is_rom_ext = |ext: &str| {
        let ext = ext.to_lowercase();
        CONSOLES.iter().any(|c| c.exts.contains(&ext.as_str()) || c.shared_exts.contains(&ext.as_str()))
    };
    let mut name = file;
    while let Some((stem, _)) = name.rsplit_once('.').filter(|(_, ext)| is_rom_ext(ext)) {
        name = stem;
    }
    let cut = name.find(['(', '[']).filter(|i| *i > 0).unwrap_or(name.len());
    let name = name[..cut].replace('_', " ");
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = name.trim_end_matches([' ', '-']).trim_end_matches(" NDS");
    // "Legend of Zelda, The - Ocarina" → "The Legend of Zelda - Ocarina"
    if let Some((before, rest)) = name.split_once(", The") {
        if rest.is_empty() || rest.starts_with(" -") {
            return format!("The {before}{rest}");
        }
    }
    name.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("clauncher-{name}-{}", std::process::id())).join("games");
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put(root: &Path, file: &str, size: usize) {
        let path = file.split('/').fold(root.to_path_buf(), |p, c| p.join(c));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![0u8; size]).unwrap();
    }

    fn names(scan: &Scan, console: &str) -> Vec<String> {
        scan.roms.iter().filter(|r| r.console == console).map(|r| r.name.clone()).collect()
    }

    #[test]
    fn cleans_names() {
        assert_eq!(clean_name("GoldenEye 007 (U) [!].z64"), "GoldenEye 007");
        assert_eq!(
            clean_name("Legend of Zelda, The - Ocarina of Time - Master Quest (E) [!].z64"),
            "The Legend of Zelda - Ocarina of Time - Master Quest"
        );
        assert_eq!(clean_name("Zelda BOTW [01007EF00011E000][v0].nsp.nsp"), "Zelda BOTW");
        assert_eq!(clean_name("New Super Mario Bros. U Deluxe (Eur) - site.xci"), "New Super Mario Bros. U Deluxe");
        assert_eq!(clean_name("Pokemon Diamond NDS [ADAE63]"), "Pokemon Diamond");
    }

    #[test]
    fn switch_lists_games_not_updates() {
        let root = temp("switch");
        put(&root, "Switch/Game A [0100DCA0064A6000][v0].nsp", 50);
        put(&root, "Switch/Game A [0100DCA0064A6800][v65536].nsp", 90);
        put(&root, "Switch/Game A DLC [0100DCA0064A7001][v0].nsp", 10);
        put(&root, "Switch/Game A extra/Game A [0100DCA0064A6000][v0].nsp", 50);
        put(&root, "Switch/Game B [0100ABF008968800][v0].nsp", 70);
        put(&root, "Switch/Game B [0100ABF008968800][v1.4.0]v327680.nsp", 20);
        put(&root, "Switch/Game C (Eur).xci", 10);
        put(&root, "Switch/downloading.xci.crdownload", 10);
        put(&root, "Switch/prod.keys", 1);
        let scan = scan(&[root.clone()], &[], &[]).unwrap();
        assert_eq!(names(&scan, "switch"), ["Game A", "Game B", "Game C"]);
        fs::remove_dir_all(root.parent().unwrap()).ok();
    }

    #[test]
    fn wiiu_uses_folder_name_and_skips_updates() {
        let root = temp("wiiu");
        for dir in ["Mario Kart 8 (EUR)/Main Game", "Mario Kart 8 (EUR)/Update v64", "Super Mario 64 DS [X]/Super Mario 64 DS [X]"] {
            put(&root, &format!("ROMS/WiiU/{dir}/code/game.rpx"), 1);
            put(&root, &format!("ROMS/WiiU/{dir}/content/0010/rom.zip"), 1);
        }
        put(&root, "Backup/mlc01/usr/title/0005000e/101c9500/code/U-King.rpx", 1);
        put(&root, "Backup/mlc01/usr/title/0005000e/101c9500/content/a.bin", 1);
        let scan = scan(&[root.clone()], &[], &[]).unwrap();
        assert_eq!(names(&scan, "wiiu"), ["Mario Kart 8", "Super Mario 64 DS"]);
        assert_eq!(scan.roms.len(), 2);
        fs::remove_dir_all(root.parent().unwrap()).ok();
    }

    /// A folder linked to a console beats the general search, and the console may be the user's.
    #[test]
    fn assigned_folders_win() {
        let root = temp("linked");
        put(&root, "n64/Game (USA).xyz", 1);
        put(&root, "n64/Other.z64", 1);
        let custom = CustomConsole { id: "mine".into(), name: "Mine".into(), exts: vec!["xyz".into(), "z64".into()], icon: None };
        let own = [ConsoleFolder { console: "mine".into(), path: root.clone() }];
        let found = scan(&[root.clone()], &own, &[custom]).unwrap();
        assert_eq!(names(&found, "mine"), ["Game", "Other"]);
        assert_eq!(found.roms.len(), 2);
        let own = [ConsoleFolder { console: "gb".into(), path: root.clone() }];
        assert_eq!(names(&scan(&[], &own, &[]).unwrap(), "n64"), ["Other"]);
        fs::remove_dir_all(root.parent().unwrap()).ok();
    }

    #[cfg(not(windows))]
    #[test]
    fn recognizes_emulators_outside_windows() {
        let args = |name: &str| emulator_kind(Path::new(name)).map(|(_, k)| k.args);
        assert!(args("/a/pcsx2-v2.0.2-linux-appimage-x64-Qt.AppImage").unwrap().starts_with("-batch"));
        assert!(args("/usr/bin/dolphin-emu").is_some() && args("/a/RetroArch").is_some());
        assert!(args("/a/aresta.AppImage").is_none() && args("/a/cemu.exe").is_none());
        assert_eq!(args("/usr/bin/dolphin").is_some(), cfg!(target_os = "macos"));
    }

    #[cfg(windows)]
    #[test]
    fn finds_emulators_and_builds_command() {
        let root = temp("emu");
        put(&root, "RetroArch/retroarch.exe", 1);
        put(&root, "RetroArch/cores/parallel_n64_libretro.dll", 1);
        put(&root, "RetroArch/info/game.z64", 1);
        put(&root, "ROMS/N64/Game (U).z64", 1);
        put(&root, "ROMS/Mega Drive/Sonic.md", 1);
        put(&root, "notes/README.md", 1);
        put(root.parent().unwrap(), "yuzu-windows-msvc/yuzu.exe", 1);
        let scan = scan(&[root.clone()], &[], &[]).unwrap();
        assert_eq!(scan.emulators.len(), 2);
        assert_eq!(names(&scan, "n64"), ["Game"], "does not enter the emulator's folder");
        assert_eq!(names(&scan, "md"), ["Sonic"], "a loose .md is just text");

        let auto = Profile::default();
        let n64 = console("n64").unwrap();
        let runner = Runner::resolve(n64.id, n64.cores, &auto, &scan.emulators).unwrap();
        let launch = scan.roms.iter().find(|r| r.console == "n64").unwrap().to_item(Some(&runner), None).launch;
        assert!(launch.target.ends_with("retroarch.exe"));
        assert!(launch.args.starts_with("-f -L \"") && launch.args.contains("parallel_n64_libretro.dll\" \""));
        assert!(launch.args.ends_with("Game (U).z64\""));
        // Without the console's core, RetroArch is no use.
        assert_eq!(Runner::resolve("snes", console("snes").unwrap().cores, &auto, &scan.emulators), None);
        assert!(Runner::resolve("switch", console("switch").unwrap().cores, &auto, &scan.emulators).unwrap().exe.ends_with("yuzu.exe"));

        let custom = Profile { emulator: Some("C:/emu/other.exe".into()), args: Some("--rom={rom}".into()) };
        assert_eq!(Runner::resolve(n64.id, n64.cores, &custom, &[]).unwrap().launch("x.z64").args, "--rom=x.z64");
        fs::remove_dir_all(root.parent().unwrap()).ok();
    }

    #[test]
    fn discs_and_extracted_games() {
        let root = temp("discs");
        for disc in 1..=3 {
            put(&root, &format!("PSX/Final Fantasy VII (USA) (Disc {disc}).cue"), 1);
            put(&root, &format!("PSX/Final Fantasy VII (USA) (Disc {disc}).bin"), 1);
            put(&root, &format!("PSX/Other/Other (Disc {disc}).chd"), 1);
        }
        fs::write(root.join("PSX").join("Other").join("Other.m3u"), "Other (Disc 1).chd\nOther (Disc 2).chd\r\nOther (Disc 3).chd").unwrap();
        put(&root, "PSP/Game X/EBOOT.PBP", 1);
        put(&root, "PS3/Game Y [BLUS1]/PS3_GAME/USRDIR/EBOOT.BIN", 1);
        put(&root, "Xbox 360/Game Z/default.xex", 1);
        put(&root, "Xbox 360/Game Z/extra.xex", 1);
        put(&root, "Xbox 360/Game W.iso", 1);
        put(&root, if cfg!(windows) { "xemu/xemu.exe" } else { "xemu/xemu" }, 1);
        let found = scan(&[root.clone()], &[], &[]).unwrap();
        assert_eq!(names(&found, "ps1"), ["Final Fantasy VII", "Other"]);
        assert_eq!(names(&found, "psp"), ["Game X"]);
        assert_eq!(names(&found, "ps3"), ["Game Y"]);
        assert_eq!(names(&found, "xbox360"), ["Game W", "Game Z"]);
        assert!(Runner::resolve("xbox", &[], &Profile::default(), &found.emulators).unwrap().args.contains("-dvd_path"));
        fs::remove_dir_all(root.parent().unwrap()).ok();
    }

    #[test]
    fn missing_folder_is_an_error() {
        assert!(scan(&[PathBuf::from("/does/not/exist")], &[], &[]).is_err());
    }
}
