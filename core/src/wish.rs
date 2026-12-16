//! Wishlist: Steam store games the person wants to follow, with release and price.

use crate::account;
use crate::boxart::{encode, get};
use crate::sgdb::{self, Error};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wish {
    pub appid: u64,
    pub name: String,
    /// When it joined the list and when the store was queried, in seconds since 1970.
    pub added: i64,
    pub checked: i64,
    /// The date as the store writes it.
    pub release: String,
    pub coming_soon: bool,
    pub price: String,
    pub discount: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Found {
    pub appid: u64,
    pub name: String,
}

/// What changed since the last lookup and deserves a notice.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum News {
    Released,
    Discount,
}

/// Store language; prices are always from the Brazilian store.
fn language(english: bool) -> &'static str {
    if english { "english" } else { "brazilian" }
}

pub fn search(term: &str, english: bool) -> Result<Vec<Found>, Error> {
    let url = format!("https://store.steampowered.com/api/storesearch/?l={}&cc=BR&term={}", language(english), encode(term.trim()));
    Ok(parse_search(&json(&get(&sgdb::agent(), &url)?)?))
}

fn json(bytes: &[u8]) -> Result<Value, Error> {
    serde_json::from_slice(bytes).map_err(|_| Error::Other("unexpected answer from Steam".into()))
}

fn parse_search(json: &Value) -> Vec<Found> {
    let items = json["items"].as_array().into_iter().flatten();
    items.filter_map(|i| Some(Found { appid: i["id"].as_u64()?, name: i["name"].as_str()?.into() })).take(10).collect()
}

/// Queries the store and keeps the image in `images`. `None` if the game left the store.
pub fn fetch(appid: u64, images: &Path, now: i64, english: bool) -> Result<Option<Wish>, Error> {
    let agent = sgdb::agent();
    let url = format!("https://store.steampowered.com/api/appdetails?appids={appid}&l={}&cc=BR", language(english));
    let answer = json(&get(&agent, &url)?)?;
    let data = &answer[appid.to_string()]["data"];
    let Some(wish) = parse(data, appid, now) else { return Ok(None) };
    if image(images, appid).is_none() {
        // Only Steam's own image server.
        let url = data["header_image"].as_str().filter(|u| u.starts_with("https://shared.") && u.contains(".steamstatic.com/"));
        if let Some(url) = url {
            sgdb::download_image(&agent, url, images, &format!("steam:{appid}")).ok();
        }
    }
    Ok(Some(wish))
}

pub fn image(images: &Path, appid: u64) -> Option<PathBuf> {
    sgdb::cached_cover(images, &format!("steam:{appid}"))
}

fn parse(data: &Value, appid: u64, now: i64) -> Option<Wish> {
    let price = &data["price_overview"];
    Some(Wish {
        appid,
        name: data["name"].as_str()?.into(),
        added: now,
        checked: now,
        release: data["release_date"]["date"].as_str().unwrap_or_default().replace('/', " "),
        coming_soon: data["release_date"]["coming_soon"] == true,
        price: if data["is_free"] == true { "Free".into() } else { price["final_formatted"].as_str().unwrap_or_default().into() },
        discount: price["discount_percent"].as_u64().unwrap_or(0),
    })
}

pub fn news(old: &Wish, new: &Wish) -> Option<News> {
    if old.coming_soon && !new.coming_soon {
        Some(News::Released)
    } else if new.discount > old.discount {
        Some(News::Discount)
    } else {
        None
    }
}

/// Wishlist games of the accounts on this PC. Only works with a public profile.
pub fn from_steam(root: &Path) -> Result<Vec<u64>, Error> {
    let agent = sgdb::agent();
    let mut all = Vec::new();
    for id in account::steam_ids(root) {
        let url = format!("https://api.steampowered.com/IWishlistService/GetWishlist/v1/?steamid={id}");
        all.extend(parse_list(&json(&get(&agent, &url)?)?));
    }
    all.sort_unstable();
    all.dedup();
    Ok(all)
}

fn parse_list(json: &Value) -> Vec<u64> {
    json["response"]["items"].as_array().into_iter().flatten().filter_map(|i| i["appid"].as_u64()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_the_store_and_tells_the_news() {
        let soon = parse(&json!({"name": "Game", "release_date": {"coming_soon": true, "date": "2027"}}), 10, 5).unwrap();
        assert!(soon.coming_soon && soon.price.is_empty());
        let out = parse(
            &json!({"name": "Game", "release_date": {"coming_soon": false, "date": "9/dez./2026"},
                    "price_overview": {"final_formatted": "R$ 50,00", "discount_percent": 50}}),
            10,
            9,
        )
        .unwrap();
        assert_eq!((out.release.as_str(), out.price.as_str(), out.discount), ("9 dez. 2026", "R$ 50,00", 50));
        assert_eq!(news(&soon, &out), Some(News::Released));
        assert_eq!(news(&Wish { discount: 0, ..out.clone() }, &out), Some(News::Discount));
        assert_eq!(news(&out, &out), None, "the same sale does not notify twice");
        assert_eq!(parse(&Value::Null, 10, 5), None);
        assert_eq!(parse_list(&json!({"response": {"items": [{"appid": 7}, {"x": 1}]}})), [7]);
        assert_eq!(parse_search(&json!({"items": [{"id": 1, "name": "A"}, {"name": "B"}]})).len(), 1);
    }
}
