import Foundation
import Observation
import AuroraKit

@MainActor
@Observable
final class DashboardModel {
    private(set) var volume: VolumeCapacity?
    private(set) var battery: BatteryInfo?
    private(set) var thermal: Foundation.ProcessInfo.ThermalState = .nominal
    private(set) var lastScan: ScanRun?
    private(set) var lifetimeTrashed: UInt64 = 0
    private(set) var recent: [TransactionRecord] = []
    private(set) var appCount: Int?
    private(set) var snapshot: SystemSnapshot?
    private(set) var trash: TrashSummary?

    func refresh(engine: AuroraEngine?) {
        volume = VolumeCapacity.current()
        battery = BatteryInfo.current()
        thermal = ThermalStatus.current
        guard let engine else { return }
        lastScan = try? engine.lastScan(kind: nil)
        lifetimeTrashed = (try? engine.lifetimeTrashedBytes()) ?? 0
        recent = (try? engine.history(limit: 5)) ?? []
        Task {
            let op = BackgroundOperation()
            let result = try? await op.run(qos: .utility) { h -> (Int, SystemSnapshot, TrashSummary) in
                (engine.listApplications(withSizes: false, cancel: h.cancel).count, engine.systemSample(topProcesses: 0), engine.trashSummary())
            }
            if let r = result {
                appCount = r.0
                snapshot = r.1
                trash = r.2
            }
        }
    }
}
