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
}
