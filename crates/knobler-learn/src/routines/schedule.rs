//! Statement → routines, quiet hours and budget windows.
//!
//! The clock is an injected local minute index. Minute 0 is local midnight.
//! Nothing here reads the host clock.

use super::types::{QuietHours, RoutineKind};

/// Strip niqqud, fold ASCII case and collapse whitespace. The stored statement
/// keeps the owner's original bytes; only matching uses this form.
pub fn normalize_statement(statement: &str) -> String {
    let mut out = String::new();
    let mut pending_space = false;
    for ch in statement.chars() {
        if ('\u{0591}'..='\u{05C7}').contains(&ch) {
            continue;
        }
        if ch.is_whitespace() {
            pending_space = true;
            continue;
        }
        if pending_space && !out.is_empty() {
            out.push(' ');
        }
        pending_space = false;
        for lower in ch.to_lowercase() {
            out.push(lower);
        }
    }
    out
}

/// Routines scheduled for an owner-stated outcome.
///
/// "keep the app crash-free" (research: altitude, then the maintenance
/// routines) binds all four. A narrower statement binds only the routines it
/// names. An unrecognized statement binds nothing.
pub fn routines_for_statement(statement: &str) -> Vec<RoutineKind> {
    let normalized = normalize_statement(statement);
    if normalized.contains("crash-free")
        || normalized.contains("crash free")
        || normalized.contains("בלי קריסות")
    {
        return RoutineKind::canonical().to_vec();
    }
    let mut routines = Vec::new();
    if normalized.contains("crash") || normalized.contains("קריס") {
        routines.push(RoutineKind::CrashFuzz);
    }
    if normalized.contains("duplicate")
        || normalized.contains("unify")
        || normalized.contains("כפול")
    {
        routines.push(RoutineKind::DuplicateUnification);
    }
    if normalized.contains("dead-code")
        || normalized.contains("dead code")
        || normalized.contains("קוד מת")
    {
        routines.push(RoutineKind::DeadCodeRemoval);
    }
    if normalized.contains("depend") || normalized.contains("תלות") {
        routines.push(RoutineKind::DependencyWatch);
    }
    routines
}

pub fn in_quiet_hours(abs_minute: u64, quiet: &QuietHours) -> bool {
    if quiet.start_minute == quiet.end_minute {
        return false;
    }
    let minute = abs_minute % 1440;
    if quiet.start_minute < quiet.end_minute {
        minute >= quiet.start_minute && minute < quiet.end_minute
    } else {
        minute >= quiet.start_minute || minute < quiet.end_minute
    }
}

pub fn window_index(abs_minute: u64, window_minutes: u64) -> u64 {
    abs_minute / window_minutes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crash_free_outcome_schedules_all_four_routines() {
        let english = routines_for_statement("keep the app crash-free");
        let hebrew = routines_for_statement("שמור על האפליקציה בְּלִי קְרִיסוֹת");
        let shouted = routines_for_statement("  Keep   The App   Crash-Free  ");
        assert_eq!(english, RoutineKind::canonical().to_vec());
        assert_eq!(hebrew, english);
        assert_eq!(shouted, english);
        assert_eq!(
            routines_for_statement("watch dependencies"),
            vec![RoutineKind::DependencyWatch]
        );
        assert!(routines_for_statement("hello").is_empty());
    }

    #[test]
    fn quiet_hours_wrap_past_midnight_and_budget_windows_advance() {
        let night = QuietHours::night();
        assert!(
            !in_quiet_hours(7 * 60, &night),
            "07:00 is the end, work may start"
        );
        assert!(in_quiet_hours(7 * 60 - 1, &night), "06:59 is still quiet");
        assert!(in_quiet_hours(22 * 60, &night), "22:00 starts quiet hours");
        assert!(
            !in_quiet_hours(22 * 60 - 1, &night),
            "21:59 is outside quiet hours"
        );
        assert!(in_quiet_hours(23 * 60 + 30, &night));
        assert!(!in_quiet_hours(10 * 60 + 15, &night));
        assert!(!in_quiet_hours(1440 + 10 * 60, &night));
        assert_eq!(window_index(10 * 60, 1440), 0);
        assert_eq!(window_index(1440 + 10 * 60, 1440), 1);
        let off = QuietHours {
            start_minute: 0,
            end_minute: 0,
        };
        assert!(!in_quiet_hours(0, &off));
    }
}
