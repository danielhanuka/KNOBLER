// swift-tools-version:5.9
import PackageDescription

let package = Package(
    name: "T102Acceptance",
    platforms: [.macOS(.v14)],
    dependencies: [.package(path: "../../../apps/KnoblerKit")],
    targets: [
        .executableTarget(
            name: "T102Acceptance",
            dependencies: [.product(name: "KnoblerKit", package: "KnoblerKit")],
            path: "Sources/T102Acceptance"
        )
    ]
)
