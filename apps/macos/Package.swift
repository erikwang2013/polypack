// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "PolyPack",
    platforms: [.macOS(.v13)],
    products: [
        .executable(name: "PolyPack", targets: ["PolyPack"])
    ],
    targets: [
        // Tiny POSIX helper: posix_spawn with POSIX_SPAWN_SETPGROUP + addchdir_np.
        // SwiftPM C targets compile with clang, which keeps the spawn flags and
        // process-group cancellation logic portable and free of Swift import quirks.
        .target(
            name: "CSpawn",
            path: "Sources/CSpawn",
            publicHeadersPath: "include"
        ),
        .executableTarget(
            name: "PolyPack",
            dependencies: ["CSpawn"],
            path: "Sources/PolyPack",
            resources: [.copy("Resources")],
            linkerSettings: [
                .linkedFramework("Security"),
                .linkedFramework("AppKit"),
                .linkedFramework("SwiftUI"),
                .linkedFramework("CryptoKit")
            ]
        ),
        .testTarget(
            name: "PolyPackTests",
            dependencies: ["PolyPack"],
            path: "Tests/PolyPackTests"
        )
    ]
)
