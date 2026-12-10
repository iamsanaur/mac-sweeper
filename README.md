# AURORA

*Your Mac. Perfectly Understood.*

AURORA is a native macOS app for storage cleanup and storage intelligence. It
finds caches, logs, developer build products, duplicates, large and old files,
app leftovers and orphaned launch agents. It explains what each item is and
whether removing it is safe, and moves what you approve to the Trash. Every
cleanup is logged and can be restored from inside the app.

It is built from two parts:

| Part | Language | Responsibility |
|------|----------|----------------|
| `core/` | Rust | Scanning, safety policy, rules, duplicate detection, storage analysis, history database, cleanup orchestration. Platform-neutral and fully unit-tested. |
| `Packages/AuroraKit` | Swift | UniFFI bindings, async wrappers, selection state, Apple-only services (Trash via `FileManager`, Full Disk Access probe). |
| `App/` | SwiftUI | The macOS app (macOS 14+), in two variants: **Direct** (notarized, not sandboxed) and **App Store** (sandboxed). |

## What AURORA will not do

- Delete anything permanently. Cleanup moves items to the Trash, and AURORA never empties the Trash.
- Touch system files, keychains, iCloud Drive, Mail, Messages, Photos libraries or other protected locations (see [docs/SECURITY_MODEL.md](docs/SECURITY_MODEL.md)).
- Preselect anything that is not a regenerable cache or log matched by a validated rule.
- Delete duplicates automatically, or let you remove the last copy of a file.
- "Free RAM", disable system services or quit apps without asking.
- Upload filenames, paths or file contents. All explanations are generated on-device from rules.
- Ask for root or administrator privileges. Full Disk Access is granted by you in System Settings.

## Status

| Component | State |
|-----------|-------|
| Rust engine | Implemented. 51 unit tests pass on Linux and run in CI on macOS. |
| AuroraKit (Swift) | Implemented. 11 integration tests pass against the real engine on Linux and macOS. |
| SwiftUI app | Implemented. Both variants compile with no warnings (Xcode 16.4, CI on macOS 15), and the Direct build launches and stays running in a CI smoke test. It has not yet been exercised interactively; see the manual test plan. |
| Read-only CLI (`aurora`) | Implemented. Used for diagnostics and the benchmark. |

See [docs/ROADMAP.md](docs/ROADMAP.md) for known gaps.

## Quick start (macOS)

```sh
# Prerequisites: Xcode 16+, Rust (rustup), XcodeGen (brew install xcodegen)
scripts/build-core.sh            # builds the Rust engine as an xcframework and generates Swift bindings
(cd Packages/AuroraKit && swift test)
(cd App && xcodegen)             # generates App/Aurora.xcodeproj
open App/Aurora.xcodeproj        # run the "Aurora" scheme
```

Full instructions: [docs/BUILDING.md](docs/BUILDING.md).

## Documentation

- [Product requirements and competitive analysis](docs/PRD.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Security model](docs/SECURITY_MODEL.md)
- [Permissions](docs/PERMISSIONS.md)
- [Design system](docs/DESIGN_SYSTEM.md)
- [Building](docs/BUILDING.md)
- [Testing strategy and instructions](docs/TESTING.md)
- [Release checklist](docs/RELEASE_CHECKLIST.md)
- [Roadmap and known limitations](docs/ROADMAP.md)

## Repository layout

```
core/                     Rust workspace
  crates/aurora-core      engine
  crates/aurora-ffi       UniFFI bridge (static library for Swift)
  crates/aurora-cli       read-only CLI: scan, analyze, dupes, check, bench, ...
Packages/AuroraKit        Swift package wrapping the engine
App/                      SwiftUI app (XcodeGen project spec in App/project.yml)
scripts/build-core.sh     builds the engine and bindings
docs/                     documentation
```
