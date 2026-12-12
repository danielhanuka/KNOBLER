import AppKit
import Foundation
import KnoblerKit
import WebKit

/// WKWebView host for the Surface Kit editor and diff review (`window.knoblerSurface`).
@MainActor
final class WorkspaceSurfaceHost: NSObject, ObservableObject {
    let webView: WKWebView
    private let window: NSWindow?
    private let sink = SurfaceMessageSink()
    private let navigation = SurfaceNavigation()
    private(set) var commands: [JSONObject] = []
    private var isLoaded = false
    private var loadError: Error?

    init(presentsWindow: Bool = true) {
        let content = WKUserContentController()
        let configuration = WKWebViewConfiguration()
        configuration.userContentController = content
        configuration.websiteDataStore = .nonPersistent()
        webView = WKWebView(frame: NSRect(x: 0, y: 0, width: 900, height: 700), configuration: configuration)
        window = presentsWindow ? NSWindow(
            contentRect: NSRect(x: 80, y: 80, width: 900, height: 700),
            styleMask: [.titled, .closable],
            backing: .buffered,
            defer: false
        ) : nil
        super.init()
        sink.owner = self
        navigation.owner = self
        content.add(sink, name: "surface")
        webView.navigationDelegate = navigation
        window?.contentView = webView
        window?.title = WorkspaceCopy.editor
        window?.orderBack(nil)
    }

    deinit {
        // The content controller retains the message sink. The sink's owner is weak,
        // so dropping the host drops the window and the web view together.
    }

    private var loadSignal: ((Result<Void, Error>) -> Void)?
    private var commandSignal: ((Result<Void, Error>) -> Void)?

    func load(page: URL) async throws {
        if isLoaded { return }
        isLoaded = false
        loadError = nil
        try await wait(timeout: 30) { done in
            self.loadSignal = done
            self.webView.loadFileURL(page, allowingReadAccessTo: page.deletingLastPathComponent())
            if self.isLoaded {
                done(.success(()))
            } else if let loadError = self.loadError {
                done(.failure(loadError))
            }
        }
        if let loadError { throw loadError }
        guard isLoaded else {
            throw WorkspaceFailure(
                happened: "ערכת התצוגה לא נטענה.",
                preserved: "הקובץ לא נפתח בעורך.",
                next: "בודקים את קובץ התצוגה ופותחים שוב.",
                kind: "surface \(page.path)"
            )
        }
    }

    func capture(_ message: WKScriptMessage) {
        guard message.name == "surface" else { return }
        guard JSONSerialization.isValidJSONObject(message.body),
              let data = try? JSONSerialization.data(withJSONObject: message.body),
              let object = try? JSONDecoder().decode(JSONObject.self, from: data)
        else { return }
        commands.append(object)
        commandSignal?(.success(()))
        commandSignal = nil
    }

    func didFinish() {
        isLoaded = true
        window?.orderFrontRegardless()
        webView.layoutSubtreeIfNeeded()
        loadSignal?(.success(()))
        loadSignal = nil
    }

    func didFail(_ error: Error) {
        loadError = error
        loadSignal?(.failure(error))
        loadSignal = nil
    }

    func drain() -> [JSONObject] {
        let copy = commands
        commands.removeAll()
        return copy
    }

    func probeMixedFile() async throws -> EditorProbeReport {
        let raw = try await evalString("(\(Self.editorProbe))()")
        guard let data = raw.data(using: .utf8) else {
            throw WorkspaceFailure(
                happened: "בדיקת העורך לא החזירה תוצאה.",
                preserved: "הקובץ לא נשמר.",
                next: "פותחים את הקובץ שוב.",
                kind: "editor"
            )
        }
        return try JSONDecoder().decode(EditorProbeReport.self, from: data)
    }

    func openEditor(path: String, bytes: Data, projectId: String, revision: UInt64) async throws {
        _ = try await call(
            """
            window.__knoblerEditor = window.knoblerSurface.editor({
              path: path,
              content_base64: content_base64,
              project_id: project_id,
              expected_rev: expected_rev,
              schema: "0.0"
            });
            return "ready";
            """,
            arguments: [
                "path": path,
                "content_base64": bytes.base64EncodedString(),
                "project_id": projectId,
                "expected_rev": NSNumber(value: revision),
            ]
        )
    }

