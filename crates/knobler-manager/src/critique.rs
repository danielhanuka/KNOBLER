//! Independent plan critique (ORC-09): a model of a different family than the planner reviews
//! every plan before the owner sees it.

use crate::models::Family;
use crate::plan::{Acceptance, Plan};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Sound,
    Concerns,
    Reject,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub step: Option<String>,
    pub text: String,
    pub blocking: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Critique {
    pub critic_family: Family,
    pub plan_digest: String,
    pub verdict: Verdict,
    pub findings: Vec<Finding>,
}

pub trait Critic {
    fn family(&self) -> Family;
    fn review(&self, plan: &Plan) -> Critique;
}

/// Acceptance commands that prove nothing.
const VACUOUS: &[&str] = &["true", ":", "exit 0", "echo ok", "echo done"];

/// Deterministic structural critic used on the sim provider and as a floor for real critics:
/// it rejects vacuous acceptance and flags steps with no evidence or no dependencies on a
/// verifying step.
pub fn structural_findings(plan: &Plan) -> Vec<Finding> {
    let mut f = vec![];
    for s in &plan.steps {
        if let Acceptance::Command(c) = &s.acceptance {
            if VACUOUS.contains(&c.trim()) {
                f.push(Finding {
                    step: Some(s.id.clone()),
                    text: format!("בדיקת הקבלה \"{c}\" אינה מוכיחה דבר"),
                    blocking: true,
                });
            }
        }
        if s.evidence.trim().is_empty() {
            f.push(Finding {
                step: Some(s.id.clone()),
                text: "אין ראיה מוגדרת לשלב".into(),
                blocking: false,
            });
        }
    }
    f
}

pub fn verdict_of(findings: &[Finding]) -> Verdict {
    if findings.iter().any(|f| f.blocking) {
        Verdict::Reject
    } else if findings.is_empty() {
        Verdict::Sound
    } else {
        Verdict::Concerns
    }
}
