//! Counts play time: follows the process of what the launcher opened.

use crate::UserData;
use clauncher_core::playtime::{Process, Watch};
use clauncher_core::{Item, ItemKind, Source};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

/// How long to wait for the game to appear. The store may update it before opening.
const WAIT: Duration = Duration::from_secs(10 * 60);
const POLL: Duration = Duration::from_secs(3);
/// Time without the process before ending: some games close the starter before opening the window.
const GRACE: Duration = Duration::from_secs(20);
const SAVE_EVERY: i64 = 30;

/// What was opened by the launcher.
#[derive(Default)]
pub struct Running {
    /// Being followed, even those that have not appeared yet.
    tracked: Mutex<HashSet<String>>,
    /// With the process open now. Only these get the badge.
    open: Mutex<HashSet<String>>,
    cancelled: Mutex<HashSet<String>>,
}

fn lock(ids: &Mutex<HashSet<String>>) -> MutexGuard<'_, HashSet<String>> {
    ids.lock().unwrap_or_else(|e| e.into_inner())
}

impl Running {
    pub fn ids(&self) -> HashSet<String> {
        lock(&self.open).clone()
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

    /// Starts following. `false` if it already was.
    fn track(&self, id: &str) -> bool {
        lock(&self.tracked).insert(id.into())
    }

    /// The process appeared.
    fn opened(&self, id: &str) {
        lock(&self.open).insert(id.into());
    }

    fn finish(&self, id: &str) {
        lock(&self.open).remove(id);
        lock(&self.tracked).remove(id);
    }
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Windows processes with the program path, when the system allows seeing it.
#[cfg(windows)]
pub fn processes() -> Vec<Process> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let path = |pid: u32| -> Option<PathBuf> {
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
            let exe = path(pid).unwrap_or_else(|| String::from_utf16_lossy(&entry.szExeFile[..end]).into());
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
    if !watch.can_track() || !app.state::<Running>().track(&id) {
        return;
    }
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
            if !watch.running(&processes()).is_empty() {
                if seen.is_some() {
                    total += step;
                } else {
                    app.state::<Running>().opened(&id);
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
        app.state::<Running>().finish(&id);
        app.emit("played", &id).ok();
        app.emit("launch", (&id, "done")).ok();
        if seen.is_some() {
            crate::extras::after_game(&app, &data, &id);
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_marks_as_open_after_the_process_appears() {
        let running = super::Running::default();
        assert!(running.track("a"));
        assert!(!running.track("a"), "does not follow it twice");
        assert!(running.ids().is_empty());
        running.opened("a");
        assert!(running.ids().contains("a"));
        running.finish("a");
        assert!(running.ids().is_empty() && running.track("a"));
    }

    #[test]
    fn sees_its_own_process() {
        let me = super::processes().into_iter().find(|p| p.pid == std::process::id()).unwrap();
        assert_eq!(me.exe.file_name(), std::env::current_exe().unwrap().file_name());
        assert!(me.exe.is_absolute());
    }
}
