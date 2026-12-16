//! Covers for console games without a key: GameTDB (Switch, Wii U, Wii, DS, 3DS)
//! and the libretro-thumbnails collection. Each collection's list is kept on the PC, so
//! looking again for a game without a cover uses no internet.

use crate::sgdb::{self, Error};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

const INDEX_MAX_AGE: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// How many images to try per collection before giving up.
const MAX_TRIES: usize = 8;

pub(crate) enum Set {
    /// System name on GameTDB.
    GameTdb(&'static str),
    /// Repository at github.com/libretro-thumbnails.
    Libretro(&'static str),
}

pub(crate) fn sets(console: &str) -> &'static [Set] {
    use Set::*;
    match console {
        "switch" => &[GameTdb("switch")],
        // DS games converted to Wii U only have covers in the DS collection.
        "wiiu" => &[GameTdb("wiiu"), GameTdb("ds")],
        "wii" => &[GameTdb("wii"), Libretro("Nintendo_-_Wii")],
        "nds" => &[GameTdb("ds"), Libretro("Nintendo_-_Nintendo_DS")],
        "3ds" => &[GameTdb("3ds"), Libretro("Nintendo_-_Nintendo_3DS")],
        "nes" => &[Libretro("Nintendo_-_Nintendo_Entertainment_System")],
        "snes" => &[Libretro("Nintendo_-_Super_Nintendo_Entertainment_System")],
        "n64" => &[Libretro("Nintendo_-_Nintendo_64")],
        "gc" => &[Libretro("Nintendo_-_GameCube")],
        "gb" => &[Libretro("Nintendo_-_Game_Boy")],
        "gbc" => &[Libretro("Nintendo_-_Game_Boy_Color")],
        "gba" => &[Libretro("Nintendo_-_Game_Boy_Advance")],
        "ps1" => &[Libretro("Sony_-_PlayStation")],
        "ps2" => &[Libretro("Sony_-_PlayStation_2")],
        "psp" => &[Libretro("Sony_-_PlayStation_Portable")],
        "ms" => &[Libretro("Sega_-_Master_System_-_Mark_III")],
        "md" => &[Libretro("Sega_-_Mega_Drive_-_Genesis")],
        "saturn" => &[Libretro("Sega_-_Saturn")],
        "dc" => &[Libretro("Sega_-_Dreamcast")],
        "ps3" => &[Libretro("Sony_-_PlayStation_3")],
        "arcade" => &[Libretro("FBNeo_-_Arcade_Games")],
        "neogeo" => &[Libretro("SNK_-_Neo_Geo")],
        "atari2600" => &[Libretro("Atari_-_2600")],
        "xbox" => &[Libretro("Microsoft_-_Xbox")],
        "xbox360" => &[Libretro("Microsoft_-_Xbox_360")],
        "gg" => &[Libretro("Sega_-_Game_Gear")],
        "segacd" => &[Libretro("Sega_-_Mega-CD_-_Sega_CD")],
        "32x" => &[Libretro("Sega_-_32X")],
        "vb" => &[Libretro("Nintendo_-_Virtual_Boy")],
        "ngp" => &[Libretro("SNK_-_Neo_Geo_Pocket_Color")],
        "ws" => &[Libretro("Bandai_-_WonderSwan_Color")],
        "atari7800" => &[Libretro("Atari_-_7800")],
        "lynx" => &[Libretro("Atari_-_Lynx")],
        "jaguar" => &[Libretro("Atari_-_Jaguar")],
        "3do" => &[Libretro("The_3DO_Company_-_3DO")],
        "pce" => &[Libretro("NEC_-_PC_Engine_-_TurboGrafx_16")],
        _ => &[],
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Region {
    Usa,
    Europe,
    Japan,
}

/// Region in the file name tags: `(U)`, `(USA)`, `[EUR]`, `(Japan)`…
pub(crate) fn region(file: &str) -> Option<Region> {
    file.split(['(', '[', ')', ']', ',']).skip(1).find_map(|tag| match tag.trim().to_lowercase().as_str() {
        "u" | "us" | "usa" | "world" | "ju" | "ue" => Some(Region::Usa),
        "e" | "eu" | "eur" | "europe" => Some(Region::Europe),
        "j" | "jp" | "jpn" | "japan" => Some(Region::Japan),
        _ => None,
    })
}

/// Common form to compare titles: no accents, punctuation, articles, tags or "Version".
pub(crate) fn normalize(title: &str) -> String {
    let mut plain = String::new();
    for c in title.chars().flat_map(char::to_lowercase) {
        match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => plain.push('a'),
            'é' | 'è' | 'ê' | 'ë' => plain.push('e'),
            'í' | 'ì' | 'î' | 'ï' => plain.push('i'),
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'ō' => plain.push('o'),
            'ú' | 'ù' | 'û' | 'ü' | 'ū' => plain.push('u'),
            'ç' => plain.push('c'),
            'ñ' => plain.push('n'),
            'ⅱ' => plain.push_str("ii"),
            'ⅲ' => plain.push_str("iii"),
            'ⅳ' => plain.push_str("iv"),
            'ⅴ' => plain.push('v'),
            'ⅵ' => plain.push_str("vi"),
            '&' => plain.push_str(" and "),
            '\'' | '’' | '.' | '®' | '™' => {}
            c if c.is_alphanumeric() => plain.push(c),
            _ => plain.push(' '),
        }
    }
    plain.split_whitespace().filter(|w| !matches!(*w, "the" | "version")).collect::<Vec<_>>().join(" ")
}

/// One index line: the image key in the collection and the title with its tags.
pub(crate) struct Entry<'a> {
    pub key: &'a str,
    title: &'a str,
}

fn parse_index(text: &str) -> impl Iterator<Item = Entry<'_>> {
    text.lines().filter_map(|l| l.split_once('\t')).map(|(key, title)| Entry { key, title })
}

