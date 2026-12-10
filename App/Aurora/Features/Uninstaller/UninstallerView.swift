import SwiftUI
import AuroraKit

@MainActor
@Observable
final class UninstallerModel {
    enum SortOrder: String, CaseIterable, Identifiable {
        case name = "Name", size = "Size", lastUsed = "Last Used"
        var id: String { rawValue }
    }

    private(set) var apps: [AppInfo] = []
    private(set) var loading = false
    private(set) var lastUsed: [String: Date] = [:]
    var search = ""
    var sort: SortOrder = .size
    var showAppleApps = false
    var focused: String?
    private(set) var preview: [ScanItem] = []
    private(set) var previewLoading = false
    var selection = CleanupSelection(items: [])
    var showConfirmation = false
    var lastCleanup: CleanupReport?
    var message: String?
    @ObservationIgnored var onCleanupFinished: (() -> Void)?

    var visibleApps: [AppInfo] {
        var v = apps.filter { (showAppleApps || !$0.isApple) && (search.isEmpty || $0.name.localizedCaseInsensitiveContains(search) || $0.bundleId.localizedCaseInsensitiveContains(search)) }
        switch sort {
        case .name: v.sort { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
        case .size: v.sort { $0.size.allocated > $1.size.allocated }
        case .lastUsed: v.sort { (lastUsed[$0.path] ?? .distantPast) < (lastUsed[$1.path] ?? .distantPast) }
        }
        return v
    }

    var focusedApp: AppInfo? { apps.first { $0.path == focused } }

    func load(engine: AuroraEngine?) {
        guard let engine, !loading else { return }
        loading = true
        Task {
            let list = (try? await BackgroundOperation().run(qos: .utility) { engine.listApplications(withSizes: true, cancel: $0.cancel) }) ?? []
            apps = list
            var used: [String: Date] = [:]
            for a in list { used[a.path] = RunningApps.lastUsed(path: a.path) }
            lastUsed = used
            loading = false
        }
    }

    func loadPreview(engine: AuroraEngine?) {
        guard let engine, let app = focusedApp else { preview = []; return }
        previewLoading = true
        lastCleanup = nil
        Task {
            let items = (try? await BackgroundOperation().run { engine.uninstallPreview(app: app, cancel: $0.cancel) }) ?? []
            guard focused == app.path else { return }
            preview = items
            // Uninstall preselects the app and validated leftovers; unverified name matches stay unselected.
            var sel = CleanupSelection(items: items)
            for it in items where it.trashEligible && it.category == .applicationBundle { sel.set(it, selected: true) }
            for it in items where it.trashEligible && it.risk == .yellow && !it.explanation.hasPrefix("Unverified") && it.category == .applicationLeftover {
                sel.set(it, selected: true)
            }
            selection = sel
            previewLoading = false
        }
    }

    func uninstall(engine: AuroraEngine?, trasher: Trasher) {
        guard let engine, let app = focusedApp else { return }
        if RunningApps.running(bundleID: app.bundleId) != nil {
            message = "\(app.name) is running. Quit it first, then uninstall."
            return
        }
        let requests = selection.requests()
        Task {
            do {
                let r = try await BackgroundOperation().run {
                    try engine.executeCleanup(kind: "uninstall", title: "Uninstall \(app.name)", requests: requests, trasher: trasher, cancel: $0.cancel)
                }
                lastCleanup = r
                var moved = Set<String>()
                for res in r.results { if case .trashed = res.outcome { moved.insert(res.path) } }
                selection.remove(paths: moved)
                preview.removeAll { moved.contains($0.path) }
                if moved.contains(app.path) { apps.removeAll { $0.path == app.path } }
                onCleanupFinished?()
            } catch {
                message = error.localizedDescription
            }
        }
    }
}

struct UninstallerView: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        @Bindable var model = app.uninstaller
        VStack(spacing: 0) {
            PageHeader(title: "App Uninstaller", subtitle: "Remove an app together with the files it created. Related files are matched by bundle identifier, never by similar names.") {
                Button { model.load(engine: app.engine) } label: { Label("Reload", systemImage: "arrow.clockwise") }.disabled(model.loading)
            }
            Divider()
            HSplitView {
                VStack(spacing: 0) {
                    HStack {
                        TextField("Search apps", text: $model.search).textFieldStyle(.roundedBorder)
                        Picker("Sort", selection: $model.sort) { ForEach(UninstallerModel.SortOrder.allCases) { Text($0.rawValue).tag($0) } }
                            .labelsHidden().frame(width: 110)
                    }
                    .padding(Theme.Spacing.sm)
                    Toggle("Show Apple apps (can't be removed)", isOn: $model.showAppleApps).toggleStyle(.checkbox)
                        .font(Theme.Typography.caption).padding(.horizontal, Theme.Spacing.sm)
                    if model.loading && model.apps.isEmpty {
                        ProgressView("Finding applications…").frame(maxHeight: .infinity)
                    } else {
                        List(selection: $model.focused) {
                            ForEach(model.visibleApps) { a in
                                HStack(spacing: Theme.Spacing.sm) {
                                    Image(nsImage: Finder.icon(for: a.path)).resizable().frame(width: 28, height: 28)
                                    VStack(alignment: .leading, spacing: 1) {
                                        Text(a.name).lineLimit(1)
                                        Text(model.lastUsed[a.path].map { "Used " + $0.formatted(.relative(presentation: .named)) } ?? (a.version.isEmpty ? a.bundleId : "Version \(a.version)"))
                                            .font(Theme.Typography.caption).foregroundStyle(.secondary).lineLimit(1)
                                    }
                                    Spacer()
                                    if a.protected { Image(systemName: "lock.fill").foregroundStyle(.tertiary).help("Part of macOS") }
                                    Text(Formatting.bytes(a.size.allocated)).font(Theme.Typography.caption.monospacedDigit()).foregroundStyle(.secondary)
                                }
                                .tag(a.path)
                            }
                        }
                    }
                }
                .frame(minWidth: 300, idealWidth: 340, maxHeight: .infinity)
                UninstallDetail(model: model)
                    .frame(minWidth: 420, maxHeight: .infinity)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .onAppear { if model.apps.isEmpty { model.load(engine: app.engine) } }
        .onChange(of: model.focused) { model.loadPreview(engine: app.engine) }
        .sheet(isPresented: $model.showConfirmation) {
            CleanupConfirmation(items: model.selection.selectedItems, title: "Uninstall") {
                model.showConfirmation = false
                model.uninstall(engine: app.engine, trasher: app.trasher)
            }
        }
        .alert("Can't uninstall yet", isPresented: Binding(get: { model.message != nil }, set: { if !$0 { model.message = nil } })) {
            if let a = model.focusedApp, RunningApps.running(bundleID: a.bundleId) != nil {
                Button("Quit \(a.name)") { _ = RunningApps.requestQuit(bundleID: a.bundleId) }
            }
            Button("OK", role: .cancel) {}
        } message: {
            Text(model.message ?? "")
        }
    }
}

struct UninstallDetail: View {
    @Bindable var model: UninstallerModel

