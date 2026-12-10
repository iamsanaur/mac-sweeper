import AppKit
import Foundation
import Observation
import AuroraKit

/// Root state: the engine, navigation, preferences and per-module models.
@MainActor
@Observable
final class AppModel {
    let engine: AuroraEngine?
    private(set) var engineError: String?
    var selection: SidebarItem? = .dashboard
    let settings = AppSettings()

    private(set) var fullDiskAccess: FullDiskAccess.Status = .undetermined
    private(set) var hasFolderAccess = true
    /// Local disks other than the startup disk (external SSDs, second disks). Empty in the
    /// sandboxed build, which can only reach folders the user picks.
    private(set) var externalVolumes: [VolumeInfo] = []
    @ObservationIgnored private var mountObservers: [NSObjectProtocol] = []

    // Module models
    let smartScan: ScanModuleModel
    let systemJunk: ScanModuleModel
    let appCache: ScanModuleModel
    let downloads: ScanModuleModel
    let developer: ScanModuleModel
    let leftovers: ScanModuleModel
    let duplicates: DuplicatesModel
    let largeFiles: LargeFilesModel
    let uninstaller: UninstallerModel
    let startup: StartupModel
    let storage: StorageModel
    let monitor: MonitorModel
    let history: HistoryModel
    let dashboard: DashboardModel

    @ObservationIgnored private let scheduler = AutomationScheduler()
    @ObservationIgnored let trasher: Trasher = SystemTrasher()

    init() {
        var engine: AuroraEngine?
        var startupError: String?
        do {
            engine = try EngineFactory.makeEngine(exclusions: UserDefaults.standard.stringArray(forKey: "exclusions") ?? [])
        } catch {
            engine = nil
            startupError = "The history database could not be opened (\(error.localizedDescription)). Check that \(EngineFactory.applicationSupportDirectory.path) is writable."
        }
        self.engine = engine
        self.engineError = startupError

        smartScan = ScanModuleModel(kind: "smart-scan", title: "Smart Scan") { engine, h in
            try engine.smartScan(cancel: h.cancel, progress: h.progress)
        }
        systemJunk = ScanModuleModel(kind: "system-junk", title: "System Junk cleanup") { engine, h in
            try engine.scanRules(ruleIds: ["user-logs", "system-logs", "temporary-files", "saved-state"], cancel: h.cancel, progress: h.progress)
        }
        appCache = ScanModuleModel(kind: "app-cache", title: "Application Cache cleanup") { engine, h in
            try engine.scanRules(ruleIds: ["user-caches"], cancel: h.cancel, progress: h.progress)
        }
        downloads = ScanModuleModel(kind: "downloads", title: "Downloads cleanup") { engine, h in
            try engine.scanRules(ruleIds: ["old-installers", "old-archives"], cancel: h.cancel, progress: h.progress)
        }
        let devRoots = UserDefaults.standard.stringArray(forKey: "developerRoots") ?? []
        developer = ScanModuleModel(kind: "developer", title: "Developer cleanup") { engine, h in
            let roots = devRoots.isEmpty ? engine.defaultDeveloperRoots() : devRoots
            return try engine.developerScan(roots: roots, cancel: h.cancel, progress: h.progress)
        }
        leftovers = ScanModuleModel(kind: "leftovers", title: "Application leftovers cleanup") { engine, h in
            let installed = engine.listApplications(withSizes: false, cancel: h.cancel)
            return engine.orphanedLeftovers(installed: installed, cancel: h.cancel)
        }
        duplicates = DuplicatesModel()
        largeFiles = LargeFilesModel()
        uninstaller = UninstallerModel()
        startup = StartupModel()
        storage = StorageModel()
        monitor = MonitorModel()
        history = HistoryModel()
        dashboard = DashboardModel()

        for m in [smartScan, systemJunk, appCache, downloads, developer, leftovers] {
            m.onCleanupFinished = { [weak self] in self?.didChangeFiles() }
        }
        duplicates.onCleanupFinished = { [weak self] in self?.didChangeFiles() }
        largeFiles.onCleanupFinished = { [weak self] in self?.didChangeFiles() }
        uninstaller.onCleanupFinished = { [weak self] in self?.didChangeFiles() }
        startup.onCleanupFinished = { [weak self] in self?.didChangeFiles() }
    }