    /// CodeMirror grows to fit its document in the Surface page, so the page itself is the scroller
    /// unless the editor's own scroll container overflows.
    private static let scrollerJS = """
    const v = window.__knoblerEditor && window.__knoblerEditor.view ? window.__knoblerEditor.view() : null;
    const sd = v ? v.scrollDOM : null;
    const scroller = (sd && sd.scrollHeight > sd.clientHeight + 1) ? sd : document.scrollingElement;
    """

    func editorScrollTop() async throws -> Double? {
        let value = try await call(
            Self.scrollerJS + "if (!v || !scroller) { return null; } return scroller.scrollTop;",
            arguments: [:])
        return (value as? NSNumber)?.doubleValue
    }

    func setEditorScrollTop(_ top: Double) async throws {
        _ = try await call(
            Self.scrollerJS + "if (v && scroller) { scroller.scrollTop = top; } return null;",
            arguments: ["top": NSNumber(value: top)])
    }

    func saveEditor() async throws -> JSONObject {
        commands.removeAll()
        _ = try await call(
            """
            window.__knoblerEditor.save();
            return "saved";
            """,
            arguments: [:]
        )
        try await waitForCommand()
        guard let command = commands.last else {
            throw WorkspaceFailure(
                happened: "העורך לא שלח פקודת שמירה.",
                preserved: "הקובץ על הדיסק לא הוחלף.",
                next: "שומרים שוב.",
                kind: "editor"
            )
        }
        return command
    }

    func insertAtStart(_ text: String) async throws {
        _ = try await call(
            """
            const view = window.__knoblerEditor.view();
            view.dispatch({ changes: { from: 0, to: 0, insert: text } });
            return "inserted";
            """,
            arguments: ["text": text]
        )
    }

    func mountReview(json: String, projectId: String, revision: UInt64) async throws {
        _ = try await call(
            """
            const review = JSON.parse(reviewJSON);
            window.__knoblerReview = window.knoblerSurface.review({
              review: review,
              project_id: project_id,
              expected_rev: expected_rev,
              schema: "0.0"
            });
            return "ready";
            """,
            arguments: [
                "reviewJSON": json,
                "project_id": projectId,
                "expected_rev": NSNumber(value: revision),
            ]
        )
    }

    func reviewGroupSteps() async throws -> [String] {
        let raw = try await evalString(
            """
            JSON.stringify([...document.querySelectorAll(".surface-review-group")].map(node => node.dataset.step || ""))
            """
        )
        guard let data = raw.data(using: .utf8),
              let steps = try JSONSerialization.jsonObject(with: data) as? [String] else {
            return []
        }
        return steps
    }

    /// Clicks each hunk's gate control and returns the panel text the surface showed.
    func openEveryHunkGate() async throws -> [String: String] {
        let raw = try await evalString(
            """
            (() => {
              const panel = document.querySelector(".surface-gate-output");
              const out = {};
              for (const article of document.querySelectorAll("article.surface-hunk")) {
                const button = article.querySelector(".surface-gate");
                if (!button) continue;
                button.click();
                out[article.dataset.hunk] = panel ? panel.textContent : "";
              }
              return JSON.stringify(out);
            })()
            """
        )
        guard let data = raw.data(using: .utf8),
              let object = try JSONSerialization.jsonObject(with: data) as? [String: String] else {
            return [:]
        }
        return object
    }

    func rejectInReview(hunkID: String, comment: String) async throws -> JSONObject {
        commands.removeAll()
        _ = try await call(
            """
            const article = [...document.querySelectorAll("article.surface-hunk")].find(node => node.dataset.hunk === hunkID);
            if (!article) return "missing";
            const field = article.querySelector("textarea");
            field.value = comment;
            article.querySelector(".surface-reject").click();
            return article.dataset.decision || "";
            """,
            arguments: ["hunkID": hunkID, "comment": comment]
        )
        try await waitForCommand()
        guard let command = commands.last else {
            throw WorkspaceFailure(
                happened: "הדחייה לא נשלחה מהסקירה.",
                preserved: "ההערה נשארה בשדה.",
                next: "לוחצים שוב על דחייה.",
                kind: "review"
            )
        }
        return command
    }

