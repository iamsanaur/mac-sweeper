import Foundation

/// The user's selection of cleanup candidates.
///
/// Rules (mirrored and enforced again by the Rust safety engine):
/// * Only `trashEligible` items can be selected.
/// * Items AURORA recommends (`.moveToTrash`, always Green) start selected.
/// * Anything else (Yellow) is selected only by an explicit user action, and
///   is then sent with `userConfirmed = true`.
public struct CleanupSelection: Sendable, Equatable {
    public private(set) var items: [ScanItem]
    public private(set) var selected: Set<String>
    private var explicitlyChosen: Set<String>

    public init(items: [ScanItem], preselectRecommended: Bool = true) {
        self.items = items
        self.explicitlyChosen = []
        self.selected = preselectRecommended
            ? Set(items.filter { $0.trashEligible && $0.recommendation == .moveToTrash }.map(\.path))
            : []
    }

    public func isSelected(_ item: ScanItem) -> Bool { selected.contains(item.path) }

    public func canSelect(_ item: ScanItem) -> Bool { item.trashEligible && item.risk != .red }

    /// Returns false if the item cannot be selected.
    @discardableResult
    public mutating func toggle(_ item: ScanItem) -> Bool {
        guard canSelect(item) else { return false }
        if selected.contains(item.path) {
            selected.remove(item.path)
            explicitlyChosen.remove(item.path)
        } else {
            selected.insert(item.path)
            explicitlyChosen.insert(item.path)
        }
        return true
    }

    public mutating func set(_ item: ScanItem, selected on: Bool) {
        if on != isSelected(item) { toggle(item) }
    }

    public mutating func selectAll(in category: ItemCategory, includingReview: Bool) {
        for it in items where it.category == category && canSelect(it) {
            if it.recommendation == .moveToTrash || includingReview {
                selected.insert(it.path)
                if it.recommendation != .moveToTrash { explicitlyChosen.insert(it.path) }
            }
        }
    }

    public mutating func deselectAll() {
        selected.removeAll()
        explicitlyChosen.removeAll()
    }

    /// Drops items that were processed (e.g. after a cleanup) from the list.
    public mutating func remove(paths: Set<String>) {
        items.removeAll { paths.contains($0.path) }
        selected.subtract(paths)
        explicitlyChosen.subtract(paths)
    }

    public var selectedItems: [ScanItem] { items.filter { selected.contains($0.path) } }

    public var selectedAllocatedBytes: UInt64 { selectedItems.reduce(0) { $0 + $1.size.allocated } }

    public var containsReviewItems: Bool { selectedItems.contains { $0.risk != .green } }

    /// Requests for the engine. Yellow items are confirmed only if chosen explicitly.
    public func requests() -> [CleanupRequest] {
        selectedItems.map { item in
            cleanupRequestFor(item: item, userConfirmed: item.risk == .green || explicitlyChosen.contains(item.path))
        }
    }
}
