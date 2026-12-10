use knobler_store::{Change, EntityType, Store};

use crate::activate::ReconcileReport;
use crate::hooks::GateReport;
use crate::manifest::EffectiveManifest;
use crate::model::{Error, Result, SCHEMA_VERSION, is_hex64, valid_label};

/// One dispatch. `imported_instructions` is untrusted text. It is not part of
/// the manifest and cannot enable a hook.
pub struct DispatchRequest<'a> {
    pub project_id: &'a str,
    pub dispatch_id: &'a str,
    pub at: &'a str,
    pub imported_instructions: &'a str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DispatchReceipt {
    pub project_id: String,
    pub dispatch_id: String,
    pub at: String,
    pub harness_manifest_digest: String,
    pub journal_seq: i64,
    pub body: String,
}

#[derive(Clone, Debug)]
pub struct DispatchOutcome {
    pub receipt: DispatchReceipt,
    pub manifest: EffectiveManifest,
    pub reconcile: ReconcileReport,
    pub gate: GateReport,
}

/// The digest line of a receipt body, when it is 64 hexadecimal characters.
pub fn receipt_digest(body: &str) -> Option<&str> {
    let line = body
        .lines()
        .find_map(|line| line.strip_prefix("harness_manifest_digest "))?;
    is_hex64(line).then_some(line)
}

pub(crate) fn validate(request: &DispatchRequest<'_>) -> Result<()> {
    if !valid_label(request.project_id)
        || !valid_label(request.dispatch_id)
        || !valid_label(request.at)
        || request.project_id.contains('/')
        || request.dispatch_id.contains('/')
    {
        return Err(Error::Invalid(
            "dispatch identity is empty or not a single visible token".into(),
        ));
    }
    Ok(())
}

pub(crate) fn pin(
    store: &mut Store,
    request: &DispatchRequest<'_>,
    manifest: &EffectiveManifest,
) -> Result<DispatchReceipt> {
    let body = format!(
        "knobler-dispatch-receipt/v1\nharness_manifest_digest {}\nschema {SCHEMA_VERSION}\nentries {}\nproject_id {}\ndispatch_id {}\nat {}\n",
        manifest.digest,
        manifest.entries.len(),
        request.project_id,
        request.dispatch_id,
        request.at
    );
    let operation = format!(
        "harness.dispatch/{}/{}",
        request.project_id, request.dispatch_id
    );
    let event = store.append(Change {
        project_id: request.project_id,
        entity_type: EntityType::Receipt,
        entity_id: request.dispatch_id,
        expected_rev: 0,
        kind: "harness.dispatch",
        at: request.at,
        causation_op_id: &operation,
        complete_step: false,
        payload: body.as_bytes(),
        search_text: Some(&manifest.digest),
    })?;
    let stored = String::from_utf8(store.read_payload(&event.payload)?)
        .map_err(|_| Error::Invalid("receipt is not utf-8".into()))?;
    let shown =
        receipt_digest(&stored).ok_or_else(|| Error::Invalid("receipt has no digest".into()))?;
    if shown != manifest.digest {
        return Err(Error::Invalid(
            "dispatch id reused for a different manifest".into(),
        ));
    }
    Ok(DispatchReceipt {
        project_id: request.project_id.to_owned(),
        dispatch_id: request.dispatch_id.to_owned(),
        at: request.at.to_owned(),
        harness_manifest_digest: shown.to_owned(),
        journal_seq: event.seq,
        body: stored,
    })
}
