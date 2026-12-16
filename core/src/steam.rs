//! Steam connector: reads `libraryfolders.vdf` and `appmanifest_*.acf`.
//! Opens through `steam://rungameid/<appid>`.

use crate::connector::{Connector, Item, ItemKind, Launch, Source};
use crate::vdf;
use std::fs;
use std::path::{Path, PathBuf};

/// Tools and redistributables that are not games.
const IGNORED_APPIDS: &[&str] = &["228980", "250820", "1493710"];
const IGNORED_NAME_PARTS: &[&str] = &["Steamworks Common", "Proton", "Steam Linux Runtime", "SteamVR"];

/// Vertical cover names in the Steam cache, in order of preference.
const COVER_NAMES: &[&str] = &["library_600x900.jpg", "library_capsule.jpg"];

/// Folder where the Steam client keeps the library images.
pub fn library_cache_dir(root: &Path) -> PathBuf {
    root.join("appcache").join("librarycache")
}

/// Cached vertical cover: `<appid>/<name>`, `<appid>/<hash>/<name>` or, in
/// old Steam versions, `<appid>_<name>` right at the root of the cache.
pub fn find_cover(root: &Path, appid: &str) -> Option<PathBuf> {
    find_image(root, appid, COVER_NAMES)
}

/// The first of the images with these names in the Steam cache.
pub fn find_image(root: &Path, appid: &str, names: &[&str]) -> Option<PathBuf> {
    let cache = library_cache_dir(root);
    let dir = cache.join(appid);
    // The subfolder name is not predictable; if there are several, the most recent counts.
    let mut subdirs: Vec<_> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| (e.metadata().and_then(|m| m.modified()).ok(), e.path()))
        .collect();
    subdirs.sort_by(|a, b| b.cmp(a));

    names.iter().find_map(|name| {
        std::iter::once(dir.join(name))
            .chain(subdirs.iter().map(|(_, d)| d.join(name)))
            .chain(std::iter::once(cache.join(format!("{appid}_{name}"))))
            .find(|p| p.is_file())
    })
}

/// "Non-Steam" shortcut registered in Steam.
#[derive(Debug, Clone, PartialEq)]
pub struct ForeignShortcut {
    pub name: String,
    pub target: String,
    pub args: String,
    pub cwd: String,
}

/// Reads the shortcuts of every account that has signed in on this PC.
pub fn foreign_shortcuts(root: &Path) -> Vec<ForeignShortcut> {
    let users = fs::read_dir(root.join("userdata")).into_iter().flatten().flatten();
    users
        .filter_map(|u| fs::read(u.path().join("config").join("shortcuts.vdf")).ok())
        .filter_map(|bytes| vdf::parse_binary(&bytes))
        .flat_map(|v| v.get("shortcuts").and_then(|s| s.as_map()).map(|m| m.values().cloned().collect()).unwrap_or_else(Vec::new))
        .filter_map(|s| {
            let text = |key: &str| s.get(key).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            let unquoted = |key: &str| text(key).trim_matches('"').to_string();
            Some(ForeignShortcut {
                name: Some(text("AppName")).filter(|n| !n.is_empty())?,
                target: Some(unquoted("Exe")).filter(|t| !t.is_empty())?,
                args: text("LaunchOptions"),
                cwd: unquoted("StartDir"),
            })
        })
        .collect()
}

pub struct SteamConnector {
    /// Steam install folder (contains `steamapps`).
    pub root: PathBuf,
}

impl SteamConnector {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// All declared libraries (`steamapps`), including other disks.
    pub fn library_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = vec![self.root.join("steamapps")];
        let file = self.root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(text) = fs::read_to_string(file) {
            if let Ok(v) = vdf::parse(&text) {
                if let Some(folders) = v.get("libraryfolders").and_then(|f| f.as_map()) {
                    for entry in folders.values() {
                        if let Some(p) = entry.get("path").and_then(|p| p.as_str()) {
                            let d = Path::new(p).join("steamapps");
                            if !dirs.contains(&d) {
                                dirs.push(d);
                            }
                        }
                    }
                }
            }
        }
        dirs
    }
}

pub fn parse_manifest(text: &str, lib: &Path) -> Option<Item> {
    let v = vdf::parse(text).ok()?;
    let st = v.get("AppState")?;
    let appid = st.get("appid")?.as_str()?.to_string();
    let name = st.get("name")?.as_str()?.to_string();
    if IGNORED_APPIDS.contains(&appid.as_str())
        || IGNORED_NAME_PARTS.iter().any(|p| name.contains(p))
    {
        return None;
    }
    let dir = st.get("installdir").and_then(|d| d.as_str()).map(|d| {
        lib.join("common").join(d).to_string_lossy().into_owned()
    });
    let size = st.get("SizeOnDisk").and_then(|s| s.as_str()).and_then(|s| s.parse().ok());
    Some(Item {
        id: format!("steam:{appid}"),
        source: Source::Steam,
        kind: ItemKind::Game,
        name,
        install_dir: dir,
        size_bytes: size,
        launch: Launch::uri(format!("steam://rungameid/{appid}")),
        cover: None,
        icon: None,
        console: None,
    })
}

impl Connector for SteamConnector {
    fn source(&self) -> Source {
        Source::Steam
    }

