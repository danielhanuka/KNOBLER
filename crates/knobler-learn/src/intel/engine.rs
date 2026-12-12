//! One technology-intelligence cycle: conditional poll, deterministic judgment,
//! isolated evaluation, Hebrew report, and a phone alert only when the decision
//! token changes. No model is called and no provider process is spawned.

use std::fs;
use std::path::{Path, PathBuf};

use knobler_proto::{Object, Value};

use super::brief::{
    change_line, class_he, evaluation_text, iso_week, logical, observation_text, phone_text,
    weekly_text,
};
use super::catalog::{Pin, PinCatalog};
use super::document::{Snapshot, parse_document};
use super::evaluate::{self, Evaluation};
use super::filter::{self, Judgment, catalog_token};
use super::poll::{PollResponse, Transport};
use super::reader::{self, QuarantineSummary};
use super::replay::{RecordedSession, Replay};
use super::state::{self, CliRecord, Cursor, State, StoredAlert, StoredChange};
use super::types::{
    Finding, FindingClass, IntelError, MAX_BODY, ReplayVerdict, SourceKind, change_id, sha256_hex,
    token_component,
};

/// Durable technology-intelligence loop rooted at a private directory.
#[derive(Clone, Debug)]
pub struct Intel {
    root: PathBuf,
    catalog: PinCatalog,
    state: State,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CycleReport {
    pub polled: usize,
    pub not_modified: usize,
    pub baselined: usize,
    pub changes: Vec<ChangeReport>,
    pub errors: Vec<PinFault>,
    pub alerts_queued: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChangeReport {
    pub pin_id: String,
    pub change_id: String,
    pub token_before: String,
    pub token_after: String,
    pub decision_changed: bool,
    pub findings: Vec<Finding>,
    pub hebrew: String,
    pub worktree: Option<PathBuf>,
    pub evidence_sha256: Option<String>,
    pub base_commit: Option<String>,
    pub summary: Option<QuarantineSummary>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PinFault {
    pub pin_id: String,
    pub code: &'static str,
    pub hebrew: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PhoneAlert {
    pub id: String,
    pub decision_id: String,
    pub before: String,
    pub after: String,
    pub title_he: String,
    pub body_he: String,
    pub at: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HebrewBrief {
    pub week: String,
    pub text: String,
    pub path: PathBuf,
    pub change_count: usize,
    pub decision_changes: usize,
    pub pending_alerts: usize,
}

impl Intel {
    /// Fresh directory with an explicit catalog.
    pub fn create(root: &Path, catalog: PinCatalog) -> Result<Self, IntelError> {
        fs::create_dir_all(root)?;
        let catalog_path = root.join("catalog.txt");
        if catalog_path.exists() {
            return Err(IntelError::Validation("catalog-exists"));
        }
        catalog.save(&catalog_path)?;
        let state = State::default();
        state.save(root)?;
        Ok(Self {
            root: root.to_path_buf(),
            catalog,
            state,
        })
    }

    /// Resume a directory. A missing catalog installs the builtin watch list.
    pub fn open(root: &Path) -> Result<Self, IntelError> {
        fs::create_dir_all(root)?;
        let catalog_path = root.join("catalog.txt");
        let catalog = if catalog_path.exists() {
            PinCatalog::load(&catalog_path)?
        } else {
            let catalog = PinCatalog::builtin();
            catalog.save(&catalog_path)?;
            catalog
        };
        let state = State::load(&root.join("state.txt"))?;
        Ok(Self {
            root: root.to_path_buf(),
            catalog,
            state,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn catalog(&self) -> &PinCatalog {
        &self.catalog
    }

    pub fn decision(&self, id: &str) -> Option<&str> {
        self.state.tokens.get(id).map(String::as_str)
    }

    pub fn active_cli(&self, provider: &str) -> Option<&str> {
        self.state
            .cli
            .get(provider)
            .map(|record| record.active.as_str())
    }

    pub fn candidate_cli(&self, provider: &str) -> Option<(&str, &str)> {
        self.state.cli.get(provider).and_then(|record| {
            if record.candidate.is_empty() {
                None
            } else {
                Some((record.candidate.as_str(), record.status.as_str()))
            }
        })
    }

    pub fn record_session(&mut self, session: RecordedSession) -> Result<(), IntelError> {
        if let Some(existing) = self
            .state
            .sessions
            .iter_mut()
            .find(|item| item.provider == session.provider && item.id == session.id)
        {
            *existing = session;
        } else {
            self.state.sessions.push(session);
        }
        self.state.save(&self.root)
    }

    pub fn run_cycle(
        &mut self,
        transport: &dyn Transport,
        replay: &dyn Replay,
        now: u64,
    ) -> Result<CycleReport, IntelError> {
        let mut next = self.state.clone();
        let mut report = CycleReport {
            polled: 0,
            not_modified: 0,
            baselined: 0,
            changes: Vec::new(),
            errors: Vec::new(),
            alerts_queued: 0,
        };
        for pin in self.catalog.pins() {
            poll_pin(
                &self.root,
                &self.catalog,
                pin,
                transport,
                replay,
                now,
                &mut next,
                &mut report,
            )?;
        }
        next.save(&self.root)?;
        self.state = next;
        Ok(report)
    }

    /// Hebrew brief for the ISO week of `now`. This does not queue a phone alert.
    pub fn weekly_brief(&mut self, now: u64) -> Result<HebrewBrief, IntelError> {
        let week = iso_week(now);
        let relevant: Vec<&StoredChange> = self
            .state
            .changes
            .iter()
            .filter(|change| iso_week(change.at) == week)
            .collect();
        let lines = relevant
            .iter()
            .map(|change| {
                change_line(
                    &change.pin_id,
                    &class_he(change.class),
                    change.changed,
                    &change.after,
                )
            })
            .collect::<Vec<_>>();
        let decision_changes = relevant.iter().filter(|change| change.changed).count();
        let text = weekly_text(&week, &lines, relevant.len(), decision_changes);
        let dir = self.root.join("briefs");
        fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{week}.md"));
        fs::write(&path, &text)?;
        let sha = sha256_hex(text.as_bytes());
        if let Some(existing) = self
            .state
            .briefs
            .iter_mut()
            .find(|brief| brief.week == week)
        {
            existing.sha256 = sha;
            existing.at = now;
        } else {
            self.state.briefs.push(super::state::StoredBrief {
                week: week.clone(),
                sha256: sha,
                at: now,
            });
        }
        self.state.save(&self.root)?;
        Ok(HebrewBrief {
            week,
            text,
            path,
            change_count: relevant.len(),
            decision_changes,
            pending_alerts: self
                .state
                .alerts
                .iter()
                .filter(|alert| alert.pending)
                .count(),
        })
    }

    pub fn phone_alerts(&self) -> Vec<PhoneAlert> {
        self.state
            .alerts
            .iter()
            .filter(|alert| alert.pending)
            .map(PhoneAlert::from_stored)
            .collect()
    }

    pub fn drain_phone_alerts(&mut self) -> Result<Vec<PhoneAlert>, IntelError> {
        let pending = self.phone_alerts();
        for alert in &mut self.state.alerts {
            alert.pending = false;
        }
        self.state.save(&self.root)?;
        Ok(pending)
    }

    /// Activate a candidate CLI only after a passing replay. The version is not
    /// changed when replay failed or never ran.
    pub fn adopt_cli(&mut self, provider: &str, now: u64) -> Result<PhoneAlert, IntelError> {
        let record = self
            .state
            .cli
            .get(provider)
            .ok_or(IntelError::Validation("no-candidate"))?;
        if record.status != "passed" || record.candidate.is_empty() {
            return Err(IntelError::Validation("replay-required"));
        }
        let candidate = record.candidate.clone();
        let pin = self
            .catalog
            .pins()
            .iter()
            .find(|pin| {
                pin.kind == SourceKind::ProviderCli && pin.provider.as_deref() == Some(provider)
            })
            .ok_or(IntelError::Validation("no-candidate"))?;
        let decision_id = pin
            .decision_id
            .clone()
            .ok_or(IntelError::Validation("no-candidate"))?;
        let before = self
            .state
            .tokens
            .get(&decision_id)
            .cloned()
            .unwrap_or_else(|| format!("cli:{}", token_component(&record.active)));
        let after = format!("cli:{}", token_component(&candidate));
        let id = change_id(provider, &before, &after);
        {
            let record = self
                .state
                .cli
                .get_mut(provider)
                .ok_or(IntelError::Validation("no-candidate"))?;
            record.active = candidate;
            record.candidate.clear();
            record.status.clear();
        }
        self.state.tokens.insert(decision_id.clone(), after.clone());
        let (title, body) = phone_text(&decision_id, &before, &after);
        let alert = StoredAlert {
            id: format!("alert-{id}"),
            decision_id: decision_id.clone(),
            before: before.clone(),
            after: after.clone(),
            at: now,
            pending: true,
        };
        if !self.state.alerts.iter().any(|item| item.id == alert.id) {
            self.state.alerts.push(alert);
        }
        if !self.state.changes.iter().any(|item| item.id == id) {
            self.state.changes.push(StoredChange {
                id: id.clone(),
                pin_id: pin.id.clone(),
                class: FindingClass::Cli,
                codes: "adopt".into(),
                before: before.clone(),
                after: after.clone(),
                changed: true,
                worktree: String::new(),
                evidence: String::new(),
                replay: "pass".into(),
                at: now,
            });
        }
        self.state.save(&self.root)?;
        Ok(PhoneAlert {
            id: format!("alert-{id}"),
            decision_id,
            before,
            after,
            title_he: title,
            body_he: body,
            at: now,
        })
    }
}

impl PhoneAlert {
    fn from_stored(alert: &StoredAlert) -> Self {
        let (title, body) = phone_text(&alert.decision_id, &alert.before, &alert.after);
        Self {
            id: alert.id.clone(),
            decision_id: alert.decision_id.clone(),
            before: alert.before.clone(),
            after: alert.after.clone(),
            title_he: title,
            body_he: body,
            at: alert.at,
        }
    }
}

fn poll_pin(
    root: &Path,
    catalog: &PinCatalog,
    pin: &Pin,
    transport: &dyn Transport,
    replay: &dyn Replay,
    now: u64,
    next: &mut State,
    report: &mut CycleReport,
) -> Result<(), IntelError> {
    report.polled += 1;
    let cursor = next.cursors.get(&pin.id).cloned();
    let etag = cursor.as_ref().and_then(|item| {
        if item.etag.is_empty() {
            None
        } else {
            Some(item.etag.as_str())
        }
    });
    let response = match transport.conditional_get(&pin.url, etag) {
        Ok(response) => response,
        Err(error) => {
            push_fault(report, &pin.id, error.code(), error.hebrew());
            return Ok(());
        }
    };
    if response.status == 304 {
        report.not_modified += 1;
        return Ok(());
    }
    if response.status != 200 {
        push_fault(
            report,
            &pin.id,
            "status",
            IntelError::Transport {
                code: "status",
                detail: response.status.to_string(),
            }
            .hebrew(),
        );
        return Ok(());
    }
    if response.body.len() > MAX_BODY {
        push_fault(
            report,
            &pin.id,
            "too-large",
            IntelError::Transport {
                code: "too-large",
                detail: String::new(),
            }
            .hebrew(),
        );
        return Ok(());
    }
    if response
        .etag
        .as_deref()
        .is_some_and(|value| value.bytes().any(|byte| byte < 0x20))
    {
        push_fault(
            report,
            &pin.id,
            "header",
            IntelError::Transport {
                code: "header",
                detail: String::new(),
            }
            .hebrew(),
        );
        return Ok(());
    }
    let digest = sha256_hex(&response.body);
    if cursor.as_ref().is_some_and(|item| item.digest == digest) {
        next.cursors.insert(
            pin.id.clone(),
            Cursor {
                etag: response.etag.unwrap_or_default(),
                digest,
                at: now,
            },
        );
        report.not_modified += 1;
        return Ok(());
    }
    let current = parse_document(&response.body);
    let previous = previous_snapshot(root, next, pin);
    let establishing = cursor.is_none();
    let verdict = cli_verdict(pin, &previous, &current, &next.sessions, replay);
    let judgment = filter::judge(pin, catalog, &previous, &current, &verdict);
    let before = pin.decision_id.as_ref().map(|id| {
        next.tokens
            .get(id)
            .cloned()
            .unwrap_or_else(|| catalog_token(pin, catalog))
    });
    let decision_changed = before
        .as_ref()
        .is_some_and(|token| token != &judgment.token);
    if decision_changed {
        match evaluate_change(
            root,
            pin,
            &previous,
            &response,
            &digest,
            &judgment,
            before.as_deref().unwrap_or(""),
            &verdict,
            now,
        ) {
            Ok(change) => {
                if let Some(id) = &pin.decision_id {
                    next.tokens.insert(id.clone(), judgment.token.clone());
                    if queue_alert(
                        next,
                        id,
                        &change.token_before,
                        &change.token_after,
                        &change.change_id,
                        now,
                    ) {
                        report.alerts_queued += 1;
                    }
                }
                if pin.kind == SourceKind::ProviderCli {
                    remember_cli(next, pin, &verdict);
                }
                store_cursor_and_body(root, next, pin, &response, &digest, now)?;
                if !next.changes.iter().any(|item| item.id == change.change_id) {
                    next.changes.push(stored_from(&change, now));
                }
                report.changes.push(change);
            }
            Err(error) => push_fault(report, &pin.id, error.code(), error.hebrew()),
        }
        return Ok(());
    }
    if establishing {
        if let Some(id) = &pin.decision_id {
            next.tokens
                .entry(id.clone())
                .or_insert_with(|| judgment.token.clone());
        }
        if pin.kind == SourceKind::ProviderCli {
            remember_cli(next, pin, &verdict);
        }
        store_cursor_and_body(root, next, pin, &response, &digest, now)?;
        report.baselined += 1;
        return Ok(());
    }
    let summary = reader::summarize(&pin.url, &response.body);
    let note = if judgment
        .findings
        .iter()
        .any(|finding| finding.code == "unrelated")
    {
        "נמצאה הודעת אבטחה שאינה על מקור מוצמד."
    } else {
        "התוכן השתנה בלי שינוי בהחלטה."
    };
    let hebrew = observation_text(&pin.id, note, &summary.excerpt);
    let id = change_id(&pin.id, previous.digest.as_str(), &digest);
    let change = ChangeReport {
        pin_id: pin.id.clone(),
        change_id: id.clone(),
        token_before: before.unwrap_or_else(|| "note".into()),
        token_after: judgment.token.clone(),
        decision_changed: false,
        findings: judgment.findings.clone(),
        hebrew,
        worktree: None,
        evidence_sha256: None,
        base_commit: None,
        summary: Some(summary),
    };
    if !next.changes.iter().any(|item| item.id == id) {
        next.changes.push(stored_from(&change, now));
    }
    store_cursor_and_body(root, next, pin, &response, &digest, now)?;
    report.changes.push(change);
    Ok(())
}

fn evaluate_change(
    root: &Path,
    pin: &Pin,
    previous: &Snapshot,
    response: &PollResponse,
    digest: &str,
    judgment: &Judgment,
    before: &str,
    verdict: &ReplayVerdict,
    _now: u64,
) -> Result<ChangeReport, IntelError> {
    let previous_digest = if previous.catalog_marker() {
        "catalog"
    } else {
        previous.digest.as_str()
    };
    let id = change_id(&pin.id, previous_digest, digest);
    let proposal = format!("proposal-{id}");
    let summary = reader::summarize(&pin.url, &response.body);
    let class = filter::primary_class(&judgment.findings);
    let planned = root.join("evaluations").join(&id).join("tree");
    let before_bytes = if previous.catalog_marker() {
        pin.baseline_document().into_bytes()
    } else {
        fs::read(state::body_path(root, &pin.id, &previous.digest)?)?
    };
    let findings_txt = findings_text(&judgment.findings);
    let replay_txt = replay_text(pin, verdict);
    let report_json = report_json(
        pin,
        &id,
        &proposal,
        before,
        &judgment.token,
        &judgment.findings,
        verdict,
        &before_bytes,
        &response.body,
        &summary,
    );
    let evidence = sha256_hex(report_json.as_bytes());
    let hebrew = evaluation_text(
        &pin.id,
        &class_he(class),
        before,
        &judgment.token,
        &planned.display().to_string(),
        &evidence,
        &proposal,
    );
    let files = [
        ("PIN.txt", pin_text(pin).into_bytes()),
        ("BEFORE.txt", before_bytes),
        ("AFTER.txt", response.body.clone()),
        ("FINDINGS.txt", findings_txt.into_bytes()),
        ("REPLAY.txt", replay_txt.into_bytes()),
        ("evidence/excerpt.txt", summary.excerpt.as_bytes().to_vec()),
        ("evidence/report.json", report_json.into_bytes()),
        ("evidence/REPORT.md", hebrew.as_bytes().to_vec()),
    ];
    let owned: Vec<(&str, Vec<u8>)> = files
        .iter()
        .map(|(name, bytes)| (*name, bytes.clone()))
        .collect();
    let refs: Vec<(&str, &[u8])> = owned
        .iter()
        .map(|(name, bytes)| (*name, bytes.as_slice()))
        .collect();
    let evaluation: Evaluation = evaluate::evaluate(root, &id, &refs)?;
    Ok(ChangeReport {
        pin_id: pin.id.clone(),
        change_id: id,
        token_before: before.to_string(),
        token_after: judgment.token.clone(),
        decision_changed: true,
        findings: judgment.findings.clone(),
        hebrew,
        worktree: Some(evaluation.worktree),
        evidence_sha256: Some(evaluation.evidence_sha256),
        base_commit: Some(evaluation.base_commit),
        summary: Some(summary),
    })
}

#[allow(clippy::too_many_arguments)] // one argument per report field, all borrowed
fn report_json(
    pin: &Pin,
    change_id: &str,
    proposal: &str,
    before: &str,
    after: &str,
    findings: &[Finding],
    verdict: &ReplayVerdict,
    before_bytes: &[u8],
    after_bytes: &[u8],
    summary: &QuarantineSummary,
) -> String {
    let mut object = Object::new();
    let mut put = |key: &str, value: Value| {
        object.insert(key.to_string(), value);
    };
    put("pin_id", Value::String(logical(&pin.id)));
    put("change_id", Value::String(logical(change_id)));
    put("proposal_id", Value::String(logical(proposal)));
    put("decision_before", Value::String(logical(before)));
    put("decision_after", Value::String(logical(after)));
    put("decision_changed", Value::Bool(true));
    put("isolation", Value::String("git-worktree".into()));
    put("replay", Value::String(logical(&verdict.code())));
    put("before_sha256", Value::String(sha256_hex(before_bytes)));
    put("after_sha256", Value::String(sha256_hex(after_bytes)));
    put(
        "excerpt_sha256",
        Value::String(sha256_hex(summary.excerpt.as_bytes())),
    );
    put("tainted", Value::Bool(summary.tainted));
    put(
        "reader_capabilities",
        Value::Number(summary.capability_count.to_string()),
    );
    put(
        "followed_urls",
        Value::Number(summary.followed_urls.to_string()),
    );
    let items = findings
        .iter()
        .map(|finding| {
            Value::String(format!(
                "{}:{}:{}",
                finding.class.as_str(),
                logical(&finding.code),
                logical(&finding.detail)
            ))
        })
        .collect();
    put("findings", Value::Array(items));
    Value::Object(object).to_json()
}

fn pin_text(pin: &Pin) -> String {
    format!(
        "id {}\nkind {}\nurl {}\ndecision {}\nlicense {}\ncommit {}\nversion {}\nprotocol {}\npackage {}\nprovider {}\n",
        logical(&pin.id),
        pin.kind.as_str(),
        logical(&pin.url),
        logical(pin.decision_id.as_deref().unwrap_or("-")),
        logical(pin.license.as_deref().unwrap_or("-")),
        logical(pin.commit.as_deref().unwrap_or("-")),
        logical(pin.version.as_deref().unwrap_or("-")),
        logical(pin.protocol.as_deref().unwrap_or("-")),
        logical(pin.package.as_deref().unwrap_or("-")),
        logical(pin.provider.as_deref().unwrap_or("-")),
    )
}

fn findings_text(findings: &[Finding]) -> String {
    let mut out = String::new();
    for finding in findings {
        out.push_str(finding.class.as_str());
        out.push(' ');
        out.push_str(&logical(&finding.code));
        out.push(' ');
        out.push_str(&logical(&finding.detail).replace(['\n', '\r'], " "));
        out.push('\n');
    }
    out
}

fn replay_text(pin: &Pin, verdict: &ReplayVerdict) -> String {
    match verdict {
        ReplayVerdict::NotRequired => "replay not-required\n".into(),
        ReplayVerdict::Passed { version } => format!(
            "provider {}\ncandidate {}\nverdict pass\nactive-unchanged {}\n",
            logical(pin.provider.as_deref().unwrap_or("-")),
            logical(version),
            logical(pin.version.as_deref().unwrap_or("-"))
        ),
        ReplayVerdict::Failed {
            version,
            session,
            reason,
        } => format!(
            "provider {}\ncandidate {}\nsession {}\nverdict fail\nreason {}\nactive-unchanged {}\n",
            logical(pin.provider.as_deref().unwrap_or("-")),
            logical(version),
            logical(session),
            logical(reason),
            logical(pin.version.as_deref().unwrap_or("-"))
        ),
    }
}

fn stored_from(change: &ChangeReport, now: u64) -> StoredChange {
    StoredChange {
        id: change.change_id.clone(),
        pin_id: change.pin_id.clone(),
        class: filter::primary_class(&change.findings),
        codes: change
            .findings
            .iter()
            .map(|finding| finding.code.as_str())
            .collect::<Vec<_>>()
            .join(","),
        before: change.token_before.clone(),
        after: change.token_after.clone(),
        changed: change.decision_changed,
        worktree: change
            .worktree
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_default(),
        evidence: change.evidence_sha256.clone().unwrap_or_default(),
        replay: change
            .findings
            .iter()
            .find(|finding| finding.class == FindingClass::Cli)
            .map(|finding| finding.code.clone())
            .unwrap_or_else(|| "-".into()),
        at: now,
    }
}

fn previous_snapshot(root: &Path, state: &State, pin: &Pin) -> Snapshot {
    if let Some(cursor) = state.cursors.get(&pin.id) {
        if let Ok(path) = state::body_path(root, &pin.id, &cursor.digest) {
            if let Ok(bytes) = fs::read(&path) {
                if sha256_hex(&bytes) == cursor.digest {
                    return parse_document(&bytes);
                }
            }
        }
    }
    pin.catalog_snapshot()
}

fn cli_verdict(
    pin: &Pin,
    previous: &Snapshot,
    current: &Snapshot,
    sessions: &[RecordedSession],
    replay: &dyn Replay,
) -> ReplayVerdict {
    if pin.kind != SourceKind::ProviderCli {
        return ReplayVerdict::NotRequired;
    }
    let pinned = previous
        .field("version")
        .or(pin.version.as_deref())
        .unwrap_or("-");
    let version = current.field("version").unwrap_or(pinned);
    if version == pinned {
        return ReplayVerdict::NotRequired;
    }
    let provider = pin.provider.as_deref().unwrap_or("");
    let matched: Vec<&RecordedSession> = sessions
        .iter()
        .filter(|session| session.provider == provider)
        .collect();
    if matched.is_empty() {
        return ReplayVerdict::Failed {
            version: version.to_string(),
            session: "-".into(),
            reason: "no-sessions".into(),
        };
    }
    for session in matched {
        match replay.replay(provider, version, session) {
            Ok(bytes) if sha256_hex(&bytes) == session.response_sha256 => {}
            Ok(_) => {
                return ReplayVerdict::Failed {
                    version: version.to_string(),
                    session: session.id.clone(),
                    reason: "digest-mismatch".into(),
                };
            }
            Err(_) => {
                return ReplayVerdict::Failed {
                    version: version.to_string(),
                    session: session.id.clone(),
                    reason: "replay-error".into(),
                };
            }
        }
    }
    ReplayVerdict::Passed {
        version: version.to_string(),
    }
}

fn remember_cli(next: &mut State, pin: &Pin, verdict: &ReplayVerdict) {
    let Some(provider) = pin.provider.clone() else {
        return;
    };
    let active = pin.version.clone().unwrap_or_else(|| "-".into());
    let record = next.cli.entry(provider).or_insert_with(|| CliRecord {
        active: active.clone(),
        candidate: String::new(),
        status: String::new(),
    });
    match verdict {
        ReplayVerdict::Passed { version } => {
            record.candidate = version.clone();
            record.status = "passed".into();
        }
        ReplayVerdict::Failed { version, .. } => {
            record.candidate = version.clone();
            record.status = "failed".into();
        }
        ReplayVerdict::NotRequired => {}
    }
}

fn store_cursor_and_body(
    root: &Path,
    next: &mut State,
    pin: &Pin,
    response: &PollResponse,
    digest: &str,
    now: u64,
) -> Result<(), IntelError> {
    let path = state::body_path(root, &pin.id, digest)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    if !path.exists() {
        fs::write(&path, &response.body)?;
    }
    next.cursors.insert(
        pin.id.clone(),
        Cursor {
            etag: response.etag.clone().unwrap_or_default(),
            digest: digest.to_string(),
            at: now,
        },
    );
    Ok(())
}

fn queue_alert(
    next: &mut State,
    decision_id: &str,
    before: &str,
    after: &str,
    change_id: &str,
    at: u64,
) -> bool {
    let id = format!("alert-{change_id}");
    if next.alerts.iter().any(|alert| alert.id == id) {
        return false;
    }
    next.alerts.push(StoredAlert {
        id,
        decision_id: decision_id.to_string(),
        before: before.to_string(),
        after: after.to_string(),
        at,
        pending: true,
    });
    true
}

fn push_fault(report: &mut CycleReport, pin_id: &str, code: &'static str, hebrew: String) {
    report.errors.push(PinFault {
        pin_id: pin_id.to_string(),
        code,
        hebrew,
    });
}
