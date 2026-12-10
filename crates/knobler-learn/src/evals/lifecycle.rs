//! Guarded skill lifecycle: draft → shadow → canary → active → retired,
//! with an isolated rollback drill and one-command artifact restoration.

use std::fs;
use std::path::Path;

use knobler_store::Store;

use super::corpus::EvalCorpus;
use super::guard::proposal_requires_owner_approval;
use super::harness::{EvalAdapter, EvalHarness, artifact_digest};
use super::state::{LifecycleState, Skill, load, operation_id, save};
use super::types::{
    EvalComparison, EvalError, Identity, IndependentReview, MAX_CANARY_BASIS_POINTS, OwnerApproval,
    Result, RollbackDrill, RollbackRecord, SkillStage, SkillVersion, TransitionRecord, non_empty,
};

/// Trusted initial baseline. This can only create a previously unknown skill;
/// it cannot replace an active version or promote a proposal.
#[derive(Clone, Debug)]
pub struct BaselineInput {
    pub skill_id: String,
    pub version: String,
    pub artifact: String,
    pub owner_id: String,
}

/// Isolated proposal provenance consumed from the T80 compounding loop.
#[derive(Clone, Debug)]
pub struct ProposalInput {
    pub skill_id: String,
    pub version: String,
    pub proposal_id: String,
    pub artifact: String,
    pub touched_paths: Vec<String>,
    pub author: Identity,
    pub isolated_worktree: String,
    pub base_revision: String,
    /// Conservative hint from T80. The lifecycle recomputes path sensitivity
    /// and never trusts a false hint to bypass owner approval.
    pub declared_sensitive: bool,
}

/// Review evidence for one comparison and one target stage.
#[derive(Clone, Debug)]
pub struct ReviewInput {
    pub skill_id: String,
    pub candidate_version: String,
    pub comparison_id: String,
    pub target: SkillStage,
    pub reviewer: Identity,
    pub passed: bool,
    pub evidence: String,
}

/// Explicit owner approval for a sensitive proposal.
#[derive(Clone, Debug)]
pub struct OwnerApprovalInput {
    pub skill_id: String,
    pub candidate_version: String,
    pub proposal_id: String,
    pub owner_id: String,
    /// Pointer to the owner's durable approval decision (for example, the T80
    /// owner-decision operation ID). Canary statistics are not a decision.
    pub decision_reference: String,
}

/// Stateless command coordinator. All state is rebuilt from `knobler-store`.
pub struct SkillLifecycle;

impl SkillLifecycle {
    pub fn load(store: &Store, project_id: &str) -> Result<LifecycleState> {
        load(store, project_id)
    }

    /// Seed the trusted initial active version for a new skill. No existing
    /// skill can be overwritten through this administrative bootstrap path.
    pub fn seed_baseline(
        store: &mut Store,
        project_id: &str,
        input: BaselineInput,
        op_id: &str,
        at: &str,
    ) -> Result<SkillVersion> {
        let mut state = load(store, project_id)?;
        state.ensure_fresh_operation(op_id)?;
        validate_skill_version(&input.skill_id, &input.version, &input.artifact)?;
        non_empty(&input.owner_id, "baseline owner_id")?;
        if state.skills.contains_key(&input.skill_id) {
            return Err(EvalError::Conflict(format!(
                "skill `{}` already has a baseline",
                input.skill_id
            )));
        }
        state.next_order()?;
        let version = SkillVersion {
            skill_id: input.skill_id.clone(),
            version: input.version.clone(),
            proposal_id: None,
            artifact_sha256: artifact_digest(&input.artifact),
            artifact: input.artifact,
            touched_paths: Vec::new(),
            sensitive: false,
            author: None,
            isolated_worktree: None,
            base_revision: None,
            stage: SkillStage::Active,
            canary_basis_points: None,
            previous_active: None,
            created_at: at.into(),
        };
        let skill = Skill {
            id: input.skill_id,
            baseline_owner: input.owner_id,
            versions: [(version.version.clone(), version.clone())]
                .into_iter()
                .collect(),
            active_version: Some(version.version.clone()),
            last_active: None,
            last_transition_order: 0,
        };
        state.skills.insert(skill.id.clone(), skill);
        save(store, &mut state, op_id, at)?;
        Ok(version)
    }

