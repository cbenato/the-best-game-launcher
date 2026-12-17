//! Lists, guide and the person's choices for live TV, in a database apart from the library's:
//! the guide is large and rewritten every day, and must not slow down or bloat the library backup.
//! What comes from the lists is replaced on every refresh; favorites, hidden channels and edits
//! live in their own tables, keyed by the channel key, so a refresh never undoes them.

use super::xmltv::Program;
use super::Channel;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;

const MIGRATIONS: &[&str] = &["CREATE TABLE source (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        name        TEXT NOT NULL,
        kind        TEXT NOT NULL CHECK (kind IN ('m3u', 'xtream')),
        connections INTEGER NOT NULL DEFAULT 1,
        refreshed   INTEGER,
        error       TEXT,
        expires     INTEGER
    ) STRICT;
    CREATE TABLE channel (
        key        TEXT PRIMARY KEY,
        source     INTEGER NOT NULL,
        position   INTEGER NOT NULL,
        name       TEXT NOT NULL,
        grp        TEXT NOT NULL,
        logo       TEXT,
        number     INTEGER,
        epg_id     TEXT,
        shift      INTEGER NOT NULL,
        url        TEXT NOT NULL,
        agent      TEXT,
        referrer   TEXT,
        catchup    TEXT,
        catchup_source TEXT,
        archive    INTEGER NOT NULL,
        radio      INTEGER NOT NULL
    ) STRICT;
    CREATE INDEX channel_source ON channel (source, position);
    CREATE TABLE channel_pref (
        key      TEXT PRIMARY KEY,
        favorite INTEGER NOT NULL DEFAULT 0,
        hidden   INTEGER NOT NULL DEFAULT 0,
        number   INTEGER,
        epg_id   TEXT
    ) STRICT;
    CREATE TABLE group_pref (
        source INTEGER NOT NULL,
        grp    TEXT NOT NULL,
        hidden INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (source, grp)
    ) STRICT;
    CREATE TABLE program (
        source  INTEGER NOT NULL,
        channel TEXT NOT NULL,
        start   INTEGER NOT NULL,
        stop    INTEGER NOT NULL,
        title   TEXT NOT NULL,
        descr   TEXT NOT NULL
    ) STRICT;
    CREATE INDEX program_channel ON program (source, channel, start);
    CREATE TABLE history (key TEXT PRIMARY KEY, at INTEGER NOT NULL) STRICT;"];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Source {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub connections: u32,
    pub refreshed: Option<i64>,
    pub error: Option<String>,
    pub expires: Option<i64>,
    pub channels: u32,
}

/// A channel as the screen shows it: the list's data with the person's choices on top.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChannelView {
    pub key: String,
    pub source: i64,
    pub name: String,
    pub group: String,
    pub logo: Option<String>,
    pub number: Option<u32>,
    pub epg_id: Option<String>,
    pub favorite: bool,
    pub hidden: bool,
    pub group_hidden: bool,
    pub radio: bool,
    pub archive: u32,
}

/// A program on screen, already in the channel's time (`tvg-shift` applied).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Show {
    pub start: i64,
    pub stop: i64,
    pub title: String,
    pub description: String,
}

/// What is needed to play a channel. The address may still be `xtream:<id>`.
#[derive(Debug, Clone, PartialEq)]
pub struct Stream {
    pub source: i64,
    pub name: String,
    pub url: String,
    pub user_agent: Option<String>,
    pub referrer: Option<String>,
}

pub struct IptvDb {
    conn: Connection,
}

fn err(e: impl std::fmt::Display) -> String {
    format!("TV database: {e}")
}

/// Guide id used for a channel: the one the person linked, or the list's.
const EPG: &str = "lower(COALESCE(NULLIF(p.epg_id, ''), c.epg_id))";

