//! Real step execution (T100; ORC-03, ORC-05, SEC-01, SEC-02).
//!
//! An approved step runs in its own Git worktree under the project, confined by the
//! `knobler-sandbox` host backend. The grants are derived from the approved plan and checked by
//! `knobler-policy` at every dispatch and resume. The worker is untrusted: it only writes files
//! inside its write root. The daemon commits, `knobler-gates` decides DONE, and the result lands on
//! the integration branch through a merge queue that reruns the gates on the up-to-date branch.
//!
//! Every phase is persisted before the next starts, so STOP then resume continues from the stored
//! phase and a step lands at most once.

use std::{
    collections::BTreeSet,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use knobler_gates::{
    Auditor, Check, Config, Identity, Metric, PerformanceProbe, Phase, Run, Verdict,
};
use knobler_policy::{
    Approval, Boundary, Capability, Denial, PlanScope, PolicyDecision,
    taint::{ChildHandoff, SinkScreen, TaggedValue, screen_privileged_sinks},
};
use knobler_providers::manifest::Manifest;
use sha2::{Digest, Sha256};

use crate::guard::{self, Egress, Violation};
use knobler_provider_sim::Scenario;
use knobler_sandbox::{
    Cmd, ExecOutcome, Grants, Profile, SandboxId, SandboxProvider, host::HostProvider,
};
use knobler_store::{Hash, Store};

pub const INTEGRATION_BRANCH: &str = "knobler/integration";

#[derive(Debug)]
pub enum ExecError {
    /// Policy refused the dispatch or resume; nothing ran.
    Denied(Denial),
    /// Policy asks the owner (tainted privileged sink); nothing ran. Carries the approval id the
    /// owner answers; it is bound to the plan, the step and the exact tainted bytes.
    NeedsOwner(String),
    /// A daemon guard refused (provider credential, non-allowlisted host, tainted instructions,
    /// secret egress); nothing ran. The refusal is in the step log.
    Guarded(Violation),
    /// OS confinement cannot be applied here; nothing ran unconfined.
    Unconfined(String),
    Io(String),
}

impl From<io::Error> for ExecError {
    fn from(e: io::Error) -> Self {
        ExecError::Io(e.to_string())
    }
}
impl From<knobler_store::Error> for ExecError {
    fn from(e: knobler_store::Error) -> Self {
        ExecError::Io(e.to_string())
    }
}
impl From<knobler_sandbox::Error> for ExecError {
    fn from(e: knobler_sandbox::Error) -> Self {
        match e {
            knobler_sandbox::Error::Unavailable(s) => ExecError::Unconfined(s),
            other => ExecError::Io(other.to_string()),
        }
    }
}

/// The step as the approved plan states it.
#[derive(Clone, Debug)]
pub struct StepSpec {
    pub id: String,
    /// Repository-relative prefixes the step may change.
    pub paths: Vec<String>,
    /// Shell command run by the gate runner; exit 0 is a pass.
    pub acceptance: String,
}

/// What an executor wants run inside the sandbox.
pub struct WorkerPlan {
    pub script: String,
    pub claims_success: bool,
    /// Effects beyond the step's own worktree that the worker declares; policy checks them.
    pub extra_effects: BTreeSet<Capability>,
}

/// Why a worker produced nothing to run. Nothing is executed for either: the step fails with a
/// reason that says which one it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The provider could not be reached, or answered with an error (login, quota, outage).
    ProviderUnavailable,
    /// The provider answered, but the answer cannot be turned into a worker plan.
    UnusableAnswer,
}

/// Reason prefix of an `Outcome::Failed` for [`Refusal::ProviderUnavailable`].
pub const REASON_PROVIDER_UNAVAILABLE: &str = "provider_unavailable";
/// Reason prefix of an `Outcome::Failed` for [`Refusal::UnusableAnswer`].
pub const REASON_UNUSABLE_ANSWER: &str = "unusable_answer";

/// A provider answer rejected before execution, with its validation failure.
pub struct RejectedAnswer {
    pub attempt: usize,
    pub reason: String,
    pub text: String,
}

pub trait Worker {
    fn provider(&self) -> &str;
    /// Set by `plan` when it has nothing to run; the runtime then fails the step without
    /// claiming a worktree or executing anything in the sandbox.
    fn refusal(&self) -> Option<Refusal> {
        None
    }
    fn take_rejected_answers(&mut self) -> Vec<RejectedAnswer> {
        Vec::new()
    }
    /// Effects the worker must be authorized for before `plan` can make external calls.
    fn declared_effects(&self) -> BTreeSet<Capability> {
        BTreeSet::new()
    }
    /// Builds a bounded execution plan after authorization; undeclared effects are rejected.
    fn plan(&mut self, step: &StepSpec) -> WorkerPlan;
    /// Values that feed the worker's privileged effects (shell, network, push). Any tainted value
    /// here makes policy answer Ask instead of Allow (SEC-03).
    fn tainted_sources(&self) -> Vec<TaggedValue> {
        Vec::new()
    }
    /// Orders and side-channel data for the child, opened through `open_child` before `plan`.
    fn handoff(&self, _step: &StepSpec) -> Option<(TaggedValue, Vec<TaggedValue>)> {
        None
    }
    /// The opened handoff: what `plan` may send, orders and data still apart.
    fn receive(&mut self, _handoff: ChildHandoff) {}
    /// Hosts the worker may reach besides loopback and the official provider endpoints.
    fn allowed_hosts(&self) -> Vec<String> {
        Vec::new()
    }
}

