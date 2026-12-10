//! Owner mastery model and spaced review (Leitner boxes).
use std::collections::BTreeMap;

pub const DAY: u64 = 86_400;
/// Review interval per box, in days.
const INTERVALS: [u64; 5] = [1, 2, 4, 8, 16];
pub const MAX_BOX_IDX: usize = INTERVALS.len() - 1;
pub const MASTERED_SCORE: i32 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Evidence {
    /// The owner did it unaided (ran the command, fixed the error).
    Unaided,
    /// The owner asked for an explanation (a sign of weakness).
    Asked,
    ExerciseRight,
    ExerciseWrong,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    pub score: i32,
    pub box_idx: usize,
    pub next_review: u64,
}

#[derive(Debug, Clone, Default)]
pub struct Mastery {
    pub states: BTreeMap<String, State>,
}

impl Mastery {
    pub fn record(&mut self, concept: &str, e: Evidence, now: u64) {
        let s = self.states.entry(concept.to_string()).or_default();
        let (delta, up) = match e {
            Evidence::Unaided => (1, true),
            Evidence::ExerciseRight => (2, true),
            Evidence::Asked => (-1, false),
            Evidence::ExerciseWrong => (-2, false),
        };
        s.score = (s.score + delta).clamp(0, 12);
        s.box_idx = if up {
            (s.box_idx + 1).min(INTERVALS.len() - 1)
        } else {
            0
        };
        s.next_review = now.saturating_add(INTERVALS[s.box_idx] * DAY);
    }

    pub fn score(&self, concept: &str) -> i32 {
        self.states.get(concept).map_or(0, |s| s.score)
    }

    pub fn is_mastered(&self, concept: &str) -> bool {
        self.score(concept) >= MASTERED_SCORE
    }

    /// Non-mastered concepts with history whose review time has come, weakest first.
    pub fn due(&self, now: u64) -> Vec<String> {
        let mut v: Vec<_> = self
            .states
            .iter()
            .filter(|(_, s)| s.score < MASTERED_SCORE && s.next_review <= now)
            .collect();
        v.sort_by_key(|(id, s)| (s.score, (*id).clone()));
        v.into_iter().map(|(id, _)| id.clone()).collect()
    }
}