/// Title without the tags in parentheses or brackets.
fn bare(title: &str) -> &str {
    title[..title.find(['(', '[']).filter(|i| *i > 0).unwrap_or(title.len())].trim()
}

/// Candidates from best to worst: same region, then USA and Europe, and fewer extra tags.
pub(crate) fn matches<'a>(index: &'a str, name: &str, wanted: Option<Region>) -> Vec<Entry<'a>> {
    let exact = normalize(name);
    let mut found: Vec<Entry> = parse_index(index).filter(|e| normalize(bare(e.title)) == exact).collect();
    if found.is_empty() {
        // Extra subtitle in the file ("Game - Edition X"): accepts the short title only in the same region.
        if let (Some((short, _)), Some(_)) = (name.split_once(" - "), wanted) {
            let short = normalize(short);
            found = parse_index(index)
                .filter(|e| region(e.title) == wanted && normalize(bare(e.title)) == short)
                .collect();
        }
    }
    found.sort_by_key(|e| {
        let by_region = match region(e.title) {
            r if r.is_some() && r == wanted => 0,
            Some(Region::Usa) | None => 1,
            Some(Region::Europe) => 2,
            Some(Region::Japan) => 3,
        };
        (by_region, e.title.len())
    });
    found
}

pub(crate) fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Downloads a file, with a generic program name and a size limit.
pub(crate) fn get(agent: &ureq::Agent, url: &str) -> Result<Vec<u8>, Error> {
    agent
        .get(url)
        .header("User-Agent", "CLauncher")
        .call()
        .and_then(|mut r| r.body_mut().with_config().limit(40 * 1024 * 1024).read_to_vec())
        .map_err(|e| Error::Other(format!("no answer from the server: {e}")))
}

impl Set {
    fn index_name(&self) -> String {
        match self {
            Set::GameTdb(s) => format!("gametdb_{s}.tsv"),
            Set::Libretro(s) => format!("libretro_{s}.tsv"),
        }
    }

    /// Downloads the title list and converts it to `key<TAB>title` lines.
    fn fetch_index(&self, agent: &ureq::Agent) -> Result<String, Error> {
        let get = |url: &str| get(agent, url).map(|b| String::from_utf8_lossy(&b).into_owned());
        match self {
            Set::GameTdb(s) => Ok(gametdb_index(&get(&format!("https://www.gametdb.com/{s}tdb.txt?LANG=EN"))?)),
            Set::Libretro(s) => libretro_index(&get(&format!(
                "https://api.github.com/repos/libretro-thumbnails/{s}/git/trees/HEAD:Named_Boxarts"
            ))?)
            .ok_or_else(|| Error::Other("cover list: unexpected answer".into())),
        }
    }

