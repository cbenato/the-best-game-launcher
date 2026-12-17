//! M3U and M3U8 playlists, with the attributes IPTV players use.

use super::Channel;

#[derive(Debug, Default, PartialEq)]
pub struct Playlist {
    pub channels: Vec<Channel>,
    /// Guides named in the header (`url-tvg`, `x-tvg-url`), which may list more than one, separated by commas.
    pub guides: Vec<String>,
}

/// Reads the list. Films and series are left out: they belong to the VOD part, not to live TV.
pub fn parse(text: &str) -> Playlist {
    let text = text.trim_start_matches('\u{feff}');
    let mut list = Playlist::default();
    let mut pending: Option<Channel> = None;
    let mut group_line: Option<String> = None;
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = strip_tag(line, "#EXTM3U") {
            for (key, value) in attributes(rest) {
                if matches!(key.as_str(), "url-tvg" | "x-tvg-url" | "tvg-url") {
                    list.guides.extend(value.split(',').map(str::trim).filter(|u| !u.is_empty()).map(String::from));
                }
            }
        } else if let Some(rest) = strip_tag(line, "#EXTINF:") {
            pending = Some(channel(rest));
        } else if let Some(rest) = strip_tag(line, "#EXTGRP:") {
            group_line = Some(rest.trim().to_string());
        } else if let Some(rest) = strip_tag(line, "#EXTVLCOPT:") {
            if let (Some(c), Some((key, value))) = (pending.as_mut(), rest.split_once('=')) {
                match key.trim().to_lowercase().as_str() {
                    "http-user-agent" => c.user_agent = Some(value.trim().to_string()),
                    "http-referrer" | "http-referer" => c.referrer = Some(value.trim().to_string()),
                    _ => {}
                }
            }
        } else if line.starts_with('#') {
            continue;
        } else if let Some(mut c) = pending.take() {
            if c.group.is_empty() {
                c.group = group_line.take().unwrap_or_default();
            }
            group_line = None;
            // Some lists add headers after a `|`: `url|User-Agent=…&Referer=…`.
            let (url, headers) = line.split_once('|').unwrap_or((line, ""));
            for pair in headers.split('&') {
                if let Some((key, value)) = pair.split_once('=') {
                    match key.to_lowercase().as_str() {
                        "user-agent" => c.user_agent = Some(value.to_string()),
                        "referer" | "referrer" => c.referrer = Some(value.to_string()),
                        _ => {}
                    }
                }
            }
            c.url = url.to_string();
            if !is_vod(&c.url) {
                list.channels.push(c);
            }
        }
    }
    list.guides.dedup();
    list
}

fn strip_tag<'a>(line: &'a str, tag: &str) -> Option<&'a str> {
    line.get(..tag.len()).filter(|start| start.eq_ignore_ascii_case(tag)).map(|_| &line[tag.len()..])
}

/// `-1 tvg-id="x" group-title="News",Channel name`
fn channel(rest: &str) -> Channel {
    let (head, name) = split_name(rest);
    let mut c = Channel { name: name.trim().to_string(), ..Default::default() };
    for (key, value) in attributes(head) {
        let value = value.trim().to_string();
        match key.as_str() {
            "tvg-id" if !value.is_empty() => c.epg_id = Some(value),
            "tvg-name" if c.name.is_empty() => c.name = value,
            "tvg-logo" | "logo" if !value.is_empty() => c.logo = Some(value),
            "group-title" => c.group = value,
            "tvg-chno" | "channel-number" | "tvg-num" => c.number = value.parse().ok(),
            "tvg-shift" => c.shift = value.replace(',', ".").parse::<f64>().map_or(0, |h| (h * 60.0).round() as i32),
            "catchup" | "catchup-type" => c.catchup = Some(value).filter(|v| !v.is_empty()),
            "catchup-source" => c.catchup_source = Some(value).filter(|v| !v.is_empty()),
            "catchup-days" | "tvg-rec" => c.archive_days = value.parse().unwrap_or(c.archive_days),
            "radio" => c.radio = value.eq_ignore_ascii_case("true") || value == "1",
            _ => {}
        }
    }
    c
}

