#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod details;
mod emulation;
mod extras;
mod found;
mod history;
#[cfg(windows)]
mod home;
mod log;
#[cfg(windows)]
mod media;
#[cfg(windows)]
mod music;
#[cfg(windows)]
mod icon;
mod open;
#[cfg(windows)]
mod overlay;
mod packs;
mod paths;
mod play;
mod player;
mod streaming;
mod system;
mod tv;
mod wishes;

#[cfg(windows)]
use clauncher_core::{epic::EpicConnector, riot::RiotConnector, xbox::XboxConnector};
use clauncher_core::shortcut::{shortcut_id, Shortcut};
use clauncher_core::steam::{library_cache_dir, SteamConnector};
use clauncher_core::db::{Collection, Db, Facts, Mark, Status, Usage};
use clauncher_core::pack::Event;
use clauncher_core::{boxart, igdb, sgdb, Connector, Item, ItemKind, Source};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

/// Steam folder: the STEAM_PATH variable, or the system's default location.
fn steam_root() -> PathBuf {
    if let Ok(p) = std::env::var("STEAM_PATH") {
        return PathBuf::from(p);
    }
    if cfg!(windows) {
        return PathBuf::from(r"C:\Program Files (x86)\Steam");
    }
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let usual: &[&str] = if cfg!(target_os = "macos") {
        &["Library/Application Support/Steam"]
    } else {
        // The package, the user's own installation, Flatpak and Snap.
        &[".steam/steam", ".local/share/Steam", ".var/app/com.valvesoftware.Steam/.local/share/Steam", "snap/steam/common/.local/share/Steam"]
    };
    let found = usual.iter().map(|p| home.join(p)).find(|p| p.join("steamapps").is_dir());
    // `~/.steam/steam` is a link, and game processes report the real folder.
    found.and_then(|p| p.canonicalize().ok()).unwrap_or_else(|| home.join(usual[0]))
}

/// The other stores have no version for the system, or keep their data in another way.
#[cfg(not(windows))]
fn connectors() -> Vec<Box<dyn Connector>> {
    vec![Box::new(SteamConnector::new(steam_root()))]
}

#[cfg(windows)]
fn connectors() -> Vec<Box<dyn Connector>> {
    let program_data = PathBuf::from(std::env::var("PROGRAMDATA").unwrap_or_else(|_| r"C:\ProgramData".into()));
    vec![
        Box::new(SteamConnector::new(steam_root())),
        Box::new(RiotConnector::new(program_data.join("Riot Games"))),
        Box::new(EpicConnector::new(program_data.join(r"Epic\EpicGamesLauncher\Data\Manifests"))),
        Box::new(XboxConnector { roots: found::xbox_roots(), packages: found::packages() }),
    ]
}

/// Looks up the item again at its source: what opens comes from the disk, not from the interface.
fn find_item(data: &UserData, id: &str) -> Option<Item> {
    if shortcut_id(id).is_some() {
        return find_shortcut(data, id).ok().map(|s| s.to_item());
    }
    connectors()
        .iter()
        .filter_map(|c| c.detect().ok())
        .flatten()
        .find(|i| i.id == id)
}

fn find_shortcut(data: &UserData, item_id: &str) -> Result<Shortcut, String> {
    let id = shortcut_id(item_id).ok_or("This item is not a shortcut")?;
    let all = data.with(|db| db.shortcuts())?;
    all.into_iter().find(|s| s.id == id).ok_or_else(|| "This shortcut no longer exists".into())
}

/// Covers chosen by the user. They live with the database, because they cannot be downloaded again.
fn user_cover_dir(app: &AppHandle) -> Result<PathBuf, String> {
    paths::data(app).map(|d| d.join("covers"))
}

