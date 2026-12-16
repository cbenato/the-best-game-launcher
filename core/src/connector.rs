use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Steam,
    Epic,
    Riot,
    Xbox,
    Manual,
    Emulator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    Game,
    App,
    Site,
}

/// How to open an item. Never goes to the interface: it only asks by id.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Launch {
    /// File (.exe, .lnk, .bat) or address, e.g. `steam://rungameid/570`.
    pub target: String,
    pub args: String,
    pub cwd: Option<String>,
    /// Run as administrator.
    pub admin: bool,
}

impl Launch {
    pub fn uri(target: String) -> Self {
        Self { target, ..Self::default() }
    }
}

/// Item detected by a connector. What the user edits lives in another
/// structure (item_override), so a rescan does not undo edits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// Stable identifier per store, e.g. `steam:570`.
    pub id: String,
    pub source: Source,
    pub kind: ItemKind,
    pub name: String,
    pub install_dir: Option<String>,
    pub size_bytes: Option<u64>,
    #[serde(skip)]
    pub launch: Launch,
    /// Absolute path of the vertical cover on disk, when the store has one cached.
    pub cover: Option<String>,
    /// Icon used in place of the cover when there is none.
    pub icon: Option<String>,
    /// Console name, for emulator games.
    pub console: Option<String>,
}

pub trait Connector {
    fn source(&self) -> Source;
    /// Returns the installed items. Errors stay within this connector.
    fn detect(&self) -> Result<Vec<Item>, String>;
}
