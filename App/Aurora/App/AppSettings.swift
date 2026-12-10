import Foundation
import Observation

/// User preferences, persisted in UserDefaults.
@MainActor
@Observable
final class AppSettings {
    private let d = UserDefaults.standard

    var hasCompletedOnboarding: Bool { didSet { d.set(hasCompletedOnboarding, forKey: "onboarded") } }
    /// Paths the safety engine treats as protected (Red).
    var exclusions: [String] { didSet { d.set(exclusions, forKey: "exclusions") } }
    /// Folders the Developer Cleanup searches. Empty means AURORA's defaults.
    var developerRoots: [String] { didSet { d.set(developerRoots, forKey: "developerRoots") } }
    var duplicateMinSizeKB: Int { didSet { d.set(duplicateMinSizeKB, forKey: "dupMinKB") } }
    var duplicateIncludeHidden: Bool { didSet { d.set(duplicateIncludeHidden, forKey: "dupHidden") } }
    var largeFileMinMB: Int { didSet { d.set(largeFileMinMB, forKey: "largeMinMB") } }

    // Automation (reports and notifications only — never deletion).
    var automationPaused: Bool { didSet { d.set(automationPaused, forKey: "autoPaused") } }
    var weeklyScan: Bool { didSet { d.set(weeklyScan, forKey: "autoWeekly") } }
    var lowStorageAlert: Bool { didSet { d.set(lowStorageAlert, forKey: "autoLowStorage") } }
    var lowStorageThresholdGB: Int { didSet { d.set(lowStorageThresholdGB, forKey: "autoLowStorageGB") } }
    var developerReport: Bool { didSet { d.set(developerReport, forKey: "autoDevReport") } }
    var duplicateReport: Bool { didSet { d.set(duplicateReport, forKey: "autoDupReport") } }
    var monthlyReport: Bool { didSet { d.set(monthlyReport, forKey: "autoMonthly") } }
    var notificationsEnabled: Bool { didSet { d.set(notificationsEnabled, forKey: "notifications") } }

    init() {
        d.register(defaults: [
            "dupMinKB": 512, "largeMinMB": 100, "autoLowStorageGB": 20, "autoPaused": false,
        ])
        hasCompletedOnboarding = d.bool(forKey: "onboarded")
        exclusions = d.stringArray(forKey: "exclusions") ?? []
        developerRoots = d.stringArray(forKey: "developerRoots") ?? []
        duplicateMinSizeKB = d.integer(forKey: "dupMinKB")
        duplicateIncludeHidden = d.bool(forKey: "dupHidden")
        largeFileMinMB = d.integer(forKey: "largeMinMB")
        automationPaused = d.bool(forKey: "autoPaused")
        weeklyScan = d.bool(forKey: "autoWeekly")
        lowStorageAlert = d.bool(forKey: "autoLowStorage")
        lowStorageThresholdGB = d.integer(forKey: "autoLowStorageGB")
        developerReport = d.bool(forKey: "autoDevReport")
        duplicateReport = d.bool(forKey: "autoDupReport")
        monthlyReport = d.bool(forKey: "autoMonthly")
        notificationsEnabled = d.bool(forKey: "notifications")
    }
}
