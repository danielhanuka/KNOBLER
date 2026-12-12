import AppKit
import KnoblerKit
import SwiftUI
import XCTest
@testable import KnoblerMac

final class T124ChatLayoutTests: XCTestCase {
    /// The main window's minimum content height is 620 points. At its minimum width of
    /// 920, the sidebar takes at least 230 points, leaving at most 690 for chat.
    @MainActor
    func testStoppedChatShowsEntirePendingAskAtWindowMinimum() throws {
        var state = KnoblerSessionState()
        for event in try T124LeadReplay.events(through: 90) {
            XCTAssertTrue(state.apply(event))
        }
        XCTAssertNotNil(state.stoppedRun)
        XCTAssertEqual(state.pendingAsks.count, 1)
        let controller = ManagerController(persistence: InMemorySessionPersistence(initial: state))
        XCTAssertFalse(controller.currentChatSurfaceBlocks.isEmpty)

        let minimum = layout(controller: controller, height: 620)
        let tall = layout(controller: controller, height: 900)
        let ask = try XCTUnwrap(minimum[.pendingAsks])
        let tallAsk = try XCTUnwrap(tall[.pendingAsks])
        let banner = try XCTUnwrap(minimum[.stoppedBanner])
        let transcript = try XCTUnwrap(minimum[.transcript])
        let tallTranscript = try XCTUnwrap(tall[.transcript])

        XCTAssertGreaterThan(ask.height, 0)
        XCTAssertEqual(ask.height, tallAsk.height, accuracy: 1)
        XCTAssertGreaterThan(banner.height, 0)
        XCTAssertLessThanOrEqual(banner.maxY, transcript.minY)
        XCTAssertLessThanOrEqual(transcript.maxY, ask.minY)
        XCTAssertLessThanOrEqual(ask.maxY, 620)
        XCTAssertLessThan(transcript.height, tallTranscript.height)
    }

    @MainActor
    private func layout(controller: ManagerController, height: CGFloat) -> [ChatLayoutRegion: CGRect] {
        let context = FeatureModuleContext(controller: controller, selectModule: { _ in })
        var frames: [ChatLayoutRegion: CGRect] = [:]
        let root = ChatFeatureView(context: context) { region, frame in
            frames[region] = frame
        }
        .environment(\.layoutDirection, .rightToLeft)
        .environment(\.locale, Locale(identifier: "he"))
        .frame(width: 690, height: height)
        let host = NSHostingView(rootView: root)
        host.frame = NSRect(x: 0, y: 0, width: 690, height: height)
        host.layoutSubtreeIfNeeded()
        RunLoop.current.run(until: Date().addingTimeInterval(0.05))
        host.layoutSubtreeIfNeeded()
        return frames
    }
}
