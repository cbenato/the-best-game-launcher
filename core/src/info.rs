//! Game details: description, info and images. Sources without a key: the Steam store,
//! GameTDB and libretro-database. With the SteamGridDB key, also the background art and the logo.

use crate::pt;
use crate::boxart::{self, Set};
use crate::sgdb::{self, Error};
use crate::{igdb, steam, trailer};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

const FILE_MAX_AGE: Duration = Duration::from_secs(30 * 24 * 60 * 60);
pub(crate) const MAX_SHOTS: usize = 6;
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// Month from 1 to 12, in the info's language.
pub(crate) fn month(n: usize, english: bool) -> Option<&'static str> {
    (if english { MONTHS } else { pt::MONTHS }).get(n.wrapping_sub(1)).copied()
}
const MAX_DESCRIPTION: usize = 700;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameInfo {
    pub description: String,
    pub genres: Vec<String>,
    pub developers: Vec<String>,
    pub publishers: Vec<String>,
    pub release: String,
    pub score: Option<u64>,
    /// Image addresses, from best to worst. In screenshots, each one is an image.
    pub heroes: Vec<String>,
    pub logos: Vec<String>,
    pub shots: Vec<String>,
    /// Trailer addresses. `None` in old info, from before trailers were looked up.
    pub trailer: Option<Vec<String>>,
    /// Info fetched in English; false is Portuguese, as in older versions.
    pub english: bool,
}

impl GameInfo {
    /// Fills in only what is missing with another source's data.
    fn fill(&mut self, other: GameInfo) {
        fn keep<T: Default + PartialEq>(mine: &mut T, theirs: T) {
            if *mine == T::default() {
                *mine = theirs;
            }
        }
        keep(&mut self.description, other.description);
        keep(&mut self.genres, other.genres);
        keep(&mut self.developers, other.developers);
        keep(&mut self.publishers, other.publishers);
        keep(&mut self.release, other.release);
        keep(&mut self.score, other.score);
        keep(&mut self.shots, other.shots);
        keep(&mut self.trailer, other.trailer);
        self.heroes.extend(other.heroes);
        self.logos.extend(other.logos);
    }
}

pub struct Query<'a> {
    pub item_id: &'a str,
    pub name: &'a str,
    /// Console and file name, for emulator games.
    pub rom: Option<(&'a str, &'a str)>,
    pub sgdb_key: Option<&'a str>,
    pub igdb: Option<&'a igdb::Keys>,
    /// Texts in English, the interface language.
    pub english: bool,
}

/// Fetches the details from the internet. Empty when no source knows the game.
pub fn fetch(q: &Query, indexes: &Path) -> Result<GameInfo, Error> {
    let agent = sgdb::agent();
    let mut info = GameInfo::default();
    let mut error = None;
    if let Some((console, file)) = q.rom {
        match console_info(&agent, indexes, console, q.name, file, q.english) {
            Ok(i) => info = i,
            Err(e) => error = Some(e),
        }
    }
    let appid = match sgdb::steam_appid(q.item_id) {
        Some(id) => Ok(id.parse().ok()),
        // On consoles, only an identical name: another edition may be another game.
        None => boxart::steam_search(&agent, q.name, q.rom.is_some()),
    };
    match appid.and_then(|id| id.map_or(Ok(None), |id| steam_info(&agent, id, q.english))) {
        Ok(Some(i)) => info.fill(i),
        Ok(None) => {}
        Err(e) => error = Some(e),
    }
    // IGDB only fills in what the keyless sources do not have.
    let complete = !info.description.is_empty() && !info.genres.is_empty() && !info.shots.is_empty() && !info.developers.is_empty();
    if let Some(keys) = q.igdb.filter(|_| !complete) {
        match igdb::lookup(keys, q.name, q.rom.map(|(console, _)| console), q.english) {
            Ok(found) => info.fill(found.unwrap_or_default()),
            Err(e) => error = Some(e),
        }
    }
    if let Some(key) = q.sgdb_key {
        let client = sgdb::Client::new(key);
        info.heroes.extend(client.art_url("heroes", q.item_id, q.name).ok().flatten());
        info.logos.extend(client.art_url("logos", q.item_id, q.name).ok().flatten());
    }
    match error {
        Some(e) if info == GameInfo::default() => Err(e),
        _ => {
            info.trailer.get_or_insert_default();
            info.english = q.english;
            Ok(info)
        }
    }
}

fn steam_info(agent: &ureq::Agent, appid: u64, english: bool) -> Result<Option<GameInfo>, Error> {
    let language = if english { "english" } else { "brazilian" };
    let url = format!("https://store.steampowered.com/api/appdetails?appids={appid}&l={language}&cc=BR");
    let text = boxart::get(agent, &url)?;
    let json: serde_json::Value =
        serde_json::from_slice(&text).map_err(|e| Error::Other(format!("Steam details: {e}")))?;
    Ok(parse_steam(&json[appid.to_string()], appid))
}