/// Copies the chosen image to the app's folder and returns the new path.
fn import_cover(app: &AppHandle, source: &Path) -> Result<String, String> {
    let dir = user_cover_dir(app)?;
    let bytes = std::fs::read(source).map_err(|e| format!("Could not read the cover: {e}"))?;
    let ext = sgdb::image_extension(&bytes).ok_or("The cover must be a JPG, PNG or WebP image")?;
    // New name on every change, so the window does not show the old image from memory.
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let path = dir.join(format!("{stamp}.{ext}"));
    std::fs::create_dir_all(&dir)
        .and_then(|_| std::fs::write(&path, bytes))
        .map_err(|e| format!("Could not save the cover: {e}"))?;
    Ok(path.to_string_lossy().into_owned())
}

/// Deletes an imported cover. Never touches files outside the app's folder.
fn remove_cover(app: &AppHandle, cover: Option<&str>) {
    if let (Some(path), Ok(dir)) = (cover.map(Path::new), user_cover_dir(app)) {
        if path.parent() == Some(&dir) {
            std::fs::remove_file(path).ok();
        }
    }
}

/// Covers downloaded from SteamGridDB, in %LOCALAPPDATA%.
fn cover_cache_dir(app: &AppHandle) -> Result<PathBuf, String> {
    paths::cache(app).map(|d| d.join("covers"))
}

/// Database opened once, at startup. If it fails, the library still appears, with the notice.
struct UserData(Mutex<Result<Db, String>>);

impl UserData {
    fn open(app: &AppHandle) -> Self {
        let db = paths::data(app).and_then(|dir| {
            let db = Db::open(&dir.join("clauncher.db"))?;
            if paths::portable().is_some() {
                // The folder may have moved, or the USB drive may have a new letter.
                db.move_covers(&dir.join("covers"))?;
            }
            Ok(db)
        });
        Self(Mutex::new(db))
    }

    /// Closes the database while `swap` replaces the files, and keeps the one it opens.
    fn replace(&self, swap: impl FnOnce() -> (Result<Db, String>, Result<(), String>)) -> Result<(), String> {
        let mut db = self.0.lock().unwrap_or_else(|e| e.into_inner());
        *db = Err("Replacing the library…".into());
        let (new, result) = swap();
        *db = new;
        result
    }

    fn with<T>(&self, f: impl FnOnce(&Db) -> Result<T, String>) -> Result<T, String> {
        let db = self.0.lock().unwrap_or_else(|e| e.into_inner());
        f(db.as_ref().map_err(Clone::clone)?)
    }
}

/// Service keys live in the system's vault, never in a file.
fn vault(name: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new("CLauncher", name).map_err(|e| format!("The system's key vault is not available: {e}"))
}

fn secret(name: &str) -> Option<String> {
    vault(name).ok()?.get_password().ok()
}

/// Stores a key already checked. Empty deletes the current one.
fn set_secret(name: &str, value: &str) -> Result<(), String> {
    let entry = vault(name)?;
    if value.is_empty() {
        return match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(format!("Could not delete the key: {e}")),
        };
    }
    entry.set_password(value).map_err(|e| format!("Could not save the key: {e}"))
}

fn sgdb_key() -> Option<String> {
    secret("steamgriddb")
}

/// Twitch Client ID and Client Secret, for IGDB.
fn igdb_keys() -> Option<igdb::Keys> {
    Some(igdb::Keys { id: secret("igdb-id")?, secret: secret("igdb-secret")? })
}

#[tauri::command(async)]
fn has_igdb_keys() -> bool {
    igdb_keys().is_some()
}

/// Checks and stores the IGDB keys. Empty, deletes them.
#[tauri::command(async)]
fn set_igdb_keys(data: State<UserData>, id: String, key: String) -> Result<(), String> {
    let keys = igdb::Keys { id: id.trim().into(), secret: key.trim().into() };
    let clear = keys.id.is_empty() && keys.secret.is_empty();
    if !clear {
        let valid = |s: &str| s.len() >= 20 && s.bytes().all(|b| b.is_ascii_alphanumeric());
        if !valid(&keys.id) || !valid(&keys.secret) {
            return Err("The Client ID and Client Secret only have letters and numbers. Check that you copied both in full".into());
        }
        igdb::check(&keys).map_err(|e| e.to_string())?;
    }
    set_secret("igdb-id", &keys.id)?;
    set_secret("igdb-secret", &keys.secret)?;
    if clear { Ok(()) } else { data.with(|db| db.expire_game_info()) }
}

