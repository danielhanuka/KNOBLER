//! In-memory pages for the headless fixture workflow.
//!
//! Pages live under the fixture root as `<host>/<path>`. Resolution stays
//! inside that root. Non-fixture schemes are not fetched.

use crate::grant::{self, Url};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    NoSuchElement(String),
    Hidden(String),
    LiveDeferred,
    MissingPage(String),
    InvalidUrl(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Elem {
    id: String,
    hidden: bool,
    reveal: Option<String>,
    text: String,
}

#[derive(Clone, Debug, Default)]
pub struct Session {
    url: Option<String>,
    elems: Vec<Elem>,
}

impl Session {
    pub fn url(&self) -> Option<&str> {
        self.url.as_deref()
    }

    pub fn navigate(&mut self, fixtures: &Path, url_text: &str) -> std::result::Result<(), Fault> {
        let url =
            grant::parse_url(url_text).ok_or_else(|| Fault::InvalidUrl(url_text.to_string()))?;
        if url.scheme != "fixture" {
            return Err(Fault::LiveDeferred);
        }
        let path = resolve(fixtures, &url)?;
        let html = std::fs::read_to_string(&path)
            .map_err(|e| Fault::MissingPage(format!("{}: {e}", path.display())))?;
        self.elems = parse_html(&html);
        self.url = Some(url.display());
        Ok(())
    }

    pub fn read_text(&self, id: &str) -> std::result::Result<String, Fault> {
        let elem = self
            .elems
            .iter()
            .find(|e| e.id == id)
            .ok_or_else(|| Fault::NoSuchElement(id.to_string()))?;
        if elem.hidden {
            return Err(Fault::Hidden(id.to_string()));
        }
        Ok(elem.text.clone())
    }

    pub fn set_text(&mut self, id: &str, text: &str) -> std::result::Result<(), Fault> {
        let elem = self
            .elems
            .iter_mut()
            .find(|elem| elem.id == id)
            .ok_or_else(|| Fault::NoSuchElement(id.to_string()))?;
        if elem.hidden {
            return Err(Fault::Hidden(id.to_string()));
        }
        elem.text = text.to_string();
        Ok(())
    }

    pub fn click(&mut self, id: &str) -> std::result::Result<(), Fault> {
        let reveal = self
            .elems
            .iter()
            .find(|e| e.id == id)
            .ok_or_else(|| Fault::NoSuchElement(id.to_string()))?
            .reveal
            .clone();
        if let Some(target) = reveal
            && let Some(elem) = self.elems.iter_mut().find(|e| e.id == target)
        {
            elem.hidden = false;
        }
        Ok(())
    }
}

fn resolve(fixtures: &Path, url: &Url) -> std::result::Result<PathBuf, Fault> {
    if url.host.is_empty() || url.host.contains('/') || url.host.contains("..") {
        return Err(Fault::InvalidUrl(url.display()));
    }
    let mut path = fixtures.to_path_buf();
    path.push(&url.host);
    for seg in url.path.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." || seg.contains('\0') {
            return Err(Fault::InvalidUrl(url.display()));
        }
        path.push(seg);
    }
    let root = fixtures
        .canonicalize()
        .map_err(|e| Fault::MissingPage(e.to_string()))?;
    let canon = path.canonicalize().map_err(|_| {
        Fault::MissingPage(format!(
            "fixture page {} is not in the fixture root",
            path.display()
        ))
    })?;
    if !canon.starts_with(&root) {
        return Err(Fault::InvalidUrl(url.display()));
    }
    Ok(canon)
}

fn parse_html(input: &str) -> Vec<Elem> {
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    while i < chars.len() {
        if chars[i] != '<' {
            i += 1;
            continue;
        }
        if chars.get(i + 1) == Some(&'!')
            || chars.get(i + 1) == Some(&'/')
            || chars.get(i + 1) == Some(&'?')
        {
            while i < chars.len() && chars[i] != '>' {
                i += 1;
            }
            i = (i + 1).min(chars.len());
            continue;
        }
        i += 1;
        let start = i;
        while i < chars.len() && chars[i].is_ascii_alphanumeric() {
            i += 1;
        }
        if start == i {
            continue;
        }
        let mut attrs: Vec<(String, String)> = Vec::new();
        loop {
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            if i >= chars.len() || chars[i] == '>' {
                if i < chars.len() {
                    i += 1;
                }
                break;
            }
            if chars[i] == '/' {
                i += 1;
                continue;
            }
            let a0 = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '-') {
                i += 1;
            }
            let key: String = chars[a0..i].iter().collect();
            if key.is_empty() {
                i += 1;
                continue;
            }
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            if chars.get(i) == Some(&'=') {
                i += 1;
                while i < chars.len() && chars[i].is_whitespace() {
                    i += 1;
                }
                if chars.get(i) == Some(&'"') {
                    i += 1;
                    let v0 = i;
                    while i < chars.len() && chars[i] != '"' {
                        i += 1;
                    }
                    let val: String = chars[v0..i].iter().collect();
                    if i < chars.len() {
                        i += 1;
                    }
                    attrs.push((key, val));
                }
            } else {
                attrs.push((key, String::new()));
            }
        }
        let t0 = i;
        while i < chars.len() && chars[i] != '<' {
            i += 1;
        }
        let text: String = chars[t0..i].iter().collect();
        let Some(id) = attr(&attrs, "id") else {
            continue;
        };
        out.push(Elem {
            id,
            hidden: attrs.iter().any(|(k, _)| k == "hidden"),
            reveal: attr(&attrs, "data-reveal"),
            text: text.trim().to_string(),
        });
    }
    out
}

fn attr(attrs: &[(String, String)], key: &str) -> Option<String> {
    attrs.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_reveals_hidden_text() {
        let html = r#"<button id="reveal" data-reveal="result">Show</button>
<p id="result" hidden>workflow-ok</p>"#;
        let mut session = Session {
            url: None,
            elems: parse_html(html),
        };
        assert!(session.read_text("result").is_err());
        session.click("reveal").unwrap();
        assert_eq!(session.read_text("result").unwrap(), "workflow-ok");
    }
}
