import Foundation

// Mac-side Academy engine. It mirrors `crates/knobler-learn/src/academy` (T83): the same
// concept ids, keywords, scoring (Asked -1, Unaided +1, ExerciseRight +2, ExerciseWrong -2;
// mastered at score >= 6) and Leitner intervals. The daemon stays the authority once it
// serves `academy.*`; until then this engine gives the Mac the same behaviour locally.

public enum AcademyDepth: String, CaseIterable, Codable, Sendable, Identifiable {
    case beginner, practical, advanced
    public var id: String { rawValue }
    var titleHebrew: String {
        switch self {
        case .beginner: return AcademyCopy.depthBeginner
        case .practical: return AcademyCopy.depthPractical
        case .advanced: return AcademyCopy.depthAdvanced
        }
    }
}

public enum AcademyEventKind: String, Codable, Sendable {
    case command, error, diff, decision
    var titleHebrew: String {
        switch self {
        case .command: return AcademyCopy.kindCommand
        case .error: return AcademyCopy.kindError
        case .diff: return AcademyCopy.kindDiff
        case .decision: return AcademyCopy.kindDecision
        }
    }
}

/// A real event the owner can ask about (command, error, diff or decision).
public struct AcademyEvent: Equatable, Identifiable, Sendable {
    public var id: String
    public var kind: AcademyEventKind
    public var text: String
    public var at: UInt64
    public init(id: String, kind: AcademyEventKind, text: String, at: UInt64) {
        self.id = id; self.kind = kind; self.text = text; self.at = at
    }
}

public struct AcademyConcept: Sendable {
    public let id: String
    public let titleHebrew: String
    public let prereqs: [String]
    public let keywords: [String]
    public let beginner: String
    public let practical: String
    public let advanced: String
}

public struct AcademyLesson: Equatable, Sendable {
    public let eventID: String
    public let eventText: String
    public let kind: AcademyEventKind
    public let concepts: [String]
    public let beginner: String
    public let practical: String
    public let advanced: String
    public func text(at depth: AcademyDepth) -> String {
        switch depth {
        case .beginner: return beginner
        case .practical: return practical
        case .advanced: return advanced
        }
    }
}

public enum AcademyGraph {
    private static func iso(_ s: String) -> String { AcademyBidi.isolate(s) }