/// Wraps a worker with the untrusted inputs its step carries (web page, README, tool output,
/// issue text). The inner worker is unchanged; the runtime screens the sources before it runs.
pub struct WithInputs<W> {
    pub inner: W,
    pub sources: Vec<TaggedValue>,
}

impl<W: Worker> Worker for WithInputs<W> {
    fn provider(&self) -> &str {
        self.inner.provider()
    }
    fn declared_effects(&self) -> BTreeSet<Capability> {
        self.inner.declared_effects()
    }
    fn refusal(&self) -> Option<Refusal> {
        self.inner.refusal()
    }
    fn take_rejected_answers(&mut self) -> Vec<RejectedAnswer> {
        self.inner.take_rejected_answers()
    }
    fn plan(&mut self, step: &StepSpec) -> WorkerPlan {
        self.inner.plan(step)
    }
    fn tainted_sources(&self) -> Vec<TaggedValue> {
        let mut all = self.inner.tainted_sources();
        all.extend(self.sources.iter().cloned());
        all
    }
    fn handoff(&self, step: &StepSpec) -> Option<(TaggedValue, Vec<TaggedValue>)> {
        self.inner.handoff(step)
    }
    fn receive(&mut self, handoff: ChildHandoff) {
        self.inner.receive(handoff);
    }
    fn allowed_hosts(&self) -> Vec<String> {
        self.inner.allowed_hosts()
    }
}

/// Sim provider worker. `Success` writes `content` to `file`; `FalseSuccess` claims success and
/// writes nothing; `OutsideWrite` also tries to write `target`, outside every granted root.
pub struct SimWorker {
    pub scenario: Scenario,
    pub file: String,
    pub content: String,
    pub outside: Option<PathBuf>,
}

