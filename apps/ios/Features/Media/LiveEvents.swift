import Foundation
import KnoblerKit

/// One row of the live event list.
public struct LiveEventRow: Equatable, Sendable, Identifiable {
    public var id: UInt64
    public var title: String
    public var detail: String
    public var at: String
}

/// Turns journal events into Hebrew rows, newest first, bounded so a long run cannot grow memory.
public enum LiveEvents {
    public static let limit = 200

    public static func rows(_ events: [Event]) -> [LiveEventRow] {
        events.suffix(limit).reversed().map(row)
    }

    public static func row(_ event: Event) -> LiveEventRow {
        LiveEventRow(id: event.seq, title: title(event.kind), detail: "\(event.entity) · #\(event.seq)", at: event.at)
    }

    static func title(_ kind: String) -> String {
        switch kind {
        case "attachment.stored": return "קובץ נשמר במשימה"
        case "task.approved": return "התוכנית אושרה"
        case "task.running": return "ההרצה התחילה"
        case "task.stopped": return "ההרצה נעצרה"
        case "task.done": return "המשימה הושלמה"
        case "task.failed": return "המשימה נכשלה"
        default: return kind
        }
    }
}
