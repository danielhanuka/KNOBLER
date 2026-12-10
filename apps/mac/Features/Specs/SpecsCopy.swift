import KnoblerKit

/// Hebrew chrome for the specs/plans panes. Paths, code and diffs stay out of these strings.
enum SpecsCopy {
    static let subtitle = "מפרטים, תוכניות והחלטות בעריכה משותפת עם מעקב שינויים."
    static let documents = "מסמכים ותוכניות"
    static let newDocument = "מסמך חדש"
    static let untitled = "מסמך ללא כותרת"
    static let editor = "עורך המפרט"
    static let preview = "תצוגה מעובדת"
    static let trackedChanges = "מעקב שינויים"
    static let submit = "הגשה כשינויים"
    static let accept = "אישור"
    static let reject = "דחייה"
    static let acceptAll = "אישור הכול"
    static let rejectAll = "דחיית הכול"
    static let byOwner = "הבעלים"
    static let byAgent = "הסוכן"
    static let inserted = "נוסף"
    static let deleted = "נמחק"
    static let replaced = "הוחלף"
    static let noChanges = "אין שינויים ממתינים."
    static let noDocuments = "אין עדיין מסמכים. יוצרים מסמך חדש."
    static let emptyDocument = "המסמך ריק."
    static let merged = "השינוי אושר והוחל."
    static let rejected = "השינוי נדחה בלי לשנות את המסמך."
    static let published = "השינויים נשלחו לשירות המקומי."
    static let ownerEditHint = "העריכה שלך מוצגת כשינוי ממתין עד שתאושר."
    static let agentEditHint = "שינוי של הסוכן ממתין לאישורך."

    static let staleError = SpecsFailure(
        happened: "הסוכן ערך גרסה קודמת של המסמך.",
        preserved: "המסמך והטקסט שהקלדת לא השתנו.",
        next: "מבקשים מהסוכן לערוך שוב את הגרסה הנוכחית.",
        kind: "stale"
    )

    static let heldError = SpecsFailure(
        happened: "עריכה של הסוכן חופפת שינוי ממתין.",
        preserved: "העריכה שמורה בצד והמסמך לא השתנה.",
        next: "מאשרים או דוחים את השינוי הקיים, ואז העריכה תיבדק שוב.",
        kind: "held"
    )

    static let unknownDocument = SpecsFailure(
        happened: "התקבלה עריכה למסמך שאינו פתוח.",
        preserved: "שום מסמך לא השתנה.",
        next: "מבקשים מהסוכן לשלוח את המסמך המלא.",
        kind: "unknown_document"
    )

    static let bidiError = SpecsFailure(
        happened: "הטקסט כולל תו עיצוב כיוון אסור.",
        preserved: "המסמך לא השתנה.",
        next: "מדביקים את הטקסט בלי תווי כיוון נסתרים.",
        kind: "bidi"
    )

    static let overlapError = SpecsFailure(
        happened: "העריכה חופפת שינוי ממתין קיים.",
        preserved: "המסמך לא השתנה.",
        next: "מאשרים או דוחים את השינוי הקיים, או מבטלים את העריכה החופפת.",
        kind: "overlap"
    )

    static let outOfBoundsError = SpecsFailure(
        happened: "העריכה מחוץ לתחומי המסמך.",
        preserved: "המסמך לא השתנה.",
        next: "בוחרים מקום בתוך הטקסט ומנסים שוב.",
        kind: "bounds"
    )

    static let daemonMissing = SpecsFailure(
        happened: "השירות המקומי אינו מחובר.",
        preserved: "השינויים שמורים בחלון הזה בלבד.",
        next: "מפעילים את השירות ומנסים שוב.",
        kind: "not_connected"
    )

    static var audited: [String] {
        let labels = [
            subtitle, documents, newDocument, untitled, editor, preview, trackedChanges, submit,
            accept, reject, acceptAll, rejectAll, byOwner, byAgent, inserted, deleted, replaced,
            noChanges, noDocuments, emptyDocument, merged, rejected, published, ownerEditHint, agentEditHint,
        ]
        let failures = [overlapError, outOfBoundsError, daemonMissing, staleError, heldError, unknownDocument, bidiError]
        return labels + failures.flatMap { [$0.happened, $0.preserved, $0.next] }
    }
}

/// Three-part Hebrew error: what happened, what was preserved, what to do next (HEB-10).
struct SpecsFailure: Error, Equatable {
    var happened: String
    var preserved: String
    var next: String
    var kind: String?

    var text: String { [happened, preserved, next].joined(separator: "\n") }

    static func catalog(_ kind: ErrorKind) -> SpecsFailure {
        let copy = HebrewCatalog.errorCopy(for: kind)
        return SpecsFailure(happened: copy.happened, preserved: copy.preserved, next: copy.next, kind: kind.rawValue)
    }

    static func from(_ error: Error) -> SpecsFailure {
        if let failure = error as? SpecsFailure { return failure }
        if case KCPClientError.rpcError(let response) = error {
            return catalog(response.error.data.kind)
        }
        if case KCPClientError.notConnected = error {
            return SpecsCopy.daemonMissing
        }
        return SpecsFailure(
            happened: "הפעולה לא הושלמה.",
            preserved: "המסמך נשאר כפי שהיה.",
            next: "בודקים את החיבור ומנסים שוב.",
            kind: "client"
        )
    }
}