    fn detect(&self) -> Result<Vec<Item>, String> {
        if !self.root.join("steamapps").is_dir() {
            return Err(format!("Steam was not found in {}", self.root.display()));
        }
        let mut items = Vec::new();
        for lib in self.library_dirs() {
            let Ok(read) = fs::read_dir(&lib) else { continue };
            for entry in read.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with("appmanifest_") && name.ends_with(".acf") {
                    if let Ok(text) = fs::read_to_string(entry.path()) {
                        if let Some(mut item) = parse_manifest(&text, &lib) {
                            item.cover = item
                                .id
                                .strip_prefix("steam:")
                                .and_then(|appid| find_cover(&self.root, appid))
                                .map(|p| p.to_string_lossy().into_owned());
                            items.push(item);
                        }
                    }
                }
            }
        }
        items.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_foreign_shortcuts() {
        let root = std::env::temp_dir().join(format!("clauncher-non-steam-{}", std::process::id()));
        let dir = root.join("userdata").join("1").join("config");
        fs::create_dir_all(&dir).unwrap();
        let mut file = b"\x00shortcuts\x00\x000\x00\x02appid\x00\x01\x02\x03\x04".to_vec();
        file.extend(b"\x01AppName\x00My Game\x00\x01Exe\x00\"C:\\a\\b.exe\"\x00\x01StartDir\x00\"C:\\a\"\x00\x01LaunchOptions\x00-x\x00\x08\x08\x08");
        fs::write(dir.join("shortcuts.vdf"), &file).unwrap();
        assert_eq!(
            foreign_shortcuts(&root),
            [ForeignShortcut { name: "My Game".into(), target: r"C:\a\b.exe".into(), args: "-x".into(), cwd: r"C:\a".into() }]
        );
        // A file cut in half is ignored.
        fs::write(dir.join("shortcuts.vdf"), &file[..40]).unwrap();
        assert!(foreign_shortcuts(&root).is_empty());
        fs::remove_dir_all(root).ok();
    }

    const GAME: &str = "\"AppState\"\n{\n\"appid\" \"570\"\n\"name\" \"Dota 2\"\n\"installdir\" \"dota 2 beta\"\n\"SizeOnDisk\" \"123456\"\n}";
    const TOOL: &str = "\"AppState\"\n{\n\"appid\" \"228980\"\n\"name\" \"Steamworks Common Redistributables\"\n\"installdir\" \"Steamworks Shared\"\n}";

    #[test]
    fn parses_game_manifest() {
        let item = parse_manifest(GAME, Path::new("/lib/steamapps")).unwrap();
        assert_eq!(item.id, "steam:570");
        assert_eq!(item.launch.target, "steam://rungameid/570");
        assert_eq!(item.size_bytes, Some(123456));
    }

    #[test]
    fn ignores_tools() {
        assert!(parse_manifest(TOOL, Path::new("/lib/steamapps")).is_none());
    }

    #[test]
    fn detects_from_disk_across_libraries() {
        let base = std::env::temp_dir().join(format!("clauncher-steam-{}", std::process::id()));
        let second = base.join("disk2");
        let root = base.join("Steam");
        fs::create_dir_all(root.join("steamapps")).unwrap();
        fs::create_dir_all(second.join("steamapps")).unwrap();
        fs::write(
            root.join("steamapps/libraryfolders.vdf"),
            format!("\"libraryfolders\"\n{{\n\"0\"\n{{\n\"path\" \"{}\"\n}}\n\"1\"\n{{\n\"path\" \"{}\"\n}}\n}}", root.display(), second.display()),
        ).unwrap();
        fs::write(root.join("steamapps/appmanifest_570.acf"), GAME).unwrap();
        fs::write(second.join("steamapps/appmanifest_228980.acf"), TOOL).unwrap();
        let items = SteamConnector::new(&root).detect().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "Dota 2");
        fs::remove_dir_all(base).ok();
    }

    #[test]
    fn finds_cover_in_every_cache_layout() {
        let root = std::env::temp_dir().join(format!("clauncher-covers-{}", std::process::id()));
        let cache = library_cache_dir(&root);
        let files = [
            cache.join("1").join("library_600x900.jpg"),
            cache.join("2").join("abc123").join("library_600x900.jpg"),
            cache.join("3").join("def456").join("library_capsule.jpg"),
            cache.join("4_library_600x900.jpg"),
        ];
        for f in &files {
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, b"jpg").unwrap();
        }
        // Only a horizontal image: not usable as a cover.
        fs::create_dir_all(cache.join("5")).unwrap();
        fs::write(cache.join("5").join("header.jpg"), b"jpg").unwrap();

        for (i, f) in files.iter().enumerate() {
            assert_eq!(find_cover(&root, &(i + 1).to_string()).as_ref(), Some(f));
        }
        assert_eq!(find_cover(&root, "5"), None);
        assert_eq!(find_cover(&root, "6"), None);

        // detect() fills in the item's cover.
        fs::create_dir_all(root.join("steamapps")).unwrap();
        fs::write(root.join("steamapps/appmanifest_570.acf"), GAME).unwrap();
        let cover = cache.join("570").join("library_600x900.jpg");
        fs::create_dir_all(cover.parent().unwrap()).unwrap();
        fs::write(&cover, b"jpg").unwrap();
        let items = SteamConnector::new(&root).detect().unwrap();
        assert_eq!(items[0].cover.as_deref(), cover.to_str());
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn missing_steam_is_an_error_not_a_panic() {
        assert!(SteamConnector::new("/does/not/exist").detect().is_err());
    }
}
