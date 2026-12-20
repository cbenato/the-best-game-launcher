//! YouTube Music inside the launcher: a hidden window with its site, where the person signs in once.
//! It lists the recent playlists of the account and plays them without covering the game.
//! The site's password and cookies stay in that window, and the site cannot call the launcher.

use crate::{home, media, overlay, paths};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const WINDOW: &str = "music";
const SITE: &str = "https://music.youtube.com/";
const SIGN_IN: &str = "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F";
const WAIT: Duration = Duration::from_secs(20);
const SILENT: &str = "YouTube Music did not answer";
/// The list is asked again after this long. Until then, the stored one appears at once.
const FRESH: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    id: String,
    title: String,
    detail: String,
    image: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Playlists {
    /// The account is connected.
    connected: bool,
    items: Vec<Playlist>,
}

/// With an account, asks for the library the way the site itself does, in order of recent activity, and then
/// for the mixes made for the person. The home page completes the list and, without an account, is all there is.
/// What proves the account to the site is read and used inside its own page, and never leaves it.
const READ: &str = r#"(() => {
  if (!location.hostname.endsWith('music.youtube.com') || !window.ytcfg) return 'loading'
  window.__recent = null
  const signed = !!ytcfg.get('LOGGED_IN')
  const collect = (pages) => {
    const found = []
    const walk = (o) => {
      if (!o || typeof o !== 'object') return
      const i = o.musicTwoRowItemRenderer
      if (i) {
        const text = (t) => (t?.runs ?? []).map((r) => r.text).join('')
        const open = i.navigationEndpoint?.browseEndpoint?.browseId ?? ''
        const play = i.thumbnailOverlay?.musicItemThumbnailOverlayRenderer?.content?.musicPlayButtonRenderer?.playNavigationEndpoint
        const id = open.startsWith('VL') ? open.slice(2) : open.startsWith('MPRE') ? play?.watchPlaylistEndpoint?.playlistId : undefined
        const images = i.thumbnailRenderer?.musicThumbnailRenderer?.thumbnail?.thumbnails ?? []
        if (id) found.push({ id, title: text(i.title), detail: text(i.subtitle), image: images.at(-1)?.url ?? '' })
      }
      Object.values(o).forEach(walk)
    }
    pages.forEach(walk)
    return found
  }
  const home = async () => {
    const html = await (await fetch('/', { credentials: 'include' })).text()
    const pages = []
    for (const [, data] of html.matchAll(/initialData\.push\(\{path: '\\\/browse'.*?data: '(.*?)'\}\)/gs)) {
      const plain = data.replace(/\\x([0-9a-f]{2})/gi, (_, h) => String.fromCharCode(parseInt(h, 16))).replace(/\\\\/g, '\\')
      pages.push(JSON.parse(plain))
    }
    return collect(pages)
  }
  const cookie = (name) => document.cookie.split('; ').find((c) => c.startsWith(name + '='))?.slice(name.length + 1)
  const browse = async (browseId) => {
    const now = Math.floor(Date.now() / 1000)
    const proof = new TextEncoder().encode([now, cookie('SAPISID') ?? cookie('__Secure-3PAPISID'), location.origin].join(' '))
    const hash = [...new Uint8Array(await crypto.subtle.digest('SHA-1', proof))].map((b) => b.toString(16).padStart(2, '0')).join('')
    const answer = await fetch('/youtubei/v1/browse?prettyPrint=false', {
      method: 'POST',
      credentials: 'include',
      headers: { 'Content-Type': 'application/json', 'X-Goog-AuthUser': String(ytcfg.get('SESSION_INDEX') ?? 0), Authorization: `SAPISIDHASH ${now}_${hash}` },
      body: JSON.stringify({ context: ytcfg.get('INNERTUBE_CONTEXT'), browseId }),
    })
    return collect([await answer.json()])
  }
  const library = signed ? ['FEmusic_library_landing', 'FEmusic_liked_playlists', 'FEmusic_mixed_for_you'].map(browse) : []
  Promise.all([...library, home()].map((p) => p.catch(() => []))).then((all) => {
    const seen = new Set()
    const items = all.flat().filter((p) => p.title && !seen.has(p.id) && seen.add(p.id)).slice(0, 12)
    window.__recent = { connected: signed, items }
  })
  return 'started'
})()"#;