const STEAM_KEY: &str = "steam-web-api";
const OWNED_AT: &str = "owned_at";
const OWNED_MAX_AGE: i64 = 12 * 60 * 60;

/// Combines what the client knows and, with the key, the full list, at most twice a day.
fn refresh_owned(data: &UserData, force: bool) -> Result<(), String> {
    let root = steam_root();
    let mut items = clauncher_core::account::local(&root);
    let mut result = Ok(());
    if let Some(key) = secret(STEAM_KEY) {
        let at = data.with(|db| db.setting(OWNED_AT))?.and_then(|t| t.parse::<i64>().ok()).unwrap_or(0);
        let known = data.with(|db| db.owned())?;
        let full = if !force && play::now() - at < OWNED_MAX_AGE { Ok(known.clone()) } else { clauncher_core::account::online(&root, &key) };
        let full = match full {
            Ok(found) => {
                if force || play::now() - at >= OWNED_MAX_AGE {
                    data.with(|db| db.set_setting(OWNED_AT, &play::now().to_string()))?;
                }
                found
            }
            // Without internet, the previous list is used.
            Err(e) => {
                result = Err(e.to_string());
                known
            }
        };
        let mine: HashSet<String> = items.iter().map(|i| i.id.clone()).collect();
        items.extend(full.into_iter().filter(|i| !mine.contains(&i.id)));
    }
    data.with(|db| db.set_owned(&items))?;
    result
}

#[derive(serde::Serialize)]
struct Library {
    items: Vec<Item>,
    /// Ids the user hid.
    hidden: HashSet<String>,
    favorites: HashSet<String>,
    usage: HashMap<String, Usage>,
    collections: Vec<Collection>,
    status: HashMap<String, (Status, Option<i64>)>,
    /// Copies in other stores: copy id → main id.
    links: HashMap<String, String>,
    /// Genres and year, from what was already fetched.
    facts: HashMap<String, Facts>,
    /// Console name → icon chosen by the user.
    console_icons: HashMap<String, String>,
    /// Account games that are not on this PC.
    owned: HashSet<String>,
    /// When it joined the library, only for what arrived after the launcher.
    added: HashMap<String, i64>,
    marks: HashMap<String, Mark>,
    /// Games that left the PC.
    missing: HashSet<String>,
    /// Items open now.
    running: HashSet<String>,
    /// Errors per connector, for the interface to report without hiding the others.
    errors: Vec<String>,
}

