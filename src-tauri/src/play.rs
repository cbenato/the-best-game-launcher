//! Counts play time: follows the process of what the launcher opened, and ends it when asked.

use crate::UserData;
use clauncher_core::playtime::{Process, Watch};
use clauncher_core::{Item, ItemKind, Source};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

/// How long to wait for the game to appear. The store may update it before opening.
const WAIT: Duration = Duration::from_secs(10 * 60);
const POLL: Duration = Duration::from_secs(3);
/// Time without the process before ending: some games close the starter before opening the window.
const GRACE: Duration = Duration::from_secs(20);
const SAVE_EVERY: i64 = 30;
/// How long the processes of a closed game have to disappear.
const CLOSE_LIMIT: Duration = Duration::from_secs(5);

/// What was opened by the launcher.
#[derive(Default)]
pub struct Running {
    /// Being followed, even those that have not appeared yet, with the number of the opening.
    tracked: Mutex<HashMap<String, (u64, Watch)>>,
    openings: AtomicU64,
    /// With the process open now, and since when. Only these get the badge.
    open: Mutex<HashMap<String, i64>>,
    cancelled: Mutex<HashSet<String>>,
}

fn lock<T>(ids: &Mutex<T>) -> MutexGuard<'_, T> {
    ids.lock().unwrap_or_else(|e| e.into_inner())
}

impl Running {
    pub fn ids(&self) -> HashSet<String> {
        lock(&self.open).keys().cloned().collect()
    }

    /// The game opened last, among those open, and when.
    #[cfg(windows)]
    pub fn latest(&self) -> Option<(String, i64)> {
        lock(&self.open).iter().max_by_key(|(_, at)| **at).map(|(id, at)| (id.clone(), *at))
    }

    /// Processes of an open game.
    #[cfg(windows)]
    pub fn pids(&self, id: &str) -> HashSet<u32> {
        self.followed(id).map(|(_, watch)| watch.running(&processes())).unwrap_or_default()
    }

    /// Starts an opening: forgets an old cancellation.
    pub fn start(&self, id: &str) {
        lock(&self.cancelled).remove(id);
    }

    pub fn cancel(&self, id: &str) {
        lock(&self.cancelled).insert(id.into());
    }

    pub fn cancelled(&self, id: &str) -> bool {
        lock(&self.cancelled).contains(id)
    }

    /// Starts following and returns the number of the opening. `None` if it already was.
    fn track(&self, id: &str, watch: &Watch) -> Option<u64> {
        let mut tracked = lock(&self.tracked);
        if tracked.contains_key(id) {
            return None;
        }
        let opening = self.openings.fetch_add(1, Ordering::Relaxed);
        tracked.insert(id.into(), (opening, watch.clone()));
        Some(opening)
    }

    fn followed(&self, id: &str) -> Option<(u64, Watch)> {
        lock(&self.tracked).get(id).cloned()
    }

    /// Still the same opening: the game was not closed here, nor opened again since.
    fn follows(&self, id: &str, opening: u64) -> bool {
        lock(&self.tracked).get(id).is_some_and(|(n, _)| *n == opening)
    }

    /// The process appeared.
    fn opened(&self, id: &str) {
        lock(&self.open).insert(id.into(), now());
    }

    /// Stops following this opening, if it is still the current one.
    fn finish(&self, id: &str, opening: u64) {
        let mut tracked = lock(&self.tracked);
        if tracked.get(id).is_some_and(|(n, _)| *n == opening) {
            tracked.remove(id);
            lock(&self.open).remove(id);
        }
    }
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Path of a program that is open, when the system allows seeing it.
#[cfg(windows)]
pub fn program_path(pid: u32) -> Option<PathBuf> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    // SAFETY: the buffer lives until the end of the call, and the handle is closed right after.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let read = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut length);
        let _ = CloseHandle(handle);
        read.ok()?;
    }
    Some(PathBuf::from(String::from_utf16_lossy(&buffer[..length as usize])))
}

/// Windows processes with the program path, when the system allows seeing it.
#[cfg(windows)]
pub fn processes() -> Vec<Process> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };

    let mut all = Vec::new();
    // SAFETY: the structure declares its own size, as the API requires.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return all };
        let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            let pid = entry.th32ProcessID;
            let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            let exe = program_path(pid).unwrap_or_else(|| String::from_utf16_lossy(&entry.szExeFile[..end]).into());
            all.push(Process { pid, parent: entry.th32ParentProcessID, exe });
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    all
}

