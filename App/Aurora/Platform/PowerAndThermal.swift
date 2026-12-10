import Foundation
import IOKit
import IOKit.ps

/// Battery information from IOKit power-source APIs and the AppleSmartBattery
/// registry entry. Returns nil on Macs without a battery.
struct BatteryInfo: Equatable, Sendable {
    let chargePercent: Int
    let isCharging: Bool
    let onACPower: Bool
    let cycleCount: Int?
    /// Current full-charge capacity relative to design capacity (0–1+), if reported.
    let health: Double?
    let condition: String?

    static func current() -> BatteryInfo? {
        guard let info = IOPSCopyPowerSourcesInfo()?.takeRetainedValue(),
              let list = IOPSCopyPowerSourcesList(info)?.takeRetainedValue() as? [CFTypeRef] else { return nil }
        for source in list {
            guard let desc = IOPSGetPowerSourceDescription(info, source)?.takeUnretainedValue() as? [String: Any],
                  (desc[kIOPSTypeKey] as? String) == kIOPSInternalBatteryType else { continue }
            let current = desc[kIOPSCurrentCapacityKey] as? Int ?? 0
            let maxCap = desc[kIOPSMaxCapacityKey] as? Int ?? 100
            let registry = smartBatteryProperties()
            let design = registry["DesignCapacity"] as? Int
            let rawMax = (registry["AppleRawMaxCapacity"] as? Int) ?? (registry["NominalChargeCapacity"] as? Int)
            var health: Double?
            if let design, design > 0, let rawMax, rawMax > 0 { health = Double(rawMax) / Double(design) }
            return BatteryInfo(
                chargePercent: maxCap > 0 ? Int((Double(current) / Double(maxCap) * 100).rounded()) : current,
                isCharging: desc[kIOPSIsChargingKey] as? Bool ?? false,
                onACPower: (desc[kIOPSPowerSourceStateKey] as? String) == kIOPSACPowerValue,
                cycleCount: registry["CycleCount"] as? Int,
                health: health,
                condition: desc[kIOPSBatteryHealthKey] as? String
            )
        }
        return nil
    }

    private static func smartBatteryProperties() -> [String: Any] {
        let service = IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching("AppleSmartBattery"))
        guard service != 0 else { return [:] }
        defer { IOObjectRelease(service) }
        var props: Unmanaged<CFMutableDictionary>?
        guard IORegistryEntryCreateCFProperties(service, &props, kCFAllocatorDefault, 0) == KERN_SUCCESS,
              let dict = props?.takeRetainedValue() as? [String: Any] else { return [:] }
        return dict
    }
}

enum ThermalStatus {
    static var current: Foundation.ProcessInfo.ThermalState { Foundation.ProcessInfo.processInfo.thermalState }

    static func title(_ s: Foundation.ProcessInfo.ThermalState) -> String {
        switch s {
        case .nominal: "Normal"
        case .fair: "Fair"
        case .serious: "Elevated"
        case .critical: "Critical"
        @unknown default: "Unknown"
        }
    }

    static func explanation(_ s: Foundation.ProcessInfo.ThermalState) -> String {
        switch s {
        case .nominal: "Your Mac is running within normal temperatures."
        case .fair: "Slightly elevated. Fans may be audible."
        case .serious: "macOS is reducing performance to manage heat."
        case .critical: "macOS is significantly limiting performance to cool down."
        @unknown default: ""
        }
    }
}
