import Foundation
import Observation
import AuroraKit

/// Shared state machine for every rule-based cleanup screen:
/// idle → scanning → results → (confirm) → cleaning → results/finished.
@MainActor
@Observable
final class ScanModuleModel {
    enum Phase: Equatable {
        case idle
        case scanning
        case results
        case cleaning
        case failed(String)
    }

    let kind: String
    let title: String
    @ObservationIgnored private let scan: @Sendable (AuroraEngine, BackgroundOperation.Handles) throws -> ScanReport
    @ObservationIgnored var onCleanupFinished: (() -> Void)?

    private(set) var phase: Phase = .idle
    private(set) var progress: ProgressSnapshot?
    private(set) var report: ScanReport?
    var selection = CleanupSelection(items: [])
    private(set) var lastCleanup: CleanupReport?
    private(set) var scannedAt: Date?
    var focused: ScanItem?
    var categoryFilter: ItemCategory?
    var searchText = ""
    var showConfirmation = false

    @ObservationIgnored private var operation: BackgroundOperation?
    @ObservationIgnored private var task: Task<Void, Never>?

    init(kind: String, title: String, scan: @escaping @Sendable (AuroraEngine, BackgroundOperation.Handles) throws -> ScanReport) {
        self.kind = kind
        self.title = title
        self.scan = scan
    }

    var isBusy: Bool { phase == .scanning || phase == .cleaning }

    var visibleItems: [ScanItem] {
        selection.items.filter { item in
            (categoryFilter == nil || item.category == categoryFilter)
                && (searchText.isEmpty || item.path.localizedCaseInsensitiveContains(searchText) || (item.ownerApp?.localizedCaseInsensitiveContains(searchText) ?? false))
        }
    }

    func start(engine: AuroraEngine?) {
        guard let engine, !isBusy else { return }
        let op = BackgroundOperation()
        operation = op
        phase = .scanning
        progress = nil
        lastCleanup = nil
        focused = nil
        let scan = self.scan
        task = Task {
            let poll = Task { for await p in op.progressUpdates() { self.progress = p } }
            defer { poll.cancel() }
            do {
                let r = try await op.run { try scan(engine, $0) }
                report = r
                selection = CleanupSelection(items: r.items)
                scannedAt = Date()
                phase = .results
            } catch is CancellationError {
                phase = report == nil ? .idle : .results
            } catch {
                phase = .failed(error.localizedDescription)
            }
        }
    }

    func cancel() {
        operation?.requestCancel()
    }

    /// Moves the selected items to the Trash through the safety engine.
    func clean(engine: AuroraEngine?, trasher: Trasher) {
        guard let engine, phase == .results, !selection.selected.isEmpty else { return }
        let requests = selection.requests()
        let kind = self.kind, title = self.title
        phase = .cleaning
        task = Task {
            let op = BackgroundOperation()
            operation = op
            do {
                let r = try await op.run { try engine.executeCleanup(kind: kind, title: title, requests: requests, trasher: trasher, cancel: $0.cancel) }
                lastCleanup = r
                let moved = Set(r.results.compactMap { res -> String? in
                    if case .trashed = res.outcome { return res.path } else { return nil }
                })
                selection.remove(paths: moved)
                if let f = focused, moved.contains(f.path) { focused = nil }
                phase = .results
                onCleanupFinished?()
            } catch {
                phase = .failed(error.localizedDescription)
            }
        }
    }

    func dismissCleanupSummary() {
        lastCleanup = nil
    }
}
