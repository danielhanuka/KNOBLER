import KnoblerKit

/// Hebrew chrome for the workspace panes. Paths, diffs and code stay out of these strings.
enum WorkspaceCopy {
    static let subtitle = "סייר קבצים, עורך, חיפוש וסקירת שינויי Git."
    static let explorer = "סייר קבצים"
    static let editor = "עורך"
    static let search = "חיפוש בפרויקט"
    static let searchField = "טקסט לחיפוש בקוד..."
    static let git = "מצב גרסאות (Git)"
    static let stageHunk = "הכנסת מקטע לאינדקס"
    static let definition = "מעבר להגדרה"
    static let diagnostics = "אבחון שפה"
    static let palette = "לוח פקודות"
    static let review = "סקירת שינויים"
    static let accept = "אישור"
    static let reject = "דחייה"
    static let comment = "הערה לסוכן"
    static let sendComment = "שליחת הערה"
    static let gate = "פלט הבדיקה"
    static let openFolder = "פתיחת תיקייה"
    static let up = "תיקייה למעלה"
    static let step = "שלב"
    static let unassigned = "שינויים ללא שלב בתוכנית"
    static let saved = "הקובץ נשמר."
    static let rejectedToWorker = "הדחייה נשלחה לעובד עם ההערה."
    static let noLanguageServer = "אין שרת שפה לקובץ הזה. האבחון לא השתנה. ממשיכים עם חיפוש מילוני להגדרות."
    static let daemonMissing = "השירות המקומי אינו מחובר. שום קובץ לא שונה. מפעילים את השירות ומנסים שוב."
    static let surfaceMissing = "ערכת התצוגה לא נמצאה. העורך לא נפתח. בונים את ערכת התצוגה ופותחים שוב."
    static let emptyTree = "התיקייה ריקה."
    static let emptySearch = "אין תוצאות לחיפוש."
    static let emptyGit = "אין שינויים בגרסאות."
    static let emptyReview = "אין שינויי סוכן לסקירה."
    static let findAction = "חיפוש בפרויקט"
    static let definitionAction = "מעבר להגדרה"
    static let stageAction = "הכנסת מקטע לאינדקס"
    static let reviewAction = "פתיחת סקירת השינויים"
    static let diagnosticsReady = "האבחון התקבל."

    static var audited: [String] {
        [
            subtitle, explorer, editor, search, searchField, git, stageHunk, definition, diagnostics,
            palette, review, accept, reject, comment, sendComment, gate, openFolder, up, step,
            unassigned, saved, rejectedToWorker, noLanguageServer, daemonMissing, surfaceMissing,
            emptyTree, emptySearch, emptyGit, emptyReview, findAction, definitionAction, stageAction,
            reviewAction, diagnosticsReady,
        ]
    }
}

struct WorkspaceFailure: Error, Equatable {
    var happened: String
    var preserved: String
    var next: String
    var kind: String?

    var text: String { [happened, preserved, next].joined(separator: "\n") }

    static func catalog(_ kind: ErrorKind) -> WorkspaceFailure {
        let copy = HebrewCatalog.errorCopy(for: kind)
        return WorkspaceFailure(happened: copy.happened, preserved: copy.preserved, next: copy.next, kind: kind.rawValue)
    }

    static func from(_ error: Error) -> WorkspaceFailure {
        if let failure = error as? WorkspaceFailure { return failure }
        if case KCPClientError.rpcError(let response) = error {
            return catalog(response.error.data.kind)
        }
        if case KCPClientError.notConnected = error {
            return WorkspaceFailure(
                happened: "השירות המקומי אינו מחובר.",
                preserved: "שום קובץ לא שונה.",
                next: "מפעילים את השירות ומנסים שוב.",
                kind: "not_connected"
            )
        }
        return WorkspaceFailure(
            happened: "הפעולה לא הושלמה.",
            preserved: "הקבצים שנשמרו נשארו כפי שהיו.",
            next: "בודקים את החיבור לשירות ומנסים שוב.",
            kind: "client"
        )
    }
}
