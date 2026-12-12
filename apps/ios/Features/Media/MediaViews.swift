import SwiftUI
import PhotosUI
import UniformTypeIdentifiers
import KnoblerKit
#if canImport(UIKit)
import UIKit
#endif

/// State of the attachment sheet: one upload at a time, listed with the hash the daemon confirmed.
@MainActor
public final class AttachmentModel: ObservableObject {
    public struct Sent: Identifiable, Equatable {
        public var id: String { hash }
        public var name: String
        public var hash: String
    }

    @Published public private(set) var sent: [Sent] = []
    @Published public private(set) var progress: String?
    @Published public private(set) var notice: String?
    @Published public private(set) var busy = false

    private let uploader: AttachmentUploader
    private let scratch: URL

    public init(channel: any AttachmentChannel, scratch: URL = FileManager.default.temporaryDirectory) {
        uploader = AttachmentUploader(channel: channel)
        self.scratch = scratch
    }

    public func send(_ source: AttachmentSource) async {
        guard !busy else { return }
        busy = true
        notice = nil
        defer { busy = false; progress = nil }
        do {
            let receipt = try await uploader.upload(source) { [weak self] sent in
                Task { @MainActor in
                    if let self, self.busy { self.progress = MediaCopy.progress(sent: sent, of: source.size) }
                }
            }
            // The same bytes sent twice are one stored attachment (the daemon keys by hash): list it once.
            if !sent.contains(where: { $0.hash == receipt.hash }) { sent.append(Sent(name: source.name, hash: receipt.hash)) }
        } catch {
            notice = MediaCopy.uploadError(error)
        }
    }

    public func reportUnreadable() { notice = MediaCopy.uploadError(AttachmentError.unreadable) }

    /// Copies a picked file out of its security scope into a private temp file, then sends it.
    public func send(pickedURL url: URL, mime: String? = nil) async {
        let mime = mime ?? UTType(filenameExtension: url.pathExtension)?.preferredMIMEType ?? "application/octet-stream"
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        let copy = scratch.appendingPathComponent(UUID().uuidString)
        do {
            try FileManager.default.copyItem(at: url, to: copy)
            defer { try? FileManager.default.removeItem(at: copy) }
            await send(try AttachmentSource(name: url.lastPathComponent, mime: mime, url: copy))
        } catch {
            notice = MediaCopy.uploadError(AttachmentError.unreadable)
        }
    }

    public func send(imageData: Data, name: String, mime: String = "image/jpeg") async {
        let temp = scratch.appendingPathComponent(UUID().uuidString)
        do {
            try imageData.write(to: temp, options: .completeFileProtection)
            defer { try? FileManager.default.removeItem(at: temp) }
            await send(try AttachmentSource(name: name, mime: mime, url: temp))
        } catch {
            notice = MediaCopy.uploadError(AttachmentError.unreadable)
        }
    }
}

public struct AttachmentSheet: View {
    @ObservedObject var model: AttachmentModel
    @State private var importing = false
    @State private var camera = false
    @State private var photo: PhotosPickerItem?

    public init(model: AttachmentModel) { self.model = model }

