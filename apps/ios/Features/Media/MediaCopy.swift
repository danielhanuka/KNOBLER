import Foundation

/// Hebrew chrome for the media surfaces: what happened, what was kept, what to do next (HEBREW_UX §10).
public enum MediaCopy {
    public static let attachTitle = "קבצים ותמונות"
    public static let pickFile = "צירוף קובץ"
    public static let pickPhoto = "צירוף תמונה"
    public static let takePhoto = "צילום"
    public static let uploaded = "נשלח למשימה"
    public static let hashLabel = "טביעת SHA-256"
    public static let diffTitle = "שינויים"
    public static let noDiff = "אין שינויים להצגה."
    public static let liveTitle = "אירועים חיים"
    public static let noEvents = "עדיין אין אירועים."
    public static let cameraUnavailable = "המצלמה אינה זמינה במכשיר הזה. דבר לא נשלח. אפשר לצרף תמונה מהספרייה."

    public static func progress(sent: UInt64, of size: UInt64) -> String { "נשלחו \(sent) מתוך \(size) בתים" }

    public static func uploadError(_ error: Error) -> String {
        switch error {
        case AttachmentError.tooLarge:
            return "הקובץ גדול מהמותר (256MB). דבר לא נשלח. בחרו קובץ קטן יותר."
        case AttachmentError.hashMismatch:
            return "המחשב קיבל קובץ שונה מהמקור, ולכן לא נשמר. הקובץ במכשיר לא השתנה. נסו לשלוח שוב."
        case AttachmentError.unreadable:
            return "אי אפשר לקרוא את הקובץ. דבר לא נשלח. בחרו אותו שוב."
        case AttachmentError.stalled:
            return "השליחה נעצרה לפני שהסתיימה. מה שנשלח נשמר במחשב והשליחה הבאה תמשיך ממנו."
        default:
            return "אין חיבור למחשב. מה שנשלח נשמר והשליחה הבאה תמשיך ממנו."
        }
    }
}
