//! Hebrew goal intake (ORC-01). The goal text is kept exactly as typed; only bidi isolation
//! controls and surrounding whitespace are removed so digests and comparisons are stable.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Goal {
    pub text: String,
    pub hebrew: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IntakeError {
    Empty,
    TooLong(usize),
}

impl IntakeError {
    /// Owner-facing text is Hebrew-first.
    pub fn hebrew(&self) -> String {
        match self {
            IntakeError::Empty => "המטרה ריקה. כתבו מה צריך לעשות.".into(),
            IntakeError::TooLong(n) => format!("המטרה ארוכה מדי ({n} תווים). קצרו אותה."),
        }
    }
}

pub const MAX_GOAL_CHARS: usize = 4000;

fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

pub fn is_hebrew_letter(c: char) -> bool {
    matches!(c, '\u{05d0}'..='\u{05ea}')
}

impl Goal {
    pub fn parse(input: &str) -> Result<Goal, IntakeError> {
        let text: String = input.chars().filter(|c| !is_bidi_control(*c)).collect();
        let text = text.trim().to_string();
        if text.is_empty() {
            return Err(IntakeError::Empty);
        }
        let n = text.chars().count();
        if n > MAX_GOAL_CHARS {
            return Err(IntakeError::TooLong(n));
        }
        let hebrew = text.chars().any(is_hebrew_letter);
        Ok(Goal { text, hebrew })
    }

    /// Work items: lines or `;` separated clauses, in order.
    pub fn clauses(&self) -> Vec<String> {
        self.text
            .split(['\n', ';', '؛'])
            .map(|s| {
                s.trim()
                    .trim_start_matches(['-', '*', '•'])
                    .trim()
                    .to_string()
            })
            .filter(|s| !s.is_empty())
            .collect()
    }
}
