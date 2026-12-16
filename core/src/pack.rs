//! Themes and extensions: folders with a description file, which the person puts in the launcher's folder.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_CSS: u64 = 1024 * 1024;
const MAX_FILE: u64 = 30 * 1024 * 1024;
const MAX_FILES: usize = 100;
const THEME_FILES: &[&str] = &["json", "css", "png", "jpg", "jpeg", "webp", "woff2", "txt", "md"];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Theme {
    /// Folder name.
    pub id: String,
    pub name: String,
    pub author: String,
    /// Appearance options the theme brings; the interface checks each one.
    pub look: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Event {
    AppStart,
    GameStart,
    GameExit,
    /// Shown in Ctrl+K.
    Command,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Extension {
    pub id: String,
    pub name: String,
    pub description: String,
    pub event: Event,
    pub program: PathBuf,
}

impl Extension {
    /// Changes along with what runs: a replaced extension must be turned on again.
    pub fn signature(&self) -> String {
        let meta = self.program.metadata().ok();
        let changed = meta.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
        let file = self.program.file_name().unwrap_or_default().to_string_lossy().into_owned();
        format!("{}|{:?}|{file}|{}|{}", self.id, self.event, meta.map_or(0, |m| m.len()), changed.map_or(0, |d| d.as_secs()))
    }
}

/// A simple name, without leaving the folder.
fn plain(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\', ':']) && name != "." && name != ".."
}

fn folders(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut all: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .collect();
    all.sort();
    all
}

fn manifest(path: &Path) -> Option<Value> {
    let text = fs::read_to_string(path).ok()?;
    // Notepad may write an invisible mark at the start.
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().chars().filter(|c| !c.is_control()).take(200).collect()
}

pub fn themes(dir: &Path) -> Vec<Theme> {
    let read = |(id, path): (String, PathBuf)| {
        let v = manifest(&path.join("theme.json"))?;
        let name = Some(text(&v, "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| id.clone());
        Some(Theme { name, author: text(&v, "author"), look: v["look"].clone(), id })
    };
    folders(dir).into_iter().filter_map(read).collect()
}

/// The theme's style sheet; empty if it only brings options.
pub fn theme_css(dir: &Path, id: &str) -> Result<String, String> {
    if !plain(id) || !dir.join(id).join("theme.json").is_file() {
        return Err("This theme is no longer in the themes folder".into());
    }
    let path = dir.join(id).join("theme.css");
    match path.metadata() {
        Ok(m) if m.len() > MAX_CSS => Err("The theme.css file is too big".into()),
        Ok(_) => fs::read_to_string(path).map_err(|_| "The theme.css file must be UTF-8 text".into()),
        Err(_) => Ok(String::new()),
    }
}

/// Installs a theme from a .zip. Never replaces an existing theme.
pub fn install_theme(file: &Path, dir: &Path) -> Result<String, String> {
    let bad = |_| "This file is not a launcher theme".to_string();
    let err = |e: std::io::Error| format!("Could not install the theme: {e}");
    let mut zip = zip::ZipArchive::new(fs::File::open(file).map_err(err)?).map_err(|_| bad(()))?;
    let names: Vec<String> = zip.file_names().filter_map(|n| n.ok().map(|n| n.to_string())).collect();
    let home = names.iter().find_map(|n| n.strip_suffix("theme.json")).filter(|p| p.is_empty() || p.matches('/').count() == 1).ok_or_else(|| bad(()))?.to_string();
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let id = Some(home.trim_end_matches('/')).filter(|h| !h.is_empty()).unwrap_or(&stem).to_string();
    if !plain(&id) {
        return Err(bad(()));
    }
    let target = dir.join(&id);
    if target.exists() {
        return Err(format!("There is already a theme in the “{id}” folder. Rename or move the old folder first"));
    }
    let staged = dir.join(format!(".installing-{}", std::process::id()));
    fs::remove_dir_all(&staged).ok();
    fs::create_dir_all(&staged).map_err(err)?;
    let mut unpack = || -> Result<(), String> {
        for i in 0..zip.len().min(MAX_FILES) {
            let entry = zip.by_index(i).map_err(|_| bad(()))?;
            let name = entry.name().map_err(|_| bad(()))?.to_string();
            let Some(name) = name.strip_prefix(&home).filter(|n| plain(n)) else { continue };
            let ext = name.rsplit('.').next().unwrap_or_default().to_lowercase();
            if !THEME_FILES.contains(&ext.as_str()) {
                continue;
            }
            let mut out = fs::File::create(staged.join(name)).map_err(err)?;
            std::io::copy(&mut entry.take(MAX_FILE), &mut out).map_err(err)?;
        }
        manifest(&staged.join("theme.json")).ok_or_else(|| bad(()))?;
        fs::rename(&staged, &target).map_err(err)
    };
    let done = unpack();
    fs::remove_dir_all(&staged).ok();
    done.map(|()| id)
}

pub fn extensions(dir: &Path) -> Vec<Extension> {
    let read = |(id, path): (String, PathBuf)| {
        let v = manifest(&path.join("extension.json"))?;
        let run = v["run"].as_str().filter(|r| plain(r))?;
        let program = path.join(run);
        if !crate::program::is_runnable(&program) {
            return None;
        }
        let name = Some(text(&v, "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| id.clone());
        Some(Extension { name, description: text(&v, "description"), event: serde_json::from_value(v["event"].clone()).ok()?, program, id })
    };
    folders(dir).into_iter().filter_map(read).collect()
}

/// Safe value for a .bat: a game's name cannot become a command.
pub fn safe_value(value: &str) -> String {
    value.chars().filter(|c| !c.is_control() && !matches!(c, '&' | '|' | '<' | '>' | '^' | '%' | '!' | '"')).collect()
}

const INSTALLERS: &[&str] = if cfg!(windows) {
    &["-setup.exe"]
} else if cfg!(target_os = "macos") {
    &[".dmg"]
} else {
    &[".AppImage", ".deb"]
};

/// Version in a launcher installer's name, like `The Best Game Launcher_0.3.0_x64-setup.exe`.
/// GitHub downloads have dots in place of the spaces.
pub fn installer_version(file: &str) -> Option<[u32; 3]> {
    let rest = file.replace("The.Best.Game.Launcher", "The Best Game Launcher");
    let rest = rest.strip_prefix("The Best Game Launcher_")?;
    if !INSTALLERS.iter().any(|end| rest.ends_with(end)) {
        return None;
    }
    version(rest.split('_').next()?)
}

pub fn version(text: &str) -> Option<[u32; 3]> {
    let parts: Vec<u32> = text.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    parts.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_file(path: &Path, files: &[(&str, &str)]) {
        let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
        for (name, content) in files {
            zip.start_file(name.to_string(), zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn installs_themes_without_leaving_the_folder() {
        let root = std::env::temp_dir().join(format!("clauncher-themes-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        let dir = root.join("themes");
        fs::create_dir_all(&dir).unwrap();
        let file = root.join("night.zip");
        let json = r##"{"name": "Night", "look": {"accent": "#112233"}}"##;
        zip_file(&file, &[("night/theme.json", json), ("night/theme.css", "a{}"), ("night/bad.exe", "x"), ("night/../../outside.css", "x"), ("../outside.css", "x")]);
        assert_eq!(install_theme(&file, &dir).unwrap(), "night");
        let found = themes(&dir);
        assert_eq!((found.len(), found[0].name.as_str(), &found[0].look["accent"]), (1, "Night", &Value::from("#112233")));
        assert_eq!(theme_css(&dir, "night").unwrap(), "a{}");
        assert_eq!(fs::read_dir(dir.join("night")).unwrap().count(), 2, "programs are left out");
        assert!(!root.join("outside.css").exists());
        assert!(install_theme(&file, &dir).is_err(), "does not replace what exists");
        assert!(theme_css(&dir, "../themes/night").is_err());
        zip_file(&file, &[("readme.txt", "x")]);
        assert!(install_theme(&file, &dir).is_err());
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn extensions_only_run_files_of_their_folder() {
        let dir = std::env::temp_dir().join(format!("clauncher-extensions-{}", std::process::id()));
        let put = |id: &str, json: &str| {
            fs::create_dir_all(dir.join(id)).unwrap();
            fs::write(dir.join(id).join("extension.json"), json).unwrap();
            fs::write(dir.join(id).join("a.bat"), "rem").unwrap();
            #[cfg(not(windows))]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(dir.join(id).join("a.bat"), fs::Permissions::from_mode(0o755)).unwrap();
            }
        };
        put("good", "\u{feff}{\"name\": \"Good\", \"event\": \"game-start\", \"run\": \"a.bat\"}");
        put("outside", r#"{"event": "game-start", "run": "..\\good\\a.bat"}"#);
        put("event-name", r#"{"event": "other", "run": "a.bat"}"#);
        put("kind", r#"{"event": "command", "run": "extension.json"}"#);
        let found = extensions(&dir);
        assert_eq!(found.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["good"]);
        let before = found[0].signature();
        fs::write(dir.join("good").join("a.bat"), "echo replaced").unwrap();
        assert_ne!(before, found[0].signature());
        assert_eq!(safe_value("Ratchet & Clank \"100%\""), "Ratchet  Clank 100");
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn reads_installer_versions() {
        assert_eq!(installer_version(&format!("The Best Game Launcher_0.10.2_x64{}", INSTALLERS[0])), Some([0, 10, 2]));
        assert_eq!(installer_version(&format!("The.Best.Game.Launcher_0.10.2_x64{}", INSTALLERS[0])), Some([0, 10, 2]));
        assert_eq!(installer_version("Other_0.10.2_x64-setup.exe"), None);
        assert!(version("0.10.0") > version("0.9.9"));
    }
}
