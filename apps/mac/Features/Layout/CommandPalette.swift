import SwiftUI
import KnoblerKit

public struct PaletteCommand: Identifiable, Sendable {
    public let id: String
    public let title: String
    /// Extra searchable words (English aliases, ids).
    public let keywords: String
    public let run: @MainActor @Sendable () -> Void

    public init(id: String, title: String, keywords: String = "", run: @escaping @MainActor @Sendable () -> Void) {
        self.id = id
        self.title = title
        self.keywords = keywords
        self.run = run
    }
}

/// Ranking: prefix of the title, then substring, then in-order subsequence. Case and diacritics ignored.
public enum PaletteMatcher {
    public static func score(query: String, command: PaletteCommand) -> Int? {
        let q = fold(query)
        if q.isEmpty { return 0 }
        let title = fold(command.title)
        let hay = title + " " + fold(command.keywords)
        if title.hasPrefix(q) { return 300 - title.count }
        if title.contains(q) { return 200 - title.count }
        if hay.contains(q) { return 150 }
        return isSubsequence(q, of: hay) ? 50 : nil
    }

    public static func filter(_ commands: [PaletteCommand], query: String) -> [PaletteCommand] {
        commands.enumerated()
            .compactMap { index, command in score(query: query, command: command).map { (index, $0, command) } }
            .sorted { $0.1 != $1.1 ? $0.1 > $1.1 : $0.0 < $1.0 }
            .map { $0.2 }
    }

    private static func fold(_ text: String) -> String {
        HebrewBidi.normalizeForSearch(text)
            .folding(options: [.caseInsensitive, .diacriticInsensitive], locale: nil)
            .trimmingCharacters(in: .whitespaces)
    }

    private static func isSubsequence(_ needle: String, of hay: String) -> Bool {
        var index = hay.startIndex
        for ch in needle {
            guard let found = hay[index...].firstIndex(of: ch) else { return false }
            index = hay.index(after: found)
        }
        return true
    }
}

@MainActor
public final class CommandPaletteModel: ObservableObject {
    @Published public var query = ""
    @Published public var selection = 0
    public private(set) var commands: [PaletteCommand]

    public init(commands: [PaletteCommand]) { self.commands = commands }

    public var results: [PaletteCommand] { PaletteMatcher.filter(commands, query: query) }

    public func moveSelection(_ delta: Int) {
        let count = results.count
        guard count > 0 else { selection = 0; return }
        selection = min(max(selection + delta, 0), count - 1)
    }

    /// Runs the highlighted (or given) command. Returns whether something ran.
    @discardableResult
    public func execute(_ command: PaletteCommand? = nil) -> Bool {
        let list = results
        guard let target = command ?? (list.indices.contains(selection) ? list[selection] : nil) else { return false }
        target.run()
        return true
    }
}

public struct CommandPaletteView: View {
    @ObservedObject var model: CommandPaletteModel
    let dismiss: () -> Void

    public init(model: CommandPaletteModel, dismiss: @escaping () -> Void) {
        self.model = model
        self.dismiss = dismiss
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(LayoutCopy.paletteTitle).font(.headline)
            TextField(LayoutCopy.paletteSearch, text: $model.query)
                .textFieldStyle(.roundedBorder)
                .onSubmit { if model.execute() { dismiss() } }
                .onKeyPress(.upArrow) { model.moveSelection(-1); return .handled }
                .onKeyPress(.downArrow) { model.moveSelection(1); return .handled }
                .onChange(of: model.query) { _, _ in model.selection = 0 }
            let results = model.results
            if results.isEmpty {
                Text(LayoutCopy.paletteEmpty).foregroundStyle(.secondary)
            } else {
                List(Array(results.enumerated()), id: \.element.id) { index, command in
                    Button {
                        model.execute(command)
                        dismiss()
                    } label: {
                        Text(command.title).frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .buttonStyle(.plain)
                    .listRowBackground(index == model.selection ? Color.accentColor.opacity(0.2) : Color.clear)
                }
                .frame(minHeight: 160, maxHeight: 320)
            }
        }
        .padding(16)
        .frame(minWidth: 440)
        .environment(\.layoutDirection, .rightToLeft)
        .environment(\.locale, Locale(identifier: "he"))
        .onExitCommand(perform: dismiss)
    }
}

/// Hosts the model as `@StateObject` so typing is not reset when the parent re-renders.
public struct CommandPaletteSheet: View {
    @StateObject private var model: CommandPaletteModel
    let dismiss: () -> Void

    public init(commands: [PaletteCommand], dismiss: @escaping () -> Void) {
        _model = StateObject(wrappedValue: CommandPaletteModel(commands: commands))
        self.dismiss = dismiss
    }

    public var body: some View { CommandPaletteView(model: model, dismiss: dismiss) }
}