fn parse_steam(json: &serde_json::Value, appid: u64) -> Option<GameInfo> {
    if json["success"] != true {
        return None;
    }
    let data = &json["data"];
    let list = |v: &serde_json::Value, key: Option<&str>| -> Vec<String> {
        let items = v.as_array().into_iter().flatten();
        items.filter_map(|i| key.map_or(i, |k| &i[k]).as_str()).map(String::from).collect()
    };
    let cdn = |file: &str| format!("https://shared.steamstatic.com/store_item_assets/steam/apps/{appid}/{file}");
    let mut heroes = vec![cdn("library_hero.jpg")];
    heroes.extend(data["background_raw"].as_str().map(String::from));
    Some(GameInfo {
        description: shorten(&unescape(data["short_description"].as_str().unwrap_or(""))),
        genres: list(&data["genres"], Some("description")),
        developers: list(&data["developers"], None),
        publishers: list(&data["publishers"], None),
        // In Portuguese, the store writes "9/dez./2020".
        release: data["release_date"]["date"].as_str().unwrap_or("").replace('/', " "),
        score: data["metacritic"]["score"].as_u64(),
        heroes,
        logos: vec![cdn("logo.png")],
        trailer: Some(trailer::addresses(&data["movies"])),
        shots: list(&data["screenshots"], Some("path_full")).into_iter().take(MAX_SHOTS).collect(),
        english: false,
    })
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

/// Cuts long descriptions at the end of a sentence or, failing that, of a word.
pub(crate) fn shorten(text: &str) -> String {
    let text = text.trim();
    let Some((limit, _)) = text.char_indices().nth(MAX_DESCRIPTION) else { return text.into() };
    let cut = &text[..limit];
    match cut.rfind(". ").or_else(|| cut.rfind(".\n")) {
        Some(end) if end > limit / 3 => cut[..=end].into(),
        _ => format!("{}…", cut[..cut.rfind(char::is_whitespace).unwrap_or(limit)].trim_end()),
    }
}

/// Internet file kept on the PC for a month. Without internet, the old one still works.
fn cached_file(agent: &ureq::Agent, url: &str, path: &Path) -> Result<Vec<u8>, Error> {
    let cached = fs::read(path).ok();
    let fresh = fs::metadata(path)
        .and_then(|m| m.modified())
        .is_ok_and(|t| t.elapsed().unwrap_or_default() < FILE_MAX_AGE);
    match cached {
        Some(bytes) if fresh => Ok(bytes),
        cached => match boxart::get(agent, url) {
            Ok(bytes) => {
                path.parent().map(fs::create_dir_all).transpose().and_then(|_| fs::write(path, &bytes)).ok();
                Ok(bytes)
            }
            Err(e) => cached.ok_or(e),
        },
    }
}

fn console_info(
    agent: &ureq::Agent,
    indexes: &Path,
    console: &str,
    name: &str,
    file: &str,
    english: bool,
) -> Result<GameInfo, Error> {
    let mut info = GameInfo::default();
    for set in boxart::sets(console) {
        let index = set.index(agent, indexes)?;
        let keys: Vec<String> =
            boxart::matches(&index, name, boxart::region(file)).iter().map(|e| e.key.to_string()).collect();
        if keys.is_empty() {
            continue;
        }
        match set {
            Set::GameTdb(s) => {
                let url = format!("https://www.gametdb.com/{s}tdb.zip");
                let xml = unzip(&cached_file(agent, &url, &indexes.join(format!("gametdb_{s}.zip")))?)?;
                for key in &keys {
                    info.fill(parse_gametdb(&xml, key, english).unwrap_or_default());
                }
            }
            Set::Libretro(s) => info.fill(libretro_info(agent, indexes, s, &keys[0], english)),
        }
    }
    Ok(info)
}

fn libretro_info(agent: &ureq::Agent, indexes: &Path, set: &str, image: &str, english: bool) -> GameInfo {
    let system = boxart::encode(&set.replace('_', " "));
    let field = |kind: &str| -> Option<String> {
        let url =
            format!("https://raw.githubusercontent.com/libretro/libretro-database/master/metadat/{kind}/{system}.dat");
        let dat = cached_file(agent, &url, &indexes.join(format!("libretro_{set}_{kind}.dat"))).ok()?;
        parse_dat(&String::from_utf8_lossy(&dat), image.trim_end_matches(".png"), kind, english)
    };
    let key = boxart::encode(image);
    GameInfo {
        genres: field("genre").into_iter().collect(),
        developers: field("developer").into_iter().collect(),
        publishers: field("publisher").into_iter().collect(),
        release: field("releaseyear").unwrap_or_default(),
        shots: ["Named_Snaps", "Named_Titles"]
            .iter()
            .map(|dir| format!("https://raw.githubusercontent.com/libretro-thumbnails/{set}/HEAD/{dir}/{key}"))
            .collect(),
        ..GameInfo::default()
    }
}

fn unzip(bytes: &[u8]) -> Result<String, Error> {
    let fail = |e: &dyn std::fmt::Display| Error::Other(format!("GameTDB list: {e}"));
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| fail(&e))?;
    let mut text = Vec::new();
    // The limit avoids filling memory if the file was tampered with.
    let file = zip.by_index(0).map_err(|e| fail(&e))?;
    file.take(300 * 1024 * 1024).read_to_end(&mut text).map_err(|e| fail(&e))?;
    Ok(String::from_utf8_lossy(&text).into_owned())
}

