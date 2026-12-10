import SwiftUI
import AuroraKit
import UserNotifications

/// Wraps a settings form for display in the main window.
struct SettingsPage<Content: View>: View {
    @ViewBuilder var content: Content

    var body: some View {
        content
            .formStyle(.grouped)
            .frame(maxWidth: Theme.Layout.readableWidth)
            .frame(maxWidth: .infinity)
    }
}

/// The Settings window (⌘,) uses the same pages.
struct SettingsWindow: View {
    var body: some View {
        TabView {
            GeneralSettings().tabItem { Label("General", systemImage: "gearshape") }
            ScanSettings().tabItem { Label("Scanning", systemImage: "slider.horizontal.3") }
            SecuritySettings().tabItem { Label("Security", systemImage: "lock.shield") }
            AutomationSettings().tabItem { Label("Automation", systemImage: "calendar.badge.clock") }
            NotificationSettings().tabItem { Label("Notifications", systemImage: "bell") }
        }
        .formStyle(.grouped)
    }
}

struct GeneralSettings: View {
    @Environment(AppModel.self) private var app
    @State private var loginItem = LoginItem.isEnabled
    @State private var loginError: String?

    var body: some View {
        Form {
            Section("Startup") {
                Toggle("Open AURORA when you log in", isOn: $loginItem)
                    .onChange(of: loginItem) { _, on in
                        do { try LoginItem.setEnabled(on) } catch { loginError = error.localizedDescription; loginItem = LoginItem.isEnabled }
                    }
                if LoginItem.requiresApproval {
                    Text("macOS needs your approval in System Settings › General › Login Items.").font(.caption).foregroundStyle(.secondary)
                }
                if let loginError { Text(loginError).font(.caption).foregroundStyle(Theme.Palette.protected) }
            }
            Section("Data") {
                LabeledContent("History database", value: EngineFactory.defaultDatabaseURL.path)
                Button("Reveal in Finder") { Finder.reveal(EngineFactory.defaultDatabaseURL.path) }
            }
            Section {
                Button("Show Welcome Again") { app.settings.hasCompletedOnboarding = false }
            }
        }
    }
}

struct ScanSettings: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        @Bindable var settings = app.settings
        Form {
            Section("Developer Cleanup") {
                Text(settings.developerRoots.isEmpty ? "Using default project folders (~/Developer, ~/Projects, ~/Code, ~/src …)." : "Searching these folders:")
                    .font(.caption).foregroundStyle(.secondary)
                ForEach(settings.developerRoots, id: \.self) { r in
                    HStack { Text(r).lineLimit(1).truncationMode(.middle); Spacer(); Button("Remove") { settings.developerRoots.removeAll { $0 == r } } }
                }
                Button("Add Project Folder…") {
                    settings.developerRoots.append(contentsOf: FolderAccess.chooseFolders(message: "Choose folders that contain your projects").map(\.path).filter { !settings.developerRoots.contains($0) })
                }
                Text("Changes apply the next time AURORA starts.").font(.caption).foregroundStyle(.tertiary)
            }
            Section("Duplicates") {
                Stepper("Ignore files smaller than \(settings.duplicateMinSizeKB) KB", value: $settings.duplicateMinSizeKB, in: 1...1_048_576, step: 256)
                Toggle("Include hidden files", isOn: $settings.duplicateIncludeHidden)
            }
            Section("Large files") {
                Stepper("Default minimum: \(settings.largeFileMinMB) MB", value: $settings.largeFileMinMB, in: 10...10_000, step: 50)
            }
            Section("Exclusions") {
                Text("Excluded folders are treated as protected: they are never offered for cleanup.").font(.caption).foregroundStyle(.secondary)
                ForEach(settings.exclusions, id: \.self) { e in
                    HStack {
                        Text(e).lineLimit(1).truncationMode(.middle)
                        Spacer()
                        Button("Remove") { app.updateExclusions(settings.exclusions.filter { $0 != e }) }
                    }
                }
                Button("Add Exclusion…") {
                    let added = FolderAccess.chooseFolders(message: "Choose folders AURORA should never clean").map(\.path)
                    app.updateExclusions(Array(Set(settings.exclusions + added)).sorted())
                }
            }
        }
    }
}

