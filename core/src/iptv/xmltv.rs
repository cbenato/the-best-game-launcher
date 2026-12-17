//! XMLTV guides, read as a stream: files of hundreds of megabytes do not have to fit in memory,
//! and only the programs of the list's channels, inside the wanted period, are kept.

use quick_xml::events::{BytesStart, Event};
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::Reader;
use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Program {
    /// Guide channel id, in lowercase.
    pub channel: String,
    pub start: i64,
    pub stop: i64,
    pub title: String,
    pub description: String,
}

/// Opens the guide whatever its packing: plain, `.gz` or `.xz`. Detected by the content, not the name.
pub fn open(mut source: impl Read + 'static) -> Result<Box<dyn BufRead>, String> {
    let mut head = [0u8; 6];
    let mut got = 0;
    while got < head.len() {
        match source.read(&mut head[got..]) {
            Ok(0) => break,
            Ok(n) => got += n,
            Err(e) => return Err(format!("Could not read the guide: {e}")),
        }
    }
    let whole = std::io::Cursor::new(head[..got].to_vec()).chain(source);
    if head[..got].starts_with(&[0x1f, 0x8b]) {
        return Ok(Box::new(BufReader::with_capacity(1 << 16, flate2::read::MultiGzDecoder::new(whole))));
    }
    if head[..got].starts_with(&[0xfd, b'7', b'z', b'X', b'Z', 0]) {
        // lzma-rs has no streaming reader: the unpacked guide is kept in memory.
        let mut packed = BufReader::new(whole);
        let mut plain = Vec::new();
        lzma_rs::xz_decompress(&mut packed, &mut plain).map_err(|e| format!("Could not unpack the guide: {e}"))?;
        return Ok(Box::new(std::io::Cursor::new(plain)));
    }
    Ok(Box::new(BufReader::with_capacity(1 << 16, whole)))
}