/// A game's info in the GameTDB XML. Without Portuguese text, English is used.
fn parse_gametdb(xml: &str, id: &str, english: bool) -> Option<GameInfo> {
    let at = xml.find(&format!("<id>{id}</id>"))?;
    let game = &xml[at..at + xml[at..].find("</game>")?];
    let between = |text: &str, open: &str, close: &str| -> Option<String> {
        let start = text.find(open)? + open.len();
        Some(unescape(text[start..start + text[start..].find(close)?].trim())).filter(|t| !t.is_empty())
    };
    let synopsis = |lang: &str| {
        let locale = &game[game.find(&format!("<locale lang=\"{lang}\">"))?..];
        between(&locale[..locale.find("</locale>")?], "<synopsis>", "</synopsis>")
    };
    let date = |part: &str| {
        let tag = between(game, "<date ", "/>")?;
        between(&tag, &format!("{part}=\""), "\"")?.parse::<usize>().ok()
    };
    let release = match (date("day"), date("month").and_then(|m| month(m, english)), date("year")) {
        (Some(d), Some(m), Some(y)) if d > 0 => format!("{d} {m} {y}"),
        (_, _, Some(y)) => y.to_string(),
        _ => String::new(),
    };
    Some(GameInfo {
        description: shorten(&Some("PT").filter(|_| !english).and_then(synopsis).or_else(|| synopsis("EN")).unwrap_or_default()),
        genres: between(game, "<genre>", "</genre>").map_or(Vec::new(), |g| g.split(',').map(|g| genre(g, english)).collect()),
        developers: between(game, "<developer>", "</developer>").into_iter().collect(),
        publishers: between(game, "<publisher>", "</publisher>").into_iter().collect(),
        release,
        ..GameInfo::default()
    })
}

/// Genres in Portuguese, or as received if the info is in English; uncommon ones stay as received, capitalized.
pub(crate) fn genre(name: &str, english: bool) -> String {
    let name = name.trim().to_lowercase();
    let translated = match name.as_str() {
        "role-playing" | "role-playing (rpg)" => "RPG",
        _ if !english => pt::genre(&name),
        _ => "",
    };
    if !translated.is_empty() {
        return translated.into();
    }
    let mut chars = name.chars();
    chars.next().map_or(String::new(), |c| c.to_uppercase().chain(chars).collect())
}

/// Field of a game in a libretro `.dat`: the block has `comment "<title>"` and `<field> "<value>"`.
fn parse_dat(dat: &str, title: &str, kind: &str, english: bool) -> Option<String> {
    let mut found = false;
    for line in dat.lines().map(str::trim) {
        let value = |key: &str| line.strip_prefix(key)?.trim().trim_matches('"').into();
        let value = |key: &str| -> Option<&str> { value(key) };
        if let Some(comment) = value("comment ") {
            // In image names, characters forbidden in files become "_".
            found = comment.chars().count() == title.chars().count()
                && comment.chars().zip(title.chars()).all(|(a, b)| a == b || b == '_');
        } else if found {
            if let Some(v) = value(&format!("{kind} ")) {
                return Some(if kind == "genre" { genre(v, english) } else { v.into() });
            }
        }
    }
    None
}

/// A game's images already on the PC.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Media {
    pub hero: Option<PathBuf>,
    pub logo: Option<PathBuf>,
    pub shots: Vec<PathBuf>,
}

/// Folder of an item's images.
pub fn media_dir(root: &Path, item_id: &str) -> PathBuf {
    root.join(sgdb::file_stem(item_id))
}