struct SecuritySettings: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        Form {
            Section("Permissions") {
                LabeledContent("Full Disk Access") {
                    HStack {
                        Text(app.fullDiskAccess == .granted ? "Granted" : app.fullDiskAccess == .notGranted ? "Not granted" : "Unknown")
                        Button("Open Settings") { Finder.openSettings(FullDiskAccess.settingsURL) }
                    }
                }
                Text("Grant or revoke it in System Settings › Privacy & Security › Full Disk Access. AURORA can't change it, and works without it — protected folders are just skipped and reported.")
                    .font(.caption).foregroundStyle(.secondary)
                if FolderAccess.isSandboxed {
                    LabeledContent("Home folder access") {
                        HStack {
                            Text(app.hasFolderAccess ? "Granted" : "Not granted")
                            Button(app.hasFolderAccess ? "Revoke" : "Grant…") {
                                if app.hasFolderAccess { FolderAccess.shared.revoke(); app.refreshPermissions() } else { app.requestFolderAccess() }
                            }
                        }
                    }
                }
                Button("Check Again") { app.refreshPermissions() }
            }
            Section("Safety rules") {
                Text("Every item is checked against these rules when it's found and again right before it moves. Protected locations can never be selected.")
                    .font(.caption).foregroundStyle(.secondary)
                ForEach(app.engine?.protectedLocations() ?? [], id: \.path) { p in
                    VStack(alignment: .leading, spacing: 2) {
                        Text(p.path.replacingOccurrences(of: EngineFactory.realHomeDirectory.path, with: "~")).font(Theme.Typography.mono)
                        Text(p.description).font(.caption).foregroundStyle(.secondary)
                    }
                }
            }
            Section("Privacy") {
                Text("AURORA works entirely on this Mac. It has no account, no analytics and no network features. File names, paths and contents never leave your Mac. Browser history and cookies are never read or removed; only browser caches are offered for cleanup.")
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
    }
}

struct AutomationSettings: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        @Bindable var s = app.settings
        Form {
            Section {
                Toggle("Pause all automation", isOn: $s.automationPaused)
                Text("Automation only scans and notifies. It never moves or deletes anything — cleaning always needs you. Schedules run while AURORA is open; macOS picks an efficient moment.")
                    .font(.caption).foregroundStyle(.secondary)
            }
            Section("Reports") {
                Toggle("Weekly Smart Scan", isOn: $s.weeklyScan)
                Toggle("Warn when storage is low", isOn: $s.lowStorageAlert)
                if s.lowStorageAlert {
                    Stepper("Below \(s.lowStorageThresholdGB) GB available", value: $s.lowStorageThresholdGB, in: 5...500, step: 5)
                }
                Toggle("Weekly developer storage report", isOn: $s.developerReport)
                Toggle("Monthly duplicate check", isOn: $s.duplicateReport)
                Toggle("Monthly storage summary", isOn: $s.monthlyReport)
            }
            .disabled(s.automationPaused)
            if !s.notificationsEnabled {
                Text("Turn on notifications to receive these reports.").font(.caption).foregroundStyle(Theme.Palette.review)
            }
        }
        .onChange(of: s.automationPaused) { app.configureAutomation() }
        .onChange(of: s.weeklyScan) { app.configureAutomation() }
        .onChange(of: s.lowStorageAlert) { app.configureAutomation() }
        .onChange(of: s.lowStorageThresholdGB) { app.configureAutomation() }
        .onChange(of: s.developerReport) { app.configureAutomation() }
        .onChange(of: s.duplicateReport) { app.configureAutomation() }
        .onChange(of: s.monthlyReport) { app.configureAutomation() }
    }
}

struct NotificationSettings: View {
    @Environment(AppModel.self) private var app
    @State private var status: UNAuthorizationStatus = .notDetermined

    var body: some View {
        @Bindable var s = app.settings
        Form {
            Section {
                Toggle("Allow AURORA notifications", isOn: $s.notificationsEnabled)
                    .onChange(of: s.notificationsEnabled) { _, on in
                        if on { Task { _ = await Notifier.requestAuthorization(); status = await Notifier.authorizationStatus() } }
                        app.configureAutomation()
                    }
                LabeledContent("macOS permission", value: statusText)
                if status == .denied {
                    Button("Open Notification Settings") { Finder.openSettings(URL(string: "x-apple.systempreferences:com.apple.Notifications-Settings.extension")!) }
                }
                Text("Notifications are local. They report findings from automation and never contain file contents.")
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
        .task { status = await Notifier.authorizationStatus() }
    }

    private var statusText: String {
        switch status {
        case .authorized, .provisional: "Allowed"
        case .denied: "Denied in System Settings"
        case .notDetermined: "Not requested"
        default: "Unknown"
        }
    }
}

struct AboutView: View {
    var body: some View {
        Form {
            Section {
                HStack(spacing: Theme.Spacing.md) {
                    AuroraRing(progress: 1, lineWidth: 6).frame(width: 48, height: 48)
                    VStack(alignment: .leading) {
                        Text("AURORA").font(.title2.weight(.semibold)).tracking(3)
                        Text("Your Mac. Perfectly Understood.").foregroundStyle(.secondary)
                    }
                }
                LabeledContent("Version", value: Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? AuroraKitInfo.version)
                LabeledContent("Distribution", value: FolderAccess.isSandboxed ? "Mac App Store (sandboxed)" : "Direct")
                LabeledContent("Engine", value: "Rust core via UniFFI, Swift \(swiftVersion)")
            }
            Section("Not included, on purpose") {
                Text("• Memory “cleaning” — macOS manages memory better than any cleaner.\n• Application updates — no reliable public way to check every app's updates.\n• Permanent deletion — everything goes through the Trash.\n• Browser history and cookie removal — sign-ins stay intact.\n• Image-similarity matching — only byte-identical duplicates are shown.")
                    .font(.caption).foregroundStyle(.secondary)
            }
        }
    }

    private var swiftVersion: String {
        #if swift(>=6.0)
        "6"
        #else
        "5"
        #endif
    }
}
