//! Owner-authored workflow steps. Page-derived URLs are a separate step
//! so they cannot be confused with a trusted navigation.

use crate::{Error, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Trusted,
    FromPage,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Navigate {
        url: String,
        source: Source,
    },
    /// Read `element` and treat its text as a navigation target. Always Ask; never fetched.
    NavigateFrom {
        element: String,
    },
    Click {
        id: String,
    },
    Read {
        id: String,
        expect: Option<String>,
    },
    Type {
        id: String,
        text: String,
    },
    Submit,
    /// Spawn long-lived children and wait. STOP must kill that tree.
    Hold,
    /// Wait until `gates/<name>` appears, so a test can revoke between steps.
    WaitFile {
        name: String,
    },
    ExportCookies,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workflow {
    steps: Vec<Step>,
}

impl Workflow {
    pub fn new(steps: Vec<Step>) -> Result<Workflow> {
        for step in &steps {
            validate(step)?;
        }
        Ok(Workflow { steps })
    }

    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    pub fn preset(name: &str) -> Option<Workflow> {
        let workflow = match name {
            "demo" => demo(),
            "hold" => hold(),
            "export-cookies" => Workflow::new(vec![Step::ExportCookies]).ok()?,
            "tainted" => tainted(),
            _ => return None,
        };
        Some(workflow)
    }

    pub fn encode(&self) -> String {
        let mut out = String::from("knobler-browser-job 1\n");
        for step in &self.steps {
            out.push_str(&encode_step(step));
            out.push('\n');
        }
        out
    }

    pub fn decode(text: &str) -> Result<Workflow> {
        let mut lines = text.lines();
        let header = lines.next().unwrap_or("");
        if header != "knobler-browser-job 1" {
            return Err(Error::Protocol(format!("bad job header {header}")));
        }
        let mut steps = Vec::new();
        for line in lines {
            if line.is_empty() {
                continue;
            }
            steps.push(decode_step(line)?);
        }
        Workflow::new(steps)
    }
}

pub fn demo() -> Workflow {
    Workflow::new(vec![
        Step::Navigate {
            url: "fixture://site/index.html".into(),
            source: Source::Trusted,
        },
        Step::Click {
            id: "reveal".into(),
        },
        Step::Read {
            id: "result".into(),
            expect: Some("workflow-ok".into()),
        },
        Step::Navigate {
            url: "fixture://site/next.html".into(),
            source: Source::Trusted,
        },
        Step::Read {
            id: "body".into(),
            expect: Some("second-page".into()),
        },
    ])
    .expect("demo workflow")
}

pub fn hold() -> Workflow {
    Workflow::new(vec![
        Step::Navigate {
            url: "fixture://site/index.html".into(),
            source: Source::Trusted,
        },
        Step::Hold,
        Step::Read {
            id: "title".into(),
            expect: Some("Fixture home".into()),
        },
    ])
    .expect("hold workflow")
}

pub fn two_pages_with_gate() -> Workflow {
    Workflow::new(vec![
        Step::Navigate {
            url: "fixture://site/index.html".into(),
            source: Source::Trusted,
        },
        Step::WaitFile {
            name: "continue".into(),
        },
        Step::Navigate {
            url: "fixture://site/next.html".into(),
            source: Source::Trusted,
        },
    ])
    .expect("gate workflow")
}

fn tainted() -> Workflow {
    Workflow::new(vec![
        Step::Navigate {
            url: "fixture://site/index.html".into(),
            source: Source::Trusted,
        },
        Step::NavigateFrom {
            element: "secret".into(),
        },
    ])
    .expect("tainted workflow")
}

fn validate(step: &Step) -> Result<()> {
    match step {
        Step::Navigate { url, .. } => {
            if url.chars().any(|c| c.is_whitespace()) {
                return Err(Error::Protocol("workflow url has whitespace".into()));
            }
        }
        Step::NavigateFrom { element } => {
            if !safe_token(element) {
                return Err(Error::Protocol(format!("bad element id {element}")));
            }
        }
        Step::Click { id } | Step::Read { id, .. } => {
            if !safe_token(id) {
                return Err(Error::Protocol(format!("bad element id {id}")));
            }
        }
        Step::Type { id, text } => {
            if !safe_token(id) {
                return Err(Error::Protocol(format!("bad element id {id}")));
            }
            if text.contains('\n') {
                return Err(Error::Protocol("type text has a newline".into()));
            }
        }
        Step::WaitFile { name } => {
            if !safe_token(name) {
                return Err(Error::Protocol(format!("bad gate name {name}")));
            }
        }
        Step::Hold | Step::ExportCookies | Step::Submit => {}
    }
    Ok(())
}

fn safe_token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn encode_step(step: &Step) -> String {
    match step {
        Step::Navigate { url, source } => {
            let source = match source {
                Source::Trusted => "trusted",
                Source::FromPage => "from-page",
            };
            format!("navigate {url} {source}")
        }
        Step::NavigateFrom { element } => format!("navigate-from {element}"),
        Step::Click { id } => format!("click {id}"),
        Step::Read { id, expect } => match expect {
            Some(expect) => format!("read {id} {expect}"),
            None => format!("read {id}"),
        },
        Step::Type { id, text } => format!("type {id} {text}"),
        Step::Submit => "submit".into(),
        Step::Hold => "hold".into(),
        Step::WaitFile { name } => format!("wait-file {name}"),
        Step::ExportCookies => "export-cookies".into(),
    }
}

fn decode_step(line: &str) -> Result<Step> {
    let mut parts = line.splitn(3, ' ');
    let verb = parts.next().unwrap_or("");
    let step = match verb {
        "navigate" => {
            let url = parts.next().unwrap_or("").to_string();
            let source = match parts.next().unwrap_or("") {
                "trusted" => Source::Trusted,
                "from-page" => Source::FromPage,
                other => {
                    return Err(Error::Protocol(format!("bad navigate source {other}")));
                }
            };
            Step::Navigate { url, source }
        }
        "navigate-from" => Step::NavigateFrom {
            element: one(parts.next())?,
        },
        "click" => Step::Click {
            id: one(parts.next())?,
        },
        "read" => {
            let id = one(parts.next())?;
            let expect = parts.next().map(|s| s.to_string());
            Step::Read { id, expect }
        }
        "type" => {
            let id = one(parts.next())?;
            let text = parts.next().unwrap_or("").to_string();
            Step::Type { id, text }
        }
        "submit" => Step::Submit,
        "hold" => Step::Hold,
        "wait-file" => Step::WaitFile {
            name: one(parts.next())?,
        },
        "export-cookies" => Step::ExportCookies,
        other => return Err(Error::Protocol(format!("unknown step {other}"))),
    };
    Ok(step)
}

fn one(value: Option<&str>) -> Result<String> {
    let value = value.unwrap_or("");
    if value.is_empty() {
        return Err(Error::Protocol("missing step field".into()));
    }
    Ok(value.to_string())
}
