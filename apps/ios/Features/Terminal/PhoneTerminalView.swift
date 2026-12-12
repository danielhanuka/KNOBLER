import SwiftUI

/// The terminal screen. Chrome is Hebrew and right-to-left; the output and the input field are code and are
/// always left-to-right and left-aligned (HEBREW_UX rule 4). Not mirrored, and no bidi marks are inserted.
///
/// Reached from the terminal tab of `PhoneRootView`, which exists only while the phone is paired.
@MainActor
public struct PhoneTerminalView: View {
    @ObservedObject private var model: PhoneTerminalModel
    @State private var draft = ""
    @State private var refusal: String?

    public init(model: PhoneTerminalModel) {
        self.model = model
    }

    public var body: some View {
        VStack(spacing: 0) {
            header
            Divider()
            transcript
            Divider()
            inputArea
        }
        .navigationTitle(TerminalCopy.title)
        .environment(\.layoutDirection, .rightToLeft)
        .task {
            model.start()
        }
        .onDisappear { model.stop() }
    }

    private var header: some View {
        HStack(spacing: 8) {
            if model.terminals.count > 1 {
                Menu(TerminalCopy.pickTerminal) {
                    ForEach(model.terminals) { terminal in
                        Button(terminal.title.isEmpty ? terminal.id : "\(terminal.id) \(terminal.title)") {
                            model.select(terminal.id)
                        }
                    }
                }
            } else if let id = model.selectedID {
                Text(id).font(.footnote.monospaced()).environment(\.layoutDirection, .leftToRight)
            }
            Spacer()
            if let code = model.exitCode {
                Text("\(TerminalCopy.exited) \(code)").font(.footnote).foregroundStyle(code == 0 ? .green : .red)
            } else if model.selectedID != nil {
                Text(TerminalCopy.running).font(.footnote).foregroundStyle(.secondary)
            }
            Text(model.isReadOnly ? TerminalCopy.readOnlyBadge : TerminalCopy.inputBadge)
                .font(.caption.bold())
                .padding(.horizontal, 8).padding(.vertical, 2)
                .background(model.isReadOnly ? Color.gray.opacity(0.25) : Color.orange.opacity(0.35), in: Capsule())
        }
        .padding(.horizontal, 16).padding(.vertical, 8)
    }

    private var transcript: some View {
        ScrollViewReader { proxy in
            ScrollView([.vertical, .horizontal]) {
                LazyVStack(alignment: .leading, spacing: 0) {
                    if model.omittedEarlier || model.output.droppedLines > 0 {
                        Text(TerminalCopy.earlierOmitted).font(.caption).foregroundStyle(.secondary)
                            .environment(\.layoutDirection, .rightToLeft)
                    }
                    ForEach(model.output.displayLines) { line in
                        Text(line.text.isEmpty ? " " : line.text)
                            .font(.footnote.monospaced())
                            .textSelection(.enabled)
                            .fixedSize()
                            .id(line.id)
                    }
                    if model.output.isEmpty, model.terminals.isEmpty {
                        Text(TerminalCopy.noTerminals).foregroundStyle(.secondary)
                            .environment(\.layoutDirection, .rightToLeft)
                    } else if model.output.isEmpty {
                        Text(TerminalCopy.waiting).foregroundStyle(.secondary)
                            .environment(\.layoutDirection, .rightToLeft)
                    }
                    if let notice = model.notice {
                        Text(notice).font(.footnote).foregroundStyle(.red)
                            .environment(\.layoutDirection, .rightToLeft)
                    }
                }
                .environment(\.layoutDirection, .leftToRight)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(12)
            }
            .onChange(of: model.output.displayLines.last?.id) { _, id in
                if let id { proxy.scrollTo(id, anchor: .bottom) }
            }
        }
    }

    @ViewBuilder
    private var inputArea: some View {
        VStack(alignment: .leading, spacing: 8) {
            if model.inputOpen {
                Text(TerminalCopy.inputHint).font(.footnote).foregroundStyle(.orange)
                HStack {
                    TextField(TerminalCopy.inputPlaceholder, text: $draft)
                        .textFieldStyle(.roundedBorder)
                        .font(.body.monospaced())
                        .environment(\.layoutDirection, .leftToRight)
                        .autocorrectionDisabled()
                        #if os(iOS)
                        .textInputAutocapitalization(.never)
                        #endif
                        .onSubmit(submit)
                    Button(TerminalCopy.send, action: submit).buttonStyle(.borderedProminent)
                }
                Button(TerminalCopy.closeInput, role: .destructive) { model.closeInput() }
            } else {
                Text(TerminalCopy.readOnlyHint).font(.footnote).foregroundStyle(.secondary)
                Button(TerminalCopy.openInput) { model.openInput() }
                    .buttonStyle(.bordered)
                    .disabled(model.selectedID == nil || model.exitCode != nil)
            }
            if let refusal { Text(refusal).font(.footnote).foregroundStyle(.red) }
        }
        .padding(16)
    }

    private func submit() {
        let text = draft
        Task {
            do {
                try await model.sendLine(text)
                draft = ""
                refusal = nil
            } catch let error as TerminalInputError {
                refusal = TerminalCopy.inputRefusal(error)
            } catch {
                refusal = TerminalCopy.failure(error)
            }
        }
    }
}
