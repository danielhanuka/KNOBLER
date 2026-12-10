use std::collections::BTreeMap;
use std::fs::{self, FileType};
use std::io;
use std::path::{Path, PathBuf};

use crate::model::{
    Error, Kind, LoadError, MAX_DIR_ENTRIES, MAX_FILE_BYTES, MAX_WALK_DEPTH, Result, Scope,
    sha256_hex, valid_event, valid_id, valid_version,
};
use crate::parse::{Map, Value, front_matter, parse_yaml};

const INSTRUCTION_ID: &str = "agents";

#[derive(Clone, Debug)]
pub(crate) struct SourceEntry {
    pub kind: Kind,
    pub id: String,
    pub scope: Scope,
    pub version: String,
    pub content_digest: String,
    pub rel_path: String,
    pub text: String,
    pub fields: Map,
    pub enabled: Option<bool>,
    pub on: Vec<String>,
    pub tests: Vec<String>,
}

struct Child {
    name: String,
    path: PathBuf,
    ty: FileType,
}

pub(crate) fn load_scope(root: &Path, scope: Scope) -> Result<(Vec<SourceEntry>, Vec<LoadError>)> {
    match fs::metadata(root) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok((Vec::new(), Vec::new()));
        }
        Err(error) => return Err(error.into()),
        Ok(meta) if !meta.is_dir() => {
            return Err(Error::Invalid(format!("{scope} root is not a directory")));
        }
        Ok(_) => {}
    }
    let mut entries = Vec::new();
    let mut errors = Vec::new();
    load_instruction(root, scope, &mut entries, &mut errors)?;
    load_skills(root, scope, &mut entries, &mut errors)?;
    load_yaml_dir(root, scope, "hooks", Kind::Hook, &mut entries, &mut errors)?;
    load_yaml_dir(root, scope, "tools", Kind::Tool, &mut entries, &mut errors)?;
    load_yaml_dir(
        root,
        scope,
        "agents",
        Kind::Agent,
        &mut entries,
        &mut errors,
    )?;
    load_templates(root, scope, &mut entries, &mut errors)?;
    load_yaml_dir(root, scope, "tests", Kind::Test, &mut entries, &mut errors)?;
    load_yaml_dir(
        root,
        scope,
        "policies",
        Kind::Policy,
        &mut entries,
        &mut errors,
    )?;
    load_decisions(root, scope, &mut entries, &mut errors)?;
    load_failures(root, scope, &mut entries, &mut errors)?;
    reject_same_scope_duplicates(scope, &mut entries, &mut errors);
    Ok((entries, errors))
}

/// Two files of one kind and id in one scope (`a.yaml` and `a.yml`) are
/// ambiguous. Neither may win: both are dropped and reported.
fn reject_same_scope_duplicates(
    scope: Scope,
    entries: &mut Vec<SourceEntry>,
    errors: &mut Vec<LoadError>,
) {
    let mut seen: BTreeMap<(Kind, String), usize> = BTreeMap::new();
    for entry in entries.iter() {
        if entry.kind != Kind::Instruction {
            *seen.entry((entry.kind, entry.id.clone())).or_default() += 1;
        }
    }
    entries.retain(|entry| {
        if entry.kind == Kind::Instruction || seen[&(entry.kind, entry.id.clone())] < 2 {
            return true;
        }
        skip(
            scope,
            &entry.rel_path,
            "duplicate id in the same scope",
            errors,
        );
        false
    });
}

/// What a failed project file would have replaced: a kind and, when known, an id.
fn blocked_key(path: &str) -> Option<(Kind, Option<String>)> {
    let mut parts = path.trim_end_matches('/').splitn(2, '/');
    let kind = match parts.next()? {
        "skills" => Kind::Skill,
        "hooks" => Kind::Hook,
        "tools" => Kind::Tool,
        "agents" => Kind::Agent,
        "templates" => Kind::Template,
        "tests" => Kind::Test,
        "policies" => Kind::Policy,
        "decisions" => Kind::Decision,
        "failures" => Kind::Failure,
        _ => return None,
    };
    let Some(rest) = parts.next() else {
        return Some((kind, None));
    };
    let name = rest.split('/').next().unwrap_or(rest);
    let id = [".yaml", ".yml", ".md", ".txt"]
        .iter()
        .find_map(|suffix| name.strip_suffix(suffix))
        .unwrap_or(name);
    let id = id
        .strip_prefix("ADR-")
        .filter(|_| kind == Kind::Decision)
        .unwrap_or(id);
    Some((kind, Some(id.to_owned())))
}

