import SwiftUI
import AuroraKit

/// Static copy for a rule-based cleanup screen.
struct ModuleDescriptor {
    let title: String
    let subtitle: String
    let symbol: String
    let scanButton: String
    let emptyTitle: String
    let emptyDetail: String

    static let systemJunk = ModuleDescriptor(
        title: "System Junk", subtitle: "Logs, old temporary files and saved window state that apps recreate on their own.",
        symbol: "doc.text.magnifyingglass", scanButton: "Scan for System Junk",
        emptyTitle: "No system junk found", emptyDetail: "Logs and temporary files are already tidy.")
    static let appCache = ModuleDescriptor(
        title: "Application Cache", subtitle: "Data apps keep to speed themselves up. Safe caches are preselected; Apple-managed caches need review.",
        symbol: "square.stack.3d.up", scanButton: "Scan Caches",
        emptyTitle: "No caches found", emptyDetail: "There are no app caches in your Library.")
    static let downloads = ModuleDescriptor(
        title: "Downloads", subtitle: "Installers and archives that have sat in Downloads for weeks. Nothing here is preselected.",
        symbol: "arrow.down.circle", scanButton: "Scan Downloads",
        emptyTitle: "Downloads looks tidy", emptyDetail: "No old installers or archives were found.")
    static let leftovers = ModuleDescriptor(
        title: "Application Leftovers", subtitle: "Files left behind by apps that are no longer installed, matched by bundle identifier.",
        symbol: "app.dashed", scanButton: "Find Leftovers",
        emptyTitle: "No leftovers found", emptyDetail: "Every app data folder belongs to an installed app.")
    static let developer = ModuleDescriptor(
        title: "Developer Cleanup", subtitle: "Build products, package caches and project dependencies. Project folders are never preselected.",
        symbol: "hammer", scanButton: "Scan Developer Data",
        emptyTitle: "No developer data found", emptyDetail: "Add your project folders in Scan Settings if they live somewhere else.")
}

/// A complete screen for a `ScanModuleModel`.
struct ScanModuleView<Accessory: View>: View {
    @Bindable var model: ScanModuleModel
    let descriptor: ModuleDescriptor
    @ViewBuilder var accessory: Accessory
    @Environment(AppModel.self) private var app

    var body: some View {
        // The item detail is a plain SwiftUI side panel, not `.inspector`. Inside a
        // NavigationSplitView, `.inspector` adds a nested AppKit split view; inserting it
        // while scan progress re-renders the window sent AppKit's constraint pass into
        // an endless loop ("more Update Constraints in Window passes than there are
        // views"), which crashed the app when Smart Scan started.
        HStack(spacing: 0) {
            VStack(spacing: 0) {
                PageHeader(title: descriptor.title, subtitle: descriptor.subtitle) {
                    if model.phase == .results {
                        Button { model.start(engine: app.engine) } label: { Label("Rescan", systemImage: "arrow.clockwise") }
                            .disabled(model.isBusy)
                    }
                }
                accessory
                Divider()
                content
            }
            .frame(maxWidth: .infinity)
            if model.phase == .results, let item = model.focused {
                Divider()
                ItemInspector(item: item, explanation: app.engine?.explain(item: item)) { model.focused = nil }
                    .frame(width: Theme.Layout.inspectorWidth)
                    .background(Theme.Palette.surface)
            }
        }
        .sheet(isPresented: $model.showConfirmation) {
            CleanupConfirmation(items: model.selection.selectedItems, title: descriptor.title) {
                model.showConfirmation = false
                model.clean(engine: app.engine, trasher: app.trasher)
            }
        }
    }

    @ViewBuilder private var content: some View {
        switch model.phase {
        case .idle:
            ModuleIdleView(descriptor: descriptor) { model.start(engine: app.engine) }
        case .scanning:
            ScanProgressPanel(title: "Scanning…", snapshot: model.progress) { model.cancel() }
        case .cleaning:
            VStack(spacing: Theme.Spacing.md) {
                AuroraRing(progress: nil, lineWidth: 8).frame(width: 64, height: 64)
                Text("Moving items to the Trash…").font(Theme.Typography.sectionTitle)
                Text("Each item is checked again before it moves.").font(Theme.Typography.caption).foregroundStyle(.secondary)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        case .failed(let message):
            ContentUnavailableView {
                Label("Scan failed", systemImage: "exclamationmark.triangle")
            } description: {
                Text(message)
            } actions: {
                Button("Try Again") { model.start(engine: app.engine) }
            }
        case .results:
            ScanResultsList(model: model, descriptor: descriptor)
        }
    }
}

extension ScanModuleView where Accessory == EmptyView {
    init(model: ScanModuleModel, descriptor: ModuleDescriptor) {
        self.init(model: model, descriptor: descriptor) { EmptyView() }
    }
}

struct ModuleIdleView: View {
    let descriptor: ModuleDescriptor
    let start: () -> Void
    @Environment(AppModel.self) private var app

