# Building

## Requirements

| Tool | Version | Notes |
|------|---------|-------|
| macOS | 14 Sonoma or later | The app's deployment target is macOS 14 |
| Xcode | 16 or later | Swift 6 toolchain |
| Rust | stable, via rustup | `scripts/build-core.sh` adds the `aarch64-apple-darwin` and `x86_64-apple-darwin` targets |
| XcodeGen | 2.x | `brew install xcodegen`; generates `App/Aurora.xcodeproj` from `App/project.yml` |

## Steps

```sh
scripts/build-core.sh
```

This script:

1. Builds `aurora-ffi` in release mode for arm64 and x86_64.
2. Generates the Swift bindings with UniFFI into `Packages/AuroraKit/Sources/AuroraFFI/aurora_ffi.swift`, and the C header into `Sources/aurora_ffiFFI/`.
3. Combines the static libraries with `lipo` and wraps them in `Packages/AuroraKit/Frameworks/AuroraCoreFFI.xcframework`.

Run it again whenever Rust code changes. Generated files are git-ignored.

```sh
cd App && xcodegen && open Aurora.xcodeproj
```

Schemes:

- **Aurora**: the Direct build (no sandbox). Use this for development.
- **AuroraAppStore**: the sandboxed variant.

Both use automatic signing. Set your team in the target's Signing settings,
or build unsigned from the command line:

```sh
xcodebuild -project App/Aurora.xcodeproj -scheme Aurora -configuration Debug \
  -destination 'platform=macOS' CODE_SIGNING_ALLOWED=NO build
```

## Linux (engine and Swift package only)

The engine and AuroraKit build and test on Linux with Swift 6.1+, which is
useful for CI and for development without a Mac. The SwiftUI app can't be
built on Linux.

```sh
scripts/build-core.sh                     # produces core/target/release/libaurora_ffi.so
(cd Packages/AuroraKit && swift test)
```

## Command-line tool

```sh
cd core && cargo build --release -p aurora-cli
./target/release/aurora help
./target/release/aurora scan             # read-only: what Smart Scan would find
./target/release/aurora check ~/Library/Caches/com.example.app
```

The CLI has no cleanup command and never modifies files.
