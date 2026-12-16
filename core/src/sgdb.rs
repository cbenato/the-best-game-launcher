//! SteamGridDB covers: finds the vertical cover by Steam appid, or
//! by exact name in the other stores, and keeps the file on the PC, to download only once.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

const API: &str = "https://www.steamgriddb.com/api/v2";
const IMAGE_DOMAIN: &str = "steamgriddb.com";
const MAX_IMAGE_BYTES: u64 = 15 * 1024 * 1024;
const EXTENSIONS: &[&str] = &["jpg", "png", "webp"];

#[derive(Debug, PartialEq)]
pub enum Error {
    InvalidKey,
    Other(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::InvalidKey => write!(f, "SteamGridDB refused the API key"),
            Error::Other(e) => f.write_str(e),
        }
    }
}

/// appid of a Steam item (`steam:570` → `570`). Digits only, because it becomes a file name and URL.
pub fn steam_appid(item_id: &str) -> Option<&str> {
    item_id
        .strip_prefix("steam:")
        .filter(|a| !a.is_empty() && a.bytes().all(|b| b.is_ascii_digit()))
}

/// Safe file name for an id: `riot:lol.live` → `riot_lol_live`.
pub(crate) fn file_stem(item_id: &str) -> String {
    item_id.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect()
}

/// Cover already downloaded for the item, if any.
pub fn cached_cover(dir: &Path, item_id: &str) -> Option<PathBuf> {
    let stem = file_stem(item_id);
    EXTENSIONS
        .iter()
        .map(|ext| dir.join(format!("{stem}.{ext}")))
        .find(|p| p.is_file())
}

/// TLS and certificates from Windows itself: respects the PC's proxies and antivirus.
pub(crate) fn agent() -> ureq::Agent {
    agent_with(20)
}

/// With another timeout, for large files.
pub(crate) fn agent_with(seconds: u64) -> ureq::Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder().tls_config(tls).timeout_global(Some(Duration::from_secs(seconds))).build().into()
}

/// Downloads an image to the cover cache. `None` if the address does not exist.
pub(crate) fn download_image(
    agent: &ureq::Agent,
    url: &str,
    dir: &Path,
    item_id: &str,
) -> Result<Option<PathBuf>, Error> {
    let response = agent
        .get(url)
        .call()
        .and_then(|mut r| r.body_mut().with_config().limit(MAX_IMAGE_BYTES).read_to_vec());
    let bytes = match response {
        Ok(b) => b,
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(e) => return Err(Error::Other(e.to_string())),
    };
    let ext = image_extension(&bytes)
        .ok_or_else(|| Error::Other("the received file is not an image".into()))?;

    let io = |e: std::io::Error| Error::Other(format!("could not save the cover: {e}"));
    fs::create_dir_all(dir).map_err(io)?;
    // Writes beside it and renames, to never leave half a cover.
    let stem = file_stem(item_id);
    let partial = dir.join(format!("{stem}.part"));
    let path = dir.join(format!("{stem}.{ext}"));
    fs::write(&partial, bytes).map_err(io)?;
    fs::rename(&partial, &path).map_err(io)?;
    Ok(Some(path))
}

/// A SteamGridDB cover, with the thumbnail to show in the list.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct CoverOption {
    pub url: String,
    pub thumb: String,
    pub author: String,
}

pub struct Client {
    agent: ureq::Agent,
    base: String,
    key: String,
    image_allowed: fn(&str) -> bool,
}

impl Client {
    pub fn new(key: &str) -> Self {
        Self::with_base(API, key, is_steamgriddb_image)
    }

    fn with_base(base: &str, key: &str, image_allowed: fn(&str) -> bool) -> Self {
        Self { agent: agent(), base: base.into(), key: key.trim().into(), image_allowed }
    }

    /// Checks the key with a simple lookup.
    pub fn check_key(&self) -> Result<(), Error> {
        self.cover_url("steam/570").map(|_| ())
    }

    /// Address of the top-rated cover, or `None` if the game has no vertical cover.
    /// `game` is `steam/<appid>` or `game/<SteamGridDB id>`.
    fn cover_url(&self, game: &str) -> Result<Option<String>, Error> {
        let json = self.get(&format!("/grids/{game}?dimensions=600x900&types=static"))?;
        Ok(json["data"][0]["url"].as_str().map(String::from))
    }

