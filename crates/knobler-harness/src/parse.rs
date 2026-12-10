use std::collections::BTreeMap;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Value {
    String(String),
    Bool(bool),
    List(Vec<String>),
}

impl Value {
    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(value) => Some(value),
            _ => None,
        }
    }

    pub(crate) fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }

    pub(crate) fn as_list(&self) -> Option<&[String]> {
        match self {
            Self::List(value) => Some(value),
            _ => None,
        }
    }
}

pub(crate) type Map = BTreeMap<String, Value>;

pub(crate) fn parse_yaml(text: &str) -> std::result::Result<Map, String> {
    let mut map = Map::new();
    let lines: Vec<&str> = text.split('\n').collect();
    let mut index = 0;
    while index < lines.len() {
        let raw = lines[index].trim_end_matches('\r');
        if raw.contains('\t') {
            return Err("tabs are not allowed".into());
        }
        if raw.starts_with(' ') {
            return Err("unexpected indent".into());
        }
        let line = strip_comment(raw).trim();
        if line.is_empty() {
            index += 1;
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            return Err("expected a key".into());
        };
        if !valid_key(key) {
            return Err(format!("invalid key {key}"));
        }
        if map.contains_key(key) {
            return Err(format!("duplicate key {key}"));
        }
        let value = value.trim();
        if value.is_empty() {
            index += 1;
            let mut items = Vec::new();
            while index < lines.len() {
                let raw = lines[index].trim_end_matches('\r');
                if raw.contains('\t') {
                    return Err("tabs are not allowed".into());
                }
                if raw.trim().is_empty() {
                    index += 1;
                    continue;
                }
                if !raw.starts_with(' ') {
                    break;
                }
                let item = strip_comment(raw).trim();
                let Some(rest) = item.strip_prefix("- ") else {
                    return Err("expected a list item".into());
                };
                match parse_scalar(rest.trim())? {
                    Value::String(text) => items.push(text),
                    Value::Bool(flag) => items.push(flag.to_string()),
                    Value::List(_) => return Err("nested lists are not allowed".into()),
                }
                index += 1;
            }
            map.insert(key.to_owned(), Value::List(items));
            continue;
        }
        map.insert(key.to_owned(), parse_scalar(value)?);
        index += 1;
    }
    Ok(map)
}

/// Returns the front-matter map and the body. `Ok(None)` means the text has no
/// front matter. Broken fences are an error so a skill cannot skip its header.
pub(crate) fn front_matter(text: &str) -> std::result::Result<Option<(Map, String)>, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let Some(rest) = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
    else {
        return Ok(None);
    };
    let Some((yaml, body)) = split_front(rest) else {
        return Err("unclosed front matter".into());
    };
    Ok(Some((parse_yaml(yaml)?, body.to_owned())))
}

fn split_front(rest: &str) -> Option<(&str, &str)> {
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end_matches(['\n', '\r']) == "---" {
            return Some((
                rest[..offset].trim_end_matches(['\n', '\r']),
                &rest[offset + line.len()..],
            ));
        }
        offset += line.len();
    }
    None
}

fn parse_scalar(value: &str) -> std::result::Result<Value, String> {
    if value == "true" {
        return Ok(Value::Bool(true));
    }
    if value == "false" {
        return Ok(Value::Bool(false));
    }
    if let Some(inner) = value.strip_prefix('"') {
        let Some(inner) = inner.strip_suffix('"') else {
            return Err("unterminated string".into());
        };
        return Ok(Value::String(unescape(inner)?));
    }
    if value.is_empty() || value.chars().any(|c| c.is_control()) {
        return Err("invalid scalar".into());
    }
    Ok(Value::String(value.to_owned()))
}

fn unescape(text: &str) -> std::result::Result<String, String> {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            _ => return Err("bad escape".into()),
        }
    }
    Ok(out)
}

fn valid_key(key: &str) -> bool {
    let mut chars = key.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() => {}
        _ => return false,
    }
    key.len() <= 64 && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn strip_comment(line: &str) -> &str {
    let mut in_quote = false;
    let mut escaped = false;
    for (index, ch) in line.char_indices() {
        if in_quote {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' {
                escaped = true;
                continue;
            }
            if ch == '"' {
                in_quote = false;
            }
            continue;
        }
        if ch == '"' {
            in_quote = true;
            continue;
        }
        if ch == '#' {
            return line[..index].trim_end();
        }
    }
    line.trim_end()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalars_lists_comments_and_duplicates() {
        let map = parse_yaml(
            "enabled: false\nname: \"audit\"\n# comment\ntests:\n  - audit-ok\n  - other\n",
        )
        .expect("parse");
        assert_eq!(map.get("enabled").and_then(Value::as_bool), Some(false));
        assert_eq!(map.get("name").and_then(Value::as_str), Some("audit"));
        let tests = map.get("tests").and_then(Value::as_list).expect("list");
        assert_eq!(tests, ["audit-ok".to_string(), "other".to_string()]);
        let quoted = parse_yaml("enabled: \"true\"\n").expect("quoted");
        assert_eq!(quoted.get("enabled").and_then(Value::as_bool), None);
        assert_eq!(quoted.get("enabled").and_then(Value::as_str), Some("true"));
        assert!(parse_yaml("enabled: true\nenabled: false\n").is_err());
    }

    #[test]
    fn crlf_front_matter_with_lf_rule_in_body() {
        let text = "---\r\nname: crlf\r\ndescription: \"x\"\r\n---\r\nBody\n---\nAfter\n";
        let (map, body) = front_matter(text).expect("front").expect("present");
        assert_eq!(map.get("name").and_then(Value::as_str), Some("crlf"));
        assert_eq!(body, "Body\n---\nAfter\n");
    }

    #[test]
    fn front_matter_round_trip() {
        let text = "---\nname: demo\ndescription: \"a skill\"\n---\nbody\n";
        let (map, body) = front_matter(text).expect("front").expect("present");
        assert_eq!(map.get("name").and_then(Value::as_str), Some("demo"));
        assert_eq!(body, "body\n");
        assert!(front_matter("# no header\n").expect("none").is_none());
    }
}
