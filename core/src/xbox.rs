//! Xbox / Microsoft Store connector: reads `MicrosoftGame.config` in the Xbox game folders
//! and in installed packages. Opens through `shell:AppsFolder\<package family>!<application>`.

use crate::connector::{Connector, Item, ItemKind, Launch, Source};
use std::fs;
use std::path::{Path, PathBuf};

/// Microsoft Store package, as Windows registers it.
#[derive(Debug, Clone, Default)]
pub struct Package {
    /// `Name_version_architecture_resource_publisher`.
    pub full_name: String,
    pub name: String,
    pub root: PathBuf,
    /// Ids of the applications inside the package.
    pub apps: Vec<String>,
}

impl Package {
    pub fn identity(&self) -> &str {
        self.full_name.split('_').next().unwrap_or("")
    }

    /// Address Windows uses to open an application of the package.
    pub fn app_target(&self, app: &str) -> Option<String> {
        let (identity, publisher) = (self.identity(), self.full_name.rsplit('_').next()?);
        let safe = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b));
        (self.full_name.contains('_') && safe(identity) && safe(publisher) && safe(app))
            .then(|| format!(r"shell:AppsFolder\{identity}_{publisher}!{app}"))
    }
}

/// Game folders of a drive, from the `.GamingRoot` file at its root.
pub fn gaming_roots(drive: &Path) -> Vec<PathBuf> {
    let Ok(bytes) = fs::read(drive.join(".GamingRoot")) else { return Vec::new() };
    // "RGBX", the count in 4 bytes and the paths in UTF-16, each ending in zero.
    let Some(text) = bytes.strip_prefix(b"RGBX").and_then(|b| b.get(4..)) else { return Vec::new() };
    let units: Vec<u16> = text.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    units
        .split(|u| *u == 0)
        .filter(|p| !p.is_empty())
        .map(|p| drive.join(String::from_utf16_lossy(p).trim_start_matches(['\\', '/'])))
        .collect()
}

pub struct XboxConnector {
    /// Folders like `C:\XboxGames`.
    pub roots: Vec<PathBuf>,
    pub packages: Vec<Package>,
}

/// Attribute of the first element with this name. The file is simple and does not need an XML reader.
fn attribute(xml: &str, element: &str, name: &str) -> Option<String> {
    xml.split('<').find_map(|tag| {
        let rest = tag.strip_prefix(element).filter(|r| r.starts_with(char::is_whitespace))?;
        let rest = &rest[..rest.find('>').unwrap_or(rest.len())];
        let start = rest.find(&format!(" {name}=\"")).or_else(|| rest.find(&format!("\n{name}=\"")))? + name.len() + 3;
        let value = &rest[start..];
        let value = value[..value.find('"')?].trim();
        let value = value.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'");
        Some(value.replace("&amp;", "&")).filter(|v| !v.is_empty())
    })
}

/// Texts like `ms-resource:Name` point inside the package and are no use as a name.
fn readable(name: &str) -> bool {
    !name.is_empty() && !name.starts_with("ms-resource:") && !name.starts_with('@')
}

impl XboxConnector {
    fn read_game(&self, dir: &Path, fallback: &str) -> Option<Item> {
        let xml = fs::read_to_string(dir.join("MicrosoftGame.config")).ok()?;
        let identity = attribute(&xml, "Identity", "Name")?;
        // Without the registered package, the game does not open: the install is incomplete or was undone.
        let package = self.packages.iter().find(|p| p.identity().eq_ignore_ascii_case(&identity))?;
        let app = attribute(&xml, "Executable", "Id").or_else(|| package.apps.first().cloned())?;
        let name = attribute(&xml, "ShellVisuals", "DefaultDisplayName")
            .filter(|n| readable(n))
            .or_else(|| Some(package.name.clone()).filter(|n| readable(n)))
            .unwrap_or_else(|| fallback.to_string());
        let icon = ["Square480x480Logo", "Square150x150Logo", "StoreLogo"]
            .iter()
            .filter_map(|a| attribute(&xml, "ShellVisuals", a))
            .map(|p| dir.join(p))
            .find(|p| p.is_file());
        Some(Item {
            id: format!("xbox:{identity}"),
            source: Source::Xbox,
            kind: ItemKind::Game,
            name,
            install_dir: Some(dir.to_string_lossy().into_owned()),
            size_bytes: None,
            launch: Launch::uri(package.app_target(&app)?),
            cover: None,
            icon: icon.map(|p| p.to_string_lossy().into_owned()),
            console: None,
        })
    }
}

impl Connector for XboxConnector {
    fn source(&self) -> Source {
        Source::Xbox
    }

    fn detect(&self) -> Result<Vec<Item>, String> {
        let folders = self.roots.iter().filter_map(|r| fs::read_dir(r).ok()).flatten().flatten().map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            (e.path().join("Content"), name)
        });
        let packages = self.packages.iter().map(|p| (p.root.clone(), p.identity().to_string()));
        let mut items: Vec<Item> =
            folders.chain(packages).filter_map(|(dir, name)| self.read_game(&dir, &name)).collect();
        // The same game appears in the Xbox folder and in the package.
        items.sort_by(|a, b| a.id.cmp(&b.id));
        items.dedup_by(|a, b| a.id == b.id);
        items.sort_by_key(|i| i.name.to_lowercase());
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Game configVersion="1">
  <Identity Name="Studio.Game" Publisher="CN=Studio" Version="1.0.0.0"/>
  <ExecutableList>
    <Executable Name="game.exe" Id="Game" TargetDeviceFamily="PC"/>
  </ExecutableList>
  <ShellVisuals DefaultDisplayName="Game &amp; Co" StoreLogo="logo.png" Description="x"/>
</Game>"#;

    fn package() -> Package {
        Package { full_name: "Studio.Game_1.0.0.0_x64__8wekyb3d8bbwe".into(), name: "Game".into(), ..Package::default() }
    }

    #[test]
    fn reads_game_once() {
        let drive = std::env::temp_dir().join(format!("clauncher-xbox-{}", std::process::id()));
        let content = drive.join("XboxGames").join("Game").join("Content");
        fs::create_dir_all(&content).unwrap();
        fs::create_dir_all(drive.join("XboxGames").join("GameSave")).unwrap();
        fs::write(content.join("MicrosoftGame.config"), CONFIG).unwrap();
        fs::write(content.join("logo.png"), b"").unwrap();
        let mut root = b"RGBX\x01\0\0\0".to_vec();
        root.extend("XboxGames\0".encode_utf16().flat_map(u16::to_le_bytes));
        fs::write(drive.join(".GamingRoot"), root).unwrap();

        let roots = gaming_roots(&drive);
        assert_eq!(roots, [drive.join("XboxGames")]);
        let found = XboxConnector {
            roots: roots.clone(),
            packages: vec![Package { root: content.clone(), ..package() }],
        }
        .detect()
        .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, "xbox:Studio.Game");
        assert_eq!(found[0].name, "Game & Co");
        assert_eq!(found[0].launch.target, r"shell:AppsFolder\Studio.Game_8wekyb3d8bbwe!Game");
        assert!(found[0].icon.as_ref().unwrap().ends_with("logo.png"));
        assert!(XboxConnector { roots, packages: vec![] }.detect().unwrap().is_empty(), "without a package, it does not open");
        fs::remove_dir_all(drive).ok();
    }

    #[test]
    fn app_target_only_accepts_plain_ids() {
        assert!(package().app_target("App").is_some());
        assert!(package().app_target(r"..\App").is_none());
        assert!(package().app_target("").is_none());
        assert!(Package::default().app_target("App").is_none());
    }
}
