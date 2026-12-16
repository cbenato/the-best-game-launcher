//! Riot connector: reads `Metadata\<product>.<line>\*.product_settings.yaml`.
//! Opens through the Riot Client, with the same arguments as the official shortcuts.

use crate::connector::{Connector, Item, ItemKind, Launch, Source};
use std::fs;
use std::path::{Path, PathBuf};

pub struct RiotConnector {
    /// Riot data folder (contains `Metadata` and `RiotClientInstalls.json`).
    pub data: PathBuf,
}

impl RiotConnector {
    pub fn new(data: impl Into<PathBuf>) -> Self {
        Self { data: data.into() }
    }

    fn client(&self) -> Option<PathBuf> {
        let text = fs::read_to_string(self.data.join("RiotClientInstalls.json")).ok()?;
        let json: serde_json::Value = serde_json::from_str(&text).ok()?;
        ["rc_live", "rc_default"]
            .iter()
            .filter_map(|k| json[k].as_str())
            .map(native)
            .find(|p| p.is_file())
    }
}

/// Riot files use `C:/folder`; Windows expects `C:\folder`.
fn native(path: &str) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(path.replace('/', "\\"))
    } else {
        PathBuf::from(path)
    }
}

/// Value of a top-level key. The file is simple and does not need a YAML reader.
fn top_level<'a>(yaml: &'a str, key: &str) -> Option<&'a str> {
    yaml.lines()
        .find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))
        .map(|v| v.trim().trim_matches('"'))
        .filter(|v| !v.is_empty())
}

fn read_product(dir: &Path, client: &Path) -> Option<Item> {
    let id = dir.file_name()?.to_str()?;
    let (product, patchline) = id.rsplit_once('.')?;
    let safe = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b));
    if !safe(product) || !safe(patchline) {
        return None;
    }
    let yaml = fs::read_to_string(dir.join(format!("{id}.product_settings.yaml"))).ok()?;
    // Riot leaves metadata of games never installed: only counts if the folder exists.
    let install = native(top_level(&yaml, "product_install_full_path")?);
    if !install.is_dir() {
        return None;
    }
    let mut name = top_level(&yaml, "shortcut_name")
        .map(|n| n.trim_end_matches(".lnk").to_string())
        .unwrap_or_else(|| product.replace('_', " "));
    if patchline != "live" && !name.to_lowercase().contains(&patchline.to_lowercase()) {
        name = format!("{name} ({})", patchline.to_uppercase());
    }
    let icon = dir.join(format!("{id}.ico"));
    Some(Item {
        id: format!("riot:{id}"),
        source: Source::Riot,
        kind: ItemKind::Game,
        name,
        install_dir: Some(install.to_string_lossy().into_owned()),
        size_bytes: None,
        launch: Launch {
            target: client.to_string_lossy().into_owned(),
            args: format!("--launch-product={product} --launch-patchline={patchline}"),
            ..Launch::default()
        },
        cover: None,
        icon: icon.is_file().then(|| icon.to_string_lossy().into_owned()),
        console: None,
    })
}

impl Connector for RiotConnector {
    fn source(&self) -> Source {
        Source::Riot
    }

    fn detect(&self) -> Result<Vec<Item>, String> {
        // Without the folder, Riot is not installed: not an error.
        let Ok(entries) = fs::read_dir(self.data.join("Metadata")) else { return Ok(Vec::new()) };
        let dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        let client = self.client();
        let mut items: Vec<Item> = dirs
            .iter()
            .filter_map(|d| read_product(d, client.as_deref().unwrap_or(Path::new(""))))
            .collect();
        if !items.is_empty() && client.is_none() {
            return Err("Riot: games are installed, but the Riot Client was not found".into());
        }
        items.sort_by_key(|i| i.name.to_lowercase());
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_only_installed_products() {
        let base = std::env::temp_dir().join(format!("clauncher-riot-{}", std::process::id()));
        let slash = |p: &Path| p.to_string_lossy().replace('\\', "/");
        let lol = base.join("games").join("League of Legends");
        let client = base.join("RiotClientServices.exe");
        fs::create_dir_all(&lol).unwrap();
        fs::write(&client, b"").unwrap();
        let product = |id: &str, yaml: String| {
            let dir = base.join("Metadata").join(id);
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join(format!("{id}.product_settings.yaml")), yaml).unwrap();
        };
        product("league_of_legends.live", format!(
            "patching_policy: \"manual\"\nproduct_install_full_path: \"{}\"\nsettings:\n    shortcut_name: \"wrong\"\nshortcut_name: \"League of Legends.lnk\"\n",
            slash(&lol)
        ));
        product("league_of_legends.pbe", format!("product_install_full_path: \"{}/not-there\"\n", slash(&base)));
        fs::create_dir_all(base.join("Metadata").join("valorant.live")).unwrap();
        fs::create_dir_all(base.join("Metadata").join("Riot Client")).unwrap();

        let connector = RiotConnector::new(&base);
        assert!(connector.detect().is_err(), "without the Riot Client there is no way to open it");

        fs::write(base.join("RiotClientInstalls.json"), format!("{{\"rc_live\":\"{}\"}}", slash(&client))).unwrap();
        let items = connector.detect().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "riot:league_of_legends.live");
        assert_eq!(items[0].name, "League of Legends");
        assert_eq!(items[0].launch.args, "--launch-product=league_of_legends --launch-patchline=live");
        assert!(Path::new(&items[0].launch.target).is_file());
        fs::remove_dir_all(base).ok();
    }

    #[test]
    fn missing_riot_is_not_an_error() {
        assert_eq!(RiotConnector::new("/does/not/exist").detect(), Ok(Vec::new()));
    }
}
