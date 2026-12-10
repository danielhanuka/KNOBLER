//! Session recorder and replay fixtures. One real session per adapter is passed through the
//! redactor and stored as JSON lines: a header, then every raw output line, then the exit code.

use std::path::Path;

use knobler_proto::{Object, Value};

use crate::classify::Stream;
use crate::policy;
use crate::redact::redact;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Line(Stream, String),
    Exit(i32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recording {
    pub adapter: String,
    pub cli_version: String,
    /// `recorded` for a real session, `synthetic` for a shape-only fixture (never counted live).
    pub origin: String,
    pub recorded_at: String,
    pub model: Option<String>,
    pub prompt: String,
    pub items: Vec<Item>,
}

fn s(v: &str) -> Value {
    Value::String(v.into())
}

impl Recording {
    pub fn to_jsonl(&self) -> String {
        let mut head = Object::new();
        head.insert("knobler_recording".into(), s("1"));
        head.insert("adapter".into(), s(&self.adapter));
        head.insert("cli_version".into(), s(&self.cli_version));
        head.insert("origin".into(), s(&self.origin));
        head.insert("recorded_at".into(), s(&self.recorded_at));
        head.insert("prompt".into(), s(&self.prompt));
        if let Some(m) = &self.model {
            head.insert("model".into(), s(m));
        }
        let mut out = Value::Object(head).to_json();
        out.push('\n');
        for item in &self.items {
            let mut o = Object::new();
            match item {
                Item::Line(stream, line) => {
                    let name = if *stream == Stream::Stdout {
                        "stdout"
                    } else {
                        "stderr"
                    };
                    o.insert("s".into(), s(name));
                    o.insert("l".into(), s(line));
                }
                Item::Exit(code) => {
                    o.insert("s".into(), s("exit"));
                    o.insert("code".into(), Value::Number(code.to_string()));
                }
            }
            out.push_str(&Value::Object(o).to_json());
            out.push('\n');
        }
        out
    }

    pub fn parse(jsonl: &str) -> Result<Self, String> {
        let mut lines = jsonl.lines().filter(|l| !l.trim().is_empty());
        let head = Value::parse(lines.next().ok_or("empty recording")?)?;
        let h = head.as_object()?;
        let get = |k: &str| match h.get(k) {
            Some(Value::String(v)) => Ok(v.clone()),
            _ => Err(format!("recording header lacks {k}")),
        };
        if get("knobler_recording")? != "1" {
            return Err("unsupported recording version".into());
        }
        let mut items = Vec::new();
        for line in lines {
            let v = Value::parse(line)?;
            let o = v.as_object()?;
            let kind = match o.get("s") {
                Some(Value::String(k)) => k.as_str(),
                _ => return Err("recording item lacks s".into()),
            };
            items.push(match kind {
                "exit" => match o.get("code") {
                    Some(Value::Number(n)) => Item::Exit(n.parse().map_err(|_| "bad exit code")?),
                    _ => return Err("exit item lacks code".into()),
                },
                "stdout" | "stderr" => match o.get("l") {
                    Some(Value::String(l)) => Item::Line(
                        if kind == "stdout" {
                            Stream::Stdout
                        } else {
                            Stream::Stderr
                        },
                        l.clone(),
                    ),
                    _ => return Err("line item lacks l".into()),
                },
                other => return Err(format!("unknown recording item: {other}")),
            });
        }
        Ok(Self {
            adapter: get("adapter")?,
            cli_version: get("cli_version")?,
            origin: get("origin")?,
            recorded_at: get("recorded_at")?,
            model: get("model").ok(),
            prompt: get("prompt")?,
            items,
        })
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        policy::deny_credential_path(path)?;
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let rec = Self::parse(&text)?;
        if rec.is_dirty() {
            return Err(format!(
                "{}: recording holds unredacted content",
                path.display()
            ));
        }
        Ok(rec)
    }

    /// Redact every line in place. The header prompt is redacted too.
    pub fn redacted(mut self) -> Self {
        self.prompt = redact(&self.prompt);
        for item in &mut self.items {
            if let Item::Line(_, l) = item {
                *l = redact(l);
            }
        }
        self
    }

    pub fn is_dirty(&self) -> bool {
        crate::redact::is_dirty(&self.prompt)
            || self
                .items
                .iter()
                .any(|i| matches!(i, Item::Line(_, l) if crate::redact::is_dirty(l)))
    }
}
