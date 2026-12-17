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
    icon: Option<String>,
}

fn icons_dir(app: &AppHandle) -> Result<PathBuf, String> {
    paths::cache(app).map(|d| d.join("icons"))
}

/// A stable file name per address.
fn hash(text: &str) -> u64 {
    text.to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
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
    streaming::offers(&crate::found::packages())
        .into_iter()
        .map(|offer| {
            let icon = dir.as_deref().and_then(|dir| {
                let path = if offer.app { app_icon(dir, &offer.target) } else { Some(site_file(dir, &offer.site)).filter(|p| p.is_file()) };
                shown(&app, path?)
            });
            StreamingApp { offer, icon }
        })
        .collect()
}

/// Icon of a site, read from the site once and kept in the cache.
#[tauri::command(async)]
pub fn site_icon(app: AppHandle, site: String) -> Result<Option<String>, String> {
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
    Ok(shown(&app, path))
}

/// Opens a service's app or site. Only the addresses of the list are accepted.
#[tauri::command(async)]
pub fn open_streaming(id: String) -> Result<(), String> {
    let offer = streaming::offers(&crate::found::packages()).into_iter().find(|o| o.id == id).ok_or("This app is not on the list")?;
    open::open(&Launch::uri(offer.target))
}
