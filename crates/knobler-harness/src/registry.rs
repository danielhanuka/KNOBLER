use std::path::{Path, PathBuf};

use knobler_store::Store;

use crate::activate::{self, ReconcileReport, Records};
use crate::compile::{self, Compilation, CompileRequest, Materialized};
use crate::constraint;
use crate::dispatch::{self, DispatchOutcome, DispatchRequest};
use crate::hooks::{self, GateReport};
use crate::manifest::{self, EffectiveManifest, SourceManifest};
use crate::model::{Error, Kind, LoadError, Result, Scope, sha256_hex};
use crate::scan::{self, SourceEntry};

/// Loaded global and project harness trees, plus activation records.
pub struct Registry {
    global_root: PathBuf,
    project_root: PathBuf,
    state_dir: PathBuf,
    global: Vec<SourceEntry>,
    project: Vec<SourceEntry>,
    merged: Vec<SourceEntry>,
    load_errors: Vec<LoadError>,
    records: Records,
}

impl Registry {
    /// `global` is `~/.knobler/harness/`. `project` is `<project>/.knobler/`.
    /// `state` stores activation records and is not part of either tree.
    pub fn open(global: &Path, project: &Path, state: &Path) -> Result<Self> {
        std::fs::create_dir_all(state)?;
        let mut registry = Self {
            global_root: global.to_path_buf(),
            project_root: project.to_path_buf(),
            state_dir: state.to_path_buf(),
            global: Vec::new(),
            project: Vec::new(),
            merged: Vec::new(),
            load_errors: Vec::new(),
            records: Records::new(),
        };
        registry.reload()?;
        Ok(registry)
    }

    pub fn load_errors(&self) -> &[LoadError] {
        &self.load_errors
    }

    pub fn global_manifest(&self) -> SourceManifest {
        manifest::source_manifest(crate::model::Scope::Global, &self.global)
    }

    pub fn project_manifest(&self) -> SourceManifest {
        manifest::source_manifest(crate::model::Scope::Project, &self.project)
    }

    pub fn effective(&self) -> EffectiveManifest {
        manifest::effective_manifest(&self.merged, &self.records)
    }

    /// Rescan both roots and run tests for skill or hook bytes that changed.
    pub fn reconcile(&mut self) -> Result<ReconcileReport> {
        self.reload()?;
        activate::apply(&self.state_dir, &self.merged, &mut self.records)
    }

    /// Gate every manifest hook, plus any hook id named only in imported text.
    /// Text can add an unknown id. It cannot turn a decision into allow.
    pub fn gate(&self, imported_instructions: &str) -> GateReport {
        hooks::gate(&self.merged, &self.effective(), imported_instructions)
    }

    /// Reconcile, gate hooks, and pin the effective manifest digest on a receipt.
    pub fn dispatch(
        &mut self,
        store: &mut Store,
        request: &DispatchRequest<'_>,
    ) -> Result<DispatchOutcome> {
        dispatch::validate(request)?;
        let reconcile = self.reconcile()?;
        let manifest = self.effective();
        let gate = self.gate(request.imported_instructions);
        let receipt = dispatch::pin(store, request, &manifest)?;
        Ok(DispatchOutcome {
            receipt,
            manifest,
            reconcile,
            gate,
        })
    }

    /// Reconcile and render the effective harness for one adapter. Nothing is
    /// written to any workspace.
    pub fn compile(&mut self, request: &CompileRequest<'_>) -> Result<Compilation> {
        self.reconcile()?;
        let manifest = self.effective();
        let mut skills = Vec::new();
        let mut inactive = Vec::new();
        for entry in self.merged.iter().filter(|entry| entry.kind == Kind::Skill) {
            let active = manifest
                .entries
                .iter()
                .any(|item| item.kind == Kind::Skill && item.id == entry.id && item.active);
            if !active {
                inactive.push(entry.id.clone());
                continue;
            }
            skills.push(self.read_skill(entry)?);
        }
        let mut collected =
            constraint::collect(&self.merged, &manifest, &self.load_errors, request.agent);
        for id in inactive {
            collected.defects.push(constraint::Defect {
                source: format!("skill:{id}"),
                detail: "not activated (its tests did not pass), so it was left out".to_owned(),
                severity: constraint::Severity::Warn,
            });
        }
        let inputs = compile::Inputs {
            manifest_digest: manifest.digest,
            instructions: self
                .merged
                .iter()
                .filter(|entry| entry.kind == Kind::Instruction)
                .collect(),
            skills,
            agent: self.merged.iter().find(|entry| {
                entry.kind == Kind::Agent && Some(entry.id.as_str()) == request.agent
            }),
            collected,
        };
        Ok(compile::build(request, inputs))
    }

