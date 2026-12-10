# Security and safety model

AURORA's job is to remove files, so the main risk it poses is removing the wrong one.
The design rests on three rules:

1. **Nothing is deleted permanently.** The only filesystem mutation the engine
   can perform is through the `Trasher` trait, whose production implementation is
   `FileManager.trashItem`. AURORA never empties the Trash. Restore uses `rename`
   and refuses to overwrite.
2. **One policy decides.** Every path shown to the user and every path in a
   cleanup request is evaluated by `SafetyPolicy` (`core/crates/aurora-core/src/safety.rs`).
   Rules, the UI and automation can only *propose*. The policy is applied again at
   execution time, so a forged or stale request cannot bypass it.
3. **Default to review.** Only regenerable caches and logs matched by a
   validated rule are preselected. Anything else needs an explicit choice. Some
   things can never be selected.

## Risk levels

| Level | Meaning | Selectable | Preselected |
|-------|---------|------------|-------------|
| Green | Regenerable cache, log or build product, matched by a rule | yes | yes, if the rule recommends Move to Trash |
| Yellow | Could matter to you: personal folders, app data matched by name only, old installers, duplicates | only by explicit user choice (`user_confirmed`) | never |
| Red | Protected, system, or would take protected data along | no | no |

The effective risk is the maximum of the rule's proposal and every policy opinion.

## What makes a path Red

- **Protected locations** (subtree rules). Examples:
  - System: `/System`, `/usr`, `/bin`, `/sbin`, `/etc`, `/private/var/db`, `/private/var/vm`.
  - Credentials: system and user keychains, `~/.ssh`, `~/.gnupg`, `~/.aws`, `~/.kube`, `~/.docker`.
  - Personal data: iCloud Drive (`~/Library/Mobile Documents`), `~/Library/CloudStorage`, Mail, Messages, Calendars, Safari, Cookies, Photos, contacts, iOS device backups (`MobileSync`), the TCC privacy database, Group Containers, Xcode `UserData`.
- **Apple data** (child-prefix rules): `com.apple.*` inside `~/Library/Containers` and `~/Library/Preferences`.
- **Libraries** (extension rules): `.photoslibrary`, `.musiclibrary`, `.tvlibrary`, `.imovielibrary`, `.keychain-db` anywhere.
- **Containers.** Folders such as `~/Library/Caches`, `~/Downloads`, `~/.npm` and `DerivedData` are Red themselves. Only their children can be cleaned.
- **Enclosing paths.** A folder that contains home, a container, a protected location or a user exclusion. Trashing it would take those along. This also covers the case where `$TMPDIR` is an ancestor of home.
- **Application bundles.** Anything *inside* a `.app` bundle (it would break the code signature), and Apple apps (`com.apple.*` bundle ids).
- **User exclusions** (Settings → Scan).
- **Symlink escape.** Paths are evaluated both lexically and in canonical form (resolving symlinked ancestors). If the canonical form leaves the home folder or hits a protected rule, the item is Red.
- **Unclean paths.** Relative paths, or paths containing `.`, `..` or `//`, are rejected outright.
- **AURORA's own data.** The history database directory is registered as protected when the engine starts.

## External drives

Local disks mounted in `/Volumes` (external SSDs, second internal disks) are
included in Smart Scan (build products in project folders such as
`/Volumes/<disk>/Projects`), Developer Cleanup, Large & Old Files, Duplicates,
Storage Intelligence, the Dashboard and the Trash total. Network shares are not.

- The top level of every disk, and any mount point wherever it is mounted, is Red.
- macOS housekeeping at the top of every disk is Red: `.Spotlight-V100`, `.fseventsd`,
  `.DocumentRevisions-V100`, `.TemporaryItems`, `.Trashes`, `.MobileBackups`,
  `Backups.backupdb`, `.timemachine`, installer sandboxes, and any `.backupbundle`.
- Everything else on another disk is at least Yellow: never preselected; the user
  must choose each item.
- Items trashed from a disk stay on that disk (`/Volumes/<disk>/.Trashes/<uid>`) until
  the Trash is emptied; the Trash screen reports that share separately.
- Drive discovery is relative to the engine's configured root, so tests that use a
  fake root never see the real `/Volumes`.

## Yellow floors

Items inside `~/Documents`, `~/Desktop`, `~/Downloads`, `~/Pictures`, `~/Movies`,
`~/Music`, `~/Public`, `~/Library/Application Support`, `~/Library/Containers`,
`/Applications`, `~/Applications`, `/Users/Shared` and other disks in `/Volumes` are at least Yellow,
whatever rule proposed them.

## Time-of-check to time-of-use

Between scanning and cleaning, a file can change. Each `ScanItem` carries a
`FileIdentity`: device, inode, file type, modification time in nanoseconds,
and length. `cleanup::execute` re-reads the metadata with `symlink_metadata`
immediately before calling the trasher. On any mismatch it skips the item and
records it as "changed since scan".

A small window remains between that check and the `trashItem` call. macOS
offers no public API to trash a file atomically by inode. The window is
microseconds, and the operation is a move to the Trash, not a deletion.

## Duplicates

- Files are grouped only when their full BLAKE3 hashes are identical.
- Files are re-checked as unchanged before grouping.
- A keeper is suggested from location, age and name; nothing is selected automatically.
- `DuplicateSelection` refuses to select the last unselected copy in a group, and the engine checks the same invariant again (`selection_keeps_a_copy`) before executing.

## Application uninstall and leftovers

- Related data is matched by **exact bundle identifier**, for example `~/Library/Caches/com.vendor.App` or `~/Library/Preferences/com.vendor.App.plist`.
- Folders that match only the app's display name are shown as "Unverified" (Yellow), are not preselected, and say so.
- Group Containers are always Red, because ownership can't be verified.
- Apps that are running can't be uninstalled. The app offers to ask them to quit (`NSRunningApplication.terminate`, which the app may decline) and never force-quits.

## Startup items

Launch agents and daemons are listed read-only. AURORA does not load, unload or
modify launchd jobs. The only removal offered is moving a *user* launch agent
plist to the Trash when the program it points to no longer exists, after
confirmation.

## Automation

Scheduled tasks scan and notify. They never clean. Notifications say what was
found and open the app.

## Privacy

- Explanations and insights are produced on-device from rules (`explain.rs`).
- AURORA sends nothing over the network. There is no telemetry, no analytics and no AI service call. Paths, filenames and file contents never leave the Mac.
- An optional cloud AI explanation feature is a roadmap item. If built, it must be opt-in, must send category-level summaries only by default, and must never be able to trigger deletion.

## Accuracy caveats shown to users

- **APFS clones and snapshots.** Allocated size is `st_blocks × 512`. Cloned files share blocks, and local Time Machine snapshots can keep blocks alive, so the space actually freed can be less than estimated. History therefore reports the *measured* change in free space next to the estimate.
- **The Trash still uses space.** The space is freed only when the user empties the Trash. The app says this after every cleanup.
- **Restoring isn't always possible.** Restore can fail if the Trash was emptied, the item was moved, or something now occupies the original path. AURORA does not promise that a Trash-based removal is always reversible.

## Supply chain and build

- Rust dependencies are pinned by `Cargo.lock`. SQLite is compiled from source (`rusqlite` bundled feature).
- The app links the engine statically. There are no runtime plug-ins or dynamic code loading.
- The engine never runs shell commands. Docker cleanup is not implemented; if added, it must use the Docker CLI with argument arrays, never a shell string, and only after explicit approval.
