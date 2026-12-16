//! Steam achievements, from the file the client itself keeps on this PC. No internet and no key.

use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Achievement {
    pub name: String,
    pub description: String,
    pub icon: String,
    /// When it was unlocked, in seconds since 1970; zero if still locked.
    pub unlocked: i64,
    /// Percentage of players who have it.
    pub rarity: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Achievements {
    pub total: u64,
    pub done: u64,
    /// The most recent and the next ones: Steam keeps only a few of each.
    pub unlocked: Vec<Achievement>,
    pub next: Vec<Achievement>,
}

fn list(data: &Value, key: &str) -> Vec<Achievement> {
    let text = |v: &Value, key: &str| v[key].as_str().unwrap_or_default().to_string();
    data[key]
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| Achievement {
            name: text(a, "strName"),
            description: text(a, "strDescription"),
            icon: Some(text(a, "strImage")).filter(|u| u.starts_with("https://")).unwrap_or_default(),
            unlocked: a["rtUnlocked"].as_i64().unwrap_or(0),
            rarity: a["flAchieved"].as_f64().unwrap_or(0.0),
        })
        .filter(|a| !a.name.is_empty())
        .collect()
}

fn parse(json: &str) -> Option<Achievements> {
    let all: Vec<(String, Value)> = serde_json::from_str(json).ok()?;
    let data = all.into_iter().find(|(key, _)| key == "achievements")?.1["data"].take();
    let total = data["nTotal"].as_u64().filter(|n| *n > 0)?;
    let mut unlocked = list(&data, "vecHighlight");
    unlocked.extend(list(&data, "vecAchievedHidden"));
    unlocked.sort_by(|a, b| b.unlocked.cmp(&a.unlocked).then_with(|| a.name.cmp(&b.name)));
    unlocked.dedup_by(|a, b| a.name == b.name && a.unlocked == b.unlocked);
    Some(Achievements { total, done: data["nAchieved"].as_u64().unwrap_or(0), unlocked, next: list(&data, "vecUnachieved") })
}

/// From the account with the most progress, when there is more than one on the PC.
pub fn read(steam_root: &Path, appid: &str) -> Option<Achievements> {
    let users = fs::read_dir(steam_root.join("userdata")).ok()?;
    users
        .flatten()
        .filter_map(|u| fs::read_to_string(u.path().join("config").join("librarycache").join(format!("{appid}.json"))).ok())
        .filter_map(|json| parse(&json))
        .max_by_key(|a| a.done)
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_the_steam_file() {
        let one = |n: &str, at: i64| format!(r#"{{"strName":"{n}","strDescription":"d","strImage":"https://x/{n}.jpg","rtUnlocked":{at},"flAchieved":12.5}}"#);
        let json = format!(
            r#"[["badge",{{}}],["achievements",{{"version":2,"data":{{"nTotal":5,"nAchieved":2,"vecHighlight":[{},{}],"vecAchievedHidden":[{}],"vecUnachieved":[{}]}}}}]]"#,
            one("A", 1), one("B", 9), one("B", 9), one("C", 0)
        );
        let a = super::parse(&json).unwrap();
        assert_eq!((a.total, a.done), (5, 2));
        assert_eq!(a.unlocked.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["B", "A"]);
        assert_eq!((a.next[0].name.as_str(), a.next[0].rarity), ("C", 12.5));
        assert_eq!(super::parse(r#"[["achievements",{"data":{"nTotal":0}}]]"#), None);
    }
}
