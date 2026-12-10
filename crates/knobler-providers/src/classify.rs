//! Turns one raw output line of the official binary into KCP provider events.
//! Anything the manifest does not describe is protocol drift, never silently dropped.

use knobler_proto::{Object, ProviderEvent, QuotaStatus, Value};

use crate::manifest::{Manifest, StreamFormat};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    Stdout,
    Stderr,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Classified {
    pub events: Vec<ProviderEvent>,
    pub session: Option<String>,
    pub quota: bool,
    pub auth: bool,
    pub done: bool,
    pub drift: Option<String>,
}

pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for n in chars.by_ref() {
                    if n.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else if c != '\r' {
            out.push(c);
        }
    }
    out
}

fn event(kind: &str, text: Option<String>) -> ProviderEvent {
    ProviderEvent {
        kind: kind.into(),
        payload: text.map(|t| Object::from([("text".to_string(), Value::String(t))])),
        quota: None,
    }
}

fn matches_any(line: &str, signatures: &[String]) -> bool {
    let lower = line.to_ascii_lowercase();
    signatures
        .iter()
        .any(|s| !s.is_empty() && lower.contains(&s.to_ascii_lowercase()))
}

fn dig<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    let mut cur = value;
    for seg in path.split('.') {
        cur = match cur {
            Value::Object(o) => o.get(seg)?,
            Value::Array(a) => a.get(seg.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(cur)
}

fn find_text(value: &Value, paths: &[String]) -> Option<String> {
    paths.iter().find_map(|p| match dig(value, p) {
        Some(Value::String(s)) => Some(s.clone()),
        _ => None,
    })
}

pub fn quota_event(line: &str) -> ProviderEvent {
    let mut e = event("quota_exhausted", Some(line.trim().to_string()));
    e.quota = Some(QuotaStatus {
        exhausted: true,
        window: window_in(line),
        reset_at: None,
    });
    e
}

fn window_in(line: &str) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    [
        "5-hour",
        "five hour",
        "daily",
        "weekly",
        "monthly",
        "hourly",
    ]
    .iter()
    .find(|w| lower.contains(*w))
    .map(|w| w.to_string())
}

pub fn classify(manifest: &Manifest, stream: Stream, raw: &str) -> Classified {
    let line = strip_ansi(raw);
    let mut out = Classified::default();
    if line.trim().is_empty() {
        return out;
    }
    // Signatures are matched on stderr and on declared error events only, so a model that talks
    // about quotas in its answer cannot be mistaken for exhaustion.
    let mut signature_scope = stream == Stream::Stderr;
    match (manifest.stream, stream) {
        (StreamFormat::TextLines, Stream::Stdout) => {
            out.events.push(event("text", Some(line.clone())))
        }
        (StreamFormat::TextLines, Stream::Stderr) => {}
        (StreamFormat::JsonLines, Stream::Stderr) => {}
        (StreamFormat::JsonLines, Stream::Stdout) => match Value::parse(&line) {
            Err(e) => out.drift = Some(format!("unparsable line ({e}): {}", line.trim())),
            Ok(value) => {
                let kind = match &value {
                    Value::Object(o) => match o.get(&manifest.kind_field) {
                        Some(Value::String(k)) => Some(k.clone()),
                        _ => None,
                    },
                    _ => None,
                };
                match kind {
                    None => {
                        out.drift = Some(format!("line has no `{}` field", manifest.kind_field))
                    }
                    Some(k) if manifest.ignore_kinds.contains(&k) => {}
                    Some(k) => {
                        signature_scope |= manifest.error_kinds.contains(&k);
                        match manifest.event_map.get(&k) {
                            None => out.drift = Some(format!("unmapped event kind `{k}`")),
                            Some(mapped) => {
                                if let Some(p) = &manifest.session_path {
                                    if let Some(Value::String(s)) = dig(&value, p) {
                                        out.session = Some(s.clone());
                                    }
                                }
                                let body = find_text(&value, &manifest.text_paths);
                                match mapped.as_str() {
                                    "session" => {}
                                    "turn_done" => out.done = true,
                                    "text" | "side_effect" | "success_claim" => {
                                        if body.is_none() {
                                            out.drift = Some(format!(
                                                "`{k}` carries no text at any declared path"
                                            ));
                                        } else {
                                            out.events.push(event(mapped, body));
                                        }
                                    }
                                    "error" => out.events.push(event("error", body)),
                                    other => out.events.push(event(other, body)),
                                }
                            }
                        }
                    }
                }
            }
        },
    }
    if signature_scope {
        if matches_any(&line, &manifest.quota_signatures) {
            out.quota = true;
            out.events.retain(|e| e.kind != "error");
            out.events.push(quota_event(&line));
        } else if matches_any(&line, &manifest.auth_signatures) {
            out.auth = true;
            out.events.retain(|e| e.kind != "error");
            out.events
                .push(event("auth_required", Some(line.trim().to_string())));
        }
    }
    out
}
