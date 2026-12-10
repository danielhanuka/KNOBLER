import Foundation
import KnoblerKit

/// Hebrew chrome for the menu-bar helper. Inserted identifiers are isolated at runtime
/// so the source stays free of bidi control characters (HEB-01 rule 3, rule 5).
enum NotifyCopy {
    static let menuTitle = HebrewCatalog.UI.notifications
    static let menuTooltip = "\(HebrewCatalog.UI.appTitle) — \(HebrewCatalog.UI.notifications)"
    static let approve = HebrewCatalog.UI.approve
    /// A notification is often the first place this term appears, so it uses the catalog's first-use form.
    static let stop = HebrewCatalog.UI.stopFirstUse
    static let open = "פתיחה"
    static let approvalTitle = "נדרש אישור"
    static let resultTitle = "תוצאה מוכנה"
    static let failureTitle = "הפעולה נכשלה"
    static let subscribed = "מנוי לאירועים פעיל"
    static let notSubscribed = "המנוי אינו פעיל"
    static let windowClosed = "החלון הראשי סגור"
    static let windowOpen = "החלון הראשי פתוח"
    static let touchIDReason = "אישור התוכנית דורש Touch ID"
    static let pendingPrefix = "ממתינים לאישור"
    static let helperIdle = "העוזר טרם הופעל"
    static let loginItemLabel = "פריט התחברות"

    static func approvalBody(entity: String) -> String {
        "תוכנית \(NotifyBidi.isolateLTR(entity)) ממתינה לאישור. נדרש Touch ID."
    }

    static func resultBody(entity: String) -> String {
        "התוצאה עבור \(NotifyBidi.isolateLTR(entity)) מוכנה."
    }

    static func failureBody(entity: String) -> String {
        "הפעולה עבור \(NotifyBidi.isolateLTR(entity)) נכשלה. העבודה שנשמרה לא נמחקה."
    }

    static func rejection(_ error: ApprovalVerifyError) -> (happened: String, preserved: String, next: String) {
        switch error {
        case .biometricRequired:
            return (
                "אישור בלי Touch ID נדחה.",
                "לא נוצרה חתימה והתוכנית לא אושרה.",
                "יש לאשר שוב עם Touch ID מתוך ההתראה."
            )
        case .unsigned:
            return (
                "אישור בלי חתימה נדחה.",
                "התוכנית נשארה ללא אישור.",
                "יש לאשר מחדש עם Touch ID."
            )
        case .replayed:
            return (
                "האישור הזה כבר נשלח ונדחה ככפילות.",
                "האישור הראשון נשאר בתוקף. לא נשלח אישור נוסף.",
                "אין צורך לאשר שוב את אותה תוכנית."
            )
        case .expired:
            return (
                "תוקף האישור פג.",
                "התוכנית לא אושרה.",
                "יש לבקש הצעה עדכנית ולאשר אותה מחדש."
            )
        case .stale, .badSignature:
            return (
                "האישור אינו תואם לטביעת התוכנית או לגרסה.",
                "התוכנית לא אושרה.",
                "יש לטעון את ההצעה העדכנית ולאשר אותה."
            )
        case .invalid, .secureEnclaveUnavailable:
            return (
                "לא ניתן לחתום על האישור.",
                "התוכנית לא אושרה.",
                "יש לנסות שוב מתוך ההתראה."
            )
        }
    }
}

enum NotifyBidi {
    /// U+2066 LRI and U+2069 PDI, built from scalars so the source file has no bidi marks.
    static func isolateLTR(_ value: String) -> String {
        String(Unicode.Scalar(0x2066)!) + value + String(Unicode.Scalar(0x2069)!)
    }
}

/// Event-to-notification budget. P22 in `docs/PERFORMANCE_TARGETS.md` is the only
/// event-to-notification row (median ≤ 800 ms). The same file says p95 must not exceed 2× the median target.
enum NotifyPerformanceBudget {
    static let medianNanoseconds: UInt64 = 800_000_000
    static let p95Nanoseconds: UInt64 = 1_600_000_000
    static let repetitions = 3
    static let warmupSamples = 20
    static let measuredSamples = 200
}