#[tauri::command(async)]
fn get_library(app: AppHandle, data: State<UserData>, running: State<play::Running>, scan: bool) -> Library {
    let mut items = Vec::new();
    let mut errors = Vec::new();
    let disabled = disabled_sources(&data);
    let known = data.with(|db| db.detected()).unwrap_or_default();
    // The first screen comes from the database. With nothing stored, it is the first time: scan now.
    if scan || known.is_empty() {
        for c in connectors().iter().filter(|c| !disabled.contains(&c.source())) {
            match c.detect() {
                // If the database fails, its notice appears further on, and the games stay on screen.
                Ok(found) => {
                    if data.with(|db| db.save_detected(c.source(), &found)).is_err() {
                        items.extend(found);
                    }
                }
                Err(e) => {
                    log::write(&app, &e);
                    errors.push(e);
                }
            }
        }
    }
    if scan && !disabled.contains(&Source::Steam) {
        if let Err(e) = refresh_owned(&data, false) {
            log::write(&app, &e);
        }
    }
    let mut missing = HashSet::new();
    for (item, installed) in data.with(|db| db.detected()).unwrap_or_default() {
        if disabled.contains(&item.source) {
            continue;
        }
        if !installed {
            missing.insert(item.id.clone());
        }
        items.push(item);
    }
    let mut owned = HashSet::new();
    if !disabled.contains(&Source::Steam) {
        let here: HashSet<String> = items.iter().map(|i| i.id.clone()).collect();
        for item in data.with(|db| db.owned()).unwrap_or_default().into_iter().filter(|i| !here.contains(&i.id)) {
            owned.insert(item.id.clone());
            items.push(item);
        }
    }
    match emulation::items(&data) {
        Ok(mut found) => items.append(&mut found),
        Err(e) => errors.push(e),
    }
    match data.with(|db| db.shortcuts()) {
        Ok(all) => items.extend(all.iter().map(Shortcut::to_item)),
        // The same database error may have appeared already.
        Err(e) if errors.contains(&e) => {}
        Err(e) => errors.push(e),
    }
    if let Ok(dir) = cover_cache_dir(&app) {
        for item in items.iter_mut().filter(|i| i.cover.is_none()) {
            item.cover = sgdb::cached_cover(&dir, &item.id).map(|p| p.to_string_lossy().into_owned());
        }
    }
    #[cfg(windows)]
    if let Ok(dir) = cover_cache_dir(&app).map(|d| d.with_file_name("icons")) {
        for item in items.iter_mut().filter(|i| i.source == Source::Manual && i.cover.is_none()) {
            item.icon = icon::cached(&dir, &item.launch.target).map(|p| p.to_string_lossy().into_owned());
        }
    }
    if let Ok(dir) = cover_cache_dir(&app).map(|d| d.with_file_name("icons")) {
        for item in items.iter_mut().filter(|i| i.source == Source::Manual && i.cover.is_none() && i.icon.is_none()) {
            item.icon = streaming::cached_site_icon(&dir, &item.launch.target).map(|p| p.to_string_lossy().into_owned());
        }
    }
    // Icons live in the store folders: allows only the files in use.
    for icon in items.iter().filter_map(|i| i.icon.as_ref()) {
        if let Err(e) = app.asset_protocol_scope().allow_file(icon) {
            errors.push(format!("Icon not available: {e}"));
        }
    }
    let user = data.with(|db| Ok((db.overrides()?, db.usage()?, db.collections()?, db.links()?, db.facts()?)));
    let (overrides, usage, collections, links, facts) = user.unwrap_or_else(|e| {
        if !errors.contains(&e) {
            errors.push(e);
        }
        Default::default()
    });
    for item in &mut items {
        if let Some(o) = overrides.get(&item.id) {
            if let Some(name) = &o.name {
                item.name = name.clone();
            }
            if let Some(cover) = o.cover.as_ref().filter(|c| Path::new(c).is_file()) {
                item.cover = Some(cover.clone());
            }
        }
    }
    let ids = |pick: fn(&clauncher_core::db::Override) -> bool| {
        overrides.iter().filter(|(_, o)| pick(o)).map(|(id, _)| id.clone()).collect()
    };
    let here: Vec<String> = items.iter().filter(|i| !owned.contains(&i.id)).map(|i| i.id.clone()).collect();
    Library {
        items,
        hidden: ids(|o| o.hidden),
        favorites: ids(|o| o.favorite),
        status: overrides.iter().filter_map(|(id, o)| Some((id.clone(), (o.status?, o.finished)))).collect(),
        usage,
        collections,
        links,
        facts,
        console_icons: data
            .with(|db| db.custom_consoles())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|c| Some((c.name, c.icon?)))
            .collect(),
        added: data
            .with(|db| db.note_added(here.iter().map(String::as_str), play::now()))
            .unwrap_or_default(),
        marks: data.with(|db| db.marks()).unwrap_or_default(),
        owned,
        missing,
        running: running.ids(),
        errors,
    }
}

const DISABLED: &str = "disabled_sources";

