//! Making a change, gating it, and the Hebrew approval text.
//!
//! The fixer, the performance probe and the auditor are supplied by the
//! caller. This module has no built-in stand-in for any of them: without them a
//! proposal is filed as not yet gated. Technical values inserted into Hebrew
//! are wrapped in directional isolates.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

use knobler_gates::{Auditor, Config, Identity, Metric, PerformanceProbe, Phase, Run, Verdict};
use sha2::{Digest, Sha256};

use crate::compound::{HebrewProposalSummary, LRI, PDI, contains_bidi_control};

use super::exec::RunLimits;
use super::gittool;
use super::types::{RoutineError, RoutineKind, hex};

const PATCH_LIMIT: usize = 200_000;

/// Replays `$2` through `$1`; only a clean exit continues to the project tests.
const REPLAY: &str = r#"/bin/sh "$1" "$2" >/dev/null 2>&1 || exit 1
shift 2
exec "$@""#;

/// What a worker costs. Only `Free` may run in a routine.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Billing {
    Free,
    Metered,
    Unknown,
}

/// The crash a requested change must stop.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CrashContext {
    pub program: String,
    pub input: String,
    pub signature: String,
}

/// One change a routine wants made inside a fresh worktree.
#[derive(Clone, Debug)]
pub struct FixRequest {
    pub routine: RoutineKind,
    pub checkout: PathBuf,
    pub commit: String,
    pub summary: String,
    /// What the routine observed and suggests. Not a patch.
    pub note: String,
    pub crash: Option<CrashContext>,
    /// A repository-relative file and the content the analysis suggests.
    pub suggested: Option<(String, String)>,
}

/// Edits the checkout to satisfy a request. It must not commit.
pub trait Fixer {
    fn executor(&self) -> &str;
    fn provider(&self) -> &str;
    fn billing(&self) -> Billing;
    fn fix(&mut self, request: &FixRequest) -> io::Result<()>;
}

/// The project's own commands. Each is a program followed by its arguments.
#[derive(Clone, Debug)]
pub struct GateSpec {
    pub test: Vec<OsString>,
    pub build: Vec<OsString>,
    pub lint: Vec<OsString>,
    /// Repository-relative prefixes a change may touch.
    pub allowed_paths: Vec<PathBuf>,
}

/// Everything needed to produce and verify a change.
pub struct ChangeTools<'a> {
    pub fixer: &'a mut dyn Fixer,
    pub performance: &'a mut dyn PerformanceProbe,
    pub auditor: &'a mut dyn Auditor,
    pub auditor_billing: Billing,
    pub spec: GateSpec,
}

/// What the caller lends to one tick.
#[derive(Default)]
pub struct Toolbox<'a> {
    pub change: Option<ChangeTools<'a>>,
    pub limits: RunLimits,
}

impl Toolbox<'_> {
    /// Find and report only. Proposals are filed as not yet gated.
    pub fn observe_only() -> Self {
        Self::default()
    }

    pub(crate) fn check_billing(&self) -> Result<(), RoutineError> {
        match &self.change {
            Some(tools)
                if tools.fixer.billing() != Billing::Free
                    || tools.auditor_billing != Billing::Free =>
            {
                Err(RoutineError::SpendBlocked)
            }
            _ => Ok(()),
        }
    }
}

struct Probe<'a>(&'a mut dyn PerformanceProbe);

impl PerformanceProbe for Probe<'_> {
    fn samples(&mut self, metric: Metric, phase: Phase) -> io::Result<[u64; 3]> {
        self.0.samples(metric, phase)
    }
}

struct Audit<'a>(&'a mut dyn Auditor);

impl Auditor for Audit<'_> {
    fn identity(&self) -> Identity<'_> {
        self.0.identity()
    }

    fn review(&mut self, config: &Config<'_>) -> io::Result<Verdict> {
        self.0.review(config)
    }
}

/// A change that passed `knobler-gates`.
#[derive(Clone, Debug)]
pub struct Verified {
    pub paths: Vec<String>,
    pub patch: String,
    pub worktree: PathBuf,
    pub evidence: PathBuf,
    pub digest: String,
}

