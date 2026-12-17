//! How long games take to beat, from IGDB's official API. Players report three times:
//! to the credits, with some extras, and to 100%. Needs the same keys as the rest of IGDB.

use crate::igdb::{self, Keys};
use crate::sgdb::Error;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One game on IGDB. Times are in seconds; 0 means nobody has reported it yet.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Game {
    pub id: u64,
    pub name: String,
    pub year: Option<i64>,
    /// To the credits, without notable extras.
    pub main: i64,
    /// Mixing in some extras.
    pub extra: i64,
    /// To 100%.
    pub full: i64,
    /// How many players reported times.
    pub reports: i64,
    pub platforms: String,
}

impl Game {
    fn from_json(v: &Value) -> Option<Self> {
        let names = |key: &str| -> Vec<&str> { v[key].as_array().into_iter().flatten().filter_map(|p| p["abbreviation"].as_str().or(p["name"].as_str())).collect() };
        Some(Self {
            id: v["id"].as_u64()?,
            name: v["name"].as_str()?.to_string(),
            // Seconds since 1970 to a year, without a date library.
            year: v["first_release_date"].as_i64().map(|s| 1970 + (s as f64 / 31_556_952.0).floor() as i64),
            platforms: names("platforms").join(", "),
            ..Self::default()
        })
    }

    fn add_times(&mut self, v: &Value) {
        let seconds = |key: &str| v[key].as_i64().filter(|s| *s > 0).unwrap_or(0);
        (self.main, self.extra, self.full, self.reports) = (seconds("hastily"), seconds("normally"), seconds("completely"), seconds("count"));
    }

    pub fn has_times(&self) -> bool {
        self.main > 0 || self.extra > 0 || self.full > 0
    }
}

const FIELDS: &str = "fields name,first_release_date,platforms.abbreviation,platforms.name,total_rating_count";

/// The games and their times, in the order given.
fn with_times(keys: &Keys, found: &[Value]) -> Result<Vec<Game>, Error> {
    let mut games: Vec<Game> = found.iter().filter_map(Game::from_json).collect();
    if games.is_empty() {
        return Ok(games);
    }
    let ids: Vec<String> = games.iter().map(|g| g.id.to_string()).collect();
    let body = format!("fields game_id,hastily,normally,completely,count; where game_id = ({}); limit 100;", ids.join(","));
    for times in igdb::query(keys, "game_time_to_beats", &body)? {
        if let Some(game) = games.iter_mut().find(|g| times["game_id"].as_u64() == Some(g.id)) {
            game.add_times(&times);
        }
    }
    Ok(games)
}

/// Games with these words, the most rated first, with their times.
pub fn search(keys: &Keys, words: &str) -> Result<Vec<Game>, Error> {
    let words = igdb::quoted(words);
    if words.is_empty() {
        return Ok(Vec::new());
    }
    let mut found = igdb::query(keys, "games", &format!("search \"{words}\"; {FIELDS}; limit 20;"))?;
    found.sort_by_key(|g| std::cmp::Reverse(g["total_rating_count"].as_u64().unwrap_or(0)));
    with_times(keys, &found)
}

/// The same game again, with up-to-date times. `None` if IGDB no longer has it.
pub fn refresh(keys: &Keys, game: &Game) -> Result<Option<Game>, Error> {
    let found = igdb::query(keys, "games", &format!("{FIELDS}; where id = {};", game.id))?;
    Ok(with_times(keys, &found)?.into_iter().next())
}

/// Lowercase letters and digits, one space between words, without ™ and the like.
pub fn simplify(name: &str) -> String {
    let mut out = String::new();
    for word in name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.extend(word.chars().flat_map(char::to_lowercase));
    }
    out
}

/// Words that stores add to the name and IGDB leaves out.
const EDITIONS: &[&str] = &[
    "game of the year edition", "goty edition", "definitive edition", "complete edition", "deluxe edition",
    "enhanced edition", "remastered", "director s cut", "anniversary edition", "ultimate edition", "gold edition",
];

