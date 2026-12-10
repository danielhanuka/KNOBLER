// swift-tools-version:5.9
import PackageDescription

// Shared Swift package. SwiftPM globs every file under Sources/ and Tests/, so adding a
// source file never edits this manifest.
let package = Package(
    name: "KnoblerKit",
    platforms: [.macOS(.v14), .iOS(.v17)],
    products: [.library(name: "KnoblerKit", targets: ["KnoblerKit"])],
    targets: [
        .target(name: "KnoblerKit"),
        .testTarget(name: "KnoblerKitTests", dependencies: ["KnoblerKit"]),
        .testTarget(name: "HebrewCorpusTests", dependencies: ["KnoblerKit"]),
    ]
)
