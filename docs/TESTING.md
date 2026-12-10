# Testing

## Principle

**Destructive operations are never tested against real user files.** Every
test that moves files builds its own tree in a temporary directory and points
`Layout` at a fake root and home, or uses a `DirectoryTrasher` that moves items
into a test folder instead of the real Trash.

## Layers

| Layer | Where | Runs on | What it covers |
|-------|-------|---------|----------------|
| Engine unit tests | `core/crates/aurora-core/src/*.rs` (`#[cfg(test)]`) | Linux, macOS | Safety policy (protected, containers, personal floors, symlink escape, enclosing paths, unclean paths, exclusions); rules discovery and age filters; walker (symlinks, hard links, depth, cancellation); cleanup preflight, identity mismatch, ordering, restore without overwrite; history schema; duplicates (grouping, keeper, never the last copy); analyzer; large files; developer artifacts; app bundles and related data; launch items; explanations |
| Permission-denied tests | same, run as a non-root user | Linux, macOS | Unreadable folders are reported as inaccessible, not counted |
| Swift integration tests | `Packages/AuroraKit/Tests` | Linux, macOS | The real engine through UniFFI: Smart Scan, then selection, cleanup, history and restore; forged protected requests refused; Yellow items need an explicit choice; Red items can't be selected; analysis and duplicates; cancellation; system sample |
| Benchmark | `aurora bench DIR --files N` | Linux, macOS (CI) | Generates a synthetic tree, times analysis and duplicate detection, reports peak memory, and checks cancellation latency |
| App build and launch | `xcodebuild` in CI | macOS | Both app variants compile; the Direct build launches and stays up for 12 s (a screenshot is attached to the run's artifacts) |
| Manual QA | Release checklist | macOS | UI flows, permissions, VoiceOver, light and dark mode |

## Running

```sh
cd core && cargo test --workspace
# Root bypasses permission checks; to exercise permission-denied paths in a container:
#   cargo test --no-run && su nobody -s /bin/sh -c 'target/debug/deps/aurora_core-*'
scripts/build-core.sh && (cd Packages/AuroraKit && swift test)
cd core && cargo run --release -p aurora-cli -- bench /tmp/aurora-bench --files 100000
```

## Reference numbers

Measured in a Linux container with 4 vCPUs (tmpfs-backed `/tmp`), 100,000 files in 511 folders:

| Operation | Time | Peak RSS |
|-----------|------|----------|
| Analyze (tree, kinds, ages, top-200 files) | 42 ms | under 4 MB |
| Duplicate detection (min size 1 byte, 1,757 groups) | 3.9 s | 42 MB |
| Cancellation of a running analysis | stops within about 8 ms | |

Same benchmark on a GitHub-hosted macOS 15 runner (APFS, warm cache):

| Operation | Time |
|-----------|------|
| Analyze | 90 ms (about 1.1M files/s) |
| Duplicate detection | 4.5 s |
| Cancellation | stops within about 14 ms |

The CLI reads peak memory from `/proc`, so it isn't reported on macOS. A
user's own Mac will differ: cold-cache scans are dominated by metadata I/O.

## Manual test plan (summary)

Use a test user account or a disposable folder tree, never your own data.

1. **Onboarding:** grant and deny Full Disk Access. Check that the notice and the "could not be read" list appear without it.
2. **Smart Scan:**
   - Results appear with risk badges, and only Green items are preselected.
   - Cancel works mid-scan.
3. **Cleanup:**
   - Confirm. Items appear in the Trash, and History shows the transaction with the measured free-space change.
   - Restore one item, then restore all.
   - Restore onto an occupied path is refused.
4. **Duplicates:** the last copy can't be selected; "Select All But Suggested" keeps one per group.
5. **Uninstaller:**
   - A running app blocks uninstall.
   - Name-only matches show as Unverified and are unselected.
   - Group Containers are not selectable.
6. **Startup:** only orphaned user agents offer removal.
7. **System Monitor:** sampling stops when the view is hidden.
8. **Settings:** an exclusion makes a path Red in the next scan; automation produces notifications only.
9. **App Store build:** the folder grant flow, revoking access, and relaunch keeping access.
10. **Accessibility:** VoiceOver labels on rows, badges and charts; Increase Contrast and Reduce Motion; light and dark mode.
