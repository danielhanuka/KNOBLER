// swift-tools-version:5.9
import PackageDescription

// Independent acceptance package for T56 (write scope is Features/Activity + evidence/T56 only).
// Run: swift test --package-path evidence/T56/AcceptPackage
let package = Package(
    name: "ActivityAccept",
    platforms: [.macOS(.v14)],
    dependencies: [
        .package(path: "../../../apps/mac"),
        .package(path: "../../../apps/KnoblerKit"),
    ],
    targets: [
        .testTarget(
            name: "ActivityAcceptTests",
            dependencies: [
                .product(name: "KnoblerMac", package: "mac"),
                .product(name: "KnoblerKit", package: "KnoblerKit"),
            ],
            path: "Tests/ActivityAcceptTests"
        ),
    ]
)