    var body: some View {
        VStack(spacing: Theme.Spacing.lg) {
            Image(systemName: descriptor.symbol)
                .font(.system(size: 44, weight: .light))
                .foregroundStyle(Theme.Palette.brandGradient)
            Text(descriptor.subtitle)
                .font(Theme.Typography.body).foregroundStyle(.secondary)
                .multilineTextAlignment(.center).frame(maxWidth: 420)
            Button(descriptor.scanButton, action: start)
                .buttonStyle(.brand)
                .keyboardShortcut(.defaultAction)
                .disabled(app.engine == nil)
            Text("Scanning only reads files. Nothing is changed until you review and confirm.")
                .font(Theme.Typography.caption).foregroundStyle(.tertiary)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .padding(Theme.Spacing.xl)
    }
}

/// Category chips, item list, and the action bar.
struct ScanResultsList: View {
    @Bindable var model: ScanModuleModel
    let descriptor: ModuleDescriptor

    var body: some View {
        VStack(spacing: 0) {
            if let cleanup = model.lastCleanup {
                CleanupSummaryBanner(report: cleanup) { model.dismissCleanupSummary() }
                    .padding(.horizontal, Theme.Spacing.page).padding(.top, Theme.Spacing.sm)
            }
            if let report = model.report, !report.inaccessibleLocations.isEmpty {
                PermissionGapNotice(paths: report.inaccessibleLocations)
                    .padding(.horizontal, Theme.Spacing.page).padding(.top, Theme.Spacing.sm)
            }
            if model.selection.items.isEmpty {
                ContentUnavailableView(descriptor.emptyTitle, systemImage: "checkmark.seal", description: Text(descriptor.emptyDetail))
            } else {
                CategoryChips(model: model)
                    .padding(.horizontal, Theme.Spacing.page).padding(.vertical, Theme.Spacing.sm)
                List(selection: Binding(get: { model.focused?.path }, set: { p in model.focused = model.selection.items.first { $0.path == p } })) {
                    ForEach(model.visibleItems) { item in
                        ScanItemRow(item: item, isSelected: model.selection.isSelected(item)) {
                            model.selection.toggle(item)
                        }
                        .tag(item.path)
                        .contextMenu {
                            Button("Reveal in Finder") { Finder.reveal(item.path) }
                            Button("Show Explanation") { model.focused = item }
                        }
                    }
                }
                .listStyle(.inset)
                .searchable(text: $model.searchText, placement: .toolbar, prompt: "Filter by name or app")
            }
            ActionBar(model: model)
        }
    }
}

struct CategoryChips: View {
    @Bindable var model: ScanModuleModel

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: Theme.Spacing.xs) {
                chip(nil, title: "All", bytes: model.selection.items.reduce(0) { $0 + $1.size.allocated })
                ForEach(model.report?.categories ?? [], id: \.category) { c in
                    chip(c.category, title: c.title, bytes: c.allocatedBytes)
                }
            }
        }
    }

    private func chip(_ category: ItemCategory?, title: String, bytes: UInt64) -> some View {
        let on = model.categoryFilter == category
        return Button {
            withAnimation(Theme.Motion.quick) { model.categoryFilter = category }
        } label: {
            HStack(spacing: 6) {
                if let category { Image(systemName: category.symbolName) }
                Text(title)
                Text(Formatting.bytes(bytes)).foregroundStyle(.secondary).monospacedDigit()
            }
            .font(Theme.Typography.label)
            .padding(.horizontal, 10).padding(.vertical, 5)
            .background(on ? Theme.Palette.blue.opacity(0.16) : Theme.Palette.track, in: Capsule())
            .overlay(Capsule().strokeBorder(on ? Theme.Palette.blue.opacity(0.5) : .clear))
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

struct ScanItemRow: View {
    let item: ScanItem
    let isSelected: Bool
    let toggle: () -> Void

    var body: some View {
        HStack(spacing: Theme.Spacing.sm) {
            Toggle("", isOn: Binding(get: { isSelected }, set: { _ in toggle() }))
                .toggleStyle(.checkbox)
                .labelsHidden()
                .disabled(!item.trashEligible)
                .accessibilityLabel(isSelected ? "Selected for cleanup" : "Not selected")
            Image(nsImage: Finder.icon(for: item.path)).resizable().frame(width: 22, height: 22).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    Text(item.name).font(Theme.Typography.body.weight(.medium)).lineLimit(1)
                    if !item.accessible {
                        Image(systemName: "eye.slash").foregroundStyle(.secondary).help("Some contents could not be read")
                    }
                }
                Text(item.explanation).font(Theme.Typography.caption).foregroundStyle(.secondary).lineLimit(1)
            }
            Spacer(minLength: Theme.Spacing.sm)
            RiskBadge(risk: item.risk, compact: true)
            Text(Formatting.bytes(item.size.allocated))
                .font(Theme.Typography.body.monospacedDigit())
                .frame(width: 80, alignment: .trailing)
        }
        .padding(.vertical, 3)
        .opacity(item.trashEligible ? 1 : 0.6)
        .accessibilityElement(children: .combine)
        .accessibilityAction(named: isSelected ? "Deselect" : "Select") { toggle() }
    }
}

