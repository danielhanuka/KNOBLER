import Foundation

/// Hebrew chrome for the Academy. Inserted values are isolated at run time so the
/// source stays free of bidi control characters (HEB-01).
enum AcademyCopy {
    static let subtitle = "אקדמיית למידה והתנסות מודרכת."
    static let learningMode = "מצב למידה"
    static let learningOff = "מצב הלמידה כבוי. כל ההסברים מוסתרים, וההתקדמות שלך נשמרת."
    static let explainThis = "הסבר לי"
    static let events = "אירועים אחרונים"
    static let noEvents = "אין עדיין אירועים להסבר."
    static let depthBeginner = "למתחילים"
    static let depthPractical = "מעשי"
    static let depthAdvanced = "מתקדם"
    static let citedEvent = "האירוע שצוטט"
    static let concepts = "מושגים"
    static let progress = "ההתקדמות שלי"
    static let mastered = "נשלט"
    static let learning = "בלמידה"
    static let reviewDue = "מומלץ לחזור על"
    static let noReview = "אין כרגע מושגים לחזרה."
    static let exercises = "תרגילים בסביבת חול"
    static let sandboxNote = "התרגיל רץ בפרויקט זמני שנמחק בסיומו ואינו נוגע בפרויקט אמיתי."
    static let submitAnswer = "בדיקת התשובה"
    static let answerPlaceholder = "תוכן הקובץ"
    static let exerciseRight = "נכון. ההתקדמות נשמרה."
    static let exerciseWrong = "עדיין לא. נסו שוב; ההתקדמות נשמרה."
    static let alreadyMastered = "המושג כבר נשלט, ולכן לא הוצג הסבר אוטומטי. אפשר לבקש הסבר בלחיצה על ״הסבר לי״."
    static let noConcept = "לאירוע הזה אין עדיין מושג מקושר בגרף."
    static let saveFailed = "שמירת ההתקדמות נכשלה. ההתקדמות נשארת בזיכרון עד לניסיון הבא."
    static let errUnsafe = "התרגיל לא רץ: תיקיית הסביבה אינה בטוחה. לא נגענו בקבצים והתקדמותך נשמרה. אפשר לנסות שוב מאוחר יותר."
    static let errInvalid = "התרגיל לא רץ: הגדרת התרגיל אינה תקינה. לא נגענו בקבצים והתקדמותך נשמרה. יש לדווח על כך."
    static let errRepo = "התרגיל לא רץ: תיקיית הסביבה נמצאת בתוך פרויקט אמיתי. לא נגענו בפרויקט והתקדמותך נשמרה. יש לבחור תיקייה זמנית מחוץ לפרויקט."
    static let errIO = "התרגיל לא רץ בגלל שגיאת דיסק. לא נשאר כלום בתיקייה הזמנית והתקדמותך נשמרה. אפשר לנסות שוב."
    static let corruptProgress = "קובץ ההתקדמות היה פגום. שמרנו אותו כגיבוי לצד המקורי והתחלנו התקדמות חדשה. אפשר לשחזר את הגיבוי ידנית."
    static let corruptProgressNoBackup = "קובץ ההתקדמות היה פגום ולא הצלחנו לשמור גיבוי, ולכן הוא לא נדרס. ההתקדמות כרגע זמנית; יש לבדוק הרשאות בתיקיית היישום."
    static let surfaceMissing = "ערכת התצוגה לא נמצאה, ולכן ההסבר מוצג בתצוגה פשוטה."
    static let syncUnreachable = "אי אפשר להגיע למחשב כרגע. מה שלמדת נשמר בטלפון ויסונכרן כשהחיבור יחזור."
    static let syncTitle = "סנכרון עם המחשב"
    static let kindCommand = "פקודה"
    static let kindError = "שגיאה"
    static let kindDiff = "שינוי"
    static let kindDecision = "החלטה"
}

enum AcademyBidi {
    static func isolate(_ value: String) -> String {
        String(Unicode.Scalar(0x2068)!) + value + String(Unicode.Scalar(0x2069)!)
    }
}

extension AcademyBidi {
    /// Removes every bidi control (isolates, embeddings, overrides, marks) for native text, so no
    /// rendering aid or event-supplied control reaches a selectable `Text` (HEBREW_UX rule 5).
    static func strip(_ value: String) -> String {
        String(String.UnicodeScalarView(value.unicodeScalars.filter { s in
            let v = s.value
            return !(v == 0x61C || v == 0x200E || v == 0x200F || (0x202A...0x202E).contains(v) || (0x2066...0x2069).contains(v))
        }))
    }
}

extension AcademyExerciseError {
    var messageHebrew: String {
        switch self {
        case .learningOff: return AcademyCopy.learningOff
        case .unsafePath: return AcademyCopy.errUnsafe
        case .invalidExercise: return AcademyCopy.errInvalid
        case .insideRepository: return AcademyCopy.errRepo
        case .io: return AcademyCopy.errIO
        }
    }
}
