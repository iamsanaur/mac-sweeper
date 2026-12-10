import Foundation

/// Capacity of the startup volume as macOS reports it to users.
///
/// "Available" uses `volumeAvailableCapacityForImportantUsage`, which includes
/// purgeable space (e.g. iCloud-optimised files, caches macOS can free on
/// demand) — the same figure Finder and System Settings show.
struct VolumeCapacity: Equatable, Sendable {
    let name: String
    let total: UInt64
    let available: UInt64
    /// Free right now, without purging anything.
    let availableWithoutPurging: UInt64

    var used: UInt64 { total > available ? total - available : 0 }
    var purgeable: UInt64 { available > availableWithoutPurging ? available - availableWithoutPurging : 0 }
    var usedFraction: Double { total == 0 ? 0 : Double(used) / Double(total) }

    static func current(for url: URL = URL(fileURLWithPath: "/")) -> VolumeCapacity? {
        let keys: Set<URLResourceKey> = [.volumeNameKey, .volumeTotalCapacityKey, .volumeAvailableCapacityKey, .volumeAvailableCapacityForImportantUsageKey]
        guard let v = try? url.resourceValues(forKeys: keys), let total = v.volumeTotalCapacity else { return nil }
        let plain = UInt64(max(0, v.volumeAvailableCapacity ?? 0))
        let important = v.volumeAvailableCapacityForImportantUsage.map { UInt64(max(0, $0)) } ?? plain
        return VolumeCapacity(name: v.volumeName ?? "Macintosh HD", total: UInt64(total), available: max(important, plain), availableWithoutPurging: plain)
    }
}