impl IptvDb {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(err)?;
        }
        let conn = Connection::open(path).map_err(err)?;
        Self::migrate(conn)
    }

    pub fn in_memory() -> Result<Self, String> {
        Self::migrate(Connection::open_in_memory().map_err(err)?)
    }

    fn migrate(mut conn: Connection) -> Result<Self, String> {
        conn.pragma_update(None, "journal_mode", "WAL").map_err(err)?;
        conn.pragma_update(None, "synchronous", "NORMAL").map_err(err)?;
        let version: usize = conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).map_err(err)? as usize;
        if version > MIGRATIONS.len() {
            return Err("TV database: created by a newer version of the launcher".into());
        }
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version) {
            let tx = conn.transaction().map_err(err)?;
            tx.execute_batch(sql).map_err(err)?;
            tx.pragma_update(None, "user_version", (i + 1) as i64).map_err(err)?;
            tx.commit().map_err(err)?;
        }
        Ok(Self { conn })
    }

    pub fn sources(&self) -> Result<Vec<Source>, String> {
        let mut st = self
            .conn
            .prepare(
                "SELECT s.id, s.name, s.kind, s.connections, s.refreshed, s.error, s.expires,
                        (SELECT count(*) FROM channel c WHERE c.source = s.id)
                 FROM source s ORDER BY s.id",
            )
            .map_err(err)?;
        let rows = st
            .query_map([], |r| {
                Ok(Source {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    kind: r.get(2)?,
                    connections: r.get(3)?,
                    refreshed: r.get(4)?,
                    error: r.get(5)?,
                    expires: r.get(6)?,
                    channels: r.get(7)?,
                })
            })
            .map_err(err)?;
        rows.collect::<Result<_, _>>().map_err(err)
    }

    pub fn source(&self, id: i64) -> Result<Source, String> {
        self.sources()?.into_iter().find(|s| s.id == id).ok_or_else(|| "This list no longer exists".into())
    }

    pub fn add_source(&self, name: &str, kind: &str) -> Result<i64, String> {
        self.conn.execute("INSERT INTO source (name, kind) VALUES (?1, ?2)", params![name, kind]).map_err(err)?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn rename_source(&self, id: i64, name: &str) -> Result<(), String> {
        self.conn.execute("UPDATE source SET name = ?2 WHERE id = ?1", params![id, name]).map_err(err).map(drop)
    }

    pub fn set_connections(&self, id: i64, connections: u32) -> Result<(), String> {
        self.conn.execute("UPDATE source SET connections = ?2 WHERE id = ?1", params![id, connections.max(1)]).map_err(err).map(drop)
    }

    /// Removes the list with everything that came from it and the choices made on its channels.
    pub fn remove_source(&mut self, id: i64) -> Result<(), String> {
        let tx = self.conn.transaction().map_err(err)?;
        let prefix = format!("{id}:%");
        tx.execute("DELETE FROM source WHERE id = ?1", [id]).map_err(err)?;
        tx.execute("DELETE FROM channel WHERE source = ?1", [id]).map_err(err)?;
        tx.execute("DELETE FROM program WHERE source = ?1", [id]).map_err(err)?;
        tx.execute("DELETE FROM group_pref WHERE source = ?1", [id]).map_err(err)?;
        tx.execute("DELETE FROM channel_pref WHERE key LIKE ?1", [&prefix]).map_err(err)?;
        tx.execute("DELETE FROM history WHERE key LIKE ?1", [&prefix]).map_err(err)?;
        tx.commit().map_err(err)
    }

    /// Result of the last refresh. An error keeps the channels and guide that were already there.
    pub fn set_refreshed(&self, id: i64, at: i64, error: Option<&str>, connections: Option<u32>, expires: Option<i64>) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE source SET refreshed = CASE WHEN ?3 IS NULL THEN ?2 ELSE refreshed END, error = ?3,
                    connections = COALESCE(?4, connections), expires = COALESCE(?5, expires) WHERE id = ?1",
                params![id, at, error, connections, expires],
            )
            .map_err(err)
            .map(drop)
    }

    pub fn replace_channels(&mut self, source: i64, channels: &[Channel]) -> Result<(), String> {
        let tx = self.conn.transaction().map_err(err)?;
        tx.execute("DELETE FROM channel WHERE source = ?1", [source]).map_err(err)?;
        {
            let mut st = tx
                .prepare(
                    "INSERT OR IGNORE INTO channel (key, source, position, name, grp, logo, number, epg_id, shift, url, agent, referrer, catchup, catchup_source, archive, radio)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
                )
                .map_err(err)?;
            for (n, c) in channels.iter().enumerate() {
                st.execute(params![
                    c.key, source, n as i64, c.name, c.group, c.logo, c.number, c.epg_id, c.shift, c.url, c.user_agent, c.referrer, c.catchup, c.catchup_source, c.archive_days, c.radio
                ])
                .map_err(err)?;
            }
        }
        tx.commit().map_err(err)
    }

    /// Guide ids the list's channels use, in lowercase: only these programs are kept.
    pub fn guide_ids(&self, source: i64) -> Result<HashSet<String>, String> {
        let sql = format!("SELECT DISTINCT {EPG} FROM channel c LEFT JOIN channel_pref p ON p.key = c.key WHERE c.source = ?1 AND {EPG} IS NOT NULL");
        let mut st = self.conn.prepare(&sql).map_err(err)?;
        let rows = st.query_map([source], |r| r.get::<_, String>(0)).map_err(err)?;
        rows.collect::<Result<_, _>>().map_err(err)
    }

    /// Replaces the list's guide with what `fill` writes. If `fill` fails, the old guide stays.
    pub fn replace_programs(&mut self, source: i64, fill: impl FnOnce(&mut dyn FnMut(Program) -> Result<(), String>) -> Result<(), String>) -> Result<usize, String> {
        let tx = self.conn.transaction().map_err(err)?;
        tx.execute("DELETE FROM program WHERE source = ?1", [source]).map_err(err)?;
        let mut count = 0;
        {
            let mut st = tx.prepare("INSERT INTO program (source, channel, start, stop, title, descr) VALUES (?1, ?2, ?3, ?4, ?5, ?6)").map_err(err)?;
            let mut write = |p: Program| -> Result<(), String> {
                st.execute(params![source, p.channel, p.start, p.stop, p.title, p.description]).map_err(err)?;
                count += 1;
                Ok(())
            };
            fill(&mut write)?;
        }
        tx.commit().map_err(err)?;
        Ok(count)
    }

    pub fn channels(&self) -> Result<Vec<ChannelView>, String> {
        let sql = format!(
            "SELECT c.key, c.source, c.name, c.grp, c.logo, COALESCE(p.number, c.number), {EPG},
                    COALESCE(p.favorite, 0), COALESCE(p.hidden, 0), COALESCE(g.hidden, 0), c.radio, c.archive
             FROM channel c
             LEFT JOIN channel_pref p ON p.key = c.key
             LEFT JOIN group_pref g ON g.source = c.source AND g.grp = c.grp
             ORDER BY c.source, c.position"
        );
        let mut st = self.conn.prepare(&sql).map_err(err)?;
        let rows = st
            .query_map([], |r| {
                Ok(ChannelView {
                    key: r.get(0)?,
                    source: r.get(1)?,
                    name: r.get(2)?,
                    group: r.get(3)?,
                    logo: r.get(4)?,
                    number: r.get(5)?,
                    epg_id: r.get(6)?,
                    favorite: r.get(7)?,
                    hidden: r.get(8)?,
                    group_hidden: r.get(9)?,
                    radio: r.get(10)?,
                    archive: r.get(11)?,
                })
            })
            .map_err(err)?;
        rows.collect::<Result<_, _>>().map_err(err)
    }

    /// Programs of the channels between `from` and `to`. Without keys, of every channel.
    pub fn guide(&self, keys: &[String], from: i64, to: i64) -> Result<HashMap<String, Vec<Show>>, String> {
        let only = if keys.is_empty() { String::new() } else { format!("AND c.key IN ({})", vec!["?"; keys.len()].join(", ")) };
        let sql = format!(
            "SELECT c.key, g.start + c.shift * 60, g.stop + c.shift * 60, g.title, g.descr
             FROM channel c
             LEFT JOIN channel_pref p ON p.key = c.key
             JOIN program g ON g.source = c.source AND g.channel = {EPG}
             WHERE g.stop + c.shift * 60 > ? AND g.start + c.shift * 60 < ? {only}
             ORDER BY c.key, g.start"
        );
        let mut values: Vec<rusqlite::types::Value> = vec![from.into(), to.into()];
        values.extend(keys.iter().map(|k| k.clone().into()));
        let mut st = self.conn.prepare(&sql).map_err(err)?;
        let mut rows = st.query(rusqlite::params_from_iter(values)).map_err(err)?;
        let mut out: HashMap<String, Vec<Show>> = HashMap::new();
        while let Some(r) = rows.next().map_err(err)? {
            let key: String = r.get(0).map_err(err)?;
            let show = Show { start: r.get(1).map_err(err)?, stop: r.get(2).map_err(err)?, title: r.get(3).map_err(err)?, description: r.get(4).map_err(err)? };
            let list = out.entry(key).or_default();
            // Guides sometimes repeat a program; overlapping copies are dropped.
            if list.last().is_none_or(|l| show.start >= l.stop || show.start > l.start) {
                list.push(show);
            }
        }
        Ok(out)
    }

    /// Now and next on every channel.
    pub fn now_next(&self, now: i64) -> Result<HashMap<String, Vec<Show>>, String> {
        let mut all = self.guide(&[], now, now + 12 * 3600)?;
        for list in all.values_mut() {
            list.truncate(2);
        }
        Ok(all)
    }

    /// Programs whose title has the words, from now to the next day.
    pub fn search(&self, words: &str, now: i64) -> Result<Vec<(String, Show)>, String> {
        let words = words.trim();
        if words.is_empty() {
            return Ok(Vec::new());
        }
        // Which channels show each guide id. Programs are found first, by title, and only then tied
        // to channels: joining both tables on the guide id would compare every program with every channel.
        let sql = format!("SELECT c.key, c.source, {EPG}, c.shift FROM channel c LEFT JOIN channel_pref p ON p.key = c.key WHERE {EPG} IS NOT NULL");
        let mut st = self.conn.prepare(&sql).map_err(err)?;
        let mut owners: HashMap<(i64, String), Vec<(String, i64)>> = HashMap::new();
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?))).map_err(err)?;
        for row in rows {
            let (key, source, id, shift) = row.map_err(err)?;
            owners.entry((source, id)).or_default().push((key, shift * 60));
        }
        let like = format!("%{}%", words.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        let mut st = self
            .conn
            .prepare("SELECT source, channel, start, stop, title, descr FROM program WHERE title LIKE ?1 ESCAPE '\\' AND stop > ?2 AND start < ?3 ORDER BY start LIMIT 500")
            .map_err(err)?;
        let rows = st
            .query_map(params![like, now - 12 * 3600, now + 36 * 3600], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, Show { start: r.get(2)?, stop: r.get(3)?, title: r.get(4)?, description: r.get(5)? }))
            })
            .map_err(err)?;
        let mut found = Vec::new();
        for row in rows {
            let (source, id, show) = row.map_err(err)?;
            for (key, shift) in owners.get(&(source, id)).into_iter().flatten() {
                let s = Show { start: show.start + shift, stop: show.stop + shift, ..show.clone() };
                if s.stop > now && s.start < now + 24 * 3600 {
                    found.push((key.clone(), s));
                }
            }
        }
        found.sort_by_key(|(_, s)| s.start);
        found.truncate(60);
        Ok(found)
    }

    pub fn stream(&self, key: &str) -> Result<Stream, String> {
        self.conn
            .query_row("SELECT source, name, url, agent, referrer FROM channel WHERE key = ?1", [key], |r| {
                Ok(Stream { source: r.get(0)?, name: r.get(1)?, url: r.get(2)?, user_agent: r.get(3)?, referrer: r.get(4)? })
            })
            .optional()
            .map_err(err)?
            .ok_or_else(|| "This channel is no longer in the list".into())
    }

    fn set_pref(&self, key: &str, column: &str, value: rusqlite::types::Value) -> Result<(), String> {
        let sql = format!("INSERT INTO channel_pref (key, {column}) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET {column} = excluded.{column}");
        self.conn.execute(&sql, params![key, value]).map_err(err).map(drop)
    }

    pub fn set_favorite(&self, key: &str, on: bool) -> Result<(), String> {
        self.set_pref(key, "favorite", (on as i64).into())
    }

    pub fn set_hidden(&self, key: &str, on: bool) -> Result<(), String> {
        self.set_pref(key, "hidden", (on as i64).into())
    }

    /// Number typed by the person; `None` goes back to the list's.
    pub fn set_number(&self, key: &str, number: Option<u32>) -> Result<(), String> {
        self.set_pref(key, "number", number.map_or(rusqlite::types::Value::Null, |n| (n as i64).into()))
    }

    /// Links the channel to another guide id, when the list's does not match. Empty goes back to the list's.
    pub fn set_guide_id(&self, key: &str, id: &str) -> Result<(), String> {
        let id = id.trim();
        self.set_pref(key, "epg_id", if id.is_empty() { rusqlite::types::Value::Null } else { id.to_string().into() })
    }

    pub fn set_group_hidden(&self, source: i64, group: &str, hidden: bool) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT INTO group_pref (source, grp, hidden) VALUES (?1, ?2, ?3) ON CONFLICT (source, grp) DO UPDATE SET hidden = excluded.hidden",
                params![source, group, hidden],
            )
            .map_err(err)
            .map(drop)
    }

    /// Guide ids that have programs, to link a channel by hand.
    pub fn guide_channels(&self, source: i64) -> Result<Vec<String>, String> {
        let mut st = self.conn.prepare("SELECT DISTINCT channel FROM program WHERE source = ?1 ORDER BY channel").map_err(err)?;
        let rows = st.query_map([source], |r| r.get(0)).map_err(err)?;
        rows.collect::<Result<_, _>>().map_err(err)
    }

    pub fn watched(&self, key: &str, at: i64) -> Result<(), String> {
        self.conn
            .execute("INSERT INTO history (key, at) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET at = excluded.at", params![key, at])
            .map_err(err)?;
        // Only the recent ones matter.
        self.conn.execute("DELETE FROM history WHERE key NOT IN (SELECT key FROM history ORDER BY at DESC LIMIT 50)", []).map_err(err).map(drop)
    }

    /// Channels watched, most recent first.
    pub fn history(&self) -> Result<Vec<String>, String> {
        Ok(self.watched_at()?.into_iter().map(|(key, _)| key).collect())
    }

    /// Channels watched and when, in seconds since 1970, most recent first.
    pub fn watched_at(&self) -> Result<Vec<(String, i64)>, String> {
        let mut st = self.conn.prepare("SELECT key, at FROM history ORDER BY at DESC").map_err(err)?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(err)?;
        rows.collect::<Result<_, _>>().map_err(err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(name: &str, epg: &str) -> Channel {
        Channel { name: name.into(), epg_id: Some(epg.into()), url: format!("http://s/{name}.ts"), group: "News".into(), ..Default::default() }
    }

    fn program(channel: &str, start: i64, title: &str) -> Program {
        Program { channel: channel.into(), start, stop: start + 1800, title: title.into(), description: String::new() }
    }

    fn setup() -> (IptvDb, i64) {
        let mut db = IptvDb::in_memory().unwrap();
        let id = db.add_source("Home", "m3u").unwrap();
        let mut list = vec![channel("A", "a.tv"), channel("B", "B.tv")];
        super::super::assign_keys(id, &mut list);
        db.replace_channels(id, &list).unwrap();
        let ids = db.guide_ids(id).unwrap();
        assert_eq!(ids, ["a.tv".to_string(), "b.tv".to_string()].into());
        db.replace_programs(id, |write| {
            write(program("a.tv", 1000, "A1"))?;
            write(program("a.tv", 2800, "A2"))?;
            write(program("a.tv", 4600, "A3"))?;
            write(program("b.tv", 1000, "B1"))
        })
        .unwrap();
        (db, id)
    }

    #[test]
    fn keeps_choices_across_refreshes() {
        let (mut db, id) = setup();
        let key = format!("{id}:a.tv|a");
        db.set_favorite(&key, true).unwrap();
        db.set_number(&key, Some(5)).unwrap();
        let mut again = vec![channel("A", "a.tv")];
        super::super::assign_keys(id, &mut again);
        db.replace_channels(id, &again).unwrap();
        let list = db.channels().unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0].favorite);
        assert_eq!(list[0].number, Some(5));
    }

    #[test]
    fn now_next_and_guide() {
        let (db, id) = setup();
        let now = db.now_next(1500).unwrap();
        let a = &now[&format!("{id}:a.tv|a")];
        assert_eq!(a.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["A1", "A2"]);
        let guide = db.guide(&[format!("{id}:b.tv|b")], 0, 10_000).unwrap();
        assert_eq!(guide.len(), 1);
        assert_eq!(db.search("a2", 0).unwrap()[0].1.title, "A2");
        assert!(db.search("%", 0).unwrap().is_empty());
    }

    #[test]
    fn linking_another_guide_id() {
        let (db, id) = setup();
        let key = format!("{id}:b.tv|b");
        db.set_guide_id(&key, "A.TV").unwrap();
        let now = db.now_next(1500).unwrap();
        assert_eq!(now[&key][0].title, "A1");
        assert_eq!(db.guide_channels(id).unwrap(), ["a.tv", "b.tv"]);
    }

    #[test]
    fn a_failed_guide_keeps_the_old_one() {
        let (mut db, id) = setup();
        let failed = db.replace_programs(id, |write| {
            write(program("a.tv", 1000, "New"))?;
            Err("broken".into())
        });
        assert!(failed.is_err());
        assert_eq!(db.now_next(1500).unwrap()[&format!("{id}:a.tv|a")][0].title, "A1");
    }

    #[test]
    fn removing_a_source_cleans_up() {
        let (mut db, id) = setup();
        let key = format!("{id}:a.tv|a");
        db.set_favorite(&key, true).unwrap();
        db.watched(&key, 5).unwrap();
        assert_eq!(db.history().unwrap(), [key.clone()]);
        assert_eq!(db.watched_at().unwrap(), [(key.clone(), 5)]);
        db.remove_source(id).unwrap();
        assert!(db.channels().unwrap().is_empty());
        assert!(db.history().unwrap().is_empty());
        assert!(db.sources().unwrap().is_empty());
    }

    #[test]
    fn status_of_the_last_refresh() {
        let (db, id) = setup();
        db.set_refreshed(id, 100, None, Some(2), Some(999)).unwrap();
        db.set_refreshed(id, 200, Some("down"), None, None).unwrap();
        let s = db.source(id).unwrap();
        assert_eq!((s.refreshed, s.error.as_deref(), s.connections, s.expires, s.channels), (Some(100), Some("down"), 2, Some(999), 2));
    }
}