/// Project entries replace global entries of the same kind and id.
/// Both instruction files stay, global first, because each AGENTS.md applies.
pub(crate) fn merge(
    global: Vec<SourceEntry>,
    project: Vec<SourceEntry>,
    project_errors: &[LoadError],
) -> Result<Vec<SourceEntry>> {
    // A broken project file shadows the global entry it was meant to replace.
    let blocked: Vec<_> = project_errors
        .iter()
        .filter(|error| error.scope == Scope::Project)
        .filter_map(|error| blocked_key(&error.path))
        .collect();
    let global: Vec<_> = global
        .into_iter()
        .filter(|entry| {
            !blocked.iter().any(|(kind, id)| {
                *kind == entry.kind && id.as_deref().is_none_or(|id| id == entry.id)
            })
        })
        .collect();
    let mut kept: BTreeMap<(Kind, String), SourceEntry> = BTreeMap::new();
    let mut instructions = Vec::new();
    for entry in global.into_iter().chain(project) {
        if entry.kind == Kind::Instruction {
            instructions.push(entry);
            continue;
        }
        kept.insert((entry.kind, entry.id.clone()), entry);
    }
    let mut entries: Vec<_> = kept.into_values().collect();
    entries.extend(instructions);
    entries.sort_by(|a, b| (a.kind, a.scope, a.id.as_str()).cmp(&(b.kind, b.scope, b.id.as_str())));
    for pair in entries.windows(2) {
        if pair[0].kind == pair[1].kind
            && pair[0].scope == pair[1].scope
            && pair[0].id == pair[1].id
        {
            return Err(Error::Invalid(format!(
                "duplicate {} {} in {}",
                pair[0].kind, pair[0].id, pair[0].scope
            )));
        }
    }
    Ok(entries)
}

fn load_instruction(
    root: &Path,
    scope: Scope,
    entries: &mut Vec<SourceEntry>,
    errors: &mut Vec<LoadError>,
) -> Result<()> {
    let rel = "AGENTS.md".to_owned();
    let Some(bytes) = read_optional(root, &rel, scope, errors)? else {
        return Ok(());
    };
    let (fields, text) = markdown_fields(&bytes);
    finish(
        Kind::Instruction,
        INSTRUCTION_ID.to_owned(),
        scope,
        rel,
        bytes,
        text,
        fields,
        None,
        Vec::new(),
        Vec::new(),
        errors,
        entries,
    );
    Ok(())
}

fn load_skills(
    root: &Path,
    scope: Scope,
    entries: &mut Vec<SourceEntry>,
    errors: &mut Vec<LoadError>,
) -> Result<()> {
    let Some(children) = list_children(root, "skills", scope, errors)? else {
        return Ok(());
    };
    for child in children {
        let rel = format!("skills/{}", child.name);
        if child.ty.is_symlink() {
            skip(scope, &rel, "symlink is not a registry entry", errors);
            continue;
        }
        if !child.ty.is_dir() {
            continue;
        }
        if !valid_id(&child.name) {
            skip(scope, &rel, "invalid skill id", errors);
            continue;
        }
        let mut files = Vec::new();
        collect_files(&child.path, "", scope, 0, errors, &mut files)?;
        files.sort_by(|a, b| a.0.cmp(&b.0));
        let Some(skill_md) = files.iter().find(|(path, _)| path == "SKILL.md") else {
            skip(scope, &rel, "skill is missing SKILL.md", errors);
            continue;
        };
        let Ok(skill_text) = std::str::from_utf8(&skill_md.1) else {
            skip(scope, &rel, "SKILL.md is not utf-8", errors);
            continue;
        };
        let map = match front_matter(skill_text) {
            Ok(Some((map, _))) => map,
            Ok(None) => {
                skip(scope, &rel, "SKILL.md is missing front matter", errors);
                continue;
            }
            Err(reason) => {
                skip(scope, &rel, &reason, errors);
                continue;
            }
        };
        if map.get("name").and_then(Value::as_str) != Some(child.name.as_str()) {
            skip(
                scope,
                &rel,
                "skill name does not match the directory",
                errors,
            );
            continue;
        }
        match map.get("description").and_then(Value::as_str) {
            Some(description) if !description.is_empty() => {}
            _ => {
                skip(scope, &rel, "skill description is required", errors);
                continue;
            }
        }
        let tests = match string_ids(&map, "tests") {
            Ok(tests) => tests,
            Err(reason) => {
                skip(scope, &rel, &reason, errors);
                continue;
            }
        };
        let bytes = bundle(&files);
        let text = joined_text(&files);
        finish(
            Kind::Skill,
            child.name,
            scope,
            format!("{rel}/"),
            bytes,
            text,
            map,
            None,
            Vec::new(),
            tests,
            errors,
            entries,
        );
    }
    Ok(())
}

