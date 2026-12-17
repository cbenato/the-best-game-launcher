//! Live TV: the person's lists, their guide and the player. Passwords and list addresses live in
//! the system's vault; the database only has what came from the lists and the person's choices.

use crate::player::{Buffer, Player, Track};
use crate::{paths, secret, set_secret};
use clauncher_core::iptv::store::{ChannelView, IptvDb, Show, Source};
use clauncher_core::iptv::xmltv::{self, Program};
use clauncher_core::iptv::{self, assign_keys, m3u, mask, xtream};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, State};

/// A list is refreshed again when it is older than this.
const STALE: i64 = 20 * 3600;
/// Guide kept: a few hours back, for what is on now, and a week ahead.
const GUIDE_BACK: i64 = 6 * 3600;
const GUIDE_AHEAD: i64 = 7 * 24 * 3600;

pub struct Tv {
    db: Mutex<Result<IptvDb, String>>,
    refreshing: Mutex<HashSet<i64>>,
    pub player: Player,
}

impl Tv {
    pub fn open(app: &AppHandle) -> Self {
        let db = paths::data(app).and_then(|dir| IptvDb::open(&dir.join("tv.db")));
        Self { db: Mutex::new(db), refreshing: Mutex::default(), player: Player::default() }
    }

    fn with<T>(&self, f: impl FnOnce(&mut IptvDb) -> Result<T, String>) -> Result<T, String> {
        let mut db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        f(db.as_mut().map_err(|e| e.clone())?)
    }
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// What the person typed for a list. Kept whole in the vault.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Login {
    /// M3U list address or file.
    pub url: String,
    pub server: String,
    pub user: String,
    pub pass: String,
    /// Extra XMLTV guide; empty uses the one from the list or the provider.
    pub guide: String,
}

fn vault_name(id: i64) -> String {
    format!("iptv-{id}")
}

fn login(id: i64) -> Result<Login, String> {
    let text = secret(&vault_name(id)).ok_or("The list's data is missing from the system's vault. Edit the list and type it again")?;
    serde_json::from_str(&text).map_err(|_| "The list's data in the system's vault is damaged. Edit the list and type it again".into())
}

#[derive(Deserialize)]
pub struct SourceForm {
    id: Option<i64>,
    name: String,
    kind: String,
    connections: u32,
    #[serde(flatten)]
    login: Login,
}

/// The form to edit a list: everything except the password.
#[derive(Serialize)]
pub struct SourceEdit {
    name: String,
    kind: String,
    connections: u32,
    url: String,
    server: String,
    user: String,
    guide: String,
    has_password: bool,
}

#[tauri::command(async)]
pub fn tv_sources(tv: State<Tv>) -> Result<Vec<Source>, String> {
    tv.with(|db| db.sources())
}

#[tauri::command(async)]
pub fn tv_get_source(tv: State<Tv>, id: i64) -> Result<SourceEdit, String> {
    let source = tv.with(|db| db.source(id))?;
    let login = login(id).unwrap_or_default();
    Ok(SourceEdit {
        name: source.name,
        kind: source.kind,
        connections: source.connections,
        url: login.url,
        server: login.server,
        user: login.user,
        guide: login.guide,
        has_password: !login.pass.is_empty(),
    })
}

/// Reads server, user and password from the message the provider sent.
#[tauri::command]
pub fn tv_read_message(text: String) -> Option<xtream::Account> {
    xtream::from_message(&text)
}

/// Adds or changes a list. Returns its id; the channels arrive with `tv_refresh`.
#[tauri::command(async)]
pub fn tv_save_source(tv: State<Tv>, form: SourceForm) -> Result<i64, String> {
    let mut login = form.login;
    login.url = login.url.trim().to_string();
    login.guide = login.guide.trim().to_string();
    let name = form.name.trim();
    if name.is_empty() {
        return Err("Give the list a name".into());
    }
    match form.kind.as_str() {
        "m3u" if login.url.is_empty() => return Err("Type the list's address or choose its file".into()),
        "m3u" => {
            (login.server, login.user, login.pass) = Default::default();
        }
        "xtream" => {
            let account = xtream::Account::new(&login.server, &login.user, &login.pass);
            if login.server.trim().is_empty() || account.user.is_empty() {
                return Err("Type the server, the user and the password".into());
            }
            // Editing without typing the password again keeps the old one.
            if account.pass.is_empty() {
                let old = form.id.and_then(login_or_none).map(|l| l.pass).unwrap_or_default();
                if old.is_empty() {
                    return Err("Type the server, the user and the password".into());
                }
                login.pass = old;
            } else {
                login.pass = account.pass;
            }
            (login.server, login.user, login.url) = (account.server, account.user, String::new());
        }
        _ => return Err("Unknown kind of list".into()),
    }
    let id = match form.id {
        Some(id) => {
            tv.with(|db| {
                db.rename_source(id, name)?;
                db.set_connections(id, form.connections)
            })?;
            id
        }
        None => tv.with(|db| {
            let id = db.add_source(name, &form.kind)?;
            db.set_connections(id, form.connections)?;
            Ok(id)
        })?,
    };
    let saved = serde_json::to_string(&login).map_err(|e| e.to_string())?;
    if let Err(e) = set_secret(&vault_name(id), &saved) {
        // Without the vault, the list cannot be used: it is not left half made.
        if form.id.is_none() {
            tv.with(|db| db.remove_source(id)).ok();
        }
        return Err(e);
    }
    Ok(id)
}

