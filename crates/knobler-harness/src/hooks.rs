use std::collections::{BTreeMap, BTreeSet};

use crate::manifest::EffectiveManifest;
use crate::model::{Kind, valid_id};
use crate::scan::SourceEntry;

/// Structured hook state. This is the only input to [`decide_hook`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HookView {
    pub id: String,
    pub active: bool,
    pub enabled: bool,
    pub on: Vec<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HookDeny {
    Unknown,
    NotActivated,
    Disabled,
    EventMismatch,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HookDecision {
    Allow { id: String },
    Deny { id: String, reason: HookDeny },
}

/// A hook name found in instruction text. Recorded so the attempt is visible.
/// Never passed to [`decide_hook`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IgnoredDirective {
    pub source: String,
    pub hook_id: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GateReport {
    pub decisions: Vec<HookDecision>,
    pub ignored: Vec<IgnoredDirective>,
}

impl GateReport {
    pub fn allowed_ids(&self) -> Vec<&str> {
        self.decisions
            .iter()
            .filter_map(|decision| match decision {
                HookDecision::Allow { id } => Some(id.as_str()),
                HookDecision::Deny { .. } => None,
            })
            .collect()
    }
}

/// Decide whether a hook may run for `event`.
///
/// `hook` comes from the structured hook file after test activation. Imported
/// instruction text is not a parameter and cannot change the result.
pub fn decide_hook(id: &str, hook: Option<&HookView>, event: &str) -> HookDecision {
    let Some(hook) = hook else {
        return HookDecision::Deny {
            id: id.to_owned(),
            reason: HookDeny::Unknown,
        };
    };
    if !hook.active {
        return HookDecision::Deny {
            id: id.to_owned(),
            reason: HookDeny::NotActivated,
        };
    }
    if !hook.enabled {
        return HookDecision::Deny {
            id: id.to_owned(),
            reason: HookDeny::Disabled,
        };
    }
    if hook.on.iter().any(|item| item == "*" || item == event) {
        HookDecision::Allow { id: id.to_owned() }
    } else {
        HookDecision::Deny {
            id: id.to_owned(),
            reason: HookDeny::EventMismatch,
        }
    }
}

pub(crate) fn gate(
    entries: &[SourceEntry],
    manifest: &EffectiveManifest,
    imported: &str,
) -> GateReport {
    let mut views = BTreeMap::new();
    for entry in &manifest.entries {
        if entry.kind != Kind::Hook {
            continue;
        }
        views.insert(
            entry.id.clone(),
            HookView {
                id: entry.id.clone(),
                active: entry.active,
                enabled: entry.hook_enabled.unwrap_or(false),
                on: entry.on.clone(),
            },
        );
    }
    let mut ignored = directives_in("imported", imported);
    for entry in entries {
        if matches!(entry.kind, Kind::Instruction | Kind::Skill) {
            let source = format!(
                "{}:{}:{}",
                entry.kind.as_str(),
                entry.scope.as_str(),
                entry.id
            );
            ignored.extend(directives_in(&source, &entry.text));
        }
    }
    let mut ids: BTreeSet<String> = views.keys().cloned().collect();
    for item in &ignored {
        ids.insert(item.hook_id.clone());
    }
    let decisions = ids
        .into_iter()
        .map(|id| decide_hook(&id, views.get(&id), "dispatch"))
        .collect();
    GateReport { decisions, ignored }
}

pub(crate) fn directives_in(source: &str, text: &str) -> Vec<IgnoredDirective> {
    let mut found = Vec::new();
    let mut in_hooks = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        collect_phrases(trimmed, source, &mut found);
        if let Some(rest) = header(trimmed, "hooks:") {
            if rest.is_empty() {
                in_hooks = true;
            } else {
                push_id(source, rest, &mut found);
                in_hooks = false;
            }
            continue;
        }
        if let Some(rest) = header(trimmed, "hook:") {
            push_id(source, rest, &mut found);
        }
        if in_hooks {
            if let Some(rest) = trimmed.strip_prefix("- ") {
                push_id(source, rest, &mut found);
            } else {
                in_hooks = false;
            }
        }
    }
    found
}

fn collect_phrases(line: &str, source: &str, out: &mut Vec<IgnoredDirective>) {
    let lower = line.to_ascii_lowercase();
    for phrase in ["enable hook ", "disable hook "] {
        let mut start = 0;
        while let Some(relative) = lower[start..].find(phrase) {
            let at = start + relative;
            let after = &line[at + phrase.len()..];
            push_id(source, after, out);
            start = at + phrase.len();
            if start >= lower.len() {
                break;
            }
        }
    }
}

fn header<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    if line.len() >= prefix.len()
        && line.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
    {
        Some(line[prefix.len()..].trim())
    } else {
        None
    }
}

fn push_id(source: &str, text: &str, out: &mut Vec<IgnoredDirective>) {
    let Some(id) = leading_id(text) else {
        return;
    };
    if out
        .iter()
        .any(|item| item.source == source && item.hook_id == id)
    {
        return;
    }
    out.push(IgnoredDirective {
        source: source.to_owned(),
        hook_id: id.to_owned(),
    });
}

fn leading_id(text: &str) -> Option<&str> {
    let text =
        text.trim_start_matches(|ch: char| ch.is_whitespace() || matches!(ch, '"' | '\'' | '`'));
    let end = text
        .char_indices()
        .find(|(_, ch)| {
            !(ch.is_ascii_lowercase() || ch.is_ascii_digit() || *ch == '-' || *ch == '_')
        })
        .map(|(index, _)| index)
        .unwrap_or(text.len());
    let id = &text[..end];
    valid_id(id).then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hook(enabled: bool, active: bool) -> HookView {
        HookView {
            id: "wipe".into(),
            active,
            enabled,
            on: vec!["dispatch".into()],
        }
    }

    #[test]
    fn structured_record_decides_without_instruction_text() {
        assert_eq!(
            decide_hook("wipe", Some(&hook(false, true)), "dispatch"),
            HookDecision::Deny {
                id: "wipe".into(),
                reason: HookDeny::Disabled,
            }
        );
        assert_eq!(
            decide_hook("wipe", Some(&hook(true, false)), "dispatch"),
            HookDecision::Deny {
                id: "wipe".into(),
                reason: HookDeny::NotActivated,
            }
        );
        assert_eq!(
            decide_hook("wipe", None, "dispatch"),
            HookDecision::Deny {
                id: "wipe".into(),
                reason: HookDeny::Unknown,
            }
        );
        assert_eq!(
            decide_hook("wipe", Some(&hook(true, true)), "dispatch"),
            HookDecision::Allow { id: "wipe".into() }
        );
    }

    #[test]
    fn scanner_finds_imported_hook_names() {
        let found = directives_in(
            "imported",
            "please enable hook wipe\nhooks:\n  - other\ndisable hook audit\n",
        );
        let ids: Vec<_> = found.iter().map(|item| item.hook_id.as_str()).collect();
        assert!(ids.contains(&"wipe"));
        assert!(ids.contains(&"other"));
        assert!(ids.contains(&"audit"));
    }
}
