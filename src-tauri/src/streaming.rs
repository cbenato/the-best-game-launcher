//! Streaming apps on the home screen: the services, their icons, and opening them.
//! Their video plays in their own app or site, never inside the launcher (DRM).

use crate::{open, paths};
use clauncher_core::streaming::{self, Offer};
use clauncher_core::Launch;
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

#[derive(Serialize)]
pub struct StreamingApp {
    #[serde(flatten)]
    offer: Offer,
    /// Icon already on disk. A site's icon comes later, from `site_icon`.
    #[serde(flatten)]
    icon: Option<Icon>,
    /// Wide picture for the tile, already on disk. Otherwise it comes from `site_art`.
    art: Option<String>,
}

#[derive(Serialize)]
pub struct Icon {
    icon: String,
    /// The icon's own background, to paint the tile with. Transparent icons have none.
    color: Option<String>,
}

/// Color of the icon's corner, if the icon has a solid background there.
fn background(path: &Path) -> Option<String> {
    let image = image::open(path).ok()?.to_rgba8();
    let (w, h) = image.dimensions();
    let corners = [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)].map(|(x, y)| image.get_pixel(x, y).0);
    if corners.iter().any(|p| p[3] < 250) {
        return None;
    }
    let [r, g, b] = [0, 1, 2].map(|c| corners.iter().map(|p| p[c] as u32).sum::<u32>() / 4);
    Some(format!("#{r:02x}{g:02x}{b:02x}"))
}

fn icon(app: &AppHandle, path: PathBuf) -> Option<Icon> {
    let color = background(&path);
    Some(Icon { icon: shown(app, path)?, color })
}

/// Shortcuts in the Start menu, this user's and everyone's.
fn start_menu() -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for path in entries.flatten().map(|e| e.path()) {
            if path.is_dir() && depth < 3 {
                walk(&path, depth + 1, out);
            } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    for root in ["APPDATA", "PROGRAMDATA"].iter().filter_map(|v| std::env::var_os(v)) {
        walk(&PathBuf::from(root).join(r"Microsoft\Windows\Start Menu\Programs"), 0, &mut out);
    }
    out
}

fn icons_dir(app: &AppHandle) -> Result<PathBuf, String> {
    paths::cache(app).map(|d| d.join("icons"))
}

/// A stable file name per address.
fn hash(text: &str) -> u64 {
    text.to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

fn art_file(dir: &Path, site: &str) -> PathBuf {
    dir.join(format!("art-{:016x}.jpg", hash(site)))
}

fn site_file(dir: &Path, site: &str) -> PathBuf {
    dir.join(format!("site-{:016x}.png", hash(site)))
}

/// A site's icon, if it was already read. Does not go to the internet.
pub fn cached_site_icon(dir: &Path, site: &str) -> Option<PathBuf> {
    let lower = site.to_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://")).then(|| site_file(dir, site)).filter(|p| p.is_file())
}

/// Lets the window show one file of the cache.
fn shown(app: &AppHandle, path: PathBuf) -> Option<String> {
    app.asset_protocol_scope().allow_file(&path).ok()?;
    Some(path.to_string_lossy().into_owned())
}

#[cfg(windows)]
fn app_icon(dir: &Path, target: &str) -> Option<PathBuf> {
    crate::icon::cached(dir, target)
}

#[cfg(not(windows))]
fn app_icon(_dir: &Path, _target: &str) -> Option<PathBuf> {
    None
}

#[tauri::command(async)]
pub fn streaming_apps(app: AppHandle) -> Vec<StreamingApp> {
    let dir = icons_dir(&app).ok();
    streaming::offers(&crate::found::packages(), &start_menu())
        .into_iter()
        .map(|offer| {
            let icon = dir.as_deref().and_then(|dir| {
                let path = if offer.app { app_icon(dir, &offer.target) } else { Some(site_file(dir, &offer.site)).filter(|p| p.is_file()) };
                icon(&app, path?)
            });
            let art = dir.as_deref().map(|dir| art_file(dir, &offer.site)).filter(|p| p.is_file()).and_then(|p| shown(&app, p));
            StreamingApp { offer, icon, art }
        })
        .collect()
}

/// Icon of a site, read from the site once and kept in the cache.
#[tauri::command(async)]
pub fn site_icon(app: AppHandle, site: String) -> Result<Option<Icon>, String> {
    if !site.starts_with("https://") && !site.starts_with("http://") {
        return Ok(None);
    }
    let dir = icons_dir(&app)?;
    let path = site_file(&dir, &site);
    if !path.is_file() {
        let Some(bytes) = streaming::site_icon(&site) else { return Ok(None) };
        let Ok(image) = image::load_from_memory(&bytes) else { return Ok(None) };
        // Larger icons are reduced; small ones stay as they are and the screen scales them.
        let image = if image.width() > 256 || image.height() > 256 { image.resize(256, 256, image::imageops::FilterType::Lanczos3) } else { image };
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        image.save_with_format(&path, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    }
    Ok(icon(&app, path))
}

/// A service's wide picture (the one its site shows when shared), read once and kept in the cache.
#[tauri::command(async)]
pub fn site_art(app: AppHandle, id: String) -> Result<Option<String>, String> {
    let offer = streaming::offers(&[], &[]).into_iter().find(|o| o.id == id).ok_or("This app is not on the list")?;
    let dir = icons_dir(&app)?;
    let path = art_file(&dir, &offer.site);
    if !path.is_file() {
        let Some(bytes) = streaming::site_art(&offer.site) else { return Ok(None) };
        let Ok(image) = image::load_from_memory(&bytes) else { return Ok(None) };
        let image = if image.width() > 960 { image.resize(960, 960, image::imageops::FilterType::Lanczos3) } else { image };
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        image.to_rgb8().save_with_format(&path, image::ImageFormat::Jpeg).map_err(|e| e.to_string())?;
    }
    Ok(shown(&app, path))
}

/// Opens a service's app or site. Only the addresses of the list are accepted.
#[tauri::command(async)]
pub fn open_streaming(id: String) -> Result<(), String> {
    let offer = streaming::offers(&crate::found::packages(), &start_menu()).into_iter().find(|o| o.id == id).ok_or("This app is not on the list")?;
    open::open(&Launch::uri(offer.target))
}