/// Apply the fixer in a fresh worktree at `request.commit` and gate the result.
///
/// `GateFailed` means the candidate was rejected; its worktree is discarded and
/// the gate log stays.
pub fn make_and_gate(
    tools: &mut ChangeTools<'_>,
    limits: &RunLimits,
    repo: &Path,
    work_root: &Path,
    mut request: FixRequest,
    expected_source: &[(String, String)],
) -> Result<Verified, RoutineError> {
    let worktree = gittool::fresh_worktree(repo, work_root, "fix", &request.commit)?;
    request.checkout = worktree.clone();
    let result = verify_in(tools, limits, &request, expected_source);
    if result.is_err() {
        gittool::discard_worktree(repo, &worktree)?;
    }
    result
}

fn verify_in(
    tools: &mut ChangeTools<'_>,
    limits: &RunLimits,
    request: &FixRequest,
    expected_source: &[(String, String)],
) -> Result<Verified, RoutineError> {
    let rejected = |detail: &str| RoutineError::GateFailed(detail.to_owned());
    let spec = &tools.spec;
    if spec.test.is_empty() || spec.build.is_empty() || spec.lint.is_empty() {
        return Err(rejected("test, build and lint commands are all required"));
    }
    let checkout = request.checkout.as_path();
    for (path, content) in expected_source {
        if std::fs::read_to_string(checkout.join(path)).ok().as_ref() != Some(content) {
            return Err(rejected("the analyzed source differs from the commit"));
        }
    }
    tools
        .fixer
        .fix(request)
        .map_err(|error| RoutineError::GateFailed(format!("fixer failed: {error}")))?;
    if gittool::head(checkout)? != request.commit {
        return Err(rejected("the fixer must not commit"));
    }
    let (paths, patch) = gittool::staged_patch(checkout, &request.commit)?;
    if paths.is_empty() {
        return Err(rejected("the fixer changed nothing"));
    }
    if patch.len() > PATCH_LIMIT || contains_bidi_control(&patch) {
        return Err(rejected(
            "patch is too large or has a bidirectional control",
        ));
    }
    let test = match &request.crash {
        Some(crash) => {
            let mut command: Vec<OsString> = vec![
                "/bin/sh".into(),
                "-c".into(),
                REPLAY.into(),
                "knobler-replay".into(),
                crash.program.clone().into(),
                crash.input.clone().into(),
            ];
            command.extend(spec.test.iter().cloned());
            command
        }
        None => spec.test.clone(),
    };
    let mut evidence = checkout.as_os_str().to_owned();
    evidence.push(".gate.txt");
    let evidence = PathBuf::from(evidence);
    let config = Config {
        checkout,
        base: &request.commit,
        allowed_paths: &spec.allowed_paths,
        evidence: &evidence,
        test: limits.gate_check(&test),
        build: limits.gate_check(&spec.build),
        lint: limits.gate_check(&spec.lint),
        implementer: Identity {
            executor: tools.fixer.executor(),
            provider: tools.fixer.provider(),
        },
        require_distinct_provider: true,
    };
    let mut run = Run::default();
    // A log left by an earlier attempt at the same path is never reused:
    // `verify` creates the file and fails when it already exists.
    run.verify(
        &config,
        &mut Probe(&mut *tools.performance),
        &mut Audit(&mut *tools.auditor),
    )
    .map_err(|error| RoutineError::GateFailed(error.to_string()))?;
    if !run.is_done() {
        return Err(rejected("gates did not mark the run done"));
    }
    if gittool::staged_patch(checkout, &request.commit)?.1 != patch {
        return Err(rejected("the candidate changed while it was verified"));
    }
    let digest = file_digest(&evidence)?;
    Ok(Verified {
        paths,
        patch,
        worktree: checkout.to_path_buf(),
        evidence,
        digest,
    })
}

fn file_digest(path: &Path) -> Result<String, RoutineError> {
    let bytes = std::fs::read(path)?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    Ok(format!("sha256:{}", hex(&hasher.finalize())))
}

