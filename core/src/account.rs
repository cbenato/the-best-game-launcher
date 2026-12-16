//! Games in the Steam account that are not installed. Without a key, the ones already opened on this PC,
//! from the client's own files; with the person's Web API key, the full list.

use crate::connector::{Item, ItemKind, Launch, Source};
use crate::sgdb::{self, Error};
use crate::{steam, vdf};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

const API: &str = "https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/";
/// The 64-bit SteamID is the folder number in `userdata` plus this.
const ID_BASE: u64 = 76_561_197_960_265_728;

/// Accounts that have signed in on this PC: number and folder.
fn accounts(root: &Path) -> Vec<(u64, PathBuf)> {
    let dirs = fs::read_dir(root.join("userdata")).into_iter().flatten().flatten();
    dirs.filter_map(|d| Some((d.file_name().to_str()?.parse().ok().filter(|n| *n > 0)?, d.path()))).collect()
}

/// 64-bit SteamIDs of the accounts on this PC.
pub(crate) fn steam_ids(root: &Path) -> Vec<u64> {
    accounts(root).into_iter().map(|(id, _)| ID_BASE + id).collect()
}

fn item(root: &Path, appid: u64, name: &str) -> Item {
    Item {
        id: format!("steam:{appid}"),
        source: Source::Steam,
        kind: ItemKind::Game,
        name: name.into(),
        install_dir: None,
        size_bytes: None,
        launch: Launch::default(),
        cover: steam::find_cover(root, &appid.to_string()).map(|p| p.to_string_lossy().into_owned()),
        icon: None,
        console: None,
    }
}

/// Games in the accounts' local history, with the name the client stored.
pub fn local(root: &Path) -> Vec<Item> {
    let mut wanted = HashSet::new();
    for (_, dir) in accounts(root) {
        let Ok(bytes) = fs::read(dir.join("config").join("localconfig.vdf")) else { continue };
        let Ok(v) = vdf::parse(&String::from_utf8_lossy(&bytes)) else { continue };
        let apps = ["UserLocalConfigStore", "Software", "Valve", "Steam", "apps"].iter().try_fold(&v, |v, k| v.get(k));
        wanted.extend(apps.and_then(|a| a.as_map()).into_iter().flatten().filter_map(|(id, _)| id.parse::<u32>().ok()));
    }
    let info = fs::read(root.join("appcache").join("appinfo.vdf")).unwrap_or_default();
    let names = game_names(&info, &wanted).unwrap_or_default();
    names.iter().map(|(id, name)| item(root, u64::from(*id), name)).collect()
}

/// The full list, with the person's key, for each account on this PC.
pub fn online(root: &Path, key: &str) -> Result<Vec<Item>, Error> {
    let agent = sgdb::agent();
    let mut found = BTreeMap::new();
    for (id, _) in accounts(root) {
        let url = format!("{API}?key={}&steamid={}&include_appinfo=1&include_played_free_games=1", key.trim(), ID_BASE + id);
        // The message never includes the address, which contains the key.
        let text = match agent.get(&url).call().and_then(|mut r| r.body_mut().read_to_string()) {
            Ok(t) => t,
            Err(ureq::Error::StatusCode(401 | 403)) => return Err(Error::Other("Steam refused the Web API key".into())),
            Err(ureq::Error::StatusCode(code)) => return Err(Error::Other(format!("Steam answered with error {code}"))),
            Err(_) => return Err(Error::Other("could not reach Steam".into())),
        };
        found.extend(parse_owned(&text));
    }
    Ok(found.iter().map(|(id, name)| item(root, *id, name)).collect())
}

fn parse_owned(text: &str) -> Vec<(u64, String)> {
    let json: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
    let games = json["response"]["games"].as_array().cloned().unwrap_or_default();
    games.iter().filter_map(|g| Some((g["appid"].as_u64()?, g["name"].as_str()?.to_string()))).collect()
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let part = self.bytes.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(part)
    }

    fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|b| u32::from_le_bytes(b.try_into().unwrap_or_default()))
    }

    fn text(&mut self) -> Option<&'a [u8]> {
        let end = self.bytes.get(self.at..)?.iter().position(|b| *b == 0)?;
        let text = self.take(end);
        self.at += 1;
        text
    }
}

