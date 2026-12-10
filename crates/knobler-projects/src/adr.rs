//! Project Architecture Decision Record (ADR) log persisted to `.knobler/decisions/` and the journal (PRJ-01).

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use knobler_proto::json::{Object, Value};
use knobler_store::{Change, EntityType, Store};

use crate::codec::{
    encode_path, encode_string_vec, opt_u32, parse_object, req_path, req_str, req_string_vec,
    req_u32, to_json_bytes,
};
use crate::{Error, Result, load_all_events};

const ADR_PREFIX: &str = "adr:";

/// Lifecycle state of an Architecture Decision Record.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AdrStatus {
    Proposed,
    Accepted,
    Superseded { by: u32 },
    Deprecated,
}

impl AdrStatus {
    fn as_tag(self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Accepted => "accepted",
            Self::Superseded { .. } => "superseded",
            Self::Deprecated => "deprecated",
        }
    }

    fn superseded_by(self) -> Option<u32> {
        match self {
            Self::Superseded { by } => Some(by),
            _ => None,
        }
    }

    fn from_parts(tag: &str, superseded_by: Option<u32>) -> Result<Self> {
        match tag {
            "proposed" => Ok(Self::Proposed),
            "accepted" => Ok(Self::Accepted),
            "superseded" => {
                let by = superseded_by.ok_or_else(|| {
                    Error::Invalid("superseded ADR missing 'superseded_by' number".into())
                })?;
                Ok(Self::Superseded { by })
            }
            "deprecated" => Ok(Self::Deprecated),
            other => Err(Error::Invalid(format!("unknown ADR status '{other}'"))),
        }
    }

    fn markdown_label(self) -> String {
        match self {
            Self::Proposed => "Proposed".into(),
            Self::Accepted => "Accepted".into(),
            Self::Superseded { by } => format!("Superseded by ADR-{by:04}"),
            Self::Deprecated => "Deprecated".into(),
        }
    }
}

/// Input draft for creating a new ADR entry.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdrDraft {
    pub title: String,
    pub status: AdrStatus,
    pub context: String,
    pub decision: String,
    pub consequences: String,
    pub related_repos: Vec<String>,
}

/// Stored Architecture Decision Record entry.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdrEntry {
    pub number: u32,
    pub project_id: String,
    pub title: String,
    pub status: AdrStatus,
    pub date: String,
    pub context: String,
    pub decision: String,
    pub consequences: String,
    pub related_repos: Vec<String>,
    pub file_path: PathBuf,
    pub rev: i64,
}

impl AdrEntry {
    pub fn id(&self) -> String {
        format!("ADR-{:04}", self.number)
    }

    pub fn render_markdown(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("# {}: {}\n\n", self.id(), self.title));
        out.push_str(&format!("- Date: {}\n", self.date));
        out.push_str(&format!("- Status: {}\n", self.status.markdown_label()));
        if !self.related_repos.is_empty() {
            out.push_str(&format!(
                "- Repositories: {}\n",
                self.related_repos.join(", ")
            ));
        }
        out.push_str("\n## Context\n\n");
        out.push_str(self.context.trim());
        out.push_str("\n\n## Decision\n\n");
        out.push_str(self.decision.trim());
        out.push_str("\n\n## Consequences\n\n");
        out.push_str(self.consequences.trim());
        out.push('\n');
        out
    }

    fn encode(&self) -> Result<Vec<u8>> {
        let mut object = Object::new();
        object.insert("number".into(), Value::Number(self.number.to_string()));
        object.insert("project_id".into(), Value::String(self.project_id.clone()));
        object.insert("title".into(), Value::String(self.title.clone()));
        object.insert("status".into(), Value::String(self.status.as_tag().into()));
        if let Some(by) = self.status.superseded_by() {
            object.insert("superseded_by".into(), Value::Number(by.to_string()));
        }
        object.insert("date".into(), Value::String(self.date.clone()));
        object.insert("context".into(), Value::String(self.context.clone()));
        object.insert("decision".into(), Value::String(self.decision.clone()));
        object.insert(
            "consequences".into(),
            Value::String(self.consequences.clone()),
        );
        object.insert(
            "related_repos".into(),
            encode_string_vec(&self.related_repos),
        );
        object.insert("file_path".into(), encode_path(&self.file_path)?);
        Ok(to_json_bytes(object))
    }

    fn decode(bytes: &[u8], rev: i64) -> Result<Self> {
        let object = parse_object(bytes)?;
        let status_tag = req_str(&object, "status")?;
        let superseded_by = opt_u32(&object, "superseded_by")?;
        Ok(Self {
            number: req_u32(&object, "number")?,
            project_id: req_str(&object, "project_id")?,
            title: req_str(&object, "title")?,
            status: AdrStatus::from_parts(&status_tag, superseded_by)?,
            date: req_str(&object, "date")?,
            context: req_str(&object, "context")?,
            decision: req_str(&object, "decision")?,
            consequences: req_str(&object, "consequences")?,
            related_repos: req_string_vec(&object, "related_repos")?,
            file_path: req_path(&object, "file_path")?,
            rev,
        })
    }
}

