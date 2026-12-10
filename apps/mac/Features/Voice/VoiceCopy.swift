import KnoblerKit

/// Hebrew chrome for the voice/dictation pane (MAC-10).
enum VoiceCopy {
    static let subtitle = "הכתבה קולית בעברית עם מונחים באנגלית אל השיחה והעורך."
    static let start = "התחלת הכתבה"
    static let stop = "סיום הכתבה"
    static let listening = "מאזין..."
    static let pendingTitle = "הטקסט שהוכתב ממתין לאישור"
    static let confirm = "אישור והכנסה"
    static let cancel = "ביטול"
    static let send = "שליחה"
    static let target = "יעד ההכתבה"
    static let targetChat = "שיחה"
    static let targetEditor = "עורך"
    static let inserted = "הוכנס אל סמן הכתיבה."
    static let cancelled = "ההכתבה בוטלה. שום טקסט לא הוכנס."
    static let sent = "נשלח."
    static let emptyTranscript = "לא זוהה טקסט. מתחילים את ההכתבה שוב."
    static let englishTerms = "מונחים באנגלית"
    static let ready = "מוכן להכתבה."
    static let chatDraft = "טיוטת ההודעה"
    static let editorDraft = "טקסט בעורך"

    static let notAvailable = VoiceFailure(
        happened: "זיהוי דיבור בעברית אינו זמין במכשיר הזה.",
        preserved: "שום טקסט לא הוכתב.",
        next: "בודקים את הגדרות הקול של המערכת ומנסים שוב.",
        kind: "unavailable"
    )

    static let permissionMissing = VoiceFailure(
        happened: "אין הרשאת מיקרופון.",
        preserved: "ההכתבה לא החלה.",
        next: "מאשרים גישה למיקרופון בהגדרות המערכת ומנסים שוב.",
        kind: "permission"
    )

    static let unconfirmedError = VoiceFailure(
        happened: "יש טקסט מוכתב שעדיין לא אושר.",
        preserved: "הטקסט המוכתב נשאר ממתין לאישור.",
        next: "מאשרים את הטקסט או מבטלים אותו לפני השליחה.",
        kind: "unconfirmed"
    )

    static let bidiError = VoiceFailure(
        happened: "הטקסט המוכתב כולל תו עיצוב כיוון אסור.",
        preserved: "שום טקסט לא הוכנס.",
        next: "חוזרים על ההכתבה בלי תווי כיוון נסתרים.",
        kind: "bidi"
    )

    static let daemonMissing = VoiceFailure(
        happened: "השירות המקומי אינו מחובר.",
        preserved: "טיוטת ההודעה נשמרה ולא אבדה.",
        next: "מפעילים את השירות ומנסים לשלוח שוב.",
        kind: "not_connected"
    )

    static var audited: [String] {
        [
            subtitle, start, stop, listening, pendingTitle, confirm, cancel, send, target,
            targetChat, targetEditor, inserted, cancelled, sent, emptyTranscript, englishTerms, ready,
            chatDraft, editorDraft,
            notAvailable.happened, notAvailable.preserved, notAvailable.next,
            permissionMissing.happened, permissionMissing.preserved, permissionMissing.next,
            unconfirmedError.happened, unconfirmedError.preserved, unconfirmedError.next,
            bidiError.happened, bidiError.preserved, bidiError.next,
            daemonMissing.happened, daemonMissing.preserved, daemonMissing.next,
        ]
    }
}

/// Three-part Hebrew error: what happened, what was preserved, what to do next (HEB-10).
struct VoiceFailure: Error, Equatable {
    var happened: String
    var preserved: String
    var next: String
    var kind: String?

    var text: String { [happened, preserved, next].joined(separator: "\n") }

    static func catalog(_ kind: ErrorKind) -> VoiceFailure {
        let copy = HebrewCatalog.errorCopy(for: kind)
        return VoiceFailure(happened: copy.happened, preserved: copy.preserved, next: copy.next, kind: kind.rawValue)
    }

    static func from(_ error: Error) -> VoiceFailure {
        if let failure = error as? VoiceFailure { return failure }
        if case KCPClientError.rpcError(let response) = error {
            return catalog(response.error.data.kind)
        }
        if case KCPClientError.notConnected = error {
            return VoiceCopy.daemonMissing
        }
        return VoiceFailure(
            happened: "הפעולה לא הושלמה.",
            preserved: "טיוטת ההודעה נשמרה ולא אבדה.",
            next: "בודקים את החיבור ומנסים שוב.",
            kind: "client"
        )
    }
}
