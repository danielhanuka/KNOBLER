//! Journal-backed state for objectives, builds, diagnostics and ticks.
//!
//! Rebuilt from `knobler-store` on every call. Operation IDs are idempotent:
//! a repeated id returns the original record and does not append again.

use knobler_proto::{Value, Wire};
use knobler_store::{Change, EntityType, Store};

use super::types::{
    BuildRecord, DiagnosticReport, ProjectRoutineState, RoutineError, StandingObjective, StoredTick,
};

pub const EVENT_OBJECTIVE: &str = "routine.objective";
pub const EVENT_BUILD: &str = "routine.build";
pub const EVENT_DIAGNOSTIC: &str = "routine.diagnostic";
pub const EVENT_TICK: &str = "routine.tick";

const PAGE_SIZE: u32 = 512;

pub fn load(store: &Store, project_id: &str) -> Result<ProjectRoutineState, RoutineError> {
    let mut state = ProjectRoutineState::empty(project_id.to_owned());
    let mut cursor = 0;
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
            let bytes = store.read_payload(&event.payload)?;
            match event.kind.as_str() {
                EVENT_OBJECTIVE => {
                    let mut objective = decode::<StandingObjective>(&bytes)?;
                    objective.rev = event.rev;
                    if let Some(existing) = state
                        .objectives
                        .iter_mut()
                        .find(|item| item.objective_id == objective.objective_id)
                    {
                        *existing = objective;
                    } else {
                        state.objectives.push(objective);
                    }
                }
                EVENT_BUILD => {
                    let mut build = decode::<BuildRecord>(&bytes)?;
                    build.rev = event.rev;
                    if let Some(existing) = state
                        .builds
                        .iter_mut()
                        .find(|item| item.build_id == build.build_id)
                    {
                        *existing = build;
                    } else {
                        state.builds.push(build);
                    }
                }
                EVENT_DIAGNOSTIC => {
                    let mut report = decode::<DiagnosticReport>(&bytes)?;
                    report.rev = event.rev;
                    if let Some(existing) = state
                        .diagnostics
                        .iter_mut()
                        .find(|item| item.report_id == report.report_id)
                    {
                        *existing = report;
                    } else {
                        state.diagnostics.push(report);
                    }
                }
                EVENT_TICK => {
                    let mut tick = decode::<StoredTick>(&bytes)?;
                    let rev = event.rev;
                    for proposal in &mut tick.outcome.proposals {
                        proposal.rev = rev;
                    }
                    for report in &mut tick.outcome.diagnostics {
                        report.rev = rev;
                        upsert_diagnostic(&mut state, report.clone());
                    }
                    for proposal in &tick.outcome.proposals {
                        if let Some(existing) = state
                            .proposals
                            .iter_mut()
                            .find(|item| item.proposal_id == proposal.proposal_id)
                        {
                            *existing = proposal.clone();
                        } else {
                            state.proposals.push(proposal.clone());
                        }
                    }
                    if tick.cursor_updated {
                        state.watch_etag = if tick.etag_present {
                            Some(tick.etag.clone())
                        } else {
                            None
                        };
                        state.watch_digest = Some(tick.local_digest.clone());
                    }
                    state.ticks.push(tick);
                }
                _ => {}
            }
        }
    }
    Ok(state)
}

fn upsert_diagnostic(state: &mut ProjectRoutineState, report: DiagnosticReport) {
    if let Some(existing) = state
        .diagnostics
        .iter_mut()
        .find(|item| item.report_id == report.report_id)
    {
        *existing = report;
    } else {
        state.diagnostics.push(report);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn append_record<T: Wire>(
    store: &mut Store,
    project_id: &str,
    entity_id: &str,
    expected_rev: i64,
    kind: &str,
    at: &str,
    op_id: &str,
    record: &T,
    search_text: &str,
) -> Result<i64, RoutineError> {
    let bytes = encode(record);
    let search = clip(search_text, 500);
    let event = store.append(Change {
        project_id,
        entity_type: EntityType::Receipt,
        entity_id,
        expected_rev,
        kind,
        at,
        causation_op_id: op_id,
        complete_step: false,
        payload: &bytes,
        search_text: Some(&search),
    })?;
    Ok(event.rev)
}

fn encode<T: Wire>(value: &T) -> Vec<u8> {
    value.encode().to_json().into_bytes()
}

fn decode<T: Wire>(bytes: &[u8]) -> Result<T, RoutineError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|error| RoutineError::Codec(format!("invalid UTF-8 payload: {error}")))?;
    let value = Value::parse(text).map_err(RoutineError::Codec)?;
    T::decode(&value).map_err(RoutineError::Codec)
}

fn clip(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}