fn load_yaml_dir(
    root: &Path,
    scope: Scope,
    dir: &str,
    kind: Kind,
    entries: &mut Vec<SourceEntry>,
    errors: &mut Vec<LoadError>,
) -> Result<()> {
    let Some(children) = list_children(root, dir, scope, errors)? else {
        return Ok(());
    };
    for child in children {
        let rel = format!("{dir}/{}", child.name);
        if child.ty.is_symlink() {
            skip(scope, &rel, "symlink is not a registry entry", errors);
            continue;
        }
        if child.ty.is_dir() {
            skip(scope, &rel, "directories are not entries here", errors);
            continue;
        }
        if !child.ty.is_file() {
            continue;
        }
        let Some(id) = yaml_stem(&child.name) else {
            if child.name.ends_with(".yaml") || child.name.ends_with(".yml") {
                skip(scope, &rel, "invalid id", errors);
            }
            continue;
        };
        let Some(bytes) = read_file(&child.path, &rel, scope, errors)? else {
            continue;
        };
        let text = match std::str::from_utf8(&bytes) {
            Ok(text) => text.to_owned(),
            Err(_) => {
                skip(scope, &rel, "file is not utf-8", errors);
                continue;
            }
        };
        let map = match parse_yaml(&text) {
            Ok(map) => map,
            Err(reason) => {
                skip(scope, &rel, &reason, errors);
                continue;
            }
        };
        if let Err(reason) = require_id(&map, id) {
            skip(scope, &rel, &reason, errors);
            continue;
        }
        let (enabled, on) = if kind == Kind::Hook {
            match hook_fields(&map) {
                Ok(fields) => fields,
                Err(reason) => {
                    skip(scope, &rel, &reason, errors);
                    continue;
                }
            }
        } else {
            (None, Vec::new())
        };
        if kind == Kind::Test {
            if let Err(reason) = test_fields(&map) {
                skip(scope, &rel, &reason, errors);
                continue;
            }
        }
        let tests = if kind == Kind::Hook {
            match string_ids(&map, "tests") {
                Ok(ids) => ids,
                Err(reason) => {
                    skip(scope, &rel, &reason, errors);
                    continue;
                }
            }
        } else {
            Vec::new()
        };
        finish(
            kind,
            id.to_owned(),
            scope,
            rel,
            bytes,
            text,
            map,
            enabled,
            on,
            tests,
            errors,
            entries,
        );
    }
    Ok(())
}

