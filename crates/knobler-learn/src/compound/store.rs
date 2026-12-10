//! Durable journal-backed compounding loop (LRN-01).
//!
//! Records every failed gate and every owner rejection (plan revision asked or
//! hunk rejected with a comment) into `knobler-store`'s hash-chained WAL
//! journal, normalizes signatures, drafts one owner-reviewable proposal on the
//! second occurrence, and tracks owner approve/edit/decline decisions so a
//! declined signature is not proposed again until genuinely new evidence
//! appears.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use knobler_proto::{Value, Wire};
use knobler_store::{Change, EntityType, INLINE_LIMIT, Store};
use sha2::{Digest, Sha256};

use super::draft::{contains_bidi_control, draft_proposal, format_hebrew_summary, select_proposal_kind};
use super::gate_evidence::{evidence_link_from_gate_file, parse_gate_evidence};
use super::signature::NormalizedSignature;
use super::types::{
    CompoundError, CompoundingRecord, EvidenceLink, GateFailureInput, OwnerDecision,
    OwnerDecisionKind, OwnerRejectionInput, Proposal, ProposalAction, ProposalStatus,
    RecordOutcome, RejectionKind, SignalKind, hex,
};

pub const EVENT_GATE_FAILURE: &str = "compound.gate_failure";
pub const EVENT_OWNER_REJECTION: &str = "compound.owner_rejection";
pub const EVENT_PROPOSAL_DRAFTED: &str = "compound.proposal_drafted";
pub const EVENT_PROPOSAL_UPDATED: &str = "compound.proposal_updated";
pub const EVENT_PROPOSAL_DECIDED: &str = "compound.proposal_decided";

const RECORD_ENTITY_PREFIX: &str = "compound:record:";
const PROPOSAL_ENTITY_PREFIX: &str = "compound:proposal:";
const PAGE_SIZE: u32 = 512;
const MAX_OP_ID_LEN: usize = 512;
const OCCURRENCE_THRESHOLD: usize = 2;

/// Rebuilt projection of all compounding records and proposals for one project.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ProjectCompoundingState {
    project_id: String,
    records: Vec<CompoundingRecord>,
    proposals: Vec<Proposal>,
}

impl ProjectCompoundingState {
    pub fn project_id(&self) -> &str {
        &self.project_id
    }

    pub fn records(&self) -> &[CompoundingRecord] {
        &self.records
    }

    pub fn proposals(&self) -> &[Proposal] {
        &self.proposals
    }

    pub fn pending_proposals(&self) -> Vec<&Proposal> {
        self.proposals
            .iter()
            .filter(|proposal| proposal.status == ProposalStatus::PendingReview)
            .collect()
    }

    pub fn proposal(&self, proposal_id: &str) -> Option<&Proposal> {
        self.proposals
            .iter()
            .find(|proposal| proposal.proposal_id == proposal_id)
    }

    pub fn records_for_signature(&self, signature_id: &str) -> Vec<&CompoundingRecord> {
        self.records
            .iter()
            .filter(|record| record.signature.signature_id == signature_id)
            .collect()
    }

    pub fn proposals_for_signature(&self, signature_id: &str) -> Vec<&Proposal> {
        self.proposals
            .iter()
            .filter(|proposal| proposal.signature.signature_id == signature_id)
            .collect()
    }
}

/// Parameters for importing every failed gate line from a `knobler-gates`
/// evidence file into the compounding loop.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GateEvidenceBatchInput<'a> {
    pub project_id: &'a str,
    pub op_id_prefix: &'a str,
    pub recorded_at: &'a str,
    pub task_family: &'a str,
    pub provider: &'a str,
    pub harness_digest: &'a str,
    pub context_pack_digest: &'a str,
    pub file_kind_or_path: Option<&'a str>,
    pub step_type: &'a str,
    pub evidence_path: &'a Path,
    pub extra_evidence_links: Vec<EvidenceLink>,
}