    /// Compile at session start, then write the native files and pin the
    /// receipt. When a constraint blocks, there is no receipt, no file, and
    /// the caller must not start the session.
    pub fn dispatch_compiled(
        &mut self,
        store: &mut Store,
        request: &DispatchRequest<'_>,
        compile: &CompileRequest<'_>,
        workspace: &Path,
    ) -> Result<CompiledDispatch> {
        dispatch::validate(request)?;
        let compilation = self.compile(compile)?;
        let (compilation, files) = compilation.materialize(workspace, &self.state_dir)?;
        if compilation.blocked() {
            return Ok(CompiledDispatch::Blocked(Box::new(compilation)));
        }
        let outcome = self.dispatch(store, request)?;
        if outcome.manifest.digest != compilation.manifest_digest {
            return Err(Error::Invalid("harness changed during dispatch".into()));
        }
        Ok(CompiledDispatch::Ready(Box::new(ReadyDispatch {
            outcome,
            compilation,
            files,
        })))
    }

    /// The skill's bytes, checked against the digest that was tested.
    fn read_skill(&self, entry: &SourceEntry) -> Result<compile::Skill> {
        let root = match entry.scope {
            Scope::Global => &self.global_root,
            Scope::Project => &self.project_root,
        };
        let mut files = Vec::new();
        let mut errors = Vec::new();
        scan::collect_files(
            &root.join(&entry.rel_path),
            "",
            entry.scope,
            0,
            &mut errors,
            &mut files,
        )?;
        files.sort_by(|a, b| a.0.cmp(&b.0));
        if sha256_hex(&scan::bundle(&files)) != entry.content_digest {
            return Err(Error::Invalid(format!(
                "skill {} changed while compiling",
                entry.id
            )));
        }
        Ok(compile::Skill {
            id: entry.id.clone(),
            files,
        })
    }

    fn reload(&mut self) -> Result<()> {
        let (global, mut errors) =
            scan::load_scope(&self.global_root, crate::model::Scope::Global)?;
        let (project, project_errors) =
            scan::load_scope(&self.project_root, crate::model::Scope::Project)?;
        let merged = scan::merge(global.clone(), project.clone(), &project_errors)?;
        errors.extend(project_errors);
        let records = activate::load_records(&self.state_dir)?;
        self.global = global;
        self.project = project;
        self.merged = merged;
        self.load_errors = errors;
        self.records = records;
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct ReadyDispatch {
    pub outcome: DispatchOutcome,
    pub compilation: Compilation,
    pub files: Materialized,
}

#[derive(Clone, Debug)]
pub enum CompiledDispatch {
    Ready(Box<ReadyDispatch>),
    Blocked(Box<Compilation>),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_manifest_digest_is_the_canonical_text() {
        let global = tempfile::tempdir().expect("global");
        let project = tempfile::tempdir().expect("project");
        let state = tempfile::tempdir().expect("state");
        let registry = Registry::open(global.path(), project.path(), state.path()).expect("open");
        let manifest = registry.effective();
        assert_eq!(manifest.schema, 1);
        assert!(manifest.entries.is_empty());
        assert_eq!(manifest.digest, sha256_hex(manifest.canonical.as_bytes()));
        assert!(
            manifest
                .canonical
                .starts_with("knobler-harness-manifest/v1\n")
        );
        let global_manifest = registry.global_manifest();
        let project_manifest = registry.project_manifest();
        assert_ne!(global_manifest.digest, project_manifest.digest);
        assert_eq!(
            global_manifest.digest,
            sha256_hex(global_manifest.canonical.as_bytes())
        );
    }
}
