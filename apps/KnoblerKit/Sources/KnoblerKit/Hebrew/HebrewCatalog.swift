import Foundation

public struct HebrewErrorCopy: Codable, Equatable, Sendable {
    public let happened: String
    public let preserved: String
    public let next: String

    public init(happened: String, preserved: String, next: String) {
        self.happened = happened
        self.preserved = preserved
        self.next = next
    }

    public var combinedText: String {
        [happened, preserved, next].joined(separator: "\n")
    }
}

/// Canonical Hebrew message catalog matching `fixtures/hebrew/messages.json` (HEB-01, Rule 10).
public enum HebrewCatalog {
    public static let errors: [ErrorKind: HebrewErrorCopy] = [
        .staleRevision: HebrewErrorCopy(
            happened: "הפריט השתנה מאז שהוצג. הפעולה לא הוחלה.",
            preserved: "הגרסה העדכנית נשארה כפי שהיא.",
            next: "יש לטעון את הגרסה העדכנית ולבדוק שוב את השינוי המבוקש."
        ),
        .notAuthorized: HebrewErrorCopy(
            happened: "אין הרשאה לביצוע הפעולה.",
            preserved: "הפעולה שנדחתה לא שינתה את הפריט.",
            next: "יש לבדוק את הרשאות הגישה או את הצימוד של המכשיר."
        ),
        .policyDenied: HebrewErrorCopy(
            happened: "מדיניות הפרויקט חסמה את הפעולה.",
            preserved: "הפעולה החסומה לא הוחלה.",
            next: "יש לבדוק את פרטי המדיניות ולבחור פעולה מותרת."
        ),
        .budgetBlocked: HebrewErrorCopy(
            happened: "בדיקת התקציב חסמה את ההפעלה.",
            preserved: "תוכנית העבודה נשארה זמינה לעיון.",
            next: "יש לבדוק את מצב החיוב והמכסה של הספק לפני בחירת דרך להמשך."
        ),
        .quotaExhausted: HebrewErrorCopy(
            happened: "מכסת השימוש של הספק אזלה.",
            preserved: "תוצאות שכבר נשמרו זמינות ביומן ההרצה.",
            next: "יש לבדוק מתי המכסה מתחדשת ולעיין במצב ההרצה לפני המשך."
        ),
        .outcomeUnknown: HebrewErrorCopy(
            happened: "לא ניתן לקבוע אם הפעולה הסתיימה או אם החילה שינויים.",
            preserved: "יומן ההרצה מציג את מה שנרשם עד כה.",
            next: "יש לבדוק את מצב הפרויקט ואת יומן ההרצה לפני ניסיון נוסף."
        ),
        .providerUnavailable: HebrewErrorCopy(
            happened: "ספק ההרצה אינו זמין.",
            preserved: "תוצאות שכבר נשמרו זמינות ביומן ההרצה.",
            next: "יש לבדוק את מצב הספק ואת מצב ההרצה לפני המשך."
        ),
        .snapshotRequired: HebrewErrorCopy(
            happened: "רצף האירועים המבוקש כבר אינו זמין לסנכרון.",
            preserved: "הפעולה הזו לא שינתה את המצב השמור בשירות המקומי.",
            next: "יש לטעון תמונת מצב עדכנית (Snapshot) ולחדש את הסנכרון ממנה."
        ),
        .invalid: HebrewErrorCopy(
            happened: "הבקשה כוללת ערך חסר או לא תקין.",
            preserved: "הבקשה שנדחתה לא הוחלה.",
            next: "יש לבדוק את פרטי הבקשה, לתקן את הערך ולשלוח שוב."
        ),
    ]

    public static func errorCopy(for kind: ErrorKind) -> HebrewErrorCopy {
        errors[kind] ?? errors[.invalid]!
    }

    public static func errorCopy(forRawKind rawKind: String?) -> HebrewErrorCopy {
        guard let rawKind, let parsed = ErrorKind(rawValue: rawKind) else {
            return errors[.invalid]!
        }
        return errorCopy(for: parsed)
    }

    public static func label(for state: TaskState) -> String {
        switch state {
        case .proposed: return "בהצעה"
        case .approved: return "לאחר אישור"
        case .running: return "בהרצה"
        case .verifying: return "בבדיקה"
        case .done: return "הושלם"
        case .failed: return "נכשל"
        case .stopped: return "נעצר"
        case .outcomeUnknown: return "תוצאה לא ידועה"
        }
    }

