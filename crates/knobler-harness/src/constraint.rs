//! Constraints, taken only from structured registry entries: policy files,
//! agent records and activated hooks. Instruction and skill text is never read
//! for constraints.

use crate::hooks::{HookDecision, HookView, decide_hook};
use crate::manifest::EffectiveManifest;
use crate::model::{Kind, LoadError};
use crate::parse::Value;
use crate::scan::SourceEntry;
use crate::target::Feature;

/// What happens when nothing can enforce a constraint.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Severity {
    Warn,
    Block,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect {
    Allow,
    Deny,
    Ask,
}

impl Effect {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Deny => "deny",
            Self::Ask => "ask",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Body {
    Rule {
        effect: Effect,
        action: String,
        resource: String,
    },
    /// Writing is limited to these globs. Empty means no writing at all.
    WriteScope {
        paths: Vec<String>,
    },
    Hook {
        event: String,
        command: String,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Constraint {
    /// `<kind>:<entry id>`.
    pub source: String,
    pub feature: Feature,
    pub body: Body,
    pub severity: Severity,
}

impl Constraint {
    pub fn describe(&self) -> String {
        match &self.body {
            Body::Rule {
                effect,
                action,
                resource,
            } => format!("{} {action} {resource}", effect.as_str()),
            Body::WriteScope { paths } if paths.is_empty() => "write nothing".to_owned(),
            Body::WriteScope { paths } => format!("write only {}", paths.join(" ")),
            Body::Hook { event, .. } => format!("hook on {event}"),
        }
    }
}

/// A problem with the harness itself, independent of the adapter.
pub(crate) struct Defect {
    pub source: String,
    pub detail: String,
    pub severity: Severity,
}

pub(crate) struct Collected {
    pub constraints: Vec<Constraint>,
    pub defects: Vec<Defect>,
}

/// Events the daemon runs itself. They need nothing from the adapter.
const DAEMON_EVENTS: &[&str] = &["dispatch", "session-end"];

/// What a `*` hook asks of the adapter.
const ADAPTER_EVENTS: &[&str] = &["pre-tool", "post-tool", "session-start", "stop"];

pub(crate) fn collect(
    entries: &[SourceEntry],
    manifest: &EffectiveManifest,
    load_errors: &[LoadError],
    agent: Option<&str>,
) -> Collected {
    let mut out = Collected {
        constraints: Vec::new(),
        defects: Vec::new(),
    };
    // A file that failed to load must not silently disappear. A lost guard
    // blocks; anything else is a warning.
    for error in load_errors {
        let guard = ["policies", "hooks", "agents"]
            .iter()
            .any(|dir| error.path.starts_with(dir));
        out.defects.push(Defect {
            source: format!("{}:{}", error.scope, error.path),
            detail: format!("did not load: {}", error.reason),
            severity: if guard {
                Severity::Block
            } else {
                Severity::Warn
            },
        });
    }
    let selected = agent.and_then(|id| {
        entries
            .iter()
            .find(|entry| entry.kind == Kind::Agent && entry.id == id)
    });
    if let (Some(id), None) = (agent, selected) {
        out.defects.push(Defect {
            source: format!("agent:{id}"),
            detail: "no such agent in the harness".to_owned(),
            severity: Severity::Block,
        });
    }
    for entry in entries.iter().filter(|entry| entry.kind == Kind::Policy) {
        policy(entry, agent, &mut out);
    }
    if let Some(entry) = selected {
        agent_scope(entry, &mut out);
    }
    for entry in entries.iter().filter(|entry| entry.kind == Kind::Hook) {
        hook(entry, manifest, &mut out);
    }
    out
}

fn policy(entry: &SourceEntry, agent: Option<&str>, out: &mut Collected) {
    let source = format!("policy:{}", entry.id);
    let mut defect = |detail: &str, severity| {
        out.defects.push(Defect {
            source: source.clone(),
            detail: detail.to_owned(),
            severity,
        });
    };
    match entry.fields.get("applies_to") {
        None => {}
        Some(Value::List(ids)) => {
            if !ids.iter().any(|id| id == "*" || Some(id.as_str()) == agent) {
                return;
            }
        }
        Some(_) => return defect("applies_to must be a list", Severity::Block),
    }
    let forced = match entry.fields.get("on_unenforceable") {
        None => None,
        Some(Value::String(text)) if text == "warn" => Some(Severity::Warn),
        Some(Value::String(text)) if text == "block" => Some(Severity::Block),
        Some(_) => return defect("on_unenforceable must be warn or block", Severity::Block),
    };
    let rules = match entry.fields.get("rules") {
        None => {
            return defect(
                "policy has no rules the compiler can render",
                forced.unwrap_or(Severity::Warn),
            );
        }
        Some(Value::List(rules)) => rules,
        Some(_) => return defect("rules must be a list", Severity::Block),
    };
    let mut parsed = Vec::new();
    for rule in rules {
        let mut parts = rule.splitn(3, ' ');
        let effect = match parts.next() {
            Some("allow") => Effect::Allow,
            Some("deny") => Effect::Deny,
            Some("ask") => Effect::Ask,
            _ => return defect("rule is not `effect action resource`", Severity::Block),
        };
        let (Some(action), Some(resource)) = (parts.next(), parts.next()) else {
            return defect("rule is not `effect action resource`", Severity::Block);
        };
        parsed.push((effect, action.to_owned(), resource.trim().to_owned()));
    }
    // `deny edit *` followed by allows is a write scope, not a flat deny: an
    // adapter where deny always wins would otherwise lose the allowed paths.
    let scoped = parsed.iter().position(|(effect, action, resource)| {
        *effect == Effect::Deny && action == "edit" && resource == "*"
    });
    if let Some(start) = scoped {
        let paths = parsed[start + 1..]
            .iter()
            .filter(|(effect, action, _)| *effect == Effect::Allow && action == "edit")
            .map(|(_, _, resource)| resource.clone())
            .collect();
        push_scope(out, &source, paths, forced.unwrap_or(Severity::Block));
    }
    for (index, (effect, action, resource)) in parsed.into_iter().enumerate() {
        if scoped.is_some_and(|start| {
            action == "edit" && (index == start || (index > start && effect == Effect::Allow))
        }) {
            continue;
        }
        let feature = match action.as_str() {
            "shell" => Feature::ShellRule,
            "read" => Feature::ReadRule,
            "edit" => Feature::EditRule,
            "subagent" => Feature::SubagentRule,
            _ => Feature::Unknown,
        };
        let default = if effect == Effect::Allow {
            Severity::Warn
        } else {
            Severity::Block
        };
        out.constraints.push(Constraint {
            source: source.clone(),
            feature,
            body: Body::Rule {
                effect,
                action,
                resource,
            },
            severity: forced.unwrap_or(default),
        });
    }
}

fn agent_scope(entry: &SourceEntry, out: &mut Collected) {
    let source = format!("agent:{}", entry.id);
    match entry.fields.get("scope") {
        None => {}
        Some(Value::List(paths)) => push_scope(out, &source, paths.clone(), Severity::Block),
        Some(_) => out.defects.push(Defect {
            source,
            detail: "scope must be a list".to_owned(),
            severity: Severity::Block,
        }),
    }
}

/// Identical scopes from a policy and an agent record are one constraint.
fn push_scope(out: &mut Collected, source: &str, mut paths: Vec<String>, severity: Severity) {
    if paths.iter().any(|path| path == "**" || path == "*") {
        return;
    }
    paths.sort();
    paths.dedup();
    let body = Body::WriteScope { paths };
    if let Some(existing) = out.constraints.iter_mut().find(|item| item.body == body) {
        if severity == Severity::Block {
            existing.severity = severity;
        }
        return;
    }
    out.constraints.push(Constraint {
        source: source.to_owned(),
        feature: Feature::WriteScope,
        body,
        severity,
    });
}

fn hook(entry: &SourceEntry, manifest: &EffectiveManifest, out: &mut Collected) {
    let source = format!("hook:{}", entry.id);
    if !entry.enabled.unwrap_or(false) {
        return;
    }
    let active = manifest
        .entries
        .iter()
        .any(|item| item.kind == Kind::Hook && item.id == entry.id && item.active);
    let view = HookView {
        id: entry.id.clone(),
        active,
        enabled: true,
        on: entry.on.clone(),
    };
    if !active {
        out.defects.push(Defect {
            source,
            detail: "enabled hook is not activated (its tests did not pass), so it will not run"
                .to_owned(),
            severity: Severity::Warn,
        });
        return;
    }
    let forced_warn = entry.fields.get("on_unenforceable").and_then(Value::as_str) == Some("warn");
    let events: Vec<&str> = if entry.on.iter().any(|event| event == "*") {
        ADAPTER_EVENTS.to_vec()
    } else {
        entry.on.iter().map(String::as_str).collect()
    };
    for event in events {
        if DAEMON_EVENTS.contains(&event) {
            continue;
        }
        if !matches!(
            decide_hook(&entry.id, Some(&view), event),
            HookDecision::Allow { .. }
        ) {
            continue;
        }
        let command = entry
            .fields
            .get("command")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let feature = match event {
            _ if command.is_empty() => Feature::Unknown,
            "pre-tool" => Feature::HookPreTool,
            "post-tool" => Feature::HookPostTool,
            "session-start" => Feature::HookSessionStart,
            "stop" => Feature::HookStop,
            _ => Feature::Unknown,
        };
        out.constraints.push(Constraint {
            source: source.clone(),
            feature,
            body: Body::Hook {
                event: event.to_owned(),
                command,
            },
            severity: if forced_warn {
                Severity::Warn
            } else {
                Severity::Block
            },
        });
    }
}