fn load_templates(
    root: &Path,
    scope: Scope,
    entries: &mut Vec<SourceEntry>,
    errors: &mut Vec<LoadError>,
) -> Result<()> {
    let Some(children) = list_children(root, "templates", scope, errors)? else {
        return Ok(());
    };
    let mut files: BTreeMap<String, Child> = BTreeMap::new();
    let mut dirs: BTreeMap<String, Child> = BTreeMap::new();
    let mut duplicated: Vec<String> = Vec::new();
    for child in children {
        let rel = format!("templates/{}", child.name);
        if child.ty.is_symlink() {
            skip(scope, &rel, "symlink is not a registry entry", errors);
            continue;
        }
        if child.ty.is_dir() {
            if valid_id(&child.name) {
                dirs.insert(child.name.clone(), child);
            } else {
                skip(scope, &rel, "invalid template id", errors);
            }
            continue;
        }
        if !child.ty.is_file() {
            continue;
        }
        let Some(id) = child
            .name
            .strip_suffix(".md")
            .or_else(|| child.name.strip_suffix(".txt"))
        else {
            continue;
        };
        if !valid_id(id) {
            skip(scope, &rel, "invalid template id", errors);
            continue;
        }
        if let Some(other) = files.remove(id) {
            skip(
                scope,
                &format!("templates/{}", other.name),
                "duplicate id in the same scope",
                errors,
            );
            skip(scope, &rel, "duplicate id in the same scope", errors);
            duplicated.push(id.to_owned());
            continue;
        }
        if duplicated.iter().any(|seen| seen == id) {
            skip(scope, &rel, "duplicate id in the same scope", errors);
            continue;
        }
        files.insert(id.to_owned(), child);
    }
    let collisions: Vec<String> = files
        .keys()
        .filter(|id| dirs.contains_key(id.as_str()))
        .cloned()
        .collect();
    for id in collisions {
        skip(
            scope,
            &format!("templates/{id}"),
            "template file and directory share an id",
            errors,
        );
        files.remove(&id);
        dirs.remove(&id);
    }
    for (id, child) in files {
        let rel = format!("templates/{}", child.name);
        let Some(bytes) = read_file(&child.path, &rel, scope, errors)? else {
            continue;
        };
        let (fields, text) = markdown_fields(&bytes);
        finish(
            Kind::Template,
            id,
            scope,
            rel,
            bytes,
            text,
            fields,
            None,
            Vec::new(),
            Vec::new(),
            errors,
            entries,
        );
    }
    for (id, child) in dirs {
        let rel = format!("templates/{id}/");
        let mut files = Vec::new();
        collect_files(&child.path, "", scope, 0, errors, &mut files)?;
        files.sort_by(|a, b| a.0.cmp(&b.0));
        if files.is_empty() {
            skip(scope, &rel, "template directory is empty", errors);
            continue;
        }
        let bytes = bundle(&files);
        let text = joined_text(&files);
        finish(
            Kind::Template,
            id,
            scope,
            rel,
            bytes,
            text,
            Map::new(),
            None,
            Vec::new(),
            Vec::new(),
            errors,
            entries,
        );
    }
    Ok(())
}

fn load_decisions(
    root: &Path,
    scope: Scope,
    entries: &mut Vec<SourceEntry>,
    errors: &mut Vec<LoadError>,
) -> Result<()> {
    let Some(children) = list_children(root, "decisions", scope, errors)? else {
        return Ok(());
    };
    for child in children {
        let rel = format!("decisions/{}", child.name);
        if child.ty.is_symlink() {
            skip(scope, &rel, "symlink is not a registry entry", errors);
            continue;
        }
        let Some(id) = child
            .name
            .strip_prefix("ADR-")
            .and_then(|rest| rest.strip_suffix(".md"))
        else {
            continue;
        };
        if !valid_id(id) {
            skip(scope, &rel, "invalid decision id", errors);
            continue;
        }
        let Some(bytes) = read_file(&child.path, &rel, scope, errors)? else {
            continue;
        };
        let (fields, text) = markdown_fields(&bytes);
        finish(
            Kind::Decision,
            id.to_owned(),
            scope,
            rel,
            bytes,
            text,
            fields,
            None,
            Vec::new(),
            Vec::new(),
            errors,
            entries,
        );
    }
    Ok(())
}

