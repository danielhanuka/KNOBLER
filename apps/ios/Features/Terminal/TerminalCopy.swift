import Foundation
import KnoblerKit

/// Hebrew chrome of the phone terminal. Terminal output itself is never translated or reordered.
public enum TerminalCopy {
    public static let title = "מסוף"
    public static let readOnlyBadge = "קריאה בלבד"
    public static let inputBadge = "הקלדה מותרת"
    public static let noTerminals = "אין מסוף פעיל בפרויקט. מסופים נפתחים במחשב."
    public static let waiting = "ממתין לפלט…"
    public static let earlierOmitted = "פלט מוקדם יותר לא מוצג."
    public static let exited = "התהליך הסתיים עם קוד"
    public static let running = "פועל"
    public static let pickTerminal = "בחירת מסוף"

    public static let openInput = "הקלדה במסוף"
    public static let closeInput = "סגירת ההקלדה"
    public static let inputPlaceholder = "פקודה (מוקלדת משמאל לימין)"
    public static let send = "שליחה"
    public static let readOnlyHint = "המסוף במצב קריאה. הקלדה נפתחת רק אחרי שהמחשב נותן לטלפון הרשאה לזמן מוגבל."
    public static let inputHint = "ההקלדה תתקבל רק אם המחשב נתן הרשאה פעילה. בלי הרשאה דבר לא נשלח למסוף."

    public static func inputRefusal(_ error: TerminalInputError) -> String {
        switch error {
        case .noGrant:
            return "המחשב דחה את ההקלדה: אין הרשאה פעילה (או שהיא פגה). דבר לא נשלח למסוף. יש לבקש הרשאה חדשה במחשב."
        case .exited:
            return "ההקלדה נדחתה: התהליך במסוף הסתיים. דבר לא נשלח."
        case .noTerminal:
            return "ההקלדה נדחתה: לא נבחר מסוף. דבר לא נשלח."
        case .empty:
            return "אין מה לשלוח."
        case .tooLong:
            return "ההקלדה נדחתה: הטקסט ארוך מדי לשליחה אחת. דבר לא נשלח. פצלו אותו."
        }
    }

    /// What happened, what was preserved and what to do next (HEBREW_UX §10).
    public static func failure(_ error: Error) -> String {
        if case KCPClientError.rpcError(let response) = error, response.error.data.kind == .notAuthorized {
            return "המחשב עדיין לא מאפשר לטלפון לצפות במסופים. הפלט שכבר הוצג נשמר. ההרשאה ניתנת במחשב."
        }
        if error is MacRefusal {
            return "המחשב דחה את הבקשה. הפלט שכבר הוצג נשמר. נסו שוב בעוד רגע."
        }
        return "אין חיבור למסוף. הפלט שכבר הוצג נשמר והקריאה תמשיך כשהחיבור יחזור."
    }
}
