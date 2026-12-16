//! Manual shortcuts: programs, files and addresses the user adds.

use crate::connector::{Item, ItemKind, Launch, Source};
use serde::{Deserialize, Serialize};
use crate::program;
use std::path::Path;

const PREFIX: &str = "manual:";

/// Can the file become a shortcut? Windows also opens links.
fn opens(path: &Path) -> bool {
    let link = path.extension().is_some_and(|e| ["lnk", "url"].iter().any(|l| e.eq_ignore_ascii_case(l)));
    program::is_runnable(path) || (cfg!(windows) && link)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shortcut {
    /// Zero for a shortcut not saved yet.
    pub id: i64,
    pub name: String,
    pub kind: ItemKind,
    pub target: String,
    pub args: String,
    pub cwd: String,
    pub admin: bool,
    pub cover: Option<String>,
}

/// Shortcut number in an item id (`manual:3` → 3).
pub fn shortcut_id(item_id: &str) -> Option<i64> {
    item_id.strip_prefix(PREFIX)?.parse().ok()
}

/// Address with a protocol. A single letter is a drive (`C:`), not a protocol.
fn is_uri(target: &str) -> bool {
    target.split_once(':').is_some_and(|(scheme, _)| {
        scheme.len() > 1
            && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme.bytes().all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b))
    })
}

impl Shortcut {
    /// Cleans and checks the fields. The error is a sentence ready for the screen.
    pub fn validated(mut self) -> Result<Self, String> {
        self.name = self.name.trim().into();
        self.args = self.args.trim().into();
        // Windows "Copy as path" adds quotes.
        self.target = self.target.trim().trim_matches('"').into();
        self.cwd = self.cwd.trim().trim_matches('"').into();
        if self.name.is_empty() {
            return Err("Give the shortcut a name".into());
        }
        if self.target.is_empty() {
            return Err("Choose a file or enter an address".into());
        }
        if self.target.to_lowercase().starts_with("www.") {
            self.target = format!("https://{}", self.target);
        }
        if !is_uri(&self.target) {
            let path = Path::new(&self.target);
            let bundle = program::is_app_bundle(path);
            if !path.is_absolute() || !(path.is_file() || bundle) {
                return Err("The file does not exist. Use the full path or an address like https://…".into());
            }
            if !bundle && !opens(path) {
                return Err(if cfg!(windows) { "Use an .exe, .lnk, .bat, .cmd or .url file" } else { "Use a program with permission to run" }.into());
            }
        }
        if !self.cwd.is_empty() && !Path::new(&self.cwd).is_dir() {
            return Err("The working folder does not exist".into());
        }
        Ok(self)
    }

    pub fn to_item(&self) -> Item {
        let path = Path::new(&self.target);
        let is_lnk = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
        // Without a folder set, uses the program's. A .lnk already brings its own.
        let cwd = if !self.cwd.is_empty() {
            Some(self.cwd.clone())
        } else if is_uri(&self.target) || is_lnk {
            None
        } else {
            path.parent().map(|p| p.to_string_lossy().into_owned())
        };
        Item {
            id: format!("{PREFIX}{}", self.id),
            source: Source::Manual,
            kind: self.kind,
            name: self.name.clone(),
            install_dir: None,
            size_bytes: None,
            launch: Launch { target: self.target.clone(), args: self.args.clone(), cwd, admin: self.admin },
            cover: self.cover.clone().filter(|c| Path::new(c).is_file()),
            icon: None,
            console: None,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::fs;

    pub(crate) fn site() -> Shortcut {
        Shortcut {
            id: 0,
            name: " Example ".into(),
            kind: ItemKind::Site,
            target: "www.example.com/?a=1&b=2".into(),
            args: String::new(),
            cwd: String::new(),
            admin: false,
            cover: None,
        }
    }

    #[test]
    fn cleans_addresses() {
        let s = site().validated().unwrap();
        assert_eq!(s.name, "Example");
        assert_eq!(s.target, "https://www.example.com/?a=1&b=2");
        assert_eq!(s.to_item().launch.cwd, None);
    }

    #[test]
    fn checks_files() {
        let dir = std::env::temp_dir().join(format!("clauncher-shortcut-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("Game.EXE");
        let txt = dir.join("note.txt");
        fs::write(&exe, b"").unwrap();
        fs::write(&txt, b"").unwrap();
        #[cfg(not(windows))]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let with = |target: String| Shortcut { target, ..site() }.validated();

        let ok = with(format!("\"{}\"", exe.display())).unwrap();
        assert_eq!(ok.to_item().launch.cwd.as_deref(), dir.to_str());
        assert!(with(txt.display().to_string()).is_err());
        assert!(with(dir.join("missing.exe").display().to_string()).is_err());
        assert!(with("game.exe".into()).is_err());
        assert!(with(" ".into()).is_err());
        assert!(Shortcut { name: " ".into(), ..site() }.validated().is_err());
        assert!(Shortcut { cwd: "/does/not/exist".into(), ..site() }.validated().is_err());
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn item_ids() {
        assert_eq!(shortcut_id("manual:12"), Some(12));
        assert_eq!(shortcut_id("steam:12"), None);
        assert!(!is_uri(r"C:\game.exe"));
        assert!(is_uri("steam://run/1"));
    }
}
