import WebKit

import AppKit
import KnoblerKit
import SwiftUI
import XCTest
@testable import KnoblerMac

final class T128ChatRelaunchTests: XCTestCase {
    @MainActor
    func testLongHistoryRelaunchKeepsNativeControlsInHitTestArea() throws {
        try checkRelaunch(extendedPlan: false)
    }

    @MainActor
    func testLongHistoryAndExtendedPlanKeepNativeControlsInHitTestArea() throws {
        try checkRelaunch(extendedPlan: true)
    }

    @MainActor
    private func checkRelaunch(extendedPlan: Bool) throws {
        let temporaryDirectory = URL(
            fileURLWithPath: ProcessInfo.processInfo.environment["KNOBLER_TEST_TMP"] ?? NSTemporaryDirectory(),
            isDirectory: true
        )
        let directory = temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: directory) }
        let persistence = JSONFileSessionPersistence(fileURL: directory.appendingPathComponent("session.json"))

        var state = KnoblerSessionState()
        for event in try T124LeadReplay.events(through: 90) {
            XCTAssertTrue(state.apply(event))
        }
        let conversation = try XCTUnwrap(state.activeConversation)
        let index = try XCTUnwrap(state.conversations.firstIndex { $0.id == conversation.id })
        let paragraph = "בדוק את ההיסטוריה של השיחה ועדכן את tests/demo.txt לפני המשך הריצה.\n"
        state.conversations[index].messages = (1...30).map { message in
            ChatMessage(
                id: "long-message-\(message)", conversationId: conversation.id,
                role: message.isMultiple(of: 2) ? .manager : .owner,
                text: "\(message)\n" + String(repeating: paragraph, count: 12),
                at: conversation.createdAt
            )
        }
        if extendedPlan {
            let proposal = try XCTUnwrap(state.latestProposal)
            let proposalIndex = try XCTUnwrap(state.proposals.firstIndex { $0.id == proposal.id })
            state.proposals[proposalIndex].goal = String(repeating: paragraph, count: 20)
        }
        try persistence.save(state)

        // The state is already present when the controller and its view first load.
        let controller = ManagerController(persistence: persistence)
        XCTAssertEqual(controller.state.activeConversation?.messages.count, 30)
        XCTAssertNotNil(controller.state.stoppedRun)
        let context = FeatureModuleContext(controller: controller, selectModule: { _ in })

        _ = NSApplication.shared
        for size in [CGSize(width: 690, height: 620), CGSize(width: 950, height: 900)] {
            var frames: [ChatLayoutRegion: CGRect] = [:]
            let root = ChatFeatureView(context: context) { region, frame in
                frames[region] = frame
            }
            .environment(\.layoutDirection, .rightToLeft)
            .environment(\.locale, Locale(identifier: "he"))
            .frame(width: size.width, height: size.height)
            let container = NSView(frame: CGRect(origin: .zero, size: size))
            let host = NSHostingView(rootView: root)
            host.frame = container.bounds
            container.addSubview(host)
            // AppKit routes hit testing into NSHostingView once it is attached to a window.
            let window = NSWindow(contentRect: container.bounds, styleMask: .borderless, backing: .buffered, defer: true)
            window.contentView = container
            defer { window.contentView = nil }
            host.layoutSubtreeIfNeeded()
            RunLoop.current.run(until: Date().addingTimeInterval(0.05))
            host.layoutSubtreeIfNeeded()

            let transcript = try XCTUnwrap(frames[.transcript])
            XCTAssertGreaterThan(transcript.height, 0, "Transcript must retain a scroll viewport at \(size)")
            XCTAssertTrue(host.bounds.contains(transcript), "Transcript viewport must fit at \(size)")
            for region in [ChatLayoutRegion.planCard, .stop, .composer, .resume] {
                let frame = try XCTUnwrap(frames[region], "Expected \(region) at \(size)")
                XCTAssertFalse(frame.isEmpty, "Expected a visible \(region) at \(size)")
                XCTAssertTrue(host.bounds.contains(frame), "\(region) at \(frame) must fit at \(size)")
                XCTAssertFalse(transcript.intersects(frame), "Transcript overlaps \(region) at \(size)")

                // SwiftUI geometry is top-down. AppKit hit tests use the superview's coordinates.
                let localPoint = CGPoint(x: frame.midX, y: host.isFlipped ? frame.midY : size.height - frame.midY)
                let point = host.convert(localPoint, to: container)
                let hit = try XCTUnwrap(container.hitTest(point), "No hit at the center of \(region)")
                XCTAssertTrue(hit === host || hit.isDescendant(of: host), "Hit escaped the chat view at \(region)")
                if region == .composer {
                    XCTAssertTrue(hit is NSTextField, "Composer hit must reach the editable AppKit field")
                }
            }
        }
    }
}