/// What was already downloaded and, for the background art and the logo, what the Steam client already has.
pub fn local_media(dir: &Path, steam_root: &Path, item_id: &str) -> Media {
    let steam = |name: &str| steam::find_image(steam_root, sgdb::steam_appid(item_id)?, &[name]);
    Media {
        hero: steam("library_hero.jpg").or_else(|| sgdb::cached_cover(dir, "hero")),
        logo: steam("logo.png").or_else(|| sgdb::cached_cover(dir, "logo")),
        shots: (0..MAX_SHOTS).filter_map(|n| sgdb::cached_cover(dir, &format!("shot{n}"))).collect(),
    }
}

/// Downloads the missing images, several at a time. One failing does not stop the others.
pub fn download_media(info: &GameInfo, dir: &Path, have: &Media) {
    let agent = sgdb::agent();
    let first = |urls: &[String], name: &str| {
        if sgdb::cached_cover(dir, name).is_none() {
            urls.iter().any(|u| matches!(sgdb::download_image(&agent, u, dir, name), Ok(Some(_))));
        }
    };
    let first = &first;
    std::thread::scope(|s| {
        if have.hero.is_none() {
            s.spawn(|| first(&info.heroes, "hero"));
        }
        if have.logo.is_none() {
            s.spawn(|| first(&info.logos, "logo"));
        }
        for (n, url) in info.shots.iter().take(MAX_SHOTS).enumerate() {
            s.spawn(move || first(std::slice::from_ref(url), &format!("shot{n}")));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_steam_details() {
        let json = serde_json::json!({"success": true, "data": {
            "short_description": "Action &amp; adventure", "genres": [{"id": "3", "description": "RPG"}],
            "developers": ["A"], "publishers": ["B"], "release_date": {"date": "9/dez./2020"},
            "metacritic": {"score": 86}, "background_raw": "https://x/bg.jpg",
            "screenshots": [{"path_full": "https://x/1.jpg"}]}});
        let info = parse_steam(&json, 7).unwrap();
        assert_eq!(info.description, "Action & adventure");
        assert_eq!(info.genres, ["RPG"]);
        assert_eq!(info.release, "9 dez. 2020");
        assert_eq!(info.score, Some(86));
        assert_eq!(info.heroes.len(), 2);
        assert_eq!(info.shots, ["https://x/1.jpg"]);
        assert_eq!(parse_steam(&serde_json::json!({"success": false}), 7), None);
    }

    #[test]
    fn reads_gametdb() {
        let xml = "<game name=\"X\"><id>AAAA</id><developer>Other</developer></game>\
            <game name=\"Luigi\"><id>AG3JA</id><locale lang=\"EN\"><title>L</title><synopsis>Catch &amp; go</synopsis></locale>\
            <developer>Next Level</developer><publisher>Nintendo</publisher><date year=\"2019\" month=\"10\" day=\"31\"/>\
            <genre>action,adventure,stealth</genre></game>";
        let info = parse_gametdb(xml, "AG3JA", false).unwrap();
        assert_eq!(info.description, "Catch & go");
        assert_eq!(info.genres, ["Ação", "Aventura", "Stealth"]);
        assert_eq!(info.developers, ["Next Level"]);
        assert_eq!(info.release, "31 out. 2019");
        assert_eq!(parse_gametdb(xml, "ZZZZ", false), None);
        let info = parse_gametdb(xml, "AG3JA", true).unwrap();
        assert_eq!((info.genres[0].as_str(), info.release.as_str()), ("Action", "31 Oct 2019"));
    }

    #[test]
    fn reads_libretro_dat() {
        let dat = "game (\n\tcomment \"A & B (USA)\"\n\tgenre \"Sports\"\n)\ngame (\n\tcomment \"C (USA)\"\n\tgenre \"Action\"\n\treleaseyear 1999\n)";
        assert_eq!(parse_dat(dat, "A _ B (USA)", "genre", false).as_deref(), Some("Esportes"));
        assert_eq!(parse_dat(dat, "C (USA)", "genre", false).as_deref(), Some("Ação"));
        assert_eq!(parse_dat(dat, "C (USA)", "releaseyear", false).as_deref(), Some("1999"));
        assert_eq!(parse_dat(dat, "C (Japan)", "genre", false), None);
    }

    #[test]
    fn fills_only_what_is_missing_and_shortens() {
        let mut a = GameInfo { description: "mine".into(), ..GameInfo::default() };
        a.fill(GameInfo { description: "other".into(), release: "1999".into(), ..GameInfo::default() });
        assert_eq!((a.description.as_str(), a.release.as_str()), ("mine", "1999"));
        let long = format!("{} End. {}", "word".repeat(100), "a ".repeat(500));
        assert!(shorten(&long).ends_with("End."));
        assert_eq!(shorten(" short "), "short");
    }
}
