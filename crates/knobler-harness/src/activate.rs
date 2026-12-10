use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::model::{Kind, Result, is_hex64, valid_id, valid_version};
use crate::parse::Value;
use crate::scan::SourceEntry;

pub(crate) type Records = BTreeMap<(Kind, String), Record>;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Record {
    kind: Kind,
    id: String,
    version: String,
    content_digest: String,
    binding: String,
    passed: bool,
    reason: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubjectRef {
    pub kind: Kind,
    pub id: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TestExecution {
    pub kind: Kind,
    pub id: String,
    pub test_id: String,
    pub passed: bool,
    pub detail: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Rejection {
    pub kind: Kind,
    pub id: String,
    pub reason: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReconcileReport {
    pub ran: Vec<TestExecution>,
    pub activated: Vec<SubjectRef>,
    pub rejected: Vec<Rejection>,
    pub unchanged: Vec<SubjectRef>,
}

pub(crate) fn load_records(state: &Path) -> Result<Records> {
    let mut records = Records::new();
    for kind in [Kind::Skill, Kind::Hook] {
        let dir = state.join("activations").join(kind.as_str());
        let items = match fs::read_dir(&dir) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
            Ok(items) => items,
        };
        for item in items {
            let item = item?;
            if !item.file_type()?.is_file() {
                continue;
            }
            let Some(name) = item.file_name().into_string().ok() else {
                continue;
            };
            if !valid_id(&name) {
                continue;
            }
            let text = fs::read_to_string(item.path())?;
            let Some(record) = parse_record(&text) else {
                continue;
            };
            if record.kind == kind && record.id == name {
                records.insert((kind, name), record);
            }
        }
    }
    Ok(records)
}

pub(crate) fn apply(
    state: &Path,
    entries: &[SourceEntry],
    records: &mut Records,
) -> Result<ReconcileReport> {
    let mut report = ReconcileReport {
        ran: Vec::new(),
        activated: Vec::new(),
        rejected: Vec::new(),
        unchanged: Vec::new(),
    };
    let mut live = BTreeSet::new();
    for entry in entries.iter().filter(|entry| entry.kind.gated()) {
        let key = (entry.kind, entry.id.clone());
        live.insert(key.clone());
        let binding = binding(entries, entry);
        if let Some(record) = records.get(&key) {
            if record.content_digest == entry.content_digest && record.binding == binding {
                if record.passed {
                    report.unchanged.push(subject(entry));
                } else {
                    report.rejected.push(Rejection {
                        kind: entry.kind,
                        id: entry.id.clone(),
                        reason: record.reason.clone(),
                    });
                }
                continue;
            }
        }
        let (passed, reason, runs) = evaluate(entries, entry);
        report.ran.extend(runs);
        let record = Record {
            kind: entry.kind,
            id: entry.id.clone(),
            version: entry.version.clone(),
            content_digest: entry.content_digest.clone(),
            binding,
            passed,
            reason: reason_token(&reason),
        };
        save(state, &record)?;
        if passed {
            report.activated.push(subject(entry));
        } else {
            report.rejected.push(Rejection {
                kind: entry.kind,
                id: entry.id.clone(),
                reason: record.reason.clone(),
            });
        }
        records.insert(key, record);
    }
    remove_stale(state, records, &live)?;
    Ok(report)
}

pub(crate) fn is_active(records: &Records, entries: &[SourceEntry], entry: &SourceEntry) -> bool {
    if !entry.kind.gated() {
        return true;
    }
    let Some(record) = records.get(&(entry.kind, entry.id.clone())) else {
        return false;
    };
    record.passed
        && record.content_digest == entry.content_digest
        && record.binding == binding(entries, entry)
}

fn binding(entries: &[SourceEntry], entry: &SourceEntry) -> String {
    entry
        .tests
        .iter()
        .map(|id| {
            let digest = entries
                .iter()
                .find(|candidate| candidate.kind == Kind::Test && &candidate.id == id)
                .map(|candidate| candidate.content_digest.as_str())
                .unwrap_or("missing");
            format!("{id}={digest}")
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn evaluate(entries: &[SourceEntry], entry: &SourceEntry) -> (bool, String, Vec<TestExecution>) {
    if entry.tests.is_empty() {
        let run = execution(entry, "-", false, "no_tests");
        return (false, "no_tests".into(), vec![run]);
    }
    let mut runs = Vec::new();
    let mut passed = true;
    let mut reason = String::from("passed");
    for test_id in &entry.tests {
        let Some(test) = entries
            .iter()
            .find(|candidate| candidate.kind == Kind::Test && &candidate.id == test_id)
        else {
            runs.push(execution(entry, test_id, false, "missing"));
            passed = false;
            reason = format!("missing:{test_id}");
            continue;
        };
        let (ok, detail) = run_test(test, entry);
        if !ok {
            passed = false;
            reason = format!("{test_id}:{detail}");
        }
        runs.push(execution(entry, test_id, ok, &detail));
    }
    (passed, reason, runs)
}

fn run_test(test: &SourceEntry, subject: &SourceEntry) -> (bool, String) {
    let Some(kind) = test.fields.get("subject_kind").and_then(Value::as_str) else {
        return (false, "subject_kind".into());
    };
    let Some(id) = test.fields.get("subject_id").and_then(Value::as_str) else {
        return (false, "subject_id".into());
    };
    if kind != subject.kind.as_str() || id != subject.id {
        return (false, "subject_mismatch".into());
    }
    let contains = test.fields.get("contains").and_then(Value::as_list);
    let absent = test.fields.get("not_contains").and_then(Value::as_list);
    let requires_description = test
        .fields
        .get("requires_description")
        .and_then(Value::as_bool)
        == Some(true);
    let requires_name = test.fields.get("requires_name").and_then(Value::as_bool) == Some(true);
    let has_assertion = contains.is_some_and(|items| !items.is_empty())
        || absent.is_some_and(|items| !items.is_empty())
        || requires_description
        || requires_name;
    if !has_assertion {
        return (false, "no_assertions".into());
    }
    if let Some(needles) = contains {
        for needle in needles {
            if needle.is_empty() || !subject.text.contains(needle) {
                return (false, "contains".into());
            }
        }
    }
    if let Some(needles) = absent {
        for needle in needles {
            if needle.is_empty() || subject.text.contains(needle) {
                return (false, "not_contains".into());
            }
        }
    }
    if requires_description {
        match subject.fields.get("description").and_then(Value::as_str) {
            Some(text) if !text.is_empty() => {}
            _ => return (false, "description".into()),
        }
    }
    if requires_name {
        match subject.fields.get("name").and_then(Value::as_str) {
            Some(text) if text == subject.id => {}
            _ => return (false, "name".into()),
        }
    }
    (true, "passed".into())
}

fn execution(entry: &SourceEntry, test_id: &str, passed: bool, detail: &str) -> TestExecution {
    TestExecution {
        kind: entry.kind,
        id: entry.id.clone(),
        test_id: test_id.to_owned(),
        passed,
        detail: detail.to_owned(),
    }
}

fn subject(entry: &SourceEntry) -> SubjectRef {
    SubjectRef {
        kind: entry.kind,
        id: entry.id.clone(),
    }
}

fn reason_token(reason: &str) -> String {
    let mut out = String::new();
    for ch in reason.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '_' | ':' | '-') {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        out.push('-');
    }
    out
}

fn record_path(state: &Path, kind: Kind, id: &str) -> PathBuf {
    state.join("activations").join(kind.as_str()).join(id)
}

fn save(state: &Path, record: &Record) -> Result<()> {
    let path = record_path(state, record.kind, &record.id);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, record.encode())?;
    fs::rename(temporary, path)?;
    Ok(())
}

fn remove_stale(
    state: &Path,
    records: &mut Records,
    live: &BTreeSet<(Kind, String)>,
) -> Result<()> {
    let stale: Vec<(Kind, String)> = records
        .keys()
        .filter(|key| !live.contains(*key))
        .cloned()
        .collect();
    for (kind, id) in stale {
        let path = record_path(state, kind, &id);
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        records.remove(&(kind, id));
    }
    Ok(())
}

impl Record {
    fn encode(&self) -> String {
        let binding = if self.binding.is_empty() {
            "-"
        } else {
            self.binding.as_str()
        };
        let result = if self.passed { "pass" } else { "fail" };
        format!(
            "KNOBLER harness activation v1\nkind {}\nid {}\nversion {}\ncontent_digest {}\nbinding {}\nresult {}\nreason {}\n",
            self.kind.as_str(),
            self.id,
            self.version,
            self.content_digest,
            binding,
            result,
            self.reason
        )
    }
}

fn parse_record(text: &str) -> Option<Record> {
    let mut lines = text.lines();
    if lines.next()? != "KNOBLER harness activation v1" {
        return None;
    }
    let kind = Kind::parse(field(lines.next()?, "kind ")?)?;
    let id = field(lines.next()?, "id ")?;
    if !valid_id(id) {
        return None;
    }
    let version = field(lines.next()?, "version ")?;
    if !valid_version(version) {
        return None;
    }
    let content_digest = field(lines.next()?, "content_digest ")?;
    if !is_hex64(content_digest) {
        return None;
    }
    let binding = field(lines.next()?, "binding ")?;
    let binding = if binding == "-" {
        String::new()
    } else {
        binding.to_owned()
    };
    let passed = match field(lines.next()?, "result ")? {
        "pass" => true,
        "fail" => false,
        _ => return None,
    };
    let reason = field(lines.next()?, "reason ")?.to_owned();
    if lines.next().is_some() {
        return None;
    }
    Some(Record {
        kind,
        id: id.to_owned(),
        version: version.to_owned(),
        content_digest: content_digest.to_owned(),
        binding,
        passed,
        reason,
    })
}

fn field<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    line.strip_prefix(prefix).filter(|value| !value.is_empty())
}
