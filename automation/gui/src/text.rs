//! Owner-facing sentences. Hebrew states what happened, what was preserved and
//! what to do next. Inserted ids, bundle ids and actions are LTR-isolated.

/// Left-to-right isolate around a technical value (HEBREW_UX rule 3).
pub fn lri(value: impl std::fmt::Display) -> String {
    format!("\u{2066}{value}\u{2069}")
}

pub fn allow() -> String {
    "הפעולה אושרה בתוך ההרשאה.".to_string()
}

pub fn completed() -> String {
    "הזרימה הסתיימה בסשן הזמני.".to_string()
}

pub fn stopped_inflight() -> String {
    "הזרימה נעצרה בפקודת STOP. כל התהליכים שהופעלו נעצרו, והסשן הזמני נשמר. אפשר להמשיך רק אחרי resume.".to_string()
}

pub fn stopped_idle() -> String {
    "הזרימה לא התחילה כי STOP עדיין בתוקף. שום תהליך לא הופעל והסשן הזמני נשמר. המשיכו עם resume אחרי בדיקה.".to_string()
}

pub fn suspended_inflight() -> String {
    "המתווך הושהה כי המסך ננעל. כל התהליכים שהופעלו נעצרו, והסשן הזמני נשמר. בטלו את נעילת המסך והמשיכו עם resume.".to_string()
}

pub fn suspended_idle() -> String {
    "המתווך מושהה כי המסך נעול. שום פעולה לא בוצעה והסשן הזמני נשמר. בטלו את נעילת המסך והמשיכו עם resume.".to_string()
}

pub fn ask_sensitive(action: &str, bundle: &str, target: &str) -> String {
    format!(
        "הפעולה הרגישה {} על {} ביישום {} נעצרה לאישור. הפעולה לא בוצעה והסשן הזמני נשמר. אם היא נדרשת, אשרו אותה במפורש. כל אישור תקף לביצוע אחד.",
        lri(action),
        lri(target),
        lri(bundle)
    )
}

pub fn no_app() -> String {
    "אין יישום ממוקד בסשן הזמני. הפעולה לא בוצעה. מקדו קודם ליישום מורשה.".to_string()
}

pub fn app_not_granted(bundle: &str) -> String {
    format!(
        "המיקוד ביישום {} נחסם כי אין הרשאה ליישום הזה. דבר לא בוצע והסשן הזמני נשמר. הוסיפו הרשאה ממוקדת ליישום ואז נסו שוב.",
        lri(bundle)
    )
}

pub fn app_revoked(bundle: &str) -> String {
    format!(
        "הפעולה על {} נחסמה כי ההרשאה ליישום הזה בוטלה. הסשן הזמני והיומן נשמרו, ודבר לא בוצע. צריך הרשאה חדשה לפני ניסיון נוסף.",
        lri(bundle)
    )
}

pub fn action_not_granted(action: &str, bundle: &str) -> String {
    format!(
        "הפעולה {} על {} נחסמה כי היא מחוץ להרשאה. דבר לא בוצע והסשן הזמני נשמר. הרחיבו את ההרשאה רק לפעולה הנדרשת.",
        lri(action),
        lri(bundle)
    )
}

pub fn no_such_element(id: &str) -> String {
    format!(
        "הרכיב {} לא נמצא ביישום הממוקד. דבר נוסף לא בוצע והסשן הזמני נשמר. בדקו את המזהה בזרימה.",
        lri(id)
    )
}

pub fn element_hidden(id: &str) -> String {
    format!(
        "הרכיב {} עדיין מוסתר. הטקסט לא נקרא והסשן הזמני נשמר. חשפו את הרכיב בצעד מורשה ואז קראו אותו.",
        lri(id)
    )
}

pub fn missing_app(bundle: &str) -> String {
    format!(
        "יישום התרגול {} לא נמצא. דבר לא בוצע והסשן הזמני נשמר. בדקו את מזהה היישום.",
        lri(bundle)
    )
}

pub fn assert_mismatch(id: &str) -> String {
    format!(
        "הטקסט שנקרא מהרכיב {} לא תאם את הצפוי. הסשן הזמני נשמר. בדקו את צעד הקריאה בזרימה.",
        lri(id)
    )
}

pub fn live_deferred() -> String {
    "הפעלת ה-GUI החי לא בוצעה כאן. הריצה החיה מתקבלת בשער G5. הסשן הזמני נשמר ואין גישה ללוח, למקלדת או ליישומים של המשתמש.".to_string()
}

pub fn host_session(path: &str) -> String {
    format!(
        "סירבנו לפתוח את {} כי זה נראה כמו תיקייה אישית של המשתמש. שום קובץ שם לא נקרא ולא נכתב. בחרו תיקייה חדשה לסשן זמני.",
        lri(path)
    )
}
