//! Live TV from the person's own IPTV lists: M3U playlists and Xtream Codes accounts,
//! with the XMLTV guide. The launcher is only a player: it comes with no list or provider.

pub mod m3u;
pub mod store;
pub mod xmltv;
pub mod xtream;

use serde::{Deserialize, Serialize};

/// A live channel as the list describes it. The person's choices live apart, in the store.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Channel {
    /// `source id:name in the list`. Stays the same when the list is refreshed, so favorites survive.
    pub key: String,
    pub name: String,
    pub group: String,
    pub logo: Option<String>,
    pub number: Option<u32>,
    /// Channel id in the guide (`tvg-id`).
    pub epg_id: Option<String>,
    /// Guide correction, in minutes (`tvg-shift`).
    pub shift: i32,
    /// Address to play. For Xtream accounts, `xtream:<stream id>`: the address with the password
    /// is only put together at play time, so the password never goes into the database.
    pub url: String,
    pub user_agent: Option<String>,
    pub referrer: Option<String>,
    /// Catch-up mode and archive, kept for when catch-up arrives.
    pub catchup: Option<String>,
    pub catchup_source: Option<String>,
    pub archive_days: u32,
    pub radio: bool,
}

/// Gives each channel its key, without repeating: two channels with the same name get `#2`, `#3`…
pub fn assign_keys(source: i64, channels: &mut [Channel]) {
    let mut seen = std::collections::HashMap::<String, u32>::new();
    for c in channels.iter_mut() {
        let base = c.epg_id.as_deref().filter(|id| !id.is_empty()).map_or_else(|| c.name.trim().to_lowercase(), |id| format!("{}|{}", id.to_lowercase(), c.name.trim().to_lowercase()));
        let n = seen.entry(base.clone()).and_modify(|n| *n += 1).or_insert(1);
        c.key = if *n == 1 { format!("{source}:{base}") } else { format!("{source}:{base}#{n}") };
    }
}

/// Hides user name and password from addresses that go to the log or to the screen.
pub fn mask(url: &str) -> String {
    let mut out = url.to_string();
    // Xtream: /live/user/pass/123.ts and /timeshift/user/pass/…
    for kind in ["/live/", "/movie/", "/series/", "/timeshift/"] {
        if let Some(at) = out.find(kind) {
            let rest = &out[at + kind.len()..];
            let parts: Vec<&str> = rest.splitn(3, '/').collect();
            if parts.len() == 3 {
                out = format!("{}{kind}***/***/{}", &out[..at], parts[2]);
            }
        }
    }
    // Query: username=…&password=…
    for key in ["username=", "password=", "user=", "pass=", "token="] {
        let mut from = 0;
        while let Some(found) = out[from..].to_lowercase().find(key) {
            let start = from + found + key.len();
            let end = out[start..].find('&').map_or(out.len(), |e| start + e);
            out.replace_range(start..end, "***");
            from = start + 3;
        }
    }
    // http://user:pass@host
    if let Some(scheme) = out.find("://") {
        let host_start = scheme + 3;
        let host_end = out[host_start..].find('/').map_or(out.len(), |e| host_start + e);
        if let Some(at) = out[host_start..host_end].rfind('@') {
            out.replace_range(host_start..host_start + at, "***");
        }
    }
    out
}

/// Connection for lists and guides: large files on slow providers take minutes.
pub fn agent() -> ureq::Agent {
    crate::sgdb::agent_with(600)
}

fn is_web(url: &str) -> bool {
    let lower = url.to_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// An address on the internet or a file on the PC. Messages never show user or password.
pub fn open(agent: &ureq::Agent, url: &str) -> Result<Box<dyn std::io::Read>, String> {
    if !is_web(url) {
        let path = url.strip_prefix("file:///").unwrap_or(url);
        return std::fs::File::open(path).map(|f| Box::new(f) as Box<dyn std::io::Read>).map_err(|e| format!("Could not open {path}: {e}"));
    }
    match agent.get(url).call() {
        Ok(r) => Ok(Box::new(r.into_body().into_reader())),
        Err(ureq::Error::StatusCode(401 | 403)) => Err("The provider refused the user or the password".into()),
        Err(ureq::Error::StatusCode(code)) => Err(format!("{} answered with error {code}", mask(url))),
        Err(e) => Err(format!("Could not reach {}: {}", mask(url), mask(&e.to_string()))),
    }
}

/// A list as text, up to 300 MB.
pub fn read_text(agent: &ureq::Agent, url: &str) -> Result<String, String> {
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(open(agent, url)?, 300 * 1024 * 1024), &mut bytes).map_err(|e| format!("Could not read the list: {e}"))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Percent-encoding for a value inside an address.
pub(crate) fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_do_not_repeat() {
        let ch = |name: &str, id: Option<&str>| Channel { name: name.into(), epg_id: id.map(Into::into), ..Default::default() };
        let mut list = vec![ch("News", None), ch("News", None), ch("Sport", Some("Sport.br")), ch("news", None)];
        assign_keys(3, &mut list);
        let keys: Vec<_> = list.iter().map(|c| c.key.as_str()).collect();
        assert_eq!(keys, ["3:news", "3:news#2", "3:sport.br|sport", "3:news#3"]);
    }

    #[test]
    fn masks_secrets() {
        assert_eq!(mask("http://h:80/live/joe/s3cret/12.ts"), "http://h:80/live/***/***/12.ts");
        assert_eq!(mask("http://h/get.php?username=joe&password=s3&type=m3u"), "http://h/get.php?username=***&password=***&type=m3u");
        assert_eq!(mask("https://joe:pw@h.tv/list.m3u"), "https://***@h.tv/list.m3u");
        assert_eq!(mask("https://h.tv/list.m3u"), "https://h.tv/list.m3u");
    }

    #[test]
    fn encodes() {
        assert_eq!(encode("a b&c=d"), "a%20b%26c%3Dd");
    }
}