/// Stores the user turned off in settings.
fn disabled_sources(data: &UserData) -> HashSet<Source> {
    let json = data.with(|db| db.setting(DISABLED)).ok().flatten().unwrap_or_default();
    serde_json::from_str(&json).unwrap_or_default()
}

#[derive(serde::Serialize)]
struct Store {
    source: Source,
    enabled: bool,
    /// Games found now, or the reason for the failure.
    games: Result<usize, String>,
}

#[tauri::command(async)]
fn get_stores(data: State<UserData>) -> Vec<Store> {
    let disabled = disabled_sources(&data);
    connectors()
        .iter()
        .map(|c| Store { source: c.source(), enabled: !disabled.contains(&c.source()), games: c.detect().map(|g| g.len()) })
        .collect()
}

#[tauri::command(async)]
fn set_store(data: State<UserData>, source: Source, enabled: bool) -> Result<(), String> {
    let mut disabled = disabled_sources(&data);
    if enabled { disabled.remove(&source) } else { disabled.insert(source) };
    let json = serde_json::to_string(&disabled).map_err(|e| e.to_string())?;
    data.with(|db| db.set_setting(DISABLED, &json))
}

/// Removes an uninstalled game from the list. Time and edits stay, in case it comes back.
#[tauri::command(async)]
fn remove_missing(data: State<UserData>, id: String) -> Result<(), String> {
    data.with(|db| db.remove_detected(&id))
}

/// Joins two copies of the same game, or separates them with an empty `main`.
#[tauri::command(async)]
fn link_items(data: State<UserData>, copy: String, main: Option<String>) -> Result<(), String> {
    data.with(|db| match &main {
        Some(main) => db.link(&copy, main),
        None => db.unlink(&copy),
    })
}

#[tauri::command(async)]
fn set_hidden(data: State<UserData>, id: String, hidden: bool) -> Result<(), String> {
    data.with(|db| db.set_hidden(&id, hidden))
}

#[tauri::command(async)]
fn get_shortcut(data: State<UserData>, id: String) -> Result<Shortcut, String> {
    find_shortcut(&data, &id)
}

#[tauri::command(async)]
fn save_shortcut(app: AppHandle, data: State<UserData>, shortcut: Shortcut) -> Result<(), String> {
    let mut shortcut = shortcut.validated()?;
    let old = match shortcut.id {
        0 => None,
        id => find_shortcut(&data, &format!("manual:{id}"))?.cover,
    };
    let changed = shortcut.cover != old;
    if changed {
        shortcut.cover = shortcut.cover.map(|c| import_cover(&app, Path::new(&c))).transpose()?;
    }
    if let Err(e) = data.with(|db| db.save_shortcut(&shortcut)) {
        if changed {
            remove_cover(&app, shortcut.cover.as_deref());
        }
        return Err(e);
    }
    if changed {
        remove_cover(&app, old.as_deref());
    }
    Ok(())
}

#[tauri::command(async)]
fn delete_shortcut(app: AppHandle, data: State<UserData>, id: String) -> Result<(), String> {
    let shortcut = find_shortcut(&data, &id)?;
    data.with(|db| db.delete_shortcut(shortcut.id))?;
    data.with(|db| db.forget(&id))?;
    remove_cover(&app, shortcut.cover.as_deref());
    Ok(())
}

/// Windows file picker. `None` if the user cancels.
#[tauri::command(async)]
fn pick_file(window: WebviewWindow, what: String) -> Result<Option<String>, String> {
    open::pick_file(&window, &what)
}

#[tauri::command(async)]
fn has_sgdb_key() -> bool {
    sgdb_key().is_some()
}

/// Checks the key on SteamGridDB before storing it. Empty deletes the current one.
#[tauri::command(async)]
fn set_sgdb_key(key: String) -> Result<(), String> {
    let key = key.trim();
    if !key.is_empty() {
        sgdb::Client::new(key).check_key().map_err(|e| e.to_string())?;
    }
    set_secret("steamgriddb", key)
}

