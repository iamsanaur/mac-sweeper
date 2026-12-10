import Foundation

/// Which copies of duplicate groups the user marked for removal.
/// Nothing is ever selected automatically, and a group can never lose its last copy.
public struct DuplicateSelection: Sendable, Equatable {
    public private(set) var groups: [DuplicateGroup]
    public private(set) var selected: Set<String> = []

    public init(groups: [DuplicateGroup]) {
        self.groups = groups
    }

    public func isSelected(_ file: DuplicateFile) -> Bool { selected.contains(file.path) }

    /// Selects or deselects one copy. Refuses (returns false) if that would
    /// select every copy of its group, or if the file is not eligible.
    @discardableResult
    public mutating func toggle(_ file: DuplicateFile, in group: DuplicateGroup) -> Bool {
        if selected.contains(file.path) {
            selected.remove(file.path)
            return true
        }
        guard file.trashEligible, file.risk != .red else { return false }
        let groupSelected = group.files.map(\.path).filter { selected.contains($0) } + [file.path]
        guard duplicateSelectionKeepsCopy(group: group, selectedPaths: groupSelected) else { return false }
        selected.insert(file.path)
        return true
    }

    /// Marks every copy except the recommended one, where eligible.
    public mutating func selectAllButRecommended(in group: DuplicateGroup) {
        for (i, f) in group.files.enumerated() where i != Int(group.keepIndex) && f.trashEligible && f.risk != .red {
            selected.insert(f.path)
        }
    }

    public mutating func clear(group: DuplicateGroup) {
        for f in group.files { selected.remove(f.path) }
    }

    public mutating func removeFiles(_ paths: Set<String>) {
        selected.subtract(paths)
        groups = groups.compactMap { g in
            var g = g
            let keepPath = g.files[Int(g.keepIndex)].path
            g.files.removeAll { paths.contains($0.path) }
            guard g.files.count > 1 else { return nil }
            g.keepIndex = UInt32(g.files.firstIndex { $0.path == keepPath } ?? 0)
            return g
        }
    }

    public var selectedFiles: [DuplicateFile] {
        groups.flatMap(\.files).filter { selected.contains($0.path) }
    }

    public var selectedBytes: UInt64 { selectedFiles.reduce(0) { $0 + $1.allocatedBytes } }

    public func requests() -> [CleanupRequest] { selectedFiles.map { cleanupRequestForDuplicate(file: $0) } }
}
