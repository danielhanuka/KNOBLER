//! Academy engine (ACA-01..03): concept graph, three-depth Hebrew lessons from real events,
//! owner mastery model, spaced review, disposable-project exercises and the on/off switch.
//! Std-only: persistence is a small line format, so no dependency needs a license review.

pub mod exercise;
pub mod graph;
pub mod lesson;
pub mod mastery;
pub mod store;

use exercise::{Exercise, ExerciseError, Sandbox};
use graph::ConceptGraph;
use lesson::{Event, Lesson};
use mastery::{Evidence, Mastery};
use std::collections::BTreeMap;
use std::path::Path;

/// The Academy: all state is local, owned here, and survives restarts via `store`.
#[derive(Debug)]
pub struct Academy {
    pub graph: ConceptGraph,
    pub mastery: Mastery,
    enabled: bool,
    /// Lesson cache keyed by source event id (explanations are cached with their event).
    cache: BTreeMap<String, Lesson>,
}

impl Default for Academy {
    fn default() -> Self {
        Self::new()
    }
}

impl Academy {
    pub fn new() -> Self {
        Self {
            graph: ConceptGraph::builtin(),
            mastery: Mastery::default(),
            enabled: true,
            cache: BTreeMap::new(),
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Learning-mode switch. Off hides all teaching; data stays and is kept for export.
    pub fn set_enabled(&mut self, on: bool) {
        self.enabled = on;
    }

    /// Explain an event at all three depths, citing it. `None` when learning mode is off, or
    /// when every concept the event touches is mastered (unless `force`, i.e. the owner asked).
    pub fn explain(&mut self, event: &Event, force: bool) -> Option<Lesson> {
        if !self.enabled {
            return None;
        }
        let concepts = self.graph.detect(&event.text);
        let all_mastered =
            !concepts.is_empty() && concepts.iter().all(|c| self.mastery.is_mastered(c));
        if all_mastered && !force {
            return None;
        }
        // Generation is deterministic, so always regenerate: a reused id with new text can
        // never be served a stale lesson. The cache holds the latest lesson per event id.
        let lesson = Lesson::generate(event, &concepts, &self.graph);
        self.cache.insert(event.id.clone(), lesson.clone());
        if force {
            for c in &concepts {
                self.mastery.record(c, Evidence::Asked, event.at);
            }
        }
        Some(lesson)
    }

    /// Cached lesson for a previously explained event. `None` when learning mode is off.
    pub fn cached_lesson(&self, event_id: &str) -> Option<&Lesson> {
        if !self.enabled {
            return None;
        }
        self.cache.get(event_id)
    }

    /// Weak or due concepts offered for spaced review. Empty when learning mode is off.
    pub fn review_due(&self, now: u64) -> Vec<String> {
        if !self.enabled {
            return Vec::new();
        }
        self.mastery.due(now)
    }

    /// Run an exercise in a fresh disposable project; records `ExerciseRight` or `ExerciseWrong`
    /// on completion, and always cleans up the sandbox (including on error via `Drop`).
    pub fn run_exercise(
        &mut self,
        ex: &Exercise,
        sandbox_root: &Path,
        answer: &[(&str, &str)],
        now: u64,
    ) -> Result<bool, ExerciseError> {
        if !self.enabled {
            return Err(ExerciseError::LearningOff);
        }
        let sb = Sandbox::create(sandbox_root, &ex.id)?;
        for (rel, content) in answer {
            sb.write(rel, content)?;
        }
        let ok = ex.check(&sb)?;
        sb.destroy()?;
        let ev = if ok {
            Evidence::ExerciseRight
        } else {
            Evidence::ExerciseWrong
        };
        self.mastery.record(&ex.concept, ev, now);
        Ok(ok)
    }

    /// Everything persisted, for export (included even when learning mode is off).
    pub fn export(&self) -> String {
        store::serialize(self)
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        std::fs::write(path, store::serialize(self))
    }

    pub fn load(path: &Path) -> std::io::Result<Self> {
        let text = std::fs::read_to_string(path)?;
        store::deserialize(&text)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }

    pub(crate) fn parts_mut(&mut self) -> (&mut bool, &mut BTreeMap<String, Lesson>) {
        (&mut self.enabled, &mut self.cache)
    }

    pub(crate) fn cache(&self) -> &BTreeMap<String, Lesson> {
        &self.cache
    }
}
