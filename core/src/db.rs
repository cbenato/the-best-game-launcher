//! User data in SQLite. Kept apart from what is detected in stores,
//! so a rescan never undoes a choice.

use crate::wish::Wish;
use crate::connector::{Item, ItemKind, Source};
use crate::emulators::{ConsoleFolder, CustomConsole, Profile, Rom, Scan};
use crate::info::GameInfo;
use crate::shortcut::Shortcut;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// One entry per database version. Never change a published one: add another.
const MIGRATIONS: &[&str] = &[
    "CREATE TABLE item_override (
        item_id TEXT PRIMARY KEY,
        hidden  INTEGER NOT NULL DEFAULT 0
    ) STRICT;",
    // AUTOINCREMENT: a deleted id does not come back, so it does not inherit another shortcut's "hidden" flag.
    "CREATE TABLE shortcut (
        id     INTEGER PRIMARY KEY AUTOINCREMENT,
        name   TEXT NOT NULL,
        kind   TEXT NOT NULL CHECK (kind IN ('game', 'app', 'site')),
        target TEXT NOT NULL,
        args   TEXT NOT NULL,
        cwd    TEXT NOT NULL,
        admin  INTEGER NOT NULL,
        cover  TEXT
    ) STRICT;",
    // Found games and emulators are stored: opening the app does not wait for the scan.
    "CREATE TABLE emulator_folder (path TEXT PRIMARY KEY) STRICT;
    CREATE TABLE emulator (path TEXT PRIMARY KEY) STRICT;
    CREATE TABLE rom (
        id      TEXT PRIMARY KEY,
        console TEXT NOT NULL,
        name    TEXT NOT NULL,
        path    TEXT NOT NULL
    ) STRICT;
    CREATE TABLE console_profile (
        console  TEXT PRIMARY KEY,
        emulator TEXT,
        args     TEXT
    ) STRICT;",
    // Edits, favorites and collections, play time and stored details.
    "ALTER TABLE item_override ADD COLUMN favorite INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE item_override ADD COLUMN name TEXT;
    ALTER TABLE item_override ADD COLUMN cover TEXT;
    CREATE TABLE collection (
        id   INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL UNIQUE COLLATE NOCASE
    ) STRICT;
    CREATE TABLE collection_item (
        collection INTEGER NOT NULL,
        item_id    TEXT NOT NULL,
        PRIMARY KEY (collection, item_id)
    ) STRICT;
    CREATE TABLE session (
        id      INTEGER PRIMARY KEY,
        item_id TEXT NOT NULL,
        started INTEGER NOT NULL,
        seconds INTEGER NOT NULL DEFAULT 0
    ) STRICT;
    CREATE INDEX session_item ON session (item_id, started);
    CREATE TABLE game_info (
        item_id TEXT PRIMARY KEY,
        name    TEXT NOT NULL,
        json    TEXT NOT NULL,
        fetched INTEGER NOT NULL
    ) STRICT;
    CREATE TABLE setting (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;",
    // Game status and the date it was beaten.
    "ALTER TABLE item_override ADD COLUMN status TEXT;
    ALTER TABLE item_override ADD COLUMN finished INTEGER;",
    // Last store scan, duplicate games, the user's consoles,
    // notes, diary, time to beat and programs before and after the game.
    "CREATE TABLE detected (
        item_id   TEXT PRIMARY KEY,
        source    TEXT NOT NULL,
        json      TEXT NOT NULL,
        available INTEGER NOT NULL
    ) STRICT;
    CREATE TABLE item_link (item_id TEXT PRIMARY KEY, main_id TEXT NOT NULL) STRICT;
    CREATE TABLE console_folder (
        console TEXT NOT NULL,
        path    TEXT NOT NULL,
        PRIMARY KEY (console, path)
    ) STRICT;
    CREATE TABLE custom_console (id TEXT PRIMARY KEY, json TEXT NOT NULL) STRICT;
    CREATE TABLE item_extra (
        item_id  TEXT PRIMARY KEY,
        note     TEXT NOT NULL DEFAULT '',
        estimate INTEGER,
        before   TEXT,
        after    TEXT
    ) STRICT;
    CREATE TABLE diary (
        id      INTEGER PRIMARY KEY,
        item_id TEXT NOT NULL,
        at      INTEGER NOT NULL,
        text    TEXT NOT NULL
    ) STRICT;",
    // 7: account games that are not installed.
    "CREATE TABLE owned (item_id TEXT PRIMARY KEY, json TEXT NOT NULL) STRICT;",
    // 8: when each item joined the library, and the person's badges and fields.
    "CREATE TABLE added (item_id TEXT PRIMARY KEY, at INTEGER NOT NULL) STRICT;
    CREATE TABLE item_mark (item_id TEXT PRIMARY KEY, json TEXT NOT NULL) STRICT;",
    // 9: PDF manual of each game and wishlist.
    "CREATE TABLE manual (item_id TEXT PRIMARY KEY, path TEXT NOT NULL) STRICT;
    CREATE TABLE wish (appid INTEGER PRIMARY KEY, json TEXT NOT NULL) STRICT;",
    // 10: How Long To Beat times kept between visits.
    "CREATE TABLE time_to_beat (item_id TEXT PRIMARY KEY, json TEXT NOT NULL) STRICT;",
];

/// What How Long To Beat says about an item, and when it was asked.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TimeToBeat {
    /// `None` when the site has no matching game.
    pub game: Option<crate::beat::Game>,
    /// The person chose the game (or said it is not on the site): never guessed again.
    pub chosen: bool,
    /// Seconds since 1970.
    pub checked: i64,
}

/// Cover badge and fields created by the person.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mark {
    pub badge: String,
    /// Badge color, like `#3b4cff`.
    pub color: String,
    pub fields: Vec<(String, String)>,
}

impl Mark {
    const FIELDS: usize = 12;

