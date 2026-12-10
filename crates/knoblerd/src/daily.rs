//! Daily-use slice: a project bound to a real Git repository (`knobler-projects`), a Hebrew
//! goal turned into a proposed plan revision (`knobler-manager`), and dispatch after approval
//! through the intent-before-effect outbox (`knobler-engine`).
//!
//! Nothing here writes to the repository: validation and inspection are read-only
//! (`git --no-optional-locks`), the manager holds no filesystem handle, and dispatch effects
//! go to the provider, not the work tree.

use std::{
    fs,
    path::{Path, PathBuf},
};

use knobler_engine::{
    Command as EngineCommand, Effect, Gate, Id, Input, Limits, Plan as EnginePlan,
    Step as EngineStep,
    outbox::{Delivery, External, Observation, Outbox, OutboxError},
};
use knobler_manager::{
    intake::Goal,
    manager::Manager,
    models::{Family, Selection},
    plan::{Acceptance, PlanDraft},
    sim::{Planner, SimCritic, SimPlanner},
};
use knobler_projects::{
    git,
    multirepo::{self, MultiRepoProject, RepoMember},
};
use knobler_proto::{Object, Value, Wire};
use knobler_store::Store;
use sha2::{Digest, Sha256};

#[derive(Debug)]
pub enum DailyError {
    /// The request is malformed or the root is not a usable Git repository.
    Invalid(String),
    /// Storage or outbox failure; no effect was performed that is not recorded.
    Unavailable(String),
}

impl From<OutboxError> for DailyError {
    fn from(error: OutboxError) -> Self {
        Self::Unavailable(error.to_string())
    }
}

pub struct Bound {
    pub root: PathBuf,
    pub head: Option<String>,
    pub branch: Option<String>,
    pub dirty: bool,
    /// Another registered project with the same root commit or remote.
    pub duplicate_of: Option<String>,
}

/// Read-only validation of a project root: absolute, an existing work tree top level.
pub fn inspect_root(
    raw: &str,
    store: &Store,
    project: &str,
) -> Result<(Bound, git::GitRepoSnapshot), DailyError> {
    let path = Path::new(raw);
    if !path.is_absolute() {
        return Err(DailyError::Invalid("root must be absolute".into()));
    }
    let root =
        fs::canonicalize(path).map_err(|_| DailyError::Invalid("root does not exist".into()))?;
    let snapshot = git::inspect_repo(&root)
        .map_err(|_| DailyError::Invalid("root is not a Git repository".into()))?;
    if snapshot.path != root || !root.join(".git").exists() {
        return Err(DailyError::Invalid(
            "root must be the repository top level".into(),
        ));
    }
    let mut duplicate_of = None;
    for other in
        multirepo::list_projects(store).map_err(|e| DailyError::Unavailable(e.to_string()))?
    {
        if other.project_id == project {
            continue;
        }
        for member in other.repos.values() {
            if let Ok(theirs) = git::inspect_repo(&member.path) {
                let same_root = !snapshot.root_commits.is_empty()
                    && !snapshot.root_commits.is_disjoint(&theirs.root_commits);
                let same_remote = !snapshot
                    .normalized_remotes
                    .is_disjoint(&theirs.normalized_remotes);
                if same_root || same_remote {
                    duplicate_of = Some(other.project_id.clone());
                }
            }
        }
    }
    let bound = Bound {
        root,
        head: snapshot.head_commit.clone(),
        branch: snapshot.head_branch.clone(),
        dirty: snapshot.dirty,
        duplicate_of,
    };
    Ok((bound, snapshot))
}

/// Registers the repository as the project's single member through `knobler-projects`.
pub fn register(
    store: &mut Store,
    project: &str,
    name: &str,
    bound: &Bound,
    op_id: &str,
    at: &str,
) -> Result<(), DailyError> {
    let member = RepoMember {
        alias: "main".into(),
        path: bound.root.clone(),
        default_branch: bound.branch.clone().unwrap_or_else(|| "main".into()),
    };
    let record = MultiRepoProject::new(project, name, bound.root.clone(), vec![member])
        .map_err(|e| DailyError::Invalid(e.to_string()))?;
    multirepo::register_project(store, record, &format!("{op_id}:manifest"), at)
        .map_err(|e| DailyError::Unavailable(e.to_string()))?;
    Ok(())
}

pub struct Proposed {
    pub digest: String,
    pub presentation: String,
    pub payload: Object,
}

/// The owner's real adapter and the part of the project it is asked to change.
pub struct Target {
    pub executor: String,
    /// Top-level project entries the step may write. Empty when no project root is known.
    pub paths: Vec<String>,
    /// The command the gate runs, shown to the owner as the step's acceptance.
    pub acceptance: String,
    /// True when the adapter talks to a non-loopback endpoint.
    pub network: bool,
}

/// The deterministic planner, narrowed for a real adapter: one step carrying the whole goal,
/// bounded by the project's own paths and checked by the project's own command.
struct ProjectPlanner<'a> {
    inner: SimPlanner,
    target: Option<&'a Target>,
}