    /// Register one isolated draft beside the active baseline.
    pub fn propose(
        store: &mut Store,
        project_id: &str,
        input: ProposalInput,
        op_id: &str,
        at: &str,
    ) -> Result<SkillVersion> {
        let mut state = load(store, project_id)?;
        state.ensure_fresh_operation(op_id)?;
        validate_skill_version(&input.skill_id, &input.version, &input.artifact)?;
        non_empty(&input.proposal_id, "proposal_id")?;
        non_empty(&input.isolated_worktree, "isolated_worktree")?;
        non_empty(&input.base_revision, "base_revision")?;
        input.author.validate()?;
        validate_proposal_isolation(&input)?;
        let path_sensitive = proposal_requires_owner_approval(&input.touched_paths)?;

        let skill = state
            .skills
            .get(&input.skill_id)
            .ok_or_else(|| EvalError::NotFound(format!("skill `{}`", input.skill_id)))?;
        if skill.active().is_none() {
            return Err(EvalError::InvalidTransition(
                "an active baseline is required before drafting a proposal".into(),
            ));
        }
        if skill
            .active()
            .is_some_and(|active| active.artifact_sha256 == artifact_digest(&input.artifact))
        {
            return Err(EvalError::Validation(
                "a proposal must change the active skill artifact".into(),
            ));
        }
        if skill.versions.contains_key(&input.version) {
            return Err(EvalError::Conflict(format!(
                "version `{}/{}` already exists",
                input.skill_id, input.version
            )));
        }
        if skill.versions.values().any(|version| {
            version.stage != SkillStage::Retired && version.stage != SkillStage::Active
        }) {
            return Err(EvalError::Conflict(
                "only one unretired candidate may exist beside the active baseline".into(),
            ));
        }

        state.next_order()?;
        let version = SkillVersion {
            skill_id: input.skill_id.clone(),
            version: input.version.clone(),
            proposal_id: Some(input.proposal_id),
            artifact_sha256: artifact_digest(&input.artifact),
            artifact: input.artifact,
            touched_paths: input.touched_paths,
            sensitive: input.declared_sensitive || path_sensitive,
            author: Some(input.author),
            isolated_worktree: Some(input.isolated_worktree),
            base_revision: Some(input.base_revision),
            stage: SkillStage::Draft,
            canary_basis_points: None,
            previous_active: None,
            created_at: at.into(),
        };
        state
            .skills
            .get_mut(&input.skill_id)
            .expect("skill checked above")
            .versions
            .insert(version.version.clone(), version.clone());
        save(store, &mut state, op_id, at)?;
        Ok(version)
    }

    /// Run and record a zero-cost baseline comparison against the current
    /// baseline (or the prior active version when evaluating an active skill
    /// for retirement). No holdout task details are returned or persisted.
    #[allow(clippy::too_many_arguments)]
    pub fn evaluate_candidate(
        store: &mut Store,
        project_id: &str,
        corpus: &EvalCorpus,
        skill_id: &str,
        candidate_version: &str,
        baseline_adapter: &mut dyn EvalAdapter,
        candidate_adapter: &mut dyn EvalAdapter,
        op_id: &str,
        at: &str,
    ) -> Result<EvalComparison> {
        let mut state = load(store, project_id)?;
        // Reject a reused operation before invoking either adapter.
        state.ensure_fresh_operation(op_id)?;
        non_empty(skill_id, "skill_id")?;
        non_empty(candidate_version, "candidate_version")?;
        let skill = state
            .skills
            .get(skill_id)
            .ok_or_else(|| EvalError::NotFound(format!("skill `{skill_id}`")))?;
        let candidate = skill.version(candidate_version).cloned().ok_or_else(|| {
            EvalError::NotFound(format!("candidate `{skill_id}/{candidate_version}`"))
        })?;
        let baseline_version = match candidate.stage {
            SkillStage::Draft | SkillStage::Shadow | SkillStage::Canary => skill
                .active_version
                .clone()
                .ok_or_else(|| EvalError::InvalidTransition("no active baseline".into()))?,
            SkillStage::Active => candidate.previous_active.clone().ok_or_else(|| {
                EvalError::InvalidTransition("active baseline has no prior version".into())
            })?,
            SkillStage::Retired => {
                return Err(EvalError::InvalidTransition(
                    "retired artifacts cannot be evaluated for another transition".into(),
                ));
            }
        };
        let baseline = skill.version(&baseline_version).cloned().ok_or_else(|| {
            EvalError::NotFound(format!("baseline `{skill_id}/{baseline_version}`"))
        })?;

        let order = state.next_order()?;
        let comparison_id = operation_id("cmp", project_id, op_id);
        let comparison = EvalHarness::compare(
            corpus,
            &baseline,
            &candidate,
            baseline_adapter,
            candidate_adapter,
            &comparison_id,
            order,
            at,
        )?;
        state.comparisons.insert(comparison_id, comparison.clone());
        save(store, &mut state, op_id, at)?;
        Ok(comparison)
    }

