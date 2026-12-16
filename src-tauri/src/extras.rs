//! Notes, diary, achievements, saves and programs before and after the game.

use crate::{open, play, steam_root, system, UserData};
use clauncher_core::achievements::{self, Achievements};
use clauncher_core::db::{DiaryEntry, Extra};
use clauncher_core::pack::Event;
use clauncher_core::Launch;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use tauri::{AppHandle, State};

const SCRIPT_TYPES: &[&str] = &["exe", "bat", "cmd"];
const SCRIPT_LIMIT: Duration = Duration::from_secs(10 * 60);

#[derive(serde::Serialize)]
pub struct Extras {
    #[serde(flatten)]
    extra: Extra,
    diary: Vec<DiaryEntry>,
    achievements: Option<Achievements>,
    /// Ludusavi is on this PC.
    saves: bool,
}

#[tauri::command(async)]
pub fn get_extras(data: State<UserData>, id: String) -> Result<Extras, String> {
    let (extra, diary) = data.with(|db| Ok((db.extra(&id)?, db.diary(&id)?)))?;
    let achievements = id.strip_prefix("steam:").and_then(|appid| achievements::read(&steam_root(), appid));
    Ok(Extras { extra, diary, achievements, saves: ludusavi().is_some() })
}

#[tauri::command(async)]
pub fn set_extra(data: State<UserData>, id: String, extra: Extra) -> Result<(), String> {
    for script in [&extra.before, &extra.after].into_iter().flatten() {
        check_script(Path::new(script))?;
    }
    if extra.note.len() > 100_000 || extra.estimate.is_some_and(|m| !(0..=600_000).contains(&m)) {
        return Err("Check the note and the estimated time".into());
    }
    data.with(|db| db.set_extra(&id, &extra))
}

#[tauri::command(async)]
pub fn add_diary(data: State<UserData>, id: String, text: String) -> Result<(), String> {
    data.with(|db| db.add_diary(&id, play::now(), &text))
}

#[tauri::command(async)]
pub fn delete_diary(data: State<UserData>, entry: i64) -> Result<(), String> {
    data.with(|db| db.delete_diary(entry))
}

/// Looks up in the browser how long the game takes. The site offers no lookup for programs.
#[tauri::command(async)]
pub fn open_time_to_beat(data: State<UserData>, id: String) -> Result<(), String> {
    let name = crate::details::named_item(&data, &id)?.name;
    let query: String = name
        .bytes()
        .map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect();
    open::open(&Launch::uri(format!("https://howlongtobeat.com/?q={query}")))
}

fn check_script(path: &Path) -> Result<(), String> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if !path.is_absolute() || !path.is_file() {
        return Err(format!("The program no longer exists: {}", path.display()));
    }
    if !SCRIPT_TYPES.contains(&ext.as_str()) {
        return Err("Choose an .exe, .bat or .cmd file".into());
    }
    Ok(())
}

