//! Owner-facing sentences. Hebrew states what happened, what was preserved
//! and what to do next. Inserted URLs, ids and actions are LTR-isolated.

/// Left-to-right isolate around a technical value (HEBREW_UX rule 3).
pub fn lri(value: impl std::fmt::Display) -> String {
    format!("\u{2066}{value}\u{2069}")
}

pub fn allow() -> String {
    "הפעולה אושרה בתוך ההרשאה.".to_string()
}

pub fn stopped_inflight() -> String {
    "הזרימה נעצרה בפקודת STOP. כל התהליכים שהופעלו נעצרו, והפרופיל הזמני נשמר. אפשר להמשיך רק אחרי resume.".to_string()
}

pub fn stopped_idle() -> String {
    "הזרימה לא התחילה כי STOP עדיין בתוקף. שום תהליך לא הופעל והפרופיל הזמני נשמר. המשיכו עם resume אחרי בדיקה.".to_string()
}

pub fn grant_revoked(url: &str) -> String {
    format!(
        "הניווט אל {} נחסם כי ההרשאה בוטלה. הפרופיל הזמני והיומן נשמרו, ודבר לא נפתח. צריך הרשאה חדשה לפני ניסיון נוסף.",
        lri(url)
    )
}

pub fn origin_not_granted(url: &str) -> String {
    format!(
        "הניווט אל {} נחסם כי אין הרשאה למקור הזה. הפרופיל הזמני נשמר, ודבר לא נפתח. הוסיפו הרשאה ממוקדת למקור ואז נסו שוב.",
        lri(url)
    )
}

pub fn action_not_granted(action: &str, url: &str) -> String {
    format!(
        "הפעולה {} על {} נחסמה כי היא מחוץ להרשאה. דבר לא בוצע והפרופיל הזמני נשמר. הרחיבו את ההרשאה רק לפעולה הנדרשת.",
        lri(action),
        lri(url)
    )
}

pub fn invalid_url(url: &str) -> String {
    format!(
        "הכתובת {} נדחתה כי היא לא תקינה. דבר לא נפתח והפרופיל הזמני נשמר. תקנו את הכתובת בזרימה.",
        lri(url)
    )
}

pub fn ask_export() -> String {
    "ייצוא העוגיות נעצר לאישור. העוגיות לא נקראו ולא נכתבו, והפרופיל הזמני נשמר. אשרו את הפעולה במפורש אם היא נדרשת.".to_string()
}

pub fn ask_submit() -> String {
    "שליחת הטופס נעצרה לאישור כי היא עלולה להוציא מידע מהדף. דבר לא נשלח והפרופיל הזמני נשמר. אשרו את השליחה במפורש אם היא נדרשת.".to_string()
}

pub fn ask_tainted(raw: &str) -> String {
    format!(
        "ניווט לפי כתובת מתוך הדף נעצר לאישור כי ערך לא מהימן (tainted) הגיע ליעד רשת. הדף לא נפתח והפרופיל הזמני נשמר. אשרו את היעד {} במפורש אם הוא נדרש.",
        lri(raw)
    )
}

pub fn live_deferred() -> String {
    "דפדפן חי לא הופעל. הריצה החיה מתקבלת בשער G5. הפרופיל הזמני נשמר ואין גישה לפרופיל הדפדפן של המשתמש.".to_string()
}

pub fn completed() -> String {
    "הזרימה הסתיימה בפרופיל הזמני.".to_string()
}

pub fn assert_mismatch(id: &str) -> String {
    format!(
        "הטקסט שנקרא מהרכיב {} לא תאם את הצפוי. הפרופיל הזמני נשמר. בדקו את צעד הקריאה בזרימה.",
        lri(id)
    )
}

pub fn no_such_element(id: &str) -> String {
    format!(
        "הרכיב {} לא נמצא בדף. דבר נוסף לא בוצע והפרופיל הזמני נשמר. בדקו את המזהה בזרימה.",
        lri(id)
    )
}

pub fn element_hidden(id: &str) -> String {
    format!(
        "הרכיב {} עדיין מוסתר. הטקסט לא נקרא והפרופיל הזמני נשמר. חשפו את הרכיב בצעד מורשה ואז קראו אותו.",
        lri(id)
    )
}

pub fn missing_page(path: &str) -> String {
    format!(
        "דף התרגול {} לא נמצא. דבר לא נפתח והפרופיל הזמני נשמר. בדקו את נתיב התרגול.",
        lri(path)
    )
}

pub fn no_page() -> String {
    "אין דף פתוח בפרופיל הזמני. הפעולה לא בוצעה. נווטו קודם ליעד מורשה.".to_string()
}

pub fn host_profile(path: &str) -> String {
    format!(
        "סירבנו לפתוח את {} כי זה נראה כמו פרופיל דפדפן של המשתמש. שום קובץ שם לא נקרא ולא נכתב. בחרו תיקייה חדשה לפרופיל זמני.",
        lri(path)
    )
}
