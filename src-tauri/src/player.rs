//! Video player for live TV: libmpv, loaded at run time.
//!
//! On Windows the video is drawn inside the launcher's window, in a child window placed below the
//! web view, which turns transparent while TV plays. On Linux and macOS, mpv opens its own window.
//! A single mpv instance is reused from channel to channel: loading the next address into it is
//! the fastest switch, and it keeps to one connection, which is what most IPTV accounts allow.

use serde::Serialize;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

type Handle = *mut c_void;

#[repr(C)]
struct Event {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct EndFile {
    reason: c_int,
    error: c_int,
}

const EVENT_SHUTDOWN: c_int = 1;
const EVENT_START_FILE: c_int = 6;
const EVENT_END_FILE: c_int = 7;
const EVENT_PLAYBACK_RESTART: c_int = 21;
const END_EOF: c_int = 0;
const END_ERROR: c_int = 4;

/// The library's functions. The `Library` stays loaded for as long as the functions exist.
struct Lib {
    _lib: libloading::Library,
    create: unsafe extern "C" fn() -> Handle,
    initialize: unsafe extern "C" fn(Handle) -> c_int,
    set_option_string: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int,
    set_property_string: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int,
    get_property_string: unsafe extern "C" fn(Handle, *const c_char) -> *mut c_char,
    command: unsafe extern "C" fn(Handle, *mut *const c_char) -> c_int,
    wait_event: unsafe extern "C" fn(Handle, f64) -> *mut Event,
    terminate_destroy: unsafe extern "C" fn(Handle),
    free: unsafe extern "C" fn(*mut c_void),
    error_string: unsafe extern "C" fn(c_int) -> *const c_char,
}

/// Names of the library on each system.
fn library_names() -> &'static [&'static str] {
    if cfg!(windows) {
        &["libmpv-2.dll", "mpv-2.dll", "mpv-1.dll"]
    } else if cfg!(target_os = "macos") {
        &["libmpv.2.dylib", "libmpv.dylib", "/opt/homebrew/lib/libmpv.dylib", "/usr/local/lib/libmpv.dylib"]
    } else {
        &["libmpv.so.2", "libmpv.so.1", "libmpv.so"]
    }
}

impl Lib {
    /// Looks beside the program, in the installed resources and in `src-tauri/lib` while developing; then in the system.
    fn load(app: &AppHandle) -> Result<Self, String> {
        let mut dirs: Vec<PathBuf> = Vec::new();
        if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)) {
            dirs.push(dir.join("lib"));
            dirs.push(dir);
        }
        if let Ok(dir) = app.path().resource_dir() {
            dirs.push(dir.join("lib"));
            dirs.push(dir);
        }
        // Only while developing: the released program must not carry the build machine's paths.
        #[cfg(debug_assertions)]
        dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lib"));
        let candidates = library_names()
            .iter()
            .flat_map(|name| dirs.iter().map(move |d| d.join(name)).filter(|p| p.is_file()).chain([PathBuf::from(name)]));
        for path in candidates {
            // SAFETY: libmpv runs no code of its own when loaded.
            if let Ok(lib) = unsafe { libloading::Library::new(&path) } {
                return unsafe { Self::bind(lib) }.map_err(|e| format!("The mpv library is too old: {e}"));
            }
        }
        Err(if cfg!(windows) {
            "The video player (libmpv-2.dll) is missing. Reinstall the launcher".into()
        } else {
            "The video player (libmpv) was not found. Install the mpv package from your system".into()
        })
    }

    unsafe fn bind(lib: libloading::Library) -> Result<Self, libloading::Error> {
        macro_rules! sym {
            ($name:literal) => {
                *lib.get(concat!($name, "\0").as_bytes())?
            };
        }
        Ok(Self {
            create: sym!("mpv_create"),
            initialize: sym!("mpv_initialize"),
            set_option_string: sym!("mpv_set_option_string"),
            set_property_string: sym!("mpv_set_property_string"),
            get_property_string: sym!("mpv_get_property_string"),
            command: sym!("mpv_command"),
            wait_event: sym!("mpv_wait_event"),
            terminate_destroy: sym!("mpv_terminate_destroy"),
            free: sym!("mpv_free"),
            error_string: sym!("mpv_error_string"),
            _lib: lib,
        })
    }

    fn error(&self, code: c_int) -> String {
        // SAFETY: mpv returns a static string for every code.
        unsafe { CStr::from_ptr((self.error_string)(code)) }.to_string_lossy().into_owned()
    }
}