    pub(crate) fn index(&self, agent: &ureq::Agent, dir: &Path) -> Result<String, Error> {
        let path = dir.join(self.index_name());
        let cached = fs::read_to_string(&path).ok();
        let fresh = fs::metadata(&path)
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().unwrap_or_default() < INDEX_MAX_AGE);
        match cached {
            Some(text) if fresh => Ok(text),
            cached => match self.fetch_index(agent) {
                Ok(text) => {
                    fs::create_dir_all(dir).and_then(|_| fs::write(&path, &text)).ok();
                    Ok(text)
                }
                // Without internet, the old list still works.
                Err(e) => cached.ok_or(e),
            },
        }
    }

    /// Possible image addresses, from largest to smallest.
    fn urls(&self, key: &str) -> Vec<String> {
        match self {
            Set::GameTdb(s) => {
                // The fourth letter of the code is the region, except on Switch.
                let region = match key.as_bytes().get(3) {
                    Some(b'J') if *s != "switch" => "JA",
                    Some(b'P') if *s != "switch" => "EN",
                    _ => "US",
                };
                ["coverHQ", "coverM", "cover"]
                    .iter()
                    .map(|size| format!("https://art.gametdb.com/{s}/{size}/{region}/{}.jpg", encode(key)))
                    .collect()
            }
            Set::Libretro(s) => vec![format!(
                "https://raw.githubusercontent.com/libretro-thumbnails/{s}/HEAD/Named_Boxarts/{}",
                encode(key)
            )],
        }
    }
}

/// `ID = Title`, with a header line.
fn gametdb_index(text: &str) -> String {
    text.lines()
        .filter_map(|l| l.split_once(" = "))
        .filter(|(id, _)| *id != "TITLES")
        .map(|(id, title)| format!("{}\t{}\n", id.trim(), title.trim()))
        .collect()
}

fn libretro_index(json: &str) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(json).ok()?;
    let files = json["tree"].as_array()?.iter().filter_map(|f| f["path"].as_str());
    Some(files.filter_map(|p| Some(format!("{p}\t{}\n", p.strip_suffix(".png")?))).collect())
}

/// Downloads the cover of a console game. `None` when no collection has it.
pub fn download_cover(
    covers: &Path,
    indexes: &Path,
    item_id: &str,
    console: &str,
    name: &str,
    file: &str,
) -> Result<Option<PathBuf>, Error> {
    let agent = sgdb::agent();
    let mut error = None;
    for set in sets(console) {
        let index = match set.index(&agent, indexes) {
            Ok(i) => i,
            Err(e) => {
                error = Some(e);
                continue;
            }
        };
        let urls = matches(&index, name, region(file)).into_iter().flat_map(|e| set.urls(e.key));
        for url in urls.take(MAX_TRIES) {
            match sgdb::download_image(&agent, &url, covers, item_id) {
                Ok(Some(path)) => return Ok(Some(path)),
                Ok(None) => {}
                Err(e) => error = Some(e),
            }
        }
    }
    error.map_or(Ok(None), Err)
}

/// Title without the edition name, which varies between stores.
fn without_edition(title: &str) -> String {
    let mut t = normalize(title);
    for end in ["complete edition", "definitive edition", "game of year edition", "goty edition", "20 year celebration", "standard edition"] {
        if let Some(short) = t.strip_suffix(end) {
            t = short.trim().to_string();
        }
    }
    t
}

/// Steam number of the game with this name: identical or, failing that, the same game in another edition.
fn steam_match(json: &serde_json::Value, name: &str, exact_only: bool) -> Option<u64> {
    let items = json["items"].as_array()?;
    let by = |same: &dyn Fn(&str) -> bool| {
        items.iter().find(|i| i["name"].as_str().is_some_and(same)).and_then(|i| i["id"].as_u64())
    };
    let (exact, short) = (normalize(name), without_edition(name));
    if short.is_empty() {
        return None;
    }
    let found = by(&|n| normalize(n) == exact);
    if exact_only { found } else { found.or_else(|| by(&|n| without_edition(n) == short)) }
}

/// Searches the Steam store for a game by name and returns its number.
pub(crate) fn steam_search(agent: &ureq::Agent, name: &str, exact_only: bool) -> Result<Option<u64>, Error> {
    let term = encode(&without_edition(name));
    let body = get(agent, &format!("https://store.steampowered.com/api/storesearch/?l=english&cc=US&term={term}"))?;
    let json = serde_json::from_slice(&body).map_err(|e| Error::Other(format!("Steam search: {e}")))?;
    Ok(steam_match(&json, name, exact_only))
}

