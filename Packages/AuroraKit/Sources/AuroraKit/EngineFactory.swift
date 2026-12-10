import Foundation

/// Creates the engine with production defaults: the user's real home folder,
/// the filesystem root and a database in Application Support.
public enum EngineFactory {
    public static var applicationSupportDirectory: URL {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Application Support")
        return base.appendingPathComponent("AURORA", isDirectory: true)
    }

    public static var defaultDatabaseURL: URL {
        applicationSupportDirectory.appendingPathComponent("history.sqlite")
    }

    /// The real home folder, even inside the App Sandbox (where
    /// `NSHomeDirectory()` points into the container).
    public static var realHomeDirectory: URL {
        if let pw = getpwuid(getuid()), let dir = pw.pointee.pw_dir {
            return URL(fileURLWithPath: String(cString: dir), isDirectory: true)
        }
        return FileManager.default.homeDirectoryForCurrentUser
    }

    public static func makeEngine(
        home: URL = realHomeDirectory,
        root: URL = URL(fileURLWithPath: "/"),
        database: URL = defaultDatabaseURL,
        exclusions: [String] = []
    ) throws -> AuroraEngine {
        let tmp = ProcessInfo.processInfo.environment["TMPDIR"].map { URL(fileURLWithPath: $0).standardizedFileURL.path }
        return try AuroraEngine(config: EngineConfig(
            home: home.standardizedFileURL.path,
            root: root.standardizedFileURL.path,
            databasePath: database.path,
            tempDir: tmp,
            exclusions: exclusions
        ))
    }
}