/// Coordinator for the LRN-01 compounding loop backed by `knobler_store::Store`.
pub struct CompoundingLoop;

impl CompoundingLoop {
    /// Rebuild a project's compounding records and proposals from the journal.
    pub fn load_project_state(
        store: &Store,
        project_id: &str,
    ) -> Result<ProjectCompoundingState, CompoundError> {
        validate_non_empty(project_id, "project_id must be non-empty")?;
        let mut records: Vec<CompoundingRecord> = Vec::new();
        let mut proposals: Vec<Proposal> = Vec::new();
        let mut cursor: i64 = 0;

        loop {
            let batch = store.events_after(cursor, PAGE_SIZE)?;
            if batch.is_empty() {
                break;
            }
            for event in batch {
                cursor = event.seq;
                if event.project_id != project_id || event.entity_type != "receipt" {
                    continue;
                }
                match event.kind.as_str() {
                    EVENT_GATE_FAILURE | EVENT_OWNER_REJECTION => {
                        let bytes = store.read_payload(&event.payload)?;
                        let mut record = decode_json::<CompoundingRecord>(&bytes)?;
                        record.journal_seq = event.seq;
                        records.push(record);
                    }
                    EVENT_PROPOSAL_DRAFTED | EVENT_PROPOSAL_UPDATED | EVENT_PROPOSAL_DECIDED => {
                        let bytes = store.read_payload(&event.payload)?;
                        let mut proposal = decode_json::<Proposal>(&bytes)?;
                        proposal.rev = event.rev;
                        if let Some(decision) = proposal
                            .owner_decision
                            .as_mut()
                            .filter(|_| event.kind == EVENT_PROPOSAL_DECIDED)
                        {
                            decision.decided_seq = event.seq;
                        }
                        if let Some(existing) = proposals
                            .iter_mut()
                            .find(|item| item.proposal_id == proposal.proposal_id)
                        {
                            *existing = proposal;
                        } else {
                            proposals.push(proposal);
                        }
                    }
                    _ => {}
                }
            }
        }

        Ok(ProjectCompoundingState {
            project_id: project_id.to_owned(),
            records,
            proposals,
        })
    }

    /// Record a failed verification gate and draft or update a proposal when
    /// the normalized signature reaches its second occurrence.
    pub fn record_gate_failure(
        store: &mut Store,
        input: GateFailureInput,
    ) -> Result<RecordOutcome, CompoundError> {
        validate_common_fields(
            &input.project_id,
            &input.op_id,
            &input.recorded_at,
            &input.task_family,
            &input.provider,
            &input.harness_digest,
            &input.context_pack_digest,
            &input.step_type,
            &input.evidence_links,
        )?;
        validate_non_empty(&input.gate, "gate must be non-empty")?;
        let has_explicit_class = input
            .error_class
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty());
        if input.detail.trim().is_empty() && !has_explicit_class {
            return Err(CompoundError::Validation(
                "gate failure requires detail or error_class",
            ));
        }

