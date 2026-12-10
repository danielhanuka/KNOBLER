//! Declarative adapter manifest (ORC-13). An adapter is data; no shared code changes for a new one.

use std::collections::BTreeMap;

use knobler_proto::{BillingPath, Value};

use crate::policy;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transport {
    /// Agent Client Protocol, where the official binary offers it.
    Acp,
    /// The binary's headless stream (JSON lines or plain text lines).
    HeadlessJson,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamFormat {
    JsonLines,
    TextLines,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BillingEvidence {
    pub path: BillingPath,
    pub evidence: String,
    pub evidence_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub id: String,
    pub vendor: String,
    pub binary: String,
    pub version_argv: Vec<String>,
    pub transport: Transport,
    pub stream: StreamFormat,
    /// Placeholders: `{model}` `{prompt}` `{session}`. A `{model}` token (and the token before it
    /// when it starts with `-`) is dropped when the session has no model.
    pub start_argv: Vec<String>,
    pub resume_argv: Option<Vec<String>>,
    pub tools: Vec<String>,
    pub cancel: bool,
    pub auth_modes: Vec<String>,
    pub billing: BillingEvidence,
    pub quota_signatures: Vec<String>,
    pub auth_signatures: Vec<String>,
    /// JSON-lines mapping: vendor `kind_field` value -> KCP event kind.
    pub kind_field: String,
    pub event_map: BTreeMap<String, String>,
    pub ignore_kinds: Vec<String>,
    pub error_kinds: Vec<String>,
    /// Dotted paths tried in order to find the text of an event.
    pub text_paths: Vec<String>,
    pub session_path: Option<String>,
    pub env_strip: Vec<String>,
    /// Paths the adapter may write (the CLI's own session store).
    pub session_store: Vec<String>,
    /// Paths only the official CLI reads. The kit never opens them.
    pub credential_paths: Vec<String>,
    /// Hosts the official binary may contact for inference.
    pub endpoints: Vec<String>,
    /// When not empty, the only model names this adapter may be asked for.
    pub model_allow: Vec<String>,
    /// Model name endings that leave the declared billing path (e.g. a runtime's cloud tags).
    pub model_deny_suffixes: Vec<String>,
    /// `verified` or `unverified`: has the live contract suite passed on this machine.
    pub live: String,
}

fn field<'a>(o: &'a knobler_proto::Object, k: &str) -> Result<&'a Value, String> {
    o.get(k)
        .ok_or_else(|| format!("manifest field missing: {k}"))
}

fn text(o: &knobler_proto::Object, k: &str) -> Result<String, String> {
    match field(o, k)? {
        Value::String(s) => Ok(s.clone()),
        _ => Err(format!("manifest field {k}: expected string")),
    }
}

fn opt_text(o: &knobler_proto::Object, k: &str) -> Option<String> {
    match o.get(k) {
        Some(Value::String(s)) => Some(s.clone()),
        _ => None,
    }
}

fn list(o: &knobler_proto::Object, k: &str) -> Result<Vec<String>, String> {
    match o.get(k) {
        None => Ok(vec![]),
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| match v {
                Value::String(s) => Ok(s.clone()),
                _ => Err(format!("manifest field {k}: expected strings")),
            })
            .collect(),
        Some(_) => Err(format!("manifest field {k}: expected array")),
    }
}

