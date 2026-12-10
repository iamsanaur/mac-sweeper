<div align="center">

<img src="App/Aurora/Resources/Assets.xcassets/AppIcon.appiconset/icon_256.png" width="128" alt="AURORA app icon">

# AURORA

### Your Mac. Perfectly Understood.

A native macOS storage cleaner with a **storage engine written in Rust**.<br>
It explains every file it finds, moves only what you approve to the Trash, and lets you undo it.

[![Engine: Rust](https://img.shields.io/badge/engine-Rust-dea584?logo=rust&logoColor=white)](core/)
[![UI: SwiftUI](https://img.shields.io/badge/UI-SwiftUI-0d96f6?logo=swift&logoColor=white)](App/)
[![macOS 14+](https://img.shields.io/badge/macOS-14%2B-111?logo=apple&logoColor=white)](#download)
[![Universal](https://img.shields.io/badge/Apple%20Silicon%20%2B%20Intel-universal-555)](#download)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
[![CI](https://github.com/iamsanaur/mac-sweeper/actions/workflows/ci.yml/badge.svg)](https://github.com/iamsanaur/mac-sweeper/actions/workflows/ci.yml)

**[⬇ Download for Mac](https://github.com/iamsanaur/mac-sweeper/releases/latest)** · [How it stays safe](#safety-first) · [Build from source](#build-from-source)

<br>

<img src="docs/images/dashboard.png" width="860" alt="AURORA dashboard: startup disk capacity, external drives, cleanup opportunities and system health">

</div>

---

## Why AURORA

Most cleaners show a big scary number and a big green button. AURORA instead shows you **what each item is, why it was found, and whether removing it is safe**. Then you decide.

- 🧭 **Explains everything.** Every result says what it is, what recreates it, and what you lose by removing it, for example *"Rust build output. `cargo build` regenerates it; the next build is a full rebuild. This project was changed 6 days ago — it looks active."*
- 🛡️ **Trash-first, never permanent.** AURORA only moves items to the Trash and never empties it. Every cleanup is logged, and you can restore any item from **Cleanup History** while it is still in the Trash.
- 🎯 **Only safe items are preselected.** Only regenerable caches and logs matched by validated rules are ticked for you. Everything else waits for your choice. System files, keychains, iCloud Drive, Mail, Photos and Time Machine are never touched.
- 🔒 **Nothing leaves your Mac.** No account, no telemetry, no network calls. Explanations are generated on-device.
- 💽 **External drives included.** It finds build products on your external SSDs, maps any drive, and finds large files and duplicates across drives.

> ⭐ **If AURORA freed up space on your Mac, a star helps others find it.**

## ⚙️ Built with Rust

Everything that touches the file system is done by **`aurora-core`, a Rust engine** (about 6,000 lines, 53 tests). SwiftUI handles the interface and the macOS-only APIs.

| | |
|---|---|
| 🚀 **Fast** | It walks folders in parallel with [rayon](https://github.com/rayon-rs/rayon). On the CI benchmark it analyses **100,000 files in about 90 ms on macOS** (about 1.1 M files/s) and stops within milliseconds when you cancel. |
| 🧮 **Correct sizes** | It reports space actually allocated on disk (`st_blocks × 512`), counts hard links once, never follows symlinks, and stays on one disk. |
| 🔍 **Content-exact duplicates** | Files are grouped by size, then by a partial **BLAKE3** hash, then a full BLAKE3 hash. It never deletes the last copy. |
| 🧱 **One safety policy** | Every path, from every screen, passes through a single deterministic `SafetyPolicy`, both when shown and again right before it moves. |
| 🧾 **Auditable** | Every move is recorded in a local **SQLite** history (`rusqlite`), with the exact Trash location, so restores are exact. |
| 🔗 **Native bridge** | The engine is compiled to a universal static library and exposed to Swift with Mozilla's **[UniFFI](https://github.com/mozilla/uniffi-rs)**. There's no server and no subprocess. |

```
┌──────────────── AURORA.app ─────────────────┐
│  SwiftUI · Charts · AppKit · IOKit · TCC   │   macOS-only APIs: Trash, login item,
├──────────── AuroraKit (Swift) ──────────────┤   notifications, Quick Look, bookmarks
│  async bridge · selection state · Trasher   │
├────────────── UniFFI (C ABI) ───────────────┤
│  aurora-core (Rust)                         │   walk · safety · rules · duplicates ·
│  rayon · blake3 · rusqlite · sysinfo        │   analyzer · devclean · apps · history
└─────────────────────────────────────────────┘
```

The engine never deletes anything itself. It calls back into a Swift `Trasher`, so the only change it can make to your disk is macOS's own *Move to Trash*.

## What's inside

<table>
<tr><td width="50%" valign="top">

**Clean up**
- **Smart Scan**: one pass over caches, logs, developer data, old installers and app leftovers
- **System Junk** and **Application Cache**
- **Developer Cleanup**: Xcode DerivedData, archives and simulators; `node_modules`, `target/`, `.build`, Pods, Gradle, Cargo, Go, pnpm, Yarn and Python virtualenvs, with a note when a project *looks active*
- **Duplicate Finder**: content-exact, with a suggested copy to keep
- **Large & Old Files**: size, age and type filters, with Quick Look
- **Downloads**: old `.dmg`, `.pkg` and archives
- **Trash**: what it holds, including the Trash on each external drive

</td><td width="50%" valign="top">

**Understand**
- **Storage Intelligence**: largest folders and files, space by file type and by age, search
- **Disk Visualization**: an interactive treemap
- **System Monitor**: CPU, memory pressure, disk, network, processes, battery and thermal
- **App Uninstaller**: the app plus its data, matched by exact bundle ID, never by similar names
- **Application Leftovers** and **Startup Manager**
- **Cleanup History** with one-click restore
- **Automation**: weekly scans and low-storage alerts that *only notify*

</td></tr>
</table>

<div align="center">
<img src="docs/images/module.png" width="760" alt="A cleanup module before scanning: scanning only reads files">
</div>

## Safety first

| | Meaning | Selectable | Preselected |
|---|---|---|---|
| 🟢 **Safe** | A regenerable cache, log or build product matched by a rule | ✅ | ✅ |
| 🟡 **Review** | Could matter to you: personal folders, external drives, project dependencies, name-only matches | Only if you tick it | Never |
| 🔴 **Protected** | System files, keychains, iCloud, Mail, Messages, Photos, Time Machine, the top of any disk, anything inside an app | Never | Never |

Before each move, AURORA checks that the file is still the same one it scanned (device, inode, type, size and modification time) and skips anything that changed. Full details are in [docs/SECURITY_MODEL.md](docs/SECURITY_MODEL.md).

**What AURORA will never do:**
- delete permanently or empty your Trash;
- "free RAM";
- disable system services;
- force-quit apps;
- ask for an administrator password;
- send your filenames anywhere.

## Download

1. Download **`AURORA-0.1.0.dmg`** from the [latest release](https://github.com/iamsanaur/mac-sweeper/releases/latest).
2. Open it and drag **AURORA** to **Applications**.
3. The first time you open it, macOS will block it. AURORA isn't notarized by Apple yet; see the note below.
   - Open **System Settings → Privacy & Security**, scroll down and click **Open Anyway** next to the AURORA message, then confirm.
   - Or, in Terminal: `xattr -dr com.apple.quarantine /Applications/AURORA.app`
4. *Optional:* to let AURORA measure protected folders, turn it on in **System Settings → Privacy & Security → Full Disk Access**. Without it, AURORA still works and tells you which folders it skipped.

Requires **macOS 14 Sonoma or later**. It runs natively on Apple Silicon and Intel.

> [!IMPORTANT]
> **About the first-launch warning.** This build is ad-hoc signed, not signed with an Apple Developer ID or notarized, so macOS can't verify who made it. That's why step 3 is needed. You can check the download against `SHA256SUMS.txt` on the release page, or [build it yourself](#build-from-source) from this source.

> [!NOTE]
> AURORA is version 0.1. Every cleanup goes to the Trash and can be restored, but review what you select. For your first cleanup, a spare user account is a good place to try it.

## Build from source

You need **Xcode 16+**, **Rust** ([rustup](https://rustup.rs)) and **XcodeGen** (`brew install xcodegen`).

```sh
git clone https://github.com/iamsanaur/mac-sweeper.git && cd mac-sweeper
scripts/build-core.sh          # Rust engine → universal xcframework + Swift bindings
(cd App && xcodegen)           # generate App/Aurora.xcodeproj
open App/Aurora.xcodeproj      # run the “Aurora” scheme
```

Run the tests:

```sh
(cd core && cargo test --workspace)            # Rust engine
(cd Packages/AuroraKit && swift test)          # Swift ↔ Rust integration
```

### The `aurora` CLI

The engine also ships as a **read-only** command-line tool, useful for diagnostics and benchmarks. It has no cleanup command:

```sh
cd core && cargo run --release -p aurora-cli -- scan        # what Smart Scan would find
cargo run --release -p aurora-cli -- check ~/Library/Caches/com.example.app   # safety verdict + reasons
cargo run --release -p aurora-cli -- analyze ~/Downloads    # largest folders, kinds, ages
cargo run --release -p aurora-cli -- volumes                # disks AURORA can see
cargo run --release -p aurora-cli -- bench /tmp/aurora-bench --files 100000
```

## Project layout

```
core/                     Rust workspace
  crates/aurora-core      the engine: walk, safety, rules, duplicates, analyzer, history…
  crates/aurora-ffi       UniFFI bridge → static library for Swift
  crates/aurora-cli       read-only CLI and benchmark
Packages/AuroraKit        Swift package: async wrappers, selection, Trash, permissions
App/                      SwiftUI app (XcodeGen spec in App/project.yml)
docs/                     architecture, security model, permissions, testing, roadmap
```

## Documentation

[Architecture](docs/ARCHITECTURE.md) · [Security model](docs/SECURITY_MODEL.md) · [Permissions](docs/PERMISSIONS.md) · [Design system](docs/DESIGN_SYSTEM.md) · [Building](docs/BUILDING.md) · [Testing](docs/TESTING.md) · [Roadmap](docs/ROADMAP.md) · [Product requirements](docs/PRD.md) · [Release checklist](docs/RELEASE_CHECKLIST.md)

## Contributing

Know a cache AURORA misses? [Suggest a cleanup rule](https://github.com/iamsanaur/mac-sweeper/issues/new?template=cleanup_rule.yml), or read [CONTRIBUTING.md](CONTRIBUTING.md). Each new rule needs a plain-English explanation and a test. Questions and ideas go in [Discussions](https://github.com/iamsanaur/mac-sweeper/discussions).

## License

AURORA is released under the [MIT License](LICENSE).

<div align="center">
<br>
<sub>Built with 🦀 Rust and SwiftUI for macOS.</sub>
</div>