fn login_or_none(id: i64) -> Option<Login> {
    login(id).ok()
}

#[tauri::command(async)]
pub fn tv_remove_source(app: AppHandle, tv: State<Tv>, id: i64) -> Result<(), String> {
    tv.player.close(&app);
    tv.with(|db| db.remove_source(id))?;
    set_secret(&vault_name(id), "")
}

#[derive(Clone, Serialize)]
struct Progress {
    source: i64,
    /// `channels`, `guide` or `done`.
    step: &'static str,
}

/// Refreshes the lists: all, one, or only those older than a day.
#[tauri::command(async)]
pub fn tv_refresh(app: AppHandle, tv: State<Tv>, id: Option<i64>, stale: bool) -> Result<Vec<Source>, String> {
    let sources = tv.with(|db| db.sources())?;
    let at = now();
    for source in sources.iter().filter(|s| id.is_none_or(|id| s.id == id) && (!stale || s.refreshed.is_none_or(|r| at - r > STALE))) {
        // A list already being refreshed (by another screen or the daily refresh) is not fetched twice.
        if !tv.refreshing.lock().unwrap_or_else(|e| e.into_inner()).insert(source.id) {
            continue;
        }
        let result = refresh(&app, &tv, source);
        tv.refreshing.lock().unwrap_or_else(|e| e.into_inner()).remove(&source.id);
        if let Err(e) = &result {
            crate::log::write(&app, &format!("TV: {} failed: {}", source.name, mask(e)));
        }
        tv.with(|db| db.set_refreshed(source.id, now(), result.as_ref().err().map(String::as_str), None, None))?;
        app.emit("tv-progress", Progress { source: source.id, step: "done" }).ok();
    }
    tv.with(|db| db.sources())
}

fn refresh(app: &AppHandle, tv: &Tv, source: &Source) -> Result<(), String> {
    let login = login(source.id)?;
    let agent = iptv::agent();
    app.emit("tv-progress", Progress { source: source.id, step: "channels" }).ok();
    let mut guides: Vec<String> = Vec::new();
    if !login.guide.is_empty() {
        guides.push(login.guide.clone());
    }
    let mut channels = if source.kind == "xtream" {
        let account = xtream::Account { server: login.server.clone(), user: login.user.clone(), pass: login.pass.clone() };
        let info = xtream::parse_info(&xtream::fetch(&agent, &account, None)?)?;
        if !info.active {
            return Err("The provider says the account is not active".into());
        }
        tv.with(|db| db.set_refreshed(source.id, now(), None, Some(info.connections), info.expires))?;
        let categories = xtream::fetch(&agent, &account, Some("get_live_categories")).unwrap_or_default();
        let streams = xtream::fetch(&agent, &account, Some("get_live_streams"))?;
        if guides.is_empty() {
            guides.push(account.guide_url());
        }
        xtream::parse_streams(&streams, &categories)?
    } else {
        let text = iptv::read_text(&agent, &login.url)?;
        if !text.trim_start_matches('\u{feff}').trim_start().to_uppercase().starts_with("#EXTM3U") && !text.contains("#EXTINF") {
            return Err("The address did not return an M3U list".into());
        }
        let list = m3u::parse(&text);
        if guides.is_empty() {
            guides = list.guides;
        }
        list.channels
    };
    if channels.is_empty() {
        return Err("The list has no live channels".into());
    }
    assign_keys(source.id, &mut channels);
    tv.with(|db| db.replace_channels(source.id, &channels))?;
    app.emit("tv-progress", Progress { source: source.id, step: "guide" }).ok();
    if guides.is_empty() {
        return Ok(());
    }
    // Read outside the database lock: the screen keeps working while a large guide downloads.
    let wanted = tv.with(|db| db.guide_ids(source.id))?;
    let at = now();
    let mut programs: Vec<Program> = Vec::new();
    let mut failures = Vec::new();
    for url in &guides {
        let read = iptv::open(&agent, url).and_then(xmltv::open).and_then(|r| xmltv::read(r, &wanted, at - GUIDE_BACK, at + GUIDE_AHEAD, |p| programs.push(p)));
        if let Err(e) = read {
            failures.push(e);
        }
    }
    if failures.len() == guides.len() {
        return Err(format!("Guide: {}", failures.join("; ")));
    }
    tv.with(|db| {
        db.replace_programs(source.id, |write| {
            for p in programs {
                write(p)?;
            }
            Ok(())
        })
    })?;
    Ok(())
}

