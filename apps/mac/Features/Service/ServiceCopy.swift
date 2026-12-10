import Foundation
import KnoblerKit

/// Hebrew chrome for the Service module. Inserted identifiers (paths, labels, PIDs)
/// are isolated at runtime so the source stays free of bidi control characters
/// (HEB-01 rule 3, rule 5). Error text states what happened, what was preserved and
/// what to do next (rule 10).
enum ServiceCopy {
    static let moduleTitle = "שירות (Service)"
    static let moduleSubtitle = "מצב השירות המקומי, רישום בהתחברות ושמירה על ה-Mac ער בזמן הרצות."

    static let serviceRunning = "השירות המקומי פועל"
    static let serviceStopped = "השירות המקומי אינו פועל"
    static let serviceUnreachable = "לא ניתן להתחבר אל השירות המקומי"
    static let serviceUnknown = "מצב השירות המקומי לא ידוע"

    static let registrationLabel = "רישום בהתחברות"
    static let registered = "רשום כפריט התחברות"
    static let notRegistered = "אינו רשום כפריט התחברות"
    static let requiresApproval = "ממתין לאישור בהגדרות המערכת"
    static let notFound = "לא נמצא רישום עבור השירות"

    static let oneInstance = "מופע יחיד לכל משתמש"
    static let processLabel = "תהליך"
    static let socketLabel = "שקע מקומי (Socket)"
    static let dataRootLabel = "תיקיית הנתונים"
    static let pidLabel = "מזהה תהליך (PID)"
    static let runningLabel = "פועל"
    static let notRunningLabel = "אינו פועל"
    static let presentLabel = "קיים"
    static let absentLabel = "חסר"

    static let keepAwake = "לשמור את ה-Mac ער בזמן הרצות"
    static let keepAwakeDetail = "הרחבת הפעלה תוחזק רק כל עוד יש הרצה פעילה."
    static let powerAssertionActive = "הרחבת הפעלה פעילה"
    static let powerAssertionInactive = "אין הרחבת הפעלה"

    static let recover = "הפעלת השירות מחדש"
    static let openSystemSettings = "פתיחת הגדרות המערכת"
    static let checkNow = "בדיקה כעת"

    static let helperIdle = "שירות טרם הופעל"

    /// Honest copy for a service that launchd reports as not enabled. States what
    /// happened, what was preserved and what to do next (HEB-01 rule 10).
    static func disabled(_ status: ServiceRegistrationStatus) -> (happened: String, preserved: String, next: String) {
        switch status {
        case .requiresApproval:
            return (
                "השירות ממתין לאישור בהגדרות המערכת.",
                "הנתונים נשארו ללא שינוי והשירות לא הופעל מחדש.",
                "יש לאשר את השירות ב'פריטי התחברות' בהגדרות המערכת."
            )
        case .notFound:
            return (
                "רישום השירות לא נמצא.",
                "הנתונים נשארו ללא שינוי.",
                "יש לפתוח את הגדרות המערכת ולרשום את השירות שוב."
            )
        case .notRegistered:
            return (
                "השירות הושבת בהגדרות המערכת.",
                "הנתונים נשארו ללא שינוי. לא הופעל מופע נוסף.",
                "יש להפעיל את השירות ב'פריטי התחברות' או להפעילו מחדש כאן."
            )
        case .enabled, .unknown:
            return (
                "מצב הרישום של השירות אינו תקין.",
                "הנתונים נשארו ללא שינוי.",
                "יש לבדוק את 'פריטי התחברות' בהגדרות המערכת."
            )
        }
    }

    /// Values audited by the acceptance clause for bidi cleanliness and completeness.
    static let audited: [String] = [
        moduleTitle, moduleSubtitle,
        serviceRunning, serviceStopped, serviceUnreachable, serviceUnknown,
        registrationLabel, registered, notRegistered, requiresApproval, notFound,
        oneInstance, processLabel, socketLabel, dataRootLabel, pidLabel,
        runningLabel, notRunningLabel, presentLabel, absentLabel,
        keepAwake, keepAwakeDetail, powerAssertionActive, powerAssertionInactive,
        recover, openSystemSettings, checkNow, helperIdle,
    ]
}

enum ServiceBidi {
    /// U+2068 FSI and U+2069 PDI, built from scalars so the source file has no bidi marks.
    static func isolateLTR(_ value: String) -> String {
        String(Unicode.Scalar(0x2068)!) + value + String(Unicode.Scalar(0x2069)!)
    }

    static func isolate(_ value: CustomStringConvertible) -> String {
        isolateLTR(value.description)
    }
}