fn without_edition(simple: &str) -> &str {
    EDITIONS.iter().find_map(|e| simple.strip_suffix(e)).map_or(simple, str::trim_end)
}

/// Ways to search, from the most to the least exact: without the edition, then before `:` or ` - `.
pub fn queries(name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |q: String| {
        if !q.is_empty() && !out.contains(&q) {
            out.push(q);
        }
    };
    add(without_edition(&simplify(name)).to_string());
    if let Some(head) = name.split([':', '(', '[']).next().map(|h| h.split(" - ").next().unwrap_or(h)) {
        add(without_edition(&simplify(head)).to_string());
    }
    out
}

fn similarity(a: &str, b: &str) -> f64 {
    let a: Vec<&str> = a.split(' ').collect();
    let b: Vec<&str> = b.split(' ').collect();
    let shared = a.iter().filter(|w| b.contains(w)).count() as f64;
    shared / (a.len().max(b.len()) as f64)
}

/// The game that best matches the name, if any is close enough. Ties go to the first, the most rated.
pub fn best<'a>(name: &str, games: &'a [Game]) -> Option<&'a Game> {
    let wanted = without_edition(&simplify(name)).to_string();
    let score = |g: &Game| {
        let theirs = simplify(&g.name);
        let exact = theirs == wanted || without_edition(&theirs) == wanted;
        let value = if exact { 2.0 } else { similarity(&wanted, without_edition(&theirs)) };
        // Between equal names, the one with reported times.
        value + if g.has_times() { 0.1 } else { 0.0 }
    };
    let (index, value) = games.iter().enumerate().map(|(i, g)| (i, score(g))).fold((0, -1.0), |acc, x| if x.1 > acc.1 { x } else { acc });
    (value >= 0.6).then(|| &games[index])
}

/// Looks the name up, trying shorter forms when the full one finds nothing close.
pub fn find(keys: &Keys, name: &str) -> Result<Option<Game>, Error> {
    for query in queries(name) {
        let games = search(keys, &query)?;
        if let Some(game) = best(&query, &games) {
            return Ok(Some(game.clone()));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn game(id: u64, name: &str) -> Game {
        Game { id, name: name.into(), ..Game::default() }
    }

    #[test]
    fn reads_igdb_answers() {
        let v = json!({ "id": 119133, "name": "Elden Ring", "first_release_date": 1645747200, "platforms": [{ "abbreviation": "PC" }, { "name": "Xbox Series X|S" }] });
        let mut g = Game::from_json(&v).unwrap();
        assert_eq!((g.id, g.year, g.platforms.as_str()), (119133, Some(2022), "PC, Xbox Series X|S"));
        assert!(!g.has_times());
        g.add_times(&json!({ "game_id": 119133, "hastily": 216000, "normally": 360000, "count": 12 }));
        assert_eq!((g.main, g.extra, g.full, g.reports), (216000, 360000, 0, 12));
        assert_eq!(Game::from_json(&json!({ "id": 1 })), None);
    }

    #[test]
    fn matches_store_names() {
        assert_eq!(simplify("DOOM™ Eternal"), "doom eternal");
        assert_eq!(queries("The Witcher 3: Wild Hunt - Game of the Year Edition"), ["the witcher 3 wild hunt", "the witcher 3"]);
        assert_eq!(queries("Celeste"), ["celeste"]);
        let found = [game(1, "Hades II"), game(2, "Hades"), game(3, "Hades: Battle Out of Hell")];
        assert_eq!(best("Hades", &found).map(|g| g.id), Some(2));
        let witcher = [game(9, "The Witcher 3: Wild Hunt")];
        assert_eq!(best("the witcher 3 wild hunt", &witcher).map(|g| g.id), Some(9));
        let mut timed = game(6, "Celeste");
        timed.main = 30_000;
        assert_eq!(best("Celeste", &[game(5, "Celeste"), timed]).map(|g| g.id), Some(6));
        assert_eq!(best("Portal", &[game(4, "Unrelated Thing")]), None);
        assert_eq!(best("Portal", &[]), None);
    }
}
