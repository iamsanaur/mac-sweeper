import SwiftUI
import AuroraKit

enum SidebarSection: String, CaseIterable {
    case overview = "Overview"
    case cleanup = "Cleanup"
    case applications = "Applications"
    case analytics = "Analytics"
    case preferences = "Preferences"
}

enum SidebarItem: String, Hashable, CaseIterable {
    case dashboard, smartScan
    case systemJunk, appCache, developer, duplicates, largeFiles, downloads, trash
    case uninstaller, leftovers, startup
    case storage, diskMap, monitor, history
    case general, scanSettings, security, automation, notifications, about

    var section: SidebarSection {
        switch self {
        case .dashboard, .smartScan: .overview
        case .systemJunk, .appCache, .developer, .duplicates, .largeFiles, .downloads, .trash: .cleanup
        case .uninstaller, .leftovers, .startup: .applications
        case .storage, .diskMap, .monitor, .history: .analytics
        case .general, .scanSettings, .security, .automation, .notifications, .about: .preferences
        }
    }

    var title: String {
        switch self {
        case .dashboard: "Dashboard"
        case .smartScan: "Smart Scan"
        case .systemJunk: "System Junk"
        case .appCache: "Application Cache"
        case .developer: "Developer Cleanup"
        case .duplicates: "Duplicate Finder"
        case .largeFiles: "Large & Old Files"
        case .downloads: "Downloads"
        case .trash: "Trash"
        case .uninstaller: "App Uninstaller"
        case .leftovers: "Application Leftovers"
        case .startup: "Startup Manager"
        case .storage: "Storage Intelligence"
        case .diskMap: "Disk Visualization"
        case .monitor: "System Monitor"
        case .history: "Cleanup History"
        case .general: "General"
        case .scanSettings: "Scan Settings"
        case .security: "Security & Privacy"
        case .automation: "Automation"
        case .notifications: "Notifications"
        case .about: "About AURORA"
        }
    }

    var symbol: String {
        switch self {
        case .dashboard: "gauge.with.dots.needle.33percent"
        case .smartScan: "sparkle.magnifyingglass"
        case .systemJunk: "doc.text.magnifyingglass"
        case .appCache: "square.stack.3d.up"
        case .developer: "hammer"
        case .duplicates: "doc.on.doc"
        case .largeFiles: "externaldrive"
        case .downloads: "arrow.down.circle"
        case .trash: "trash"
        case .uninstaller: "app.badge.checkmark"
        case .leftovers: "app.dashed"
        case .startup: "power"
        case .storage: "chart.pie"
        case .diskMap: "square.grid.3x3.square"
        case .monitor: "waveform.path.ecg"
        case .history: "clock.arrow.circlepath"
        case .general: "gearshape"
        case .scanSettings: "slider.horizontal.3"
        case .security: "lock.shield"
        case .automation: "calendar.badge.clock"
        case .notifications: "bell"
        case .about: "info.circle"
        }
    }

    var shortcut: KeyEquivalent? {
        switch self {
        case .dashboard: "1"
        case .smartScan: "2"
        case .storage: "3"
        case .duplicates: "4"
        case .uninstaller: "5"
        case .monitor: "6"
        case .history: "7"
        default: nil
        }
    }

    static var navigable: [SidebarItem] { allCases.filter { $0.shortcut != nil } }
}

struct RootView: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        @Bindable var model = model
        Group {
            if !model.settings.hasCompletedOnboarding {
                OnboardingView()
            } else {
                NavigationSplitView {
                    Sidebar()
                        .navigationSplitViewColumnWidth(min: Theme.Layout.sidebarMin, ideal: 230, max: 280)
                } detail: {
                    DetailView(item: model.selection ?? .dashboard)
                        .frame(minWidth: 560, maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
                        .background(Theme.Palette.canvas)
                }
            }
        }
        // Full Disk Access is changed in System Settings; re-check whenever the user comes back.
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            model.refreshPermissions()
        }
        .alert("AURORA couldn't start its engine", isPresented: .constant(model.engineError != nil)) {
            Button("Quit") { NSApplication.shared.terminate(nil) }
        } message: {
            Text(model.engineError ?? "")
        }
    }
}

struct Sidebar: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        @Bindable var model = model
        List(selection: $model.selection) {
            ForEach(SidebarSection.allCases, id: \.self) { section in
                Section(section.rawValue) {
                    ForEach(SidebarItem.allCases.filter { $0.section == section }, id: \.self) { item in
                        Label(item.title, systemImage: item.symbol)
                            .badge(model.badge(for: item))
                            .tag(item)
                    }
                }
            }
        }
        .listStyle(.sidebar)
        .safeAreaInset(edge: .top) { BrandMark().padding(.horizontal, Theme.Spacing.md).padding(.vertical, Theme.Spacing.xs) }
    }
}

struct BrandMark: View {
    var body: some View {
        HStack(spacing: Theme.Spacing.xs) {
            Circle()
                .strokeBorder(Theme.Palette.brandAngular, lineWidth: 3)
                .frame(width: 18, height: 18)
            Text("AURORA").font(.system(size: 13, weight: .semibold)).tracking(2.2)
            Spacer()
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("AURORA")
    }
}

struct DetailView: View {
    let item: SidebarItem
    @Environment(AppModel.self) private var model

    var body: some View {
        switch item {
        case .dashboard: DashboardView()
        case .smartScan: SmartScanView()
        case .systemJunk: ScanModuleView(model: model.systemJunk, descriptor: .systemJunk)
        case .appCache: ScanModuleView(model: model.appCache, descriptor: .appCache)
        case .developer: DeveloperCleanupView()
        case .duplicates: DuplicatesView()
        case .largeFiles: LargeFilesView()
        case .downloads: ScanModuleView(model: model.downloads, descriptor: .downloads)
        case .trash: TrashView()
        case .uninstaller: UninstallerView()
        case .leftovers: ScanModuleView(model: model.leftovers, descriptor: .leftovers)
        case .startup: StartupView()
        case .storage: StorageIntelligenceView()
        case .diskMap: DiskVisualizationView()
        case .monitor: SystemMonitorView()
        case .history: HistoryView()
        case .general: SettingsPage { GeneralSettings() }
        case .scanSettings: SettingsPage { ScanSettings() }
        case .security: SettingsPage { SecuritySettings() }
        case .automation: SettingsPage { AutomationSettings() }
        case .notifications: SettingsPage { NotificationSettings() }
        case .about: SettingsPage { AboutView() }
        }
    }
}