enum Piece<'a> {
    He(&'a str),
    Tech(&'a str),
}

fn render(parts: &[Piece<'_>]) -> String {
    let mut out = String::new();
    for part in parts {
        match part {
            Piece::He(text) => out.push_str(text),
            Piece::Tech(text) => {
                out.push(LRI);
                out.extend(
                    text.chars()
                        .filter(|ch| !contains_bidi_control(ch.encode_utf8(&mut [0; 4]))),
                );
                out.push(PDI);
            }
        }
    }
    out
}

const GATED_HE: &str = "השערים (gates) עברו על עץ עבודה נפרד: בדיקות, בנייה, lint, היקף השינוי, ביצועים ומבקר נפרד. ההוצאה היא ";
const UNGATED_HE: &str =
    "ההצעה עדיין לא עברה שערים (gates) ואין להחיל אותה לפני שתעבור. ההוצאה היא ";

fn checked(gated: bool) -> String {
    render(&[
        Piece::He(if gated { GATED_HE } else { UNGATED_HE }),
        Piece::Tech("0 USD"),
        Piece::He("."),
    ])
}

/// Long inputs are shortened for reading; the report keeps every byte.
fn shown(input: &str) -> String {
    if input.chars().count() <= 40 {
        return input.to_owned();
    }
    let head: String = input.chars().take(40).collect();
    format!("{head}… ({} bytes)", input.len())
}

pub fn hebrew_crash(
    crash: &CrashContext,
    commit: &str,
    build_id: &str,
    exit_code: i32,
    gated: bool,
) -> HebrewProposalSummary {
    let exit_code = exit_code.to_string();
    let input = shown(&crash.input);
    let proposed = if gated {
        "התיקון המצורף מונע את הקריסה בקובץ "
    } else {
        "יש לתקן את הקריסה בקובץ "
    };
    HebrewProposalSummary {
        title: render(&[Piece::He("הצעת תיקון לקריסה (crash)")]),
        what_failed: render(&[
            Piece::He("נמצאה קריסה (crash) עם חתימה "),
            Piece::Tech(&crash.signature),
            Piece::He(" בקומיט (commit) "),
            Piece::Tech(commit),
            Piece::He(" של בילד (build) "),
            Piece::Tech(build_id),
            Piece::He(". הקלט "),
            Piece::Tech(&input),
            Piece::He(" שוחזר בעץ עבודה (worktree) עם קוד יציאה "),
            Piece::Tech(&exit_code),
            Piece::He("."),
        ]),
        what_is_proposed: render(&[
            Piece::He(proposed),
            Piece::Tech(&crash.program),
            Piece::He("."),
        ]),
        how_it_was_checked: checked(gated),
    }
}

pub fn hebrew_maintenance(
    routine: RoutineKind,
    summary: &str,
    target: &str,
    gated: bool,
) -> HebrewProposalSummary {
    let (title, failed, proposed) = match routine {
        RoutineKind::DuplicateUnification => (
            "הצעת איחוד כפילויות (duplicate unification)",
            "נמצאו פונקציות דומות: ",
            "לאחד אותן לפונקציה אחת: ",
        ),
        RoutineKind::DeadCodeRemoval => (
            "הצעת הסרת קוד מת (dead code)",
            "נמצאה פונקציה פרטית שאין אליה הפניה בקבצים שנבדקו: ",
            "להסיר אותה מהקובץ: ",
        ),
        RoutineKind::DependencyWatch => (
            "הצעת מעקב תלויות (dependency watch)",
            "המסנן הדטרמיניסטי סימן את ",
            "לטפל בפריט: ",
        ),
        RoutineKind::CrashFuzz => ("הצעת תיקון לקריסה (crash)", "נמצאה קריסה: ", "לתקן את "),
    };
    HebrewProposalSummary {
        title: title.to_owned(),
        what_failed: render(&[Piece::He(failed), Piece::Tech(summary), Piece::He(".")]),
        what_is_proposed: render(&[Piece::He(proposed), Piece::Tech(target), Piece::He(".")]),
        how_it_was_checked: checked(gated),
    }
}
