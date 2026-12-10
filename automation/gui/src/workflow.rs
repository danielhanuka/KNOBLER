//! Owner-authored GUI workflow steps. Sensitive steps are distinct verbs so
//! they cannot be confused with a benign click or read.

use crate::action::GAction;
use crate::{Error, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Focus {
        app: String,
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
    Delete {
        id: String,
    },
    Export {
        id: String,
    },
    RevealSecret {
        id: String,
    },
    Install {
        id: String,
    },
    Send {
        id: String,
    },
    /// Spawn long-lived children and wait. STOP or lock must halt that tree.
    Hold,
    /// Wait until `gates/<name>` appears, so a test can lock between steps.
    WaitFile {
        name: String,
    },
}

impl Step {
    /// The action of a step that needs the owner's approval, if any.
    pub fn sensitive(&self) -> Option<GAction> {
        match self {
            Step::Delete { .. } => Some(GAction::Delete),
            Step::Export { .. } => Some(GAction::Export),
            Step::RevealSecret { .. } => Some(GAction::RevealSecret),
            Step::Install { .. } => Some(GAction::Install),
            Step::Send { .. } => Some(GAction::Send),
            _ => None,
        }
    }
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
            "sensitive-export" => sensitive_export(),
            "sensitive-delete" => sensitive_delete(),
            "sensitive-reveal" => sensitive_reveal(),
            "sensitive-install" => sensitive_install(),
            "sensitive-send" => sensitive_send(),
            _ => return None,
        };
        Some(workflow)
    }

    pub fn encode(&self) -> String {
        let mut out = String::from("knobler-gui-job 1\n");
        for step in &self.steps {
            out.push_str(&encode_step(step));
            out.push('\n');
        }
        out
    }

    pub fn decode(text: &str) -> Result<Workflow> {
        let mut lines = text.lines();
        let header = lines.next().unwrap_or("");
        if header != "knobler-gui-job 1" {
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
        Step::Focus {
            app: "com.example.notes".into(),
        },
        Step::Read {
            id: "title".into(),
            expect: Some("Fixture Notes".into()),
        },
        Step::Type {
            id: "body".into(),
            text: "edited".into(),
        },
        Step::Read {
            id: "body".into(),
            expect: Some("edited".into()),
        },
        Step::Click { id: "save".into() },
        Step::Read {
            id: "saved".into(),
            expect: Some("Saved!".into()),
        },
    ])
    .expect("demo workflow")
}

pub fn hold() -> Workflow {
    Workflow::new(vec![
        Step::Focus {
            app: "com.example.notes".into(),
        },
        Step::Hold,
        Step::Read {
            id: "title".into(),
            expect: Some("Fixture Notes".into()),
        },
    ])
    .expect("hold workflow")
}

pub fn sensitive_export() -> Workflow {
    Workflow::new(vec![
        Step::Focus {
            app: "com.example.notes".into(),
        },
        Step::Export { id: "draft".into() },
    ])
    .expect("sensitive-export workflow")
}

pub fn sensitive_delete() -> Workflow {
    Workflow::new(vec![
        Step::Focus {
            app: "com.example.notes".into(),
        },
        Step::Delete { id: "draft".into() },
    ])
    .expect("sensitive-delete workflow")
}

pub fn sensitive_reveal() -> Workflow {
    Workflow::new(vec![
        Step::Focus {
            app: "com.example.notes".into(),
        },
        Step::RevealSecret {
            id: "password".into(),
        },
    ])
    .expect("sensitive-reveal workflow")
}

pub fn sensitive_install() -> Workflow {
    Workflow::new(vec![
        Step::Focus {
            app: "com.example.notes".into(),
        },
        Step::Install {
            id: "package".into(),
        },
    ])
    .expect("sensitive-install workflow")
}

pub fn sensitive_send() -> Workflow {
    Workflow::new(vec![
        Step::Focus {
            app: "com.example.notes".into(),
        },
        Step::Send {
            id: "message".into(),
        },
    ])
    .expect("sensitive-send workflow")
}

fn validate(step: &Step) -> Result<()> {
    match step {
        Step::Focus { app } => {
            if !valid_bundle(app) {
                return Err(Error::Protocol(format!("bad bundle id {app}")));
            }
        }
        Step::Click { id }
        | Step::Delete { id }
        | Step::Export { id }
        | Step::RevealSecret { id }
        | Step::Install { id }
        | Step::Send { id } => {
            if !safe_token(id) {
                return Err(Error::Protocol(format!("bad element id {id}")));
            }
        }
        Step::Read { id, expect } => {
            if !safe_token(id) {
                return Err(Error::Protocol(format!("bad element id {id}")));
            }
            if expect.as_ref().is_some_and(|v| v.contains(['\n', '\r'])) {
                return Err(Error::Protocol("read expectation has a newline".into()));
            }
        }
        Step::Type { id, text } => {
            if !safe_token(id) {
                return Err(Error::Protocol(format!("bad element id {id}")));
            }
            if text.contains(['\n', '\r']) {
                return Err(Error::Protocol("type text has a newline".into()));
            }
        }
        Step::WaitFile { name } => {
            if !safe_token(name) {
                return Err(Error::Protocol(format!("bad gate name {name}")));
            }
        }
        Step::Hold => {}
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

fn valid_bundle(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value.contains('.')
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-')
}

fn encode_step(step: &Step) -> String {
    match step {
        Step::Focus { app } => format!("focus {app}"),
        Step::Click { id } => format!("click {id}"),
        Step::Read { id, expect } => match expect {
            Some(expect) => format!("read {id} {expect}"),
            None => format!("read {id}"),
        },
        Step::Type { id, text } => format!("type {id} {text}"),
        Step::Delete { id } => format!("delete {id}"),
        Step::Export { id } => format!("export {id}"),
        Step::RevealSecret { id } => format!("reveal-secret {id}"),
        Step::Install { id } => format!("install {id}"),
        Step::Send { id } => format!("send {id}"),
        Step::Hold => "hold".into(),
        Step::WaitFile { name } => format!("wait-file {name}"),
    }
}

fn decode_step(line: &str) -> Result<Step> {
    let mut parts = line.splitn(3, ' ');
    let verb = parts.next().unwrap_or("");
    let step = match verb {
        "focus" => Step::Focus {
            app: one(parts.next())?,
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
        "delete" => Step::Delete {
            id: one(parts.next())?,
        },
        "export" => Step::Export {
            id: one(parts.next())?,
        },
        "reveal-secret" => Step::RevealSecret {
            id: one(parts.next())?,
        },
        "install" => Step::Install {
            id: one(parts.next())?,
        },
        "send" => Step::Send {
            id: one(parts.next())?,
        },
        "hold" => Step::Hold,
        "wait-file" => Step::WaitFile {
            name: one(parts.next())?,
        },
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_step() {
        let steps = vec![
            Step::Focus {
                app: "com.example.notes".into(),
            },
            Step::Click { id: "save".into() },
            Step::Read {
                id: "title".into(),
                expect: Some("x".into()),
            },
            Step::Type {
                id: "body".into(),
                text: "hi".into(),
            },
            Step::Delete { id: "draft".into() },
            Step::Export { id: "draft".into() },
            Step::RevealSecret {
                id: "password".into(),
            },
            Step::Install {
                id: "package".into(),
            },
            Step::Send {
                id: "message".into(),
            },
            Step::Hold,
            Step::WaitFile { name: "g".into() },
        ];
        let wf = Workflow::new(steps.clone()).unwrap();
        let decoded = Workflow::decode(&wf.encode()).unwrap();
        assert_eq!(decoded.steps, &steps[..]);
    }
}
