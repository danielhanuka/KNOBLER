//! Deterministic input-token estimate.
//!
//! This is not any provider's tokenizer: it is a stable, documented
//! approximation used for budgets and for comparing two ways of feeding the
//! same step. Both sides of a comparison use the same estimator, so the ratio
//! is meaningful even if the absolute count differs from a provider's bill.
//!
//! Rules: a run of ASCII letters, digits and `_` costs one token per started
//! four characters; each other ASCII punctuation character costs one; a run
//! of non-ASCII letters (Hebrew and other scripts) costs one token per
//! started two characters; any other non-ASCII character costs one; a single
//! space or tab is free, and any longer whitespace run or one containing a
//! line break costs one.

/// Estimated tokens of `text` (saturating).
pub fn estimate(text: &str) -> u32 {
    let mut total: u64 = 0;
    let mut word = 0u64;
    let mut foreign = 0u64;
    let mut space = 0u64;
    let mut newline = false;
    let flush_word = |n: &mut u64, total: &mut u64| {
        *total += n.div_ceil(4);
        *n = 0;
    };
    let flush_foreign = |n: &mut u64, total: &mut u64| {
        *total += n.div_ceil(2);
        *n = 0;
    };
    for c in text.chars() {
        let is_word = c.is_ascii_alphanumeric() || c == '_';
        let is_foreign = !c.is_ascii() && c.is_alphabetic();
        let is_space = c.is_whitespace();
        if !is_word {
            flush_word(&mut word, &mut total);
        }
        if !is_foreign {
            flush_foreign(&mut foreign, &mut total);
        }
        if !is_space && (space > 0 || newline) {
            if space > 1 || newline {
                total += 1;
            }
            space = 0;
            newline = false;
        }
        if is_word {
            word += 1;
        } else if is_foreign {
            foreign += 1;
        } else if is_space {
            space += 1;
            newline |= c == '\n' || c == '\r';
        } else {
            total += 1;
        }
    }
    flush_word(&mut word, &mut total);
    flush_foreign(&mut foreign, &mut total);
    if space > 1 || newline {
        total += 1;
    }
    u32::try_from(total).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::estimate;

    #[test]
    fn rules() {
        assert_eq!(estimate(""), 0);
        assert_eq!(estimate("abcd"), 1);
        assert_eq!(estimate("abcde"), 2);
        assert_eq!(estimate("a b"), 2);
        assert_eq!(estimate("a\nb"), 3);
        assert_eq!(estimate("fn x()"), 4);
        assert_eq!(estimate("שלום"), 2);
        assert_eq!(estimate("    x"), 2);
    }

    #[test]
    fn stable() {
        let text = "pub fn parse_goal(input: &str) -> Result<Goal, IntakeError> { // מטרה\n}";
        assert_eq!(estimate(text), estimate(text));
    }
}