/// Game names in `appinfo.vdf` (versions 28 and 29). Programs, DLCs and demos are left out.
fn game_names(bytes: &[u8], wanted: &HashSet<u32>) -> Option<HashMap<u32, String>> {
    let mut r = Reader { bytes, at: 0 };
    let version = r.u32()?;
    r.u32()?;
    // In version 29, keys are positions in a list at the end of the file.
    let keys: Option<Vec<&[u8]>> = match version {
        0x0756_4429 => {
            let at = u64::from_le_bytes(r.take(8)?.try_into().ok()?) as usize;
            let mut table = Reader { bytes, at };
            let count = table.u32()?;
            Some((0..count).map_while(|_| table.text()).collect())
        }
        0x0756_4428 => None,
        _ => return None,
    };
    let mut names = HashMap::new();
    loop {
        let appid = r.u32()?;
        if appid == 0 {
            return Some(names);
        }
        let size = r.u32()? as usize;
        let entry = r.take(size)?;
        // State, dates and checksums come before the data.
        if wanted.contains(&appid) {
            if let Some(name) = entry.get(60..).and_then(|data| game_name(data, keys.as_deref())) {
                names.insert(appid, name);
            }
        }
    }
}

fn game_name(data: &[u8], keys: Option<&[&[u8]]>) -> Option<String> {
    let mut r = Reader { bytes: data, at: 0 };
    let mut path: Vec<&[u8]> = Vec::new();
    let (mut name, mut kind) = (None, None);
    loop {
        let tag = r.take(1)?[0];
        if tag == 8 {
            // The `common` part is closed: the rest does not matter.
            if path.pop()? == b"common" {
                let game = kind.is_some_and(|k: &[u8]| k.eq_ignore_ascii_case(b"game"));
                return name.filter(|_| game).map(|n| String::from_utf8_lossy(n).trim().to_string()).filter(|n| !n.is_empty());
            }
            continue;
        }
        let key = match keys {
            Some(keys) => *keys.get(r.u32()? as usize)?,
            None => r.text()?,
        };
        match tag {
            0 => path.push(key),
            1 => {
                let value = r.text()?;
                if path.last().is_some_and(|p| *p == b"common") {
                    match key {
                        b"name" => name = Some(value),
                        b"type" => kind = Some(value),
                        _ => {}
                    }
                }
            }
            2 | 3 | 4 | 6 => {
                r.take(4)?;
            }
            7 | 10 => {
                r.take(8)?;
            }
            _ => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(appid: u32, name: &str, kind: &str, keys: &mut Vec<&'static str>) -> Vec<u8> {
        let mut key = |k: &'static str| {
            let at = keys.iter().position(|x| *x == k).unwrap_or_else(|| {
                keys.push(k);
                keys.len() - 1
            });
            (at as u32).to_le_bytes()
        };
        let mut data = vec![0; 60];
        data.push(0);
        data.extend(key("appinfo"));
        data.push(2);
        data.extend(key("appid"));
        data.extend(appid.to_le_bytes());
        data.push(0);
        data.extend(key("common"));
        for (k, v) in [("name", name), ("type", kind)] {
            data.push(1);
            data.extend(key(k));
            data.extend(v.as_bytes());
            data.push(0);
        }
        data.extend([8, 8, 8]);
        let mut out = appid.to_le_bytes().to_vec();
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        out
    }

    #[test]
    fn reads_names_from_the_client_cache() {
        let mut keys = Vec::new();
        let mut body = entry(220, "Half-Life 2", "game", &mut keys);
        body.extend(entry(7, "Steam Client", "Config", &mut keys));
        body.extend(entry(400, "Portal", "Game", &mut keys));
        body.extend(0u32.to_le_bytes());
        let mut file = 0x0756_4429u32.to_le_bytes().to_vec();
        file.extend(1u32.to_le_bytes());
        file.extend((16 + body.len() as u64).to_le_bytes());
        file.extend(&body);
        file.extend((keys.len() as u32).to_le_bytes());
        for k in &keys {
            file.extend(k.as_bytes());
            file.push(0);
        }
        let names = game_names(&file, &HashSet::from([220, 7])).unwrap();
        assert_eq!(names, HashMap::from([(220, "Half-Life 2".to_string())]), "only games, and only the requested ones");
        assert!(game_names(&file[..40], &HashSet::from([220])).is_none(), "a truncated file breaks nothing");
    }

    #[test]
    fn reads_the_web_api_answer() {
        let json = r#"{"response":{"game_count":2,"games":[{"appid":10,"name":"Counter-Strike","playtime_forever":32},{"appid":5}]}}"#;
        assert_eq!(parse_owned(json), [(10, "Counter-Strike".to_string())]);
        assert!(parse_owned("{}").is_empty() && parse_owned("<html>").is_empty());
    }

    /// Only on this PC: checks the real format. `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn reads_this_pc() {
        let all = local(Path::new(r"C:\Program Files (x86)\Steam"));
        println!("{} games, {} with a cover: {:?}", all.len(), all.iter().filter(|i| i.cover.is_some()).count(), all.iter().map(|i| &i.name).collect::<Vec<_>>());
        assert!(!all.is_empty());
    }
}