/// mpv's handle. mpv's functions may be called from any thread, except `wait_event`,
/// which only the event thread calls.
#[derive(Clone, Copy)]
struct Ctx(Handle);
unsafe impl Send for Ctx {}
unsafe impl Sync for Ctx {}

fn cstring(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

/// How much to buffer: less starts faster, more survives an unsteady connection.
#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Buffer {
    Fast,
    Balanced,
    Stable,
}

impl Buffer {
    /// (seconds to wait after the buffer runs out, seconds to read ahead, seconds to probe the stream)
    fn values(self) -> (&'static str, &'static str, &'static str) {
        match self {
            // Without ffmpeg's `nobuffer`: it throws away what was read while probing, key frame included,
            // and the picture then waits seconds for the next one.
            Buffer::Fast => ("0.5", "3", "0.3"),
            Buffer::Balanced => ("1", "8", "0.5"),
            Buffer::Stable => ("3", "30", "1"),
        }
    }
}

/// What the event thread needs to know about the channel being played.
#[derive(Default)]
struct Now {
    key: String,
    url: String,
    /// Changes on every new channel: a retry for the old one is dropped.
    generation: u64,
    loaded: Option<Instant>,
    shown: bool,
    retries: u32,
}

#[derive(Clone, Serialize)]
pub struct PlayerEvent {
    pub key: String,
    /// `loading`, `playing`, `reconnecting`, `failed` or `ended`.
    pub state: &'static str,
    /// Time from the request to the first frame, in milliseconds.
    pub ms: Option<u64>,
    pub attempt: Option<u32>,
    pub error: Option<String>,
}

struct Instance {
    lib: Arc<Lib>,
    ctx: Ctx,
    now: Arc<Mutex<Now>>,
    /// Child window the video is drawn in (Windows), as a number.
    #[cfg_attr(not(windows), allow(dead_code))]
    window: isize,
}

impl Instance {
    fn set(&self, name: &str, value: &str) -> Result<(), String> {
        let (n, v) = (cstring(name), cstring(value));
        // SAFETY: valid handle and strings.
        let code = unsafe { (self.lib.set_property_string)(self.ctx.0, n.as_ptr(), v.as_ptr()) };
        if code < 0 { Err(format!("Player: {name}: {}", self.lib.error(code))) } else { Ok(()) }
    }

    fn get(&self, name: &str) -> Option<String> {
        let n = cstring(name);
        // SAFETY: the string returned is freed with mpv_free.
        unsafe {
            let p = (self.lib.get_property_string)(self.ctx.0, n.as_ptr());
            if p.is_null() {
                return None;
            }
            let text = CStr::from_ptr(p).to_string_lossy().into_owned();
            (self.lib.free)(p.cast());
            Some(text)
        }
    }

    fn command(&self, args: &[&str]) -> Result<(), String> {
        command(&self.lib, self.ctx, args)
    }
}

fn command(lib: &Lib, ctx: Ctx, args: &[&str]) -> Result<(), String> {
    let owned: Vec<CString> = args.iter().map(|a| cstring(a)).collect();
    let mut ptrs: Vec<*const c_char> = owned.iter().map(|c| c.as_ptr()).chain([std::ptr::null()]).collect();
    // SAFETY: null-terminated array of valid strings, alive during the call.
    let code = unsafe { (lib.command)(ctx.0, ptrs.as_mut_ptr()) };
    if code < 0 { Err(format!("Player: {}", lib.error(code))) } else { Ok(()) }
}

#[derive(Default)]
pub struct Player {
    lib: Mutex<Option<Arc<Lib>>>,
    instance: Mutex<Option<Instance>>,
}

#[derive(Serialize)]
pub struct Track {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub selected: bool,
}

/// Retries after the stream drops: 1, 2, 4, 8 and 8 seconds.
const RETRIES: u32 = 5;

impl Player {
    fn lib(&self, app: &AppHandle) -> Result<Arc<Lib>, String> {
        let mut lib = self.lib.lock().unwrap_or_else(|e| e.into_inner());
        if lib.is_none() {
            *lib = Some(Arc::new(Lib::load(app)?));
        }
        Ok(lib.clone().expect("loaded above"))
    }

    fn with<T>(&self, f: impl FnOnce(&Instance) -> Result<T, String>) -> Result<T, String> {
        let guard = self.instance.lock().unwrap_or_else(|e| e.into_inner());
        f(guard.as_ref().ok_or("The player is closed")?)
    }

