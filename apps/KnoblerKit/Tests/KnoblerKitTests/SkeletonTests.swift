import Testing
@testable import KnoblerKit

@Suite("KnoblerKit Basics")
struct SkeletonTests {
    @Test("Package exposes canonical name and KCP v0 schema version")
    func packageConstants() {
        #expect(KnoblerKit.name == "KnoblerKit")
        #expect(KnoblerKit.kcpSchemaVersion == "0.0")
    }
}
