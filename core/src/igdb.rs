//! IGDB info and covers, for games from any store or console. Uses the free application
//! the person creates on Twitch; without it, nothing here is called.

use crate::boxart;
use crate::info::{self, GameInfo};
use crate::sgdb::{self, Error};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const TOKEN: &str = "https://id.twitch.tv/oauth2/token";
const GAMES: &str = "https://api.igdb.com/v4/games";
const PC: &[u64] = &[6];

/// The authorization lasts for weeks; one each time the app opens is enough.
static AUTH: Mutex<Option<(String, String, Instant)>> = Mutex::new(None);

pub struct Keys {
    pub id: String,
    pub secret: String,
}

fn token(agent: &ureq::Agent, keys: &Keys) -> Result<String, Error> {
    let mut auth = AUTH.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, token, _)) = auth.as_ref().filter(|(id, _, until)| *id == keys.id && Instant::now() < *until) {
        return Ok(token.clone());
    }
    // The keys go in the body, never in the address, and error messages do not repeat them.
    let form = [("client_id", keys.id.as_str()), ("client_secret", &keys.secret), ("grant_type", "client_credentials")];
    let text = match agent.post(TOKEN).send_form(form).and_then(|mut r| r.body_mut().read_to_string()) {
        Ok(text) => text,
        Err(ureq::Error::StatusCode(400 | 401 | 403)) => return Err(Error::Other("Twitch refused the Client ID or the Client Secret".into())),
        Err(_) => return Err(Error::Other("could not reach Twitch".into())),
    };
    let json: Value = serde_json::from_str(&text).unwrap_or_default();
    let token = json["access_token"].as_str().ok_or_else(|| Error::Other("unexpected answer from Twitch".into()))?;
    let lasts = Duration::from_secs(json["expires_in"].as_u64().unwrap_or(3600).saturating_sub(60));
    *auth = Some((keys.id.clone(), token.into(), Instant::now() + lasts));
    Ok(token.into())
}

/// Asks IGDB one question in its query language. An answer that is not a list is an error, never "nothing found".
pub(crate) fn query(keys: &Keys, endpoint: &str, body: &str) -> Result<Vec<Value>, Error> {
    let agent = sgdb::agent();
    let token = token(&agent, keys)?;
    let sent = agent
        .post(format!("https://api.igdb.com/v4/{endpoint}"))
        .header("Client-ID", &keys.id)
        .header("Authorization", format!("Bearer {token}"))
        .send(body);
    let text = match sent.and_then(|mut r| r.body_mut().read_to_string()) {
        Ok(text) => text,
        Err(ureq::Error::StatusCode(401)) => {
            *AUTH.lock().unwrap_or_else(|e| e.into_inner()) = None;
            return Err(Error::Other("IGDB refused the keys".into()));
        }
        Err(_) => return Err(Error::Other("could not reach IGDB".into())),
    };
    match serde_json::from_str(&text) {
        Ok(Value::Array(list)) => Ok(list),
        _ => Err(Error::Other("unexpected answer from IGDB".into())),
    }
}

/// Text that can go between quotes in a query.
pub(crate) fn quoted(text: &str) -> String {
    text.chars().filter(|c| !matches!(c, '"' | '\\' | ';') && !c.is_control()).collect::<String>().trim().to_string()
}

/// Checks the keys by asking for a new authorization.
pub fn check(keys: &Keys) -> Result<(), Error> {
    *AUTH.lock().unwrap_or_else(|e| e.into_inner()) = None;
    token(&sgdb::agent(), keys).map(drop)
}