    /// Record a review only when its reviewer is independent of the proposal
    /// author and the review names an exact artifact/comparison pair.
    pub fn record_review(
        store: &mut Store,
        project_id: &str,
        input: ReviewInput,
        op_id: &str,
        at: &str,
    ) -> Result<IndependentReview> {
        let mut state = load(store, project_id)?;
        state.ensure_fresh_operation(op_id)?;
        non_empty(&input.skill_id, "skill_id")?;
        non_empty(&input.candidate_version, "candidate_version")?;
        non_empty(&input.comparison_id, "comparison_id")?;
        non_empty(&input.evidence, "review evidence")?;
        input.reviewer.validate()?;
        if input.target == SkillStage::Draft {
            return Err(EvalError::Validation(
                "review target must be shadow, canary, active, or retired".into(),
            ));
        }
        let candidate = state
            .skills
            .get(&input.skill_id)
            .and_then(|skill| skill.version(&input.candidate_version))
            .cloned()
            .ok_or_else(|| EvalError::NotFound("review candidate".into()))?;
        let comparison = state
            .comparisons
            .get(&input.comparison_id)
            .ok_or_else(|| EvalError::NotFound("review comparison".into()))?;
        ensure_comparison_binding(comparison, &candidate)?;
        let author = candidate.author.as_ref().ok_or_else(|| {
            EvalError::IndependentReviewRequired("baseline has no proposal author".into())
        })?;
        ensure_independent(author, &input.reviewer)?;

        let order = state.next_order()?;
        let review_id = operation_id("review", project_id, op_id);
        let review = IndependentReview {
            review_id: review_id.clone(),
            skill_id: input.skill_id,
            candidate_version: input.candidate_version,
            candidate_sha256: candidate.artifact_sha256,
            comparison_id: input.comparison_id,
            target: input.target,
            reviewer: input.reviewer,
            passed: input.passed,
            evidence: input.evidence,
            order,
            reviewed_at: at.into(),
        };
        state.reviews.insert(review_id, review.clone());
        save(store, &mut state, op_id, at)?;
        Ok(review)
    }

    /// Record an explicit owner decision for a sensitive proposal. This method
    /// records only approval; rejection is represented by not calling it.
    pub fn approve_sensitive(
        store: &mut Store,
        project_id: &str,
        input: OwnerApprovalInput,
        op_id: &str,
        at: &str,
    ) -> Result<OwnerApproval> {
        let mut state = load(store, project_id)?;
        state.ensure_fresh_operation(op_id)?;
        non_empty(&input.owner_id, "owner_id")?;
        non_empty(&input.decision_reference, "decision_reference")?;
        let candidate = state
            .skills
            .get(&input.skill_id)
            .and_then(|skill| skill.version(&input.candidate_version))
            .cloned()
            .ok_or_else(|| EvalError::NotFound("approval candidate".into()))?;
        if candidate.proposal_id.as_deref() != Some(input.proposal_id.as_str()) {
            return Err(EvalError::OwnerApprovalRequired(
                "owner approval proposal ID does not match the candidate".into(),
            ));
        }
        state.next_order()?;
        let approval_id = operation_id("approval", project_id, op_id);
        let approval = OwnerApproval {
            approval_id: approval_id.clone(),
            skill_id: input.skill_id,
            candidate_version: input.candidate_version,
            proposal_id: input.proposal_id,
            candidate_sha256: candidate.artifact_sha256,
            owner_id: input.owner_id,
            decision_reference: input.decision_reference,
            approved_at: at.into(),
        };
        state.approvals.insert(approval_id, approval.clone());
        save(store, &mut state, op_id, at)?;
        Ok(approval)
    }

