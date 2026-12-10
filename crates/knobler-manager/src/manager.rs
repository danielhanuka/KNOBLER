//! The Manager state machine. Propose -> critique -> owner sees the exact revision -> owner
//! approves that revision and digest -> dispatch. Nothing before approval touches a worktree:
//! the Manager holds no filesystem handle at all.

use crate::critique::{Critic, Critique, Verdict};
use crate::intake::{Goal, IntakeError};
use crate::models::Selection;
use crate::plan::{Gate, Plan, PlanError};
use crate::sim::Planner;

pub const MAX_AUTO_REVISIONS: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Proposed,
    Approved,
    Rejected,
    Superseded,
}

#[derive(Clone, Debug)]
pub struct Proposal {
    pub plan: Plan,
    pub critique: Critique,
    pub gates: Vec<Gate>,
    pub status: Status,
    pub digest: String,
    /// Set only by `Manager::present`: the owner was shown exactly this digest.
    presented: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deviation {
    pub step: String,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dispatch {
    pub executor: String,
    pub revision: u32,
    pub digest: String,
    pub steps: Vec<String>,
    pub gates: Vec<Gate>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Intake(IntakeError),
    Plan(PlanError),
    /// Planner and critic share a model family.
    CriticNotIndependent(String),
    NothingProposed,
    /// The owner approved a revision or digest that is not the current one.
    Stale {
        current: u32,
    },
    DigestMismatch,
    CritiqueRejected,
    /// The critique is not bound to this plan digest or not from an independent family.
    CritiqueInvalid,
    NotApproved,
    /// Approval attempted for a revision the owner was never shown.
    NotPresented,
}

pub struct Manager<P: Planner, C: Critic> {
    selection: Selection,
    planner: P,
    critic: C,
    goal: Option<Goal>,
    history: Vec<Proposal>,
    feedback: Vec<String>,
}

impl<P: Planner, C: Critic> Manager<P, C> {
    pub fn new(selection: Selection, planner: P, critic: C) -> Result<Self, Error> {
        let (pf, cf, sf) = (
            planner.family().normalized(),
            critic.family().normalized(),
            selection.family.normalized(),
        );
        if pf.0.is_empty() || cf.0.is_empty() || sf.0.is_empty() || pf == cf || sf == cf {
            return Err(Error::CriticNotIndependent(cf.0));
        }
        Ok(Self {
            selection,
            planner,
            critic,
            goal: None,
            history: vec![],
            feedback: vec![],
        })
    }

    pub fn history(&self) -> &[Proposal] {
        &self.history
    }

    pub fn current(&self) -> Option<&Proposal> {
        self.history.last()
    }

    /// Take a Hebrew goal and produce a critiqued proposal. A critique that rejects triggers
    /// up to MAX_AUTO_REVISIONS revisions before the owner sees anything; the last critique is
    /// always shown, whatever it says.
    pub fn propose(&mut self, goal: &str) -> Result<&Proposal, Error> {
        let goal = Goal::parse(goal).map_err(Error::Intake)?;
        self.supersede_active();
        self.goal = Some(goal);
        self.feedback.clear();
        self.revise_until_sound()
    }

    /// A deviation during execution stops dispatch and re-plans. The new revision needs a
    /// fresh critique and a fresh approval. A failed first proposal leaves a goal and an
    /// empty history; that is not an execution to deviate from.
    pub fn report_deviation(&mut self, d: Deviation) -> Result<&Proposal, Error> {
        if self.goal.is_none() || self.history.is_empty() {
            return Err(Error::NothingProposed);
        }
        self.feedback
            .push(format!("deviation: {} ({})", d.detail, d.step));
        // A deviation halts dispatch on the old plan even if re-planning then fails.
        self.supersede_active();
        self.revise_until_sound()
    }

    fn supersede_active(&mut self) {
        for p in &mut self.history {
            if p.status == Status::Proposed || p.status == Status::Approved {
                p.status = Status::Superseded;
            }
        }
    }

    fn revise_until_sound(&mut self) -> Result<&Proposal, Error> {
        let goal = self.goal.clone().ok_or(Error::NothingProposed)?;
        let mut rounds = 0;
        loop {
            let draft = self.planner.draft(&goal, &self.feedback);
            let revision = self.history.last().map_or(1, |p| p.plan.revision + 1);
            let plan = Plan {
                revision,
                goal: goal.text.clone(),
                executor: self.selection.executor.clone(),
                boundary: draft.boundary,
                steps: draft.steps,
                budget: draft.budget,
            };
            plan.validate().map_err(Error::Plan)?;
            let digest = plan.digest();
            let critique = self.critic.review(&plan);
            let cf = critique.critic_family.normalized();
            if critique.plan_digest != digest
                || cf != self.critic.family().normalized()
                || cf == self.planner.family().normalized()
                || cf == self.selection.family.normalized()
            {
                return Err(Error::CritiqueInvalid);
            }
            self.supersede_active();
            let gates = plan.gates();
            let verdict = critique.verdict;
            let blocking: Vec<String> = critique
                .findings
                .iter()
                .filter(|f| f.blocking)
                .map(|f| format!("critique: {}", f.text))
                .collect();
            self.history.push(Proposal {
                plan,
                critique,
                gates,
                status: Status::Proposed,
                digest,
                presented: false,
            });
            if verdict != Verdict::Reject || rounds >= MAX_AUTO_REVISIONS {
                return Ok(self.history.last().unwrap());
            }
            rounds += 1;
            self.feedback.extend(blocking);
        }
    }

    /// The text the owner reads: the exact revision and digest, the plan and the critique.
    pub fn present(&mut self) -> Result<String, Error> {
        let p = self.history.last_mut().ok_or(Error::NothingProposed)?;
        p.presented = true;
        let p = &*p;
        let mut t = format!(
            "תוכנית גרסה {} (חתימה {})\nמטרה: {}\nמבצע: {}\nגבול כתיבה: {}\nרשת: {}\nתקציב: {} סנט, עד {} הפעלות, עד {} דקות\n",
            p.plan.revision,
            p.digest,
            p.plan.goal,
            p.plan.executor,
            p.plan.boundary.write_paths.join(", "),
            if p.plan.boundary.network {
                "מותרת"
            } else {
                "חסומה"
            },
            p.plan.budget.usd_cents,
            p.plan.budget.max_sessions,
            p.plan.budget.max_minutes
        );
        for s in &p.plan.steps {
            let acc = match &s.acceptance {
                crate::plan::Acceptance::Command(c) => format!("פקודה: {c}"),
                crate::plan::Acceptance::ManualEvidence(m) => format!("ראיה ידנית: {m}"),
            };
            t.push_str(&format!(
                "- {} {} [{}] תלוי ב: {} | {} | ראיה: {} | נתיבים: {}\n",
                s.id,
                s.title,
                s.specialist,
                if s.depends_on.is_empty() {
                    "-".into()
                } else {
                    s.depends_on.join(",")
                },
                acc,
                s.evidence,
                if s.paths.is_empty() {
                    "-".into()
                } else {
                    s.paths.join(", ")
                }
            ));
        }
        t.push_str(&format!(
            "ביקורת ({}): {}\n",
            p.critique.critic_family.0,
            match p.critique.verdict {
                Verdict::Sound => "תקינה",
                Verdict::Concerns => "יש הסתייגויות",
                Verdict::Reject => "נדחתה",
            }
        ));
        for f in &p.critique.findings {
            t.push_str(&format!(
                "  * {}{}\n",
                f.text,
                if f.blocking { " (חוסם)" } else { "" }
            ));
        }
        Ok(t)
    }

    /// Approval names the revision and digest the owner saw.
    pub fn approve(&mut self, revision: u32, digest: &str) -> Result<(), Error> {
        let cur = self.history.last_mut().ok_or(Error::NothingProposed)?;
        if cur.plan.revision != revision || cur.status != Status::Proposed {
            return Err(Error::Stale {
                current: cur.plan.revision,
            });
        }
        if cur.digest != digest {
            return Err(Error::DigestMismatch);
        }
        if !cur.presented {
            return Err(Error::NotPresented);
        }
        if cur.critique.verdict == Verdict::Reject {
            return Err(Error::CritiqueRejected);
        }
        cur.status = Status::Approved;
        Ok(())
    }

    pub fn reject(&mut self) -> Result<(), Error> {
        let cur = self.history.last_mut().ok_or(Error::NothingProposed)?;
        cur.status = Status::Rejected;
        Ok(())
    }

    /// The only way out of the Manager toward execution.
    pub fn dispatch(&self) -> Result<Dispatch, Error> {
        let cur = self.current().ok_or(Error::NothingProposed)?;
        if cur.status != Status::Approved {
            return Err(Error::NotApproved);
        }
        Ok(Dispatch {
            executor: cur.plan.executor.clone(),
            revision: cur.plan.revision,
            digest: cur.digest.clone(),
            steps: cur
                .plan
                .topo_order()
                .map_err(Error::Plan)?
                .iter()
                .map(|s| s.id.clone())
                .collect(),
            gates: cur.gates.clone(),
        })
    }
}