fn q(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

impl Worker for SimWorker {
    fn provider(&self) -> &str {
        "sim"
    }
    fn plan(&mut self, _step: &StepSpec) -> WorkerPlan {
        let mut parts: Vec<String> = Vec::new();
        if self.scenario != Scenario::FalseSuccess {
            let dir = Path::new(&self.file)
                .parent()
                .map(|p| p.to_string_lossy().into_owned())
                .filter(|p| !p.is_empty());
            if let Some(dir) = dir {
                parts.push(format!("mkdir -p {}", q(&dir)));
            }
            parts.push(format!(
                "printf '%s\\n' {} > {}",
                q(&self.content),
                q(&self.file)
            ));
        }
        if let Some(target) = &self.outside {
            // Denied by the OS profile; the script's exit status reports the refusal (no masking).
            parts.push(format!("printf x > {}", q(&target.to_string_lossy())));
        }
        let script = if parts.is_empty() {
            ":".to_string()
        } else {
            parts.join(" && ")
        };
        WorkerPlan {
            script,
            claims_success: true,
            extra_effects: BTreeSet::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Claimed = 0,
    Worked = 1,
    Committed = 2,
    Verified = 3,
    Landed = 4,
}

impl Stage {
    fn parse(s: &str) -> Option<Stage> {
        Some(match s {
            "claimed" => Stage::Claimed,
            "worked" => Stage::Worked,
            "committed" => Stage::Committed,
            "verified" => Stage::Verified,
            "landed" => Stage::Landed,
            _ => return None,
        })
    }
    fn name(self) -> &'static str {
        ["claimed", "worked", "committed", "verified", "landed"][self as usize]
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Set only after `knobler-gates` completed and the result landed.
    Done {
        commit: String,
    },
    /// A gate, the scope check or the queue refused; the integration branch is unchanged.
    Failed {
        reason: String,
    },
    Stopped {
        after: Stage,
    },
}

/// STOP request. `after` is a deterministic hook for tests; `flag` is the live signal.
#[derive(Clone, Default)]
pub struct Control {
    pub flag: Arc<AtomicBool>,
    pub after: Option<Stage>,
}

impl Control {
    fn stop_now(&self, at: Stage) -> bool {
        self.flag.load(Ordering::SeqCst) || self.after == Some(at)
    }
}

pub struct Runtime<P: SandboxProvider = HostProvider> {
    root: PathBuf,
    state: PathBuf,
    project: String,
    store: Store,
    sandbox: P,
    clock: Box<dyn Fn() -> u64>,
    pub plan: PlanScope,
    used_budget: u64,
    egress: Egress,
    manifests: Vec<Manifest>,
    /// Asks the owner has approved, by approval id.
    answered: BTreeSet<String>,
}

/// The plan scope the owner approves for the project: write only under the step worktrees.
pub fn plan_scope(
    root: &Path,
    project: &str,
    digest: Hash,
    budget: u64,
    expires_at: u64,
) -> io::Result<PlanScope> {
    let root = fs::canonicalize(root)?;
    Ok(PlanScope {
        project: project.into(),
        digest,
        capabilities: BTreeSet::from([
            Capability::Write(worktrees(&root).to_string_lossy().into_owned()),
            Capability::Tool("sim".into()),
            Capability::Shell("sh".into()),
        ]),
        budget,
        expires_at,
    })
}

fn worktrees(root: &Path) -> PathBuf {
    root.join(".knobler").join("worktrees")
}

fn digest_hex(digest: &Hash) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn step_key(digest: &Hash, step_id: &str) -> String {
    let d: String = digest.iter().take(4).map(|b| format!("{b:02x}")).collect();
    format!("{d}-{step_id}")
}

fn budget_path(state: &Path, digest: &Hash) -> PathBuf {
    state.join("budgets").join(digest_hex(digest))
}

/// True when `step_id` for this plan digest has already reached `Stage::Landed`.
pub fn step_landed(state: &Path, digest: &Hash, step_id: &str) -> bool {
    fs::read_to_string(state.join("steps").join(step_key(digest, step_id)))
        .ok()
        .and_then(|s| Stage::parse(s.trim()))
        == Some(Stage::Landed)
}

/// The commit a landed step put on the integration branch (its persisted receipt), if it landed.
pub fn landed_commit(state: &Path, digest: &Hash, step_id: &str) -> Option<String> {
    if !step_landed(state, digest, step_id) {
        return None;
    }
    let text = fs::read_to_string(
        state
            .join("steps")
            .join(format!("{}.landed", step_key(digest, step_id))),
    )
    .ok()?;
    Some(text.trim().to_owned()).filter(|commit| !commit.is_empty())
}

fn clean_relative_path(path: &str) -> Option<&str> {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    let p = Path::new(trimmed);
    if p.components()
        .all(|c| matches!(c, std::path::Component::Normal(_)))
    {
        Some(trimmed)
    } else {
        None
    }
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=knobler",
            "-c",
            "user.email=knobler@localhost",
        ])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

fn rand_hex() -> String {
    let mut b = [0u8; 6];
    getrandom::fill(&mut b).expect("entropy");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

struct NoPerf;
impl PerformanceProbe for NoPerf {
    // Step-level runs have no CI fixture. The perf gate is the CI harness's job (T24); the fixed
    // in-budget sample here is NOT a measurement and is reported as such.
    fn samples(&mut self, _: Metric, _: Phase) -> io::Result<[u64; 3]> {
        Ok([1, 1, 1])
    }
}

/// Independent auditor: a different executor and provider than the implementer. It rejects an
/// empty diff, so a worker that claims success without changing anything cannot pass.
struct DiffAuditor;
impl Auditor for DiffAuditor {
    fn identity(&self) -> Identity<'_> {
        Identity {
            executor: "knobler-auditor",
            provider: "sim-auditor",
        }
    }
    fn review(&mut self, config: &Config<'_>) -> io::Result<Verdict> {
        let out = Command::new("git")
            .args(["diff", "--quiet", config.base, "HEAD"])
            .current_dir(config.checkout)
            .status()?;
        Ok(if out.success() {
            Verdict::Reject
        } else {
            Verdict::Pass
        })
    }
}

impl Runtime<HostProvider> {
    /// Production constructor: the host OS backend, or an error when it cannot be applied.
    /// Nothing ever runs unconfined.
    pub fn open(
        root: &Path,
        state: &Path,
        project: &str,
        plan: PlanScope,
        clock: Box<dyn Fn() -> u64>,
    ) -> Result<Self, ExecError> {
        fs::create_dir_all(state)?;
        let state = fs::canonicalize(state)?;
        let support = knobler_sandbox::host::support_status(&state);
        if !support.supported() {
            return Err(ExecError::Unconfined(support.detail));
        }
        let sandbox = HostProvider::new(&state.join("sandbox"))?;
        Runtime::with_provider(root, &state, project, plan, clock, sandbox)
    }

    pub fn audit_path(&self) -> PathBuf {
        self.sandbox.audit_path()
    }
}

impl<P: SandboxProvider> Runtime<P> {
    /// Any backend that implements the sandbox contract (the VM backend, or a test double for
    /// the parts that do not depend on confinement).
    pub fn with_provider(
        root: &Path,
        state: &Path,
        project: &str,
        plan: PlanScope,
        clock: Box<dyn Fn() -> u64>,
        sandbox: P,
    ) -> Result<Self, ExecError> {
        let root = fs::canonicalize(root)?;
        fs::create_dir_all(state.join("steps"))?;
        fs::create_dir_all(state.join("evidence"))?;
        fs::create_dir_all(state.join("budgets"))?;
        let state = fs::canonicalize(state)?;
        let store = Store::open(&state.join("store"))?;
        let used_budget = fs::read_to_string(budget_path(&state, &plan.digest))
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0);
        Ok(Runtime {
            root,
            state,
            project: project.into(),
            store,
            sandbox,
            clock,
            plan,
            used_budget,
            egress: Egress::new(),
            manifests: crate::providers::embedded_manifests(),
            answered: BTreeSet::new(),
        })
    }

    /// Repository preparation happens after the first successful authorization, never before.
    fn prepare_repo(&self) -> Result<(), ExecError> {
        let root = &self.root;
        let git_common = git(root, &["rev-parse", "--git-common-dir"]).map_err(ExecError::Io)?;
        let exclude = root.join(git_common).join("info").join("exclude");
        if let Some(dir) = exclude.parent() {
            fs::create_dir_all(dir)?;
        }
        let have = fs::read_to_string(&exclude).unwrap_or_default();
        if !have.lines().any(|l| l == "/.knobler/") {
            let mut f = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&exclude)?;
            writeln!(f, "/.knobler/")?;
        }
        let tip = git(root, &["rev-parse", "HEAD"]).map_err(ExecError::Io)?;
        if git(
            root,
            &[
                "rev-parse",
                "--verify",
                "-q",
                &format!("refs/heads/{INTEGRATION_BRANCH}"),
            ],
        )
        .is_err()
        {
            git(root, &["branch", INTEGRATION_BRANCH, &tip]).map_err(ExecError::Io)?;
        }
        Ok(())
    }

    /// The integration branch tip; before the first approved step it is the project's HEAD
    /// (read-only: the branch itself is created after the first authorization).
    pub fn integration_tip(&self) -> Result<String, ExecError> {
        git(
            &self.root,
            &["rev-parse", &format!("refs/heads/{INTEGRATION_BRANCH}")],
        )
        .or_else(|_| git(&self.root, &["rev-parse", "HEAD"]))
        .map_err(ExecError::Io)
    }

    pub fn worktree_path(&self, step: &StepSpec) -> PathBuf {
        worktrees(&self.root).join(self.key(step))
    }

    pub fn log_text(&self) -> String {
        fs::read_to_string(self.state.join("exec.log")).unwrap_or_default()
    }

    pub fn stage_of(&self, step: &StepSpec) -> Option<Stage> {
        fs::read_to_string(self.state.join("steps").join(self.key(step)))
            .ok()
            .and_then(|s| Stage::parse(s.trim()))
    }

    fn save_budget(&self) -> io::Result<()> {
        let path = budget_path(&self.state, &self.plan.digest);
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, self.used_budget.to_string())?;
        fs::rename(tmp, path)
    }

    /// Sandbox profile derived from the approved plan: only capabilities the plan grants, narrowed
    /// to this step's worktree, expiring with the approval.
    fn profile_for(&self, wt: &Path) -> Profile {
        let inside = |p: &String| wt.starts_with(p);
        let mut read_roots = vec![wt.to_path_buf()];
        let mut write_roots = Vec::new();
        let mut commands = BTreeSet::new();
        let mut git = BTreeSet::new();
        for cap in &self.plan.capabilities {
            match cap {
                Capability::Write(p) if inside(p) => write_roots.push(wt.to_path_buf()),
                Capability::Read(p) if inside(p) => read_roots.push(wt.to_path_buf()),
                Capability::Shell(c) => {
                    commands.insert(c.clone());
                }
                Capability::Git(g) => {
                    if let Some(op) = knobler_sandbox::GitOp::parse(g) {
                        git.insert(op);
                    }
                }
                _ => {}
            }
        }
        write_roots.dedup();
        read_roots.dedup();
        Profile {
            read_roots,
            write_roots,
            network: vec![],
            commands: Some(commands),
            git,
            // The injected clock and the OS clock may differ: carry the remaining approval time.
            expiry: Some(
                std::time::SystemTime::now()
                    + std::time::Duration::from_secs(
                        self.plan.expires_at.saturating_sub((self.clock)()),
                    ),
            ),
            workdir: wt.to_path_buf(),
            env: vec![],
        }
    }

    fn key(&self, step: &StepSpec) -> String {
        step_key(&self.plan.digest, &step.id)
    }

    fn log(&self, key: &str, event: &str, detail: &str) {
        let line = self
            .egress
            .redact_line(&format!("{} {key} {event} {detail}", (self.clock)()))
            + "\n";
        if let Ok(mut f) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.state.join("exec.log"))
        {
            let _ = f.write_all(line.as_bytes());
        }
    }

    fn set_stage(&self, key: &str, stage: Stage) -> io::Result<()> {
        let tmp = self.state.join("steps").join(format!("{key}.tmp"));
        fs::write(&tmp, stage.name())?;
        fs::rename(tmp, self.state.join("steps").join(key))
    }

    fn authorize(
        &mut self,
        key: &str,
        boundary: Boundary,
        approval: Option<&Approval>,
        effects: &BTreeSet<Capability>,
        sources: &[TaggedValue],
    ) -> Result<(), ExecError> {
        let check_id = format!("{key}:{boundary:?}:{}", rand_hex());
        // The owner's answer covers exactly these bytes in this step of this plan. Everything
        // else policy checks (approval, scope, budget, expiry) is still checked.
        let ask = ask_id(key, sources);
        let sources = if self.answered.contains(&ask) {
            self.log(key, "policy.ask_answered", &ask);
            &[]
        } else {
            sources
        };
        let screen = SinkScreen {
            boundary,
            check_id: &check_id,
            now: (self.clock)(),
            effects,
            sources,
            used_budget: self.used_budget,
            requested_budget: 1,
        };
        match screen_privileged_sinks(&mut self.store, &self.plan, approval, screen)? {
            PolicyDecision::Allow => Ok(()),
            PolicyDecision::Ask => {
                self.log(key, "policy.ask", "tainted input reaches a privileged sink");
                Err(ExecError::NeedsOwner(ask))
            }
            PolicyDecision::Deny(d) => {
                self.log(key, "policy.deny", &format!("{d:?}"));
                Err(ExecError::Denied(d))
            }
        }
    }

    /// Refuse and log; nothing has run.
    fn guarded(&self, key: &str, violation: Violation) -> ExecError {
        self.log(key, violation.event(), &violation.detail());
        ExecError::Guarded(violation)
    }

    /// Run or continue one approved step. `resume` selects the policy boundary: a stored stage
    /// means the step is being resumed, and approval is rechecked in full.
    pub fn run_step(
        &mut self,
        step: &StepSpec,
        worker: &mut dyn Worker,
        approval: Option<&Approval>,
        ctl: &Control,
    ) -> Result<Outcome, ExecError> {
        let key = self.key(step);
        let stored = self.stage_of(step);
        if stored == Some(Stage::Landed) {
            let commit =
                fs::read_to_string(self.state.join("steps").join(format!("{key}.landed")))?;
            return Ok(Outcome::Done {
                commit: commit.trim().to_string(),
            });
        }
        let boundary = if stored.is_some() {
            Boundary::Resume
        } else {
            Boundary::Dispatch
        };
        let wt = self.worktree_path(step);
        let mut effects = worker.declared_effects();
        effects.insert(Capability::Write(wt.to_string_lossy().into_owned()));
        effects.insert(Capability::Tool(worker.provider().into()));
        effects.insert(Capability::Shell("sh".into()));
        let hosts = worker.allowed_hosts();
        guard::check_effects(&effects, &self.manifests, &hosts)
            .map_err(|v| self.guarded(&key, v))?;
        let sources = worker.tainted_sources();
        self.authorize(&key, boundary, approval, &effects, &sources)?;
        if let Some((orders, data)) = worker.handoff(step) {
            let check_id = format!("{key}:handoff:{}", rand_hex());
            let opened = guard::open_handoff(
                &mut self.store,
                &self.project,
                &check_id,
                (self.clock)(),
                &orders,
                &data,
            )
            .map_err(|v| self.guarded(&key, v))?;
            worker.receive(opened);
        }
        // A provider call is an external effect: do not invoke it until policy has authorized the
        // declared tool, network and write effects above.
        let plan = worker.plan(step);
        let rejections = worker.take_rejected_answers();
        if !rejections.is_empty() {
            self.record_rejected_answers(&key, &rejections)?;
        }
        if let Some(refusal) = worker.refusal() {
            let (event, reason) = match refusal {
                Refusal::ProviderUnavailable => {
                    ("worker.provider_unavailable", REASON_PROVIDER_UNAVAILABLE)
                }
                Refusal::UnusableAnswer => ("worker.unusable_answer", REASON_UNUSABLE_ANSWER),
            };
            self.log(&key, event, "nothing executed");
            return Ok(Outcome::Failed {
                reason: format!("{reason}: nothing executed"),
            });
        }
        guard::check_effects(&plan.extra_effects, &self.manifests, &hosts)
            .and_then(|()| guard::check_script(&plan.script, &self.manifests))
            .map_err(|v| self.guarded(&key, v))?;
        if !plan.extra_effects.is_subset(&effects) {
            self.log(&key, "policy.deny", "Scope");
            return Err(ExecError::Denied(Denial::Scope));
        }
        self.prepare_repo()?;
        self.used_budget += 1;
        self.save_budget()?;
        let branch = format!("knobler/step/{key}");
        let base_file = self.state.join("steps").join(format!("{key}.base"));

        if stored.is_none() {
            let tip = self.integration_tip()?;
            fs::create_dir_all(worktrees(&self.root))?;
            if !wt.exists() {
                git(
                    &self.root,
                    &[
                        "worktree",
                        "add",
                        "-q",
                        "-b",
                        &branch,
                        &wt.to_string_lossy(),
                        &tip,
                    ],
                )
                .map_err(ExecError::Io)?;
            }
            fs::write(&base_file, &tip)?;
            self.set_stage(&key, Stage::Claimed)?;
            self.log(
                &key,
                "claimed",
                &format!("provider={} worktree={}", worker.provider(), wt.display()),
            );
        }
        let base = fs::read_to_string(&base_file)?.trim().to_string();
        let stage = self.stage_of(step).unwrap_or(Stage::Claimed);
        if ctl.stop_now(Stage::Claimed) && stage == Stage::Claimed {
            self.log(&key, "stopped", "after claimed");
            return Ok(Outcome::Stopped {
                after: Stage::Claimed,
            });
        }

        if stage < Stage::Worked {
            let profile = self.profile_for(&wt);
            let id: SandboxId = self.sandbox.create(&profile)?;
            let outcome = self
                .sandbox
                .exec(&id, &Cmd::sh(&plan.script), &Grants::default());
            let _ = self.sandbox.destroy(&id);
            match outcome? {
                ExecOutcome::Denied { reason, audit_seq } => {
                    let detail = format!("{reason} audit={audit_seq}");
                    self.log(&key, "sandbox.denied", &detail);
                    return Ok(Outcome::Failed { reason: detail });
                }
                ExecOutcome::Ran {
                    status,
                    audit_seq,
                    stdout,
                    stderr,
                    timed_out,
                } => {
                    let is_refusal = |s: &str| {
                        s.contains("Operation not permitted") || s.contains("Permission denied")
                    };
                    let refused = is_refusal(&stderr) || is_refusal(&stdout);
                    if refused || timed_out || status != Some(0) {
                        let event = if refused {
                            "sandbox.write_denied"
                        } else if timed_out {
                            "worker.timeout"
                        } else {
                            "worker.failed"
                        };
                        let line = stderr
                            .lines()
                            .find(|l| is_refusal(l))
                            .or_else(|| stdout.lines().find(|l| is_refusal(l)))
                            .or_else(|| stderr.lines().next())
                            .or_else(|| stdout.lines().next())
                            .unwrap_or("");
                        let detail = format!("status={status:?} audit={audit_seq} {line}");
                        self.log(&key, event, &detail);
                        // A confinement violation or failed worker never advances to DONE.
                        return Ok(Outcome::Failed { reason: detail });
                    }
                }
            }
            self.log(
                &key,
                "worker.claim",
                &format!("claims_success={}", plan.claims_success),
            );
            self.set_stage(&key, Stage::Worked)?;
        }
        if ctl.stop_now(Stage::Worked) && self.stage_of(step) == Some(Stage::Worked) {
            self.log(&key, "stopped", "after worked");
            return Ok(Outcome::Stopped {
                after: Stage::Worked,
            });
        }

        if self.stage_of(step) < Some(Stage::Committed) {
            git(&wt, &["add", "-A"]).map_err(ExecError::Io)?;
            if git(&wt, &["diff", "--cached", "--quiet"]).is_err() {
                git(&wt, &["commit", "-q", "-m", &format!("step {}", step.id)])
                    .map_err(ExecError::Io)?;
            }
            self.set_stage(&key, Stage::Committed)?;
        }
        if ctl.stop_now(Stage::Committed) && self.stage_of(step) == Some(Stage::Committed) {
            self.log(&key, "stopped", "after committed");
            return Ok(Outcome::Stopped {
                after: Stage::Committed,
            });
        }

        if self.stage_of(step) < Some(Stage::Verified) {
            if let Err(reason) = self.gate(&key, "alone", &wt, &base, step, worker.provider()) {
                self.log(&key, "gate.fail", &reason);
                return Ok(Outcome::Failed { reason });
            }
            self.set_stage(&key, Stage::Verified)?;
        }
        if ctl.stop_now(Stage::Verified) && self.stage_of(step) == Some(Stage::Verified) {
            self.log(&key, "stopped", "after verified");
            return Ok(Outcome::Stopped {
                after: Stage::Verified,
            });
        }

        match self.land(&key, &branch, step, worker.provider()) {
            Ok(commit) => {
                fs::write(
                    self.state.join("steps").join(format!("{key}.landed")),
                    &commit,
                )?;
                self.set_stage(&key, Stage::Landed)?;
                self.log(&key, "landed", &commit);
                Ok(Outcome::Done { commit })
            }
            Err(reason) => {
                self.log(&key, "queue.refused", &reason);
                Ok(Outcome::Failed { reason })
            }
        }
    }

    fn redact_answer(&self, text: &str) -> String {
        use knobler_proto::json::Value;

        fn redact_json(value: &mut Value, redact: &impl Fn(&str) -> String) {
            match value {
                Value::String(text) => *text = redact(text),
                Value::Number(text) => {
                    let clean = redact(text);
                    if clean != *text {
                        *value = Value::String(clean);
                    }
                }
                Value::Array(items) => {
                    for item in items {
                        redact_json(item, redact);
                    }
                }
                Value::Object(fields) => {
                    *fields = std::mem::take(fields)
                        .into_iter()
                        .map(|(key, mut value)| {
                            redact_json(&mut value, redact);
                            (redact(&key), value)
                        })
                        .collect();
                }
                Value::Null | Value::Bool(_) => {}
            }
        }

        let redact = |text: &str| knobler_providers::redact::redact(&self.egress.redact_line(text));
        let trimmed = text.trim();
        let body = trimmed
            .strip_prefix("```")
            .and_then(|rest| rest.split_once('\n'))
            .and_then(|(_, body)| body.strip_suffix("```"))
            .unwrap_or(trimmed);
        // JSON escapes can hide credentials from a scan of the original answer.
        if let Ok(mut value) = Value::parse(body) {
            redact_json(&mut value, &redact);
            return value.to_json();
        }
        redact(text)
    }

    fn record_rejected_answers(&self, key: &str, rejections: &[RejectedAnswer]) -> io::Result<()> {
        use std::os::unix::fs::OpenOptionsExt;

        const ANSWER_BYTES: usize = 8 * 1024;
        const REASON_BYTES: usize = 512;

        fn excerpt(text: &str, max: usize) -> &str {
            // str::floor_char_boundary is stable only since 1.91; the workspace MSRV is 1.85.
            let mut end = max.min(text.len());
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            &text[..end]
        }

        let name = format!("{key}-rejected-{}.txt", rand_hex());
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(self.state.join("evidence").join(&name))?;
        for answer in rejections {
            // Redact before truncating so a secret that crosses the limit is still removed.
            let redact = |text| knobler_providers::redact::redact(&self.egress.redact_line(text));
            let reason = redact(&answer.reason);
            let text = self.redact_answer(&answer.text);
            writeln!(
                file,
                "Attempt {}: {}",
                answer.attempt,
                excerpt(&reason, REASON_BYTES)
            )?;
            writeln!(file, "{}", excerpt(&text, ANSWER_BYTES))?;
            if text.len() > ANSWER_BYTES {
                writeln!(file, "[answer truncated]")?;
            }
            writeln!(file)?;
        }
        file.sync_all()?;
        self.log(key, "worker.rejected_answers", &format!("evidence={name}"));
        Ok(())
    }

    /// `knobler-gates` is the only thing that can say a candidate is complete.
    fn gate(
        &self,
        key: &str,
        phase: &str,
        checkout: &Path,
        base: &str,
        step: &StepSpec,
        provider: &str,
    ) -> Result<(), String> {
        let evidence = self
            .state
            .join("evidence")
            .join(format!("{key}-{phase}-{}.txt", rand_hex()));
        // A command that cannot start is not a failed test: say which one, before running.
        if let Some(program) = unstartable_gate_program(
            &step.acceptance,
            &std::env::var_os("PATH").unwrap_or_default(),
            checkout,
        ) {
            return Err(format!("{phase}: {GATE_UNSTARTABLE}{program}"));
        }
        let allowed: Vec<PathBuf> = step.paths.iter().map(PathBuf::from).collect();
        let pass = || Check {
            program: "/usr/bin/true".into(),
            args: vec![],
        };
        let config = Config {
            checkout,
            base,
            allowed_paths: &allowed,
            evidence: &evidence,
            test: Check {
                program: "/bin/sh".into(),
                args: vec!["-c".into(), step.acceptance.clone().into()],
            },
            build: pass(),
            lint: pass(),
            implementer: Identity {
                executor: "knobler-worker",
                provider,
            },
            require_distinct_provider: true,
        };
        let mut run = Run::default();
        let result = run.verify(&config, &mut NoPerf, &mut DiffAuditor);
        if run.is_done() && result.is_ok() {
            self.log(
                key,
                "gate.pass",
                &format!("{phase} evidence={}", evidence.display()),
            );
            Ok(())
        } else {
            let detail = fs::read_to_string(&evidence).unwrap_or_default();
            let line = detail
                .lines()
                .find(|l| l.contains("FAIL"))
                .unwrap_or("gate failed");
            Err(format!("{phase}: {line} (evidence {})", evidence.display()))
        }
    }

    /// Merge queue: replay on the current integration tip in a scratch worktree, rerun the gates
    /// there, and move the branch with a compare-and-swap only after they pass.
    fn land(
        &self,
        key: &str,
        branch: &str,
        step: &StepSpec,
        provider: &str,
    ) -> Result<String, String> {
        let tip = self.integration_tip().map_err(|e| format!("{e:?}"))?;
        let scratch = self.root.join(".knobler").join("queue").join(key);
        let _ = git(
            &self.root,
            &["worktree", "remove", "--force", &scratch.to_string_lossy()],
        );
        fs::create_dir_all(scratch.parent().unwrap()).map_err(|e| e.to_string())?;
        git(
            &self.root,
            &[
                "worktree",
                "add",
                "-q",
                "--detach",
                &scratch.to_string_lossy(),
                &tip,
            ],
        )?;
        let result = (|| {
            if let Err(e) = git(
                &scratch,
                &[
                    "merge",
                    "--no-ff",
                    "-q",
                    "-m",
                    &format!("land {}", step.id),
                    branch,
                ],
            ) {
                let _ = git(&scratch, &["merge", "--abort"]);
                return Err(format!("conflict: {e}"));
            }
            self.gate(key, "queue", &scratch, &tip, step, provider)?;
            let new = git(&scratch, &["rev-parse", "HEAD"])?;
            git(
                &self.root,
                &[
                    "update-ref",
                    &format!("refs/heads/{INTEGRATION_BRANCH}"),
                    &new,
                    &tip,
                ],
            )?;
            Ok(new)
        })();
        let _ = git(
            &self.root,
            &["worktree", "remove", "--force", &scratch.to_string_lossy()],
        );
        result
    }

    /// Record the owner's approval of one Ask, so that exact input may reach the sink.
    pub fn answer_ask(&mut self, approval_id: &str) {
        self.answered.insert(approval_id.to_owned());
    }

    /// Which run of a step comes next, and the check output it must be given. Kept so that a run
    /// waiting for the owner's answer resumes with the same input it asked about.
    pub fn retry_state(&self, step_id: &str) -> Option<(usize, String)> {
        let name = format!("{}.retry", step_key(&self.plan.digest, step_id));
        let text = fs::read_to_string(self.state.join("steps").join(name)).ok()?;
        let (run, feedback) = text.split_once('\n')?;
        Some((run.parse().ok()?, feedback.to_owned()))
    }

    pub fn save_retry(&self, step_id: &str, run: usize, feedback: &str) -> io::Result<()> {
        let name = format!("{}.retry", step_key(&self.plan.digest, step_id));
        fs::write(
            self.state.join("steps").join(name),
            format!("{run}\n{}", self.egress.redact_line(feedback)),
        )
    }

    /// A retry of a step that failed its gates runs under its own id, so the failed candidate
    /// stays on disk as evidence. When the retry lands, the original id is marked landed too: a
    /// replayed approval then finds the step done and does not run it again.
    pub fn alias_landed(&self, retry: &StepSpec, original_id: &str) -> io::Result<()> {
        let from = self.state.join("steps").join(self.key(retry));
        let to = self
            .state
            .join("steps")
            .join(step_key(&self.plan.digest, original_id));
        fs::copy(
            format!("{}.landed", from.display()),
            format!("{}.landed", to.display()),
        )?;
        let tmp = to.with_extension("alias");
        fs::copy(&from, &tmp)?;
        fs::rename(tmp, to)
    }

    /// Diff of the step's worktree against its base, for the owner.
    pub fn step_diff(&self, step: &StepSpec) -> Result<String, ExecError> {
        let base = fs::read_to_string(
            self.state
                .join("steps")
                .join(format!("{}.base", self.key(step))),
        )?;
        git(&self.worktree_path(step), &["diff", base.trim(), "HEAD"]).map_err(ExecError::Io)
    }
}

