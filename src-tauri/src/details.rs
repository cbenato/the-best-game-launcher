//! Game page, edits, collections and appearance.

use crate::{cover_cache_dir, emulation, find_item, import_cover, open, play, remove_cover, sgdb_key, steam_root, UserData};
use clauncher_core::db::Session;
use clauncher_core::info::{self, GameInfo, Query};
use clauncher_core::sgdb::{Client, CoverOption};
use clauncher_core::shortcut::Shortcut;
use clauncher_core::{trailer, Item, Launch};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, State};

const INFO_MAX_AGE: i64 = 30 * 24 * 60 * 60;
/// An unknown game may show up in the store later.
const EMPTY_MAX_AGE: i64 = 7 * 24 * 60 * 60;
const BACKDROP_WIDTH: u32 = 640;

#[derive(serde::Serialize)]
pub struct Details {
    description: String,
    genres: Vec<String>,
    developers: Vec<String>,
    publishers: Vec<String>,
    release: String,
    score: Option<u64>,
    hero: Option<PathBuf>,
    logo: Option<PathBuf>,
    shots: Vec<PathBuf>,
    /// Small, blurred version of the best art, for the background.
    backdrop: Option<PathBuf>,
    folder: Option<PathBuf>,
    size: Option<u64>,
    sessions: Vec<Session>,
    /// There is a trailer to play.
    trailer: bool,
    /// Still to be fetched, or it has been a while.
    stale: bool,
    /// There are known images not downloaded yet.
    missing_media: bool,
}

/// Folder beside the cover cache, in %LOCALAPPDATA%.
pub fn cache_dir(app: &AppHandle, name: &str) -> Result<PathBuf, String> {
    cover_cache_dir(app).map(|d| d.with_file_name(name))
}

/// The item with the name the user sees.
pub fn named_item(data: &UserData, id: &str) -> Result<Item, String> {
    let mut item = match emulation::find_rom(data, id) {
        Some(rom) => emulation::rom_item(data, &rom),
        // An uninstalled game still has its page.
        None => find_item(data, id)
            .or_else(|| data.with(|db| db.detected()).ok()?.into_iter().map(|(i, _)| i).find(|i| i.id == id))
            .or_else(|| data.with(|db| db.owned()).ok()?.into_iter().find(|i| i.id == id))
            .ok_or("This item is no longer in the library")?,
    };
    if let Some(name) = data.with(|db| db.overrides())?.remove(id).and_then(|o| o.name) {
        item.name = name;
    }
    Ok(item)
}