struct ActionBar: View {
    @Bindable var model: ScanModuleModel

    var body: some View {
        HStack(spacing: Theme.Spacing.md) {
            VStack(alignment: .leading, spacing: 1) {
                Text("\(model.selection.selected.count) selected · \(Formatting.bytes(model.selection.selectedAllocatedBytes))")
                    .font(Theme.Typography.body.weight(.medium)).monospacedDigit()
                Text("Estimated. Space returns when the Trash is emptied.")
                    .font(Theme.Typography.caption).foregroundStyle(.secondary)
            }
            Spacer()
            Button("Deselect All") { model.selection.deselectAll() }
                .disabled(model.selection.selected.isEmpty)
            Button("Review & Move to Trash…") { model.showConfirmation = true }
                .buttonStyle(.brand)
                .disabled(model.selection.selected.isEmpty || model.isBusy)
        }
        .padding(.horizontal, Theme.Spacing.page)
        .padding(.vertical, Theme.Spacing.sm)
        .background(.bar)
        .overlay(alignment: .top) { Divider() }
    }
}

/// Explanation of a single item ("Why is this here? What happens if I remove it?").
struct ItemInspector: View {
    let item: ScanItem
    let explanation: ItemExplanation?
    let close: () -> Void

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Theme.Spacing.md) {
                HStack(alignment: .top) {
                    Image(nsImage: Finder.icon(for: item.path)).resizable().frame(width: 40, height: 40)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(item.name).font(Theme.Typography.sectionTitle).lineLimit(2)
                        Text(item.category.title).font(Theme.Typography.caption).foregroundStyle(.secondary)
                    }
                    Spacer()
                    Button(action: close) { Image(systemName: "xmark") }.buttonStyle(.borderless).accessibilityLabel("Close")
                }
                RiskBadge(risk: item.risk)
                Grid(alignment: .leading, horizontalSpacing: Theme.Spacing.sm, verticalSpacing: 6) {
                    row("On disk", Formatting.bytes(item.size.allocated))
                    row("Logical size", Formatting.bytes(item.size.logical))
                    row("Files", item.size.fileCount.formatted())
                    row("Modified", Formatting.relative(item.modifiedSecs))
                    if let owner = item.ownerApp { row("Belongs to", owner) }
                    row("Rule", item.ruleId)
                }
                .font(Theme.Typography.caption)
                if let e = explanation {
                    section("Why it's listed", e.whyListed)
                    section("Can it be regenerated?", e.regenerable)
                    section("If you remove it", e.ifRemoved)
                    section("Safest action", e.safestAction)
                } else {
                    section("Why it's listed", item.explanation)
                }
                Text(item.path).font(Theme.Typography.mono).foregroundStyle(.secondary).textSelection(.enabled)
                Button("Reveal in Finder") { Finder.reveal(item.path) }
            }
            .padding(Theme.Spacing.md)
        }
    }

    private func row(_ k: String, _ v: String) -> some View {
        GridRow {
            Text(k).foregroundStyle(.secondary)
            Text(v).monospacedDigit().textSelection(.enabled)
        }
    }

    private func section(_ title: String, _ text: String) -> some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(title).font(Theme.Typography.label)
            Text(text).font(Theme.Typography.body).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// Final review before anything moves.
