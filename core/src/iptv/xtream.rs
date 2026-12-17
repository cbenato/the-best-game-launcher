//! Xtream Codes accounts: server, user and password. The provider's API lists the channels,
//! categories and guide; the address of each channel is put together only at play time.

use super::{encode, Channel};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Account {
    /// `http://host:port`, without a slash at the end.
    pub server: String,
    pub user: String,
    pub pass: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct AccountInfo {
    pub active: bool,
    /// Streams the account may open at the same time.
    pub connections: u32,
    /// Unix time when the account expires.
    pub expires: Option<i64>,
}

impl Account {
    /// Cleans up the server typed by the person: no slash at the end, `http://` when missing.
    pub fn new(server: &str, user: &str, pass: &str) -> Self {
        let server = server.trim().trim_end_matches('/');
        let server = if server.contains("://") { server.to_string() } else { format!("http://{server}") };
        Self { server, user: user.trim().into(), pass: pass.trim().into() }
    }

    fn api(&self, action: Option<&str>) -> String {
        let base = format!("{}/player_api.php?username={}&password={}", self.server, encode(&self.user), encode(&self.pass));
        action.map_or(base.clone(), |a| format!("{base}&action={a}"))
    }

    /// Address of a live channel. `ts` starts faster than `m3u8`, which waits for a whole segment.
    pub fn live_url(&self, stream: &str, format: &str) -> String {
        format!("{}/live/{}/{}/{stream}.{format}", self.server, encode(&self.user), encode(&self.pass))
    }

    pub fn guide_url(&self) -> String {
        format!("{}/xmltv.php?username={}&password={}", self.server, encode(&self.user), encode(&self.pass))
    }
}

/// Finds server, user and password in the message the provider sends: an address with
/// `username=` and `password=`, or lines like "Server: …", "User: …", "Password: …".
pub fn from_message(text: &str) -> Option<Account> {
    for word in text.split_whitespace() {
        let word = word.trim_matches(|c| matches!(c, '"' | '\'' | '<' | '>' | '(' | ')' | ','));
        if !(word.starts_with("http://") || word.starts_with("https://")) {
            continue;
        }
        let (base, query) = match word.split_once('?') {
            Some(parts) => parts,
            None => continue,
        };
        let get = |key: &str| query.split('&').find_map(|p| p.split_once('=').filter(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.to_string()));
        if let (Some(user), Some(pass)) = (get("username"), get("password")) {
            let scheme = base.find("://").map_or(0, |i| i + 3);
            let host_end = base[scheme..].find('/').map_or(base.len(), |i| scheme + i);
            return Some(Account::new(&base[..host_end], &decode(&user), &decode(&pass)));
        }
    }
    let mut server = None;
    let mut user = None;
    let mut pass = None;
    for line in text.lines() {
        let Some((label, value)) = line.split_once([':', '=']).map(|(l, v)| (l.trim().to_lowercase(), v.trim())) else { continue };
        // "Server: http://host:8080" splits at the first colon; the rest is the address.
        let label = label.trim_matches(|c: char| !c.is_alphanumeric() && c != ' ').trim().to_string();
        if value.is_empty() {
            continue;
        }
        match label.as_str() {
            "server" | "servidor" | "url" | "host" | "portal" | "dns" | "server url" | "url do servidor" => server = Some(value.to_string()),
            "username" | "user" | "usuário" | "usuario" | "login" | "user name" => user = Some(value.to_string()),
            "password" | "pass" | "senha" => pass = Some(value.to_string()),
            _ => {}
        }
    }
    Some(Account::new(&server?, &user?, &pass?))
}

fn decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(&value[i + 1..i + 3], 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Providers send numbers as text, numbers or `null`, depending on the server.
fn number(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

pub fn parse_info(json: &str) -> Result<AccountInfo, String> {
    let v: Value = serde_json::from_str(json).map_err(|_| "The server did not answer like an Xtream Codes server".to_string())?;
    let user = v.get("user_info").ok_or("The server did not answer like an Xtream Codes server")?;
    if number(user.get("auth").unwrap_or(&Value::Null)) == Some(0) {
        return Err("The provider refused the user or the password".into());
    }
    let status = user.get("status").and_then(text).unwrap_or_default();
    Ok(AccountInfo {
        active: status.is_empty() || status.eq_ignore_ascii_case("active"),
        connections: user.get("max_connections").and_then(number).filter(|n| *n > 0).unwrap_or(1) as u32,
        expires: user.get("exp_date").and_then(number).filter(|n| *n > 0),
    })
}

/// Channels from `get_live_streams`, named with the categories from `get_live_categories`.
pub fn parse_streams(streams: &str, categories: &str) -> Result<Vec<Channel>, String> {
    let bad = || "The provider's channel list came back incomplete".to_string();
    let names: HashMap<String, String> = serde_json::from_str::<Vec<Value>>(categories)
        .unwrap_or_default()
        .iter()
        .filter_map(|c| Some((text(c.get("category_id")?)?, text(c.get("category_name")?)?)))
        .collect();
    let list: Vec<Value> = serde_json::from_str(streams).map_err(|_| bad())?;
    Ok(list
        .iter()
        .filter_map(|s| {
            let id = text(s.get("stream_id")?)?;
            let category = s.get("category_id").and_then(text).unwrap_or_default();
            let archive = s.get("tv_archive").and_then(number).unwrap_or(0) == 1;
            Some(Channel {
                name: s.get("name").and_then(text).unwrap_or_else(|| id.clone()),
                group: names.get(&category).cloned().unwrap_or_default(),
                logo: s.get("stream_icon").and_then(text),
                number: s.get("num").and_then(number).and_then(|n| u32::try_from(n).ok()),
                epg_id: s.get("epg_channel_id").and_then(text),
                url: format!("xtream:{id}"),
                catchup: archive.then(|| "xc".to_string()),
                archive_days: if archive { s.get("tv_archive_duration").and_then(number).unwrap_or(0).max(0) as u32 } else { 0 },
                ..Default::default()
            })
        })
        .collect())
}

/// Asks the provider. Wrong passwords come back as 401/403 on some servers and as `auth: 0` on others.
pub fn fetch(agent: &ureq::Agent, account: &Account, action: Option<&str>) -> Result<String, String> {
    let url = account.api(action);
    match agent.get(&url).call().and_then(|mut r| r.body_mut().with_config().limit(200 * 1024 * 1024).read_to_string()) {
        Ok(text) => Ok(text),
        Err(ureq::Error::StatusCode(401 | 403)) => Err("The provider refused the user or the password".into()),
        Err(ureq::Error::StatusCode(code)) => Err(format!("The provider answered with error {code}")),
        Err(e) => Err(format!("Could not reach the provider: {}", super::mask(&e.to_string()))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_provider_message() {
        let a = from_message("Your line:\nhttp://tv.example:8080/get.php?username=joe&password=p%40ss&type=m3u_plus&output=ts\nEnjoy").unwrap();
        assert_eq!(a, Account { server: "http://tv.example:8080".into(), user: "joe".into(), pass: "p@ss".into() });
        let b = from_message("✅ Servidor: tv.example:80/\n👤 Usuário: maria\n🔑 Senha: 1234\n").unwrap();
        assert_eq!(b, Account { server: "http://tv.example:80".into(), user: "maria".into(), pass: "1234".into() });
        assert!(from_message("hello").is_none());
    }

    #[test]
    fn builds_addresses() {
        let a = Account::new("https://h.tv:8443/", "j o", "p&w");
        assert_eq!(a.live_url("42", "ts"), "https://h.tv:8443/live/j%20o/p%26w/42.ts");
        assert_eq!(a.guide_url(), "https://h.tv:8443/xmltv.php?username=j%20o&password=p%26w");
    }

    #[test]
    fn reads_account_info() {
        let info = parse_info(r#"{"user_info":{"auth":1,"status":"Active","exp_date":"1798761600","max_connections":"2"}}"#).unwrap();
        assert_eq!(info, AccountInfo { active: true, connections: 2, expires: Some(1798761600) });
        let open = parse_info(r#"{"user_info":{"auth":1,"status":"Active","exp_date":null,"max_connections":null}}"#).unwrap();
        assert_eq!((open.connections, open.expires), (1, None));
        assert!(parse_info(r#"{"user_info":{"auth":0}}"#).is_err());
        assert!(parse_info("<html>").is_err());
    }

    #[test]
    fn reads_streams() {
        let cats = r#"[{"category_id":"1","category_name":"News"},{"category_id":2,"category_name":"Sport"}]"#;
        let streams = r#"[{"num":1,"name":"CNN","stream_id":100,"stream_icon":"http://i/c.png","epg_channel_id":"cnn.us","category_id":"1","tv_archive":1,"tv_archive_duration":"3"},
                          {"num":"2","name":"ESPN","stream_id":"101","stream_icon":"","epg_channel_id":null,"category_id":"2","tv_archive":0}]"#;
        let list = parse_streams(streams, cats).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!((list[0].url.as_str(), list[0].group.as_str(), list[0].archive_days), ("xtream:100", "News", 3));
        assert_eq!(list[0].catchup.as_deref(), Some("xc"));
        assert_eq!((list[1].logo.clone(), list[1].epg_id.clone(), list[1].group.as_str(), list[1].number), (None, None, "Sport", Some(2)));
    }
}