        let signature = NormalizedSignature::from_gate_failure(
            &input.gate,
            &input.detail,
            input.error_class.as_deref(),
            input.file_kind_or_path.as_deref(),
            &input.step_type,
        );
        let signal = SignalKind::GateFailure {
            gate: input.gate,
            detail: input.detail,
        };
        record_signal(
            store,
            SignalRecordParams {
                project_id: input.project_id,
                op_id: input.op_id,
                recorded_at: input.recorded_at,
                task_family: input.task_family,
                provider: input.provider,
                harness_digest: input.harness_digest,
                context_pack_digest: input.context_pack_digest,
                event_kind: EVENT_GATE_FAILURE,
                signal,
                signature,
                evidence_links: input.evidence_links,
            },
        )
    }

    /// Parse a `knobler-gates` evidence log file and record every `FAIL` entry
    /// with the file's SHA-256 digest attached as linked evidence.
    pub fn record_gate_evidence_file(
        store: &mut Store,
        input: GateEvidenceBatchInput<'_>,
    ) -> Result<Vec<RecordOutcome>, CompoundError> {
        validate_non_empty(input.op_id_prefix, "op_id_prefix must be non-empty")?;
        let content = fs::read_to_string(input.evidence_path)?;
        let failures = parse_gate_evidence(&content);
        if failures.is_empty() {
            return Ok(Vec::new());
        }

        let mut outcomes = Vec::with_capacity(failures.len());
        for failure in failures {
            let mut links = Vec::with_capacity(1 + input.extra_evidence_links.len());
            links.push(evidence_link_from_gate_file(
                input.evidence_path,
                format!(
                    "gate `{}` failed at line {}: {}",
                    failure.gate, failure.line_number, failure.reason
                ),
            )?);
            links.extend(input.extra_evidence_links.iter().cloned());

            let outcome = Self::record_gate_failure(
                store,
                GateFailureInput {
                    project_id: input.project_id.to_owned(),
                    op_id: format!("{}/line-{}", input.op_id_prefix, failure.line_number),
                    recorded_at: input.recorded_at.to_owned(),
                    task_family: input.task_family.to_owned(),
                    provider: input.provider.to_owned(),
                    harness_digest: input.harness_digest.to_owned(),
                    context_pack_digest: input.context_pack_digest.to_owned(),
                    gate: failure.gate,
                    detail: failure.reason,
                    error_class: None,
                    file_kind_or_path: input.file_kind_or_path.map(str::to_owned),
                    step_type: input.step_type.to_owned(),
                    evidence_links: links,
                },
            )?;
            outcomes.push(outcome);
        }
        Ok(outcomes)
    }

    /// Record an owner rejection (plan revision asked or hunk rejected with a
    /// comment) and draft or update a proposal on the second occurrence.
    pub fn record_owner_rejection(
        store: &mut Store,
        input: OwnerRejectionInput,
    ) -> Result<RecordOutcome, CompoundError> {
        validate_common_fields(
            &input.project_id,
            &input.op_id,
            &input.recorded_at,
            &input.task_family,
            &input.provider,
            &input.harness_digest,
            &input.context_pack_digest,
            &input.step_type,
            &input.evidence_links,
        )?;
        validate_non_empty(&input.comment, "owner rejection comment must be non-empty")?;
        match &input.rejection {
            RejectionKind::PlanRevisionAsked { plan_id, .. } => {
                validate_non_empty(plan_id, "plan_id must be non-empty")?;
            }
            RejectionKind::HunkRejected {
                file_path,
                hunk_ref,
                ..
            } => {
                validate_non_empty(file_path, "hunk file_path must be non-empty")?;
                validate_non_empty(hunk_ref, "hunk_ref must be non-empty")?;
            }
        }

        let default_file = match &input.rejection {
            RejectionKind::PlanRevisionAsked { .. } => "plan",
            RejectionKind::HunkRejected { file_path, .. } => file_path.as_str(),
        };
        let file_kind_or_path = input.file_kind_or_path.as_deref().unwrap_or(default_file);
        let signature = NormalizedSignature::from_owner_rejection(
            input.rejection.tag(),
            &input.comment,
            input.error_class.as_deref(),
            Some(file_kind_or_path),
            &input.step_type,
        );
        let signal = SignalKind::OwnerRejection {
            rejection: input.rejection,
            comment: input.comment,
        };
        record_signal(
            store,
            SignalRecordParams {
                project_id: input.project_id,
                op_id: input.op_id,
                recorded_at: input.recorded_at,
                task_family: input.task_family,
                provider: input.provider,
                harness_digest: input.harness_digest,
                context_pack_digest: input.context_pack_digest,
                event_kind: EVENT_OWNER_REJECTION,
                signal,
                signature,
                evidence_links: input.evidence_links,
            },
        )
    }

    /// Approve a pending proposal as drafted.
    pub fn approve_proposal(
        store: &mut Store,
        project_id: &str,
        proposal_id: &str,
        op_id: &str,
        decided_at: &str,
        comment: Option<&str>,
    ) -> Result<Proposal, CompoundError> {
        decide_proposal(
            store,
            DecisionParams {
                project_id,
                proposal_id,
                op_id,
                decided_at,
                action: OwnerDecisionKind::Approve,
                comment,
                edited_content: None,
            },
        )
    }

    /// Edit a pending proposal's draft artifact and approve it.
    pub fn edit_and_approve_proposal(
        store: &mut Store,
        project_id: &str,
        proposal_id: &str,
        op_id: &str,
        decided_at: &str,
        edited_content: &str,
        comment: Option<&str>,
    ) -> Result<Proposal, CompoundError> {
        validate_non_empty(edited_content, "edited_content must be non-empty")?;
        if contains_bidi_control(edited_content) {
            return Err(CompoundError::Validation(
                "edited artifact content must not contain BiDi control characters",
            ));
        }
        decide_proposal(
            store,
            DecisionParams {
                project_id,
                proposal_id,
                op_id,
                decided_at,
                action: OwnerDecisionKind::EditAndApprove,
                comment,
                edited_content: Some(edited_content),
            },
        )
    }

    /// Decline a pending proposal; its signature will not be proposed again
    /// until genuinely new evidence arrives.
    pub fn decline_proposal(
        store: &mut Store,
        project_id: &str,
        proposal_id: &str,
        op_id: &str,
        decided_at: &str,
        comment: Option<&str>,
    ) -> Result<Proposal, CompoundError> {
        decide_proposal(
            store,
            DecisionParams {
                project_id,
                proposal_id,
                op_id,
                decided_at,
                action: OwnerDecisionKind::Decline,
                comment,
                edited_content: None,
            },
        )
    }
}

