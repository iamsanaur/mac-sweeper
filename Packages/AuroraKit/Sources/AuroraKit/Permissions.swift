import Foundation

/// Detects whether AURORA can read locations protected by macOS privacy
/// controls (TCC). macOS offers no API to *query* Full Disk Access, so the
/// accepted approach is to probe a location only readable with it.
/// AURORA never tries to grant it programmatically.
public enum FullDiskAccess {
    public enum Status: Sendable, Equatable {
        case granted
        case notGranted
        case undetermined
    }

    /// Locations that require Full Disk Access to list.
    public static func probeLocations(home: URL) -> [URL] {
        [
            home.appendingPathComponent("Library/Safari"),
            home.appendingPathComponent("Library/Mail"),
            home.appendingPathComponent("Library/Messages"),
            URL(fileURLWithPath: "/Library/Application Support/com.apple.TCC"),
        ]
    }

    public static func status(home: URL = EngineFactory.realHomeDirectory) -> Status {
        var sawProtected = false
        for url in probeLocations(home: home) {
            var isDir: ObjCBool = false
            guard FileManager.default.fileExists(atPath: url.path, isDirectory: &isDir), isDir.boolValue else { continue }
            sawProtected = true
            if (try? FileManager.default.contentsOfDirectory(atPath: url.path)) != nil {
                return .granted
            }
        }
        return sawProtected ? .notGranted : .undetermined
    }

    /// Opens System Settings at Privacy & Security › Full Disk Access.
    public static let settingsURL = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles")!
}
