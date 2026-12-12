import SwiftUI
import KnoblerKit

/// Academy on the phone: reading (lesson at three depths citing the real event), review of due
/// concepts, exercises in a disposable sandbox and the sync with the Mac. Right-to-left Hebrew;
/// every inserted value is shown with bidi controls stripped and code forced left-to-right.
@MainActor
public struct AcademyPhoneView: View {
    @ObservedObject var store: AcademyStore
    let source: (any AcademyProgressSource)?

    public init(store: AcademyStore, source: (any AcademyProgressSource)? = nil) {
        self.store = store
        self.source = source
    }

    public var body: some View {
        List {
            if let status = store.statusHebrew {
                Section { Text(status).font(.subheadline).accessibilityIdentifier("academy-status") }
            }
            Section {
                Toggle(AcademyCopy.learningMode, isOn: Binding(
                    get: { store.learningEnabled }, set: { store.setLearningEnabled($0) }))
            } footer: {
                if !store.learningEnabled { Text(AcademyCopy.learningOff) }
            }
            if store.learningEnabled {
                lessonSection
                eventsSection
                progressSection
                reviewSection
                exercisesSection
            }
            syncSection
        }
        .environment(\.layoutDirection, .rightToLeft)
        .environment(\.locale, Locale(identifier: "he"))
    }

    // MARK: Reading

    @ViewBuilder private var lessonSection: some View {
        if let lesson = store.lesson {
            Section(AcademyCopy.citedEvent) {
                Text(AcademyBidi.strip(lesson.eventText))
                    .font(.body.monospaced())
                    .environment(\.layoutDirection, .leftToRight)
                    .textSelection(.enabled)
                Picker("", selection: Binding(get: { store.progress.depth }, set: { store.setDepth($0) })) {
                    ForEach(AcademyDepth.allCases) { Text($0.titleHebrew).tag($0) }
                }
                .pickerStyle(.segmented)
                .accessibilityIdentifier("academy-depth")
                Text(store.plainLesson(lesson, at: store.progress.depth))
                    .textSelection(.enabled)
                    .accessibilityIdentifier("academy-lesson")
                Button(role: .cancel) { store.closeLesson() } label: { Text("סגירה") }
            }
        }
    }

    private var eventsSection: some View {
        Section(AcademyCopy.events) {
            if store.events.isEmpty {
                Text(AcademyCopy.noEvents).foregroundStyle(.secondary)
            }
            ForEach(store.events.reversed()) { event in
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(event.kind.titleHebrew).font(.caption).foregroundStyle(.secondary)
                        Text(AcademyBidi.strip(event.text)).lineLimit(2)
                    }
                    Spacer()
                    Button(AcademyCopy.explainThis) { store.explain(event, force: true) }
                        .buttonStyle(.bordered)
                }
            }
        }
    }

    // MARK: Review

    private var progressSection: some View {
        Section(AcademyCopy.progress) {
            ForEach(AcademyGraph.concepts, id: \.id) { concept in
                let state = store.progress.states[concept.id]
                HStack {
                    Text(AcademyBidi.strip(concept.titleHebrew))
                    Spacer()
                    Text(AcademyMastery.isMastered(store.progress, concept.id)
                         ? AcademyCopy.mastered : (state == nil ? "—" : AcademyCopy.learning))
                        .foregroundStyle(.secondary)
                }
            }
        }
    }

    private var reviewSection: some View {
        let due = store.reviewDue().compactMap { AcademyGraph.concept($0)?.titleHebrew }.map(AcademyBidi.strip)
        return Section(AcademyCopy.reviewDue) {
            if due.isEmpty { Text(AcademyCopy.noReview).foregroundStyle(.secondary) }
            ForEach(due, id: \.self) { Text($0) }
        }
    }

    private var exercisesSection: some View {
        Section {
            ForEach(AcademyExercise.builtin) { exercise in
                VStack(alignment: .leading, spacing: 6) {
                    Text(AcademyBidi.strip(exercise.promptHebrew))
                    TextField(AcademyCopy.answerPlaceholder, text: Binding(
                        get: { store.drafts[exercise.id] ?? "" }, set: { store.drafts[exercise.id] = $0 }))
                    Button(AcademyCopy.submitAnswer) {
                        do { try store.submit(exercise, answer: store.drafts[exercise.id] ?? "") }
                        catch let error as AcademyExerciseError { store.statusHebrew = error.messageHebrew }
                        catch { store.statusHebrew = AcademyCopy.errIO }
                    }
                    .buttonStyle(.bordered)
                    if store.progress.completedExercises.contains(exercise.id) {
                        Label(AcademyCopy.mastered, systemImage: "checkmark.circle.fill").font(.caption)
                    }
                }
            }
        } header: { Text(AcademyCopy.exercises) } footer: { Text(AcademyCopy.sandboxNote) }
    }

    // MARK: Sync

    @ViewBuilder private var syncSection: some View {
        if let source {
            Section {
                Button {
                    Task { await store.sync(with: source) }
                } label: {
                    HStack { Text(AcademyCopy.syncTitle); if store.isSyncing { Spacer(); ProgressView() } }
                }
                .disabled(store.isSyncing)
                .accessibilityIdentifier("academy-sync")
            }
        }
    }
}
