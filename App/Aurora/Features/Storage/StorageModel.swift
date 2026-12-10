import Foundation
import Observation
import AuroraKit

@MainActor
@Observable
final class StorageModel {
    enum Phase: Equatable { case idle, scanning, ready, failed(String) }

    private(set) var phase: Phase = .idle
    private(set) var progress: ProgressSnapshot?
    private(set) var analysis: StorageAnalysis?
    private(set) var analyzedAt: Date?
    var root: String = EngineFactory.realHomeDirectory.path
    /// Breadcrumb of node ids from the root to the current folder.
    var path: [UInt64] = [0]
    var search = ""
    var focusedNode: UInt64?
    @ObservationIgnored private var op: BackgroundOperation?

    var current: AnalysisNode? { analysis?.node(id: path.last ?? 0) }

    static var dataVolumeRoot: String {
        FileManager.default.fileExists(atPath: "/System/Volumes/Data") ? "/System/Volumes/Data" : "/"
    }

    func analyze(engine: AuroraEngine?, root newRoot: String? = nil) {
        guard let engine, phase != .scanning else { return }
        if let newRoot { root = newRoot }
        let target = root
        let op = BackgroundOperation()
        self.op = op
        phase = .scanning
        Task {
            let poll = Task { for await p in op.progressUpdates() { self.progress = p } }
            defer { poll.cancel() }
            do {
                let a = try await op.run(qos: .userInitiated) { try engine.analyze(root: target, exclude: [], cancel: $0.cancel, progress: $0.progress) }
                analysis = a
                analyzedAt = Date()
                path = [0]
                focusedNode = nil
                phase = .ready
            } catch is CancellationError {
                phase = analysis == nil ? .idle : .ready
            } catch {
                phase = .failed(error.localizedDescription)
            }
        }
    }

    func cancel() { op?.requestCancel() }

    func open(_ id: UInt64) {
        guard let a = analysis, let n = a.node(id: id), n.childCount > 0 else { return }
        var chain: [UInt64] = []
        var cur: AnalysisNode? = n
        while let c = cur {
            chain.insert(c.id, at: 0)
            cur = c.parent.flatMap { a.node(id: $0) }
        }
        path = chain
        focusedNode = nil
    }

    func up() {
        if path.count > 1 { path.removeLast() }
    }
}