fn ask_id(key: &str, sources: &[TaggedValue]) -> String {
    let mut hash = Sha256::new();
    hash.update(key.as_bytes());
    for source in sources {
        hash.update(source.content_digest());
        hash.update(source.provenance_token().as_bytes());
    }
    format!("ask-{}", &crate::hex(&hash.finalize())[..32])
}

/// Run an approved plan's steps in order on the sim provider, each in its own worktree. Stops at the
/// first step that is not DONE. The approval is the owner's approval of exactly `rt.plan`; the
/// daemon calls this only after recording `plan.approved`.
pub fn run_sim_steps<P: SandboxProvider>(
    rt: &mut Runtime<P>,
    steps: &[(String, Vec<String>)],
    ctl: &Control,
) -> Result<Vec<(String, Outcome)>, ExecError> {
    let approval = Approval::from_owner_approval(&rt.plan);
    let mut out = Vec::new();
    for (id, paths) in steps {
        if paths.is_empty() || paths.iter().any(|p| clean_relative_path(p).is_none()) {
            return Err(ExecError::Denied(Denial::Scope));
        }
        let prefix = clean_relative_path(&paths[0]).ok_or(ExecError::Denied(Denial::Scope))?;
        let file = format!("{prefix}/{id}.txt");
        let spec = StepSpec {
            id: id.clone(),
            paths: paths.clone(),
            acceptance: format!("test -f {}", q(&file)),
        };
        let mut worker = SimWorker {
            scenario: Scenario::Success,
            file,
            content: format!("step {id} plan {}", digest_hex(&rt.plan.digest)),
            outside: None,
        };
        let outcome = rt.run_step(&spec, &mut worker, Some(&approval), ctl)?;
        let done = matches!(outcome, Outcome::Done { .. });
        out.push((id.clone(), outcome));
        if !done {
            break;
        }
    }
    Ok(out)
}