struct SignalRecordParams {
    project_id: String,
    op_id: String,
    recorded_at: String,
    task_family: String,
    provider: String,
    harness_digest: String,
    context_pack_digest: String,
    event_kind: &'static str,
    signal: SignalKind,
    signature: NormalizedSignature,
    evidence_links: Vec<EvidenceLink>,
}

struct DecisionParams<'a> {
    project_id: &'a str,
    proposal_id: &'a str,
    op_id: &'a str,
    decided_at: &'a str,
    action: OwnerDecisionKind,
    comment: Option<&'a str>,
    edited_content: Option<&'a str>,
}

fn record_signal(
    store: &mut Store,
    params: SignalRecordParams,
) -> Result<RecordOutcome, CompoundError> {
    let state = CompoundingLoop::load_project_state(store, &params.project_id)?;

    if let Some(existing) = state.records.iter().find(|r| r.op_id == params.op_id) {
        if existing.signature != params.signature || existing.signal != params.signal {
            return Err(CompoundError::OperationConflict(
                "op_id reused with different compounding payload",
            ));
        }
        let sig_id = &existing.signature.signature_id;
        let occurrence_count = state.records_for_signature(sig_id).len() as u64;
        let proposal = state
            .proposals_for_signature(sig_id)
            .into_iter()
            .max_by_key(|item| item.generation)
            .cloned();
        return Ok(RecordOutcome {
            record: existing.clone(),
            occurrence_count,
            proposal,
            proposal_action: ProposalAction::IdempotentReplay,
        });
    }

    let record_id = compute_record_id(&params.project_id, &params.op_id);
    let evidence_links = deduplicate_evidence(&params.evidence_links);
    let mut record = CompoundingRecord {
        record_id: record_id.clone(),
        project_id: params.project_id.clone(),
        op_id: params.op_id.clone(),
        journal_seq: 0,
        recorded_at: params.recorded_at.clone(),
        task_family: params.task_family,
        provider: params.provider,
        harness_digest: params.harness_digest,
        context_pack_digest: params.context_pack_digest,
        signal: params.signal,
        signature: params.signature,
        evidence_links,
    };

    let payload_bytes = encode_json(&record);
    let entity_id = format!("{RECORD_ENTITY_PREFIX}{record_id}");
    let causation_op_id = format!("compound.record/{}", record.op_id);
    let search_text = build_record_search_text(&record);
    let event = store.append(Change {
        project_id: &record.project_id,
        entity_type: EntityType::Receipt,
        entity_id: &entity_id,
        expected_rev: 0,
        kind: params.event_kind,
        at: &record.recorded_at,
        causation_op_id: &causation_op_id,
        complete_step: false,
        payload: &payload_bytes,
        search_text: Some(&search_text),
    })?;
    record.journal_seq = event.seq;

    let mut matching: Vec<&CompoundingRecord> = state
        .records_for_signature(&record.signature.signature_id);
    matching.push(&record);
    let occurrence_count = matching.len() as u64;

    let latest_proposal = state
        .proposals_for_signature(&record.signature.signature_id)
        .into_iter()
        .max_by_key(|item| item.generation);

    match latest_proposal {
        Some(pending) if pending.status == ProposalStatus::PendingReview => {
            let mut updated = pending.clone();
            if !updated.source_record_ids.contains(&record.record_id) {
                updated.source_record_ids.push(record.record_id.clone());
                updated.source_journal_seqs.push(record.journal_seq);
            }
            updated.evidence = merge_evidence(&updated.evidence, &record.evidence_links);
            updated.occurrence_count = updated.source_record_ids.len() as u64;
            updated.updated_at = record.recorded_at.clone();

            let proposal_records: Vec<&CompoundingRecord> = matching
                .iter()
                .copied()
                .filter(|item| updated.source_record_ids.contains(&item.record_id))
                .collect();
            updated.draft = draft_proposal(
                &updated.proposal_id,
                updated.kind,
                &updated.signature,
                &proposal_records,
                &updated.evidence,
            );
            updated.hebrew_review = format_hebrew_summary(
                &updated.proposal_id,
                updated.kind,
                &updated.signature,
                &updated.draft,
                &proposal_records,
                &updated.evidence,
            );

            let prop_bytes = encode_json(&updated);
            let prop_entity_id = format!("{PROPOSAL_ENTITY_PREFIX}{}", updated.proposal_id);
            let prop_op_id = format!(
                "compound.proposal.update/{}/{}",
                record.op_id, updated.proposal_id
            );
            let prop_search = build_proposal_search_text(&updated);
            let prop_event = store.append(Change {
                project_id: &updated.project_id,
                entity_type: EntityType::Receipt,
                entity_id: &prop_entity_id,
                expected_rev: pending.rev,
                kind: EVENT_PROPOSAL_UPDATED,
                at: &record.recorded_at,
                causation_op_id: &prop_op_id,
                complete_step: false,
                payload: &prop_bytes,
                search_text: Some(&prop_search),
            })?;
            updated.rev = prop_event.rev;

            Ok(RecordOutcome {
                record,
                occurrence_count,
                proposal: Some(updated),
                proposal_action: ProposalAction::UpdatedPending,
            })
        }
        Some(declined) if declined.status == ProposalStatus::Declined => {
            let has_new_evidence = record.evidence_links.iter().any(|link| {
                let fingerprint = link.fingerprint();
                !declined
                    .declined_evidence_fingerprints
                    .iter()
                    .any(|seen| seen == &fingerprint)
            });
            if !has_new_evidence {
                return Ok(RecordOutcome {
                    record,
                    occurrence_count,
                    proposal: None,
                    proposal_action: ProposalAction::SuppressedDeclined,
                });
            }

            let generation = declined.generation.saturating_add(1);
            let proposal = persist_new_proposal(
                store,
                &record.project_id,
                &record.op_id,
                &record.recorded_at,
                &record.signature,
                generation,
                &matching,
            )?;
            Ok(RecordOutcome {
                record,
                occurrence_count,
                proposal: Some(proposal),
                proposal_action: ProposalAction::Drafted,
            })
        }
        Some(resolved) => {
            let decided_seq = resolved
                .owner_decision
                .as_ref()
                .map_or(0, |decision| decision.decided_seq);
            let post_approval: Vec<&CompoundingRecord> = matching
                .iter()
                .copied()
                .filter(|item| item.journal_seq > decided_seq)
                .collect();
            if post_approval.len() < OCCURRENCE_THRESHOLD {
                return Ok(RecordOutcome {
                    record,
                    occurrence_count,
                    proposal: None,
                    proposal_action: ProposalAction::None,
                });
            }

            let generation = resolved.generation.saturating_add(1);
            let proposal = persist_new_proposal(
                store,
                &record.project_id,
                &record.op_id,
                &record.recorded_at,
                &record.signature,
                generation,
                &post_approval,
            )?;
            Ok(RecordOutcome {
                record,
                occurrence_count,
                proposal: Some(proposal),
                proposal_action: ProposalAction::Drafted,
            })
        }
        None => {
            if matching.len() < OCCURRENCE_THRESHOLD {
                return Ok(RecordOutcome {
                    record,
                    occurrence_count,
                    proposal: None,
                    proposal_action: ProposalAction::None,
                });
            }
            let proposal = persist_new_proposal(
                store,
                &record.project_id,
                &record.op_id,
                &record.recorded_at,
                &record.signature,
                1,
                &matching,
            )?;
            Ok(RecordOutcome {
                record,
                occurrence_count,
                proposal: Some(proposal),
                proposal_action: ProposalAction::Drafted,
            })
        }
    }
}

