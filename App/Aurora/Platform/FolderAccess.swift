import AppKit
import Foundation

/// Folder access for the sandboxed (Mac App Store) build.
///
/// The App Store build can only read folders the user chooses. AURORA asks for
/// the home folder once, stores a security-scoped bookmark and resolves it at
/// launch. The direct build is not sandboxed and does not need this.
@MainActor
final class FolderAccess {
    static let shared = FolderAccess()
    private let defaultsKey = "aurora.homeBookmark"
    private var active: URL?

    static var isSandboxed: Bool {
        Foundation.ProcessInfo.processInfo.environment["APP_SANDBOX_CONTAINER_ID"] != nil
    }

    var hasHomeAccess: Bool { !Self.isSandboxed || active != nil }

    /// Resolves a previously granted bookmark. Call at launch.
    func restore() {
        guard Self.isSandboxed, let data = UserDefaults.standard.data(forKey: defaultsKey) else { return }
        var stale = false
        guard let url = try? URL(resolvingBookmarkData: data, options: .withSecurityScope, relativeTo: nil, bookmarkDataIsStale: &stale) else {
            UserDefaults.standard.removeObject(forKey: defaultsKey)
            return
        }
        if url.startAccessingSecurityScopedResource() {
            active = url
            if stale, let fresh = try? url.bookmarkData(options: .withSecurityScope, includingResourceValuesForKeys: nil, relativeTo: nil) {
                UserDefaults.standard.set(fresh, forKey: defaultsKey)
            }
        }
    }

    /// Shows an open panel preset to the home folder. Returns true on success.
    func requestHomeAccess(home: URL) -> Bool {
        let panel = NSOpenPanel()
        panel.message = "AURORA needs access to your home folder to find caches, large files and duplicates. Nothing leaves your Mac."
        panel.prompt = "Grant Access"
        panel.directoryURL = home
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = false
        guard panel.runModal() == .OK, let url = panel.url else { return false }
        guard let data = try? url.bookmarkData(options: .withSecurityScope, includingResourceValuesForKeys: nil, relativeTo: nil) else { return false }
        UserDefaults.standard.set(data, forKey: defaultsKey)
        active?.stopAccessingSecurityScopedResource()
        active = url.startAccessingSecurityScopedResource() ? url : nil
        return active != nil
    }

    func revoke() {
        active?.stopAccessingSecurityScopedResource()
        active = nil
        UserDefaults.standard.removeObject(forKey: defaultsKey)
    }

    /// Lets the user pick additional folders to scan (all builds).
    static func chooseFolders(message: String) -> [URL] {
        let panel = NSOpenPanel()
        panel.message = message
        panel.prompt = "Choose"
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.allowsMultipleSelection = true
        return panel.runModal() == .OK ? panel.urls : []
    }
}