    /// SteamGridDB id of the game with exactly this name: a wrong cover is worse than none.
    fn find_game(&self, name: &str) -> Result<Option<u64>, Error> {
        let json = self.search(name)?;
        let wanted = normalize(name);
        Ok(json["data"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|g| g["name"].as_str().is_some_and(|n| normalize(n) == wanted))
            .and_then(|g| g["id"].as_u64()))
    }

    fn search(&self, name: &str) -> Result<serde_json::Value, Error> {
        let term: String = name
            .bytes()
            .map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") })
            .collect();
        self.get(&format!("/search/autocomplete/{term}"))
    }

    /// Queries the API. A 404 becomes `null`: the game does not exist there.
    fn get(&self, path: &str) -> Result<serde_json::Value, Error> {
        let url = format!("{}{path}", self.base);
        let response = self
            .agent
            .get(&url)
            .header("Authorization", format!("Bearer {}", self.key))
            .call();
        let mut response = match response {
            Ok(r) => r,
            Err(ureq::Error::StatusCode(401 | 403)) => return Err(Error::InvalidKey),
            Err(ureq::Error::StatusCode(404)) => return Ok(serde_json::Value::Null),
            Err(e) => return Err(Error::Other(e.to_string())),
        };
        let text = response.body_mut().read_to_string().map_err(|e| Error::Other(e.to_string()))?;
        serde_json::from_str(&text).map_err(|_| Error::Other("unexpected answer".into()))
    }

    /// Address of a game's art: `heroes` (background) or `logos`.
    pub fn art_url(&self, kind: &str, item_id: &str, name: &str) -> Result<Option<String>, Error> {
        let Some(game) = self.game(item_id, name)? else { return Ok(None) };
        let json = self.get(&format!("/{kind}/{game}?types=static"))?;
        Ok(json["data"][0]["url"].as_str().filter(|u| (self.image_allowed)(u)).map(String::from))
    }

    /// Covers for the person to choose from. With `term`, searches another name and accepts the first result.
    pub fn cover_options(&self, item_id: &str, name: &str, term: Option<&str>) -> Result<Vec<CoverOption>, Error> {
        let game = match term {
            Some(term) => self.search(term)?["data"][0]["id"].as_u64().map(|id| format!("game/{id}")),
            None => self.game(item_id, name)?,
        };
        let Some(game) = game else { return Ok(Vec::new()) };
        let json = self.get(&format!("/grids/{game}?dimensions=600x900,342x482,660x930&types=static"))?;
        let text = |v: &serde_json::Value| v.as_str().filter(|u| (self.image_allowed)(u)).map(String::from);
        Ok(json["data"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|g| {
                let url = text(&g["url"])?;
                let author = g["author"]["name"].as_str().unwrap_or_default().to_string();
                Some(CoverOption { thumb: text(&g["thumb"]).unwrap_or_else(|| url.clone()), url, author })
            })
            .collect())
    }

    /// Downloads the chosen cover, which must come from SteamGridDB itself.
    pub fn download_option(&self, url: &str, dir: &Path) -> Result<PathBuf, Error> {
        if !(self.image_allowed)(url) {
            return Err(Error::Other("unexpected image address".into()));
        }
        download_image(&self.agent, url, dir, "chosen")?.ok_or_else(|| Error::Other("the image no longer exists".into()))
    }

    /// How SteamGridDB identifies the item: by Steam appid or by name.
    fn game(&self, item_id: &str, name: &str) -> Result<Option<String>, Error> {
        match steam_appid(item_id) {
            Some(appid) => Ok(Some(format!("steam/{appid}"))),
            None => Ok(self.find_game(name)?.map(|id| format!("game/{id}"))),
        }
    }

    /// Downloads the item's cover to `dir`. `None` when SteamGridDB has no cover.
    pub fn download_cover(&self, dir: &Path, item_id: &str, name: &str) -> Result<Option<PathBuf>, Error> {
        let Some(game) = self.game(item_id, name)? else { return Ok(None) };
        let Some(url) = self.cover_url(&game)? else { return Ok(None) };
        if !(self.image_allowed)(&url) {
            return Err(Error::Other("unexpected image address".into()));
        }
        // Without the key: the image is public and lives on another server.
        download_image(&self.agent, &url, dir, item_id)
    }
}

