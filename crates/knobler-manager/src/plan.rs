//! Plan model (ORC-01). Every step carries an executable acceptance command or an explicit
//! manual-evidence marker, and the gates of the step are derived from it.

use crate::sha256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Acceptance {
    /// Run by the gate runner; exit status 0 is a pass.
    Command(String),
    /// A human or device check; the marker names the evidence file expected.
    ManualEvidence(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub id: String,
    pub title: String,
    pub specialist: String,
    pub depends_on: Vec<String>,
    pub paths: Vec<String>,
    pub acceptance: Acceptance,
    pub evidence: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Budget {
    /// Product runtime spends USD 0 (D-01); this is always 0 and checked.
    pub usd_cents: u32,
    pub max_sessions: u32,
    pub max_minutes: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Boundary {
    pub write_paths: Vec<String>,
    pub network: bool,
}

/// What a Planner returns: everything but the revision, which the Manager owns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanDraft {
    pub boundary: Boundary,
    pub steps: Vec<Step>,
    pub budget: Budget,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GateKind {
    Command(String),
    Manual(String),
    DiffScope(Vec<String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gate {
    pub step: String,
    pub name: String,
    pub kind: GateKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub revision: u32,
    pub goal: String,
    pub executor: String,
    pub boundary: Boundary,
    pub steps: Vec<Step>,
    pub budget: Budget,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanError {
    NoSteps,
    DuplicateStep(String),
    EmptyAcceptance(String),
    UnknownDependency {
        step: String,
        dep: String,
    },
    Cycle(String),
    PathOutsideBoundary {
        step: String,
        path: String,
    },
    NonZeroBudget(u32),
    EmptySpecialist(String),
    /// Empty, absolute, NUL-bearing, `..`-bearing or badly wildcarded path or boundary entry.
    InvalidPath(String),
}

impl Plan {
    pub fn validate(&self) -> Result<(), PlanError> {
        if self.steps.is_empty() {
            return Err(PlanError::NoSteps);
        }
        if self.budget.usd_cents != 0 {
            return Err(PlanError::NonZeroBudget(self.budget.usd_cents));
        }
        for b in &self.boundary.write_paths {
            if !valid_pattern(b) {
                return Err(PlanError::InvalidPath(b.clone()));
            }
        }
        let mut seen: Vec<&str> = vec![];
        for s in &self.steps {
            if seen.contains(&s.id.as_str()) {
                return Err(PlanError::DuplicateStep(s.id.clone()));
            }
            seen.push(&s.id);
            let empty = match &s.acceptance {
                Acceptance::Command(c) | Acceptance::ManualEvidence(c) => c.trim().is_empty(),
            };
            if empty {
                return Err(PlanError::EmptyAcceptance(s.id.clone()));
            }
            if s.specialist.trim().is_empty() {
                return Err(PlanError::EmptySpecialist(s.id.clone()));
            }
            for p in &s.paths {
                if !valid_path(p) {
                    return Err(PlanError::InvalidPath(p.clone()));
                }
                if !self.boundary.write_paths.iter().any(|b| covers(b, p)) {
                    return Err(PlanError::PathOutsideBoundary {
                        step: s.id.clone(),
                        path: p.clone(),
                    });
                }
            }
        }
        for s in &self.steps {
            for d in &s.depends_on {
                if !seen.contains(&d.as_str()) {
                    return Err(PlanError::UnknownDependency {
                        step: s.id.clone(),
                        dep: d.clone(),
                    });
                }
            }
        }
        self.topo_order().map(|_| ())
    }

    /// Dependency order (stable); an error names a step on a cycle.
    pub fn topo_order(&self) -> Result<Vec<&Step>, PlanError> {
        let mut done: Vec<&str> = vec![];
        let mut out = vec![];
        while out.len() < self.steps.len() {
            let next = self.steps.iter().find(|s| {
                !done.contains(&s.id.as_str())
                    && s.depends_on.iter().all(|d| done.contains(&d.as_str()))
            });
            match next {
                Some(s) => {
                    done.push(&s.id);
                    out.push(s);
                }
                None => {
                    let stuck = self
                        .steps
                        .iter()
                        .find(|s| !done.contains(&s.id.as_str()))
                        .unwrap();
                    return Err(PlanError::Cycle(stuck.id.clone()));
                }
            }
        }
        Ok(out)
    }

    /// Gates derived from the acceptance of each step, plus a scope gate when it writes paths.
    pub fn gates(&self) -> Vec<Gate> {
        let mut g = vec![];
        for s in &self.steps {
            let kind = match &s.acceptance {
                Acceptance::Command(c) => GateKind::Command(c.clone()),
                Acceptance::ManualEvidence(m) => GateKind::Manual(m.clone()),
            };
            g.push(Gate {
                step: s.id.clone(),
                name: format!("accept:{}", s.id),
                kind,
            });
            if !s.paths.is_empty() {
                g.push(Gate {
                    step: s.id.clone(),
                    name: format!("diff_scope:{}", s.id),
                    kind: GateKind::DiffScope(s.paths.clone()),
                });
            }
        }
        g
    }

    /// Canonical bytes of the plan; the digest is over exactly this. Every string and list is
    /// length-prefixed. A list count is ended by `;` before the first item's byte length, so a
    /// 1-element list cannot share bytes with an 11-element list.
    pub fn canonical(&self) -> String {
        fn s(t: &mut String, v: &str) {
            t.push_str(&format!("{}:{};", v.len(), v));
        }
        fn l(t: &mut String, v: &[String]) {
            t.push_str(&format!("[{};", v.len()));
            for x in v {
                s(t, x);
            }
            t.push(']');
        }
        let mut t = format!("rev={};", self.revision);
        s(&mut t, &self.goal);
        s(&mut t, &self.executor);
        t.push_str(&format!("net={};", self.boundary.network));
        l(&mut t, &self.boundary.write_paths);
        t.push_str(&format!(
            "budget={}/{}/{};steps={};",
            self.budget.usd_cents,
            self.budget.max_sessions,
            self.budget.max_minutes,
            self.steps.len()
        ));
        for st in &self.steps {
            s(&mut t, &st.id);
            s(&mut t, &st.title);
            s(&mut t, &st.specialist);
            l(&mut t, &st.depends_on);
            l(&mut t, &st.paths);
            match &st.acceptance {
                Acceptance::Command(c) => {
                    t.push_str("cmd;");
                    s(&mut t, c);
                }
                Acceptance::ManualEvidence(m) => {
                    t.push_str("manual;");
                    s(&mut t, m);
                }
            }
            s(&mut t, &st.evidence);
        }
        t
    }

    pub fn digest(&self) -> String {
        sha256::hex(self.canonical().as_bytes())
    }
}

fn valid_path(p: &str) -> bool {
    !p.is_empty()
        && !p.starts_with('/')
        && !p.contains('\0')
        && p.split('/').all(|c| !c.is_empty() && c != "." && c != "..")
}

/// A boundary entry is a path, optionally ending in a whole-segment `*` or `**`.
fn valid_pattern(b: &str) -> bool {
    let base = b
        .strip_suffix("/**")
        .or_else(|| b.strip_suffix("/*"))
        .unwrap_or(b);
    valid_path(base) && !base.contains('*')
}

/// `dir/**` covers any descendant of `dir`. `dir/*` covers only a direct child. A plain entry
/// covers itself and anything under it. Matching is by whole path segments. `/**` is matched
/// before `/*` because `/**` ends in `/*`.
fn covers(boundary: &str, path: &str) -> bool {
    if !valid_pattern(boundary) || !valid_path(path) {
        return false;
    }
    if let Some(base) = boundary.strip_suffix("/**") {
        return path
            .strip_prefix(base)
            .is_some_and(|rest| rest.starts_with('/'));
    }
    if let Some(base) = boundary.strip_suffix("/*") {
        return path.strip_prefix(base).is_some_and(|rest| {
            rest.strip_prefix('/')
                .is_some_and(|tail| !tail.is_empty() && !tail.contains('/'))
        });
    }
    path.strip_prefix(boundary)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// A repository-relative path: no absolute root, no empty segment, no `.` or `..`.
pub(crate) fn is_rel_path(p: &str) -> bool {
    valid_path(p)
}

/// Whether `grant` allows a write to `path`. Same segment rules as plan boundaries.
pub fn grant_covers(grant: &str, path: &str) -> bool {
    covers(grant, path)
}

/// Two write scopes overlap when some concrete path is covered by both.
/// An unparsable entry overlaps everything, so those steps are serialized.
/// Empty scopes do not overlap.
pub fn scopes_overlap(a: &[String], b: &[String]) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    a.iter()
        .any(|p| b.iter().any(|q| path_grants_overlap(p, q)))
}

enum Shape {
    /// The path itself and every descendant.
    Tree(String),
    /// Direct children only (`base/*`).
    Children(String),
    /// Strict descendants only (`base/**`).
    Descendants(String),
}

fn shape(p: &str) -> Option<Shape> {
    if let Some(base) = p.strip_suffix("/**") {
        return valid_pattern(p).then(|| Shape::Descendants(base.to_string()));
    }
    if let Some(base) = p.strip_suffix("/*") {
        return valid_pattern(p).then(|| Shape::Children(base.to_string()));
    }
    valid_path(p).then(|| Shape::Tree(p.to_string()))
}

fn is_under(path: &str, root: &str) -> bool {
    path.strip_prefix(root)
        .is_some_and(|rest| rest.starts_with('/') && rest.len() > 1)
}

fn is_child(parent: &str, path: &str) -> bool {
    path.strip_prefix(parent).is_some_and(|rest| {
        rest.strip_prefix('/')
            .is_some_and(|tail| !tail.is_empty() && !tail.contains('/'))
    })
}

fn path_grants_overlap(a: &str, b: &str) -> bool {
    match (shape(a), shape(b)) {
        (Some(x), Some(y)) => shapes_overlap(&x, &y),
        _ => true,
    }
}

fn shapes_overlap(a: &Shape, b: &Shape) -> bool {
    use Shape::{Children, Descendants, Tree};
    match (a, b) {
        (Tree(x), Tree(y)) => x == y || is_under(x, y) || is_under(y, x),
        (Tree(x), Children(base)) | (Children(base), Tree(x)) => {
            x == base || is_under(base, x) || is_child(base, x)
        }
        (Tree(x), Descendants(base)) | (Descendants(base), Tree(x)) => {
            x == base || is_under(x, base) || is_under(base, x)
        }
        (Children(x), Children(y)) => x == y,
        (Children(a), Descendants(b)) | (Descendants(b), Children(a)) => a == b || is_under(a, b),
        (Descendants(x), Descendants(y)) => x == y || is_under(x, y) || is_under(y, x),
    }
}

#[cfg(test)]
mod scope_tests {
    use super::scopes_overlap;

    fn over(a: &str, b: &str) -> bool {
        scopes_overlap(&[a.into()], &[b.into()])
    }

    #[test]
    fn overlap_matrix() {
        assert!(!over("work/a", "work/b"));
        assert!(over("work/a", "work/a"));
        assert!(over("work/a", "work/a/b"));
        assert!(over("work/**", "work/a"));
        assert!(over("work/*", "work/a"));
        assert!(!over("work/*", "work/a/b"));
        assert!(!over("work/a/**", "work/b/**"));
        assert!(over("work/**", "work/a/**"));
        assert!(!over("work/*", "other/*"));
        assert!(over("work/a/**", "work/a/b"));
        assert!(over("work/a/*", "work/a/b"));
        assert!(!over("work/a/*", "work/a/b/c"));
        assert!(over("work/*", "work/**"));
        assert!(!over("work/*", "work/sub/**"));
        assert!(!scopes_overlap(&[], &["work/a".into()]));
        assert!(over("../etc", "work/a"));
        assert!(over("/etc/passwd", "work/a"));
    }
}