#[tauri::command(async)]
fn has_steam_key() -> bool {
    secret(STEAM_KEY).is_some()
}

/// Checks the Web API key by fetching the game list, which is stored right away.
#[tauri::command(async)]
fn set_steam_key(data: State<UserData>, key: String) -> Result<(), String> {
    let (key, old) = (key.trim(), secret(STEAM_KEY));
    if !key.is_empty() && !(key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit())) {
        return Err("The Steam Web API key has 32 letters and numbers".into());
    }
    set_secret(STEAM_KEY, key)?;
    refresh_owned(&data, true).inspect_err(|_| {
        set_secret(STEAM_KEY, old.as_deref().unwrap_or_default()).ok();
    })
}

/// Asks the store to install. The store is what confirms and downloads.
#[tauri::command(async)]
fn install(id: String) -> Result<(), String> {
    let digits = |a: &str| !a.is_empty() && a.bytes().all(|b| b.is_ascii_digit());
    let name = |a: &str| !a.is_empty() && a.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    let target = match id.split_once(':') {
        Some(("steam", app)) if digits(app) => format!("steam://install/{app}"),
        Some(("epic", app)) if name(app) => format!("com.epicgames.launcher://apps/{app}?action=install"),
        _ => return Err("This item cannot be installed from the launcher".into()),
    };
    open::open(&clauncher_core::Launch::uri(target))
}

/// Finds an item's cover on the internet and returns the local path, or `None` if there is none.
/// With a key, tries SteamGridDB. Without it, console games use open collections,
/// and those from other stores use the Steam cover, when the same game exists there.
#[tauri::command(async)]
fn fetch_cover(app: AppHandle, data: State<UserData>, id: String) -> Result<Option<String>, String> {
    let dir = cover_cache_dir(&app)?;
    let text = |p: PathBuf| Some(p.to_string_lossy().into_owned());
    if let Some(p) = sgdb::cached_cover(&dir, &id) {
        return Ok(text(p));
    }
    let rom = emulation::find_rom(&data, &id);
    let key = sgdb_key();
    let (name, source) = match &rom {
        Some(r) => (r.name.clone(), Source::Emulator),
        None => match find_item(&data, &id) {
            Some(i) if i.kind == ItemKind::Game => (i.name, i.source),
            _ => return Ok(None),
        },
    };
    let mut error = None;
    if let Some(key) = key {
        match sgdb::Client::new(&key).download_cover(&dir, &id, &name) {
            Ok(Some(p)) => return Ok(text(p)),
            Ok(None) => {}
            Err(e) => error = Some(e.to_string()),
        }
    }
    if let Some(r) = &rom {
        let indexes = dir.with_file_name("indexes");
        let file = Path::new(&r.path).file_name().unwrap_or_default().to_string_lossy();
        if let Some(p) = boxart::download_cover(&dir, &indexes, &id, &r.console, &name, &file).map_err(|e| e.to_string())? {
            return Ok(text(p));
        }
    } else if source != Source::Steam {
        // An extra: without internet or without the game on Steam, the icon stays.
        if let Ok(Some(p)) = boxart::steam_cover(&dir, &id, &name) {
            return Ok(text(p));
        }
    }
    if let Some(keys) = igdb_keys().filter(|_| source != Source::Steam) {
        if let Ok(Some(p)) = igdb::download_cover(&keys, &dir, &id, &name, rom.as_ref().map(|r| r.console.as_str())) {
            return Ok(text(p));
        }
    }
    error.map_or(Ok(None), Err)
}

