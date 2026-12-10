import Foundation

extension ScanItem: Identifiable {
    public var id: String { path }
}

extension AppInfo: Identifiable {
    public var id: String { path }
}

extension LaunchItem: Identifiable {
    public var id: String { plistPath }
}

extension DuplicateGroup: Identifiable {
    public var id: String { contentHash }
}

extension DuplicateFile: Identifiable {
    public var id: String { path }
}

extension TransactionRecord: Identifiable {}
extension TransactionItem: Identifiable {}

extension AnalysisNode: Identifiable {}

extension LargeFile: Identifiable {
    public var id: String { item.path }
}

extension ProcessSample: Identifiable {
    public var id: UInt32 { pid }
}

extension Risk {
    public var title: String {
        switch self {
        case .green: "Safe to clean"
        case .yellow: "Review first"
        case .red: "Protected"
        }
    }

    public var explanation: String {
        switch self {
        case .green: "Known, regenerable data matched by a validated rule."
        case .yellow: "Could contain data that isn't rebuilt automatically, or ownership is uncertain. Never selected unless you choose it."
        case .red: "Protected or sensitive. AURORA will not remove it."
        }
    }

    public var symbolName: String {
        switch self {
        case .green: "checkmark.shield"
        case .yellow: "exclamationmark.triangle"
        case .red: "lock.shield"
        }
    }
}

extension ItemCategory {
    public var title: String { categoryTitle(category: self) }

    public var symbolName: String {
        switch self {
        case .userCache, .applicationCache: "square.stack.3d.up"
        case .systemLog: "doc.text.magnifyingglass"
        case .temporaryFiles: "clock.arrow.circlepath"
        case .browserCache: "globe"
        case .oldInstaller: "shippingbox"
        case .developerCache: "hammer"
        case .developerBuildArtifact: "gearshape.2"
        case .developerDependencies: "puzzlepiece.extension"
        case .developerEnvironment: "terminal"
        case .applicationLeftover: "app.dashed"
        case .largeFile: "externaldrive"
        case .oldFile: "calendar.badge.clock"
        case .duplicate: "doc.on.doc"
        case .download: "arrow.down.circle"
        case .trash: "trash"
        case .applicationBundle: "app"
        case .other: "folder"
        }
    }
}

extension FileKind {
    public var title: String {
        switch self {
        case .image: "Images"
        case .video: "Video"
        case .audio: "Audio"
        case .document: "Documents"
        case .archive: "Archives"
        case .diskImage: "Disk Images"
        case .code: "Code & Builds"
        case .application: "Apps"
        case .other: "Other"
        }
    }
}

public enum Formatting {
    /// Decimal byte formatting, matching Finder.
    public static func bytes(_ value: UInt64) -> String { formatBytes(bytes: value) }

    public static func bytes(_ value: Int64) -> String {
        value < 0 ? "−" + formatBytes(bytes: UInt64(-value)) : formatBytes(bytes: UInt64(value))
    }

    public static func date(_ secs: Int64) -> Date { Date(timeIntervalSince1970: TimeInterval(secs)) }

    public static func relative(_ secs: Int64, now: Date = Date()) -> String {
        guard secs > 0 else { return "Unknown" }
        #if canImport(Darwin)
        let f = RelativeDateTimeFormatter()
        f.unitsStyle = .full
        return f.localizedString(for: date(secs), relativeTo: now)
        #else
        let days = Int(now.timeIntervalSince(date(secs)) / 86_400)
        switch days {
        case ..<1: return "today"
        case 1: return "yesterday"
        case 2..<60: return "\(days) days ago"
        case 60..<730: return "\(days / 30) months ago"
        default: return "\(days / 365) years ago"
        }
        #endif
    }
}