#[derive(Serialize)]
pub struct Channels {
    channels: Vec<ChannelView>,
    /// Now and next, by channel key.
    now: HashMap<String, Vec<Show>>,
    history: Vec<String>,
    /// The same channels, with when each was last watched.
    watched: Vec<(String, i64)>,
}

#[tauri::command(async)]
pub fn tv_channels(tv: State<Tv>) -> Result<Channels, String> {
    tv.with(|db| {
        let watched = db.watched_at()?;
        Ok(Channels { channels: db.channels()?, now: db.now_next(now())?, history: watched.iter().map(|(k, _)| k.clone()).collect(), watched })
    })
}

#[tauri::command(async)]
pub fn tv_now(tv: State<Tv>) -> Result<HashMap<String, Vec<Show>>, String> {
    tv.with(|db| db.now_next(now()))
}

#[tauri::command(async)]
pub fn tv_guide(tv: State<Tv>, keys: Vec<String>, from: i64, to: i64) -> Result<HashMap<String, Vec<Show>>, String> {
    if keys.is_empty() {
        return Ok(HashMap::new());
    }
    tv.with(|db| db.guide(&keys, from, to))
}

#[tauri::command(async)]
pub fn tv_search(tv: State<Tv>, words: String) -> Result<Vec<(String, Show)>, String> {
    tv.with(|db| db.search(&words, now()))
}

#[tauri::command(async)]
pub fn tv_set_favorite(tv: State<Tv>, key: String, on: bool) -> Result<(), String> {
    tv.with(|db| db.set_favorite(&key, on))
}

#[tauri::command(async)]
pub fn tv_set_hidden(tv: State<Tv>, key: String, on: bool) -> Result<(), String> {
    tv.with(|db| db.set_hidden(&key, on))
}

#[tauri::command(async)]
pub fn tv_set_number(tv: State<Tv>, key: String, number: Option<u32>) -> Result<(), String> {
    tv.with(|db| db.set_number(&key, number))
}

#[tauri::command(async)]
pub fn tv_set_guide_id(tv: State<Tv>, key: String, id: String) -> Result<(), String> {
    tv.with(|db| db.set_guide_id(&key, &id))
}

#[tauri::command(async)]
pub fn tv_guide_channels(tv: State<Tv>, source: i64) -> Result<Vec<String>, String> {
    tv.with(|db| db.guide_channels(source))
}

#[tauri::command(async)]
pub fn tv_set_group_hidden(tv: State<Tv>, source: i64, group: String, hidden: bool) -> Result<(), String> {
    tv.with(|db| db.set_group_hidden(source, &group, hidden))
}

/// Plays the channel. `format` is how Xtream channels are asked for: `ts` starts faster.
#[tauri::command(async)]
pub fn tv_play(app: AppHandle, tv: State<Tv>, key: String, buffer: Buffer, format: String, volume: u32) -> Result<(), String> {
    let stream = tv.with(|db| db.stream(&key))?;
    let url = match stream.url.strip_prefix("xtream:") {
        Some(id) => {
            let l = login(stream.source)?;
            let format = if format == "m3u8" { "m3u8" } else { "ts" };
            xtream::Account { server: l.server, user: l.user, pass: l.pass }.live_url(id, format)
        }
        None => stream.url.clone(),
    };
    tv.player.play(&app, &key, &url, stream.user_agent.as_deref(), stream.referrer.as_deref(), buffer, volume)?;
    tv.with(|db| db.watched(&key, now()))
}

#[tauri::command(async)]
pub fn tv_stop(tv: State<Tv>) -> Result<(), String> {
    tv.player.stop()
}

#[tauri::command(async)]
pub fn tv_close(app: AppHandle, tv: State<Tv>) {
    tv.player.close(&app);
}

/// Where the video goes, in physical pixels.
#[tauri::command(async)]
pub fn tv_place(app: AppHandle, tv: State<Tv>, x: i32, y: i32, width: i32, height: i32, visible: bool) -> Result<(), String> {
    tv.player.place(&app, x, y, width, height, visible)
}

#[tauri::command(async)]
pub fn tv_set(tv: State<Tv>, name: String, value: String) -> Result<(), String> {
    tv.player.set(&name, &value)
}

#[tauri::command(async)]
pub fn tv_tracks(tv: State<Tv>) -> Result<Vec<Track>, String> {
    tv.player.tracks()
}

#[tauri::command(async)]
pub fn tv_info(tv: State<Tv>) -> Result<Vec<(String, String)>, String> {
    tv.player.info()
}