/// Opens an item by id. The interface never sends commands.
#[tauri::command(async)]
fn launch(app: AppHandle, data: State<UserData>, id: String) -> Result<(), String> {
    let item = match emulation::find_rom(&data, &id) {
        Some(rom) => emulation::ready_item(&data, &rom)?,
        None => find_item(&data, &id).ok_or("This item is no longer installed")?,
    };
    let running = app.state::<play::Running>();
    running.start(&id);
    let step = |name: &str| app.emit("launch", (&id, name)).ok();
    if let Some(before) = data.with(|db| db.extra(&id))?.before {
        step("before");
        extras::run_script(&before, || running.cancelled(&id))?;
    }
    if running.cancelled(&id) {
        return Err("Canceled".into());
    }
    step("opening");
    let watch = play::watch(&item);
    open::open(&item.launch).inspect_err(|e| log::write(&app, &format!("{}: {e}", item.name)))?;
    step(if watch.can_track() { "waiting" } else { "done" });
    packs::notify(&app, &data, Event::GameStart, Some(&item));
    play::track(&app, id.clone(), watch);
    system::after_launch(&app);
    Ok(())
}

/// Gives up opening. Only valid until the store or emulator is called.
#[tauri::command(async)]
fn cancel_launch(running: State<play::Running>, id: String) {
    running.cancel(&id);
}

#[cfg(test)]
mod tests {
    /// Writes, reads and deletes a test entry in the Windows vault.
    #[cfg(windows)]
    #[test]
    fn vault_round_trip() {
        let entry = keyring::Entry::new("CLauncher-test", "test").unwrap();
        entry.set_password("value").unwrap();
        assert_eq!(entry.get_password().unwrap(), "value");
        entry.delete_credential().unwrap();
        assert!(matches!(entry.get_password(), Err(keyring::Error::NoEntry)));
    }
}

