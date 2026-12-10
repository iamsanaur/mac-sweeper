import AppKit
import CoreServices
import Foundation
import ServiceManagement
import UserNotifications

/// "Open AURORA at login", via the supported Service Management API.
/// The user can also change it in System Settings › General › Login Items.
@MainActor
enum LoginItem {
    static var isEnabled: Bool { SMAppService.mainApp.status == .enabled }

    static var requiresApproval: Bool { SMAppService.mainApp.status == .requiresApproval }

    static func setEnabled(_ on: Bool) throws {
        if on { try SMAppService.mainApp.register() } else { try SMAppService.mainApp.unregister() }
    }
}

/// Local notifications only. Nothing is sent to a server.
enum Notifier {
    static func requestAuthorization() async -> Bool {
        (try? await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound])) ?? false
    }

    static func authorizationStatus() async -> UNAuthorizationStatus {
        await UNUserNotificationCenter.current().notificationSettings().authorizationStatus
    }

    static func post(id: String, title: String, body: String) {
        let content = UNMutableNotificationContent()
        content.title = title
        content.body = body
        UNUserNotificationCenter.current().add(UNNotificationRequest(identifier: id, content: content, trigger: nil))
    }
}

/// Runs maintenance *reports* on a schedule while AURORA is running, using
/// `NSBackgroundActivityScheduler`, which lets macOS pick an efficient moment
/// (on power, idle). Automation never deletes anything: it scans and notifies.
@MainActor
final class AutomationScheduler {
    private var schedulers: [String: NSBackgroundActivityScheduler] = [:]

    func schedule(id: String, every interval: TimeInterval, work: @escaping @Sendable () async -> Void) {
        cancel(id: id)
        let s = NSBackgroundActivityScheduler(identifier: "com.aurora.mac.\(id)")
        s.repeats = true
        s.interval = interval
        s.tolerance = interval * 0.1
        s.qualityOfService = .utility
        s.schedule { completion in
            nonisolated(unsafe) let done = completion
            Task.detached(priority: .utility) {
                await work()
                done(.finished)
            }
        }
        schedulers[id] = s
    }

    func cancel(id: String) {
        schedulers[id]?.invalidate()
        schedulers[id] = nil
    }

    func cancelAll() {
        for s in schedulers.values { s.invalidate() }
        schedulers.removeAll()
    }

    var activeIDs: [String] { Array(schedulers.keys) }
}

/// Running-application checks for the uninstaller.
@MainActor
enum RunningApps {
    static func running(bundleID: String) -> NSRunningApplication? {
        NSWorkspace.shared.runningApplications.first { $0.bundleIdentifier == bundleID }
    }

    /// Asks the app to quit normally (it may prompt to save). Never force-quits.
    static func requestQuit(bundleID: String) -> Bool {
        running(bundleID: bundleID)?.terminate() ?? true
    }

    /// Last-used date as recorded by Spotlight, when available.
    static func lastUsed(path: String) -> Date? {
        guard let item = MDItemCreate(kCFAllocatorDefault, path as CFString) else { return nil }
        return MDItemCopyAttribute(item, kMDItemLastUsedDate) as? Date
    }
}