/// Public Steam cover for a game from another store. Only the game's name is sent.
pub fn steam_cover(covers: &Path, item_id: &str, name: &str) -> Result<Option<PathBuf>, Error> {
    let agent = sgdb::agent();
    let Some(app) = steam_search(&agent, name, false)? else { return Ok(None) };
    for file in ["library_600x900_2x.jpg", "library_600x900.jpg"] {
        let url = format!("https://shared.steamstatic.com/store_item_assets/steam/apps/{app}/{file}");
        if let Some(path) = sgdb::download_image(&agent, &url, covers, item_id)? {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_steam_names() {
        let json = serde_json::json!({"items": [
            {"id": 1, "name": "EVE Online: Starter pack"}, {"id": 2, "name": "EVE Online"},
            {"id": 3, "name": "Shadow of the Tomb Raider: Definitive Edition"}, {"id": 4, "name": "The Witcher® 3: Wild Hunt"}]});
        assert_eq!(steam_match(&json, "EVE Online", true), Some(2));
        assert_eq!(steam_match(&json, "Shadow of the Tomb Raider Definitive Edition", false), Some(3));
        assert_eq!(steam_match(&json, "The Witcher 3 Wild Hunt - Game of the Year Edition", false), Some(4));
        assert_eq!(steam_match(&json, "The Witcher 3 Wild Hunt - Game of the Year Edition", true), None);
        assert_eq!(steam_match(&json, "Tibia", false), None);
    }

    const N64: &str = r#"{"tree":[
        {"path":"Bomberman 64 (USA).png"},{"path":"Bomberman 64 (Japan).png"},
        {"path":"Killer Instinct Gold (USA) (Rev 2).png"},{"path":"Killer Instinct Gold (USA).png"},{"path":"Killer Instinct Gold (Europe).png"},
        {"path":"Legend of Zelda, The - Ocarina of Time - Master Quest (Europe) (GameCube).png"},
        {"path":"README.md"}]}"#;

    fn first(index: &str, name: &str, file: &str) -> Option<String> {
        matches(index, name, region(file)).first().map(|e| e.key.to_string())
    }

    #[test]
    fn matches_libretro_titles() {
        let index = libretro_index(N64).unwrap();
        let find = |name: &str, file: &str| first(&index, name, file);
        assert_eq!(find("Killer Instinct Gold", "Killer (U) (V1.2) [!].z64").unwrap(), "Killer Instinct Gold (USA).png");
        assert_eq!(find("Killer Instinct Gold", "Killer (E).z64").unwrap(), "Killer Instinct Gold (Europe).png");
        assert_eq!(
            find("The Legend of Zelda - Ocarina of Time - Master Quest", "Zelda (E) [!].z64").unwrap(),
            "Legend of Zelda, The - Ocarina of Time - Master Quest (Europe) (GameCube).png"
        );
        assert_eq!(find("Bomberman 64 - Arcade Edition", "B (J).n64").unwrap(), "Bomberman 64 (Japan).png");
        assert_eq!(find("Bomberman 64 - Arcade Edition", "B.n64"), None, "without a region, takes no chances");
        assert_eq!(find("Mario", "Mario (U).z64"), None);
    }

    #[test]
    fn matches_gametdb_titles() {
        let index = gametdb_index(
            "TITLES = https://www.gametdb.com (type: Switch)\nALZAA = Pokémon Sword\nALZ21 = Pokémon Sword and Pokémon Shield Double Pack\nAM7NA = Shin Megami Tensei V\nAR3NA = The Legend of Zelda: Link's Awakening\n",
        );
        assert_eq!(first(&index, "Pokemon Sword", "").unwrap(), "ALZAA");
        assert_eq!(first(&index, "SHIN MEGAMI TENSEI Ⅴ", "").unwrap(), "AM7NA");
        assert_eq!(first(&index, "The Legend of Zelda Links Awakening", "").unwrap(), "AR3NA");
        assert_eq!(first(&index, "TITLES", ""), None);
        let ds = gametdb_index("ADAE = Pokemon: Diamond Version\nADAJ = Pocket Monsters: Diamond\n");
        assert_eq!(first(&ds, "Pokemon Diamond", "").unwrap(), "ADAE");
        assert_eq!(Set::GameTdb("wiiu").urls("AMKP01")[0], "https://art.gametdb.com/wiiu/coverHQ/EN/AMKP01.jpg");
    }
}
