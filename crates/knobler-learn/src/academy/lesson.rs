//! Lessons: three depths in Hebrew, each citing the actual event.
use super::graph::ConceptGraph;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    Beginner,
    Practical,
    Advanced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    Command,
    Error,
    Diff,
    Decision,
}

impl EventKind {
    pub fn label_he(self) -> &'static str {
        match self {
            Self::Command => "פקודה",
            Self::Error => "שגיאה",
            Self::Diff => "שינוי",
            Self::Decision => "החלטה",
        }
    }
    pub fn tag(self) -> &'static str {
        match self {
            Self::Command => "command",
            Self::Error => "error",
            Self::Diff => "diff",
            Self::Decision => "decision",
        }
    }
    pub fn from_tag(s: &str) -> Option<Self> {
        [Self::Command, Self::Error, Self::Diff, Self::Decision]
            .into_iter()
            .find(|k| k.tag() == s)
    }
}

/// A real event from the owner's projects (the daemon's event id, kind, text, time).
#[derive(Debug, Clone)]
pub struct Event {
    pub id: String,
    pub kind: EventKind,
    pub text: String,
    pub at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lesson {
    pub event_id: String,
    /// Exact unmodified logical text of the cited event (no directional isolates injected).
    pub event_text: String,
    pub concepts: Vec<String>,
    pub beginner: String,
    pub practical: String,
    pub advanced: String,
}

impl Lesson {
    pub fn generate(event: &Event, concepts: &[String], graph: &ConceptGraph) -> Self {
        // Inserted values are wrapped in first-strong isolates (FSI..PDI) so their direction
        // cannot leak into the surrounding Hebrew; the whole text is cited, whitespace-collapsed.
        let quote = event.text.split_whitespace().collect::<Vec<_>>().join(" ");
        let kind_he = event.kind.label_he();
        let cite = format!(
            "{} (\u{2068}{}\u{2069}): ״\u{2068}{}\u{2069}״",
            kind_he, event.id, quote
        );
        let body = |pick: fn(&super::graph::Concept) -> &'static str, fallback: String| -> String {
            let parts: Vec<String> = concepts
                .iter()
                .filter_map(|id| graph.get(id))
                .map(|c| format!("{}: {}", c.title_he, pick(c)))
                .collect();
            if parts.is_empty() {
                fallback
            } else {
                parts.join(" ")
            }
        };
        let mk = |intro: &str, pick, fallback: String| {
            format!("{intro} {cite}\n{}", body(pick, fallback))
        };
        Self {
            event_id: event.id.clone(),
            event_text: event.text.clone(),
            concepts: concepts.to_vec(),
            beginner: mk(
                "הסבר למתחילים על",
                |c| c.beginner,
                format!(
                    "לאירוע מסוג {kind_he} זה אין עדיין מושג מקושר בגרף; קראו מה קרה בפועל ושאלו על המונח שאינו ברור."
                ),
            ),
            practical: mk(
                "הסבר מעשי על",
                |c| c.practical,
                format!(
                    "לאירוע מסוג {kind_he} זה אין עדיין מושג מקושר בגרף; בדקו את ההקשר המיידי, הקלט והתוצאה כדי להבין את השפעתו."
                ),
            ),
            advanced: mk(
                "הסבר מתקדם על",
                |c| c.advanced,
                format!(
                    "לאירוע מסוג {kind_he} זה אין עדיין מושג מקושר בגרף; עקבו אחר שרשרת האירועים ביומן ובדקו אם נדרש מושג חדש בגרף."
                ),
            ),
        }
    }

    pub fn at(&self, d: Depth) -> &str {
        match d {
            Depth::Beginner => &self.beginner,
            Depth::Practical => &self.practical,
            Depth::Advanced => &self.advanced,
        }
    }
}