fn persist_new_proposal(
    store: &mut Store,
    project_id: &str,
    trigger_op_id: &str,
    created_at: &str,
    signature: &NormalizedSignature,
    generation: u64,
    records: &[&CompoundingRecord],
) -> Result<Proposal, CompoundError> {
    let proposal_id = compute_proposal_id(project_id, &signature.signature_id, generation);
    let kind = select_proposal_kind(signature, records);
    let mut evidence: Vec<EvidenceLink> = Vec::new();
    let mut source_record_ids: Vec<String> = Vec::with_capacity(records.len());
    let mut source_journal_seqs: Vec<i64> = Vec::with_capacity(records.len());
    for record in records {
        source_record_ids.push(record.record_id.clone());
        source_journal_seqs.push(record.journal_seq);
        evidence = merge_evidence(&evidence, &record.evidence_links);
    }

    let draft = draft_proposal(&proposal_id, kind, signature, records, &evidence);
    let hebrew_review =
        format_hebrew_summary(&proposal_id, kind, signature, &draft, records, &evidence);

    let mut proposal = Proposal {
        proposal_id: proposal_id.clone(),
        project_id: project_id.to_owned(),
        rev: 0,
        generation,
        signature: signature.clone(),
        kind,
        status: ProposalStatus::PendingReview,
        draft,
        hebrew_review,
        evidence,
        source_record_ids,
        source_journal_seqs,
        occurrence_count: records.len() as u64,
        created_at: created_at.to_owned(),
        updated_at: created_at.to_owned(),
        owner_decision: None,
        declined_evidence_fingerprints: Vec::new(),
    };

    let bytes = encode_json(&proposal);
    let entity_id = format!("{PROPOSAL_ENTITY_PREFIX}{proposal_id}");
    let causation_op_id = format!("compound.proposal.draft/{trigger_op_id}/{proposal_id}");
    let search_text = build_proposal_search_text(&proposal);
    let event = store.append(Change {
        project_id,
        entity_type: EntityType::Receipt,
        entity_id: &entity_id,
        expected_rev: 0,
        kind: EVENT_PROPOSAL_DRAFTED,
        at: created_at,
        causation_op_id: &causation_op_id,
        complete_step: false,
        payload: &bytes,
        search_text: Some(&search_text),
    })?;
    proposal.rev = event.rev;
    Ok(proposal)
}

