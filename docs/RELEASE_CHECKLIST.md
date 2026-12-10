# Release checklist

## Code and tests

- [ ] `cargo test --workspace` passes on macOS (CI).
- [ ] Permission-denied tests pass as a non-root user.
- [ ] `swift test` in `Packages/AuroraKit` passes on macOS (CI).
- [ ] Both schemes build in Release with no errors (CI).
- [ ] Benchmark shows no regression of more than 20% against the previous release.
- [ ] No `TODO`, `fatalError` or `try!` in shipping paths (`grep`).
- [ ] Safety policy changes reviewed by a second person, with a test for each new protected rule.

## Manual QA (macOS 14 and the latest macOS; Apple silicon and Intel)

- [ ] Full manual test plan in TESTING.md, on a **test user account**.
- [ ] Clean install and onboarding; Full Disk Access granted, denied, then revoked while running.
- [ ] App Store build: grant folder, relaunch, revoke.
- [ ] Light and dark mode, Increase Contrast, Reduce Motion, VoiceOver pass.
- [ ] Every cleanup restores from History; restore onto an occupied path is refused.
- [ ] Every number shown matches Finder's "Get Info" (allocated size) within APFS caveats.

## Privacy and security

- [ ] No network entitlement or network calls (`nm`/`otool` scan for URLSession use; Little Snitch spot-check).
- [ ] Entitlements match PERMISSIONS.md exactly.
- [ ] Hardened runtime on; no `com.apple.security.cs.*` exceptions.
- [ ] Privacy policy states that no data is collected.
- [ ] App Store privacy label: Data Not Collected.

## Distribution

- [ ] Version and build number bumped in `App/project.yml`.
- [ ] Direct: signed with Developer ID, notarized, stapled; `spctl -a -vv` accepts it.
- [ ] App Store: archive validated in Xcode Organizer; review notes explain the folder grant and Full Disk Access.
- [ ] Release notes list behaviour changes to rules or the safety policy.
- [ ] Tag the commit; attach checksums for the DMG.