    /// Exercise the real rollback command in a new isolated store and record
    /// proof only after the prior artifact bytes have been restored there.
    pub fn run_rollback_drill(
        store: &mut Store,
        project_id: &str,
        skill_id: &str,
        candidate_version: &str,
        drill_root: &Path,
        op_id: &str,
        at: &str,
    ) -> Result<RollbackDrill> {
        let mut state = load(store, project_id)?;
        state.ensure_fresh_operation(op_id)?;
        let skill = state
            .skills
            .get(skill_id)
            .cloned()
            .ok_or_else(|| EvalError::NotFound(format!("skill `{skill_id}`")))?;
        let candidate = skill
            .version(candidate_version)
            .cloned()
            .ok_or_else(|| EvalError::NotFound("drill candidate".into()))?;
        if !matches!(
            candidate.stage,
            SkillStage::Draft | SkillStage::Shadow | SkillStage::Canary
        ) {
            return Err(EvalError::RollbackDrillRequired(
                "drill candidate must be draft, shadow, or canary".into(),
            ));
        }
        let baseline = skill.active().cloned().ok_or_else(|| {
            EvalError::RollbackDrillRequired("drill requires an active baseline".into())
        })?;
        ensure_empty_drill_root(drill_root)?;

        let mut drill_store = Store::open(drill_root)?;
        let mut drill_state = LifecycleState::new(project_id);
        let mut drill_skill = skill;
        activate_unchecked(&mut drill_skill, candidate_version)?;
        drill_state.next_order()?;
        drill_state.skills.insert(skill_id.into(), drill_skill);
        let seed_op = operation_id("drill-seed", project_id, op_id);
        save(&mut drill_store, &mut drill_state, &seed_op, at)?;

        let rollback_op = operation_id("drill-rollback", project_id, op_id);
        let rollback = Self::rollback(
            &mut drill_store,
            project_id,
            skill_id,
            candidate_version,
            "pre-promotion rollback drill",
            &rollback_op,
            at,
        )?;
        let restored_state = load(&drill_store, project_id)?;
        let restored = restored_state
            .skill(skill_id)
            .and_then(Skill::active)
            .ok_or_else(|| {
                EvalError::RollbackDrillRequired("drill restored no active version".into())
            })?;
        let verified = restored.version == baseline.version
            && restored.artifact == baseline.artifact
            && restored.artifact_sha256 == baseline.artifact_sha256
            && rollback.restored_sha256 == baseline.artifact_sha256;
        if !verified {
            return Err(EvalError::RollbackDrillRequired(
                "isolated rollback did not restore the exact baseline artifact".into(),
            ));
        }

        state.next_order()?;
        let drill_id = operation_id("drill", project_id, op_id);
        let proof = RollbackDrill {
            drill_id: drill_id.clone(),
            skill_id: skill_id.into(),
            candidate_version: candidate.version,
            candidate_sha256: candidate.artifact_sha256,
            baseline_version: baseline.version,
            baseline_sha256: baseline.artifact_sha256,
            restored_version: restored.version.clone(),
            restored_sha256: restored.artifact_sha256.clone(),
            rollback_order: rollback.order,
            verified,
            order: state.sequence,
            drilled_at: at.into(),
        };
        state.drills.insert(drill_id, proof.clone());
        save(store, &mut state, op_id, at)?;
        Ok(proof)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn enter_shadow(
        store: &mut Store,
        project_id: &str,
        skill_id: &str,
        candidate_version: &str,
        comparison_id: &str,
        review_id: &str,
        op_id: &str,
        at: &str,
    ) -> Result<TransitionRecord> {
        Self::forward(
            store,
            project_id,
            skill_id,
            candidate_version,
            comparison_id,
            review_id,
            SkillStage::Shadow,
            None,
            op_id,
            at,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn enter_canary(
        store: &mut Store,
        project_id: &str,
        skill_id: &str,
        candidate_version: &str,
        comparison_id: &str,
        review_id: &str,
        canary_basis_points: u16,
        op_id: &str,
        at: &str,
    ) -> Result<TransitionRecord> {
        Self::forward(
            store,
            project_id,
            skill_id,
            candidate_version,
            comparison_id,
            review_id,
            SkillStage::Canary,
            Some(canary_basis_points),
            op_id,
            at,
        )
    }

    /// Promote a canary only with a fresh strict holdout win, golden
    /// non-regression, independent review, prior rollback proof, and (when
    /// sensitive) explicit owner approval.
    #[allow(clippy::too_many_arguments)]
    pub fn activate(
        store: &mut Store,
        project_id: &str,
        skill_id: &str,
        candidate_version: &str,
        comparison_id: &str,
        review_id: &str,
        op_id: &str,
        at: &str,
    ) -> Result<TransitionRecord> {
        Self::forward(
            store,
            project_id,
            skill_id,
            candidate_version,
            comparison_id,
            review_id,
            SkillStage::Active,
            None,
            op_id,
            at,
        )
    }

    /// Retire a candidate after a fresh comparison and independent retirement
    /// review. Retirement does not require a win: a losing candidate should be
    /// retired, and the comparison documents why.
    #[allow(clippy::too_many_arguments)]
    pub fn retire(
        store: &mut Store,
        project_id: &str,
        skill_id: &str,
        candidate_version: &str,
        comparison_id: &str,
        review_id: &str,
        op_id: &str,
        at: &str,
    ) -> Result<TransitionRecord> {
        let mut state = load(store, project_id)?;
        state.ensure_fresh_operation(op_id)?;
        let skill = state
            .skills
            .get(skill_id)
            .cloned()
            .ok_or_else(|| EvalError::NotFound(format!("skill `{skill_id}`")))?;
        let candidate = skill
            .version(candidate_version)
            .cloned()
            .ok_or_else(|| EvalError::NotFound("retirement candidate".into()))?;
        if candidate.stage == SkillStage::Retired {
            return Err(EvalError::InvalidTransition(
                "candidate is already retired".into(),
            ));
        }
        let baseline_version = if candidate.stage == SkillStage::Active {
            candidate.previous_active.clone().ok_or_else(|| {
                EvalError::InvalidTransition("cannot retire the trusted initial baseline".into())
            })?
        } else {
            skill
                .active_version
                .clone()
                .ok_or_else(|| EvalError::InvalidTransition("no active baseline".into()))?
        };
        let baseline = skill
            .version(&baseline_version)
            .cloned()
            .ok_or_else(|| EvalError::NotFound("retirement baseline".into()))?;
        ensure_digest(&candidate)?;
        ensure_digest(&baseline)?;
        let (comparison, review) = validate_comparison_and_review(
            &state,
            &candidate,
            &baseline,
            comparison_id,
            review_id,
            SkillStage::Retired,
        )?;
        let order = state.next_order()?;
        state.used_comparisons.insert(comparison.comparison_id);
        state.used_reviews.insert(review.review_id);

        let mut skill = state.skills.remove(skill_id).expect("skill checked above");
        let from = candidate.stage;
        let version = skill
            .versions
            .get_mut(candidate_version)
            .expect("candidate checked above");
        version.stage = SkillStage::Retired;
        version.canary_basis_points = None;
        if skill.active_version.as_deref() == Some(candidate_version) {
            skill.active_version = None;
            skill.last_active = Some(candidate_version.into());
        }
        skill.last_transition_order = order;
        let transition = TransitionRecord {
            skill_id: skill_id.into(),
            version: candidate_version.into(),
            from,
            to: SkillStage::Retired,
            comparison_id: comparison_id.into(),
            review_id: review_id.into(),
            canary_basis_points: None,
            order,
            at: at.into(),
        };
        state.transitions.push(transition.clone());
        state.skills.insert(skill_id.into(), skill);
        save(store, &mut state, op_id, at)?;
        Ok(transition)
    }

    /// One command restores the exact prior artifact. No eval, canary result,
    /// or owner approval is needed to return to the known-good baseline.
    pub fn rollback(
        store: &mut Store,
        project_id: &str,
        skill_id: &str,
        rolled_back_version: &str,
        reason: &str,
        op_id: &str,
        at: &str,
    ) -> Result<RollbackRecord> {
        let mut state = load(store, project_id)?;
        state.ensure_fresh_operation(op_id)?;
        non_empty(reason, "rollback reason")?;
        let mut skill = state
            .skills
            .remove(skill_id)
            .ok_or_else(|| EvalError::NotFound(format!("skill `{skill_id}`")))?;
        let candidate = skill
            .version(rolled_back_version)
            .cloned()
            .ok_or_else(|| EvalError::NotFound("rollback candidate".into()))?;
        if !matches!(candidate.stage, SkillStage::Active | SkillStage::Retired) {
            return Err(EvalError::InvalidTransition(
                "rollback source must be the active or most recently retired candidate".into(),
            ));
        }
        if skill.active_version.is_some()
            && skill.active_version.as_deref() != Some(rolled_back_version)
        {
            return Err(EvalError::InvalidTransition(
                "cannot roll back an older version while another version is active".into(),
            ));
        }
        if skill.active_version.is_none()
            && skill.last_active.as_deref() != Some(rolled_back_version)
        {
            return Err(EvalError::InvalidTransition(
                "with no active version, only the most recently retired candidate can roll back"
                    .into(),
            ));
        }
        let previous = candidate.previous_active.clone().ok_or_else(|| {
            EvalError::InvalidTransition("rollback source has no prior active version".into())
        })?;
        let restored = skill
            .version(&previous)
            .cloned()
            .ok_or_else(|| EvalError::NotFound("rollback target".into()))?;
        if restored.stage != SkillStage::Retired {
            return Err(EvalError::InvalidTransition(
                "rollback target is not a retired prior version".into(),
            ));
        }
        ensure_digest(&candidate)?;
        ensure_digest(&restored)?;

        let order = state.next_order()?;
        skill
            .versions
            .get_mut(rolled_back_version)
            .expect("candidate checked above")
            .stage = SkillStage::Retired;
        let target = skill
            .versions
            .get_mut(&previous)
            .expect("rollback target checked above");
        target.stage = SkillStage::Active;
        target.canary_basis_points = None;
        skill.active_version = Some(previous.clone());
        skill.last_active = Some(rolled_back_version.into());
        skill.last_transition_order = order;
        let record = RollbackRecord {
            skill_id: skill_id.into(),
            rolled_back_version: rolled_back_version.into(),
            restored_version: previous,
            restored_sha256: restored.artifact_sha256,
            reason: reason.into(),
            order,
            at: at.into(),
        };
        state.rollbacks.push(record.clone());
        state.skills.insert(skill_id.into(), skill);
        save(store, &mut state, op_id, at)?;
        Ok(record)
    }

    #[allow(clippy::too_many_arguments)]
    fn forward(
        store: &mut Store,
        project_id: &str,
        skill_id: &str,
        candidate_version: &str,
        comparison_id: &str,
        review_id: &str,
        target: SkillStage,
        canary_basis_points: Option<u16>,
        op_id: &str,
        at: &str,
    ) -> Result<TransitionRecord> {
        let mut state = load(store, project_id)?;
        state.ensure_fresh_operation(op_id)?;
        let skill = state
            .skills
            .get(skill_id)
            .cloned()
            .ok_or_else(|| EvalError::NotFound(format!("skill `{skill_id}`")))?;
        let candidate = skill
            .version(candidate_version)
            .cloned()
            .ok_or_else(|| EvalError::NotFound("transition candidate".into()))?;
        let expected_from = match target {
            SkillStage::Shadow => SkillStage::Draft,
            SkillStage::Canary => SkillStage::Shadow,
            SkillStage::Active => SkillStage::Canary,
            _ => {
                return Err(EvalError::InvalidTransition(
                    "forward target must be shadow, canary, or active".into(),
                ));
            }
        };
        if candidate.stage != expected_from {
            return Err(EvalError::InvalidTransition(format!(
                "expected {expected_from:?} before {target:?}, found {:?}",
                candidate.stage
            )));
        }
        if let Some(share) = canary_basis_points {
            if share == 0 || share > MAX_CANARY_BASIS_POINTS {
                return Err(EvalError::Validation(format!(
                    "canary share must be 1..={MAX_CANARY_BASIS_POINTS} basis points"
                )));
            }
        }
        let baseline = skill.active().cloned().ok_or_else(|| {
            EvalError::InvalidTransition("forward transition requires active baseline".into())
        })?;
        ensure_digest(&candidate)?;
        ensure_digest(&baseline)?;
        let (comparison, review) = validate_comparison_and_review(
            &state,
            &candidate,
            &baseline,
            comparison_id,
            review_id,
            target,
        )?;
        if !comparison.beats_baseline() {
            return Err(EvalError::InvalidTransition(
                "candidate must beat baseline on holdout and not regress golden tasks".into(),
            ));
        }
        validate_drill(&state, &candidate, &baseline)?;
        if candidate.sensitive {
            validate_owner_approval(&state, &candidate)?;
        }

        let order = state.next_order()?;
        state
            .used_comparisons
            .insert(comparison.comparison_id.clone());
        state.used_reviews.insert(review.review_id.clone());
        let mut skill = state.skills.remove(skill_id).expect("skill checked above");
        if target == SkillStage::Active {
            activate_unchecked(&mut skill, candidate_version)?;
        } else {
            let version = skill
                .versions
                .get_mut(candidate_version)
                .expect("candidate checked above");
            version.stage = target;
            version.canary_basis_points = canary_basis_points;
        }
        skill.last_transition_order = order;
        let transition = TransitionRecord {
            skill_id: skill_id.into(),
            version: candidate_version.into(),
            from: expected_from,
            to: target,
            comparison_id: comparison_id.into(),
            review_id: review_id.into(),
            canary_basis_points,
            order,
            at: at.into(),
        };
        state.transitions.push(transition.clone());
        state.skills.insert(skill_id.into(), skill);
        save(store, &mut state, op_id, at)?;
        Ok(transition)
    }
}

fn validate_comparison_and_review(
    state: &LifecycleState,
    candidate: &SkillVersion,
    baseline: &SkillVersion,
    comparison_id: &str,
    review_id: &str,
    target: SkillStage,
) -> Result<(EvalComparison, IndependentReview)> {
    let comparison = state
        .comparisons
        .get(comparison_id)
        .cloned()
        .ok_or_else(|| EvalError::NotFound(format!("comparison `{comparison_id}`")))?;
    ensure_comparison_binding(&comparison, candidate)?;
    if comparison.baseline_version != baseline.version
        || comparison.baseline_sha256 != baseline.artifact_sha256
    {
        return Err(EvalError::InvalidTransition(
            "comparison is not against the current baseline".into(),
        ));
    }
    comparison.candidate_adapter.validate_zero_cost()?;
    comparison.baseline_adapter.validate_zero_cost()?;
    let skill = state
        .skills
        .get(&candidate.skill_id)
        .ok_or_else(|| EvalError::NotFound("comparison skill".into()))?;
    if comparison.order <= skill.last_transition_order
        || state.used_comparisons.contains(comparison_id)
    {
        return Err(EvalError::InvalidTransition(
            "comparison is stale or was already consumed".into(),
        ));
    }

    let review = state
        .reviews
        .get(review_id)
        .cloned()
        .ok_or_else(|| EvalError::IndependentReviewRequired(format!("review `{review_id}`")))?;
    if review.comparison_id != comparison_id
        || review.target != target
        || review.skill_id != candidate.skill_id
        || review.candidate_version != candidate.version
        || review.candidate_sha256 != candidate.artifact_sha256
        || !review.passed
        || review.order <= comparison.order
        || state.used_reviews.contains(review_id)
    {
        return Err(EvalError::IndependentReviewRequired(
            "review must pass, follow the comparison, match its target, and be unused".into(),
        ));
    }
    let author = candidate.author.as_ref().ok_or_else(|| {
        EvalError::IndependentReviewRequired("candidate has no proposal author".into())
    })?;
    ensure_independent(author, &review.reviewer)?;
    Ok((comparison, review))
}

fn ensure_comparison_binding(comparison: &EvalComparison, candidate: &SkillVersion) -> Result<()> {
    if comparison.skill_id != candidate.skill_id
        || comparison.candidate_version != candidate.version
        || comparison.candidate_sha256 != candidate.artifact_sha256
    {
        return Err(EvalError::InvalidTransition(
            "comparison does not match the exact candidate artifact".into(),
        ));
    }
    Ok(())
}

fn ensure_independent(author: &Identity, reviewer: &Identity) -> Result<()> {
    if reviewer.executor == author.executor || reviewer.provider == author.provider {
        return Err(EvalError::IndependentReviewRequired(
            "reviewer executor and provider must both differ from the proposal author".into(),
        ));
    }
    Ok(())
}

fn validate_drill(
    state: &LifecycleState,
    candidate: &SkillVersion,
    baseline: &SkillVersion,
) -> Result<()> {
    let valid = state.drills.values().any(|drill| {
        drill.verified
            && drill.skill_id == candidate.skill_id
            && drill.candidate_version == candidate.version
            && drill.candidate_sha256 == candidate.artifact_sha256
            && drill.baseline_version == baseline.version
            && drill.baseline_sha256 == baseline.artifact_sha256
            && drill.restored_version == baseline.version
            && drill.restored_sha256 == baseline.artifact_sha256
    });
    if !valid {
        return Err(EvalError::RollbackDrillRequired(
            "no verified drill matches the candidate and current baseline artifacts".into(),
        ));
    }
    Ok(())
}

fn validate_owner_approval(state: &LifecycleState, candidate: &SkillVersion) -> Result<()> {
    let proposal_id = candidate.proposal_id.as_deref().ok_or_else(|| {
        EvalError::OwnerApprovalRequired("sensitive candidate has no proposal ID".into())
    })?;
    let approved = state.approvals.values().any(|approval| {
        approval.skill_id == candidate.skill_id
            && approval.candidate_version == candidate.version
            && approval.proposal_id == proposal_id
            && approval.candidate_sha256 == candidate.artifact_sha256
            && !approval.owner_id.trim().is_empty()
            && !approval.decision_reference.trim().is_empty()
    });
    if !approved {
        return Err(EvalError::OwnerApprovalRequired(format!(
            "proposal `{proposal_id}` touches guarded code; canary/eval results alone cannot promote it"
        )));
    }
    Ok(())
}

fn activate_unchecked(skill: &mut Skill, candidate_version: &str) -> Result<()> {
    let baseline_version = skill
        .active_version
        .clone()
        .ok_or_else(|| EvalError::InvalidTransition("activation has no baseline".into()))?;
    let baseline_digest = skill
        .version(&baseline_version)
        .map(|version| version.artifact_sha256.clone())
        .ok_or_else(|| EvalError::NotFound("activation baseline".into()))?;
    let candidate_digest = skill
        .version(candidate_version)
        .map(|version| version.artifact_sha256.clone())
        .ok_or_else(|| EvalError::NotFound("activation candidate".into()))?;
    if candidate_digest == baseline_digest {
        return Err(EvalError::Validation(
            "activation requires an artifact that differs from the baseline".into(),
        ));
    }
    {
        let baseline = skill
            .versions
            .get_mut(&baseline_version)
            .expect("baseline checked above");
        baseline.stage = SkillStage::Retired;
        baseline.canary_basis_points = None;
    }
    let candidate = skill
        .versions
        .get_mut(candidate_version)
        .ok_or_else(|| EvalError::NotFound("activation candidate".into()))?;
    candidate.stage = SkillStage::Active;
    candidate.canary_basis_points = None;
    candidate.previous_active = Some(baseline_version.clone());
    skill.active_version = Some(candidate_version.into());
    skill.last_active = Some(baseline_version);
    Ok(())
}

fn validate_proposal_isolation(input: &ProposalInput) -> Result<()> {
    if input.base_revision.len() != 40
        || !input
            .base_revision
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(EvalError::Validation(
            "base_revision must be a full 40-character Git commit ID".into(),
        ));
    }
    let normalized = input.isolated_worktree.replace('\\', "/");
    let expected_component = format!("proposal-{}", input.proposal_id);
    if normalized.contains('\0')
        || normalized
            .split('/')
            .any(|component| component == "." || component == "..")
        || !normalized
            .split('/')
            .any(|component| component == input.proposal_id || component == expected_component)
    {
        return Err(EvalError::Validation(
            "isolated_worktree must name a proposal-specific worktree without parent traversal"
                .into(),
        ));
    }
    Ok(())
}

fn validate_skill_version(skill_id: &str, version: &str, artifact: &str) -> Result<()> {
    non_empty(skill_id, "skill_id")?;
    non_empty(version, "version")?;
    if artifact.trim().is_empty() || artifact.len() > 1024 * 1024 {
        return Err(EvalError::Validation(
            "skill artifact must be non-empty and at most 1 MiB".into(),
        ));
    }
    Ok(())
}

fn ensure_digest(version: &SkillVersion) -> Result<()> {
    if artifact_digest(&version.artifact) != version.artifact_sha256 {
        return Err(EvalError::Validation(format!(
            "artifact digest mismatch for {}/{}",
            version.skill_id, version.version
        )));
    }
    Ok(())
}

fn ensure_empty_drill_root(root: &Path) -> Result<()> {
    match fs::symlink_metadata(root) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                return Err(EvalError::Validation(
                    "rollback drill root must be a real directory, not a file or symlink".into(),
                ));
            }
            if fs::read_dir(root)?.next().is_some() {
                return Err(EvalError::Validation(
                    "rollback drill root must be empty; refusing to reuse a live store".into(),
                ));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(())
}
