//! Minimal reader for Valve's VDF/ACF format (text with braces and quotes).

use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Str(String),
    Map(BTreeMap<String, Value>),
}

impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Map(m) => m.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_map(&self) -> Option<&BTreeMap<String, Value>> {
        match self {
            Value::Map(m) => Some(m),
            _ => None,
        }
    }
}

/// Binary format, used in `shortcuts.vdf`. Numbers become text.
pub fn parse_binary(bytes: &[u8]) -> Option<Value> {
    fn text(bytes: &[u8], at: &mut usize) -> Option<String> {
        let end = *at + bytes.get(*at..)?.iter().position(|b| *b == 0)?;
        let s = String::from_utf8_lossy(&bytes[*at..end]).into_owned();
        *at = end + 1;
        Some(s)
    }
    fn map(bytes: &[u8], at: &mut usize, depth: usize) -> Option<BTreeMap<String, Value>> {
        let mut out = BTreeMap::new();
        loop {
            let kind = *bytes.get(*at)?;
            *at += 1;
            if kind == 8 {
                return Some(out);
            }
            let key = text(bytes, at)?;
            let value = match kind {
                0 if depth < 16 => Value::Map(map(bytes, at, depth + 1)?),
                1 => Value::Str(text(bytes, at)?),
                2 => {
                    let n: [u8; 4] = bytes.get(*at..*at + 4)?.try_into().ok()?;
                    *at += 4;
                    Value::Str(i32::from_le_bytes(n).to_string())
                }
                _ => return None,
            };
            out.insert(key, value);
        }
    }
    map(bytes, &mut 0, 0).map(Value::Map)
}

fn tokens(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = input.chars().peekable();
    while let Some(&c) = chars.peek() {
        match c {
            '"' => {
                chars.next();
                let mut s = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '\\' => match chars.next() {
                            Some('n') => s.push('\n'),
                            Some('t') => s.push('\t'),
                            Some(o) => s.push(o),
                            None => break,
                        },
                        '"' => break,
                        _ => s.push(c),
                    }
                }
                out.push(format!("s{s}"));
            }
            '{' | '}' => {
                out.push(c.to_string());
                chars.next();
            }
            '/' => {
                // line comment
                while let Some(&c) = chars.peek() {
                    if c == '\n' { break; }
                    chars.next();
                }
            }
            _ => {
                chars.next();
            }
        }
    }
    out
}

fn parse_map(toks: &[String], pos: &mut usize) -> Result<BTreeMap<String, Value>, String> {
    let mut map = BTreeMap::new();
    while *pos < toks.len() {
        let t = &toks[*pos];
        if t == "}" {
            *pos += 1;
            return Ok(map);
        }
        let key = t.strip_prefix('s').ok_or("expected a key")?.to_string();
        *pos += 1;
        let next = toks.get(*pos).ok_or("unexpected end")?;
        if next == "{" {
            *pos += 1;
            map.insert(key, Value::Map(parse_map(toks, pos)?));
        } else {
            let v = next.strip_prefix('s').ok_or("expected a value")?.to_string();
            *pos += 1;
            map.insert(key, Value::Str(v));
        }
    }
    Ok(map)
}

pub fn parse(input: &str) -> Result<Value, String> {
    let toks = tokens(input);
    let mut pos = 0;
    Ok(Value::Map(parse_map(&toks, &mut pos)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nested() {
        let v = parse("\"AppState\"\n{\n\t\"appid\"\t\"570\"\n\t\"name\" \"Dota 2\"\n}").unwrap();
        let s = v.get("AppState").unwrap();
        assert_eq!(s.get("appid").unwrap().as_str(), Some("570"));
        assert_eq!(s.get("name").unwrap().as_str(), Some("Dota 2"));
    }
}