/// The first comma outside quotes ends the attributes; commas inside the name are kept.
fn split_name(rest: &str) -> (&str, &str) {
    let mut quoted = false;
    for (i, ch) in rest.char_indices() {
        match ch {
            '"' => quoted = !quoted,
            ',' if !quoted => return (&rest[..i], &rest[i + 1..]),
            _ => {}
        }
    }
    (rest, "")
}

/// `key="value"` pairs, also accepting `key=value` without quotes. Keys in lowercase.
fn attributes(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && !(bytes[i].is_ascii_alphanumeric()) {
            i += 1;
        }
        let start = i;
        while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_') {
            i += 1;
        }
        let key = &text[start..i];
        if i >= bytes.len() || bytes[i] != b'=' {
            continue;
        }
        i += 1;
        let value = if bytes.get(i) == Some(&b'"') {
            let from = i + 1;
            let to = text[from..].find('"').map_or(text.len(), |e| from + e);
            i = (to + 1).min(text.len());
            &text[from..to]
        } else {
            let from = i;
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            &text[from..i]
        };
        out.push((key.to_lowercase(), value.to_string()));
    }
    out
}

/// Films and series in Xtream lists, or video files.
fn is_vod(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url).to_lowercase();
    path.contains("/movie/") || path.contains("/series/") || [".mp4", ".mkv", ".avi", ".mov", ".wmv"].iter().any(|ext| path.ends_with(ext))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "\u{feff}#EXTM3U url-tvg=\"http://g.tv/a.xml.gz,http://g.tv/b.xml\"\n\
#EXTINF:-1 tvg-id=\"news.br\" tvg-name=\"News HD\" tvg-logo=\"http://l/n.png\" group-title=\"News, Brazil\" tvg-chno=\"7\" tvg-shift=\"-1.5\" catchup=\"xc\" catchup-days=\"3\",News HD, Rio\n\
#EXTVLCOPT:http-user-agent=Player/1\n\
#EXTVLCOPT:http-referrer=http://ref\n\
http://s.tv/live/u/p/1.ts\n\
\n\
#EXTINF:0,Plain\n\
#EXTGRP:Kids\n\
http://s.tv/plain.m3u8|User-Agent=Box&Referer=http://r2\n\
#EXTINF:-1 group-title=\"Movies\",A film\n\
http://s.tv/movie/u/p/9.mkv\n\
#EXTINF:-1 radio=true,Radio One\n\
http://s.tv/radio.mp3\n";

    #[test]
    fn reads_channels_and_attributes() {
        let list = parse(LIST);
        assert_eq!(list.guides, ["http://g.tv/a.xml.gz", "http://g.tv/b.xml"]);
        assert_eq!(list.channels.len(), 3);
        let news = &list.channels[0];
        assert_eq!(news.name, "News HD, Rio");
        assert_eq!(news.group, "News, Brazil");
        assert_eq!(news.epg_id.as_deref(), Some("news.br"));
        assert_eq!(news.logo.as_deref(), Some("http://l/n.png"));
        assert_eq!(news.number, Some(7));
        assert_eq!(news.shift, -90);
        assert_eq!(news.catchup.as_deref(), Some("xc"));
        assert_eq!(news.archive_days, 3);
        assert_eq!(news.user_agent.as_deref(), Some("Player/1"));
        assert_eq!(news.referrer.as_deref(), Some("http://ref"));
        assert_eq!(news.url, "http://s.tv/live/u/p/1.ts");
        let plain = &list.channels[1];
        assert_eq!((plain.name.as_str(), plain.group.as_str()), ("Plain", "Kids"));
        assert_eq!(plain.url, "http://s.tv/plain.m3u8");
        assert_eq!(plain.user_agent.as_deref(), Some("Box"));
        assert_eq!(plain.referrer.as_deref(), Some("http://r2"));
        assert!(list.channels[2].radio);
    }

    #[test]
    fn tolerates_broken_lists() {
        assert_eq!(parse("").channels.len(), 0);
        assert_eq!(parse("http://no-header.ts").channels.len(), 0);
        let list = parse("#EXTINF:-1,Only name\r\nhttp://a/1.ts\r\n");
        assert_eq!(list.channels[0].name, "Only name");
        assert_eq!(list.channels[0].url, "http://a/1.ts");
    }
}
