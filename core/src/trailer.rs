//! Steam store trailers, kept in a single file to play without internet.

use crate::sgdb::{self, Error};
use std::fs;
use std::path::{Path, PathBuf};

const FILE: &str = "trailer.mp4";
const MAX_BYTES: u64 = 80 * 1024 * 1024;
/// New trailers come in 3-second pieces. One minute is enough for a preview.
const MAX_PARTS: usize = 20;
const MAX_HEIGHT: u32 = 480;

pub fn cached(dir: &Path) -> Option<PathBuf> {
    Some(dir.join(FILE)).filter(|p| p.is_file())
}

/// Addresses of a trailer in the store's response, from simplest to most involved.
pub fn addresses(movies: &serde_json::Value) -> Vec<String> {
    let all = || movies.as_array().into_iter().flatten();
    let Some(movie) = all().find(|m| m["highlight"] == true).or_else(|| all().next()) else { return Vec::new() };
    let file = movie["id"].as_u64().map(|id| format!("https://cdn.akamai.steamstatic.com/steam/apps/{id}/movie480.mp4"));
    file.into_iter().chain(movie["hls_h264"].as_str().map(String::from)).collect()
}

fn allowed(url: &str) -> bool {
    let host = url.strip_prefix("https://").and_then(|r| r.split(['/', '?', '#']).next()).unwrap_or("");
    host.ends_with(".steamstatic.com")
}

fn get(agent: &ureq::Agent, url: &str) -> Result<Vec<u8>, Error> {
    if !allowed(url) {
        return Err(Error::Other("unexpected video address".into()));
    }
    let response = agent.get(url).call().and_then(|mut r| r.body_mut().with_config().limit(MAX_BYTES).read_to_vec());
    response.map_err(|e| Error::Other(format!("trailer: {e}")))
}

/// List with the pieces of the best version up to 480p.
fn pick_stream(master: &str) -> Option<&str> {
    let mut found: Option<(u32, &str)> = None;
    let mut lines = master.lines();
    while let Some(line) = lines.next() {
        let Some(info) = line.strip_prefix("#EXT-X-STREAM-INF:") else { continue };
        let height = info.split("RESOLUTION=").nth(1)?.split(',').next()?.split('x').nth(1)?.trim().parse().ok()?;
        let uri = lines.next()?.trim();
        let better = match found {
            None => true,
            Some((h, _)) if h > MAX_HEIGHT => height < h,
            Some((h, _)) => height > h && height <= MAX_HEIGHT,
        };
        if better {
            found = Some((height, uri));
        }
    }
    found.map(|(_, uri)| uri)
}

/// The start of the file and the pieces, in order. Together, they form an ordinary MP4.
fn parts(list: &str) -> Option<Vec<&str>> {
    let start = list.lines().find_map(|l| l.strip_prefix("#EXT-X-MAP:URI=\"")?.split('"').next())?;
    let pieces: Vec<&str> = list.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).take(MAX_PARTS).collect();
    (!pieces.is_empty()).then(|| std::iter::once(start).chain(pieces).collect())
}

fn beside(base: &str, file: &str) -> String {
    let base = base.split('?').next().unwrap_or(base);
    format!("{}/{file}", base.rsplit_once('/').map_or(base, |(dir, _)| dir))
}

fn fetch(agent: &ureq::Agent, url: &str) -> Result<Vec<u8>, Error> {
    if !url.contains(".m3u8") {
        return get(agent, url);
    }
    let unexpected = || Error::Other("trailer in an unknown format".into());
    let master = String::from_utf8_lossy(&get(agent, url)?).into_owned();
    let stream = beside(url, pick_stream(&master).ok_or_else(unexpected)?);
    let list = String::from_utf8_lossy(&get(agent, &stream)?).into_owned();
    let mut video = Vec::new();
    for part in parts(&list).ok_or_else(unexpected)? {
        video.extend(get(agent, &beside(&stream, part))?);
        if video.len() as u64 > MAX_BYTES {
            break;
        }
    }
    Ok(video)
}

/// Downloads the trailer to the game's folder. `None` if no address works.
pub fn download(urls: &[String], dir: &Path) -> Option<PathBuf> {
    if let Some(path) = cached(dir) {
        return Some(path);
    }
    let agent = sgdb::agent_with(180);
    let video = urls.iter().filter_map(|u| fetch(&agent, u).ok()).find(|v| v.get(4..8) == Some(b"ftyp"))?;
    let partial = dir.join("trailer.part");
    let path = dir.join(FILE);
    fs::create_dir_all(dir).and_then(|_| fs::write(&partial, video)).and_then(|_| fs::rename(&partial, &path)).ok()?;
    Some(path)
}

/// Keeps only the newest trailers, so the cache does not grow forever.
pub fn prune(media: &Path, keep: usize) {
    let mut all: Vec<_> = fs::read_dir(media)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|d| cached(&d.path()))
        .filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p)))
        .collect();
    all.sort_by(|a, b| b.cmp(a));
    for (_, old) in all.into_iter().skip(keep) {
        fs::remove_file(old).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_pieces_of_a_trailer() {
        let movies = serde_json::json!([{"id": 1, "highlight": false}, {"id": 2, "highlight": true, "hls_h264": "https://video.akamai.steamstatic.com/a/m.m3u8?t=1"}]);
        let urls = addresses(&movies);
        assert!(urls[0].ends_with("/2/movie480.mp4") && urls[1].contains("m.m3u8"));
        assert!(addresses(&serde_json::Value::Null).is_empty());
        let master = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=9,RESOLUTION=1920x1080,FRAME-RATE=30\na.m3u8\n#EXT-X-STREAM-INF:RESOLUTION=640x360\nc.m3u8\n#EXT-X-STREAM-INF:RESOLUTION=854x480,X=1\nb.m3u8\n";
        assert_eq!(pick_stream(master), Some("b.m3u8"));
        assert_eq!(beside(&urls[1], "b.m3u8"), "https://video.akamai.steamstatic.com/a/b.m3u8");
        let list = "#EXTM3U\n#EXT-X-MAP:URI=\"v/init.m4s\"\n#EXTINF:3\nv/1.m4s\n#EXTINF:3\nv/2.m4s\n";
        assert_eq!(parts(list).unwrap(), ["v/init.m4s", "v/1.m4s", "v/2.m4s"]);
        assert!(parts("#EXTM3U").is_none());
        assert!(allowed("https://video.akamai.steamstatic.com/x") && !allowed("https://steamstatic.com.bad.example/x") && !allowed("http://a.steamstatic.com/"));
    }
}
