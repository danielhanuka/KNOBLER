//! Import a repository's existing agent harness into a KNOBLER harness tree.
//! The first fixture is this repository: `AGENTS.md`, `.agents/skills`,
//! `tasks/agents.json`, `tasks/executors.json`, `.opencode` and
//! `opencode.json`.
//!
//! Import copies. The source repository is only read, and the destination must
//! be empty, so nothing the owner wrote is replaced. Imported text never
//! enables a hook: no hook is created here.

use std::fs;
use std::io;
use std::path::Path;

use knobler_proto::{Object, Value as Json};

use crate::model::{Error, Result, Scope, valid_id};
use crate::parse::front_matter;
use crate::scan;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ImportReport {
    pub skills: Vec<String>,
    pub agents: Vec<String>,
    pub executors: Vec<String>,
    pub policies: Vec<String>,
    /// Source items that were not carried over, each with the reason.
    pub skipped: Vec<String>,
}

pub fn import_repository(repository: &Path, destination: &Path) -> Result<ImportReport> {
    match fs::read_dir(destination) {
        Ok(mut items) => {
            if items.next().is_some() {
                return Err(Error::Invalid("import destination is not empty".into()));
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let mut report = ImportReport::default();
    write(
        destination,
        "AGENTS.md",
        &fs::read(repository.join("AGENTS.md"))?,
    )?;
    skills(repository, destination, &mut report)?;
    agents(repository, destination, &mut report)?;
    executors(repository, destination, &mut report)?;
    opencode(repository, destination, &mut report)?;
    Ok(report)
}

fn write(root: &Path, rel: &str, bytes: &[u8]) -> Result<()> {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, bytes)?;
    Ok(())
}

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn list(key: &str, items: &[String]) -> String {
    let mut out = format!("{key}:\n");
    for item in items {
        out.push_str(&format!("  - {}\n", quoted(item)));
    }
    out
}

fn sorted_names(dir: &Path) -> Result<Vec<String>> {
    let items = match fs::read_dir(dir) {
        Ok(items) => items,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let mut names = Vec::new();
    for item in items {
        if let Ok(name) = item?.file_name().into_string() {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

/// Copy each skill and bind it to a structural test, because the registry only
/// activates a tested skill. Only a `tests:` line is added to the front matter.
fn skills(repository: &Path, destination: &Path, report: &mut ImportReport) -> Result<()> {
    let source = repository.join(".agents/skills");
    for id in sorted_names(&source)? {
        if !valid_id(&id) || !source.join(&id).is_dir() {
            report
                .skipped
                .push(format!(".agents/skills/{id}: not a skill directory"));
            continue;
        }
        let mut files = Vec::new();
        let mut errors = Vec::new();
        scan::collect_files(
            &source.join(&id),
            "",
            Scope::Project,
            0,
            &mut errors,
            &mut files,
        )?;
        for error in errors {
            report.skipped.push(format!(
                ".agents/skills/{id}/{}: {}",
                error.path, error.reason
            ));
        }
        let header = files
            .iter()
            .find(|(path, _)| path == "SKILL.md")
            .and_then(|(_, bytes)| std::str::from_utf8(bytes).ok())
            .and_then(|text| {
                front_matter(text)
                    .ok()
                    .flatten()
                    .map(|(map, _)| (map, text))
            });
        let Some((map, text)) = header else {
            report.skipped.push(format!(
                ".agents/skills/{id}: no readable SKILL.md front matter"
            ));
            continue;
        };
        let test = format!("{id}-import");
        let skill_md = match (map.contains_key("tests"), text.split_once('\n')) {
            (false, Some((fence, rest))) => format!("{fence}\ntests:\n  - {test}\n{rest}"),
            _ => text.to_owned(),
        };
        if !map.contains_key("tests") {
            write(
                destination,
                &format!("tests/{test}.yaml"),
                format!(
                    "id: {test}\nsubject_kind: skill\nsubject_id: {id}\nrequires_name: true\nrequires_description: true\n"
                )
                .as_bytes(),
            )?;
        }
        for (path, bytes) in &files {
            let bytes = if path == "SKILL.md" {
                skill_md.as_bytes()
            } else {
                bytes
            };
            write(destination, &format!("skills/{id}/{path}"), bytes)?;
        }
        report.skills.push(id);
    }
    Ok(())
}

fn json(path: &Path) -> Result<Object> {
    let text = fs::read_to_string(path)?;
    Json::parse(&text)
        .and_then(|value| value.as_object().cloned())
        .map_err(|reason| Error::Invalid(format!("{}: {reason}", path.display())))
}

fn text<'a>(object: &'a Object, key: &str) -> Option<&'a str> {
    match object.get(key) {
        Some(Json::String(value)) => Some(value),
        _ => None,
    }
}

fn strings(object: &Object, key: &str) -> Vec<String> {
    match object.get(key) {
        Some(Json::Array(items)) => items
            .iter()
            .filter_map(|item| match item {
                Json::String(value) => Some(value.clone()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn agents(repository: &Path, destination: &Path, report: &mut ImportReport) -> Result<()> {
    let file = json(&repository.join("tasks/agents.json"))?;
    let Some(Json::Array(items)) = file.get("agents") else {
        return Err(Error::Invalid("tasks/agents.json has no agents".into()));
    };
    for item in items {
        let Json::Object(agent) = item else {
            report
                .skipped
                .push("tasks/agents.json: agent is not an object".into());
            continue;
        };
        let Some(id) = text(agent, "id").filter(|id| valid_id(id)) else {
            report
                .skipped
                .push("tasks/agents.json: agent without a usable id".into());
            continue;
        };
        let mut body = format!("id: {id}\n");
        for key in ["description", "mode", "focus"] {
            if let Some(value) = text(agent, key) {
                body.push_str(&format!("{key}: {}\n", quoted(value)));
            }
        }
        // As `plan.py gen` does, every role may also write its evidence.
        let mut scope = strings(agent, "scope");
        scope.push("evidence/**".to_owned());
        body.push_str(&list("scope", &scope));
        write(destination, &format!("agents/{id}.yaml"), body.as_bytes())?;
        report.agents.push(id.to_owned());
    }
    Ok(())
}

/// Executors are the adapters the repository drives. They are recorded as tool
/// entries so that a change to one changes the manifest digest.
fn executors(repository: &Path, destination: &Path, report: &mut ImportReport) -> Result<()> {
    let file = json(&repository.join("tasks/executors.json"))?;
    let Some(Json::Object(items)) = file.get("executors") else {
        return Err(Error::Invalid(
            "tasks/executors.json has no executors".into(),
        ));
    };
    for (name, item) in items {
        let (true, Json::Object(entry)) = (valid_id(name), item) else {
            report.skipped.push(format!("tasks/executors.json: {name}"));
            continue;
        };
        let id = format!("executor-{name}");
        let mut body = format!("id: {id}\n");
        for key in ["vendor", "bin", "entry_point"] {
            if let Some(value) = text(entry, key) {
                body.push_str(&format!("{key}: {}\n", quoted(value)));
            }
        }
        body.push_str(&list("argv", &strings(entry, "argv")));
        write(destination, &format!("tools/{id}.yaml"), body.as_bytes())?;
        report.executors.push(name.clone());
    }
    Ok(())
}

/// A scalar of an OpenCode permission block, quoted or bare.
fn scalar(value: &str) -> Option<String> {
    let value = value.trim();
    if !value.starts_with('"') {
        return (!value.is_empty()).then(|| value.to_owned());
    }
    match Json::parse(value) {
        Ok(Json::String(text)) => Some(text),
        _ => None,
    }
}

/// The `permissions:` block of an OpenCode agent file, as written by
/// `plan.py gen`. Any line it cannot read fails the import: a rule must not
/// be lost quietly.
fn agent_permissions(markdown: &str) -> Option<Vec<String>> {
    let mut lines = markdown.lines();
    if lines.next()? != "---" {
        return None;
    }
    let mut rules = Vec::new();
    let mut inside = false;
    let (mut action, mut resource) = (None, None);
    for line in lines {
        if line == "---" {
            return (action.is_none() && resource.is_none()).then_some(rules);
        }
        if line == "permissions:" {
            inside = true;
            continue;
        }
        if !inside {
            continue;
        }
        if let Some(value) = line.strip_prefix("  - action:") {
            action = Some(scalar(value)?);
        } else if let Some(value) = line.strip_prefix("    resource:") {
            resource = Some(scalar(value)?);
        } else {
            let value = line.strip_prefix("    effect:")?;
            rules.push(format!(
                "{} {} {}",
                scalar(value)?,
                action.take()?,
                resource.take()?
            ));
        }
    }
    None
}

fn policy(
    destination: &Path,
    id: &str,
    applies_to: &str,
    rules: &[String],
    report: &mut ImportReport,
) -> Result<()> {
    if rules.is_empty() {
        return Ok(());
    }
    let body = format!(
        "id: {id}\n{}{}",
        list("applies_to", &[applies_to.to_owned()]),
        list("rules", rules)
    );
    write(destination, &format!("policies/{id}.yaml"), body.as_bytes())?;
    report.policies.push(id.to_owned());
    Ok(())
}

fn opencode(repository: &Path, destination: &Path, report: &mut ImportReport) -> Result<()> {
    let path = repository.join("opencode.json");
    if path.exists() {
        let file = json(&path)?;
        let mut rules = Vec::new();
        if let Some(Json::Array(items)) = file.get("permissions") {
            for item in items {
                let rule = match item {
                    Json::Object(rule) => text(rule, "effect")
                        .zip(text(rule, "action"))
                        .zip(text(rule, "resource")),
                    _ => None,
                };
                let Some(((effect, action), resource)) = rule else {
                    return Err(Error::Invalid(
                        "opencode.json: unreadable permission".into(),
                    ));
                };
                rules.push(format!("{effect} {action} {resource}"));
            }
        }
        policy(destination, "opencode-global", "*", &rules, report)?;
    }
    for name in sorted_names(&repository.join(".opencode/agents"))? {
        let Some(id) = name.strip_suffix(".md").filter(|id| valid_id(id)) else {
            report.skipped.push(format!(".opencode/agents/{name}"));
            continue;
        };
        let markdown = fs::read_to_string(repository.join(".opencode/agents").join(&name))?;
        let rules = agent_permissions(&markdown).ok_or_else(|| {
            Error::Invalid(format!(".opencode/agents/{name}: unreadable permissions"))
        })?;
        policy(destination, &format!("opencode-{id}"), id, &rules, report)?;
    }
    // Slash commands are prompt templates.
    for name in sorted_names(&repository.join(".opencode/commands"))? {
        let Some(id) = name.strip_suffix(".md").filter(|id| valid_id(id)) else {
            report.skipped.push(format!(".opencode/commands/{name}"));
            continue;
        };
        let bytes = fs::read(repository.join(".opencode/commands").join(&name))?;
        write(destination, &format!("templates/{id}.md"), &bytes)?;
    }
    Ok(())
}