/// Only one reading at a time.
static READING: Mutex<()> = Mutex::new(());

fn valid(id: &str) -> bool {
    !id.is_empty() && id.len() < 100 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn window(app: &AppHandle) -> Result<WebviewWindow, String> {
    if let Some(window) = app.get_webview_window(WINDOW) {
        return Ok(window);
    }
    // Its own folder: the browser options below differ from the launcher's, and so do the cookies.
    let dir = paths::cache(app)?.join(WINDOW);
    let url = SITE.parse().map_err(|_| "Invalid address")?;
    stay_behind(app);
    WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::External(url))
        .title("YouTube Music")
        .inner_size(1100.0, 800.0)
        .center()
        .visible(false)
        .focused(false)
        .data_directory(dir)
        // A playlist starts without a click on the page, which is hidden.
        .additional_browser_args("--autoplay-policy=no-user-gesture-required --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection")
        .build()
        .map_err(|e| format!("Could not open YouTube Music: {e}"))
}

/// Even hidden, the site takes the keyboard and the controller when it loads a page.
/// While that can happen, gives them back to the window that had them: the overlay or the game.
fn stay_behind(app: &AppHandle) {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    const LOADING: Duration = Duration::from_secs(15);
    // SAFETY: the function takes nothing.
    let front = || unsafe { GetForegroundWindow() } as isize;
    let mut last = front();
    let app = app.clone();
    std::thread::spawn(move || {
        let start = Instant::now();
        while start.elapsed() < LOADING {
            // The window may still be on its way.
            let site = app.get_webview_window(WINDOW);
            if site.as_ref().is_some_and(|w| w.is_visible().unwrap_or(false)) {
                return;
            }
            let site = site.and_then(|w| w.hwnd().ok()).map_or(0, |h| h.0 as isize);
            match front() {
                0 => {}
                now if now == site => home::to_front(last as _),
                now => last = now,
            }
            std::thread::sleep(Duration::from_millis(30));
        }
    });
}

fn ask(window: &WebviewWindow, script: &str) -> Result<Value, String> {
    let (send, receive) = mpsc::channel();
    window.eval_with_callback(script, move |json| drop(send.send(json))).map_err(|e| e.to_string())?;
    let json = receive.recv_timeout(Duration::from_secs(5)).map_err(|_| SILENT)?;
    Ok(serde_json::from_str(&json).unwrap_or(Value::Null))
}

fn stored(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(paths::cache(app)?.join("music.json"))
}

fn read(app: &AppHandle) -> Result<Playlists, String> {
    let window = window(app)?;
    let start = Instant::now();
    let pause = || std::thread::sleep(Duration::from_millis(250));
    while ask(&window, READ).ok().as_ref().and_then(Value::as_str) != Some("started") {
        if start.elapsed() > WAIT {
            return Err(SILENT.into());
        }
        pause();
    }
    while start.elapsed() < WAIT {
        let found = ask(&window, "window.__recent")?;
        if !found.is_null() {
            let mut found: Playlists = serde_json::from_value(found).map_err(|_| SILENT)?;
            found.items.retain(|p| valid(&p.id) && (p.image.is_empty() || p.image.starts_with("https://")));
            return Ok(found);
        }
        pause();
    }
    Err(SILENT.into())
}

/// Recent playlists. Without `refresh`, only what is stored: nothing is opened for those who never connected.
#[tauri::command(async)]
pub fn music_playlists(app: AppHandle, refresh: bool) -> Result<Playlists, String> {
    let file = stored(&app)?;
    let old: Playlists = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    if !refresh {
        return Ok(old);
    }
    let age = std::fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok());
    if old.connected && age.is_some_and(|a| a < FRESH) {
        return Ok(old);
    }
    update(&app)
}

