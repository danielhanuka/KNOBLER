// swift-tools-version:5.9
import PackageDescription

// Independently testable iPhone feature package: `swift build` / `swift test` run on the Mac host.
// `project.yml` globs the same `Features/` directory into the app target (see apps/mac for the pattern).
// The SwiftUI `App` entry point lives in `App/` and is built only by Xcode.
let package = Package(
    name: "KnoblerIOSFeatures",
    platforms: [.macOS(.v14), .iOS(.v17)],
    products: [
        .library(name: "KnoblerPhone", targets: ["KnoblerPhone"]),
    ],
    dependencies: [
        .package(path: "../KnoblerKit"),
    ],
    targets: [
        .target(
            name: "KnoblerPhone",
            dependencies: [.product(name: "KnoblerKit", package: "KnoblerKit")],
            path: "Features"
        ),
        .testTarget(
            name: "KnoblerPhoneTests",
            dependencies: [
                .product(name: "KnoblerKit", package: "KnoblerKit"),
                "KnoblerPhone",
            ],
            path: "Tests/KnoblerIOSTests"
        ),
    ]
)