#[cfg(target_os = "linux")]
pub fn processes() -> Vec<Process> {
    let dirs = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    dirs.filter_map(|dir| {
        let pid = dir.file_name().to_str()?.parse().ok()?;
        let dir = dir.path();
        // `pid (name) state parent …`, and the name may contain anything.
        let stat = std::fs::read_to_string(dir.join("stat")).ok()?;
        let (start, end) = stat.rsplit_once(')')?;
        let parent = end.split_whitespace().nth(1)?.parse().ok()?;
        let name = start.split_once('(')?.1;
        let exe = std::fs::read_link(dir.join("exe")).unwrap_or_else(|_| name.into());
        let line = std::fs::read(dir.join("cmdline")).unwrap_or_default();
        let args: Vec<_> = line.split(|b| *b == 0).map(String::from_utf8_lossy).collect();
        Some(Process { pid, parent, exe: script(&exe, &args).unwrap_or(exe) })
    })
    .collect()
}

/// What an interpreter is running. Steam opens Windows games with a Proton script that receives the game's path.
#[cfg(target_os = "linux")]
fn script(exe: &std::path::Path, args: &[std::borrow::Cow<str>]) -> Option<PathBuf> {
    let name = exe.file_name()?.to_str()?;
    if !["python", "sh", "bash", "dash", "perl"].iter().any(|i| name == *i || (*i == "python" && name.starts_with(i))) {
        return None;
    }
    let proton = args.iter().position(|a| a == "waitforexitandrun").and_then(|n| args.get(n + 1));
    let path = proton.or_else(|| args.iter().skip(1).find(|a| !a.starts_with('-')))?;
    Some(PathBuf::from(path.as_ref())).filter(|p| p.is_absolute())
}

#[cfg(target_os = "macos")]
pub fn processes() -> Vec<Process> {
    let Ok(out) = std::process::Command::new("/bin/ps").args(["-axo", "pid=,ppid=,comm="]).output() else { return Vec::new() };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let (pid, rest) = line.trim_start().split_once(' ')?;
            let (parent, exe) = rest.trim_start().split_once(' ')?;
            Some(Process { pid: pid.parse().ok()?, parent: parent.parse().ok()?, exe: exe.trim_start().into() })
        })
        .collect()
}

/// Program opened directly and, for a macOS application, its folder.
#[cfg(windows)]
fn program(target: &str) -> (Option<PathBuf>, Option<PathBuf>) {
    (Some(PathBuf::from(target)).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))), None)
}

#[cfg(not(windows))]
fn program(target: &str) -> (Option<PathBuf>, Option<PathBuf>) {
    use clauncher_core::program::{is_app_bundle, is_runnable};
    // The system reports the real path, without links.
    let path = std::fs::canonicalize(target).unwrap_or_else(|_| target.into());
    if is_app_bundle(&path) { (None, Some(path)) } else { (Some(path).filter(|p| is_runnable(p)), None) }
}

/// What to follow in an item, before opening it.
pub fn watch(item: &Item) -> Watch {
    let program = program(&item.launch.target);
    let (exe, dir) = match item.source {
        Source::Emulator => program,
        Source::Manual if item.kind == ItemKind::Game => program,
        Source::Manual => (None, None),
        _ => (None, item.install_dir.as_ref().map(PathBuf::from)),
    };
    if exe.is_none() && dir.is_none() {
        return Watch::default();
    }
    Watch { exe, dir, before: processes().iter().map(|p| p.pid).collect() }
}

/// Records the use and, if the process can be recognized, counts the time until it closes.
pub fn track(app: &AppHandle, id: String, watch: Watch) {
    let data = app.state::<UserData>();
    let Ok(session) = data.with(|db| db.start_session(&id, now())) else { return };
    app.emit("played", &id).ok();
    if !watch.can_track() {
        return;
    }
    let Some(opening) = app.state::<Running>().track(&id, &watch) else { return };
    let app = app.clone();
    std::thread::spawn(move || {
        let data = app.state::<UserData>();
        let save = |total: Duration| data.with(|db| db.set_session_seconds(session, total.as_secs() as i64)).ok();
        let (start, mut last) = (Instant::now(), Instant::now());
        let mut seen: Option<Instant> = None;
        let mut total = Duration::ZERO;
        let mut saved = 0;
        loop {
            std::thread::sleep(POLL);
            // With the PC suspended, the interval becomes huge: counts only the normal one.
            let step = last.elapsed().min(POLL * 3);
            last = Instant::now();
            if !app.state::<Running>().follows(&id, opening) {
                break;
            }
            if !watch.running(&processes()).is_empty() {
                if seen.is_some() {
                    total += step;
                } else {
                    app.state::<Running>().opened(&id);
                    #[cfg(windows)]
                    if crate::system::settings(&app).overlay {
                        crate::overlay::prepare(&app);
                    }
                    app.emit("played", &id).ok();
                    app.emit("launch", (&id, "running")).ok();
                }
                seen = Some(last);
            }
            match seen {
                Some(at) if at.elapsed() > GRACE => break,
                None if start.elapsed() > WAIT => break,
                _ => {}
            }
            if total.as_secs() as i64 - saved >= SAVE_EVERY {
                saved = total.as_secs() as i64;
                save(total);
            }
        }
        save(total);
        let running = app.state::<Running>();
        running.finish(&id, opening);
        #[cfg(windows)]
        crate::overlay::retire(&app);
        app.emit("played", &id).ok();
        // Closed and opened again: the notice belongs to the new opening.
        if running.followed(&id).is_none() {
            app.emit("launch", (&id, "done")).ok();
        }
        if seen.is_some() {
            crate::extras::after_game(&app, &data, &id);
        }
    });
}

