//! Hebrew weekly brief, evaluation report and phone copy.
//!
//! Technical values are wrapped in LRI/PDI isolates. The logical evidence file
//! is built separately and does not contain those controls.

use crate::compound::isolate_ltr;

use super::types::FindingClass;

pub fn class_he(class: FindingClass) -> String {
    let (hebrew, english) = match class {
        FindingClass::Security => ("אבטחה", "security"),
        FindingClass::License => ("רישיון", "license"),
        FindingClass::Cli => ("כלי שורת פקודה", "CLI"),
        FindingClass::Protocol => ("פרוטוקול", "protocol"),
        FindingClass::Terms => ("תנאי שימוש", "terms"),
        FindingClass::Registry => ("מאגר חבילות", "registry"),
        FindingClass::Pin => ("מקור מוצמד", "upstream"),
        FindingClass::Other => ("תוכן", "content"),
    };
    format!("{hebrew} ({})", isolate_ltr(english))
}

pub fn evaluation_text(
    pin_id: &str,
    class_he: &str,
    before: &str,
    after: &str,
    worktree: &str,
    evidence: &str,
    proposal: &str,
) -> String {
    format!(
        "\
מודיעין טכנולוגי
מקור מוצמד {pin} השתנה. המסנן זיהה {class_he}.
ההחלטה הקודמת: {before}
ההחלטה החדשה: {after}
ההערכה רצה בעץ עבודה מבודד (worktree) {worktree}.
הראיה (evidence) {evidence}.
ההצעה {proposal}.
הצילום הקודם נשמר. לא בוצעה החלפה אוטומטית.
השלב הבא: לבדוק את ההצעה ולאשר או לדחות.
",
        pin = isolate_ltr(pin_id),
        before = isolate_ltr(before),
        after = isolate_ltr(after),
        worktree = isolate_ltr(worktree),
        evidence = isolate_ltr(evidence),
        proposal = isolate_ltr(proposal),
    )
}

pub fn observation_text(pin_id: &str, note: &str, excerpt: &str) -> String {
    format!(
        "\
מודיעין טכנולוגי
מקור {pin} עודכן. {note}
ההחלטה לא השתנתה, ולכן אין התראה לטלפון.
תקציר מהקורא המבודד: {excerpt}
",
        pin = isolate_ltr(pin_id),
        excerpt = quote_untrusted(excerpt),
    )
}

pub fn change_line(pin_id: &str, class_he: &str, changed: bool, after: &str) -> String {
    if changed {
        format!(
            "מקור {pin}: {class_he}. החלטה חדשה {after}.",
            pin = isolate_ltr(pin_id),
            after = isolate_ltr(after),
        )
    } else {
        format!(
            "מקור {pin}: {class_he}. ההחלטה לא השתנתה.",
            pin = isolate_ltr(pin_id),
        )
    }
}

pub fn phone_text(decision_id: &str, before: &str, after: &str) -> (String, String) {
    let title = "החלטה השתנתה".to_string();
    let body = format!(
        "החלטה {id} השתנתה מ-{before} ל-{after}. הצילום הקודם נשמר. יש לבדוק את ההצעה.",
        id = isolate_ltr(decision_id),
        before = isolate_ltr(before),
        after = isolate_ltr(after),
    );
    (title, body)
}

pub fn weekly_text(week: &str, lines: &[String], changes: usize, decisions: usize) -> String {
    let mut out = format!(
        "\
תקציר שבועי למודיעין טכנולוגי
שבוע {week}
נמצאו {changes} שינויים. {decisions} החלטות השתנו.
התראה לטלפון נשלחת רק כשהחלטה משתנה.
",
        week = isolate_ltr(week),
        changes = isolate_ltr(&changes.to_string()),
        decisions = isolate_ltr(&decisions.to_string()),
    );
    if lines.is_empty() {
        out.push_str("אין שינויים חדשים השבוע.\n");
    }
    for (index, line) in lines.iter().enumerate() {
        out.push_str(&format!("{}. {line}\n", index + 1));
    }
    out
}

/// Display quote. Bidi controls from the untrusted page cannot close the isolate.
pub fn quote_untrusted(raw: &str) -> String {
    let mut cleaned = String::new();
    for ch in raw.chars() {
        if is_bidi(ch) {
            continue;
        }
        if ch == '\n' || ch == '\r' || ch == '\t' {
            cleaned.push(' ');
        } else {
            cleaned.push(ch);
        }
        if cleaned.chars().count() >= 160 {
            break;
        }
    }
    isolate_ltr(cleaned.trim())
}

pub fn logical(value: &str) -> String {
    value.chars().filter(|ch| !is_bidi(*ch)).collect()
}

pub fn is_bidi(ch: char) -> bool {
    matches!(
        ch,
        '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
    )
}

pub fn iso_week(unix: u64) -> String {
    let days = (unix / 86_400) as i64;
    let (year, month, day) = civil_from_days(days);
    let (iso_year, week) = week_from_ymd(year, month, day);
    format!("{iso_year}-W{week:02}")
}

pub fn week_from_ymd(year: i32, month: u32, day: u32) -> (i32, u32) {
    let days = days_from_civil(year, month, day);
    // 1970-01-01 was Thursday. ISO weekday: Monday = 1 … Sunday = 7.
    let dow = (days + 3).rem_euclid(7) + 1;
    let thursday = days + (4 - dow);
    let (iso_year, _, _) = civil_from_days(thursday);
    let january = days_from_civil(iso_year, 1, 1);
    let day_of_year = (thursday - january) as u32;
    (iso_year, day_of_year / 7 + 1)
}

fn days_from_civil(mut year: i32, month: u32, day: u32) -> i64 {
    let month = month as i64;
    let day = day as i64;
    year -= i32::from(month <= 2);
    let year = year as i64;
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = (year - era * 400) as u64;
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year as u64;
    era * 146097 + day_of_era as i64 - 719468
}

fn civil_from_days(mut z: i64) -> (i32, u32, u32) {
    z += 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let day_of_era = (z - era * 146097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_part + 2) / 5 + 1;
    let month = if month_part < 10 {
        month_part + 3
    } else {
        month_part - 9
    };
    let year = year + i64::from(month <= 2);
    (year as i32, month as u32, day as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_weeks_match_known_dates() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(week_from_ymd(1970, 1, 1), (1970, 1));
        assert_eq!(week_from_ymd(2020, 1, 1), (2020, 1));
        assert_eq!(week_from_ymd(2024, 12, 31), (2025, 1));
        assert_eq!(week_from_ymd(2026, 12, 6), (2026, 49));
        assert_eq!(iso_week(0), "1970-W01");
        assert_eq!(iso_week(1_796_515_200), "2026-W49");
    }

    #[test]
    fn untrusted_bidi_cannot_break_the_hebrew_quote() {
        let quoted = quote_untrusted("ok\u{202e}SECRET");
        assert!(!quoted.contains('\u{202e}'));
        assert!(quoted.contains("okSECRET") || quoted.contains("ok"));
    }
}