fn decide_proposal(
    store: &mut Store,
    params: DecisionParams<'_>,
) -> Result<Proposal, CompoundError> {
    validate_non_empty(params.project_id, "project_id must be non-empty")?;
    validate_non_empty(params.proposal_id, "proposal_id must be non-empty")?;
    validate_op_id(params.op_id)?;
    validate_non_empty(params.decided_at, "decided_at must be non-empty")?;

    let state = CompoundingLoop::load_project_state(store, params.project_id)?;
    let existing = state
        .proposal(params.proposal_id)
        .ok_or_else(|| CompoundError::ProposalNotFound(params.proposal_id.to_owned()))?;

    if let Some(decision) = existing
        .owner_decision
        .as_ref()
        .filter(|decision| decision.op_id == params.op_id)
    {
        if decision.action == params.action
            && decision.edited_content.as_deref() == params.edited_content
            && decision.comment.as_deref() == params.comment
        {
            return Ok(existing.clone());
        }
        return Err(CompoundError::OperationConflict(
            "decision op_id reused with different decision payload",
        ));
    }

    if existing.status != ProposalStatus::PendingReview {
        return Err(CompoundError::InvalidTransition(
            "only pending proposals can be decided",
        ));
    }

    let mut updated = existing.clone();
    updated.updated_at = params.decided_at.to_owned();
    updated.status = match params.action {
        OwnerDecisionKind::Approve => ProposalStatus::Approved,
        OwnerDecisionKind::EditAndApprove => {
            if let Some(edited) = params.edited_content {
                updated.draft.artifact_content = edited.to_owned();
            }
            ProposalStatus::EditedAndApproved
        }
        OwnerDecisionKind::Decline => {
            let mut fingerprints: BTreeSet<String> = updated
                .evidence
                .iter()
                .map(EvidenceLink::fingerprint)
                .collect();
            for record in state.records_for_signature(&updated.signature.signature_id) {
                for link in &record.evidence_links {
                    fingerprints.insert(link.fingerprint());
                }
            }
            updated.declined_evidence_fingerprints = fingerprints.into_iter().collect();
            ProposalStatus::Declined
        }
    };
    updated.owner_decision = Some(OwnerDecision {
        op_id: params.op_id.to_owned(),
        action: params.action,
        decided_at: params.decided_at.to_owned(),
        decided_seq: 0,
        comment: params.comment.map(str::to_owned),
        edited_content: params.edited_content.map(str::to_owned),
    });

    let bytes = encode_json(&updated);
    let entity_id = format!("{PROPOSAL_ENTITY_PREFIX}{}", updated.proposal_id);
    let causation_op_id = format!("compound.proposal.decide/{}", params.op_id);
    let search_text = build_proposal_search_text(&updated);
    let event = store.append(Change {
        project_id: params.project_id,
        entity_type: EntityType::Receipt,
        entity_id: &entity_id,
        expected_rev: existing.rev,
        kind: EVENT_PROPOSAL_DECIDED,
        at: params.decided_at,
        causation_op_id: &causation_op_id,
        complete_step: false,
        payload: &bytes,
        search_text: Some(&search_text),
    })?;
    updated.rev = event.rev;
    if let Some(decision) = updated.owner_decision.as_mut() {
        decision.decided_seq = event.seq;
    }
    Ok(updated)
}

