//! Merge queue (ORC-03). A finished specialist result is not on the integration branch
//! until its diff has been replayed onto the current revision and its gates have passed.
//! The specialist does not decide DONE.

use std::collections::BTreeMap;

use crate::plan::{Step, grant_covers};
use crate::tree::{self, DiffOp, FileTree};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GatePhase {
    /// The specialist's own tree, before the result is eligible to land.
    Alone,
    /// The same diff replayed onto the current integration branch.
    Queue,
}

pub trait GateRunner {
    fn rerun(&self, phase: GatePhase, step: &Step, tree: &FileTree) -> Result<(), String>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntegrationBranch {
    pub rev: u64,
    pub files: FileTree,
    pub landed: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Finished {
    pub step: Step,
    pub provider: String,
    pub base_rev: u64,
    pub base: FileTree,
    pub diff: BTreeMap<String, DiffOp>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueDecision {
    pub step: String,
    pub provider: String,
    pub from_rev: u64,
    /// Integration revision the diff was replayed onto.
    pub onto_rev: u64,
    pub landed: bool,
    pub reason: String,
    /// `Some` when the gate runner actually ran. `None` when the queue refused earlier.
    pub gate_passed: Option<bool>,
}

#[derive(Default)]
pub struct MergeQueue {
    items: Vec<Finished>,
}

impl MergeQueue {
    pub fn push(&mut self, item: Finished) {
        self.items.push(item);
    }

    /// Land in step-id order. A failure leaves the branch unchanged for that item.
    pub fn drain(
        &mut self,
        branch: &mut IntegrationBranch,
        runner: &dyn GateRunner,
    ) -> Vec<QueueDecision> {
        let mut items = std::mem::take(&mut self.items);
        items.sort_by(|a, b| a.step.id.cmp(&b.step.id));
        let mut decisions = vec![];
        for item in items {
            let onto_rev = branch.rev;
            let provider = item.provider.clone();
            let step_id = item.step.id.clone();
            let from_rev = item.base_rev;
            if let Some(path) = diff_scope_violation(&item.step, &item.diff) {
                decisions.push(QueueDecision {
                    step: step_id,
                    provider,
                    from_rev,
                    onto_rev,
                    landed: false,
                    reason: format!("הנתיב {path} מחוץ להרשאת הצעד"),
                    gate_passed: Some(false),
                });
                continue;
            }
            let conflicted = tree::conflicts(&item.base, &branch.files, &item.diff);
            if !conflicted.is_empty() {
                decisions.push(QueueDecision {
                    step: step_id,
                    provider,
                    from_rev,
                    onto_rev,
                    landed: false,
                    reason: format!("התנגשות בנתיבים {}", conflicted.join(",")),
                    gate_passed: None,
                });
                continue;
            }
            let tree = tree::apply(&branch.files, &item.diff);
            match runner.rerun(GatePhase::Queue, &item.step, &tree) {
                Ok(()) => {
                    branch.files = tree;
                    branch.rev += 1;
                    branch.landed.push(step_id.clone());
                    decisions.push(QueueDecision {
                        step: step_id,
                        provider,
                        from_rev,
                        onto_rev,
                        landed: true,
                        reason: String::new(),
                        gate_passed: Some(true),
                    });
                }
                Err(reason) => {
                    decisions.push(QueueDecision {
                        step: step_id,
                        provider,
                        from_rev,
                        onto_rev,
                        landed: false,
                        reason,
                        gate_passed: Some(false),
                    });
                }
            }
        }
        decisions
    }
}

pub fn diff_scope_violation(step: &Step, diff: &BTreeMap<String, DiffOp>) -> Option<String> {
    diff.keys()
        .find(|path| !step.paths.iter().any(|grant| grant_covers(grant, path)))
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::Acceptance;
    use crate::tree::DiffOp;

    struct Allow;

    impl GateRunner for Allow {
        fn rerun(&self, _: GatePhase, _: &Step, _: &FileTree) -> Result<(), String> {
            Ok(())
        }
    }

    fn step() -> Step {
        Step {
            id: "A".into(),
            title: "הערה".into(),
            specialist: "SPEC".into(),
            depends_on: vec![],
            paths: vec!["work/note".into()],
            acceptance: Acceptance::Command("check A".into()),
            evidence: "evidence/A/REPORT.md".into(),
        }
    }

    #[test]
    fn a_diff_outside_the_step_grant_does_not_land() {
        let mut queue = MergeQueue::default();
        let mut diff = BTreeMap::new();
        diff.insert("work/other".into(), DiffOp::Write("x".into()));
        queue.push(Finished {
            step: step(),
            provider: "claude".into(),
            base_rev: 1,
            base: FileTree::new(),
            diff,
        });
        let mut branch = IntegrationBranch {
            rev: 1,
            files: FileTree::new(),
            landed: vec![],
        };
        let decisions = queue.drain(&mut branch, &Allow);
        assert_eq!(decisions.len(), 1);
        assert!(!decisions[0].landed);
        assert_eq!(decisions[0].provider, "claude");
        assert!(branch.files.is_empty());
        assert!(branch.landed.is_empty());
        assert_eq!(branch.rev, 1);
    }
}
