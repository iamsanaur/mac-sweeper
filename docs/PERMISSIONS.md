# Permissions

AURORA asks for the least access that makes each feature work and explains
what is missing when access is not granted. It never requests administrator
or root privileges.

## Full Disk Access (Direct build)

macOS protects some locations with TCC, for example Mail, Messages, Safari
and some app containers. Without Full Disk Access, the engine can't read
them. Those paths appear in each scan's "could not be read" list, and the app
shows a notice.

- **Granting:** the onboarding and Settings → Security buttons open *System Settings → Privacy & Security → Full Disk Access*. You add AURORA there yourself. An app can't grant this to itself, and AURORA doesn't try.
- **Detecting:** `FullDiskAccess.status()` attempts to list a few TCC-protected folders (`~/Library/Safari`, `~/Library/Mail`, `~/Library/Messages`, `~/Library/Application Support/com.apple.TCC`). If any listing succeeds, access is granted. It reports "unknown" if none of those folders exist.
- **Revoking:** turn AURORA off in the same Settings pane. The app re-checks when it becomes active.
- **Without it:** caches, logs, developer data, Downloads, duplicates and large files in your home folder all still work. Most cleanup targets are outside TCC protection.

## App Store build (sandboxed)

| Entitlement | Why |
|-------------|-----|
| `com.apple.security.app-sandbox` | Required for the Mac App Store |
| `com.apple.security.files.user-selected.read-write` | To scan and trash inside folders you choose |
| `com.apple.security.files.bookmarks.app-scope` | To keep access to those folders between launches |

On first run you choose your home folder in an Open panel. AURORA stores an
app-scoped security bookmark and resolves it on launch. Remove access in
Settings → Security, which deletes the bookmark.

Differences from the Direct build:

| Feature | Direct | App Store |
|---------|--------|-----------|
| Caches, logs, developer cleanup in home | yes | yes, after folder grant |
| `/Library/Logs`, other system-wide locations | read-only where permitted | not scanned |
| Full Disk Access protected data | with FDA | not available |
| App uninstaller (`/Applications`) | yes | only if you grant `/Applications` |
| Startup items list | yes | user agents in granted folders only |
| System monitor | yes | yes (some process details may be limited) |

## Other permissions

| Permission | Used for | When asked |
|------------|----------|------------|
| Notifications | Automation results (weekly scan, low storage) | Only when you turn on a notification in Settings |
| Login item (`SMAppService.mainApp`) | "Open at login" | Only when you turn it on; macOS may ask you to approve it in Login Items |

AURORA does not use Accessibility, Automation (Apple Events), Screen Recording,
Contacts, Photos, Location or the network.