    fn cleaned(&self) -> Self {
        let cut = |s: &str, n: usize| s.trim().chars().take(n).collect::<String>();
        let badge = cut(&self.badge, 24);
        let hex = self.color.len() == 7 && self.color.starts_with('#') && self.color[1..].bytes().all(|b| b.is_ascii_hexdigit());
        Self {
            color: if hex && !badge.is_empty() { self.color.clone() } else { String::new() },
            badge,
            fields: self
                .fields
                .iter()
                .map(|(k, v)| (cut(k, 40), cut(v, 200)))
                .filter(|(k, v)| !k.is_empty() && !v.is_empty())
                .take(Self::FIELDS)
                .collect(),
        }
    }
}

/// Where the game stands, chosen by the user.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Backlog,
    Playing,
    Beaten,
    Dropped,
}

impl Status {
    const ALL: [(Self, &'static str); 4] =
        [(Self::Backlog, "backlog"), (Self::Playing, "playing"), (Self::Beaten, "beaten"), (Self::Dropped, "dropped")];

    fn name(self) -> &'static str {
        Self::ALL.iter().find(|(s, _)| *s == self).map_or("", |(_, n)| n)
    }

    fn parse(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, n)| *n == name).map(|(s, _)| *s)
    }
}

/// What the user changed in an item.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Override {
    pub hidden: bool,
    pub favorite: bool,
    pub name: Option<String>,
    pub cover: Option<String>,
    pub status: Option<Status>,
    /// When it was beaten, in seconds since 1970.
    pub finished: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Extra {
    pub note: String,
    /// Time to beat, in minutes, entered by the user.
    pub estimate: Option<i64>,
    /// Programs chosen by the user to run before and after the game.
    pub before: Option<String>,
    pub after: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DiaryEntry {
    pub id: i64,
    pub at: i64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Facts {
    pub genres: Vec<String>,
    pub developers: Vec<String>,
    pub year: Option<i32>,
}

/// Usage of an item, summed over all sessions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Usage {
    /// Seconds since 1970.
    pub last: i64,
    pub seconds: i64,
    pub sessions: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Collection {
    pub id: i64,
    pub name: String,
    pub items: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub id: i64,
    pub item_id: String,
    pub started: i64,
    pub seconds: i64,
}

fn db_err(e: rusqlite::Error) -> String {
    format!("Database: {e}")
}

fn kind_name(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Game => "game",
        ItemKind::App => "app",
        ItemKind::Site => "site",
    }
}

fn source_name(source: Source) -> String {
    format!("{source:?}").to_lowercase()
}

fn read_shortcut(r: &Row) -> rusqlite::Result<Shortcut> {
    Ok(Shortcut {
        id: r.get("id")?,
        name: r.get("name")?,
        kind: match r.get::<_, String>("kind")?.as_str() {
            "app" => ItemKind::App,
            "site" => ItemKind::Site,
            _ => ItemKind::Game,
        },
        target: r.get("target")?,
        args: r.get("args")?,
        cwd: r.get("cwd")?,
        admin: r.get("admin")?,
        cover: r.get("cover")?,
    })
}

pub struct Db {
    conn: Connection,
}

impl Db {
    pub fn open(path: &Path) -> Result<Self, String> {
        Self::open_with(path, MIGRATIONS)
    }

    fn open_with(path: &Path, migrations: &[&str]) -> Result<Self, String> {
        let err = |e: &dyn std::fmt::Display| format!("Database: {e}");
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| err(&e))?;
        }
        let mut conn = Connection::open(path).map_err(|e| err(&e))?;
        let version: usize = conn
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .map_err(|e| err(&e))? as usize;
        if version > migrations.len() {
            return Err("Database: created by a newer version of the launcher".into());
        }
        for (i, sql) in migrations.iter().enumerate().skip(version) {
            // Copy before each migration. An empty database has nothing to keep.
            if i > 0 {
                let backup = path.with_extension(format!("v{i}.bak"));
                fs::remove_file(&backup).ok();
                conn.execute("VACUUM INTO ?1", [backup.to_string_lossy()]).map_err(|e| err(&e))?;
            }
            let tx = conn.transaction().map_err(|e| err(&e))?;
            tx.execute_batch(sql).map_err(|e| err(&e))?;
            tx.execute_batch(&format!("PRAGMA user_version = {}", i + 1)).map_err(|e| err(&e))?;
            tx.commit().map_err(|e| err(&e))?;
        }
        Ok(Self { conn })
    }

    pub fn set_hidden(&self, item_id: &str, hidden: bool) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO item_override (item_id, hidden) VALUES (?1, ?2)
                 ON CONFLICT (item_id) DO UPDATE SET hidden = excluded.hidden",
                params![item_id, hidden],
            )
            .map(|_| ())
            .map_err(|e| format!("Database: {e}"))
    }

    pub fn shortcuts(&self) -> Result<Vec<Shortcut>, String> {
        let read = || -> rusqlite::Result<Vec<Shortcut>> {
            self.conn
                .prepare("SELECT * FROM shortcut ORDER BY name COLLATE NOCASE")?
                .query_map([], read_shortcut)?
                .collect()
        };
        read().map_err(db_err)
    }

    /// Creates (id zero) or updates, and returns the id.
    pub fn save_shortcut(&self, s: &Shortcut) -> Result<i64, String> {
        let kind = kind_name(s.kind);
        if s.id == 0 {
            self.conn
                .execute(
                    "INSERT INTO shortcut (name, kind, target, args, cwd, admin, cover)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![s.name, kind, s.target, s.args, s.cwd, s.admin, s.cover],
                )
                .map_err(db_err)?;
            return Ok(self.conn.last_insert_rowid());
        }
        let changed = self
            .conn
            .execute(
                "UPDATE shortcut SET name = ?1, kind = ?2, target = ?3, args = ?4, cwd = ?5, admin = ?6, cover = ?7
                 WHERE id = ?8",
                params![s.name, kind, s.target, s.args, s.cwd, s.admin, s.cover, s.id],
            )
            .map_err(db_err)?;
        if changed == 0 { Err("This shortcut no longer exists".into()) } else { Ok(s.id) }
    }

    pub fn delete_shortcut(&self, id: i64) -> Result<(), String> {
        self.conn.execute("DELETE FROM shortcut WHERE id = ?1", [id]).map(|_| ()).map_err(db_err)
    }

    fn paths(&self, sql: &str) -> Result<Vec<PathBuf>, String> {
        let read = || -> rusqlite::Result<Vec<PathBuf>> {
            self.conn.prepare(sql)?.query_map([], |r| r.get::<_, String>(0).map(PathBuf::from))?.collect()
        };
        read().map_err(db_err)
    }

    pub fn emulator_folders(&self) -> Result<Vec<PathBuf>, String> {
        self.paths("SELECT path FROM emulator_folder ORDER BY path")
    }

    pub fn add_emulator_folder(&self, path: &str) -> Result<(), String> {
        self.conn
            .execute("INSERT OR IGNORE INTO emulator_folder (path) VALUES (?1)", [path])
            .map(|_| ())
            .map_err(db_err)
    }

    pub fn remove_emulator_folder(&self, path: &str) -> Result<(), String> {
        self.conn.execute("DELETE FROM emulator_folder WHERE path = ?1", [path]).map(|_| ()).map_err(db_err)
    }

    pub fn emulators(&self) -> Result<Vec<PathBuf>, String> {
        self.paths("SELECT path FROM emulator ORDER BY path")
    }

    pub fn roms(&self) -> Result<Vec<Rom>, String> {
        let read = || -> rusqlite::Result<Vec<Rom>> {
            self.conn
                .prepare("SELECT id, console, name, path FROM rom ORDER BY name COLLATE NOCASE")?
                .query_map([], |r| {
                    Ok(Rom { id: r.get(0)?, console: r.get(1)?, name: r.get(2)?, path: r.get(3)? })
                })?
                .collect()
        };
        read().map_err(db_err)
    }

    /// Replaces the previous scan result, all or nothing.
    pub fn replace_scan(&self, scan: &Scan) -> Result<(), String> {
        let write = || -> rusqlite::Result<()> {
            let tx = self.conn.unchecked_transaction()?;
            tx.execute_batch("DELETE FROM emulator; DELETE FROM rom;")?;
            for e in &scan.emulators {
                tx.execute("INSERT INTO emulator (path) VALUES (?1)", [e.to_string_lossy()])?;
            }
            for r in &scan.roms {
                tx.execute(
                    "INSERT INTO rom (id, console, name, path) VALUES (?1, ?2, ?3, ?4)",
                    params![r.id, r.console, r.name, r.path],
                )?;
            }
            tx.commit()
        };
        write().map_err(db_err)
    }

    pub fn profiles(&self) -> Result<HashMap<String, Profile>, String> {
        let read = || -> rusqlite::Result<HashMap<String, Profile>> {
            self.conn
                .prepare("SELECT console, emulator, args FROM console_profile")?
                .query_map([], |r| Ok((r.get(0)?, Profile { emulator: r.get(1)?, args: r.get(2)? })))?
                .collect()
        };
        read().map_err(db_err)
    }

    pub fn set_profile(&self, console: &str, p: &Profile) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO console_profile (console, emulator, args) VALUES (?1, ?2, ?3)
                 ON CONFLICT (console) DO UPDATE SET emulator = excluded.emulator, args = excluded.args",
                params![console, p.emulator, p.args],
            )
            .map(|_| ())
            .map_err(db_err)
    }

    /// Stores what a store has now. What disappeared stays as not installed.
    pub fn save_detected(&self, source: Source, items: &[Item]) -> Result<(), String> {
        let source = source_name(source);
        let write = || -> rusqlite::Result<()> {
            let tx = self.conn.unchecked_transaction()?;
            tx.execute("UPDATE detected SET available = 0 WHERE source = ?1", [&source])?;
            for item in items {
                tx.execute(
                    "INSERT INTO detected (item_id, source, json, available) VALUES (?1, ?2, ?3, 1)
                     ON CONFLICT (item_id) DO UPDATE SET json = excluded.json, available = 1",
                    params![item.id, source, serde_json::to_string(item).unwrap_or_default()],
                )?;
            }
            tx.commit()
        };
        write().map_err(db_err)
    }

    /// What the stores had in the last scan, and whether it is still installed.
    pub fn detected(&self) -> Result<Vec<(Item, bool)>, String> {
        let rows: Vec<(String, bool)> = self.rows("SELECT json, available FROM detected", |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.into_iter().filter_map(|(json, on)| Some((serde_json::from_str(&json).ok()?, on))).collect())
    }

    /// Replaces the account's game list.
    pub fn set_owned(&self, items: &[Item]) -> Result<(), String> {
        let write = || -> rusqlite::Result<()> {
            let tx = self.conn.unchecked_transaction()?;
            tx.execute("DELETE FROM owned", [])?;
            for item in items {
                let json = serde_json::to_string(item).unwrap_or_default();
                tx.execute("INSERT OR REPLACE INTO owned (item_id, json) VALUES (?1, ?2)", [&item.id, &json])?;
            }
            tx.commit()
        };
        write().map_err(db_err)
    }

    /// Account games, installed or not.
    pub fn owned(&self) -> Result<Vec<Item>, String> {
        let rows: Vec<String> = self.rows("SELECT json FROM owned", |r| r.get(0))?;
        Ok(rows.iter().filter_map(|json| serde_json::from_str(json).ok()).collect())
    }

    /// Records when each item appeared. The first time, nothing is new: everything starts at zero.
    pub fn note_added<'a>(&self, ids: impl Iterator<Item = &'a str>, now: i64) -> Result<HashMap<String, i64>, String> {
        let mut known: HashMap<String, i64> =
            self.rows("SELECT item_id, at FROM added", |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect();
        let at = if known.is_empty() { 0 } else { now };
        let write = |known: &mut HashMap<String, i64>| -> rusqlite::Result<()> {
            let tx = self.conn.unchecked_transaction()?;
            for id in ids {
                if !known.contains_key(id) {
                    tx.execute("INSERT INTO added (item_id, at) VALUES (?1, ?2)", params![id, at])?;
                    known.insert(id.into(), at);
                }
            }
            tx.commit()
        };
        write(&mut known).map_err(db_err)?;
        known.retain(|_, at| *at > 0);
        Ok(known)
    }

    /// Each item's own badge and fields.
    pub fn marks(&self) -> Result<HashMap<String, Mark>, String> {
        let rows: Vec<(String, String)> = self.rows("SELECT item_id, json FROM item_mark", |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.into_iter().filter_map(|(id, json)| Some((id, serde_json::from_str(&json).ok()?))).collect())
    }

    /// Stores the badge and fields; with nothing filled in, deletes them.
    pub fn set_mark(&self, item_id: &str, mark: &Mark) -> Result<(), String> {
        let mark = mark.cleaned();
        if mark == Mark::default() {
            return self.run("DELETE FROM item_mark WHERE item_id = ?1", [item_id]);
        }
        let json = serde_json::to_string(&mark).map_err(|e| e.to_string())?;
        self.run("INSERT OR REPLACE INTO item_mark (item_id, json) VALUES (?1, ?2)", [item_id, &json])
    }

    /// Manual chosen for an item.
    pub fn manual(&self, item_id: &str) -> Result<Option<String>, String> {
        let rows: Vec<(String, String)> = self.rows("SELECT item_id, path FROM manual", |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.into_iter().find(|(id, _)| id == item_id).map(|(_, path)| path))
    }

    pub fn set_manual(&self, item_id: &str, path: Option<&str>) -> Result<(), String> {
        match path {
            Some(path) => self.run("INSERT OR REPLACE INTO manual (item_id, path) VALUES (?1, ?2)", [item_id, path]),
            None => self.run("DELETE FROM manual WHERE item_id = ?1", [item_id]),
        }
    }

    pub fn wishes(&self) -> Result<Vec<Wish>, String> {
        let rows: Vec<String> = self.rows("SELECT json FROM wish", |r| r.get(0))?;
        Ok(rows.iter().filter_map(|json| serde_json::from_str(json).ok()).collect())
    }

    pub fn set_wish(&self, wish: &Wish) -> Result<(), String> {
        let json = serde_json::to_string(wish).map_err(|e| e.to_string())?;
        self.run("INSERT OR REPLACE INTO wish (appid, json) VALUES (?1, ?2)", params![wish.appid as i64, json])
    }

    /// Updates only if it is still on the list: the person may have removed it during the lookup.
    pub fn update_wish(&self, wish: &Wish) -> Result<(), String> {
        let json = serde_json::to_string(wish).map_err(|e| e.to_string())?;
        self.run("UPDATE wish SET json = ?2 WHERE appid = ?1", params![wish.appid as i64, json])
    }

    pub fn remove_wish(&self, appid: u64) -> Result<(), String> {
        self.run("DELETE FROM wish WHERE appid = ?1", [appid as i64])
    }

    /// Full copy of the database in another file.
    pub fn copy_to(&self, path: &Path) -> Result<(), String> {
        self.run("VACUUM INTO ?1", [path.to_string_lossy()])
    }

    /// Changes the folder of the user's images, keeping the file names.
    pub fn move_covers(&self, dir: &Path) -> Result<(), String> {
        let moved = |old: &str| {
            let name = old.rsplit(['/', '\\']).next().unwrap_or_default();
            dir.join(name).to_string_lossy().into_owned()
        };
        for (table, key) in [("shortcut", "id"), ("item_override", "item_id")] {
            let sql = format!("SELECT CAST({key} AS TEXT), cover FROM {table} WHERE cover IS NOT NULL");
            let rows: Vec<(String, String)> = self.rows(&sql, |r| Ok((r.get(0)?, r.get(1)?)))?;
            for (id, cover) in rows {
                self.run(&format!("UPDATE {table} SET cover = ?2 WHERE CAST({key} AS TEXT) = ?1"), [id, moved(&cover)])?;
            }
        }
        for mut c in self.custom_consoles()? {
            c.icon = c.icon.map(|i| moved(&i));
            self.save_custom_console(&c)?;
        }
        // The window background image, in the current look and in the profiles.
        let Some(mut ui) = self.setting("ui")?.and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()) else {
            return Ok(());
        };
        let fix = |look: &mut serde_json::Value| {
            if let Some(image) = look["image"].as_str().map(&moved) {
                look["image"] = image.into();
            }
        };
        fix(&mut ui["look"]);
        for profile in ui["profiles"].as_array_mut().into_iter().flatten() {
            fix(&mut profile["look"]);
        }
        self.set_setting("ui", &ui.to_string())
    }

    /// Notes and settings of an item.
    pub fn extra(&self, item_id: &str) -> Result<Extra, String> {
        let found = self.rows("SELECT item_id, note, estimate, before, after FROM item_extra", |r| {
            Ok((r.get::<_, String>(0)?, Extra { note: r.get(1)?, estimate: r.get(2)?, before: r.get(3)?, after: r.get(4)? }))
        })?;
        Ok(found.into_iter().find(|(id, _)| id == item_id).map(|(_, e)| e).unwrap_or_default())
    }

    pub fn set_extra(&self, item_id: &str, e: &Extra) -> Result<(), String> {
        self.run(
            "INSERT OR REPLACE INTO item_extra (item_id, note, estimate, before, after) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![item_id, e.note, e.estimate, e.before, e.after],
        )
    }

    /// The How Long To Beat entry kept for an item.
    pub fn time_to_beat(&self, item_id: &str) -> Result<Option<TimeToBeat>, String> {
        let json: Option<String> = self
            .conn
            .query_row("SELECT json FROM time_to_beat WHERE item_id = ?1", [item_id], |r| r.get(0))
            .optional()
            .map_err(db_err)?;
        Ok(json.and_then(|j| serde_json::from_str(&j).ok()))
    }

    pub fn set_time_to_beat(&self, item_id: &str, entry: &TimeToBeat) -> Result<(), String> {
        let json = serde_json::to_string(entry).map_err(|e| e.to_string())?;
        self.run("INSERT OR REPLACE INTO time_to_beat (item_id, json) VALUES (?1, ?2)", params![item_id, json])
    }

    /// A game's diary, from newest to oldest.
    pub fn diary(&self, item_id: &str) -> Result<Vec<DiaryEntry>, String> {
        let read = || -> rusqlite::Result<Vec<DiaryEntry>> {
            self.conn
                .prepare("SELECT id, at, text FROM diary WHERE item_id = ?1 ORDER BY at DESC, id DESC")?
                .query_map([item_id], |r| Ok(DiaryEntry { id: r.get(0)?, at: r.get(1)?, text: r.get(2)? }))?
                .collect()
        };
        read().map_err(db_err)
    }

    pub fn add_diary(&self, item_id: &str, at: i64, text: &str) -> Result<(), String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("Write something in the journal".into());
        }
        self.run("INSERT INTO diary (item_id, at, text) VALUES (?1, ?2, ?3)", params![item_id, at, text])
    }

    pub fn delete_diary(&self, id: i64) -> Result<(), String> {
        self.run("DELETE FROM diary WHERE id = ?1", [id])
    }

    /// Genres and release year of each game with info, for grouping.
    pub fn facts(&self) -> Result<HashMap<String, Facts>, String> {
        let rows: Vec<(String, String)> = self.rows("SELECT item_id, json FROM game_info", |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows
            .into_iter()
            .filter_map(|(id, json)| {
                let info: GameInfo = serde_json::from_str(&json).ok()?;
                let year = info.release.split(|c: char| !c.is_ascii_digit()).find(|p| p.len() == 4).and_then(|y| y.parse().ok());
                Some((id, Facts { genres: info.genres, developers: info.developers, year }))
            })
            .collect())
    }

    /// Local date and time, for the error log.
    pub fn local_time(&self) -> Result<String, String> {
        self.conn.query_row("SELECT datetime('now', 'localtime')", [], |r| r.get(0)).map_err(db_err)
    }

    /// Removes from the library a game that is no longer installed.
    pub fn remove_detected(&self, item_id: &str) -> Result<(), String> {
        self.run("DELETE FROM detected WHERE item_id = ?1 AND available = 0", [item_id])
    }

    fn rows<T>(&self, sql: &str, read: impl FnMut(&Row) -> rusqlite::Result<T>) -> Result<Vec<T>, String> {
        let all = || self.conn.prepare(sql)?.query_map([], read)?.collect::<rusqlite::Result<Vec<T>>>();
        all().map_err(db_err)
    }

    /// Copies in other stores: copy id → main id.
    pub fn links(&self) -> Result<HashMap<String, String>, String> {
        self.rows("SELECT item_id, main_id FROM item_link", |r| Ok((r.get(0)?, r.get(1)?))).map(|v| v.into_iter().collect())
    }

    /// Joins `copy` (and whatever was already joined to it) to `main`.
    pub fn link(&self, copy: &str, main: &str) -> Result<(), String> {
        let links = self.links()?;
        let main = links.get(main).map_or(main, String::as_str);
        if copy == main {
            return Err("Choose another item to join".into());
        }
        self.run("UPDATE item_link SET main_id = ?2 WHERE main_id = ?1", [copy, main])?;
        self.run("INSERT OR REPLACE INTO item_link (item_id, main_id) VALUES (?1, ?2)", [copy, main])
    }

    pub fn unlink(&self, copy: &str) -> Result<(), String> {
        self.run("DELETE FROM item_link WHERE item_id = ?1", [copy])
    }

    pub fn console_folders(&self) -> Result<Vec<ConsoleFolder>, String> {
        self.rows("SELECT console, path FROM console_folder ORDER BY path", |r| {
            Ok(ConsoleFolder { console: r.get(0)?, path: PathBuf::from(r.get::<_, String>(1)?) })
        })
    }

    pub fn add_console_folder(&self, console: &str, path: &str) -> Result<(), String> {
        self.run("INSERT OR IGNORE INTO console_folder (console, path) VALUES (?1, ?2)", [console, path])
    }

    pub fn remove_console_folder(&self, console: &str, path: &str) -> Result<(), String> {
        self.run("DELETE FROM console_folder WHERE console = ?1 AND path = ?2", [console, path])
    }

    pub fn custom_consoles(&self) -> Result<Vec<CustomConsole>, String> {
        let rows: Vec<String> = self.rows("SELECT json FROM custom_console", |r| r.get(0))?;
        Ok(rows.iter().filter_map(|j| serde_json::from_str(j).ok()).collect())
    }

    pub fn save_custom_console(&self, c: &CustomConsole) -> Result<(), String> {
        let json = serde_json::to_string(c).map_err(|e| e.to_string())?;
        self.run("INSERT OR REPLACE INTO custom_console (id, json) VALUES (?1, ?2)", [&c.id, &json])
    }

    pub fn delete_custom_console(&self, id: &str) -> Result<(), String> {
        for sql in [
            "DELETE FROM custom_console WHERE id = ?1",
            "DELETE FROM console_folder WHERE console = ?1",
            "DELETE FROM console_profile WHERE console = ?1",
            "DELETE FROM rom WHERE console = ?1",
        ] {
            self.run(sql, [id])?;
        }
        Ok(())
    }

    fn run(&self, sql: &str, params: impl rusqlite::Params) -> Result<(), String> {
        self.conn.execute(sql, params).map(|_| ()).map_err(db_err)
    }

    pub fn overrides(&self) -> Result<HashMap<String, Override>, String> {
        let read = || -> rusqlite::Result<HashMap<String, Override>> {
            self.conn
                .prepare("SELECT item_id, hidden, favorite, name, cover, status, finished FROM item_override")?
                .query_map([], |r| {
                    let o = Override {
                        hidden: r.get(1)?,
                        favorite: r.get(2)?,
                        name: r.get(3)?,
                        cover: r.get(4)?,
                        status: r.get::<_, Option<String>>(5)?.and_then(|s| Status::parse(&s)),
                        finished: r.get(6)?,
                    };
                    Ok((r.get(0)?, o))
                })?
                .collect()
        };
        read().map_err(db_err)
    }

    pub fn set_favorite(&self, item_id: &str, favorite: bool) -> Result<(), String> {
        self.run(
            "INSERT INTO item_override (item_id, favorite) VALUES (?1, ?2)
             ON CONFLICT (item_id) DO UPDATE SET favorite = excluded.favorite",
            params![item_id, favorite],
        )
    }

    /// The date only applies to beaten games.
    pub fn set_status(&self, item_id: &str, status: Option<Status>, finished: Option<i64>) -> Result<(), String> {
        let finished = finished.filter(|_| status == Some(Status::Beaten));
        self.run(
            "INSERT INTO item_override (item_id, status, finished) VALUES (?1, ?2, ?3)
             ON CONFLICT (item_id) DO UPDATE SET status = excluded.status, finished = excluded.finished",
            params![item_id, status.map(Status::name), finished],
        )
    }

    /// The user's name and cover for a detected item. `None` restores the original.
    pub fn set_edit(&self, item_id: &str, name: Option<&str>, cover: Option<&str>) -> Result<(), String> {
        self.run(
            "INSERT INTO item_override (item_id, name, cover) VALUES (?1, ?2, ?3)
             ON CONFLICT (item_id) DO UPDATE SET name = excluded.name, cover = excluded.cover",
            params![item_id, name, cover],
        )
    }

    pub fn collections(&self) -> Result<Vec<Collection>, String> {
        let read = || -> rusqlite::Result<Vec<Collection>> {
            let mut items = self.conn.prepare("SELECT item_id FROM collection_item WHERE collection = ?1")?;
            let mut all = self.conn.prepare("SELECT id, name FROM collection ORDER BY name COLLATE NOCASE")?;
            let rows: Vec<(i64, String)> =
                all.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
            rows.into_iter()
                .map(|(id, name)| {
                    let items = items.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
                    Ok(Collection { id, name, items })
                })
                .collect()
        };
        read().map_err(db_err)
    }

    /// Deletes everything stored about an item that no longer exists.
    pub fn forget(&self, item_id: &str) -> Result<(), String> {
        for table in ["item_override", "collection_item", "session", "game_info", "item_link", "item_extra", "diary", "item_mark", "added", "manual", "time_to_beat"] {
            self.run(&format!("DELETE FROM {table} WHERE item_id = ?1"), [item_id])?;
        }
        Ok(())
    }

    pub fn create_collection(&self, name: &str) -> Result<i64, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Give the collection a name".into());
        }
        // SQLite only ignores case without accents: compare here, so "SOFÁ" and "Sofá" are equal.
        if self.collections()?.iter().any(|c| c.name.to_lowercase() == name.to_lowercase()) {
            return Err("There is already a collection with this name".into());
        }
        self.run("INSERT INTO collection (name) VALUES (?1)", [name])?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn delete_collection(&self, id: i64) -> Result<(), String> {
        let write = || -> rusqlite::Result<()> {
            let tx = self.conn.unchecked_transaction()?;
            tx.execute("DELETE FROM collection_item WHERE collection = ?1", [id])?;
            tx.execute("DELETE FROM collection WHERE id = ?1", [id])?;
            tx.commit()
        };
        write().map_err(db_err)
    }

    pub fn set_in_collection(&self, id: i64, item_id: &str, on: bool) -> Result<(), String> {
        let sql = if on {
            "INSERT OR IGNORE INTO collection_item (collection, item_id) SELECT id, ?2 FROM collection WHERE id = ?1"
        } else {
            "DELETE FROM collection_item WHERE collection = ?1 AND item_id = ?2"
        };
        self.run(sql, params![id, item_id])
    }

    /// Opens a session and returns its number. Time is added little by little.
    pub fn start_session(&self, item_id: &str, started: i64) -> Result<i64, String> {
        self.run("INSERT INTO session (item_id, started) VALUES (?1, ?2)", params![item_id, started])?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn set_session_seconds(&self, id: i64, seconds: i64) -> Result<(), String> {
        self.run("UPDATE session SET seconds = ?2 WHERE id = ?1", params![id, seconds])
    }

    pub fn usage(&self) -> Result<HashMap<String, Usage>, String> {
        let read = || -> rusqlite::Result<HashMap<String, Usage>> {
            self.conn
                .prepare("SELECT item_id, MAX(started), SUM(seconds), COUNT(*) FROM session GROUP BY item_id")?
                .query_map([], |r| {
                    Ok((r.get(0)?, Usage { last: r.get(1)?, seconds: r.get(2)?, sessions: r.get(3)? }))
                })?
                .collect()
        };
        read().map_err(db_err)
    }

    /// The most recent sessions of an item.
    pub fn sessions(&self, item_id: &str) -> Result<Vec<Session>, String> {
        self.read_sessions("WHERE item_id = ?1 ORDER BY started DESC, id DESC LIMIT 8", [item_id])
    }

    pub fn all_sessions(&self) -> Result<Vec<Session>, String> {
        self.read_sessions("ORDER BY started DESC, id DESC", [])
    }

    fn read_sessions(&self, filter: &str, params: impl rusqlite::Params) -> Result<Vec<Session>, String> {
        let read = || -> rusqlite::Result<Vec<Session>> {
            self.conn
                .prepare(&format!("SELECT id, item_id, started, seconds FROM session {filter}"))?
                .query_map(params, |r| {
                    Ok(Session { id: r.get(0)?, item_id: r.get(1)?, started: r.get(2)?, seconds: r.get(3)? })
                })?
                .collect()
        };
        read().map_err(db_err)
    }

    /// Session entered by hand: creates (id zero) or corrects.
    pub fn save_session(&self, s: &Session) -> Result<(), String> {
        const YEAR_2000: i64 = 946_684_800;
        if s.started < YEAR_2000 || !(0..=7 * 24 * 60 * 60).contains(&s.seconds) {
            return Err("Check the session’s date and time".into());
        }
        if s.id == 0 {
            return self.run(
                "INSERT INTO session (item_id, started, seconds) VALUES (?1, ?2, ?3)",
                params![s.item_id, s.started, s.seconds],
            );
        }
        self.run("UPDATE session SET started = ?2, seconds = ?3 WHERE id = ?1", params![s.id, s.started, s.seconds])
    }

    pub fn delete_session(&self, id: i64) -> Result<(), String> {
        self.run("DELETE FROM session WHERE id = ?1", [id])
    }

    /// Stored details and when they were fetched. Only valid for the name they were searched with.
    pub fn game_info(&self, item_id: &str, name: &str) -> Result<Option<(GameInfo, i64)>, String> {
        let row = self
            .conn
            .query_row("SELECT json, fetched FROM game_info WHERE item_id = ?1 AND name = ?2", [item_id, name], |r| {
                Ok((r.get::<_, String>(0)?, r.get(1)?))
            })
            .optional()
            .map_err(db_err)?;
        Ok(row.and_then(|(json, at)| Some((serde_json::from_str(&json).ok()?, at))))
    }

    /// A new source may know more: fetches the info again, without deleting the current one.
    pub fn expire_game_info(&self) -> Result<(), String> {
        self.run("UPDATE game_info SET fetched = 0", [])
    }

    pub fn set_game_info(&self, item_id: &str, name: &str, info: &GameInfo, fetched: i64) -> Result<(), String> {
        let json = serde_json::to_string(info).map_err(|e| e.to_string())?;
        self.run(
            "INSERT OR REPLACE INTO game_info (item_id, name, json, fetched) VALUES (?1, ?2, ?3, ?4)",
            params![item_id, name, json, fetched],
        )
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>, String> {
        self.conn.query_row("SELECT value FROM setting WHERE key = ?1", [key], |r| r.get(0)).optional().map_err(db_err)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), String> {
        self.run("INSERT OR REPLACE INTO setting (key, value) VALUES (?1, ?2)", params![key, value])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uninstalled_games_stay_and_copies_join() {
        let dir = std::env::temp_dir().join(format!("clauncher-stores-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        let db = Db::open(&dir.join("data.db")).unwrap();
        let game = |n: &str| crate::steam::parse_manifest(&format!(r#""AppState" {{ "appid" "{n}" "name" "J{n}" }}"#), Path::new("x")).unwrap();
        db.save_detected(Source::Steam, &[game("1"), game("2")]).unwrap();
        db.save_detected(Source::Epic, &[]).unwrap();
        db.save_detected(Source::Steam, &[game("2")]).unwrap();
        let mut all: Vec<_> = db.detected().unwrap().into_iter().map(|(i, on)| (i.id, on)).collect();
        all.sort();
        assert_eq!(all, [("steam:1".into(), false), ("steam:2".into(), true)]);
        db.remove_detected("steam:2").unwrap();
        db.remove_detected("steam:1").unwrap();
        assert_eq!(db.detected().unwrap().len(), 1);

        db.link("b", "a").unwrap();
        db.link("a", "c").unwrap();
        assert!(db.link("c", "b").is_err(), "they are already the same game");
        assert_eq!(db.links().unwrap(), HashMap::from([("a".into(), "c".into()), ("b".into(), "c".into())]));
        let extra = Extra { note: "x".into(), estimate: Some(90), ..Extra::default() };
        db.set_extra("a", &extra).unwrap();
        assert_eq!((db.extra("a").unwrap(), db.extra("z").unwrap()), (extra, Extra::default()));
        assert_eq!(db.time_to_beat("a").unwrap(), None);
        let times = TimeToBeat { game: Some(crate::beat::Game { id: 7, name: "A".into(), main: 3600, ..Default::default() }), chosen: true, checked: 9 };
        db.set_time_to_beat("a", &times).unwrap();
        assert_eq!(db.time_to_beat("a").unwrap(), Some(times));
        db.add_diary("a", 5, " hi ").unwrap();
        assert!(db.add_diary("a", 5, " ").is_err());
        let entry = db.diary("a").unwrap().remove(0);
        assert_eq!(entry.text, "hi");
        db.delete_diary(entry.id).unwrap();
        assert!(db.diary("a").unwrap().is_empty());
        db.unlink("a").unwrap();
        assert_eq!(db.links().unwrap().len(), 1);
        drop(db);
        fs::remove_dir_all(dir).ok();
    }

    fn is_hidden(db: &Db, id: &str) -> bool {
        db.overrides().unwrap().get(id).is_some_and(|o| o.hidden)
    }

    #[test]
    fn favorites_edits_collections_and_usage() {
        let dir = std::env::temp_dir().join(format!("clauncher-extra-{}", std::process::id()));
        let db = Db::open(&dir.join("data.db")).unwrap();
        db.set_hidden("a", true).unwrap();
        db.set_favorite("a", true).unwrap();
        db.set_edit("a", Some("New"), None).unwrap();
        let o = db.overrides().unwrap()["a"].clone();
        assert_eq!(o, Override { hidden: true, favorite: true, name: Some("New".into()), ..Override::default() });
        db.set_status("a", Some(Status::Beaten), Some(9)).unwrap();
        let o = db.overrides().unwrap()["a"].clone();
        assert_eq!((o.favorite, o.status, o.finished), (true, Some(Status::Beaten), Some(9)));
        db.set_status("a", Some(Status::Playing), Some(9)).unwrap();
        assert_eq!(db.overrides().unwrap()["a"].finished, None);

        let id = db.create_collection(" Sofá ").unwrap();
        assert!(db.create_collection("SOFÁ").is_err());
        assert!(db.create_collection(" ").is_err());
        db.set_in_collection(id, "a", true).unwrap();
        db.set_in_collection(id, "a", true).unwrap();
        db.set_in_collection(99, "a", true).unwrap();
        assert_eq!(db.collections().unwrap(), [Collection { id, name: "Sofá".into(), items: vec!["a".into()] }]);
        db.delete_collection(id).unwrap();
        assert!(db.collections().unwrap().is_empty());

        let first = db.start_session("a", 100).unwrap();
        db.set_session_seconds(first, 60).unwrap();
        let second = db.start_session("a", 500).unwrap();
        db.set_session_seconds(second, 30).unwrap();
        assert_eq!(db.usage().unwrap()["a"], Usage { last: 500, seconds: 90, sessions: 2 });
        let last = db.sessions("a").unwrap().remove(0);
        assert_eq!(last, Session { id: second, item_id: "a".into(), started: 500, seconds: 30 });
        assert!(db.save_session(&last).is_err(), "the date is too old to be real");
        db.save_session(&Session { started: 1_700_000_000, seconds: 120, ..last.clone() }).unwrap();
        db.save_session(&Session { id: 0, started: 1_700_000_900, seconds: 60, ..last }).unwrap();
        assert_eq!(db.all_sessions().unwrap().iter().map(|s| s.seconds).collect::<Vec<_>>(), [60, 120, 60]);
        db.delete_session(second).unwrap();
        assert_eq!(db.usage().unwrap()["a"], Usage { last: 1_700_000_900, seconds: 120, sessions: 2 });

        let info = GameInfo { release: "1999".into(), ..GameInfo::default() };
        db.set_game_info("a", "New", &info, 7).unwrap();
        assert_eq!(db.game_info("a", "New").unwrap(), Some((info, 7)));
        assert_eq!(db.game_info("a", "Other").unwrap(), None);
        db.forget("a").unwrap();
        assert!(db.usage().unwrap().is_empty() && db.overrides().unwrap().is_empty());
        db.set_setting("ui", "{}").unwrap();
        assert_eq!(db.setting("ui").unwrap().as_deref(), Some("{}"));
        db.set_manual("steam:1", Some("a.pdf")).unwrap();
        assert_eq!(db.manual("steam:1").unwrap().as_deref(), Some("a.pdf"));
        db.set_manual("steam:1", None).unwrap();
        assert_eq!(db.manual("steam:1").unwrap(), None);
        let wish = Wish { appid: 10, name: "Game".into(), ..Wish::default() };
        db.update_wish(&wish).unwrap();
        assert!(db.wishes().unwrap().is_empty(), "updating does not put it back on the list");
        db.set_wish(&wish).unwrap();
        assert_eq!(db.wishes().unwrap(), [wish]);
        db.remove_wish(10).unwrap();
        assert!(db.wishes().unwrap().is_empty());
        drop(db);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn hidden_survives_reopen() {
        let dir = std::env::temp_dir().join(format!("clauncher-db-{}", std::process::id()));
        let path = dir.join("data.db");
        {
            let db = Db::open(&path).unwrap();
            db.set_hidden("steam:431960", true).unwrap();
            db.set_hidden("steam:570", true).unwrap();
            db.set_hidden("steam:570", false).unwrap();
        }
        let db = Db::open(&path).unwrap();
        assert!(is_hidden(&db, "steam:431960"));
        assert!(!is_hidden(&db, "steam:570"));
        drop(db);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn scan_is_replaced_and_profiles_kept() {
        let dir = std::env::temp_dir().join(format!("clauncher-scan-{}", std::process::id()));
        let db = Db::open(&dir.join("data.db")).unwrap();
        let rom = |id: &str| Rom { id: id.into(), console: "n64".into(), name: id.into(), path: "x".into() };
        db.replace_scan(&Scan { emulators: vec!["a.exe".into()], roms: vec![rom("1"), rom("2")] }).unwrap();
        let profile = Profile { emulator: Some("b.exe".into()), args: None };
        db.set_profile("n64", &profile).unwrap();
        db.replace_scan(&Scan { emulators: vec![], roms: vec![rom("2")] }).unwrap();
        assert_eq!(db.roms().unwrap(), vec![rom("2")]);
        assert!(db.emulators().unwrap().is_empty());
        assert_eq!(db.profiles().unwrap()["n64"], profile);
        drop(db);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn shortcuts_survive_reopen() {
        let dir = std::env::temp_dir().join(format!("clauncher-sc-{}", std::process::id()));
        let path = dir.join("data.db");
        let mut s = crate::shortcut::tests::site().validated().unwrap();
        s.admin = true;
        {
            let db = Db::open(&path).unwrap();
            s.id = db.save_shortcut(&s).unwrap();
            s.name = "Renamed".into();
            db.save_shortcut(&s).unwrap();
        }
        let db = Db::open(&path).unwrap();
        assert_eq!(db.shortcuts().unwrap(), vec![s.clone()]);
        db.delete_shortcut(s.id).unwrap();
        assert!(db.shortcuts().unwrap().is_empty());
        assert!(db.save_shortcut(&s).is_err(), "does not recreate a deleted one");
        let again = db.save_shortcut(&Shortcut { id: 0, ..s.clone() }).unwrap();
        assert_ne!(again, s.id);
        drop(db);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn migration_keeps_data_and_makes_backup() {
        let dir = std::env::temp_dir().join(format!("clauncher-mig-{}", std::process::id()));
        let path = dir.join("data.db");
        Db::open_with(&path, &MIGRATIONS[..1]).unwrap().set_hidden("steam:1", true).unwrap();
        let db = Db::open(&path).unwrap();
        assert!(is_hidden(&db, "steam:1"));
        drop(db);
        let backup = Db::open_with(&dir.join("data.v1.bak"), &MIGRATIONS[..1]).unwrap();
        let sql = "SELECT COUNT(*) FROM item_override WHERE hidden = 1";
        assert_eq!(backup.conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap(), 1);
        drop(backup);
        // An old version of the app does not touch a newer database.
        assert!(Db::open_with(&path, &MIGRATIONS[..1]).is_err());
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn marks_and_new_items() {
        let dir = std::env::temp_dir().join(format!("clauncher-marks-{}", std::process::id()));
        let db = Db::open(&dir.join("a.db")).unwrap();
        assert!(db.note_added(["a", "b"].into_iter(), 100).unwrap().is_empty(), "the first time is not news");
        assert_eq!(db.note_added(["a", "c"].into_iter(), 200).unwrap(), HashMap::from([("c".to_string(), 200)]));
        let mark = Mark { badge: " Coop ".into(), color: "#ff0000".into(), fields: vec![("Score".into(), "9".into()), ("".into(), "x".into())] };
        db.set_mark("a", &mark).unwrap();
        let saved = db.marks().unwrap().remove("a").unwrap();
        assert_eq!((saved.badge.as_str(), saved.fields.len()), ("Coop", 1));
        db.set_mark("a", &Mark { color: "red".into(), ..Mark::default() }).unwrap();
        assert!(db.marks().unwrap().is_empty());
        drop(db);
        fs::remove_dir_all(dir).ok();
    }
}