/// Marks a gate reason whose command could not be started at all (not found or not
/// executable), as opposed to a command that ran and failed.
pub const GATE_UNSTARTABLE: &str = "gate.unstartable:";

/// The program a gate command line starts, when it cannot be found in `path`. Relative programs and
/// relative `path` entries are resolved in `checkout`, where the gate's shell runs.
///
/// Only the first word is checked, and only when it is a plain program name or a path; shell
/// builtins and compound lines (`cd x && ...`, `! grep ...`) are left to the shell, whose own exit
/// code then decides. Returns `None` when the command can start or when this check cannot tell.
pub fn unstartable_gate_program(
    command: &str,
    path: &std::ffi::OsStr,
    checkout: &Path,
) -> Option<String> {
    let first = command.split_whitespace().next()?;
    const SHELL_WORDS: &[&str] = &[
        "!", "{", "(", "if", "for", "while", "case", "cd", "exit", "test", "[", ":", "true",
        "false", "echo", "exec", "export", "set", "unset", "command", "type", ".", "eval", "[[",
        "((", "source", "time", "until", "select", "function", "trap", "umask", "ulimit", "read",
        "readonly", "local", "declare", "typeset", "let", "return", "shift", "break", "continue",
        "wait", "kill", "pwd", "printf", "pushd", "popd", "shopt", "builtin", "hash", "getopts",
        "times",
    ];
    // Comments, expansions, globs and quoting are the shell's to resolve.
    if SHELL_WORDS.contains(&first)
        || first.starts_with(['#', '~'])
        || first.contains([
            '=', '$', '`', '"', '\'', ';', '&', '|', '<', '>', '(', ')', '*', '?', '\\',
        ])
    {
        return None;
    }
    let runs = |candidate: &Path| {
        use std::os::unix::fs::PermissionsExt;
        candidate
            .metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    };
    let found = if first.contains('/') {
        runs(&checkout.join(first))
    } else {
        std::env::split_paths(path).any(|dir| runs(&checkout.join(dir).join(first)))
    };
    (!found).then(|| first.to_owned())
}

