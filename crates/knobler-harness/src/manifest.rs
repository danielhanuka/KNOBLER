use crate::activate::{self, Records};
use crate::model::{Kind, SCHEMA_VERSION, Scope, sha256_hex};
use crate::scan::SourceEntry;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceView {
    pub kind: Kind,
    pub id: String,
    pub version: String,
    pub content_digest: String,
    pub rel_path: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceManifest {
    pub scope: Scope,
    pub schema: u32,
    pub digest: String,
    pub canonical: String,
    pub entries: Vec<SourceView>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EffectiveEntry {
    pub kind: Kind,
    pub id: String,
    pub scope: Scope,
    pub version: String,
    pub content_digest: String,
    pub active: bool,
    /// Structured hook flag. `None` for every kind other than a hook.
    pub hook_enabled: Option<bool>,
    pub on: Vec<String>,
    pub rel_path: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EffectiveManifest {
    pub schema: u32,
    pub digest: String,
    pub canonical: String,
    pub entries: Vec<EffectiveEntry>,
}

pub(crate) fn source_manifest(scope: Scope, entries: &[SourceEntry]) -> SourceManifest {
    let mut views: Vec<SourceView> = entries
        .iter()
        .map(|entry| SourceView {
            kind: entry.kind,
            id: entry.id.clone(),
            version: entry.version.clone(),
            content_digest: entry.content_digest.clone(),
            rel_path: entry.rel_path.clone(),
        })
        .collect();
    views.sort_by(|a, b| (a.kind, a.id.as_str()).cmp(&(b.kind, b.id.as_str())));
    let mut canonical = format!(
        "knobler-harness-source/v1\nscope {}\nschema {SCHEMA_VERSION}\nentries {}\n",
        scope.as_str(),
        views.len()
    );
    for entry in &views {
        canonical.push_str(&format!(
            "{}\t{}\t{}\t{}\n",
            entry.kind.as_str(),
            entry.id,
            entry.version,
            entry.content_digest
        ));
    }
    let digest = sha256_hex(canonical.as_bytes());
    SourceManifest {
        scope,
        schema: SCHEMA_VERSION,
        digest,
        canonical,
        entries: views,
    }
}

pub(crate) fn effective_manifest(entries: &[SourceEntry], records: &Records) -> EffectiveManifest {
    let mut views: Vec<EffectiveEntry> = entries
        .iter()
        .map(|entry| EffectiveEntry {
            kind: entry.kind,
            id: entry.id.clone(),
            scope: entry.scope,
            version: entry.version.clone(),
            content_digest: entry.content_digest.clone(),
            active: activate::is_active(records, entries, entry),
            hook_enabled: (entry.kind == Kind::Hook).then(|| entry.enabled.unwrap_or(false)),
            on: entry.on.clone(),
            rel_path: entry.rel_path.clone(),
        })
        .collect();
    views.sort_by(|a, b| (a.kind, a.scope, a.id.as_str()).cmp(&(b.kind, b.scope, b.id.as_str())));
    let mut canonical = format!(
        "knobler-harness-manifest/v1\nschema {SCHEMA_VERSION}\nentries {}\n",
        views.len()
    );
    for entry in &views {
        let flag = match entry.hook_enabled {
            None => "-",
            Some(true) => "enabled",
            Some(false) => "disabled",
        };
        let active = if entry.active { "1" } else { "0" };
        canonical.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{active}\t{flag}\n",
            entry.kind.as_str(),
            entry.id,
            entry.scope.as_str(),
            entry.version,
            entry.content_digest
        ));
    }
    let digest = sha256_hex(canonical.as_bytes());
    EffectiveManifest {
        schema: SCHEMA_VERSION,
        digest,
        canonical,
        entries: views,
    }
}