    public var body: some View {
        List {
            Section {
                Button(MediaCopy.pickFile) { importing = true }.disabled(model.busy)
                PhotosPicker(selection: $photo, matching: .images) { Text(MediaCopy.pickPhoto) }.disabled(model.busy)
                #if canImport(UIKit)
                if UIImagePickerController.isSourceTypeAvailable(.camera) {
                    Button(MediaCopy.takePhoto) { camera = true }.disabled(model.busy)
                } else {
                    Text(MediaCopy.cameraUnavailable).font(.footnote).foregroundStyle(.secondary)
                }
                #endif
                if let progress = model.progress { Text(progress).font(.footnote) }
                if let notice = model.notice { Text(notice).font(.footnote).foregroundStyle(.red) }
            }
            Section(MediaCopy.uploaded) {
                ForEach(model.sent) { item in
                    VStack(alignment: .leading, spacing: 2) {
                        Text(item.name)
                        Text("\(MediaCopy.hashLabel): \(item.hash)")
                            .font(.caption2.monospaced()).textSelection(.enabled)
                    }
                }
            }
        }
        .navigationTitle(MediaCopy.attachTitle)
        .environment(\.layoutDirection, .rightToLeft)
        .onChange(of: photo) { _, item in
            guard let item else { return }
            photo = nil
            Task {
                guard let data = try? await item.loadTransferable(type: Data.self) else { return model.reportUnreadable() }
                let type = item.supportedContentTypes.first
                let ext = type?.preferredFilenameExtension ?? "jpg"
                await model.send(imageData: data, name: "photo-\(Int(Date().timeIntervalSince1970)).\(ext)",
                                 mime: type?.preferredMIMEType ?? "image/jpeg")
            }
        }
        .fileImporter(isPresented: $importing, allowedContentTypes: [.item]) { result in
            if case .success(let url) = result { Task { await model.send(pickedURL: url) } }
        }
        #if canImport(UIKit) && !os(macOS)
        .fullScreenCover(isPresented: $camera) {
            CameraPicker { data in
                camera = false
                if let data { Task { await model.send(imageData: data, name: "camera-\(Int(Date().timeIntervalSince1970)).jpg") } }
            }
        }
        #endif
    }
}

#if canImport(UIKit) && !os(macOS)
/// System camera. Returns JPEG data, or nil when cancelled.
struct CameraPicker: UIViewControllerRepresentable {
    var done: (Data?) -> Void

    func makeUIViewController(context: Context) -> UIImagePickerController {
        let picker = UIImagePickerController()
        picker.sourceType = .camera
        picker.delegate = context.coordinator
        return picker
    }

    func updateUIViewController(_ controller: UIImagePickerController, context: Context) {}
    func makeCoordinator() -> Coordinator { Coordinator(done: done) }

    final class Coordinator: NSObject, UIImagePickerControllerDelegate, UINavigationControllerDelegate {
        let done: (Data?) -> Void
        init(done: @escaping (Data?) -> Void) { self.done = done }
        func imagePickerController(_ picker: UIImagePickerController, didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]) {
            done((info[.originalImage] as? UIImage)?.jpegData(compressionQuality: 0.9))
        }
        func imagePickerControllerDidCancel(_ picker: UIImagePickerController) { done(nil) }
    }
}
#endif

public struct DiffView: View {
    let files: [DiffFile]
    public init(diff: String) { files = DiffParser.parse(diff) }

    public var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 12) {
                if files.isEmpty { Text(MediaCopy.noDiff) }
                ForEach(files) { file in
                    VStack(alignment: .leading, spacing: 0) {
                        Text("\(file.path)  +\(file.added) −\(file.removed)").font(.subheadline.bold())
                        ForEach(file.lines) { line in
                            Text(line.text.isEmpty ? " " : line.text)
                                .font(.caption.monospaced())
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .background(color(line.kind))
                        }
                    }
                    .environment(\.layoutDirection, .leftToRight)
                }
            }.padding()
        }
        .navigationTitle(MediaCopy.diffTitle)
    }

    private func color(_ kind: DiffLine.Kind) -> Color {
        switch kind {
        case .added: return .green.opacity(0.2)
        case .removed: return .red.opacity(0.2)
        case .meta: return .gray.opacity(0.15)
        case .context: return .clear
        }
    }
}

public struct LiveEventsView: View {
    let rows: [LiveEventRow]
    public init(events: [Event]) { rows = LiveEvents.rows(events) }

    public var body: some View {
        List(rows) { row in
            VStack(alignment: .leading) {
                Text(row.title)
                Text(row.detail).font(.caption).foregroundStyle(.secondary)
            }
        }
        .overlay { if rows.isEmpty { Text(MediaCopy.noEvents) } }
        .navigationTitle(MediaCopy.liveTitle)
        .environment(\.layoutDirection, .rightToLeft)
    }
}
