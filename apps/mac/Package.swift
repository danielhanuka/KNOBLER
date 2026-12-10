// swift-tools-version:5.9
import PackageDescription

// Independently buildable Mac app package for CLT (`swift build` / `swift test` with Swift Testing)
// until T03 lands Xcode. `apps/mac/project.yml` globs the same `App/` and `Features/` directories.
let package = Package(
    name: "Knobler",
    platforms: [.macOS(.v14)],
    products: [
        .library(name: "KnoblerMac", targets: ["KnoblerMac"]),
        .executable(name: "Knobler", targets: ["Knobler"]),
    ],
    dependencies: [
        .package(path: "../KnoblerKit"),
        // Pinned: tag 1.99.5 -> commit ec2cb009ad72ff56ef7046c5977278ea674f4f85 (see licenses/SwiftTerm.md).
        .package(url: "https://github.com/migueldeicaza/SwiftTerm.git", exact: "1.99.5"),
    ],
    targets: [
        .target(
            name: "KnoblerMac",
            dependencies: [
                .product(name: "KnoblerKit", package: "KnoblerKit"),
                .product(name: "SwiftTerm", package: "SwiftTerm"),
            ],
            path: "Features",
            exclude: [".gitkeep"]
        ),
        .executableTarget(
            name: "Knobler",
            dependencies: [
                .product(name: "KnoblerKit", package: "KnoblerKit"),
                "KnoblerMac",
            ],
            path: "App"
        ),
        .testTarget(
            name: "KnoblerMacTests",
            dependencies: [
                .product(name: "KnoblerKit", package: "KnoblerKit"),
                .product(name: "SwiftTerm", package: "SwiftTerm"),
                "KnoblerMac",
            ],
            path: "Tests/KnoblerMacTests",
            exclude: ["Fixtures"]
        ),
    ]
)