fn main() {
    let builder = tauri::Builder::default()
        // While the window system reads the raw keyboard, Windows hides the keys from our own hook
        // whenever one of our windows is in front (see `home`).
        .device_event_filter(tauri::DeviceEventFilter::Always);
    #[cfg(not(windows))]
    let builder = builder.plugin(tauri_plugin_dialog::init());
    builder
        // Opening again brings up the existing window, even from the tray.
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            // Lets another button or program do the same as the controller's Home.
            #[cfg(windows)]
            if args.iter().any(|a| a == "--home") {
                let app = app.clone();
                std::thread::spawn(move || home::press(&app));
                return;
            }
            let _ = args;
            system::show(app)
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _, event| {
                    if event.state() == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        system::on_shortcut(app);
                    }
                })
                .build(),
        )
        .on_window_event(system::on_window_event)
        .setup(|app| {
            open::set_practice(&app.config().identifier);
            app.manage(UserData::open(app.handle()));
            app.manage(tv::Tv::open(app.handle()));
            app.manage(play::Running::default());
            app.manage(system::Opening::default());
            // The interface can only read images from the cover folders.
            let scope = app.asset_protocol_scope();
            scope.allow_directory(library_cache_dir(&steam_root()), true)?;
            for dir in [cover_cache_dir(app.handle())?, user_cover_dir(app.handle())?] {
                // Must exist beforehand: the permission applies to the folder's real path.
                std::fs::create_dir_all(&dir)?;
                scope.allow_directory(dir, false)?;
            }
            scope.allow_directory(packs::dir(app.handle(), "themes")?, true)?;
            for name in ["media", "backdrops", "wishes"] {
                let dir = details::cache_dir(app.handle(), name)?;
                std::fs::create_dir_all(&dir)?;
                scope.allow_directory(dir, true)?;
            }
            // Created here, and not through the configuration, so the portable version keeps the window's data with its own.
            let config = app.config().app.windows.first().cloned().ok_or("the window is missing from the configuration")?;
            let mut window = tauri::WebviewWindowBuilder::from_config(app.handle(), &config)?;
            if let Some(dir) = paths::portable() {
                window = window.data_directory(dir.join("window"));
            }
            window.build()?;
            system::setup(app.handle())?;
            let handle = app.handle().clone();
            std::thread::spawn(move || packs::notify(&handle, &handle.state::<UserData>(), Event::AppStart, None));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_library,
            streaming::streaming_apps,
            streaming::site_icon,
            streaming::site_art,
            streaming::open_streaming,
            set_hidden,
            get_shortcut,
            save_shortcut,
            delete_shortcut,
            pick_file,
            details::get_details,
            details::fetch_details,
            details::fetch_media,
            details::open_folder,
            details::open_store,
            details::set_favorite,
            details::get_edit,
            details::edit_item,
            details::create_collection,
            details::delete_collection,
            details::set_in_collection,
            details::get_prefs,
            details::set_prefs,
            details::import_background,
            details::get_backdrops,
            get_stores,
            cancel_launch,
            play::close_game,
            #[cfg(windows)]
            overlay::overlay_info,
            #[cfg(windows)]
            overlay::resume_game,
            #[cfg(windows)]
            overlay::overlay_launcher,
            #[cfg(windows)]
            overlay::overlay_close_game,
            #[cfg(windows)]
            overlay::overlay_screenshot,
            #[cfg(windows)]
            media::media_art,
            #[cfg(windows)]
            media::media_action,
            #[cfg(windows)]
            media::media_seek,
            #[cfg(windows)]
            media::set_volume,
            #[cfg(windows)]
            music::music_playlists,
            #[cfg(windows)]
            music::music_play,
            #[cfg(windows)]
            music::music_connect,
            #[cfg(windows)]
            music::music_disconnect,
            system::get_system,
            system::set_system,
            system::window_ready,
            system::export_backup,
            system::import_backup,
            system::get_drives,
            system::power,
            extras::get_extras,
            extras::set_extra,
            extras::add_diary,
            extras::delete_diary,
            extras::open_time_to_beat,
            extras::get_time_to_beat,
            extras::search_time_to_beat,
            extras::set_time_to_beat,
            extras::backup_saves,
            extras::restore_saves,
            set_store,
            remove_missing,
            link_items,
            log::open_log_folder,
            found::get_game_folders,
            found::set_game_folder,
            emulation::set_console_folder,
            emulation::get_storage,
            emulation::save_console,
            emulation::delete_console,
            history::set_status,
            history::get_sessions,
            history::save_session,
            history::delete_session,
            found::find_games,
            found::add_found,
            emulation::get_emulation,
            emulation::scan_emulators,
            emulation::add_emulator_folder,
            emulation::remove_emulator_folder,
            emulation::set_console,
            emulation::pick_folder,
            has_sgdb_key,
            has_steam_key,
            packs::open_pack_folder,
            packs::get_themes,
            packs::get_theme_style,
            packs::install_theme,
            packs::create_example,
            packs::get_extensions,
            packs::set_extension,
            packs::run_extension,
            packs::get_update,
            packs::pick_update_folder,
            packs::open_update_folder,
            wishes::get_wishes,
            wishes::search_wishes,
            wishes::add_wish,
            wishes::remove_wish,
            wishes::open_wish,
            wishes::refresh_wishes,
            wishes::import_wishes,
            details::get_manual,
            details::set_manual,
            details::open_manual,
            details::compose_cover,
            has_igdb_keys,
            set_igdb_keys,
            set_steam_key,
            install,
            details::get_trailer,
            details::get_showcase,
            details::set_mark,
            details::cover_options,
            details::choose_cover,
            set_sgdb_key,
            fetch_cover,
            launch,
            tv::tv_sources,
            tv::tv_get_source,
            tv::tv_read_message,
            tv::tv_save_source,
            tv::tv_remove_source,
            tv::tv_refresh,
            tv::tv_channels,
            tv::tv_now,
            tv::tv_guide,
            tv::tv_search,
            tv::tv_set_favorite,
            tv::tv_set_hidden,
            tv::tv_set_number,
            tv::tv_set_guide_id,
            tv::tv_guide_channels,
            tv::tv_set_group_hidden,
            tv::tv_play,
            tv::tv_stop,
            tv::tv_close,
            tv::tv_place,
            tv::tv_set,
            tv::tv_tracks,
            tv::tv_info
        ])
        .run(tauri::generate_context!())
        .expect("error starting the launcher");
}