    public static let concepts: [AcademyConcept] = [
        AcademyConcept(id: "build", titleHebrew: "בנייה (Build)", prereqs: ["shell"],
            keywords: ["cargo ", "build", "compile", "error[e", "linker", "swift build"],
            beginner: "בנייה הופכת קוד שנכתב על ידי בני אדם לתוכנית שהמחשב יכול להריץ.",
            practical: "הידור מדווח שגיאות עם קוד ומיקום; תקנו את הראשונה, כי האחרות נובעות ממנה לרוב.",
            advanced: "שגיאות בנייה נגזרות מסוגים, מחזור חיים או תלויות; נעילת גרסאות מבטיחה בנייה שחוזרת על עצמה."),
        AcademyConcept(id: "git", titleHebrew: "גיט (Git)", prereqs: ["shell"],
            keywords: ["git ", "commit", "branch", "merge", "rebase"],
            beginner: "גיט שומר היסטוריה של השינויים בפרויקט, כך שאפשר לחזור אחורה.",
            practical: "קומיט הוא תמונת מצב; ענף מאפשר לעבוד במקביל, ומיזוג מחבר ענפים חזרה.",
            advanced: "קומיטים הם צמתים בגרף מכוון חסר מעגלים; ענף הוא מצביע, ו-\(iso("rebase")) כותב היסטוריה מחדש."),
        AcademyConcept(id: "knobler", titleHebrew: "מושגי \(iso("KNOBLER"))", prereqs: ["git", "review"],
            keywords: ["knobler", "daemon", "gate", "task-"],
            beginner: "מערכת \(iso("KNOBLER")) מנהלת סוכני קוד מאחורי הקלעים ומציגה לכם את התוצאה.",
            practical: "הדימון מחזיק את המצב; הלקוחות שולחים פקודות ומציגים אירועים; רק שער הבדיקות קובע שהמשימה הושלמה.",
            advanced: "כל משימה רצה בענף ובעץ עבודה משלה, עם היקף נאכף פעמיים וסקירה בלתי תלויה לפני מיזוג."),
        AcademyConcept(id: "review", titleHebrew: "סקירה (Review)", prereqs: ["git", "testing"],
            keywords: ["review", "verdict", "diff", "pull request"],
            beginner: "סקירה היא מבט שני של מישהו אחר על השינוי לפני שמקבלים אותו.",
            practical: "סוקר טוב מריץ מחדש את הבדיקות ואינו סומך על דוח הכותב.",
            advanced: "סקירה בלתי תלויה, במודל אחר, מצמצמת הטיה משותפת; הפסק נשען על ראיות שניתן לשחזר."),
        AcademyConcept(id: "security", titleHebrew: "אבטחה", prereqs: ["shell"],
            keywords: ["secret", "token", "permission", "denied", "sandbox", "policy"],
            beginner: "אבטחה פירושה לשמור שסודות והקבצים שלכם לא נחשפים ולא משתנים בלי רשותכם.",
            practical: "הרשאה נדחתה אינה תקלה אלא הגנה; בקשו הרשאה צרה במקום לעקוף אותה.",
            advanced: "האכיפה נעשית בגבול הביצוע, ולא בהנחיה למודל; בדיקה חיצונית מוכיחה שהיא פועלת."),
        AcademyConcept(id: "shell", titleHebrew: "מעטפת (shell)", prereqs: [],
            keywords: ["ls ", "cd ", "echo ", "grep ", "$ ", "bash", "zsh"],
            beginner: "המעטפת היא חלון שבו מקלידים פקודות והמחשב מבצע אותן.",
            practical: "כל פקודה מקבלת ארגומנטים ודגלים; קוד היציאה 0 מציין הצלחה וכל ערך אחר מציין כשל.",
            advanced: "המעטפת יוצרת תהליך בן, מעבירה סביבה ומחברת צינורות; בדקו קוד יציאה ואל תניחו הצלחה."),
        AcademyConcept(id: "testing", titleHebrew: "בדיקות", prereqs: ["shell"],
            keywords: ["test", "assert", "failed", "panicked"],
            beginner: "בדיקה היא תוכנית קטנה שמוודאת שהקוד עושה את מה שציפינו.",
            practical: "בדיקה שנכשלת מצביעה על התנהגות שונה מהצפוי; קראו את הציפייה מול התוצאה.",
            advanced: "בדיקות דטרמיניסטיות ומבודדות הן הראיה היחידה להצלחה; בדיקה גחמנית מפרה את האמון."),
    ]

    public static func concept(_ id: String) -> AcademyConcept? { concepts.first { $0.id == id } }

    /// Concepts an event touches, in id order (the same order as the daemon engine).
    public static func detect(_ text: String) -> [String] {
        let low = text.lowercased()
        return concepts.filter { c in c.keywords.contains { low.contains($0) } }.map(\.id).sorted()
    }

    public static func generate(_ event: AcademyEvent, concepts ids: [String]) -> AcademyLesson {
        let quote = event.text.split(whereSeparator: { $0.isWhitespace }).joined(separator: " ")
        let cite = "\(event.kind.titleHebrew) (\(iso(event.id))): ״\(iso(quote))״"
        func body(_ pick: (AcademyConcept) -> String, _ fallback: String) -> String {
            let parts = ids.compactMap(concept).map { "\($0.titleHebrew): \(pick($0))" }
            return parts.isEmpty ? fallback : parts.joined(separator: " ")
        }
        let kind = event.kind.titleHebrew
        func make(_ intro: String, _ pick: (AcademyConcept) -> String, _ fallback: String) -> String {
            "\(intro) \(cite)\n\(body(pick, fallback))"
        }
        return AcademyLesson(
            eventID: event.id, eventText: event.text, kind: event.kind, concepts: ids,
            beginner: make("הסבר למתחילים על", { $0.beginner },
                "לאירוע מסוג \(kind) זה אין עדיין מושג מקושר בגרף; קראו מה קרה בפועל ושאלו על המונח שאינו ברור."),
            practical: make("הסבר מעשי על", { $0.practical },
                "לאירוע מסוג \(kind) זה אין עדיין מושג מקושר בגרף; בדקו את ההקשר המיידי, הקלט והתוצאה כדי להבין את השפעתו."),
            advanced: make("הסבר מתקדם על", { $0.advanced },
                "לאירוע מסוג \(kind) זה אין עדיין מושג מקושר בגרף; עקבו אחר שרשרת האירועים ביומן ובדקו אם נדרש מושג חדש בגרף."))
    }
}

