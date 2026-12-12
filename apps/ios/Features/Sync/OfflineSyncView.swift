import Foundation
import KnoblerKit
import SwiftUI

/// Sections for the phone's Status list. The host supplies the current connection state.
@MainActor
public struct OfflineSyncView: View {
    @ObservedObject private var store: OfflineSyncStore
    private let isConnected: Bool
    @State private var text: String

    public init(store: OfflineSyncStore, isConnected: Bool) {
        self.store = store
        self.isConnected = isConnected
        self._text = State(initialValue: store.state.draft?.text ?? "")
    }

    public var body: some View {
        Group {
            confirmationSection
            draftSection
        }
        .environment(\.layoutDirection, .rightToLeft)
        .environment(\.locale, Locale(identifier: "he"))
    }

    private var confirmationSection: some View {
        Section("המצב האחרון שאושר מהמחשב") {
            if !isConnected {
                Text("אין חיבור למחשב. ייתכן שהוא במצב שינה, כבוי או מחוץ לרשת. לאחר שהמחשב יהיה זמין, אפשר להתחבר מחדש.")
                    .foregroundStyle(.secondary)
            }

            if let confirmation = store.state.confirmation {
                LabeledContent("גרסה") {
                    Text(verbatim: String(confirmation.revision)).monospacedDigit()
                }
                LabeledContent("מצב הריצה") {
                    Text(verbatim: confirmation.runStateLabel ?? PhoneCopy.noRun)
                }
                TimelineView(.periodic(from: .now, by: 1)) { context in
                    LabeledContent("עדכון אחרון") {
                        Text(verbatim: Self.age(of: confirmation.date, at: context.date))
                    }
                }
                .accessibilityIdentifier("offline-confirmed-age")
            } else {
                Text("טרם התקבל מצב מאומת מהמחשב.")
                    .foregroundStyle(.secondary)
            }
        }
    }

    private var draftSection: some View {
        Section("טיוטת הודעה") {
            TextField("תוכן ההודעה", text: $text, axis: .vertical)
                .lineLimit(3...8)
                .disabled(store.state.draft?.outcome == .submitting)
                .accessibilityIdentifier("offline-draft-text")

            Button("שמירת הטיוטה במכשיר") {
                store.saveDraft(text)
            }
            .disabled(!canSave)
            .accessibilityIdentifier("offline-draft-save")

            if store.storageFailed {
                Text("לא היה אפשר לשמור במכשיר. יש להעתיק את הטקסט לפני סגירת המסך ולנסות שוב.")
                    .foregroundStyle(.secondary)
            } else if let draft = store.state.draft {
                Text(verbatim: Self.notice(for: draft))
                    .foregroundStyle(.secondary)
                    .accessibilityIdentifier("offline-draft-outcome")
            }
        }
    }

    private var canSave: Bool {
        guard !isConnected,
              store.state.draft?.outcome != .submitting,
              !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return false }
        guard let saved = store.state.draft?.text else { return true }
        return store.storageFailed || !saved.utf8.elementsEqual(text.utf8)
    }

    private static func age(of date: Date, at now: Date) -> String {
        let formatter = RelativeDateTimeFormatter()
        formatter.locale = Locale(identifier: "he")
        formatter.unitsStyle = .full
        formatter.dateTimeStyle = .named
        return formatter.localizedString(for: min(date, now), relativeTo: now)
    }

    private static func notice(for draft: OfflineDraft) -> String {
        switch draft.outcome {
        case .pending:
            return "הטיוטה שמורה במכשיר. היא תיבדק מול גרסת המצב במחשב עם חידוש החיבור."
        case .submitting:
            return "ממתינים לאישור מהמחשב. הטיוטה שמורה במכשיר."
        case .accepted:
            return "המחשב קיבל את ההודעה."
        case .stale:
            return "המצב במחשב השתנה מאז שמירת הטיוטה. הטקסט נשמר במכשיר. יש לבדוק את המצב העדכני לפני שליחת ההודעה."
        case .unbased:
            return "בעת שמירת הטיוטה עדיין לא היה במכשיר מצב מאומת מהמחשב. הטקסט נשמר במכשיר. יש לבדוק את השיחה במחשב לפני שליחה."
        case .unauthorized:
            return "המחשב אינו מאפשר לשלוח הודעות מהמכשיר הזה. הטיוטה שמורה במכשיר. אפשר להעתיק את ההודעה ולשלוח אותה מהמחשב."
        case .refused:
            let copy = HebrewCatalog.errorCopy(for: draft.refusalKind ?? .invalid)
            return [copy.happened, "הטיוטה שמורה במכשיר.", copy.next].joined(separator: " ")
        case .unknown:
            return "לא התקבל אישור מהמחשב. הטיוטה שמורה במכשיר. יש לבדוק אם ההודעה התקבלה לפני שליחה נוספת."
        }
    }
}