    /// Plays the channel, creating the player on the first time.
    #[allow(clippy::too_many_arguments)]
    pub fn play(&self, app: &AppHandle, key: &str, url: &str, user_agent: Option<&str>, referrer: Option<&str>, buffer: Buffer, volume: u32) -> Result<(), String> {
        let mut guard = self.instance.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_none() {
            *guard = Some(self.create(app, volume)?);
        }
        let p = guard.as_ref().expect("created above");
        let (wait, ahead, probe) = buffer.values();
        p.set("cache-pause-wait", wait)?;
        p.set("demuxer-readahead-secs", ahead)?;
        p.set("demuxer-lavf-analyzeduration", probe)?;
        p.set("user-agent", user_agent.unwrap_or("Mozilla/5.0 (Windows NT 10.0; Win64; x64) VLC/3.0"))?;
        p.set("http-header-fields", &referrer.map(|r| format!("Referer: {r}")).unwrap_or_default())?;
        {
            let mut now = p.now.lock().unwrap_or_else(|e| e.into_inner());
            now.key = key.to_string();
            now.url = url.to_string();
            now.generation += 1;
            now.loaded = Some(Instant::now());
            now.shown = false;
            now.retries = 0;
        }
        p.command(&["loadfile", url, "replace"])
    }

    fn create(&self, app: &AppHandle, volume: u32) -> Result<Instance, String> {
        let lib = self.lib(app)?;
        // SAFETY: mpv_create has no preconditions.
        let ctx = Ctx(unsafe { (lib.create)() });
        if ctx.0.is_null() {
            return Err("Could not start the video player".into());
        }
        let window = video_window(app)?;
        let volume = volume.min(130).to_string();
        let mut options: Vec<(&str, &str)> = vec![
            ("config", "no"),
            ("load-scripts", "no"),
            ("ytdl", "no"),
            ("terminal", "no"),
            ("msg-level", "all=warn"),
            ("idle", "yes"),
            ("keep-open", "no"),
            ("force-window", "yes"),
            ("osc", "no"),
            ("osd-level", "0"),
            ("input-default-bindings", "no"),
            ("input-vo-keyboard", "no"),
            ("input-cursor", "no"),
            ("cursor-autohide", "no"),
            ("hwdec", "auto-safe"),
            ("vo", "gpu"),
            ("hr-seek", "no"),
            // Live TV: starts with what arrived, without filling the buffer first.
            ("cache", "yes"),
            ("cache-pause-initial", "no"),
            ("demuxer-max-bytes", "64MiB"),
            ("demuxer-max-back-bytes", "16MiB"),
            ("network-timeout", "15"),
            ("stream-lavf-o", "reconnect=1,reconnect_streamed=1,reconnect_delay_max=4"),
            ("volume", &volume),
        ];
        let wid = window.to_string();
        if window != 0 {
            options.push(("wid", &wid));
        }
        for (name, value) in options {
            let (n, v) = (cstring(name), cstring(value));
            // SAFETY: valid handle, before mpv_initialize. An unknown option is only ignored.
            unsafe { (lib.set_option_string)(ctx.0, n.as_ptr(), v.as_ptr()) };
        }
        // SAFETY: valid handle.
        let code = unsafe { (lib.initialize)(ctx.0) };
        if code < 0 {
            unsafe { (lib.terminate_destroy)(ctx.0) };
            hide_window(app, window);
            destroy_window(app, window);
            return Err(format!("Could not start the video player: {}", lib.error(code)));
        }
        let now = Arc::new(Mutex::new(Now::default()));
        let (thread_lib, thread_now, thread_app) = (lib.clone(), now.clone(), app.clone());
        std::thread::Builder::new()
            .name("mpv-events".into())
            .spawn(move || events(thread_lib, ctx, thread_now, thread_app, window))
            .map_err(|e| format!("Could not start the video player: {e}"))?;
        Ok(Instance { lib, ctx, now, window })
    }

    /// Stops the stream and frees the connection; the player stays ready for the next one.
    pub fn stop(&self) -> Result<(), String> {
        self.with(|p| {
            let mut now = p.now.lock().unwrap_or_else(|e| e.into_inner());
            now.generation += 1;
            now.key.clear();
            drop(now);
            p.command(&["stop"])
        })
        .or(Ok(()))
    }

    /// Closes the player. The event thread destroys mpv when it hears the end.
    pub fn close(&self, app: &AppHandle) {
        let instance = self.instance.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(p) = instance {
            p.now.lock().unwrap_or_else(|e| e.into_inner()).generation += 1;
            p.command(&["quit"]).ok();
            hide_window(app, p.window);
        }
    }