/// Ends a process right away, without letting it ask anything.
#[cfg(windows)]
fn kill(pid: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
    // SAFETY: the handle is closed right after.
    unsafe {
        if let Ok(handle) = OpenProcess(PROCESS_TERMINATE, false, pid) {
            let _ = TerminateProcess(handle, 1);
            let _ = CloseHandle(handle);
        }
    }
}

#[cfg(not(windows))]
fn kill(pid: u32) {
    std::process::Command::new("/bin/kill").args(["-KILL", &pid.to_string()]).output().ok();
}

/// Ends the game and everything it opened, until nothing is left.
fn end(watch: &Watch) -> Result<(), String> {
    let start = Instant::now();
    let mut clear = false;
    loop {
        let all = processes();
        let tree = watch.tree(&all);
        // Twice in a row: a starter may have been opening another program when it ended.
        if tree.is_empty() && std::mem::replace(&mut clear, true) {
            return Ok(());
        }
        if start.elapsed() > CLOSE_LIMIT {
            return Err("The game did not close. If it runs as administrator, close it from its own window".into());
        }
        if !tree.is_empty() {
            clear = false;
            tree.into_iter().for_each(kill);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Closes by force the copies of a game that are open. What was not saved in it is lost.
#[tauri::command(async)]
pub fn close_game(app: AppHandle, running: State<Running>, ids: Vec<String>) -> Result<(), String> {
    let open = running.ids();
    for id in ids.iter().filter(|id| open.contains(*id)) {
        let Some((opening, watch)) = running.followed(id) else { continue };
        end(&watch)?;
        running.finish(id, opening);
        app.emit("played", id).ok();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Watch;

    #[test]
    fn only_marks_as_open_after_the_process_appears() {
        let running = super::Running::default();
        let first = running.track("a", &Watch::default()).unwrap();
        assert!(running.track("a", &Watch::default()).is_none(), "does not follow it twice");
        assert!(running.ids().is_empty());
        running.opened("a");
        assert!(running.ids().contains("a"));
        running.finish("a", first);
        assert!(running.ids().is_empty() && !running.follows("a", first));
        let second = running.track("a", &Watch::default()).unwrap();
        running.opened("a");
        running.finish("a", first);
        assert!(running.follows("a", second) && running.ids().contains("a"), "the old opening does not end the new one");
    }

    #[cfg(windows)]
    #[test]
    fn closes_a_program_and_its_children() {
        let exe = std::path::PathBuf::from(std::env::var("SystemRoot").unwrap()).join(r"System32\cmd.exe");
        let watch = Watch { exe: Some(exe.clone()), before: super::processes().iter().map(|p| p.pid).collect(), ..Watch::default() };
        // Own copy of the list: only the program opened here may be ended.
        let mut child = std::process::Command::new(&exe).args(["/c", "ping -n 60 127.0.0.1 >nul"]).spawn().unwrap();
        let mine = |all: &[super::Process]| all.iter().filter(|p| p.parent == child.id()).map(|p| p.pid).collect::<Vec<_>>();
        let start = std::time::Instant::now();
        let mut ping = Vec::new();
        while !super::processes().iter().any(|p| p.parent == child.id() && p.exe.ends_with("PING.EXE")) && start.elapsed().as_secs() < 10 {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        ping.extend(mine(&super::processes()));
        assert!(!ping.is_empty());
        super::end(&watch).unwrap();
        assert!(child.wait().unwrap().code() == Some(1));
        assert!(!super::processes().iter().any(|p| ping.contains(&p.pid) && p.parent == child.id()));
    }

    #[test]
    fn sees_its_own_process() {
        let me = super::processes().into_iter().find(|p| p.pid == std::process::id()).unwrap();
        assert_eq!(me.exe.file_name(), std::env::current_exe().unwrap().file_name());
        assert!(me.exe.is_absolute());
    }
}