fn load_failures(
    root: &Path,
    scope: Scope,
    entries: &mut Vec<SourceEntry>,
    errors: &mut Vec<LoadError>,
) -> Result<()> {
    let Some(children) = list_children(root, "failures", scope, errors)? else {
        return Ok(());
    };
    for child in children {
        let rel = format!("failures/{}", child.name);
        if child.ty.is_symlink() {
            skip(scope, &rel, "symlink is not a registry entry", errors);
            continue;
        }
        let Some(id) = child.name.strip_suffix(".md") else {
            continue;
        };
        if !valid_id(id) {
            continue;
        }
        let Some(bytes) = read_file(&child.path, &rel, scope, errors)? else {
            continue;
        };
        let (fields, text) = markdown_fields(&bytes);
        finish(
            Kind::Failure,
            id.to_owned(),
            scope,
            rel,
            bytes,
            text,
            fields,
            None,
            Vec::new(),
            Vec::new(),
            errors,
            entries,
        );
    }
    Ok(())
}

fn hook_fields(map: &Map) -> std::result::Result<(Option<bool>, Vec<String>), String> {
    let enabled = match map.get("enabled") {
        None => false,
        Some(Value::Bool(flag)) => *flag,
        Some(_) => return Err("enabled must be a boolean".into()),
    };
    let on = match map.get("on") {
        None => Vec::new(),
        Some(Value::String(event)) if valid_event(event) => vec![event.clone()],
        Some(Value::List(events)) => {
            let mut out = Vec::new();
            for event in events {
                if !valid_event(event) {
                    return Err("invalid hook event".into());
                }
                out.push(event.clone());
            }
            out.sort();
            out.dedup();
            out
        }
        Some(_) => return Err("on must be a string or a list".into()),
    };
    Ok((Some(enabled), on))
}

fn test_fields(map: &Map) -> std::result::Result<(), String> {
    for key in ["contains", "not_contains"] {
        if let Some(value) = map.get(key) {
            if value.as_list().is_none() {
                return Err(format!("{key} must be a list"));
            }
        }
    }
    for key in ["requires_description", "requires_name"] {
        if let Some(value) = map.get(key) {
            if value.as_bool().is_none() {
                return Err(format!("{key} must be a boolean"));
            }
        }
    }
    Ok(())
}

fn string_ids(map: &Map, key: &str) -> std::result::Result<Vec<String>, String> {
    match map.get(key) {
        None => Ok(Vec::new()),
        Some(Value::List(items)) => {
            let mut ids = Vec::new();
            for item in items {
                if !valid_id(item) {
                    return Err(format!("invalid {key} id"));
                }
                ids.push(item.clone());
            }
            ids.sort();
            ids.dedup();
            Ok(ids)
        }
        Some(_) => Err(format!("{key} must be a list")),
    }
}

fn require_id(map: &Map, id: &str) -> std::result::Result<(), String> {
    match map.get("id").and_then(Value::as_str) {
        Some(value) if value == id => Ok(()),
        Some(_) => Err("id does not match the file name".into()),
        None => Err("missing id".into()),
    }
}

fn markdown_fields(bytes: &[u8]) -> (Map, String) {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return (Map::new(), String::new());
    };
    match front_matter(text) {
        Ok(Some((map, _))) => (map, text.to_owned()),
        _ => (Map::new(), text.to_owned()),
    }
}

// The arguments are the fields of one registry entry.
#[allow(clippy::too_many_arguments)]
fn finish(
    kind: Kind,
    id: String,
    scope: Scope,
    rel_path: String,
    bytes: Vec<u8>,
    text: String,
    fields: Map,
    enabled: Option<bool>,
    on: Vec<String>,
    tests: Vec<String>,
    errors: &mut Vec<LoadError>,
    entries: &mut Vec<SourceEntry>,
) {
    let content_digest = sha256_hex(&bytes);
    let version = match fields.get("version") {
        None => content_digest.clone(),
        Some(Value::String(version)) if valid_version(version) => version.clone(),
        Some(_) => {
            skip(scope, &rel_path, "invalid version", errors);
            return;
        }
    };
    entries.push(SourceEntry {
        kind,
        id,
        scope,
        version,
        content_digest,
        rel_path,
        text,
        fields,
        enabled,
        on,
        tests,
    });
}

pub(crate) fn bundle(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (path, bytes) in files {
        out.extend(path.as_bytes());
        out.push(0);
        out.extend_from_slice(&(bytes.len() as u64).to_be_bytes());
        out.extend_from_slice(bytes);
    }
    out
}