    var body: some View {
        if let a = model.focusedApp {
            VStack(spacing: 0) {
                HStack(spacing: Theme.Spacing.md) {
                    Image(nsImage: Finder.icon(for: a.path)).resizable().frame(width: 56, height: 56)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(a.name).font(Theme.Typography.sectionTitle)
                        Text("\(a.bundleId)\(a.version.isEmpty ? "" : " · \(a.version)")").font(Theme.Typography.caption).foregroundStyle(.secondary).textSelection(.enabled)
                        Text(a.path).font(Theme.Typography.mono).foregroundStyle(.tertiary).lineLimit(1).truncationMode(.middle)
                    }
                    Spacer()
                }
                .padding(Theme.Spacing.md)
                if let c = model.lastCleanup {
                    CleanupSummaryBanner(report: c) { model.lastCleanup = nil }.padding(.horizontal, Theme.Spacing.md)
                }
                if a.protected {
                    InlineNotice(kind: .info, text: "Apple apps are part of macOS and can't be removed.").padding(Theme.Spacing.md)
                    Spacer()
                } else if model.previewLoading {
                    ProgressView("Finding related files…").frame(maxHeight: .infinity)
                } else {
                    List {
                        ForEach(model.preview) { item in
                            ScanItemRow(item: item, isSelected: model.selection.isSelected(item)) { model.selection.toggle(item) }
                                .contextMenu { Button("Reveal in Finder") { Finder.reveal(item.path) } }
                                .help(item.explanation)
                        }
                    }
                    .listStyle(.inset)
                    HStack {
                        VStack(alignment: .leading, spacing: 1) {
                            Text("\(model.selection.selected.count) of \(model.preview.count) items · \(Formatting.bytes(model.selection.selectedAllocatedBytes))").monospacedDigit()
                            Text("Settings and app data are selected because they were matched by bundle identifier. Unselect anything you want to keep.")
                                .font(Theme.Typography.caption).foregroundStyle(.secondary)
                        }
                        Spacer()
                        Button("Uninstall…") { model.showConfirmation = true }
                            .buttonStyle(.brand).disabled(model.selection.selected.isEmpty)
                    }
                    .padding(Theme.Spacing.md).background(.bar)
                }
            }
        } else {
            ContentUnavailableView("Select an app", systemImage: "app.badge.checkmark", description: Text("You'll see the app and every file it left in your Library before anything is removed."))
        }
    }
}