pub fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Runs the chosen program and waits for it to finish, or until `cancelled` says yes.
pub fn run_script(path: &str, cancelled: impl Fn() -> bool) -> Result<(), String> {
    let path = Path::new(path);
    check_script(path)?;
    let mut child: Child = command(path)
        .current_dir(path.parent().unwrap_or(Path::new(".")))
        .spawn()
        .map_err(|e| format!("Could not run {}: {e}", path.display()))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return Ok(()),
            Ok(None) if cancelled() => {
                child.kill().ok();
                return Err("Canceled".into());
            }
            // A program that stays open cannot hold the game forever.
            Ok(None) if start.elapsed() > SCRIPT_LIMIT => return Ok(()),
            Ok(None) => std::thread::sleep(Duration::from_millis(150)),
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// After the game closes: the user's program and the saves backup.
pub fn after_game(app: &AppHandle, data: &UserData, id: &str) {
    let extra = data.with(|db| db.extra(id)).unwrap_or_default();
    if let Ok(item) = crate::details::named_item(data, id) {
        crate::packs::notify(app, data, Event::GameExit, Some(&item));
    }
    if let Some(Err(e)) = extra.after.map(|s| run_script(&s, || false)) {
        crate::log::write(app, &e);
    }
    if system::settings(app).auto_saves {
        if let Err(e) = crate::details::named_item(data, id).and_then(|i| saves("backup", &i.name)) {
            crate::log::write(app, &format!("Saves backup: {e}"));
        }
    }
}

/// Ludusavi, if already installed. The launcher installs nothing.
fn ludusavi() -> Option<PathBuf> {
    const EXE: &str = "ludusavi.exe";
    let env = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let usual = [
        env("LOCALAPPDATA").map(|d| d.join(r"Microsoft\WinGet\Links")),
        env("USERPROFILE").map(|d| d.join(r"scoop\shims")),
        env("LOCALAPPDATA").map(|d| d.join(r"Programs\ludusavi")),
        env("ProgramFiles").map(|d| d.join("ludusavi")),
    ];
    let path = env("PATH").map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).unwrap_or_default();
    usual.into_iter().flatten().chain(path).map(|d| d.join(EXE)).find(|p| p.is_absolute() && p.is_file())
}

/// `backup` or `restore` of a game's saves. Returns how many bytes were handled.
fn saves(action: &str, name: &str) -> Result<u64, String> {
    let exe = ludusavi().ok_or("Ludusavi is not installed on this PC")?;
    let out = command(&exe)
        .args([action, "--force", "--api", "--", name])
        .output()
        .map_err(|e| format!("Ludusavi did not open: {e}"))?;
    saves_result(&String::from_utf8_lossy(&out.stdout), name)
}

fn saves_result(json: &str, name: &str) -> Result<u64, String> {
    let report: serde_json::Value = serde_json::from_str(json).map_err(|_| "Ludusavi did not answer as expected".to_string())?;
    if report["errors"]["unknownGames"].as_array().is_some_and(|g| !g.is_empty()) {
        return Err(format!("Ludusavi does not know a game called {name}"));
    }
    if report["errors"]["someGamesFailed"].as_bool() == Some(true) {
        return Err("Ludusavi could not copy every file".into());
    }
    if report["overall"]["totalGames"].as_u64().unwrap_or(0) == 0 {
        return Err("No saves found for this game".into());
    }
    Ok(report["overall"]["totalBytes"].as_u64().unwrap_or(0))
}

#[tauri::command(async)]
pub fn backup_saves(data: State<UserData>, id: String) -> Result<u64, String> {
    saves("backup", &crate::details::named_item(&data, &id)?.name)
}

/// Replaces the current saves with those of the last Ludusavi backup. The interface asks for confirmation.
#[tauri::command(async)]
pub fn restore_saves(data: State<UserData>, id: String) -> Result<u64, String> {
    saves("restore", &crate::details::named_item(&data, &id)?.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn understands_ludusavi() {
        assert_eq!(saves_result(r#"{"overall":{"totalGames":1,"totalBytes":42},"games":{}}"#, "X"), Ok(42));
        assert!(saves_result(r#"{"errors":{"unknownGames":["X"]}}"#, "X").unwrap_err().contains("does not know"));
        assert!(saves_result(r#"{"overall":{"totalGames":0}}"#, "X").is_err());
        assert!(saves_result("error", "X").is_err());
    }

    #[cfg(windows)]
    #[test]
    fn runs_and_cancels_scripts() {
        let dir = std::env::temp_dir().join(format!("clauncher-script-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("before the game.cmd");
        std::fs::write(&script, "@echo ok> done.txt").unwrap();
        run_script(script.to_str().unwrap(), || false).unwrap();
        assert!(dir.join("done.txt").is_file());
        std::fs::write(&script, "@ping -n 30 127.0.0.1 >nul").unwrap();
        assert_eq!(run_script(script.to_str().unwrap(), || true), Err("Canceled".into()));
        assert!(run_script(r"C:\does\not\exist.exe", || false).is_err());
        std::fs::remove_dir_all(dir).ok();
    }
}