/// Console numbers on IGDB.
fn platforms(console: &str) -> &'static [u64] {
    match console {
        "nes" => &[18, 99],
        "snes" => &[19, 58],
        "n64" => &[4],
        "gc" => &[21],
        "wii" => &[5],
        "wiiu" => &[41],
        "switch" => &[130],
        "gb" => &[33],
        "gbc" => &[22],
        "gba" => &[24],
        "nds" => &[20, 159],
        "3ds" => &[37, 137],
        "vb" => &[87],
        "ps1" => &[7],
        "ps2" => &[8],
        "ps3" => &[9],
        "psp" => &[38],
        "ms" => &[64],
        "gg" => &[35],
        "md" => &[29],
        "segacd" => &[78],
        "32x" => &[30],
        "saturn" => &[32],
        "dc" => &[23],
        "xbox" => &[11],
        "xbox360" => &[12],
        "arcade" => &[52],
        "neogeo" => &[80, 79],
        "ngp" => &[119, 120],
        "ws" => &[57, 123],
        "atari2600" => &[59],
        "atari7800" => &[60],
        "lynx" => &[61],
        "jaguar" => &[62],
        "3do" => &[50],
        "pce" => &[86, 150],
        _ => &[],
    }
}

/// The game with the same name, on the right console. On PC, accepts a game from another platform.
fn pick<'a>(games: &'a Value, name: &str, console: Option<&str>) -> Option<&'a Value> {
    let wanted = boxart::normalize(name);
    if wanted.is_empty() {
        return None;
    }
    let on = |g: &Value, ids: &[u64]| g["platforms"].as_array().into_iter().flatten().filter_map(Value::as_u64).any(|p| ids.contains(&p));
    let ids = console.map_or(PC, platforms);
    let same = |v: &Value| v.as_str().is_some_and(|n| boxart::normalize(n) == wanted);
    let named = |g: &&Value| same(&g["name"]) || g["alternative_names"].as_array().into_iter().flatten().any(|a| same(&a["name"]));
    let mut found: Vec<&Value> = games.as_array()?.iter().filter(named).filter(|g| console.is_none() || ids.is_empty() || on(g, ids)).collect();
    // Platform first, then the main name and, in a tie, the game with the most ratings.
    found.sort_by_key(|g| (!on(g, ids), !same(&g["name"]), std::cmp::Reverse(g["total_rating_count"].as_u64().unwrap_or(0))));
    found.first().copied()
}

fn search(agent: &ureq::Agent, keys: &Keys, name: &str, console: Option<&str>) -> Result<Option<Value>, Error> {
    let term: String = name.chars().filter(|c| !matches!(c, '"' | '\\' | ';') && !c.is_control()).collect();
    let body = format!(
        "search \"{}\"; fields name,alternative_names.name,platforms,summary,genres.name,involved_companies.developer,\
         involved_companies.publisher,involved_companies.company.name,first_release_date,total_rating,total_rating_count,\
         artworks.image_id,screenshots.image_id,cover.image_id; limit 30;",
        term.trim()
    );
    let token = token(agent, keys)?;
    let sent = agent.post(GAMES).header("Client-ID", &keys.id).header("Authorization", format!("Bearer {token}")).send(body);
    let text = match sent.and_then(|mut r| r.body_mut().read_to_string()) {
        Ok(text) => text,
        Err(ureq::Error::StatusCode(401)) => {
            *AUTH.lock().unwrap_or_else(|e| e.into_inner()) = None;
            return Err(Error::Other("IGDB refused the keys".into()));
        }
        Err(_) => return Err(Error::Other("could not reach IGDB".into())),
    };
    let json: Value = serde_json::from_str(&text).unwrap_or_default();
    Ok(pick(&json, name, console).cloned())
}

fn image(id: &Value, size: &str) -> Option<String> {
    let id = id["image_id"].as_str().filter(|i| i.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))?;
    Some(format!("https://images.igdb.com/igdb/image/upload/t_{size}/{id}.jpg"))
}