public enum AcademyEvidence: String, Codable, Sendable {
    case unaided, asked, exerciseRight, exerciseWrong
}

public struct AcademyConceptState: Codable, Equatable, Sendable {
    public var score: Int = 0
    public var boxIndex: Int = 0
    public var nextReview: UInt64 = 0
}

/// Everything the Academy persists. Kept when learning mode is off.
public struct AcademyProgress: Codable, Equatable, Sendable {
    public var version = 1
    public var learningEnabled = true
    public var depth: AcademyDepth = .beginner
    public var states: [String: AcademyConceptState] = [:]
    public var completedExercises: [String] = []
    public var explainedEventIDs: [String] = []
}

public enum AcademyMastery {
    public static let day: UInt64 = 86_400
    static let intervals: [UInt64] = [1, 2, 4, 8, 16]
    public static let masteredScore = 6

    public static func record(_ progress: inout AcademyProgress, concept: String, evidence: AcademyEvidence, now: UInt64) {
        var s = progress.states[concept] ?? AcademyConceptState()
        let (delta, up): (Int, Bool)
        switch evidence {
        case .unaided: (delta, up) = (1, true)
        case .exerciseRight: (delta, up) = (2, true)
        case .asked: (delta, up) = (-1, false)
        case .exerciseWrong: (delta, up) = (-2, false)
        }
        s.score = min(12, max(0, s.score + delta))
        s.boxIndex = up ? min(s.boxIndex + 1, intervals.count - 1) : 0
        s.nextReview = now &+ intervals[s.boxIndex] * day
        progress.states[concept] = s
    }

    public static func isMastered(_ progress: AcademyProgress, _ concept: String) -> Bool {
        (progress.states[concept]?.score ?? 0) >= masteredScore
    }

    public static func due(_ progress: AcademyProgress, now: UInt64) -> [String] {
        progress.states.filter { $0.value.score < masteredScore && $0.value.nextReview <= now }
            .sorted { ($0.value.score, $0.key) < ($1.value.score, $1.key) }.map(\.key)
    }
}

public struct AcademyExercise: Identifiable, Sendable {
    public let id: String
    public let concept: String
    public let promptHebrew: String
    public let expectFile: String
    public let expectContains: String

    public static let builtin: [AcademyExercise] = {
        func p(_ lead: String, _ term: String, _ tail: String = "") -> String { "\(lead) \(AcademyBidi.isolate(term))\(tail)" }
        return [
            AcademyExercise(id: "git-readme", concept: "git",
                promptHebrew: p("צרו קובץ", "README.md", " שמכיל את המילה \(AcademyBidi.isolate("commit"))"),
                expectFile: "README.md", expectContains: "commit"),
            AcademyExercise(id: "shell-exit-code", concept: "shell",
                promptHebrew: p("כתבו בקובץ", "notes.txt", " מה מציין קוד היציאה \(AcademyBidi.isolate("0"))"),
                expectFile: "notes.txt", expectContains: "0"),
            AcademyExercise(id: "testing-assert", concept: "testing",
                promptHebrew: p("צרו קובץ", "test_plan.txt", " הכולל בדיקה עם \(AcademyBidi.isolate("assert"))"),
                expectFile: "test_plan.txt", expectContains: "assert"),
            AcademyExercise(id: "build-cargo", concept: "build",
                promptHebrew: p("כתבו בקובץ", "build.txt", " את פקודת הבנייה \(AcademyBidi.isolate("cargo build"))"),
                expectFile: "build.txt", expectContains: "cargo build"),
            AcademyExercise(id: "review-verdict", concept: "review",
                promptHebrew: p("כתבו קובץ", "REVIEW.txt", " המכיל שורת פסק \(AcademyBidi.isolate("VERDICT:"))"),
                expectFile: "REVIEW.txt", expectContains: "VERDICT:"),
            AcademyExercise(id: "security-policy", concept: "security",
                promptHebrew: p("צרו קובץ", "policy.txt", " הכולל את המילה \(AcademyBidi.isolate("sandbox"))"),
                expectFile: "policy.txt", expectContains: "sandbox"),
            AcademyExercise(id: "knobler-gate", concept: "knobler",
                promptHebrew: p("כתבו בקובץ", "gate.txt", " מי קובע שהמשימה הושלמה (\(AcademyBidi.isolate("gate")))"),
                expectFile: "gate.txt", expectContains: "gate"),
        ]
    }()
}