    /// Where the video goes, in physical pixels of the window's inner area.
    pub fn place(&self, app: &AppHandle, x: i32, y: i32, width: i32, height: i32, visible: bool) -> Result<(), String> {
        #[cfg(windows)]
        {
            let window = self.with(|p| Ok(p.window))?;
            app.run_on_main_thread(move || windows::place(window, x, y, width, height, visible)).map_err(|e| e.to_string())?;
        }
        #[cfg(not(windows))]
        let _ = (app, x, y, width, height, visible);
        Ok(())
    }

    pub fn set(&self, name: &str, value: &str) -> Result<(), String> {
        // Only what the screen offers: volume, mute, tracks and picture.
        if !matches!(name, "volume" | "mute" | "aid" | "sid" | "video-aspect-override" | "panscan" | "pause") {
            return Err(format!("Player: {name} cannot be changed"));
        }
        self.with(|p| p.set(name, value))
    }

    pub fn tracks(&self) -> Result<Vec<Track>, String> {
        self.with(|p| {
            let count: usize = p.get("track-list/count").and_then(|c| c.parse().ok()).unwrap_or(0);
            Ok((0..count)
                .filter_map(|i| {
                    let get = |field: &str| p.get(&format!("track-list/{i}/{field}"));
                    let kind = get("type")?;
                    if kind == "video" {
                        return None;
                    }
                    let parts: Vec<String> = [get("title"), get("lang"), get("codec")].into_iter().flatten().filter(|s| !s.is_empty()).collect();
                    Some(Track { id: get("id")?, kind, title: parts.join(" · "), selected: get("selected").as_deref() == Some("yes") })
                })
                .collect())
        })
    }

    /// Technical data of the stream, for the information panel.
    pub fn info(&self) -> Result<Vec<(String, String)>, String> {
        self.with(|p| {
            let fields = [
                ("Resolution", p.get("video-params/w").zip(p.get("video-params/h")).map(|(w, h)| format!("{w}×{h}"))),
                ("Video", p.get("video-codec")),
                ("Frames per second", p.get("estimated-vf-fps").or_else(|| p.get("container-fps")).and_then(|f| f.parse::<f64>().ok()).map(|f| format!("{f:.0}"))),
                ("Hardware decoding", p.get("hwdec-current").filter(|h| h != "no")),
                ("Audio", p.get("audio-codec-name")),
                ("Video bit rate", p.get("video-bitrate").and_then(|b| b.parse::<f64>().ok()).map(|b| format!("{:.1} Mb/s", b / 1e6))),
                ("Buffer", p.get("demuxer-cache-duration").and_then(|b| b.parse::<f64>().ok()).map(|b| format!("{b:.1} s"))),
                ("Format", p.get("file-format")),
            ];
            Ok(fields.into_iter().filter_map(|(k, v)| Some((k.to_string(), v?))).collect())
        })
    }
}

fn emit(app: &AppHandle, key: &str, state: &'static str, ms: Option<u64>, attempt: Option<u32>, error: Option<String>) {
    app.emit("tv-player", PlayerEvent { key: key.to_string(), state, ms, attempt, error }).ok();
}

/// Reads mpv's events until it closes: first frame, end of the stream and reconnection.
fn events(lib: Arc<Lib>, ctx: Ctx, now: Arc<Mutex<Now>>, app: AppHandle, window: isize) {
    loop {
        // SAFETY: only this thread waits for events; the handle lives until terminate_destroy below.
        let event = unsafe { &*(lib.wait_event)(ctx.0, -1.0) };
        match event.event_id {
            EVENT_SHUTDOWN => {
                unsafe { (lib.terminate_destroy)(ctx.0) };
                // Only now, with mpv closed, the window it drew in can go.
                destroy_window(&app, window);
                return;
            }
            EVENT_START_FILE => {
                let key = now.lock().unwrap_or_else(|e| e.into_inner()).key.clone();
                if !key.is_empty() {
                    emit(&app, &key, "loading", None, None, None);
                }
            }
            EVENT_PLAYBACK_RESTART => {
                let mut n = now.lock().unwrap_or_else(|e| e.into_inner());
                if !n.shown && !n.key.is_empty() {
                    n.shown = true;
                    n.retries = 0;
                    let ms = n.loaded.map(|t| t.elapsed().as_millis() as u64);
                    let key = n.key.clone();
                    drop(n);
                    emit(&app, &key, "playing", ms, None, None);
                }
            }
            EVENT_END_FILE if !event.data.is_null() => {
                // SAFETY: END_FILE events carry an mpv_event_end_file.
                let end = unsafe { &*(event.data as *const EndFile) };
                if end.reason != END_ERROR && end.reason != END_EOF {
                    continue; // another channel replaced this one, or it was stopped
                }
                let (key, url, generation, attempt) = {
                    let mut n = now.lock().unwrap_or_else(|e| e.into_inner());
                    if n.key.is_empty() {
                        continue;
                    }
                    n.retries += 1;
                    n.shown = false;
                    (n.key.clone(), n.url.clone(), n.generation, n.retries)
                };
                let error = (end.reason == END_ERROR).then(|| lib.error(end.error));
                if attempt > RETRIES {
                    crate::log::write(&app, &format!("TV: {key} stopped: {}", error.clone().unwrap_or_else(|| "the stream ended".into())));
                    emit(&app, &key, "failed", None, None, error);
                    continue;
                }
                emit(&app, &key, "reconnecting", None, Some(attempt), error);
                std::thread::sleep(Duration::from_secs(1 << (attempt - 1).min(3)));
                let mut n = now.lock().unwrap_or_else(|e| e.into_inner());
                if n.generation == generation {
                    n.loaded = Some(Instant::now());
                    drop(n);
                    command(&lib, ctx, &["loadfile", &url, "replace"]).ok();
                }
            }
            _ => {}
        }
    }
}