fn parse(game: &Value, english: bool) -> GameInfo {
    let list = |key: &str| game[key].as_array().into_iter().flatten();
    let makers = |role: &str| -> Vec<String> {
        list("involved_companies").filter(|c| c[role] == true).filter_map(|c| c["company"]["name"].as_str()).map(String::from).collect()
    };
    let images = |key: &str| -> Vec<String> { list(key).filter_map(|i| image(i, "1080p")).collect() };
    let shots = images("screenshots");
    // Without artwork, a screenshot serves as the background.
    let heroes: Vec<String> = images("artworks").into_iter().take(2).chain(shots.first().cloned()).collect();
    GameInfo {
        description: info::shorten(game["summary"].as_str().unwrap_or_default()),
        genres: list("genres").filter_map(|g| g["name"].as_str()).map(|g| info::genre(g, english)).collect(),
        developers: makers("developer"),
        publishers: makers("publisher"),
        release: game["first_release_date"].as_i64().map(|s| date(s, english)).unwrap_or_default(),
        score: None,
        heroes,
        shots: shots.into_iter().take(info::MAX_SHOTS).collect(),
        ..GameInfo::default()
    }
}

/// Seconds since 1970 as "Oct 31, 2019".
fn date(seconds: i64, english: bool) -> String {
    let days = seconds.div_euclid(86_400) + 719_468;
    let era = days.div_euclid(146_097);
    let doe = days.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{day} {} {year}", info::month(month as usize, english).unwrap_or_default())
}

/// Game info, or `None` if IGDB has no game with this name.
pub fn lookup(keys: &Keys, name: &str, console: Option<&str>, english: bool) -> Result<Option<GameInfo>, Error> {
    Ok(search(&sgdb::agent(), keys, name, console)?.as_ref().map(|g| parse(g, english)))
}

pub fn download_cover(keys: &Keys, covers: &Path, item_id: &str, name: &str, console: Option<&str>) -> Result<Option<PathBuf>, Error> {
    let agent = sgdb::agent();
    let game = search(&agent, keys, name, console)?;
    match game.and_then(|g| image(&g["cover"], "cover_big_2x")) {
        Some(url) => sgdb::download_image(&agent, &url, covers, item_id),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_right_platform_and_reads_it() {
        let games = serde_json::json!([
            {"name": "Tetris", "platforms": [18], "total_rating_count": 900},
            {"name": "TETRIS", "platforms": [33], "summary": "Blocks", "first_release_date": 1_572_480_000,
             "genres": [{"name": "Puzzle"}],
             "involved_companies": [{"developer": true, "publisher": false, "company": {"name": "Nintendo"}}],
             "screenshots": [{"image_id": "sc1"}, {"image_id": "../x"}], "cover": {"image_id": "co1"}},
            {"name": "Tetris 2", "platforms": [33]},
            {"name": "Other", "alternative_names": [{"name": "Nickname"}], "platforms": [6]}]);
        let gb = pick(&games, "Tetris", Some("gb")).unwrap();
        let info = parse(gb, false);
        assert_eq!((info.description.as_str(), info.release.as_str()), ("Blocks", "31 out. 2019"));
        assert_eq!((info.genres[0].as_str(), info.developers[0].as_str()), ("Quebra-cabeça", "Nintendo"));
        assert_eq!(info.shots, ["https://images.igdb.com/igdb/image/upload/t_1080p/sc1.jpg"], "a strange name does not become an address");
        assert_eq!(info.heroes.len(), 1);
        assert_eq!(pick(&games, "Tetris", Some("n64")), None, "another console will not do");
        assert_eq!(pick(&games, "Tetris", None).unwrap()["platforms"][0], 18);
        assert_eq!(pick(&games, "nickname", None).unwrap()["name"], "Other");
        assert_eq!(date(0, false), "1 jan. 1970");
        assert_eq!(date(951_782_400, false), "29 fev. 2000");
    }

    #[test]
    fn every_console_has_a_platform() {
        for c in crate::emulators::CONSOLES {
            assert!(!platforms(c.id).is_empty(), "{}", c.id);
        }
    }
}