    func start() async {
        FolderAccess.shared.restore()
        refreshPermissions()
        refreshVolumes()
        if mountObservers.isEmpty {
            let nc = NSWorkspace.shared.notificationCenter
            for name in [NSWorkspace.didMountNotification, NSWorkspace.didUnmountNotification, NSWorkspace.didRenameVolumeNotification] {
                mountObservers.append(nc.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
                    MainActor.assumeIsolated {
                        self?.refreshVolumes()
                        self?.dashboard.refresh(engine: self?.engine)
                    }
                })
            }
        }
        dashboard.refresh(engine: engine)
        history.refresh(engine: engine)
        configureAutomation()
    }

    func refreshVolumes() {
        externalVolumes = FolderAccess.isSandboxed ? [] : (engine?.externalVolumes() ?? [])
    }

    func refreshPermissions() {
        fullDiskAccess = FullDiskAccess.status()
        hasFolderAccess = FolderAccess.shared.hasHomeAccess
    }

    func requestFolderAccess() {
        _ = FolderAccess.shared.requestHomeAccess(home: EngineFactory.realHomeDirectory)
        refreshPermissions()
    }

    func updateExclusions(_ paths: [String]) {
        settings.exclusions = paths
        engine?.setExclusions(paths: paths)
    }

    /// Called after any cleanup or restore: refresh figures that depend on disk state.
    func didChangeFiles() {
        dashboard.refresh(engine: engine)
        history.refresh(engine: engine)
    }

    func badge(for item: SidebarItem) -> Int {
        switch item {
        case .smartScan: smartScan.report.map { $0.items.filter { $0.recommendation == .moveToTrash }.count } ?? 0
        case .duplicates: duplicates.selection?.groups.count ?? 0
        default: 0
        }
    }

    // MARK: Automation — scans and notifications only; never deletes.

    func configureAutomation() {
        scheduler.cancelAll()
        guard !settings.automationPaused, let engine else { return }
        let s = settings
        let notify = s.notificationsEnabled
        if s.weeklyScan {
            scheduler.schedule(id: "weekly-scan", every: 7 * 86_400) {
                let report = try? engine.smartScan(cancel: CancelToken(), progress: ProgressTracker())
                if notify, let r = report, r.estimatedReclaimableBytes > 0 {
                    Notifier.post(id: "weekly-scan", title: "Weekly scan complete",
                                  body: "\(Formatting.bytes(r.estimatedReclaimableBytes)) of caches and logs can be cleaned. Nothing was removed.")
                }
            }
        }
        if s.lowStorageAlert {
            let threshold = UInt64(max(1, s.lowStorageThresholdGB)) * 1_000_000_000
            scheduler.schedule(id: "low-storage", every: 3_600) {
                if notify, let v = VolumeCapacity.current(), v.available < threshold {
                    Notifier.post(id: "low-storage", title: "Storage is running low",
                                  body: "\(Formatting.bytes(v.available)) available on \(v.name). Open AURORA to see what's using space.")
                }
            }
        }
        if s.developerReport {
            let roots = s.developerRoots
            scheduler.schedule(id: "dev-report", every: 7 * 86_400) {
                let r = try? engine.developerScan(roots: roots.isEmpty ? engine.defaultDeveloperRoots() : roots, cancel: CancelToken(), progress: ProgressTracker())
                let total = r?.items.reduce(UInt64(0)) { $0 + $1.size.allocated } ?? 0
                if notify, total > 1_000_000_000 {
                    Notifier.post(id: "dev-report", title: "Developer storage report",
                                  body: "Build artifacts, caches and dependencies use \(Formatting.bytes(total)). Review them in Developer Cleanup.")
                }
            }
        }
        if s.duplicateReport {
            let minKB = s.duplicateMinSizeKB
            scheduler.schedule(id: "dup-report", every: 30 * 86_400) {
                let home = EngineFactory.realHomeDirectory
                let roots = ["Documents", "Desktop", "Downloads", "Pictures", "Movies", "Music"].map { home.appendingPathComponent($0).path }
                let r = try? engine.findDuplicates(options: DuplicateOptions(roots: roots, minSize: UInt64(max(1, minKB)) * 1024, includeHidden: false, includePackageContents: false, exclude: []),
                                                   cancel: CancelToken(), progress: ProgressTracker())
                if notify, let r, r.reclaimableBytes > 100_000_000 {
                    Notifier.post(id: "dup-report", title: "Duplicate files found",
                                  body: "\(r.groups.count) groups of identical files use \(Formatting.bytes(r.reclaimableBytes)) of extra space. Nothing was removed.")
                }
            }
        }
        if s.monthlyReport {
            scheduler.schedule(id: "monthly-report", every: 30 * 86_400) {
                if notify, let v = VolumeCapacity.current() {
                    Notifier.post(id: "monthly-report", title: "Monthly storage report",
                                  body: "\(Formatting.bytes(v.used)) used of \(Formatting.bytes(v.total)); \(Formatting.bytes(v.available)) available.")
                }
            }
        }
    }
}
