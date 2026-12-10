//! In-memory fixture desktop for the headless GUI workflow.
//!
//! Apps live under the fixture root as `apps/<bundle_id>.txt`. One element per
//! line, tab-separated: `id<TAB>kind<TAB>visible|hidden<TAB>text<TAB>extra`.
//! `extra` is the reveal target for a button or the real value for a secret.
//! Sensitive side effects (export, delete, install, send) write only inside the
//! disposable session, never the fixture or the host.

use crate::disk;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    NoSuchElement(String),
    Hidden(String),
    NotAButton(String),
    NotASecret(String),
    MissingApp(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Label,
    Field,
    Secret,
    Button,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Elem {
    id: String,
    kind: Kind,
    hidden: bool,
    text: String,
    extra: String,
}

#[derive(Clone, Debug)]
pub struct Desktop {
    session_dir: PathBuf,
    elements: Vec<Elem>,
    current: Option<String>,
}

impl Desktop {
    pub fn new(session_dir: PathBuf) -> Desktop {
        Desktop {
            session_dir,
            elements: Vec::new(),
            current: None,
        }
    }

    pub fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }

    /// Load a fixture app into the desktop. This resets the element tree, so a
    /// second run starts from the fixture state; session side effects persist.
    pub fn focus(&mut self, fixtures: &Path, bundle_id: &str) -> Result<(), Fault> {
        let path = fixtures.join("apps").join(format!("{bundle_id}.txt"));
        let text = fs::read_to_string(&path)
            .map_err(|_| Fault::MissingApp(bundle_id.to_string()))?;
        self.elements = parse_app(&text);
        self.current = Some(bundle_id.to_string());
        Ok(())
    }

    pub fn read_text(&self, id: &str) -> Result<String, Fault> {
        let elem = self.find(id)?;
        Ok(elem.text.clone())
    }

    pub fn set_text(&mut self, id: &str, text: &str) -> Result<(), Fault> {
        let elem = self.find_mut(id)?;
        if elem.kind != Kind::Field {
            return Err(Fault::NoSuchElement(id.to_string()));
        }
        elem.text = text.to_string();
        Ok(())
    }

    pub fn click(&mut self, id: &str) -> Result<(), Fault> {
        let reveal = {
            let elem = self.find(id)?;
            if elem.kind != Kind::Button {
                return Err(Fault::NotAButton(id.to_string()));
            }
            elem.extra.clone()
        };
        if reveal.is_empty() {
            return Ok(());
        }
        let target = self
            .elements
            .iter_mut()
            .find(|e| e.id == reveal)
            .ok_or_else(|| Fault::NoSuchElement(reveal.clone()))?;
        target.hidden = false;
        Ok(())
    }

    /// Delete the element and record the removal in the session trash log.
    pub fn delete(&mut self, id: &str) -> Result<(), Fault> {
        self.find(id)?;
        self.elements.retain(|e| e.id != id);
        disk::append_line(&self.session_dir.join("desktop").join("trash.log"), id)
            .map_err(|e| Fault::MissingApp(e.to_string()))?;
        Ok(())
    }

    /// Copy the element text into the disposable clipboard.
    pub fn export(&mut self, id: &str) -> Result<(), Fault> {
        let text = self.find(id)?.text.clone();
        disk::write_atomic(
            &self.session_dir.join("clipboard.json"),
            format!("{text}\n").as_bytes(),
        )
        .map_err(|e| Fault::MissingApp(e.to_string()))?;
        Ok(())
    }

    /// Reveal the real value of a secret in place (observed by a later read).
    pub fn reveal_secret(&mut self, id: &str) -> Result<(), Fault> {
        let elem = self.find_mut(id)?;
        if elem.kind != Kind::Secret {
            return Err(Fault::NotASecret(id.to_string()));
        }
        elem.text = elem.extra.clone();
        Ok(())
    }

    /// "Install" the package named by the element into the session home.
    pub fn install(&mut self, id: &str) -> Result<(), Fault> {
        let text = self.find(id)?.text.clone();
        let dir = self.session_dir.join("home").join("installed");
        let _ = fs::create_dir_all(&dir);
        disk::write_atomic(&dir.join(id), format!("{text}\n").as_bytes())
            .map_err(|e| Fault::MissingApp(e.to_string()))?;
        Ok(())
    }

    /// "Send" the element text to the disposable outbox.
    pub fn send(&mut self, id: &str) -> Result<(), Fault> {
        let text = self.find(id)?.text.clone();
        disk::append_line(&self.session_dir.join("desktop").join("outbox.log"), &text)
            .map_err(|e| Fault::MissingApp(e.to_string()))?;
        Ok(())
    }

    fn find(&self, id: &str) -> Result<&Elem, Fault> {
        let elem = self
            .elements
            .iter()
            .find(|e| e.id == id)
            .ok_or_else(|| Fault::NoSuchElement(id.to_string()))?;
        if elem.hidden {
            return Err(Fault::Hidden(id.to_string()));
        }
        Ok(elem)
    }

    fn find_mut(&mut self, id: &str) -> Result<&mut Elem, Fault> {
        let elem = self
            .elements
            .iter_mut()
            .find(|e| e.id == id)
            .ok_or_else(|| Fault::NoSuchElement(id.to_string()))?;
        if elem.hidden {
            return Err(Fault::Hidden(id.to_string()));
        }
        Ok(elem)
    }
}

fn parse_app(input: &str) -> Vec<Elem> {
    let mut out = Vec::new();
    for line in input.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 4 {
            continue;
        }
        let id = parts[0].to_string();
        let kind = match parts[1] {
            "label" => Kind::Label,
            "field" => Kind::Field,
            "secret" => Kind::Secret,
            "button" => Kind::Button,
            _ => continue,
        };
        let hidden = parts[2] == "hidden";
        let text = parts[3].to_string();
        let extra = parts.get(4).copied().unwrap_or("").to_string();
        out.push(Elem {
            id,
            kind,
            hidden,
            text,
            extra,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desktop(dir: &Path) -> Desktop {
        Desktop::new(dir.to_path_buf())
    }

    #[test]
    fn click_reveals_and_secret_reads_masked() {
        let dir = std::env::temp_dir().join("knobler-gui-desktop-test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut d = desktop(&dir);
        d.elements = parse_app(
            "title\tlabel\tvisible\tApp\t\nsave\tbutton\tvisible\tSave\tsaved\nsaved\tlabel\thidden\tSaved!\t\npw\tsecret\tvisible\t••••••\thunter2\n",
        );
        assert!(d.read_text("saved").is_err());
        d.click("save").unwrap();
        assert_eq!(d.read_text("saved").unwrap(), "Saved!");
        assert_eq!(d.read_text("pw").unwrap(), "••••••");
        d.reveal_secret("pw").unwrap();
        assert_eq!(d.read_text("pw").unwrap(), "hunter2");
    }
}