public enum AcademyExerciseError: Error, Equatable {
    case learningOff
    case unsafePath
    case invalidExercise
    case insideRepository
    case io(String)
}

/// Runs an exercise in a fresh disposable directory that is always removed afterwards.
/// Mirrors T83's invariants: a validated exercise id and file name, a root outside every
/// real repository, and a marker written and verified before anything is removed.
public enum AcademySandbox {
    public static let marker = ".knobler-academy-sandbox"

    static func validID(_ id: String) -> Bool {
        !id.isEmpty && id.unicodeScalars.allSatisfy {
            ($0.value >= 0x30 && $0.value <= 0x39) || ($0.value >= 0x41 && $0.value <= 0x5A)
                || ($0.value >= 0x61 && $0.value <= 0x7A) || $0 == "_" || $0 == "-"
        }
    }

    static func validFileName(_ name: String) -> Bool {
        guard !name.isEmpty, name != ".", name != "..", name != marker else { return false }
        return !name.unicodeScalars.contains { $0 == "/" || $0 == "\\" || $0.value < 0x20 || $0.value == 0x7F }
    }

    /// True when the path or any ancestor holds a `.git` entry (a real project checkout).
    static func isInsideRepository(_ url: URL) -> Bool {
        var current = url.standardizedFileURL.resolvingSymlinksInPath()
        let fm = FileManager.default
        while true {
            if fm.fileExists(atPath: current.appendingPathComponent(".git").path) { return true }
            let parent = current.deletingLastPathComponent()
            if parent.path == current.path { return false }
            current = parent
        }
    }

    public static func run(
        _ exercise: AcademyExercise, answer: String, root: URL
    ) throws -> Bool {
        guard validID(exercise.id), validFileName(exercise.expectFile) else {
            throw AcademyExerciseError.invalidExercise
        }
        let fm = FileManager.default
        // Decide on the deepest existing ancestor (symlinks resolved) BEFORE creating anything,
        // so a refused root never leaves a directory inside a repository.
        var probe = root.standardizedFileURL
        while !fm.fileExists(atPath: probe.path), probe.deletingLastPathComponent().path != probe.path {
            probe = probe.deletingLastPathComponent()
        }
        guard !isInsideRepository(probe.resolvingSymlinksInPath()),
              !isInsideRepository(root) else { throw AcademyExerciseError.insideRepository }
        try? fm.createDirectory(at: root, withIntermediateDirectories: true)
        guard !isInsideRepository(root) else { throw AcademyExerciseError.insideRepository }
        let realRoot = root.resolvingSymlinksInPath()
        let name = "academy-\(exercise.id)-\(UUID().uuidString)"
        let dir = realRoot.appendingPathComponent(name, isDirectory: true)
        guard !name.contains("/"), dir.deletingLastPathComponent().path == realRoot.path else {
            throw AcademyExerciseError.unsafePath
        }
        do {
            try fm.createDirectory(at: dir, withIntermediateDirectories: false)
            try Data().write(to: dir.appendingPathComponent(marker))
        } catch {
            try? fm.removeItem(at: dir)
            throw AcademyExerciseError.io(String(describing: error))
        }
        defer {
            // Only a directory that still carries our marker is ever removed.
            if fm.fileExists(atPath: dir.appendingPathComponent(marker).path) { try? fm.removeItem(at: dir) }
        }
        do {
            let file = dir.appendingPathComponent(exercise.expectFile)
            if !answer.isEmpty { try Data(answer.utf8).write(to: file) }
            guard fm.fileExists(atPath: file.path) else { return false }
            return try String(contentsOf: file, encoding: .utf8).contains(exercise.expectContains)
        } catch { throw AcademyExerciseError.io(String(describing: error)) }
    }
}