impl Planner for ProjectPlanner<'_> {
    fn family(&self) -> Family {
        self.inner.family()
    }

    fn draft(&self, goal: &Goal, feedback: &[String]) -> PlanDraft {
        let mut draft = self.inner.draft(goal, feedback);
        let Some(target) = self.target else {
            return draft;
        };
        draft.boundary.network = target.network;
        if target.paths.is_empty() {
            return draft;
        }
        draft.boundary.write_paths = target.paths.clone();
        draft.steps.truncate(1);
        if let Some(step) = draft.steps.first_mut() {
            step.title = goal.text.clone();
            step.paths = target.paths.clone();
            step.acceptance = Acceptance::Command(target.acceptance.clone());
        }
        draft
    }
}

/// Hebrew goal -> critiqued plan revision shown to the owner. Pure: no filesystem access.
/// `entity_rev` is the plan entity's current revision (0 for a new plan): the manager is
/// advanced until its revision equals the revision the entity will have after this event, so
/// the owner reads the same number the store and the approval use.
pub fn propose(
    goal: &str,
    entity_rev: u64,
    target: Option<&Target>,
) -> Result<Proposed, DailyError> {
    let wanted = u32::try_from(entity_rev.saturating_add(1))
        .ok()
        .filter(|t| *t <= 64)
        .ok_or_else(|| DailyError::Invalid("plan revision out of range".into()))?;
    let selection = Selection {
        adapter: "sim".into(),
        model: None,
        family: Family::of_vendor("sim-planner"),
        executor: target.map_or_else(|| "sim".into(), |t| t.executor.clone()),
    };
    let mut manager = Manager::new(
        selection,
        ProjectPlanner {
            inner: SimPlanner::new("sim-planner-b"),
            target,
        },
        SimCritic::new("sim-critic"),
    )
    .map_err(|e| DailyError::Invalid(format!("{e:?}")))?;
    let digest = loop {
        let proposal = manager
            .propose(goal)
            .map_err(|e| DailyError::Invalid(format!("{e:?}")))?;
        if proposal.plan.revision >= wanted {
            break proposal.digest.clone();
        }
    };
    let presentation = manager
        .present()
        .map_err(|e| DailyError::Invalid(format!("{e:?}")))?;
    let proposal = manager
        .current()
        .ok_or_else(|| DailyError::Invalid("no proposal".into()))?;
    let mut steps = Vec::new();
    for step in &proposal.plan.steps {
        let mut object = Object::new();
        object.insert("id".into(), step.id.clone().encode());
        object.insert("title".into(), step.title.clone().encode());
        object.insert(
            "depends_on".into(),
            Value::Array(step.depends_on.iter().map(|d| d.clone().encode()).collect()),
        );
        object.insert(
            "paths".into(),
            Value::Array(step.paths.iter().map(|p| p.clone().encode()).collect()),
        );
        steps.push(Value::Object(object));
    }
    let mut payload = Object::new();
    payload.insert("goal".into(), proposal.plan.goal.clone().encode());
    payload.insert("digest".into(), digest.clone().encode());
    payload.insert("plan_digest".into(), digest.clone().encode());
    payload.insert("text".into(), presentation.clone().encode());
    let strings =
        |items: Vec<String>| Value::Array(items.into_iter().map(|s| s.encode()).collect());
    let mut paths: Vec<String> = Vec::new();
    let mut specialists: Vec<String> = Vec::new();
    let mut evidence: Vec<String> = Vec::new();
    let mut dependencies = Object::new();
    for step in &proposal.plan.steps {
        for path in &step.paths {
            if !paths.contains(path) {
                paths.push(path.clone());
            }
        }
        if !specialists.contains(&step.specialist) {
            specialists.push(step.specialist.clone());
        }
        if !evidence.contains(&step.evidence) {
            evidence.push(step.evidence.clone());
        }
        dependencies.insert(step.id.clone(), strings(step.depends_on.clone()));
    }
    payload.insert("paths".into(), strings(paths));
    payload.insert("specialists".into(), strings(specialists));
    payload.insert("expected_evidence".into(), strings(evidence));
    payload.insert("dependencies".into(), Value::Object(dependencies));
    payload.insert(
        "budget_usd".into(),
        u64::from(proposal.plan.budget.usd_cents / 100).encode(),
    );
    payload.insert(
        "manager_revision".into(),
        u64::from(proposal.plan.revision).encode(),
    );
    payload.insert("executor".into(), proposal.plan.executor.clone().encode());
    payload.insert("presentation".into(), presentation.clone().encode());
    payload.insert("steps".into(), Value::Array(steps));
    payload.insert(
        "max_minutes".into(),
        u64::from(proposal.plan.budget.max_minutes).encode(),
    );
    Ok(Proposed {
        digest,
        presentation,
        payload,
    })
}

pub struct Dispatched {
    pub intents: Vec<(u64, String)>,
    pub outcome_unknown: Vec<u64>,
    pub performed: usize,
}

