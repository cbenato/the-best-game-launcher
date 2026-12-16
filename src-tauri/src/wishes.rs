//! Wishlist. Only queries the Steam store, with each game's number.

use crate::{details, open, play, steam_root, system, UserData};
use clauncher_core::wish::{self, Found, News, Wish};
use clauncher_core::Launch;
use std::path::PathBuf;
use std::time::Duration;
use tauri::{AppHandle, State};

const MAX_AGE: i64 = 20 * 60 * 60;
/// The store limits how many lookups it accepts in a few minutes.
const BATCH: usize = 60;
const PAUSE: Duration = Duration::from_millis(400);

#[derive(serde::Serialize)]
pub struct WishView {
    #[serde(flatten)]
    wish: Wish,
    image: Option<PathBuf>,
}

#[tauri::command(async)]
pub fn get_wishes(app: AppHandle, data: State<UserData>) -> Result<Vec<WishView>, String> {
    let images = details::cache_dir(&app, "wishes")?;
    let all = data.with(|db| db.wishes())?;
    Ok(all.into_iter().map(|w| WishView { image: wish::image(&images, w.appid), wish: w }).collect())
}

#[tauri::command(async)]
pub fn search_wishes(app: AppHandle, term: String) -> Result<Vec<Found>, String> {
    wish::search(&term, system::settings(&app).english()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn add_wish(app: AppHandle, data: State<UserData>, appid: u64) -> Result<(), String> {
    let found = wish::fetch(appid, &details::cache_dir(&app, "wishes")?, play::now(), system::settings(&app).english()).map_err(|e| e.to_string())?;
    data.with(|db| db.set_wish(&found.ok_or("The Steam store does not show this game")?))
}

#[tauri::command(async)]
pub fn remove_wish(data: State<UserData>, appid: u64) -> Result<(), String> {
    data.with(|db| db.remove_wish(appid))
}

#[tauri::command(async)]
pub fn open_wish(appid: u64) -> Result<(), String> {
    open::open(&Launch::uri(format!("https://store.steampowered.com/app/{appid}/")))
}

#[derive(serde::Serialize)]
pub struct WishNews {
    name: String,
    news: News,
    discount: u64,
}

/// Looks up again those without news for a day and returns what changed.
#[tauri::command(async)]
pub fn refresh_wishes(app: AppHandle, data: State<UserData>, force: bool) -> Result<Vec<WishNews>, String> {
    let images = details::cache_dir(&app, "wishes")?;
    let now = play::now();
    let mut all = data.with(|db| db.wishes())?;
    all.retain(|w| force || now - w.checked > MAX_AGE);
    all.sort_by_key(|w| w.checked);
    let mut news = Vec::new();
    for old in all.iter().take(BATCH) {
        // Without internet, the notice waits for next time.
        let found = wish::fetch(old.appid, &images, now, system::settings(&app).english()).map_err(|e| e.to_string())?;
        // Gone from the store: keeps what was already known.
        let new = found.map_or_else(|| Wish { checked: now, ..old.clone() }, |w| Wish { added: old.added, ..w });
        if let Some(kind) = wish::news(old, &new) {
            news.push(WishNews { name: new.name.clone(), news: kind, discount: new.discount });
        }
        data.with(|db| db.update_wish(&new))?;
        std::thread::sleep(PAUSE);
    }
    Ok(news)
}

#[derive(serde::Serialize)]
pub struct Imported {
    added: usize,
    /// Left for next time.
    left: usize,
}

/// Brings the public wishlist of the Steam accounts on this PC.
#[tauri::command(async)]
pub fn import_wishes(app: AppHandle, data: State<UserData>) -> Result<Imported, String> {
    let images = details::cache_dir(&app, "wishes")?;
    let known: Vec<u64> = data.with(|db| db.wishes())?.iter().map(|w| w.appid).collect();
    let mut wanted = wish::from_steam(&steam_root()).map_err(|e| e.to_string())?;
    if wanted.is_empty() {
        return Err("No games found. The wishlist must be public on your Steam profile".into());
    }
    wanted.retain(|id| !known.contains(id));
    let mut added = 0;
    for appid in wanted.iter().take(BATCH) {
        if let Some(w) = wish::fetch(*appid, &images, play::now(), system::settings(&app).english()).map_err(|e| e.to_string())? {
            data.with(|db| db.set_wish(&w))?;
            added += 1;
        }
        std::thread::sleep(PAUSE);
    }
    Ok(Imported { added, left: wanted.len().saturating_sub(BATCH) })
}
