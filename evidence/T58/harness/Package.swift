// swift-tools-version:5.9
import PackageDescription

let package = Package(
    name: "T58Harness",
    platforms: [.macOS(.v14)],
    dependencies: [
        .package(path: "../../../apps/mac"),
    ],
    targets: [
        .executableTarget(
            name: "T58Harness",
            dependencies: [
                .product(name: "KnoblerMac", package: "Knobler"),
            ]
        ),
    ]
)
