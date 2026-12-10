# Product requirements: AURORA

## Problem

Macs fill up with data that's hard to see and harder to judge:

- app caches and logs;
- Xcode derived data and simulators;
- package-manager caches and `node_modules` folders;
- installers left in Downloads;
- duplicate photos and documents;
- leftovers from deleted apps.

macOS Storage settings show broad categories but don't say what's safe to
remove. Many cleanup tools go the other way: they report alarming "junk"
totals, preselect aggressively, delete permanently, or ask for broad privileges
without saying why.

## Goal

Help a Mac user understand what is using their storage and reclaim space
**safely**, with every action explained, reversible through the Trash where
macOS allows, and logged.

## Users

| Persona | Need |
|---------|------|
| Everyday user | "My disk is full." Wants a clear answer and a safe one-click cleanup of obvious junk. |
| Developer | Gigabytes of DerivedData, simulators, `node_modules`, `target/`, Gradle and Cargo caches. Wants per-project control and to keep active projects intact. |
| Creative or professional | Large media files and duplicates across folders and drives. Wants to find them, decide, and keep one copy. |
| Cautious user | Wants to know exactly what an app touches, and that nothing leaves the Mac. |

## Scope (v1)

| Area | Module | Requirement |
|------|--------|-------------|
| Overview | Dashboard | Disk capacity (macOS "important usage" free space), reclaimable estimate from last scan, health (memory pressure, thermal, battery), recommendations, recent activity |
| | Smart Scan | Runs all validated rules; summary by category; insights; one-step review and cleanup of preselected safe items |
| Cleanup | System Junk | User and system logs, temporary files, saved application state |
| | Application Cache | `~/Library/Caches` children, classified as browser, developer, app or Apple |
| | Developer Cleanup | Xcode (DerivedData, Archives, DeviceSupport, simulators), package managers, project build artifacts with project activity shown |
| | Duplicate Finder | Content-hash grouping, suggested keeper, never the last copy |
| | Large & Old Files | Size, age and kind filters; Quick Look; review only |
| | Downloads | Old installers (`.dmg`, `.pkg`) and archives |
| | Trash | Size and item count; open in Finder. AURORA does not empty it. |
| Applications | Uninstaller | App plus data matched by exact bundle id; unverified matches flagged; running apps blocked |
| | Leftovers | Data whose app is no longer installed (exact bundle id) |
| | Startup | Launch agents and daemons listed read-only, with explanations; remove orphaned user agents only |
| Analytics | Storage Intelligence | Folder browser, largest folders and files, by kind, by age, search |
| | Disk Visualization | Treemap |
| | System Monitor | CPU, memory, pressure, disk, network, processes, battery, thermal (observational only) |
| | Cleanup History | Every transaction and item, measured free-space change, restore |
| Settings | | General (open at login), Scan (exclusions, developer roots, duplicate and large-file thresholds), Security (FDA, folder access, protected locations list), Automation, Notifications, About |
| Automation | | Weekly scan, low-storage alert, developer and duplicate reports, monthly summary: notify only |

### Non-goals for v1

These are excluded deliberately.

| Feature | Why |
|---------|-----|
| "RAM cleaner" or purge | Misleading. macOS manages memory. |
| Antivirus or malware scanning | |
| Permanent deletion or secure erase | |
| Emptying the Trash | |
| Modifying launch daemons or system services | |
| Browser history or cookie cleaning | Protected and sensitive. Use each browser's own tools. Roadmap item, opt-in. |
| App updates | No reliable public API for third-party apps outside the App Store. |
| Cloud AI | Roadmap item, opt-in. |

## Success metrics

Measured locally only. There is no telemetry.

- **Correctness:** zero protected or Red items cleaned, enforced by tests.
- **Trust:** restore success rate for items still in the Trash.
- **Performance:** Smart Scan under 10 s on a typical home folder with a warm cache. Analysis of 1M files under 30 s and 300 MB memory on Apple silicon. The CI benchmark tracks the trend.
- **Honesty:** reported reclaimed space equals measured free-space change, within APFS clone and snapshot effects, which are explained.

## Competitive analysis

General observations about the categories of tools available on macOS.
Feature details of specific products change often and should be re-checked
before any public comparison.

| Category | Typical examples | Strengths | Gaps AURORA addresses |
|----------|------------------|-----------|-----------------------|
| All-in-one cleaners | CleanMyMac, MacKeeper-style suites | Broad feature set, polished UI | Aggressive "junk" framing; opaque selection; extra features (RAM, antivirus) of debatable value |
| Disk visualizers | DaisyDisk, GrandPerspective, OmniDiskSweeper | Excellent "where did my space go" views | No guidance on what is safe; deletion is manual and unlogged |
| App uninstallers | AppCleaner, similar | Simple, focused | Name-based matching can catch unrelated folders; no history or restore |
| Developer cleaners | DevCleaner for Xcode, `npkill`, manual `rm -rf` | Know specific tool layouts | Single-ecosystem; usually permanent deletion; no safety net |
| Duplicate finders | Gemini-style apps | Good grouping and previews | Some auto-select aggressively; no shared safety model with other cleanup |
| macOS Storage settings | Built in | Trusted, integrated | Coarse categories; limited actions |

**AURORA's position:** a single safety policy and history across every module.
It explains every item, reports honest byte counts (allocated vs. logical,
measured free space), covers all developer ecosystems, keeps all data
on-device, and uses Trash-first actions only.

## Release criteria (v1.0)

See [RELEASE_CHECKLIST.md](RELEASE_CHECKLIST.md).