/// Reads the guide and calls `found` for each program of the wanted channels between `from` and `to`.
/// `wanted` holds guide ids in lowercase. Returns how many programs were kept.
pub fn read(source: impl BufRead, wanted: &HashSet<String>, from: i64, to: i64, mut found: impl FnMut(Program)) -> Result<usize, String> {
    let mut reader = Reader::from_reader(source);
    let mut buf = Vec::new();
    let mut kept = 0;
    let mut program: Option<Program> = None;
    // Which text is being read inside the program: 1 title, 2 description.
    let mut field = 0u8;
    let mut has_title = false;
    let mut has_description = false;
    let mut any_tv = false;
    loop {
        let event = reader.read_event_into(&mut buf).map_err(|e| format!("The guide is not valid XMLTV: {e}"))?;
        match event {
            Event::Start(e) | Event::Empty(e) if e.local_name().as_ref() == "tv" => any_tv = true,
            Event::Start(e) if e.local_name().as_ref() == "programme" => {
                program = programme(&e).filter(|p| p.stop > from && p.start < to && wanted.contains(&p.channel));
                has_title = false;
                has_description = false;
            }
            Event::Start(e) if program.is_some() => {
                field = match e.local_name().as_ref() {
                    "title" if !has_title => 1,
                    "desc" if !has_description => 2,
                    _ => 0,
                };
            }
            Event::Text(t) if field != 0 => push(&mut program, field, &t.xml10_content()),
            Event::CData(t) if field != 0 => push(&mut program, field, &t.xml10_content()),
            Event::GeneralRef(r) if field != 0 => {
                let name = r.xml10_content();
                let text = match r.resolve_char_ref() {
                    Ok(Some(ch)) => ch.to_string(),
                    _ => resolve_predefined_entity(&name).unwrap_or("").to_string(),
                };
                push(&mut program, field, &text);
            }
            Event::End(e) => match e.local_name().as_ref() {
                "title" if field == 1 => {
                    field = 0;
                    has_title = true;
                }
                "desc" if field == 2 => {
                    field = 0;
                    has_description = true;
                }
                "programme" => {
                    if let Some(mut p) = program.take() {
                        p.title = p.title.trim().to_string();
                        p.description = p.description.trim().to_string();
                        kept += 1;
                        found(p);
                    }
                    field = 0;
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    if !any_tv {
        return Err("The guide is not valid XMLTV: the <tv> element is missing".into());
    }
    Ok(kept)
}

fn push(program: &mut Option<Program>, field: u8, text: &str) {
    if let Some(p) = program.as_mut() {
        if field == 1 { p.title.push_str(text) } else { p.description.push_str(text) }
    }
}

fn programme(e: &BytesStart) -> Option<Program> {
    let mut p = Program::default();
    for attr in e.attributes().flatten() {
        let value = attr.normalized_value(quick_xml::XmlVersion::Implicit1_0).ok()?;
        match attr.key.local_name().as_ref() {
            "channel" => p.channel = value.trim().to_lowercase(),
            "start" => p.start = time(&value)?,
            "stop" => p.stop = time(&value)?,
            _ => {}
        }
    }
    // Without an end, the program lasts until the next one; an hour is a safe guess for the screen.
    if p.stop <= p.start {
        p.stop = p.start + 3600;
    }
    (!p.channel.is_empty() && p.start > 0).then_some(p)
}

/// `20261217150000 +0100` (the time zone and the seconds are optional) to Unix time.
pub fn time(text: &str) -> Option<i64> {
    let text = text.trim();
    let (stamp, zone) = text.split_once(' ').map_or((text, ""), |(s, z)| (s, z.trim()));
    let digits: String = stamp.chars().take_while(char::is_ascii_digit).collect();
    if digits.len() < 12 {
        return None;
    }
    let num = |a: usize, b: usize| digits.get(a..b).and_then(|s| s.parse::<i64>().ok());
    let (y, mo, d, h, mi) = (num(0, 4)?, num(4, 6)?, num(6, 8)?, num(8, 10)?, num(10, 12)?);
    let s = num(12, 14).unwrap_or(0);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    let offset = if zone.len() == 5 && (zone.starts_with('+') || zone.starts_with('-')) {
        let sign = if zone.starts_with('-') { -1 } else { 1 };
        let hh: i64 = zone[1..3].parse().ok()?;
        let mm: i64 = zone[3..5].parse().ok()?;
        sign * (hh * 3600 + mm * 60)
    } else {
        0
    };
    Some(days_from_civil(y, mo, d) * 86400 + h * 3600 + mi * 60 + s - offset)
}

/// Days since 1970-01-01 (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const GUIDE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE tv SYSTEM "xmltv.dtd">
<tv generator-info-name="x">
  <channel id="News.br"><display-name>News</display-name></channel>
  <programme start="20261217150000 +0000" stop="20261217160000 +0000" channel="News.br">
    <title lang="pt">Jornal &amp; Mais &#233;</title><title lang="en">News</title>
    <desc>Hoje: <![CDATA[<b>tudo</b>]]></desc>
  </programme>
  <programme start="20261217160000 -0300" stop="20261217170000 -0300" channel="news.br"><title>Tarde</title></programme>
  <programme start="20261217150000 +0000" stop="20261217160000 +0000" channel="other"><title>Skip</title></programme>
  <programme start="20200101000000 +0000" stop="20200101010000 +0000" channel="news.br"><title>Old</title></programme>
</tv>"#;

    fn wanted() -> HashSet<String> {
        ["news.br".to_string()].into()
    }

    #[test]
    fn reads_times() {
        assert_eq!(time("19700101000000 +0000"), Some(0));
        assert_eq!(time("20261217150000 +0000"), Some(1_797_519_600));
        assert_eq!(time("20261217120000 -0300"), Some(1_797_519_600));
        assert_eq!(time("202612171500"), Some(1_797_519_600));
        assert_eq!(time("2026"), None);
        assert_eq!(time("20261317150000"), None);
    }

    #[test]
    fn keeps_wanted_programs_in_the_period() {
        let mut got = Vec::new();
        let kept = read(GUIDE.as_bytes(), &wanted(), 1_797_000_000, 1_798_000_000, |p| got.push(p)).unwrap();
        assert_eq!(kept, 2);
        assert_eq!(got[0].title, "Jornal & Mais é");
        assert_eq!(got[0].description, "Hoje: <b>tudo</b>");
        assert_eq!(got[0].channel, "news.br");
        assert_eq!(got[1].title, "Tarde");
        assert_eq!(got[1].start, 1_797_519_600 + 4 * 3600);
    }

    #[test]
    fn opens_packed_guides() {
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(GUIDE.as_bytes()).unwrap();
        let reader = open(std::io::Cursor::new(gz.finish().unwrap())).unwrap();
        assert_eq!(read(reader, &wanted(), 0, i64::MAX, |_| ()).unwrap(), 3);
        let mut xz = Vec::new();
        lzma_rs::xz_compress(&mut GUIDE.as_bytes(), &mut xz).unwrap();
        assert_eq!(read(open(std::io::Cursor::new(xz)).unwrap(), &wanted(), 0, i64::MAX, |_| ()).unwrap(), 3);
        assert_eq!(read(open(std::io::Cursor::new(GUIDE.as_bytes().to_vec())).unwrap(), &wanted(), 0, i64::MAX, |_| ()).unwrap(), 3);
    }

    #[test]
    fn refuses_what_is_not_a_guide() {
        assert!(read("<html><body>Not found</body></html>".as_bytes(), &wanted(), 0, i64::MAX, |_| ()).is_err());
    }
}