// The installed failure was in the split-view hierarchy with the real WebKit renderer, not in
// ChatFeatureView hosted on its own. This module only adds geometry probes around the production
// chat view; MainShellView, the restored runtime and Surface Kit follow their normal paths.
private final class ShellGeometryProbe: @unchecked Sendable {
    var chatFrame: CGRect = .zero
    var shellFrame: CGRect = .zero
    var regions: [ChatLayoutRegion: CGRect] = [:]
}

private struct ProbedChatModule: KnoblerFeatureModule {
    let probe: ShellGeometryProbe
    let id = "chat"
    let titleHebrew = ChatFeatureModule().titleHebrew
    let subtitleHebrew = ChatFeatureModule().subtitleHebrew
    let systemImage = "text.bubble"
    let shortcutDigit: Character? = "1"
    let placement: FeaturePlacement = .primarySidebar
    let usesSurfaceKit = true
    let availability: FeatureAvailability = .active

    @MainActor
    func makeView(context: FeatureModuleContext) -> AnyView {
        AnyView(ChatFeatureView(context: context) { region, frame in
            probe.regions[region] = frame
        }.onGeometryChange(for: CGRect.self, of: { $0.frame(in: .global) }) { frame in
            probe.chatFrame = frame
        })
    }
}

extension T128ChatRelaunchTests {
    @MainActor
    func testRestoredLongHistoryFitsRealShellWithWebKitSurface() throws {
        let directory = URL(fileURLWithPath: NSTemporaryDirectory(), isDirectory: true)
            .appendingPathComponent("t128-shell-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: directory) }

        // Build the exact offline Surface Kit bundle used by the app, in a temporary directory.
        let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .deletingLastPathComponent()
        let buildScript = root.appendingPathComponent("web/surface/build.mjs")
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/env")
        process.arguments = ["node", "--input-type=module", "-e", """
        const { createBundle, loadParts } = await import(process.argv[1]);
        import { writeFile } from 'node:fs/promises';
        await writeFile(process.argv[2], createBundle(await loadParts()).html);
        """, buildScript.absoluteString, directory.appendingPathComponent("index.html").path]
        try process.run()
        process.waitUntilExit()
        XCTAssertEqual(process.terminationStatus, 0, "Surface Kit bundle must build")
        guard process.terminationStatus == 0 else { return }

        var state = KnoblerSessionState()
        for event in try T124LeadReplay.events(through: 90) { XCTAssertTrue(state.apply(event)) }
        let conversation = try XCTUnwrap(state.activeConversation)
        let index = try XCTUnwrap(state.conversations.firstIndex { $0.id == conversation.id })
        let paragraph = "בדוק את ההיסטוריה של השיחה ועדכן את tests/demo.txt לפני המשך הריצה.\n"
        state.conversations[index].messages = (1...30).map { message in
            ChatMessage(id: "shell-message-\(message)", conversationId: conversation.id,
                        role: message.isMultiple(of: 2) ? .manager : .owner,
                        text: "\(message)\n" + String(repeating: paragraph, count: 12), at: conversation.createdAt)
        }
        let store = JSONFileSessionPersistence(fileURL: directory.appendingPathComponent("session.json"))
        try store.save(state)
        let probe = ShellGeometryProbe()
        let registry = FeatureModuleRegistry(modules: [ProbedChatModule(probe: probe)])
        // The shell connects on appear: keep it away from the owner's real daemon socket, or its state replaces the fixture.
        let runtime = KnoblerMacRuntime(
            configuration: KnoblerMacAppConfiguration(
                endpoint: .unixSocket(path: directory.appendingPathComponent("no-daemon.sock").path),
                surfaceDirectoryURL: directory),
            registry: registry, persistence: store)
        XCTAssertEqual(runtime.controller.state.activeConversation?.messages.count, 30)
        XCTAssertNotNil(runtime.controller.state.stoppedRun)
        XCTAssertNotNil(runtime.surfaceBundleURL)
        _ = NSApplication.shared
        for size in [CGSize(width: 920, height: 879), CGSize(width: 920, height: 620)] {
            probe.regions.removeAll()
            // The same minimum the app scene declares (KnoblerApp): the window can never be asked for more.
            let rootView = MainShellView(runtime: runtime)
                .frame(minWidth: 920, minHeight: 620)
                .onGeometryChange(for: CGRect.self, of: { $0.frame(in: .global) }) { probe.shellFrame = $0 }
            // The window sizes itself from the content's minimum size, as a SwiftUI scene does. If the
            // restored content demands more than the declared minimum, the real window grows (or is
            // clamped to the screen while the layout keeps the larger size and pushes controls out of it).
            let measuring = NSHostingView(rootView: rootView)
            measuring.sizingOptions = [.minSize]
            XCTAssertLessThanOrEqual(
                measuring.fittingSize.height, 620.5,
                "The shell's minimum height must not depend on the restored history, plan or Asks")
            let host = NSHostingView(rootView: rootView)
            // Borderless keeps the content view at exactly the requested window size (no title bar inset).
            let window = NSWindow(contentRect: CGRect(origin: .zero, size: size),
                                  styleMask: [.borderless], backing: .buffered, defer: true)
            window.contentView = host
            window.setContentSize(size)
            host.layoutSubtreeIfNeeded()
            RunLoop.current.run(until: Date().addingTimeInterval(1))
            host.layoutSubtreeIfNeeded()
            let webView = try XCTUnwrap(findWebView(in: host), "The real WebKit Surface must be mounted")
            XCTAssertGreaterThan(webView.bounds.height, 0)
            XCTAssertEqual(host.bounds.size.width, size.width, accuracy: 1)
            XCTAssertEqual(host.bounds.size.height, size.height, accuracy: 1)
            // WebKit loads the bundle asynchronously: pump the run loop until the restored history is drawn.
            var renderedText = ""
            let deadline = Date().addingTimeInterval(20)
            while Date() < deadline {
                let fetched = expectation(description: "Surface Kit text")
                webView.evaluateJavaScript("document.querySelector('main')?.textContent || ''") { value, _ in
                    renderedText = value as? String ?? ""
                    fetched.fulfill()
                }
                wait(for: [fetched], timeout: 5)
                if renderedText.contains("tests/demo.txt") { break }
                RunLoop.current.run(until: Date().addingTimeInterval(0.25))
            }
            XCTAssertTrue(renderedText.contains("tests/demo.txt"), "Expected restored history in WebKit")
            XCTAssertFalse(probe.shellFrame.isEmpty)
            XCTAssertFalse(probe.chatFrame.isEmpty)
            let transcript = try XCTUnwrap(probe.regions[.transcript])
            XCTAssertGreaterThan(transcript.height, 0)
            for region in [ChatLayoutRegion.planCard, .stop, .composer, .resume] {
                let frame = try XCTUnwrap(probe.regions[region], "Expected \(region) at \(size)")
                let inShell = frame.offsetBy(dx: probe.chatFrame.minX - probe.shellFrame.minX,
                                             dy: probe.chatFrame.minY - probe.shellFrame.minY)
                XCTAssertFalse(frame.isEmpty)
                XCTAssertTrue(CGRect(origin: .zero, size: size).contains(inShell),
                              "\(region) at \(inShell) must fit in the shell at \(size)")
                XCTAssertFalse(transcript.intersects(frame), "Transcript overlaps \(region)")
                // A real click is routed by AppKit's NSView.hitTest. SwiftUI buttons are not NSViews, so the
                // hit lands on the SwiftUI hosting view of the column that owns them: that must be the
                // detail column hosting view (not the shell root, the sidebar or the toolbar). The editable
                // composer is a real AppKit field and must sit inside that hit view at the click point.
                // (accessibilityHitTest is not used: SwiftUI builds no accessibility tree in an unattended test.)
                // SwiftUI geometry is top-down in the (flipped) hosting view; NSView.hitTest takes the point in
                // the superview's coordinates, which are bottom-up here, so convert instead of assuming.
                let point = CGPoint(x: inShell.midX, y: inShell.midY)
                let hit = try XCTUnwrap(host.hitTest(host.convert(point, to: host.superview)), "No hit at \(region)")
                XCTAssertTrue(hit !== host && hit.isDescendant(of: host), "Hit must resolve into the detail column at \(region)")
                XCTAssertTrue(hit.convert(hit.bounds, to: host).contains(point), "Hit view must cover \(region)")
                XCTAssertFalse(hit is WKWebView, "The transcript web view must not take clicks meant for \(region)")
                if region == .composer {
                    let field = try XCTUnwrap(findView(in: host) { $0.accessibilityIdentifier() == "message-composer" || $0.className.contains("AppKitTextField") },
                                              "The composer's AppKit field must exist")
                    XCTAssertFalse(field.isHidden)
                    XCTAssertTrue(field.convert(field.bounds, to: host).contains(point), "The composer field must be under the click point")
                    XCTAssertTrue(field === hit || field.isDescendant(of: hit), "Composer click must reach the field's hosting view")
                }
            }
            window.contentView = nil
        }
    }

    private func findView(in view: NSView, where match: (NSView) -> Bool) -> NSView? {
        if match(view) { return view }
        for child in view.subviews {
            if let found = findView(in: child, where: match) { return found }
        }
        return nil
    }

    private func findWebView(in view: NSView) -> WKWebView? {
        if let webView = view as? WKWebView { return webView }
        for child in view.subviews {
            if let webView = findWebView(in: child) { return webView }
        }
        return nil
    }
}