    private func evalString(_ script: String) async throws -> String {
        let value = try await eval(script)
        guard let text = value as? String else {
            throw WorkspaceFailure(
                happened: "התצוגה לא החזירה טקסט.",
                preserved: "הקובץ לא נשמר.",
                next: "פותחים את התצוגה מחדש.",
                kind: "surface"
            )
        }
        return text
    }

    private func eval(_ script: String) async throws -> Any? {
        try await waitValue(timeout: 60) { done in
            self.webView.evaluateJavaScript(script) { value, error in
                if let error {
                    done(.failure(error))
                } else if value == nil || value is NSNull {
                    done(.success(nil))
                } else {
                    done(.success(value))
                }
            }
        }
    }

    private func call(_ body: String, arguments: [String: Any]) async throws -> Any? {
        try await waitValue(timeout: 60) { done in
            self.webView.callAsyncJavaScript(body, arguments: arguments, in: nil, in: .page) { value in
                switch value {
                case .success(let success):
                    if success is NSNull {
                        done(.success(nil))
                    } else {
                        done(.success(success))
                    }
                case .failure(let error):
                    done(.failure(error))
                }
            }
        }
    }

    private func waitForCommand() async throws {
        if !commands.isEmpty { return }
        try await wait(timeout: 5) { done in
            if !self.commands.isEmpty {
                done(.success(()))
            } else {
                self.commandSignal = done
            }
        }
    }

    /// Suspends the main actor so WebKit can deliver the callback. A nested run loop
    /// holds the actor and the navigation never arrives.
    private func wait(timeout: TimeInterval, _ start: @escaping (@escaping (Result<Void, Error>) -> Void) -> Void) async throws {
        let box = ResumeBox<Void>()
        try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<Void, Error>) in
            box.continuation = continuation
            start { result in box.finish(result) }
            Task { @MainActor in
                try? await Task.sleep(nanoseconds: UInt64(timeout * 1_000_000_000))
                box.finish(.failure(Self.timedOut))
            }
        }
    }

    private func waitValue<T>(timeout: TimeInterval, _ start: @escaping (@escaping (Result<T, Error>) -> Void) -> Void) async throws -> T {
        let box = ResumeBox<T>()
        return try await withCheckedThrowingContinuation { continuation in
            box.continuation = continuation
            let finish: (Result<T, Error>) -> Void = { result in
                box.finish(result)
            }
            start(finish)
            Task { @MainActor in
                try? await Task.sleep(nanoseconds: UInt64(timeout * 1_000_000_000))
                box.finish(.failure(Self.timedOut))
            }
        }
    }

    private static var timedOut: WorkspaceFailure {
        WorkspaceFailure(
            happened: "התצוגה לא הגיבה בזמן.",
            preserved: "הקובץ לא נשמר.",
            next: "פותחים את התצוגה מחדש.",
            kind: "surface"
        )
    }

    fileprivate static let editorProbe = """
    function () {
      const utf8 = value => new TextEncoder().encode(value);
      const hex = bytes => Array.from(bytes, byte => byte.toString(16).padStart(2, "0")).join("");
      const base64 = value => btoa(String.fromCharCode(...utf8(value)));
      const source = "\\uFEFFabc שלום def\\r\\nשורה שנייה with `git diff`\\r\\n";
      const editor = window.knoblerSurface.editor({ path: "edit/מעורב.txt", content_base64: base64(source), project_id: "demo" });
      const view = editor.view();
      const out = { unedited: hex(editor.bytes()) === hex(utf8(source)) };
      const style = getComputedStyle(view.scrollDOM);
      out.styled = style.display;
      const press = (key, keyCode, shiftKey = false) => view.contentDOM.dispatchEvent(
        new KeyboardEvent("keydown", { key: key, code: key, keyCode: keyCode, which: keyCode, shiftKey: shiftKey, bubbles: true, cancelable: true }));
      const caretX = () => {
        const range = view.state.selection.main;
        const box = view.coordsAtPos(range.head, range.assoc || 1);
        return box ? Math.round(box.left) : null;
      };
      const line = view.state.doc.line(1);
      view.dispatch({ selection: { anchor: 0 } });
      const walk = [{ head: 0, x: caretX() }];
      for (let step = 0; step < line.length; step++) {
        press("ArrowRight", 39);
        walk.push({ head: view.state.selection.main.head, x: caretX() });
      }
      out.walk = walk;
      out.lineLength = line.length;
      view.dispatch({ selection: { anchor: 0 } });
      for (let step = 0; step < 8; step++) press("ArrowRight", 39, true);
      const range = view.state.selection.main;
      out.selectionFrom = range.from;
      out.selectionTo = range.to;
      out.selectionText = view.state.sliceDoc(range.from, range.to);
      const clipboard = (type, text) => {
        const data = new DataTransfer();
        if (text !== undefined) data.setData("text/plain", text);
        const event = new ClipboardEvent(type, { clipboardData: data, bubbles: true, cancelable: true });
        view.contentDOM.dispatchEvent(event);
        return { text: event.clipboardData ? event.clipboardData.getData("text/plain") : "", hasData: event.clipboardData != null };
      };
      view.dispatch({ selection: { anchor: 2, head: 10 } });
      const copied = clipboard("copy");
      out.copied = hex(utf8(copied.text));
      out.copyExpected = hex(utf8("c שלום d"));
      out.copyHasData = copied.hasData;
      view.dispatch({ selection: { anchor: 0, head: view.state.doc.line(2).to } });
      out.copiedLines = clipboard("copy").text;
      view.dispatch({ selection: { anchor: view.state.doc.line(1).to } });
      clipboard("paste", " \\u2067עוד\\u2069\\r\\nnew שורה");
      out.pasted = new TextDecoder("utf-8", { ignoreBOM: true }).decode(editor.bytes());
      out.pastedExpected = "\\uFEFFabc שלום def \\u2067עוד\\u2069\\r\\nnew שורה\\r\\nשורה שנייה with `git diff`\\r\\n";
      editor.dispose();
      return JSON.stringify(out);
    }
    """
}

