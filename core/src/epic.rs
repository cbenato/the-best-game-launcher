//! Epic connector: reads the `Data\Manifests\*.item` manifests (JSON).
//! Opens through the Epic launcher's protocol.

use crate::connector::{Connector, Item, ItemKind, Launch, Source};
use serde::Deserialize;
use std::fs;
use std::path::PathBuf;

pub struct EpicConnector {
    /// Folder with the `.item` files.
    pub manifests: PathBuf,
}

impl EpicConnector {
    pub fn new(manifests: impl Into<PathBuf>) -> Self {
        Self { manifests: manifests.into() }
    }
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct Manifest {
    app_name: String,
    display_name: String,
    catalog_namespace: String,
    catalog_item_id: String,
    install_location: String,
    install_size: u64,
    app_categories: Vec<String>,
    main_game_app_name: String,
    #[serde(rename = "bIsIncompleteInstall")]
    incomplete: bool,
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn parse_manifest(text: &str) -> Option<Item> {
    let m: Manifest = serde_json::from_str(text).ok()?;
    let is_game = m.app_categories.is_empty() || m.app_categories.iter().any(|c| c == "games");
    let is_addon = !m.main_game_app_name.is_empty() && m.main_game_app_name != m.app_name;
    if m.app_name.is_empty() || m.display_name.is_empty() || m.incomplete || !is_game || is_addon {
        return None;
    }
    // Same format as the shortcuts Epic creates; old manifests only have the AppName.
    let app = if m.catalog_namespace.is_empty() || m.catalog_item_id.is_empty() {
        encode(&m.app_name)
    } else {
        encode(&format!("{}:{}:{}", m.catalog_namespace, m.catalog_item_id, m.app_name))
    };
    Some(Item {
        id: format!("epic:{}", m.app_name),
        source: Source::Epic,
        kind: ItemKind::Game,
        name: m.display_name,
        install_dir: Some(m.install_location).filter(|s| !s.is_empty()),
        size_bytes: Some(m.install_size).filter(|s| *s > 0),
        launch: Launch::uri(format!("com.epicgames.launcher://apps/{app}?action=launch&silent=true")),
        cover: None,
        icon: None,
        console: None,
    })
}

impl Connector for EpicConnector {
    fn source(&self) -> Source {
        Source::Epic
    }

    fn detect(&self) -> Result<Vec<Item>, String> {
        // Without the folder, no Epic game was installed: not an error.
        let Ok(entries) = fs::read_dir(&self.manifests) else { return Ok(Vec::new()) };
        let mut items: Vec<Item> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "item"))
            .filter_map(|p| parse_manifest(&fs::read_to_string(p).ok()?))
            .collect();
        items.sort_by_key(|i| i.name.to_lowercase());
        items.dedup_by(|a, b| a.id == b.id);
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME: &str = r#"{
        "FormatVersion": 0, "bIsIncompleteInstall": false, "bIsApplication": true,
        "AppName": "Sugar", "DisplayName": "Rocket League®", "CatalogNamespace": "9773aa1aa54f4f7b80e44bef04986cea",
        "CatalogItemId": "530145df28a24424923f5828cc9031a1", "InstallLocation": "D:\\Epic\\rocketleague",
        "InstallSize": 24000000000, "AppCategories": ["public", "games", "applications"], "MainGameAppName": "Sugar"
    }"#;

    #[test]
    fn parses_game() {
        let item = parse_manifest(GAME).unwrap();
        assert_eq!(item.id, "epic:Sugar");
        assert_eq!(item.name, "Rocket League®");
        assert_eq!(item.size_bytes, Some(24_000_000_000));
        assert_eq!(
            item.launch.target,
            "com.epicgames.launcher://apps/9773aa1aa54f4f7b80e44bef04986cea%3A530145df28a24424923f5828cc9031a1%3ASugar?action=launch&silent=true"
        );
    }

    #[test]
    fn old_manifest_uses_app_name_only() {
        let item = parse_manifest(r#"{"AppName":"Fortnite","DisplayName":"Fortnite"}"#).unwrap();
        assert_eq!(item.launch.target, "com.epicgames.launcher://apps/Fortnite?action=launch&silent=true");
    }

    #[test]
    fn skips_addons_engines_and_incomplete() {
        assert!(parse_manifest(&GAME.replace("\"MainGameAppName\": \"Sugar\"", "\"MainGameAppName\": \"Other\"")).is_none());
        assert!(parse_manifest(&GAME.replace("\"games\"", "\"engines\"")).is_none());
        assert!(parse_manifest(&GAME.replace("\"bIsIncompleteInstall\": false", "\"bIsIncompleteInstall\": true")).is_none());
        assert!(parse_manifest("{broken").is_none());
    }

    #[test]
    fn reads_manifest_folder() {
        let dir = std::env::temp_dir().join(format!("clauncher-epic-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.item"), GAME).unwrap();
        fs::write(dir.join("b.item"), "{broken").unwrap();
        fs::write(dir.join("c.txt"), GAME).unwrap();
        assert_eq!(EpicConnector::new(&dir).detect().unwrap().len(), 1);
        fs::remove_dir_all(dir).ok();
        assert_eq!(EpicConnector::new("/does/not/exist").detect(), Ok(Vec::new()));
    }
}