#[allow(clippy::too_many_arguments)]
fn validate_common_fields(
    project_id: &str,
    op_id: &str,
    recorded_at: &str,
    task_family: &str,
    provider: &str,
    harness_digest: &str,
    context_pack_digest: &str,
    step_type: &str,
    evidence_links: &[EvidenceLink],
) -> Result<(), CompoundError> {
    validate_non_empty(project_id, "project_id must be non-empty")?;
    validate_op_id(op_id)?;
    validate_non_empty(recorded_at, "recorded_at must be non-empty")?;
    validate_non_empty(task_family, "task_family must be non-empty")?;
    validate_non_empty(provider, "provider must be non-empty")?;
    validate_non_empty(harness_digest, "harness_digest must be non-empty")?;
    validate_non_empty(context_pack_digest, "context_pack_digest must be non-empty")?;
    validate_non_empty(step_type, "step_type must be non-empty")?;
    if evidence_links.is_empty() {
        return Err(CompoundError::Validation(
            "at least one evidence link is required",
        ));
    }
    for link in evidence_links {
        validate_non_empty(&link.reference, "evidence reference must be non-empty")?;
        validate_non_empty(&link.summary, "evidence summary must be non-empty")?;
    }
    Ok(())
}

fn validate_non_empty(value: &str, message: &'static str) -> Result<(), CompoundError> {
    if value.trim().is_empty() || value.len() > 4096 {
        Err(CompoundError::Validation(message))
    } else {
        Ok(())
    }
}

