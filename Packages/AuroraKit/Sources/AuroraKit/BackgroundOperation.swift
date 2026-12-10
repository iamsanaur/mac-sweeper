import Foundation

/// Runs a blocking engine call off the caller's executor, wiring Swift task
/// cancellation to the engine's `CancelToken` and exposing progress.
///
/// ```swift
/// let op = BackgroundOperation()
/// let report = try await op.run { engine.smartScan(cancel: $0.cancel, progress: $0.progress) }
/// ```
public final class BackgroundOperation: Sendable {
    public let cancel: CancelToken
    public let progress: ProgressTracker

    public init() {
        cancel = CancelToken()
        progress = ProgressTracker()
    }

    public struct Handles: Sendable {
        public let cancel: CancelToken
        public let progress: ProgressTracker
    }

    public var isCancelled: Bool { cancel.isCancelled() }

    public func requestCancel() { cancel.cancel() }

    /// Executes `body` on a global queue. Throws `CancellationError` if the
    /// operation was cancelled (by `requestCancel()` or task cancellation).
    public func run<T: Sendable>(
        qos: DispatchQoS.QoSClass = .userInitiated,
        _ body: @escaping @Sendable (Handles) throws -> T
    ) async throws -> T {
        let handles = Handles(cancel: cancel, progress: progress)
        let token = cancel
        return try await withTaskCancellationHandler {
            let result: Result<T, Error> = await withCheckedContinuation { cont in
                DispatchQueue.global(qos: qos).async {
                    cont.resume(returning: Result { try body(handles) })
                }
            }
            switch result {
            case .success(let v):
                if token.isCancelled() { throw CancellationError() }
                return v
            case .failure(AuroraError.Cancelled):
                throw CancellationError()
            case .failure(let e):
                throw e
            }
        } onCancel: {
            token.cancel()
        }
    }

    /// Polls progress at a fixed interval until the stream's consumer stops.
    public func progressUpdates(every interval: Duration = .milliseconds(150)) -> AsyncStream<ProgressSnapshot> {
        let tracker = progress
        return AsyncStream { continuation in
            let task = Task {
                while !Task.isCancelled {
                    continuation.yield(tracker.snapshot())
                    try? await Task.sleep(for: interval)
                }
                continuation.finish()
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }
}
