//! Standing objectives and routines. They only ever produce a goal for the Manager to propose;
//! a routine never dispatches and never writes: the owner still approves each plan revision.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Objective {
    pub id: String,
    /// Hebrew statement of what should stay true.
    pub statement: String,
    /// Command that reports whether it holds (exit 0) or not.
    pub check: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Routine {
    pub id: String,
    pub every_secs: u64,
    pub goal: String,
    pub last_run: Option<u64>,
}

impl Routine {
    pub fn due(&self, now: u64) -> bool {
        match self.last_run {
            None => true,
            Some(t) => now.saturating_sub(t) >= self.every_secs,
        }
    }
}

#[derive(Default)]
pub struct Scheduler {
    pub routines: Vec<Routine>,
    pub objectives: Vec<Objective>,
}

impl Scheduler {
    /// Goals to propose at `now`: due routines, and a repair goal for each objective whose
    /// check failed. `check` runs the command; the caller supplies it so tests need no shell.
    pub fn tick(&mut self, now: u64, check: &mut dyn FnMut(&str) -> bool) -> Vec<String> {
        let mut goals = vec![];
        for r in &mut self.routines {
            if r.due(now) {
                r.last_run = Some(now);
                goals.push(r.goal.clone());
            }
        }
        for o in &self.objectives {
            if !check(&o.check) {
                goals.push(format!("להחזיר את היעד לתוקפו: {}", o.statement));
            }
        }
        goals
    }
}