fn joined_text(files: &[(String, Vec<u8>)]) -> String {
    let mut out = String::new();
    for (path, bytes) in files {
        let Ok(text) = std::str::from_utf8(bytes) else {
            continue;
        };
        out.push_str(path);
        out.push('\n');
        out.push_str(text);
        if !text.ends_with('\n') {
            out.push('\n');
        }
    }
    out
}

fn yaml_stem(name: &str) -> Option<&str> {
    let stem = name
        .strip_suffix(".yaml")
        .or_else(|| name.strip_suffix(".yml"))?;
    valid_id(stem).then_some(stem)
}

fn skip(scope: Scope, path: &str, reason: &str, errors: &mut Vec<LoadError>) {
    errors.push(LoadError {
        scope,
        path: path.to_owned(),
        reason: reason.to_owned(),
    });
}

fn list_children(
    root: &Path,
    rel: &str,
    scope: Scope,
    errors: &mut Vec<LoadError>,
) -> Result<Option<Vec<Child>>> {
    let dir = root.join(rel);
    match fs::symlink_metadata(&dir) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
        Ok(meta) if meta.file_type().is_symlink() => {
            skip(scope, rel, "symlink is not a registry directory", errors);
            return Ok(None);
        }
        Ok(meta) if !meta.is_dir() => {
            skip(scope, rel, "expected a directory", errors);
            return Ok(None);
        }
        Ok(_) => {}
    }
    Ok(Some(list_dir(&dir)?))
}

fn list_dir(dir: &Path) -> Result<Vec<Child>> {
    let mut out = Vec::new();
    let mut count = 0;
    for item in fs::read_dir(dir)? {
        count += 1;
        if count > MAX_DIR_ENTRIES {
            return Err(Error::Invalid(format!(
                "{} has more than {MAX_DIR_ENTRIES} entries",
                dir.display()
            )));
        }
        let item = item?;
        let Some(name) = item.file_name().into_string().ok() else {
            return Err(Error::Invalid(format!(
                "non-utf8 name in {}",
                dir.display()
            )));
        };
        if name.starts_with('.') || name.contains('/') || name.contains('\\') || name.contains('\0')
        {
            continue;
        }
        out.push(Child {
            name,
            path: item.path(),
            ty: item.file_type()?,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

pub(crate) fn collect_files(
    dir: &Path,
    rel: &str,
    scope: Scope,
    depth: usize,
    errors: &mut Vec<LoadError>,
    out: &mut Vec<(String, Vec<u8>)>,
) -> Result<()> {
    if depth > MAX_WALK_DEPTH {
        return Err(Error::Invalid(format!("{rel} is too deep")));
    }
    for child in list_dir(dir)? {
        let child_rel = if rel.is_empty() {
            child.name.clone()
        } else {
            format!("{rel}/{}", child.name)
        };
        if child.ty.is_symlink() {
            skip(scope, &child_rel, "symlink is not a registry entry", errors);
            continue;
        }
        if child.ty.is_dir() {
            collect_files(&child.path, &child_rel, scope, depth + 1, errors, out)?;
            continue;
        }
        if !child.ty.is_file() {
            continue;
        }
        if let Some(bytes) = read_file(&child.path, &child_rel, scope, errors)? {
            out.push((child_rel, bytes));
        }
    }
    Ok(())
}

fn read_optional(
    root: &Path,
    rel: &str,
    scope: Scope,
    errors: &mut Vec<LoadError>,
) -> Result<Option<Vec<u8>>> {
    let path = root.join(rel);
    match fs::symlink_metadata(&path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
        Ok(_) => read_file(&path, rel, scope, errors),
    }
}

fn read_file(
    path: &Path,
    rel: &str,
    scope: Scope,
    errors: &mut Vec<LoadError>,
) -> Result<Option<Vec<u8>>> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        skip(scope, rel, "symlink is not a registry entry", errors);
        return Ok(None);
    }
    if !meta.is_file() {
        skip(scope, rel, "expected a file", errors);
        return Ok(None);
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(Error::Invalid(format!("{rel} exceeds 1 MiB")));
    }
    Ok(Some(fs::read(path)?))
}