pub fn engine_limits() -> Limits {
    Limits {
        parallel: 4,
        projects: 64,
        steps_per_project: 256,
        lease_seconds: 300,
    }
}

fn project_id(project: &str) -> Id {
    let digest = Sha256::digest(project.as_bytes());
    u64::from_be_bytes(digest[..8].try_into().expect("8 bytes")) >> 1
}

fn engine_plan(payload: &Object, step_ids: &mut Vec<String>) -> Result<EnginePlan, DailyError> {
    let Some(Value::Array(steps)) = payload.get("steps") else {
        return Err(DailyError::Invalid("plan has no steps".into()));
    };
    let mut parsed = Vec::new();
    for step in steps {
        let object = step
            .as_object()
            .map_err(|_| DailyError::Invalid("step".into()))?;
        let id = object
            .get("id")
            .and_then(|v| String::decode(v).ok())
            .ok_or_else(|| DailyError::Invalid("step id".into()))?;
        let deps = match object.get("depends_on") {
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(|v| String::decode(v).ok())
                .collect(),
            _ => Vec::new(),
        };
        parsed.push((id, deps));
    }
    step_ids.extend(parsed.iter().map(|(id, _)| id.clone()));
    let index = |name: &str| {
        parsed
            .iter()
            .position(|(id, _)| id == name)
            .map(|i| i as Id + 1)
    };
    let mut out = Vec::new();
    for (i, (_, deps)) in parsed.iter().enumerate() {
        let mut depends_on = Vec::new();
        for dep in deps {
            depends_on
                .push(index(dep).ok_or_else(|| DailyError::Invalid("unknown dependency".into()))?);
        }
        out.push(EngineStep {
            id: i as Id + 1,
            depends_on,
            gate: Gate::Ready,
        });
    }
    let minutes = payload
        .get("max_minutes")
        .and_then(|v| u64::decode(v).ok())
        .unwrap_or(60);
    Ok(EnginePlan {
        steps: out,
        seconds: minutes * 60,
        turns: 1000,
        loops: 100,
        failures: 3,
    })
}

/// Dispatch an approved plan. Every external effect is journaled as an intent first;
/// `perform` runs only after the durable hand-off (`begin`) and receives the outbox so a
/// test can observe that the intent is already stored. A failing `perform` leaves the intent
/// in flight; the next open reconciles it as `outcome_unknown`, never as a second start.
pub fn dispatch<F>(
    engine_root: &Path,
    project: &str,
    plan_key: &str,
    plan: &Object,
    now: u64,
    mut perform: F,
) -> Result<Dispatched, DailyError>
where
    F: FnMut(&Outbox, &Delivery) -> Result<String, String>,
{
    fs::create_dir_all(engine_root).map_err(|e| DailyError::Unavailable(e.to_string()))?;
    // Restart: whatever the provider cannot vouch for pauses; it is never silently resent.
    let (mut outbox, recovery) =
        Outbox::open(engine_root, engine_limits(), |_| Observation::Unknown)?;
    let mut performed = 0;
    let mut run = |outbox: &mut Outbox, deliveries: Vec<Delivery>| -> Result<(), DailyError> {
        for delivery in deliveries {
            outbox.begin(delivery.id)?;
            if let Ok(receipt) = perform(outbox, &delivery) {
                outbox.finish(delivery.id, &receipt)?;
                performed += 1;
            }
        }
        Ok(())
    };
    run(&mut outbox, recovery.deliver)?;
    // One engine entry per approved plan revision, never per project: a second plan on the
    // same project must reach the outbox too.
    let id = project_id(&format!("{project}\u{0}{plan_key}"));
    let time = now.max(outbox.state().now());
    if !outbox.state().projects().any(|p| p == id) {
        let mut ids = Vec::new();
        let engine = engine_plan(plan, &mut ids)?;
        let budget = engine.steps.len() + 1;
        outbox.apply(Input {
            now: time,
            command: EngineCommand::Add {
                project: id,
                plan: engine,
            },
        })?;
        for round in 0..budget {
            let mut entropy = [0u8; 8];
            getrandom::fill(&mut entropy).map_err(|e| DailyError::Unavailable(e.to_string()))?;
            let applied = outbox.apply(Input {
                now: time,
                command: EngineCommand::Dispatch {
                    worker: round as u64 + 1,
                    entropy: u64::from_le_bytes(entropy),
                },
            })?;
            let started = applied
                .effects
                .iter()
                .any(|e| matches!(e, Effect::Start { .. }));
            run(&mut outbox, applied.deliver)?;
            if applied.paused.is_some() || !started {
                break;
            }
        }
    }
    Ok(Dispatched {
        intents: outbox
            .intents()
            .map(|i| (i.id, i.phase.as_str().to_string()))
            .collect(),
        outcome_unknown: outbox.outcome_unknown(),
        performed,
    })
}

pub fn is_start(delivery: &Delivery) -> bool {
    matches!(delivery.effect, External::Start { .. })
}