/// Record a new ADR to `<workspace_root>/.knobler/decisions/ADR-NNNN-<slug>.md` and the journal.
pub fn record_adr(
    store: &mut Store,
    project_id: &str,
    workspace_root: &Path,
    draft: &AdrDraft,
    op_id: &str,
    at: &str,
) -> Result<AdrEntry> {
    if project_id.trim().is_empty() {
        return Err(Error::Invalid("project_id cannot be empty".into()));
    }
    if draft.title.trim().is_empty() {
        return Err(Error::Invalid("ADR title cannot be empty".into()));
    }
    if draft.decision.trim().is_empty() {
        return Err(Error::Invalid("ADR decision cannot be empty".into()));
    }

    let decisions_dir = workspace_root.join(".knobler").join("decisions");
    fs::create_dir_all(&decisions_dir)?;

    let existing = list_adrs(store, project_id)?;
    let max_store = existing.iter().map(|e| e.number).max().unwrap_or(0);
    let max_disk = max_adr_number_on_disk(&decisions_dir)?;
    let number = max_store
        .max(max_disk)
        .checked_add(1)
        .ok_or_else(|| Error::Invalid("ADR number overflow".into()))?;

    let slug = slugify(&draft.title);
    let file_path = decisions_dir.join(format!("ADR-{number:04}-{slug}.md"));

    let mut entry = AdrEntry {
        number,
        project_id: project_id.to_owned(),
        title: draft.title.clone(),
        status: draft.status,
        date: at.to_owned(),
        context: draft.context.clone(),
        decision: draft.decision.clone(),
        consequences: draft.consequences.clone(),
        related_repos: draft.related_repos.clone(),
        file_path,
        rev: 0,
    };

    write_atomic(&entry.file_path, entry.render_markdown().as_bytes())?;

    let entity_id = format!("{ADR_PREFIX}{number:04}");
    let payload = entry.encode()?;
    let search_text = format!(
        "{} {} {} {} {}",
        entry.id(),
        entry.title,
        entry.context,
        entry.decision,
        entry.consequences
    );
    let event = store.append(Change {
        project_id,
        entity_type: EntityType::Project,
        entity_id: &entity_id,
        expected_rev: 0,
        kind: "project.adr.recorded",
        at,
        causation_op_id: op_id,
        complete_step: false,
        payload: &payload,
        search_text: Some(&search_text),
    })?;
    entry.rev = event.rev;
    Ok(entry)
}

/// Record a superseding ADR and mark the earlier ADR as superseded without deleting history.
pub fn supersede_adr(
    store: &mut Store,
    project_id: &str,
    workspace_root: &Path,
    old_number: u32,
    new_draft: &AdrDraft,
    op_id: &str,
    at: &str,
) -> Result<(AdrEntry, AdrEntry)> {
    let entity_id = format!("{ADR_PREFIX}{old_number:04}");
    let old_event = store
        .state(project_id, EntityType::Project, &entity_id)?
        .ok_or_else(|| Error::NotFound(format!("ADR-{old_number:04} in project '{project_id}'")))?;
    let old_bytes = store.read_payload(&old_event.payload)?;
    let mut old_entry = AdrEntry::decode(&old_bytes, old_event.rev)?;
    if matches!(old_entry.status, AdrStatus::Superseded { .. }) {
        return Err(Error::Invalid(format!(
            "ADR-{old_number:04} is already superseded"
        )));
    }

    let new_op_id = format!("{op_id}:new");
    let new_entry = record_adr(store, project_id, workspace_root, new_draft, &new_op_id, at)?;

    old_entry.status = AdrStatus::Superseded {
        by: new_entry.number,
    };
    write_atomic(&old_entry.file_path, old_entry.render_markdown().as_bytes())?;

    let payload = old_entry.encode()?;
    let supersede_op_id = format!("{op_id}:supersede");
    let search_text = format!("{} {} superseded by {}", old_entry.id(), old_entry.title, new_entry.id());
    let updated = store.append(Change {
        project_id,
        entity_type: EntityType::Project,
        entity_id: &entity_id,
        expected_rev: old_entry.rev,
        kind: "project.adr.superseded",
        at,
        causation_op_id: &supersede_op_id,
        complete_step: false,
        payload: &payload,
        search_text: Some(&search_text),
    })?;
    old_entry.rev = updated.rev;

    Ok((old_entry, new_entry))
}

/// List all ADRs recorded for a project, reconstructed from the journal.
pub fn list_adrs(store: &Store, project_id: &str) -> Result<Vec<AdrEntry>> {
    let events = load_all_events(store)?;
    let mut latest: BTreeMap<String, (Vec<u8>, i64)> = BTreeMap::new();
    for event in events {
        if event.project_id == project_id
            && event.entity_type == "project"
            && event.entity_id.starts_with(ADR_PREFIX)
        {
            let bytes = store.read_payload(&event.payload)?;
            latest.insert(event.entity_id, (bytes, event.rev));
        }
    }
    let mut entries = Vec::with_capacity(latest.len());
    for (bytes, rev) in latest.into_values() {
        entries.push(AdrEntry::decode(&bytes, rev)?);
    }
    entries.sort_by_key(|entry| entry.number);
    Ok(entries)
}

fn max_adr_number_on_disk(decisions_dir: &Path) -> Result<u32> {
    if !decisions_dir.exists() {
        return Ok(0);
    }
    let mut max_num = 0u32;
    for entry_res in fs::read_dir(decisions_dir)? {
        let entry = entry_res?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if let Some(rest) = name_str.strip_prefix("ADR-") {
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(num) = digits.parse::<u32>() {
                max_num = max_num.max(num);
            }
        }
    }
    Ok(max_num)
}

fn slugify(title: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in title.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
        if out.len() >= 48 {
            break;
        }
    }
    let trimmed = out.trim_end_matches('-');
    if trimmed.is_empty() {
        "decision".into()
    } else {
        trimmed.to_owned()
    }
}

pub(crate) fn write_atomic(path: &Path, content: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let tmp_path = path.with_file_name(format!(".{file_name}.tmp"));
    let mut file = File::create(&tmp_path)?;
    file.write_all(content)?;
    file.sync_all()?;
    fs::rename(&tmp_path, path)?;
    Ok(())
}
