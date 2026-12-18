//! Core of The Best Game Launcher: item model and store connectors.
//! Each store is an independent connector; one failing does not affect the others.

pub mod account;
pub mod achievements;
pub mod backup;
pub mod boxart;
pub mod connector;
pub mod db;
pub mod discover;
pub mod emulators;
pub mod epic;
pub mod beat;
pub mod igdb;
pub mod iptv;
pub mod pack;
pub mod wish;
pub mod info;
pub mod playtime;
pub mod program;
mod pt;
pub mod riot;
pub mod sgdb;
pub mod shortcut;
pub mod steam;
pub mod streaming;
pub mod trailer;
pub mod vdf;
pub mod xbox;

pub use connector::{Connector, Item, ItemKind, Launch, Source};