fn file_hash(path: &Path) -> u64 {
    let stamp = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let key = format!("{}|{stamp:?}", path.to_string_lossy().to_lowercase());
    key.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// Blurs once and stores it: the window only stretches the finished image, without a filter on every frame.
pub fn backdrop(app: &AppHandle, source: &Path) -> Option<PathBuf> {
    let dir = cache_dir(app, "backdrops").ok()?;
    let path = dir.join(format!("{:016x}.jpg", file_hash(source)));
    if path.is_file() {
        return Some(path);
    }
    let image = image::ImageReader::open(source).ok()?.with_guessed_format().ok()?.decode().ok()?;
    let height = (image.height() * BACKDROP_WIDTH / image.width().max(1)).clamp(1, BACKDROP_WIDTH * 2);
    let small = image.thumbnail_exact(BACKDROP_WIDTH, height).to_rgb8();
    let blurred = image::imageops::fast_blur(&small, 9.0);
    std::fs::create_dir_all(&dir).ok()?;
    // Writes beside it and renames: two simultaneous requests do not leave half a file.
    let partial = dir.join(format!("{:016x}-{:?}.part", file_hash(source), std::thread::current().id()));
    blurred.save_with_format(&partial, image::ImageFormat::Jpeg).ok()?;
    std::fs::rename(&partial, &path).ok()?;
    Some(path)
}

fn cover_of(app: &AppHandle, data: &UserData, item: &Item) -> Option<PathBuf> {
    let edited = data.with(|db| db.overrides()).ok()?.remove(&item.id).and_then(|o| o.cover).map(PathBuf::from);
    edited
        .filter(|p| p.is_file())
        .or_else(|| item.cover.as_ref().map(PathBuf::from))
        .or_else(|| clauncher_core::sgdb::cached_cover(&cover_cache_dir(app).ok()?, &item.id))
}

fn details(app: &AppHandle, data: &UserData, item: &Item) -> Result<Details, String> {
    let known = data.with(|db| db.game_info(&item.id, &item.name))?;
    let max_age = match &known {
        Some((i, _)) if *i != GameInfo::default() => INFO_MAX_AGE,
        _ => EMPTY_MAX_AGE,
    };
    let stale = known.as_ref().is_none_or(|(i, at)| play::now() - at > max_age || i.trailer.is_none() || i.english != crate::system::settings(app).english());
    let info = known.map(|(i, _)| i).unwrap_or_default();
    let trailer = info.trailer.as_ref().is_some_and(|t| !t.is_empty());
    let dir = info::media_dir(&cache_dir(app, "media")?, &item.id);
    let media = info::local_media(&dir, &steam_root(), &item.id);
    let rom = emulation::find_rom(data, &item.id).map(|r| PathBuf::from(r.path));
    // Loose program: its folder. Addresses and Store apps have none.
    let program = Some(Path::new(&item.launch.target)).filter(|p| p.is_absolute() && p.is_file());
    let folder = item
        .install_dir
        .as_ref()
        .map(PathBuf::from)
        .or_else(|| rom.as_deref().or(program).and_then(Path::parent).map(PathBuf::from));
    // A Wii U .rpx is only the program: the game is the whole folder, and the size would mislead.
    let file = rom.as_ref().filter(|r| !r.extension().is_some_and(|e| e.eq_ignore_ascii_case("rpx")));
    let size = item.size_bytes.or_else(|| file?.metadata().ok().map(|m| m.len()));
    let art = media.hero.clone().or_else(|| media.shots.first().cloned()).or_else(|| cover_of(app, data, item));
    Ok(Details {
        missing_media: (media.hero.is_none() && !info.heroes.is_empty())
            || (media.logo.is_none() && !info.logos.is_empty())
            || media.shots.len() < info.shots.len(),
        description: info.description,
        genres: info.genres,
        developers: info.developers,
        publishers: info.publishers,
        release: info.release,
        score: info.score,
        backdrop: art.and_then(|p| backdrop(app, &p)),
        hero: media.hero,
        logo: media.logo,
        shots: media.shots,
        folder,
        size,
        sessions: data.with(|db| db.sessions(&item.id))?,
        trailer,
        stale,
    })
}

/// What is already on the PC, without using the internet.
#[tauri::command(async)]
pub fn get_details(app: AppHandle, data: State<UserData>, id: String) -> Result<Details, String> {
    details(&app, &data, &named_item(&data, &id)?)
}

/// Fetches the text and info from the internet and stores them.
#[tauri::command(async)]
pub fn fetch_details(app: AppHandle, data: State<UserData>, id: String) -> Result<Details, String> {
    let item = named_item(&data, &id)?;
    let rom = emulation::find_rom(&data, &id);
    let file = rom.as_ref().map(|r| Path::new(&r.path).file_name().unwrap_or_default().to_string_lossy().into_owned());
    let key = sgdb_key();
    let igdb = crate::igdb_keys();
    let query = Query {
        item_id: &id,
        name: &item.name,
        rom: rom.as_ref().zip(file.as_ref()).map(|(r, f)| (r.console.as_str(), f.as_str())),
        sgdb_key: key.as_deref(),
        igdb: igdb.as_ref(),
        english: crate::system::settings(&app).english(),
    };
    let info = info::fetch(&query, &cache_dir(&app, "indexes")?).map_err(|e| e.to_string())?;
    data.with(|db| db.set_game_info(&id, &item.name, &info, play::now()))?;
    details(&app, &data, &item)
}

/// Downloads the missing images.
#[tauri::command(async)]
pub fn fetch_media(app: AppHandle, data: State<UserData>, id: String) -> Result<Details, String> {
    let item = named_item(&data, &id)?;
    if let Some((info, _)) = data.with(|db| db.game_info(&id, &item.name))? {
        let dir = info::media_dir(&cache_dir(&app, "media")?, &id);
        let have = info::local_media(&dir, &steam_root(), &id);
        info::download_media(&info, &dir, &have);
    }
    let mut found = details(&app, &data, &item)?;
    // Already tried: what did not come does not exist, and insisting on every visit would only waste internet.
    found.missing_media = false;
    Ok(found)
}

/// Stored trailers; the oldest ones leave.
const TRAILERS: usize = 60;
/// One at a time: passing over several games does not start several downloads.
static TRAILER: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Trailer file, downloaded the first time. `None` if the game has none.
#[tauri::command(async)]
pub fn get_trailer(app: AppHandle, data: State<UserData>, id: String) -> Result<Option<PathBuf>, String> {
    let root = cache_dir(&app, "media")?;
    let dir = info::media_dir(&root, &id);
    if let Some(path) = trailer::cached(&dir) {
        return Ok(Some(path));
    }
    let item = named_item(&data, &id)?;
    let Some((info, _)) = data.with(|db| db.game_info(&id, &item.name))? else { return Ok(None) };
    let Ok(_one) = TRAILER.try_lock() else { return Ok(None) };
    let found = trailer::download(&info.trailer.unwrap_or_default(), &dir);
    trailer::prune(&root, TRAILERS);
    Ok(found)
}

/// One screen saver frame.
#[derive(serde::Serialize)]
pub struct Slide {
    id: String,
    hero: PathBuf,
    logo: Option<PathBuf>,
    trailer: Option<PathBuf>,
}

/// Art and trailers already on the PC, without blur.
#[tauri::command(async)]
pub fn get_showcase(app: AppHandle, ids: Vec<String>) -> Result<Vec<Slide>, String> {
    let root = cache_dir(&app, "media")?;
    Ok(ids
        .into_iter()
        .filter_map(|id| {
            let dir = info::media_dir(&root, &id);
            let media = info::local_media(&dir, &steam_root(), &id);
            Some(Slide { hero: media.hero?, logo: media.logo, trailer: trailer::cached(&dir), id })
        })
        .collect())
}

#[tauri::command(async)]
pub fn set_mark(data: State<UserData>, id: String, mark: clauncher_core::db::Mark) -> Result<(), String> {
    data.with(|db| db.set_mark(&id, &mark))
}

/// SteamGridDB covers to choose from. `term` searches another name.
#[tauri::command(async)]
pub fn cover_options(data: State<UserData>, id: String, term: Option<String>) -> Result<Vec<CoverOption>, String> {
    let key = sgdb_key().ok_or("Save the SteamGridDB key in Settings > Images to choose from several covers")?;
    let item = named_item(&data, &id)?;
    let term = term.map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    Client::new(&key).cover_options(&id, &item.name, term.as_deref()).map_err(|e| e.to_string())
}

/// Uses the chosen cover in place of the current one.
#[tauri::command(async)]
pub fn choose_cover(app: AppHandle, data: State<UserData>, id: String, url: String) -> Result<(), String> {
    let key = sgdb_key().ok_or("The SteamGridDB key is missing")?;
    let temp = cache_dir(&app, "choice")?;
    let file = Client::new(&key).download_option(&url, &temp).map_err(|e| e.to_string())?;
    let saved = use_cover(app, data, id, &file);
    std::fs::remove_dir_all(temp).ok();
    saved
}

/// Opens the game folder in Explorer.
#[tauri::command(async)]
pub fn open_folder(app: AppHandle, data: State<UserData>, id: String) -> Result<(), String> {
    let folder = details(&app, &data, &named_item(&data, &id)?)?.folder.filter(|f| f.is_dir());
    let target = folder.ok_or("This item has no folder")?.to_string_lossy().into_owned();
    open::open(&Launch { target, ..Launch::default() })
}

/// The game's store page, inside Steam.
#[tauri::command(async)]
pub fn open_store(id: String) -> Result<(), String> {
    let appid = id.strip_prefix("steam:").filter(|a| !a.is_empty() && a.bytes().all(|b| b.is_ascii_digit()));
    let target = format!("steam://store/{}", appid.ok_or("This item has no store page")?);
    open::open(&Launch { target, ..Launch::default() })
}

#[tauri::command(async)]
pub fn set_favorite(data: State<UserData>, id: String, favorite: bool) -> Result<(), String> {
    data.with(|db| db.set_favorite(&id, favorite))
}

/// Current edit of a detected item, for the form.
#[derive(serde::Serialize)]
pub struct Edit {
    name: Option<String>,
    cover: Option<String>,
}

#[tauri::command(async)]
pub fn get_edit(data: State<UserData>, id: String) -> Result<Edit, String> {
    let o = data.with(|db| db.overrides())?.remove(&id).unwrap_or_default();
    Ok(Edit { name: o.name, cover: o.cover })
}

/// Custom name and cover. Empty restores what the store reports.
#[tauri::command(async)]
pub fn edit_item(
    app: AppHandle,
    data: State<UserData>,
    id: String,
    name: Option<String>,
    cover: Option<String>,
) -> Result<(), String> {
    let old = data.with(|db| db.overrides())?.remove(&id).and_then(|o| o.cover);
    let name = name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
    let changed = cover != old;
    let cover = if changed { cover.map(|c| import_cover(&app, Path::new(&c))).transpose()? } else { cover };
    data.with(|db| db.set_edit(&id, name.as_deref(), cover.as_deref()))?;
    if changed {
        remove_cover(&app, old.as_deref());
    }
    Ok(())
}

#[tauri::command(async)]
pub fn create_collection(data: State<UserData>, name: String) -> Result<i64, String> {
    data.with(|db| db.create_collection(&name))
}

#[tauri::command(async)]
pub fn delete_collection(data: State<UserData>, id: i64) -> Result<(), String> {
    data.with(|db| db.delete_collection(id))
}

#[tauri::command(async)]
pub fn set_in_collection(data: State<UserData>, collection: i64, id: String, on: bool) -> Result<(), String> {
    data.with(|db| db.set_in_collection(collection, &id, on))
}

/// Screen preferences, in a JSON only the interface interprets.
#[tauri::command(async)]
pub fn get_prefs(data: State<UserData>) -> Result<Option<String>, String> {
    data.with(|db| db.setting("ui"))
}

#[tauri::command(async)]
pub fn set_prefs(data: State<UserData>, prefs: String) -> Result<(), String> {
    if prefs.len() > 100_000 {
        return Err("The preferences are too large".into());
    }
    data.with(|db| db.set_setting("ui", &prefs))
}

/// Copies the chosen background image and returns the blurred version.
#[tauri::command(async)]
pub fn import_background(app: AppHandle, path: String) -> Result<PathBuf, String> {
    let copy = import_cover(&app, Path::new(&path))?;
    let ready = backdrop(&app, Path::new(&copy));
    remove_cover(&app, Some(&copy));
    let ready = ready.ok_or("Could not read the image")?;
    // Lives with the user's data: the cache can be cleared without losing the choice.
    let target = crate::user_cover_dir(&app)?.join(format!("background-{}", ready.file_name().unwrap_or_default().to_string_lossy()));
    std::fs::copy(&ready, &target).map_err(|e| format!("Could not save the background: {e}"))?;
    Ok(target)
}

/// Background art of games already on the PC, blurred, for automatic rotation.
#[tauri::command(async)]
pub fn get_backdrops(app: AppHandle, data: State<UserData>, ids: Vec<String>) -> Result<Vec<PathBuf>, String> {
    let root = cache_dir(&app, "media")?;
    let hidden: HashSet<String> =
        data.with(|db| db.overrides())?.into_iter().filter(|(_, o)| o.hidden).map(|(id, _)| id).collect();
    Ok(ids
        .iter()
        .filter(|id| !hidden.contains(*id))
        .filter_map(|id| info::local_media(&info::media_dir(&root, id), &steam_root(), id).hero)
        .take(12)
        .filter_map(|p| backdrop(&app, &p))
        .collect())
}

/// Saves an image as the cover of the item, shortcut or not.
fn use_cover(app: AppHandle, data: State<UserData>, id: String, file: &Path) -> Result<(), String> {
    let cover = file.to_string_lossy().into_owned();
    if clauncher_core::shortcut::shortcut_id(&id).is_some() {
        crate::find_shortcut(&data, &id).and_then(|s| crate::save_shortcut(app, data, Shortcut { cover: Some(cover), ..s }))
    } else {
        let name = data.with(|db| db.overrides())?.remove(&id).and_then(|o| o.name);
        edit_item(app, data, id, name, Some(cover))
    }
}

/// Builds a cover from the art and logo already on this PC, for games without their own cover.
#[tauri::command(async)]
pub fn compose_cover(app: AppHandle, data: State<UserData>, id: String) -> Result<(), String> {
    let dir = info::media_dir(&cache_dir(&app, "media")?, &id);
    let media = info::local_media(&dir, &steam_root(), &id);
    let art = media.hero.or_else(|| media.shots.first().cloned()).ok_or("This game has no art yet. Open its page first to fetch it")?;
    let logo = media.logo.and_then(|p| read_image(&p));
    let cover = compose(read_image(&art).ok_or("Could not read the art")?, logo);
    let temp = cache_dir(&app, "choice")?;
    std::fs::create_dir_all(&temp).map_err(|e| e.to_string())?;
    let file = temp.join("built.jpg");
    cover.save(&file).map_err(|e| format!("Could not build the cover: {e}"))?;
    let saved = use_cover(app, data, id, &file);
    std::fs::remove_dir_all(temp).ok();
    saved
}

fn read_image(path: &Path) -> Option<image::DynamicImage> {
    image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()
}

/// 600 x 900: the art fills everything, darkens at the bottom, and the logo sits on that part.
fn compose(art: image::DynamicImage, logo: Option<image::DynamicImage>) -> image::RgbImage {
    use image::imageops::FilterType::Lanczos3;
    let mut cover = art.resize_to_fill(600, 900, Lanczos3).to_rgba8();
    if let Some(logo) = logo {
        for (_, y, p) in cover.enumerate_pixels_mut() {
            let light = 1.0 - 0.75 * (y as f32 / 900.0 - 0.4).clamp(0.0, 0.4) / 0.4;
            p.0[..3].iter_mut().for_each(|c| *c = (f32::from(*c) * light) as u8);
        }
        let logo = logo.resize(500, 260, Lanczos3).to_rgba8();
        let (x, y) = ((600 - logo.width()) / 2, 730 - logo.height() / 2);
        image::imageops::overlay(&mut cover, &logo, i64::from(x), i64::from(y));
    }
    image::DynamicImage::ImageRgba8(cover).to_rgb8()
}

/// Game manual: the one the person chose or a PDF that came with the game.
fn manual(data: &UserData, id: &str) -> Result<Option<PathBuf>, String> {
    let chosen = data.with(|db| db.manual(id))?.map(PathBuf::from).filter(|p| p.is_file());
    if chosen.is_some() {
        return Ok(chosen);
    }
    if let Some(rom) = emulation::find_rom(data, id) {
        return Ok(Some(Path::new(&rom.path).with_extension("pdf")).filter(|p| p.is_file()));
    }
    let item = named_item(data, id)?;
    Ok(item.install_dir.and_then(|d| find_manual(Path::new(&d), 2)))
}

/// A PDF with "manual" in its name, without going deep into the game folder.
fn find_manual(dir: &Path, depth: u8) -> Option<PathBuf> {
    const MAX: usize = 2000;
    let entries: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().take(MAX).map(|e| e.path()).collect();
    let is_manual = |p: &&PathBuf| {
        p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
            && p.file_stem().is_some_and(|s| s.to_string_lossy().to_lowercase().contains("manual"))
    };
    let found = entries.iter().find(is_manual).cloned();
    found.or_else(|| entries.iter().filter(|p| depth > 0 && p.is_dir()).find_map(|p| find_manual(p, depth - 1)))
}

#[tauri::command(async)]
pub fn get_manual(data: State<UserData>, id: String) -> Result<Option<PathBuf>, String> {
    manual(&data, &id)
}

#[tauri::command(async)]
pub fn set_manual(data: State<UserData>, id: String, path: Option<String>) -> Result<(), String> {
    if path.as_deref().map(Path::new).is_some_and(|p| !p.is_file() || !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"))) {
        return Err("Choose a PDF file".into());
    }
    data.with(|db| db.set_manual(&id, path.as_deref()))
}

#[tauri::command(async)]
pub fn open_manual(data: State<UserData>, id: String) -> Result<(), String> {
    let path = manual(&data, &id)?.ok_or("This game has no manual")?;
    open::open(&Launch { target: path.to_string_lossy().into_owned(), ..Launch::default() })
}

#[cfg(test)]
mod tests {
    #[test]
    fn backdrop_name_depends_on_the_file() {
        let a = super::file_hash(std::path::Path::new(r"C:\a.jpg"));
        assert_eq!(a, super::file_hash(std::path::Path::new(r"c:\A.jpg")));
        assert_ne!(a, super::file_hash(std::path::Path::new(r"C:\b.jpg")));
    }
}