    /// UI chrome strings (Hebrew-first, plain and direct, with English on first use for technical terms).
    public enum UI {
        public static let appTitle = "קנובלר"
        public static let project = "פרויקט"
        public static let projects = "פרויקטים"
        public static let selectProject = "בחירת פרויקט"
        public static let openProject = "פתיחת פרויקט"
        public static let chooseProjectFolder = "בחירת תיקיית פרויקט…"
        public static let chooseProjectFolderMessage = "יש לבחור תיקייה שמכילה מאגר Git מקומי."
        public static let notGitRepository = HebrewErrorCopy(
            happened: "התיקייה שנבחרה אינה מאגר Git.",
            preserved: "לא נפתח פרויקט ולא בוצע שינוי בתיקייה.",
            next: "יש לבחור תיקייה שמכילה מאגר Git או ליצור מאגר ולנסות שוב."
        )
        public static let noProjectSelected = "טרם נבחר פרויקט"
        public static let conversation = "שיחה"
        public static let sessionModel = "מודל השיחה"
        public static let newConversation = "שיחה חדשה"
        public static let conversationAlreadyOpen = "כבר פתוחה שיחה בפרויקט"
        public static let chatPlaceholder = "כתיבת הודעה למנהל..."
        public static let send = "שליחה"
        public static let manager = "מנהל"
        public static let owner = "בעלים"
        public static let system = "מערכת"
        public static let plan = "תוכנית"
        public static let proposal = "הצעה"
        public static let proposePlan = "הצעת תוכנית"
        public static let approval = "אישור"
        public static let approve = "אישור"
        public static let reject = "דחייה"
        public static let startRun = "התחלת הרצה"
        public static let stop = "עצירה"
        public static let stopFirstUse = "עצירה (STOP)"
        public static let resume = "המשך הרצה"
        public static let waitForCommand = "פעולה מתבצעת"
        public static let runNeedsApproval = "נדרש אישור לתוכנית"
        public static let runAlreadyRunning = "ההרצה כבר פעילה"
        public static let runAlreadyDone = "ההרצה כבר הסתיימה"
        public static let runMustResume = "יש לחדש את ההרצה"
        public static let noPlanPendingApproval = "אין הצעה שממתינה לאישור"
        public static let history = "היסטוריה"
        public static let searchHistory = "חיפוש בהיסטוריה..."
        public static let diff = "השוואת שינויים"
        public static let diffFirstUse = "השוואת שינויים (Diff)"
        public static let terminalFirstUse = "מסוף (Terminal)"
        public static let snapshotFirstUse = "תמונת מצב (Snapshot)"
        public static let workspace = "סביבת עבודה"
        public static let preview = "תצוגה מקדימה"
        public static let activity = "פעילות"
        public static let notifications = "התראות"
        public static let academy = "אקדמיה"
        public static let voice = "קול"
        public static let specs = "מפרטים"
        public static let reconnect = "חיבור מחדש"
        public static let connected = "מחובר"
        public static let disconnected = "מנותק"
        public static let sync = "סנכרון"
        public static let pathsLabel = "נתיבים"
        public static let specialistsLabel = "מומחים"
        public static let evidenceLabel = "ראיות צפויות"
        public static let budgetLabel = "תקציב"
        public static let checkCommandLabel = "פקודת בדיקה"
        public static let exitCodeLabel = "קוד יציאה"
        public static let resumeBeforeApproval = "הפרויקט נעצר. כדי לאשר או להתחיל, יש לחדש את ההרצה."
        public static let workPreservedNotice = "ההרצה נעצרה והעבודה נשמרה."
        public static let approvalExpired = HebrewErrorCopy(
            happened: "תוקף האישור של התוכנית פג, ולכן השלב לא הורץ.",
            preserved: "העבודה שכבר נשמרה נשארה כפי שהיא ושום דבר חדש לא הוחל.",
            next: "יש להציע את התוכנית מחדש ולאשר אותה שוב."
        )
        public static let proposeAgain = "הצעה מחדש"
        public static let noDiffYet = "טרם התקבלה השוואת שינויים."
        public static let noHistoryYet = "אין עדיין אירועים בהיסטוריה."
        public static let noProposalYet = "טרם הוצעה תוכנית עבור השיחה הנוכחית."
        public static let moduleUnavailablePrefix = "מודול עתידי"
        public static let dismissError = "סגירת הודעה"
        public static let planGoal = "מטרה"
        public static let planExecutor = "מבצע"
        public static let planWriteBoundary = "גבול כתיבה"
        public static let planNetwork = "רשת"
        public static let planBudget = "תקציב"
        public static let planSteps = "שלבים"
        public static let runState = "מצב הרצה"
        public static let stepRunning = "בביצוע"
        public static let stepDone = "הושלם"
        public static let stepFailed = "נכשל"
        public static let noRunYet = "ההרצה טרם התחילה."
        public static let projectsFromDaemon = "פרויקטים בשירות"
        public static let noProjectsYet = "אין עדיין פרויקטים. יש לבחור תיקייה."
        public static let revisionLabel = "גרסה"
        public static let sequenceLabel = "רצף"
        public static let commandsMenu = "פקודות"
        public static let modulesSection = "מודולים"
        public static let statusSection = "מצב חיבור"
        public static let workerStepCompleted = "הושלם שלב עבודה"
        public static let reviewCompleted = "הבדיקה הושלמה"
    }
}