fn validate_op_id(op_id: &str) -> Result<(), CompoundError> {
    if op_id.trim().is_empty() || op_id.len() > MAX_OP_ID_LEN {
        Err(CompoundError::Validation(
            "op_id must be non-empty and at most 512 bytes",
        ))
    } else {
        Ok(())
    }
}

fn deduplicate_evidence(links: &[EvidenceLink]) -> Vec<EvidenceLink> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::with_capacity(links.len());
    for link in links {
        if seen.insert(link.fingerprint()) {
            out.push(link.clone());
        }
    }
    out
}

fn merge_evidence(existing: &[EvidenceLink], incoming: &[EvidenceLink]) -> Vec<EvidenceLink> {
    let mut seen: BTreeSet<String> = existing.iter().map(EvidenceLink::fingerprint).collect();
    let mut out = existing.to_vec();
    for link in incoming {
        if seen.insert(link.fingerprint()) {
            out.push(link.clone());
        }
    }
    out
}

fn compute_record_id(project_id: &str, op_id: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"KNOBLER compound record v1\0");
    hasher.update((project_id.len() as u64).to_be_bytes());
    hasher.update(project_id.as_bytes());
    hasher.update((op_id.len() as u64).to_be_bytes());
    hasher.update(op_id.as_bytes());
    let digest = hex(&hasher.finalize());
    format!("rec-{}", &digest[..24])
}

fn compute_proposal_id(project_id: &str, signature_id: &str, generation: u64) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"KNOBLER compound proposal v1\0");
    hasher.update((project_id.len() as u64).to_be_bytes());
    hasher.update(project_id.as_bytes());
    hasher.update((signature_id.len() as u64).to_be_bytes());
    hasher.update(signature_id.as_bytes());
    hasher.update(generation.to_be_bytes());
    let digest = hex(&hasher.finalize());
    format!("prop-{}", &digest[..24])
}

fn encode_json<T: Wire>(value: &T) -> Vec<u8> {
    value.encode().to_json().into_bytes()
}

fn decode_json<T: Wire>(bytes: &[u8]) -> Result<T, CompoundError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|error| CompoundError::Codec(format!("invalid UTF-8 payload: {error}")))?;
    let value = Value::parse(text).map_err(CompoundError::Codec)?;
    T::decode(&value).map_err(CompoundError::Codec)
}

fn build_record_search_text(record: &CompoundingRecord) -> String {
    let detail = match &record.signal {
        SignalKind::GateFailure { gate, detail } => format!("{gate} {detail}"),
        SignalKind::OwnerRejection { comment, .. } => comment.clone(),
    };
    truncate_utf8(
        &format!(
            "{} {} {} {} {}",
            record.signature.error_class,
            record.signature.file_kind,
            record.signature.step_type,
            record.provider,
            detail
        ),
        INLINE_LIMIT.min(4096),
    )
}

fn build_proposal_search_text(proposal: &Proposal) -> String {
    truncate_utf8(
        &format!(
            "{} {} {} {}",
            proposal.hebrew_review.title,
            proposal.hebrew_review.what_failed,
            proposal.hebrew_review.what_is_proposed,
            proposal.signature.error_class
        ),
        INLINE_LIMIT.min(4096),
    )
}

fn truncate_utf8(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}