/// Window the video is drawn in. 0 outside Windows: mpv opens its own.
fn video_window(app: &AppHandle) -> Result<isize, String> {
    #[cfg(windows)]
    {
        let main = app.get_webview_window("main").ok_or("The window is missing")?;
        let parent = main.hwnd().map_err(|e| e.to_string())?.0 as isize;
        // Transparent page, so the video below shows through.
        main.as_ref().set_background_color(Some(tauri::window::Color(0, 0, 0, 0))).map_err(|e| e.to_string())?;
        let (tx, rx) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            tx.send(windows::create(parent)).ok();
        })
        .map_err(|e| e.to_string())?;
        let child = rx.recv_timeout(Duration::from_secs(5)).map_err(|_| "Could not create the video area".to_string())?;
        if child == 0 {
            return Err("Could not create the video area".into());
        }
        Ok(child)
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Ok(0)
    }
}

/// Hides the video and makes the page opaque again.
fn hide_window(app: &AppHandle, window: isize) {
    #[cfg(windows)]
    {
        if let Some(main) = app.get_webview_window("main") {
            main.as_ref().set_background_color(None).ok();
        }
        if window != 0 {
            app.run_on_main_thread(move || windows::place(window, 0, 0, 0, 0, false)).ok();
        }
    }
    #[cfg(not(windows))]
    let _ = (app, window);
}

fn destroy_window(app: &AppHandle, window: isize) {
    #[cfg(windows)]
    if window != 0 {
        app.run_on_main_thread(move || windows::destroy(window)).ok();
    }
    #[cfg(not(windows))]
    let _ = (app, window);
}

#[cfg(windows)]
mod windows {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, GetClientRect, SetWindowPos, ShowWindow, HWND_BOTTOM, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, WS_CHILD, WS_CLIPCHILDREN,
    };

    /// A black child window, at the bottom of the window's stack, below the web view.
    /// Without WS_CLIPSIBLINGS: the web view covers it whole, and clipping would leave nothing to draw on.
    pub fn create(parent: isize) -> isize {
        const SS_BLACKRECT: u32 = 4;
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        // SAFETY: valid parent window and class name; called on the window's own thread.
        unsafe {
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                std::ptr::null(),
                WS_CHILD | WS_CLIPCHILDREN | SS_BLACKRECT,
                0,
                0,
                16,
                16,
                parent as _,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            // Starts filling the window; the screen adjusts it afterwards.
            let mut area = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            if !hwnd.is_null() && GetClientRect(parent as _, &mut area) != 0 {
                place(hwnd as isize, 0, 0, area.right - area.left, area.bottom - area.top, true);
            }
            hwnd as isize
        }
    }

    pub fn place(hwnd: isize, x: i32, y: i32, width: i32, height: i32, visible: bool) {
        // SAFETY: window created by `create`, on this same thread.
        unsafe {
            if visible {
                SetWindowPos(hwnd as _, HWND_BOTTOM, x, y, width.max(1), height.max(1), SWP_NOACTIVATE | SWP_SHOWWINDOW);
            } else {
                ShowWindow(hwnd as _, SW_HIDE);
            }
        }
    }

    pub fn destroy(hwnd: isize) {
        // SAFETY: window created by `create`, on this same thread.
        unsafe { DestroyWindow(hwnd as _) };
    }
}