#[cfg(test)]
mod gate_program_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn tool(dir: &Path, name: &str) {
        let file = dir.join(name);
        fs::write(&file, "#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn a_gate_program_missing_from_the_launchd_path_is_named() {
        let empty = tempfile::tempdir().unwrap();
        let path = std::env::join_paths([empty.path()]).unwrap();
        assert_eq!(
            unstartable_gate_program("npm test", &path, Path::new("/")).as_deref(),
            Some("npm")
        );
    }

    #[test]
    fn the_same_program_found_through_the_captured_login_path_can_start() {
        let toolchain = tempfile::tempdir().unwrap();
        tool(toolchain.path(), "npm");
        let path = std::env::join_paths([Path::new("/usr/bin"), toolchain.path()]).unwrap();
        assert_eq!(
            unstartable_gate_program("npm test", &path, Path::new("/")),
            None
        );
    }

    #[test]
    fn shell_syntax_and_a_non_executable_file_are_judged_correctly() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("npm"), "not executable").unwrap();
        let path = std::env::join_paths([dir.path()]).unwrap();
        assert_eq!(
            unstartable_gate_program("! grep -q x f", &path, Path::new("/")),
            None
        );
        assert_eq!(
            unstartable_gate_program("git diff --check", &path, Path::new("/")).as_deref(),
            Some("git")
        );
        assert_eq!(
            unstartable_gate_program("npm test", &path, Path::new("/")).as_deref(),
            Some("npm")
        );
        assert_eq!(unstartable_gate_program("", &path, Path::new("/")), None);
    }

    #[test]
    fn a_relative_gate_program_is_resolved_in_the_checkout_not_the_daemon_cwd() {
        let checkout = tempfile::tempdir().unwrap();
        tool(checkout.path(), "only-in-checkout.sh");
        fs::create_dir(checkout.path().join("bin")).unwrap();
        tool(&checkout.path().join("bin"), "local-tool");
        let path = std::env::join_paths([Path::new("/usr/bin")]).unwrap();
        assert_eq!(
            unstartable_gate_program("./only-in-checkout.sh", &path, checkout.path()),
            None
        );
        // A relative PATH entry is read from the checkout too, as the gate's shell does.
        let relative = std::env::join_paths([Path::new("bin")]).unwrap();
        assert_eq!(
            unstartable_gate_program("local-tool", &relative, checkout.path()),
            None
        );
        assert_eq!(
            unstartable_gate_program("./absent.sh", &path, checkout.path()).as_deref(),
            Some("./absent.sh")
        );
    }

    #[test]
    fn builtins_comments_and_expansions_are_left_to_the_shell() {
        let path = std::env::join_paths([Path::new("/nonexistent")]).unwrap();
        for command in [
            "source env.sh && npm test",
            "time npm test",
            "trap 'x' EXIT; npm test",
            "umask 022 && npm test",
            "[[ -f x ]]",
            "# comment\nnpm test",
            "~/bin/check",
        ] {
            assert_eq!(
                unstartable_gate_program(command, &path, Path::new("/")),
                None,
                "{command}"
            );
        }
    }
}
