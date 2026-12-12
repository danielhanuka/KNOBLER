import Foundation
import KnoblerKit

/// iPhone-only Hebrew chrome. Shared terms come from `HebrewCatalog`; nothing here uses bidi control characters.
public enum PhoneCopy {
    public static let tabPlan = HebrewCatalog.UI.plan
    public static let tabDiff = HebrewCatalog.UI.diff
    public static let tabStatus = "מצב"
    public static let approveConfirmTitle = "לאשר את התוכנית?"
    public static let approveConfirmMessage = "לאחר האישור אפשר להתחיל הרצה. עצירה זמינה בכל רגע."
    public static let cancel = "ביטול"
    public static let rejectReason = "נדחה על ידי הבעלים"
    public static let runState = "מצב הרצה"
    public static let noRun = "אין הרצה פעילה."
    public static let stepsLabel = "שלבים שהושלמו"
    public static let lastError = "השגיאה האחרונה"
    public static let notConfigured = "לא הוגדר חיבור לשירות המקומי."
    public static let connectHint = "יש להפעיל את האפליקציה עם כתובת השירות."

    public static let pairingSection = "התאמה למחשב"
    public static let createKey = "הפקת מפתח למכשיר"
    public static let announceHint = "במחשב, עם שירות שהופעל עם --lan, הריצו את הפקודה הבאה והדביקו כאן את שורת ה־JSON שתתקבל. הקוד תקף לשתי דקות."
    public static let invitationPlaceholder = "שורת ה־JSON מהמחשב"
    public static let projectPlaceholder = "מזהה הפרויקט (project)"
    public static let copyCommand = "העתקת הפקודה"
    public static let pairNow = "התאמה"
    public static let pairedProject = "פרויקט"
    public static let pairedUntil = "ההתאמה בתוקף עד"
    public static let unpair = "הסרת ההתאמה מהמכשיר"
    public static let unpaired = "ההתאמה הוסרה מהמכשיר. המפתחות נמחקו. כדי לבטל גם במחשב הריצו kn device revoke."
    public static let revoked = "המחשב ביטל את המכשיר. המפתחות במכשיר נמחקו והעבודה במחשב לא השתנתה. כדי להמשיך יש להתאים מחדש."

    public static let missingProject = "חסר מזהה פרויקט. יש להקליד אותו בשדה שמעל, ורק אז תוצג הפקודה להרצה במחשב."
    public static let missingInvitation = "חסרה שורת ה־JSON מהמחשב. הדביקו אותה בשדה למטה כדי להפעיל את ההתאמה."
    public static let projectLabel = "מזהה הפרויקט"

    /// The command to run on the Mac, or nil while the project id is empty. It never holds a placeholder.
    public static func announceCommand(project: String, publicKey: String) -> String? {
        let id = project.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !id.isEmpty else { return nil }
        return "kn device pair --project \(shellWord(id)) --device-public \(publicKey)"
    }

    /// Plain identifiers stay as typed; anything else is single-quoted so the shell reads one word.
    static func shellWord(_ text: String) -> String {
        let plain = text.unicodeScalars.allSatisfy { ($0.isASCII && ($0.properties.isAlphabetic || ("0"..."9").contains(Character($0)))) || "-_.:/@".unicodeScalars.contains($0) }
        return plain ? text : "'" + text.replacingOccurrences(of: "'", with: "'\\''") + "'"
    }

    /// What happened, what was preserved and what to do next (HEBREW_UX §10).
    public static func pairingError(_ error: Error) -> String {
        switch error {
        case PairingError.invalid:
            return "השורה שהודבקה אינה הזמנה תקינה. דבר לא השתנה. הדביקו את כל שורת ה־JSON של kn device pair."
        case PairingError.codeExpired:
            return "תוקף הקוד פג. דבר לא השתנה. הפיקו קוד חדש עם kn device pair."
        case MacChannelError.offLAN:
            return "הכתובת אינה ברשת המקומית ולכן נדחתה. דבר לא נשלח. הפעילו את השירות עם כתובת מקומית."
        case is MacChannelError:
            return "אין חיבור למחשב. דבר לא השתנה. בדקו ששני המכשירים באותה רשת, שהשירות פועל עם --lan ושהמפתח הוכרז."
        case let refusal as MacRefusal:
            return "המחשב דחה את הבקשה (\(refusal.kind)). דבר לא השתנה. הפיקו קוד חדש עם kn device pair."
        default:
            return "ההתאמה נכשלה. דבר לא השתנה. נסו שוב עם קוד חדש."
        }
    }
}