impl Manifest {
    pub fn parse(json: &str) -> Result<Self, String> {
        let value = Value::parse(json)?;
        let o = value.as_object()?;
        let billing = field(o, "billing")?.as_object()?;
        let path = match text(billing, "path")?.as_str() {
            "included" => BillingPath::Included,
            "metered" => BillingPath::Metered,
            "unknown" => BillingPath::Unknown,
            other => return Err(format!("unknown billing path: {other}")),
        };
        let transport = match text(o, "transport")?.as_str() {
            "acp" => Transport::Acp,
            "headless-json" => Transport::HeadlessJson,
            other => return Err(format!("unknown transport: {other}")),
        };
        let stream = match opt_text(o, "stream").as_deref().unwrap_or("json-lines") {
            "json-lines" => StreamFormat::JsonLines,
            "text-lines" => StreamFormat::TextLines,
            other => return Err(format!("unknown stream format: {other}")),
        };
        let mut event_map = BTreeMap::new();
        if let Some(Value::Object(map)) = o.get("event_map") {
            for (k, v) in map {
                match v {
                    Value::String(s) => event_map.insert(k.clone(), s.clone()),
                    _ => return Err("event_map values must be strings".into()),
                };
            }
        }
        let manifest = Self {
            id: text(o, "id")?,
            vendor: text(o, "vendor")?,
            binary: text(o, "binary")?,
            version_argv: list(o, "version_argv")?,
            transport,
            stream,
            start_argv: list(o, "start_argv")?,
            resume_argv: o
                .get("resume_argv")
                .map(|_| list(o, "resume_argv"))
                .transpose()?,
            tools: list(o, "tools")?,
            cancel: !matches!(o.get("cancel"), Some(Value::Bool(false))),
            auth_modes: list(o, "auth_modes")?,
            billing: BillingEvidence {
                path,
                evidence: text(billing, "evidence")?,
                evidence_at: text(billing, "evidence_at")?,
            },
            quota_signatures: list(o, "quota_signatures")?,
            auth_signatures: list(o, "auth_signatures")?,
            kind_field: opt_text(o, "kind_field").unwrap_or_else(|| "type".into()),
            event_map,
            ignore_kinds: list(o, "ignore_kinds")?,
            error_kinds: list(o, "error_kinds")?,
            text_paths: list(o, "text_paths")?,
            session_path: opt_text(o, "session_path"),
            env_strip: list(o, "env_strip")?,
            session_store: list(o, "session_store")?,
            credential_paths: list(o, "credential_paths")?,
            endpoints: list(o, "endpoints")?,
            model_allow: list(o, "model_allow")?,
            model_deny_suffixes: list(o, "model_deny_suffixes")?,
            live: opt_text(o, "live").unwrap_or_else(|| "unverified".into()),
        };
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        policy::deny_credential_path(path)?;
        let json = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&json)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.binary.is_empty() || self.start_argv.is_empty() {
            return Err("manifest needs binary and start_argv".into());
        }
        if self.start_argv.iter().all(|a| !a.contains("{prompt}")) {
            return Err("start_argv must carry {prompt}".into());
        }
        for host in &self.endpoints {
            policy::host_allowed(host, &[])
                .map_err(|_| format!("endpoint {host} is not an official or loopback host"))?;
        }
        Ok(())
    }

    /// Build a manifest from one `tasks/executors.json` entry, the first manifest fixture (ORC-13).
    /// Billing is `unknown` because that file records no billing evidence, so it never dispatches.
    pub fn from_executor(name: &str, entry: &Value) -> Result<Self, String> {
        let o = entry.as_object()?;
        let argv = list(o, "argv")?;
        let mut start_argv = argv;
        start_argv.extend(list(o, "model_args")?);
        start_argv.extend(list(o, "prompt_args")?);
        let log = opt_text(o, "log").unwrap_or_default();
        let manifest = Self {
            id: name.into(),
            vendor: text(o, "vendor")?,
            binary: text(o, "bin")?,
            version_argv: list(o, "version_argv")?,
            transport: Transport::HeadlessJson,
            stream: if log.ends_with("json") {
                StreamFormat::JsonLines
            } else {
                StreamFormat::TextLines
            },
            start_argv,
            resume_argv: None,
            tools: vec![],
            cancel: true,
            auth_modes: vec![],
            billing: BillingEvidence {
                path: BillingPath::Unknown,
                evidence: "tasks/executors.json records no billing evidence".into(),
                evidence_at: String::new(),
            },
            quota_signatures: list(o, "quota")?,
            auth_signatures: list(o, "auth")?,
            kind_field: "type".into(),
            event_map: BTreeMap::new(),
            ignore_kinds: vec![],
            error_kinds: vec![],
            text_paths: vec![],
            session_path: None,
            env_strip: vec![],
            session_store: list(o, "home_write")?,
            credential_paths: list(o, "creds")?,
            endpoints: vec![],
            model_allow: vec![],
            model_deny_suffixes: vec![],
            live: "unverified".into(),
        };
        manifest.validate()?;
        Ok(manifest)
    }

    /// Expand a command template. Unknown placeholders are left as they are.
    pub fn expand(
        template: &[String],
        model: Option<&str>,
        prompt: &str,
        session: &str,
    ) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for arg in template {
            if arg == "{model}" && model.is_none() {
                if out.last().is_some_and(|prev| prev.starts_with('-')) {
                    out.pop();
                }
                continue;
            }
            out.push(
                arg.replace("{model}", model.unwrap_or(""))
                    .replace("{prompt}", prompt)
                    .replace("{session}", session),
            );
        }
        out
    }
}
