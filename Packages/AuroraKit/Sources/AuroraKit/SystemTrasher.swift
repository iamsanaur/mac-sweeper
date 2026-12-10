import Foundation

/// Moves items to the user's Trash with `FileManager.trashItem`, which is the
/// same mechanism Finder's "Move to Trash" uses and supports "Put Back".
public final class SystemTrasher: Trasher, @unchecked Sendable {
    public init() {}

    public func trash(path: String) -> TrashOutcome {
        #if os(macOS)
        var resulting: NSURL?
        do {
            try FileManager.default.trashItem(at: URL(fileURLWithPath: path), resultingItemURL: &resulting)
            return TrashOutcome(trashedPath: (resulting as URL?)?.path, error: nil)
        } catch {
            return TrashOutcome(trashedPath: nil, error: error.localizedDescription)
        }
        #else
        return TrashOutcome(trashedPath: nil, error: "Moving to the Trash is only available on macOS.")
        #endif
    }
}