#[tauri::command(async)]
pub fn music_play(app: AppHandle, id: String) -> Result<(), String> {
    if !valid(&id) {
        return Err("Invalid address".into());
    }
    let url = format!("{SITE}watch?list={id}").parse().map_err(|_| "Invalid address")?;
    let window = window(&app)?;
    // Two songs at the same time help nobody.
    media::pause_all();
    stay_behind(&app);
    window.navigate(url).map_err(|e| e.to_string())
}

/// Whether the site has an account. `None` while it is on another page, like the sign-in one, or loading.
fn signed_in(window: &WebviewWindow) -> Option<bool> {
    const ASK: &str = "location.hostname === 'music.youtube.com' && window.ytcfg?.get ? !!ytcfg.get('LOGGED_IN') : null";
    ask(window, ASK).ok()?.as_bool()
}

/// Reads the playlists and keeps them for the next time.
fn update(app: &AppHandle) -> Result<Playlists, String> {
    let _one = READING.lock().unwrap_or_else(|e| e.into_inner());
    let found = read(app)?;
    if let Ok(json) = serde_json::to_string(&found) {
        std::fs::write(stored(app)?, json).ok();
    }
    Ok(found)
}

/// Connects the account. If the site already has one, only reads its playlists: nothing is shown.
/// Otherwise shows the sign-in page, which leaves by itself once the person is done.
#[tauri::command(async)]
pub fn music_connect(app: AppHandle) -> Result<Playlists, String> {
    let window = window(&app)?;
    let start = Instant::now();
    let signed = loop {
        match signed_in(&window) {
            Some(signed) => break signed,
            // It may be stuck on a page from an earlier try.
            None if start.elapsed() > WAIT => break false,
            None => std::thread::sleep(Duration::from_millis(250)),
        }
    };
    if signed {
        return update(&app);
    }
    let game = overlay::shown();
    overlay::hide(&app);
    window.navigate(SIGN_IN.parse().map_err(|_| "Invalid address")?).map_err(|e| e.to_string())?;
    window.show().and_then(|()| window.set_focus()).map_err(|e| e.to_string())?;
    std::thread::spawn(move || wait_for_account(&app, game));
    Ok(Playlists::default())
}

/// Follows the sign-in page until there is an account or the person closes it.
fn wait_for_account(app: &AppHandle, game: bool) {
    /// Only one at a time: connecting again shows the same window.
    static WAITING: Mutex<()> = Mutex::new(());
    let Ok(_one) = WAITING.try_lock() else { return };
    let window = || app.get_webview_window(WINDOW).filter(|w| w.is_visible().unwrap_or(false));
    while let Some(site) = window() {
        if signed_in(&site) == Some(true) {
            site.hide().ok();
            if let Err(e) = update(app) {
                crate::log::write(app, &format!("YouTube Music: {e}"));
            }
            app.emit("music", ()).ok();
            // Back to where the person was.
            if !game || !home::show_overlay(app) {
                home::hold(app, "main");
            }
            return;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Signs out: deletes what the site stored on this PC.
#[tauri::command(async)]
pub fn music_disconnect(app: AppHandle) -> Result<(), String> {
    std::fs::remove_file(stored(&app)?).ok();
    let window = window(&app)?;
    window.clear_all_browsing_data().map_err(|e| e.to_string())?;
    window.destroy().map_err(|e| e.to_string())
}

/// The overlay closed: without music playing, the site does not stay using memory.
pub fn rest(app: &AppHandle) {
    let Some(window) = app.get_webview_window(WINDOW) else { return };
    std::thread::spawn(move || {
        // A playlist chosen just now may still be loading.
        std::thread::sleep(Duration::from_secs(15));
        let _one = READING.lock().unwrap_or_else(|e| e.into_inner());
        let quiet = ask(&window, "![...document.querySelectorAll('video, audio')].some((m) => !m.paused)").is_ok_and(|v| v == true);
        if quiet && !window.is_visible().unwrap_or(true) && !overlay::shown() {
            window.destroy().ok();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_accepts_playlist_ids() {
        assert!(valid("RDCLAK5uy_lUiNcuZSEK_IyfMQTxu878zhOBVhVI4Ow") && valid("LM"));
        assert!(!valid("") && !valid("a&b=c") && !valid("../x") && !valid(&"a".repeat(200)));
    }
}