/// Compares names ignoring case, punctuation and symbols like ®.
fn normalize(name: &str) -> String {
    name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

fn is_steamgriddb_image(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    host == IMAGE_DOMAIN || host.ends_with(&format!(".{IMAGE_DOMAIN}"))
}

/// Extension from the file's content, not its name. `None` if it is not JPG, PNG or WebP.
pub fn image_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\ncontent";

    /// Local server that imitates the API: 570 has a cover, 1 does not exist, the "good" key is the valid one.
    fn fake_api() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let image = format!("{base}/img.png");
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let first = lines.next().unwrap().unwrap();
                let headers: Vec<String> =
                    lines.map(|l| l.unwrap().to_lowercase()).take_while(|l| !l.is_empty()).collect();
                let auth = headers.iter().find(|h| h.starts_with("authorization:"));
                let (status, body) = if first.contains("/img.png") {
                    // The key must not leak to the image server.
                    (if auth.is_some() { 500 } else { 200 }, PNG.to_vec())
                } else if auth.map(String::as_str) != Some("authorization: bearer good") {
                    (401, Vec::new())
                } else if first.contains("/search/autocomplete/League%20of%20Legends ") {
                    let json = r#"{"success":true,"data":[{"id":1,"name":"League of Legends: Wild Rift"},{"id":7,"name":"League of Legends"}]}"#;
                    (200, json.as_bytes().to_vec())
                } else if first.contains("/search/autocomplete/") {
                    (200, br#"{"success":true,"data":[{"id":7,"name":"Parecido"}]}"#.to_vec())
                } else if first.contains("/grids/steam/570?") || first.contains("/grids/game/7?") {
                    let json = format!(r#"{{"success":true,"data":[{{"url":"{image}"}},{{"url":"x"}}]}}"#);
                    (200, json.into_bytes())
                } else if first.contains("/grids/steam/2?") {
                    (200, br#"{"success":true,"data":[]}"#.to_vec())
                } else {
                    (404, Vec::new())
                };
                let head = format!(
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(&body).unwrap();
            }
        });
        base
    }

    #[test]
    fn downloads_once_into_cache() {
        let dir = std::env::temp_dir().join(format!("clauncher-sgdb-{}", std::process::id()));
        let client = Client::with_base(&fake_api(), " good ", |_| true);
        assert_eq!(cached_cover(&dir, "steam:570"), None);
        let path = client.download_cover(&dir, "steam:570", "Dota 2").unwrap().unwrap();
        assert_eq!(fs::read(&path).unwrap(), PNG);
        assert_eq!(cached_cover(&dir, "steam:570"), Some(path));
        assert_eq!(client.download_cover(&dir, "steam:1", ""), Ok(None));
        assert_eq!(client.download_cover(&dir, "steam:2", ""), Ok(None));
        // Outside Steam, only the exact name counts.
        let lol = client.download_cover(&dir, "riot:lol.live", "League of Legends").unwrap().unwrap();
        assert_eq!(lol, dir.join("riot_lol_live.png"));
        assert_eq!(client.download_cover(&dir, "epic:x", "Looked like it"), Ok(None));
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn reports_invalid_key() {
        let client = Client::with_base(&fake_api(), "wrong", |_| true);
        assert_eq!(client.check_key(), Err(Error::InvalidKey));
    }

    #[test]
    fn only_accepts_images_from_steamgriddb() {
        assert!(is_steamgriddb_image("https://cdn2.steamgriddb.com/grid/a.png"));
        assert!(!is_steamgriddb_image("http://cdn2.steamgriddb.com/grid/a.png"));
        assert!(!is_steamgriddb_image("https://steamgriddb.com.example.com/a.png"));
        assert!(!is_steamgriddb_image("https://examplesteamgriddb.com/a.png"));
        assert_eq!(image_extension(b"<html>"), None);
    }

    #[test]
    fn appid_only_from_numeric_steam_ids() {
        assert_eq!(steam_appid("steam:570"), Some("570"));
        assert_eq!(steam_appid("steam:../x"), None);
        assert_eq!(steam_appid("epic:570"), None);
    }
}