#[cfg(test)]
mod size {
    use super::*;

    /// 2,000 channels with a week of guide: `cargo test --release -p clauncher-core -- --ignored big_guide --nocapture`.
    #[test]
    #[ignore]
    fn big_guide() {
        let mut db = IptvDb::open(&std::env::temp_dir().join(format!("tv-size-{}.db", std::process::id()))).unwrap();
        let id = db.add_source("Big", "xtream").unwrap();
        let mut list: Vec<Channel> = (0..2000).map(|n| Channel { name: format!("Channel {n}"), epg_id: Some(format!("c{n}")), url: format!("xtream:{n}"), group: format!("G{}", n % 40), ..Default::default() }).collect();
        super::super::assign_keys(id, &mut list);
        let t = std::time::Instant::now();
        db.replace_channels(id, &list).unwrap();
        let channels = t.elapsed();
        let t = std::time::Instant::now();
        let count = db
            .replace_programs(id, |write| {
                for n in 0..2000 {
                    for slot in 0..(7 * 48) {
                        let start = 1_000_000 + slot * 1800;
                        write(Program { channel: format!("c{n}"), start, stop: start + 1800, title: format!("Show {slot}"), description: "A description of the show, of a usual length for a guide.".into() })?;
                    }
                }
                Ok(())
            })
            .unwrap();
        let programs = t.elapsed();
        let t = std::time::Instant::now();
        let now = db.now_next(1_000_000 + 3 * 86400).unwrap();
        let now_next = t.elapsed();
        let keys: Vec<String> = list.iter().take(30).map(|c| c.key.clone()).collect();
        let t = std::time::Instant::now();
        let guide = db.guide(&keys, 1_000_000, 1_000_000 + 86400).unwrap();
        let rows = t.elapsed();
        let t = std::time::Instant::now();
        let found = db.search("Show 15", 1_000_000 + 86400).unwrap();
        let search = t.elapsed();
        let t = std::time::Instant::now();
        let all = db.channels().unwrap();
        let listing = t.elapsed();
        println!("channels {channels:?}; {count} programs {programs:?}; now/next {now_next:?} ({}); guide of 30 {rows:?} ({}); search {search:?} ({}); list {listing:?} ({})", now.len(), guide.len(), found.len(), all.len());
    }
}