struct EditorProbeReport: Decodable {
    var unedited: Bool
    var styled: String
    var walk: [EditorCaretStep]
    var lineLength: Int
    var selectionFrom: Int
    var selectionTo: Int
    var selectionText: String
    var copied: String
    var copyExpected: String
    var copyHasData: Bool
    var copiedLines: String
    var pasted: String
    var pastedExpected: String
}

struct EditorCaretStep: Decodable {
    var head: Int
    var x: Int?
}

private final class ResumeBox<T>: @unchecked Sendable {
    var continuation: CheckedContinuation<T, Error>?
    private let lock = NSLock()
    private var done = false

    func finish(_ result: Result<T, Error>) {
        lock.lock()
        if done {
            lock.unlock()
            return
        }
        done = true
        let pending = self.continuation
        self.continuation = nil
        lock.unlock()
        pending?.resume(with: result)
    }
}

private final class SurfaceMessageSink: NSObject, WKScriptMessageHandler {
    weak var owner: WorkspaceSurfaceHost?

    func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
        MainActor.assumeIsolated {
            owner?.capture(message)
        }
    }
}

private final class SurfaceNavigation: NSObject, WKNavigationDelegate {
    weak var owner: WorkspaceSurfaceHost?

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        MainActor.assumeIsolated {
            owner?.didFinish()
        }
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        MainActor.assumeIsolated {
            owner?.didFail(error)
        }
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        MainActor.assumeIsolated {
            owner?.didFail(error)
        }
    }

    func webView(
        _ webView: WKWebView,
        decidePolicyFor navigationAction: WKNavigationAction,
        decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
    ) {
        if let url = navigationAction.request.url, url.isFileURL {
            decisionHandler(.allow)
        } else {
            decisionHandler(.cancel)
        }
    }
}
