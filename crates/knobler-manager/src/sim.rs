//! Sim planner and critic: deterministic, spend nothing. They stand in for model sessions
//! while the manager is developed on the sim provider (T26).

use crate::critique::{Critic, Critique, Finding, structural_findings, verdict_of};
use crate::intake::Goal;
use crate::models::Family;
use crate::plan::{Acceptance, Boundary, Budget, Plan, PlanDraft, Step};

pub trait Planner {
    fn family(&self) -> Family;
    /// `feedback` carries blocking critique findings and deviations from earlier revisions.
    fn draft(&self, goal: &Goal, feedback: &[String]) -> PlanDraft;
}

pub struct SimPlanner {
    pub family: Family,
    /// Seed a plan with a vacuous acceptance on the first draft, to exercise the critic.
    pub seed_weak_first_draft: bool,
}

impl SimPlanner {
    pub fn new(family: &str) -> Self {
        Self {
            family: Family::of_vendor(family),
            seed_weak_first_draft: false,
        }
    }
}

impl Planner for SimPlanner {
    fn family(&self) -> Family {
        self.family.clone()
    }

    fn draft(&self, goal: &Goal, feedback: &[String]) -> PlanDraft {
        let weak = self.seed_weak_first_draft && feedback.is_empty();
        let mut steps: Vec<Step> = vec![];
        for (i, clause) in goal.clauses().into_iter().enumerate() {
            let id = format!("S{}", i + 1);
            let acceptance = if weak && i == 0 {
                Acceptance::Command("true".into())
            } else if clause.contains("מכשיר") || clause.to_ascii_lowercase().contains("device")
            {
                Acceptance::ManualEvidence(format!("evidence/{id}/DEVICE.md"))
            } else {
                Acceptance::Command(format!("scripts/check.sh {id}"))
            };
            steps.push(Step {
                id: id.clone(),
                title: clause,
                specialist: "COR".into(),
                depends_on: if i == 0 {
                    vec![]
                } else {
                    vec![format!("S{i}")]
                },
                paths: vec![format!("work/{id}/x")],
                acceptance,
                evidence: format!("evidence/{id}/REPORT.md"),
            });
        }
        // Each deviation adds an explicit recovery step so a re-plan is visible in the diff.
        for (j, note) in feedback
            .iter()
            .filter(|n| n.starts_with("deviation:"))
            .enumerate()
        {
            let id = format!("R{}", j + 1);
            let dep = steps.last().map(|s| s.id.clone()).into_iter().collect();
            steps.push(Step {
                id: id.clone(),
                title: format!(
                    "טיפול בסטייה: {}",
                    note.trim_start_matches("deviation:").trim()
                ),
                specialist: "COR".into(),
                depends_on: dep,
                paths: vec![format!("work/{id}/x")],
                acceptance: Acceptance::Command(format!("scripts/check.sh {id}")),
                evidence: format!("evidence/{id}/REPORT.md"),
            });
        }
        PlanDraft {
            boundary: Boundary {
                write_paths: vec!["work/**".into()],
                network: false,
            },
            steps,
            budget: Budget {
                usd_cents: 0,
                max_sessions: 4,
                max_minutes: 60,
            },
        }
    }
}

pub struct SimCritic {
    pub family: Family,
}

impl SimCritic {
    pub fn new(family: &str) -> Self {
        Self {
            family: Family::of_vendor(family),
        }
    }
}

impl Critic for SimCritic {
    fn family(&self) -> Family {
        self.family.clone()
    }

    fn review(&self, plan: &Plan) -> Critique {
        let mut findings: Vec<Finding> = structural_findings(plan);
        if plan.steps.len() > 8 {
            findings.push(Finding {
                step: None,
                text: "התוכנית ארוכה; שקלו לפצל".into(),
                blocking: false,
            });
        }
        Critique {
            critic_family: self.family.clone(),
            plan_digest: plan.digest(),
            verdict: verdict_of(&findings),
            findings,
        }
    }
}
