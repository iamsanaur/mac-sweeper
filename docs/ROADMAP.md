# Roadmap and known limitations

## State of this build (be precise)

| Item | Status |
|------|--------|
| Rust engine | Implemented and unit-tested (Linux and macOS CI) |
| AuroraKit | Implemented; integration tests against the real engine (Linux and macOS CI) |
| SwiftUI app | Implemented; both variants compile warning-free in CI (Xcode 16.4) and the Direct build passes a launch smoke test. **Not yet exercised interactively**: the manual test plan in [TESTING.md](TESTING.md) is outstanding. |
| App Store variant | Compiles in CI; the sandbox folder-grant flow is untested on a real Mac |
| Signing and notarization | v0.1.0 is published ad-hoc signed (not notarized); Developer ID signing and notarization need an Apple Developer ID |

## Known limitations

- **TOCTOU window.** There is a microsecond window between the identity check and `trashItem` (see SECURITY_MODEL.md). macOS has no public inode-based trash API.
- **APFS clones and snapshots.** Estimates are upper bounds. Measured free-space change is reported alongside.
- **Restore.** Depends on the item still being in the Trash at its recorded location.
- **`kMDItemLastUsedDate`.** Spotlight-dependent. It may be missing for apps on excluded volumes.
- **Process list.** Without Full Disk Access some process details may be unavailable; the monitor is observational only.
- **App bundles in `/Applications`.** Bundles owned by root may fail to move to the Trash without an admin prompt. AURORA reports the failure and does not escalate.

## Next

1. **Interactive QA on macOS** following the manual test plan. Fix UI issues found.
2. **Swift 6 language mode** for the app target (currently Swift 5 mode with complete concurrency checking).
3. **Signing and notarization** for the Direct build; App Store submission for the sandboxed variant.
4. **Incremental scans.** Cache directory sizes keyed by (inode, mtime) and use FSEvents to invalidate.
5. **Docker.** Report `docker system df` and offer `docker system prune` through the Docker CLI (argument array, no shell), only when Docker is installed and running, and only after explicit approval.
6. **Similar images.** Perceptual hashing for near-duplicates, review only.
7. **Privacy tools (opt-in).** Show browser cache and history sizes, and link to each browser's own clearing UI.
8. **Optional cloud explanations.** Opt-in and off by default; category-level summaries only; no paths or contents without per-request consent; no deletion authority.
9. **Localization**, beginning with string extraction.
10. **App updates.** Only if a reliable public mechanism exists; otherwise not shipped.
