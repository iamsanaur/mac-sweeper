// swift-tools-version: 6.0
import PackageDescription

// The Rust engine (core/) is compiled by scripts/build-core.sh, which also
// generates Sources/AuroraFFI/aurora_ffi.swift with UniFFI.
//
// macOS: links Frameworks/AuroraCoreFFI.xcframework (universal static library).
// Linux: links core/target/release/libaurora_ffi.so so the Swift layer can be
//        compiled and tested without a Mac.

let repoRoot = Context.packageDirectory + "/../.."

#if os(macOS)
let ffiTarget: Target = .binaryTarget(name: "aurora_ffiFFI", path: "Frameworks/AuroraCoreFFI.xcframework")
// A static Rust library does not carry its native link requirements; these
// are the ones `cargo rustc -- --print native-static-libs` reports (sysinfo).
let ffiLinker: [LinkerSetting] = [
    .linkedFramework("CoreFoundation"),
    .linkedFramework("IOKit"),
    .linkedFramework("SystemConfiguration"),
    .linkedLibrary("iconv"),
]
#else
let ffiTarget: Target = .systemLibrary(name: "aurora_ffiFFI", path: "Sources/aurora_ffiFFI")
let ffiLinker: [LinkerSetting] = [
    .unsafeFlags(["-L\(repoRoot)/core/target/release", "-Xlinker", "-rpath", "-Xlinker", "\(repoRoot)/core/target/release"]),
]
#endif

let package = Package(
    name: "AuroraKit",
    platforms: [.macOS(.v14)],
    products: [
        .library(name: "AuroraKit", targets: ["AuroraKit"]),
    ],
    targets: [
        ffiTarget,
        // Generated UniFFI bindings (Swift 5 mode: generated code predates strict concurrency checks).
        .target(
            name: "AuroraFFI",
            dependencies: ["aurora_ffiFFI"],
            swiftSettings: [.swiftLanguageMode(.v5)],
            linkerSettings: ffiLinker
        ),
        .target(
            name: "AuroraKit",
            dependencies: ["AuroraFFI"]
        ),
        .testTarget(
            name: "AuroraKitTests",
            dependencies: ["AuroraKit"]
        ),
    ]
)
