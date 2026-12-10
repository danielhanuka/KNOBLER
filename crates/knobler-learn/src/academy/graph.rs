//! Concept graph with prerequisites and keyword detection.
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct Concept {
    pub id: &'static str,
    pub title_he: &'static str,
    pub prereqs: &'static [&'static str],
    /// Lowercase substrings that tie an event to this concept.
    pub keywords: &'static [&'static str],
    pub beginner: &'static str,
    pub practical: &'static str,
    pub advanced: &'static str,
}

#[derive(Debug, Clone)]
pub struct ConceptGraph {
    concepts: BTreeMap<&'static str, Concept>,
}

const fn c(
    id: &'static str,
    title_he: &'static str,
    prereqs: &'static [&'static str],
    keywords: &'static [&'static str],
    beginner: &'static str,
    practical: &'static str,
    advanced: &'static str,
) -> Concept {
    Concept {
        id,
        title_he,
        prereqs,
        keywords,
        beginner,
        practical,
        advanced,
    }
}

const BUILTIN: &[Concept] = &[
    c(
        "shell",
        "מעטפת (shell)",
        &[],
        &["ls ", "cd ", "echo ", "grep ", "$ ", "bash", "zsh"],
        "המעטפת היא חלון שבו מקלידים פקודות והמחשב מבצע אותן.",
        "כל פקודה מקבלת ארגומנטים ודגלים; קוד היציאה 0 מציין הצלחה וכל ערך אחר מציין כשל.",
        "המעטפת יוצרת תהליך בן, מעבירה סביבה ומחברת צינורות; בדקו קוד יציאה ואל תניחו הצלחה.",
    ),
    c(
        "git",
        "גיט (Git)",
        &["shell"],
        &["git ", "commit", "branch", "merge", "rebase"],
        "גיט שומר היסטוריה של השינויים בפרויקט, כך שאפשר לחזור אחורה.",
        "קומיט הוא תמונת מצב; ענף מאפשר לעבוד במקביל, ומיזוג מחבר ענפים חזרה.",
        "קומיטים הם צמתים בגרף מכוון חסר מעגלים; ענף הוא מצביע, ו-\u{2068}rebase\u{2069} כותב היסטוריה מחדש.",
    ),
    c(
        "testing",
        "בדיקות",
        &["shell"],
        &["test", "assert", "failed", "panicked"],
        "בדיקה היא תוכנית קטנה שמוודאת שהקוד עושה את מה שציפינו.",
        "בדיקה שנכשלת מצביעה על התנהגות שונה מהצפוי; קראו את הציפייה מול התוצאה.",
        "בדיקות דטרמיניסטיות ומבודדות הן הראיה היחידה להצלחה; בדיקה גחמנית מפרה את האמון.",
    ),
    c(
        "build",
        "בנייה (Build)",
        &["shell"],
        &["cargo ", "build", "compile", "error[e", "linker"],
        "בנייה הופכת קוד שנכתב על ידי בני אדם לתוכנית שהמחשב יכול להריץ.",
        "הידור מדווח שגיאות עם קוד ומיקום; תקנו את הראשונה, כי האחרות נובעות ממנה לרוב.",
        "שגיאות בנייה נגזרות מסוגים, מחזור חיים או תלויות; נעילת גרסאות מבטיחה בנייה שחוזרת על עצמה.",
    ),
    c(
        "review",
        "סקירה (Review)",
        &["git", "testing"],
        &["review", "verdict", "diff", "pull request"],
        "סקירה היא מבט שני של מישהו אחר על השינוי לפני שמקבלים אותו.",
        "סוקר טוב מריץ מחדש את הבדיקות ואינו סומך על דוח הכותב.",
        "סקירה בלתי תלויה, במודל אחר, מצמצמת הטיה משותפת; הפסק נשען על ראיות שניתן לשחזר.",
    ),
    c(
        "security",
        "אבטחה",
        &["shell"],
        &[
            "secret",
            "token",
            "permission",
            "denied",
            "sandbox",
            "policy",
        ],
        "אבטחה פירושה לשמור שסודות והקבצים שלכם לא נחשפים ולא משתנים בלי רשותכם.",
        "הרשאה נדחתה אינה תקלה אלא הגנה; בקשו הרשאה צרה במקום לעקוף אותה.",
        "האכיפה נעשית בגבול הביצוע, ולא בהנחיה למודל; בדיקה חיצונית מוכיחה שהיא פועלת.",
    ),
    c(
        "knobler",
        "מושגי \u{2068}KNOBLER\u{2069}",
        &["git", "review"],
        &["knobler", "daemon", "gate", "task-"],
        "מערכת \u{2068}KNOBLER\u{2069} מנהלת סוכני קוד מאחורי הקלעים ומציגה לכם את התוצאה.",
        "הדימון מחזיק את המצב; הלקוחות שולחים פקודות ומציגים אירועים; רק שער הבדיקות קובע שהמשימה הושלמה.",
        "כל משימה רצה בענף ובעץ עבודה משלה, עם היקף נאכף פעמיים וסקירה בלתי תלויה לפני מיזוג.",
    ),
];

impl ConceptGraph {
    pub fn builtin() -> Self {
        Self {
            concepts: BUILTIN.iter().map(|c| (c.id, c.clone())).collect(),
        }
    }

    pub fn get(&self, id: &str) -> Option<&Concept> {
        self.concepts.get(id)
    }

    pub fn ids(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.concepts.keys().copied()
    }

    /// Concepts an event touches, in graph (id) order.
    pub fn detect(&self, text: &str) -> Vec<String> {
        let low = text.to_lowercase();
        self.concepts
            .values()
            .filter(|c| c.keywords.iter().any(|k| low.contains(k)))
            .map(|c| c.id.to_string())
            .collect()
    }

    /// Transitive prerequisites, deepest first (a valid learning order).
    pub fn prereq_order(&self, id: &str) -> Vec<&'static str> {
        let mut out = Vec::new();
        self.visit(id, &mut out);
        out.retain(|x| *x != id);
        out
    }

    fn visit(&self, id: &str, out: &mut Vec<&'static str>) {
        if let Some(c) = self.concepts.get(id) {
            for p in c.prereqs {
                self.visit(p, out);
            }
            if !out.contains(&c.id) {
                out.push(c.id);
            }
        }
    }
}