struct CleanupConfirmation: View {
    let items: [ScanItem]
    let title: String
    let confirm: () -> Void
    @Environment(\.dismiss) private var dismiss

    private var total: UInt64 { items.reduce(0) { $0 + $1.size.allocated } }
    private var reviewCount: Int { items.filter { $0.risk != .green }.count }

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Spacing.md) {
            Text("Move \(items.count) item\(items.count == 1 ? "" : "s") to the Trash?").font(Theme.Typography.sectionTitle)
            Text("\(Formatting.bytes(total)) (estimated). Items go to the Trash, not straight to deletion: you can put them back from Cleanup History or Finder until you empty the Trash. Apps may rebuild caches the next time they run.")
                .font(Theme.Typography.body).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            if reviewCount > 0 {
                InlineNotice(kind: .warning, text: "\(reviewCount) item\(reviewCount == 1 ? " is" : "s are") marked “Review first” and may contain data that isn't rebuilt automatically. You selected \(reviewCount == 1 ? "it" : "them") yourself.")
            }
            List(items) { item in
                HStack {
                    RiskBadge(risk: item.risk, compact: true)
                    Text(item.path).font(Theme.Typography.mono).lineLimit(1).truncationMode(.middle)
                    Spacer()
                    Text(Formatting.bytes(item.size.allocated)).font(Theme.Typography.caption).monospacedDigit()
                }
            }
            .frame(minHeight: 160, maxHeight: 260)
            .listStyle(.bordered)
            Text("Each item is re-checked right before it moves. Anything that changed since the scan is skipped.")
                .font(Theme.Typography.caption).foregroundStyle(.secondary)
            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Move to Trash") { confirm() }.keyboardShortcut(.defaultAction)
            }
        }
        .padding(Theme.Spacing.lg)
        .frame(width: 560)
    }
}

/// Outcome of a cleanup, with the exact counts the engine reported.
struct CleanupSummaryBanner: View {
    let report: CleanupReport
    let dismiss: () -> Void
    @State private var showDetails = false

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Spacing.xs) {
            HStack {
                InlineNotice(
                    kind: report.failedCount > 0 ? .warning : .success,
                    text: summary,
                    actionTitle: report.skippedCount + report.failedCount > 0 ? (showDetails ? "Hide Details" : "Details") : nil,
                    action: { showDetails.toggle() }
                )
                Button(action: dismiss) { Image(systemName: "xmark") }.buttonStyle(.borderless).accessibilityLabel("Dismiss")
            }
            if showDetails {
                ForEach(Array(report.results.enumerated()), id: \.offset) { _, r in
                    switch r.outcome {
                    case .skipped(let reason):
                        Text("Skipped \(URL(fileURLWithPath: r.path).lastPathComponent): \(reason)").font(Theme.Typography.caption).foregroundStyle(.secondary)
                    case .failed(let error):
                        Text("Failed \(URL(fileURLWithPath: r.path).lastPathComponent): \(error)").font(Theme.Typography.caption).foregroundStyle(Theme.Palette.protected)
                    case .trashed:
                        EmptyView()
                    }
                }
            }
        }
    }

    private var summary: String {
        var s = "Moved \(report.trashedCount) item\(report.trashedCount == 1 ? "" : "s") (\(Formatting.bytes(report.movedAllocatedBytes))) to the Trash."
        if report.skippedCount > 0 { s += " \(report.skippedCount) skipped." }
        if report.failedCount > 0 { s += " \(report.failedCount) failed." }
        s += " Empty the Trash to reclaim the space."
        return s
    }
}

struct PermissionGapNotice: View {
    let paths: [String]
    @Environment(AppModel.self) private var app

    var body: some View {
        InlineNotice(
            kind: .info,
            text: "\(paths.count) location\(paths.count == 1 ? "" : "s") could not be read, so these results are incomplete. Full Disk Access lets AURORA see protected folders.",
            actionTitle: app.fullDiskAccess == .granted ? nil : "Open Settings",
            action: { Finder.openSettings(FullDiskAccess.settingsURL) }
        )
        .help(paths.prefix(10).joined(separator: "\n"))
    }
}
