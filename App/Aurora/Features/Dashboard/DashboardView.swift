import Charts
import SwiftUI
import AuroraKit

struct DashboardView: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        let d = app.dashboard
        ScrollView {
            VStack(alignment: .leading, spacing: Theme.Spacing.lg) {
                PageHeader(title: "Dashboard", subtitle: "Your Mac at a glance. Every figure comes from your system and AURORA's own scans.") {
                    Button { app.didChangeFiles() } label: { Label("Refresh", systemImage: "arrow.clockwise") }
                }
                .padding(.horizontal, -Theme.Spacing.page)

                // The hero describes the startup disk: only use an analysis that was not of another disk.
                StorageHero(volume: d.volume, analysis: app.storage.root.hasPrefix("/Volumes/") ? nil : app.storage.analysis)
                if !app.externalVolumes.isEmpty {
                    ExternalDrivesPanel(drives: app.externalVolumes)
                }

                Grid(horizontalSpacing: Theme.Spacing.md, verticalSpacing: Theme.Spacing.md) {
                    GridRow {
                        OpportunityPanel()
                        HealthPanel()
                    }
                    GridRow {
                        RecommendationsPanel()
                        RecentActivityPanel()
                    }
                }
            }
            .padding(.horizontal, Theme.Spacing.page)
            .padding(.bottom, Theme.Spacing.xl)
        }
        .onAppear { d.refresh(engine: app.engine) }
    }
}

struct StorageHero: View {
    let volume: VolumeCapacity?
    let analysis: StorageAnalysis?
    @Environment(AppModel.self) private var app

    var body: some View {
        Panel(padding: Theme.Spacing.lg) {
            if let v = volume {
                VStack(alignment: .leading, spacing: Theme.Spacing.md) {
                    HStack(alignment: .firstTextBaseline) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(v.name).font(Theme.Typography.label).foregroundStyle(.secondary)
                            Text(Formatting.bytes(v.available)).font(Theme.Typography.heroFigure)
                            Text("available of \(Formatting.bytes(v.total))").font(Theme.Typography.body).foregroundStyle(.secondary)
                        }
                        Spacer()
                        Button("Smart Scan") {
                            app.selection = .smartScan
                            app.smartScan.start(engine: app.engine)
                        }
                        .buttonStyle(.brand)
                        .controlSize(.large)
                        .disabled(app.engine == nil || app.smartScan.isBusy)
                    }
                    CapacityBar(segments: segments(v), total: Double(v.total), height: 14)
                    HStack(spacing: Theme.Spacing.md) {
                        ForEach(segments(v)) { s in LegendDot(color: s.color, label: s.label, value: Formatting.bytes(UInt64(max(0, s.value)))) }
                        LegendDot(color: Theme.Palette.track, label: "Available", value: Formatting.bytes(v.available))
                    }
                    if analysis == nil {
                        Text("Run Storage Intelligence to break “Used” down by file type. Purgeable space (\(Formatting.bytes(v.purgeable))) is included in Available, as in Finder.")
                            .font(Theme.Typography.caption).foregroundStyle(.secondary)
                    }
                }
            } else {
                ContentUnavailableView("Storage information unavailable", systemImage: "externaldrive.badge.questionmark")
            }
        }
    }

    /// With an analysis of the home folder, "Used" is split into file kinds plus
    /// "Other (system, apps outside home)". Otherwise a single "Used" segment.
    private func segments(_ v: VolumeCapacity) -> [CapacityBar.Segment] {
        guard let a = analysis else {
            return [.init(label: "Used", value: Double(v.used), color: Theme.Palette.blue)]
        }
        let kinds = a.kinds().filter { $0.allocatedBytes > 0 }.sorted { $0.allocatedBytes > $1.allocatedBytes }
        var segs = kinds.prefix(5).enumerated().map { i, k in
            CapacityBar.Segment(label: k.label, value: Double(k.allocatedBytes), color: Theme.Palette.series[i % Theme.Palette.series.count])
        }
        let counted = segs.reduce(0) { $0 + $1.value }
        segs.append(.init(label: "Other", value: max(0, Double(v.used) - counted), color: Theme.Palette.series[6]))
        return segs
    }
}

/// Capacity of each local disk besides the startup disk, with a shortcut to map it.
struct ExternalDrivesPanel: View {
    let drives: [VolumeInfo]
    @Environment(AppModel.self) private var app

    var body: some View {
        Panel {
            VStack(alignment: .leading, spacing: Theme.Spacing.md) {
                SectionTitle(text: "External drives", detail: "\(drives.count) connected")
                ForEach(drives, id: \.mountPoint) { v in
                    let used = v.total - min(v.total, v.available)
                    HStack(spacing: Theme.Spacing.md) {
                        Image(systemName: v.removable ? "externaldrive.fill" : "internaldrive.fill")
                            .font(.title2).foregroundStyle(.secondary).frame(width: 28)
                        VStack(alignment: .leading, spacing: 4) {
                            HStack {
                                Text(v.name).font(Theme.Typography.body.weight(.semibold))
                                if v.readOnly {
                                    Text("Read-only").font(Theme.Typography.caption).foregroundStyle(.secondary)
                                }
                                Spacer()
                                Text("\(Formatting.bytes(v.available)) available of \(Formatting.bytes(v.total))")
                                    .font(Theme.Typography.caption).foregroundStyle(.secondary).monospacedDigit()
                            }
                            CapacityBar(segments: [.init(label: "Used", value: Double(used), color: Theme.Palette.violet)],
                                        total: Double(max(v.total, 1)), height: 8)
                        }
                        Button("Analyze") {
                            app.selection = .storage
                            app.storage.analyze(engine: app.engine, root: v.mountPoint)
                        }
                        .disabled(app.storage.phase == .scanning)
                    }
                    .accessibilityElement(children: .combine)
                }
                Text("Items on external drives are never preselected. Anything moved to the Trash from a drive stays on that drive until the Trash is emptied.")
                    .font(Theme.Typography.caption).foregroundStyle(.secondary)
            }
        }
    }
}

struct OpportunityPanel: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        let d = app.dashboard
        Panel {
            VStack(alignment: .leading, spacing: Theme.Spacing.md) {
                SectionTitle(text: "Cleanup opportunities", detail: d.lastScan.map { "Last scan " + Formatting.relative($0.at) } ?? "No scan yet")
                HStack(alignment: .top, spacing: Theme.Spacing.lg) {
                    StatBlock(title: "Estimated reclaimable",
                              value: app.smartScan.report.map { Formatting.bytes($0.estimatedReclaimableBytes) } ?? "—",
                              caption: "Preselected safe items in the last Smart Scan",
                              tint: Theme.Palette.safe)
                    StatBlock(title: "Moved to Trash by AURORA",
                              value: Formatting.bytes(d.lifetimeTrashed),
                              caption: "Confirmed moves, all time (restored items excluded)")
                }
                HStack(alignment: .top, spacing: Theme.Spacing.lg) {
                    StatBlock(title: "Large files", value: app.largeFiles.report.map { "\($0.files.count)" } ?? "—", caption: app.largeFiles.report.map { Formatting.bytes($0.totalAllocatedBytes) })
                    StatBlock(title: "Duplicate groups", value: app.duplicates.report.map { "\($0.groups.count)" } ?? "—", caption: app.duplicates.report.map { Formatting.bytes($0.reclaimableBytes) + " extra" })
                    StatBlock(title: "Applications", value: d.appCount.map { "\($0)" } ?? "—")
                    StatBlock(title: "In Trash", value: d.trash.map { Formatting.bytes($0.size.allocated) } ?? "—", caption: d.trash.map { "\($0.itemCount) items" })
                }
            }
        }
    }
}

struct HealthPanel: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        let d = app.dashboard
        Panel {
            VStack(alignment: .leading, spacing: Theme.Spacing.md) {
                SectionTitle(text: "System health")
                if let s = d.snapshot {
                    HStack(alignment: .top, spacing: Theme.Spacing.lg) {
                        StatBlock(title: "CPU", value: "\(Int(s.cpuPercent.rounded()))%", caption: String(format: "Load %.2f", s.load1))
                        StatBlock(title: "Memory", value: Formatting.bytes(s.memoryUsed), caption: "of \(Formatting.bytes(s.memoryTotal))")
                        StatBlock(title: "Pressure", value: pressure(s.memoryPressureLevel), tint: pressureTint(s.memoryPressureLevel))
                    }
                } else {
                    ProgressView().controlSize(.small)
                }
                HStack(alignment: .top, spacing: Theme.Spacing.lg) {
                    StatBlock(title: "Thermal", value: ThermalStatus.title(d.thermal))
                    if let b = d.battery {
                        StatBlock(title: "Battery", value: "\(b.chargePercent)%", caption: [b.isCharging ? "Charging" : nil, b.cycleCount.map { "\($0) cycles" }].compactMap { $0 }.joined(separator: " · "))
                    } else {
                        StatBlock(title: "Battery", value: "—", caption: "No battery")
                    }
                }
                Button("Open System Monitor") { app.selection = .monitor }.buttonStyle(.link)
            }
        }
    }

    private func pressure(_ l: UInt32?) -> String {
        switch l { case 1: "Normal"; case 2: "Warning"; case 4: "Critical"; default: "—" }
    }

    private func pressureTint(_ l: UInt32?) -> Color {
        switch l { case 2: Theme.Palette.review; case 4: Theme.Palette.protected; default: .primary }
    }
}

struct RecommendationsPanel: View {
    @Environment(AppModel.self) private var app

    private struct Rec: Identifiable {
        let id: String
        let symbol: String
        let title: String
        let detail: String
        let target: SidebarItem
    }

    private var recs: [Rec] {
        var r: [Rec] = []
        if app.fullDiskAccess == .notGranted {
            r.append(.init(id: "fda", symbol: "lock.open", title: "Allow a complete scan", detail: "Grant Full Disk Access so protected folders are included.", target: .security))
        }
        if app.smartScan.report == nil {
            r.append(.init(id: "scan", symbol: "sparkle.magnifyingglass", title: "Run a Smart Scan", detail: "Find caches and logs that are safe to clean.", target: .smartScan))
        } else if let est = app.smartScan.report?.estimatedReclaimableBytes, est > 0 {
            r.append(.init(id: "clean", symbol: "checkmark.shield", title: "Review \(Formatting.bytes(est)) of safe items", detail: "Preselected caches and logs from your last scan.", target: .smartScan))
        }
        if let v = app.dashboard.volume, v.usedFraction > 0.85 {
            r.append(.init(id: "space", symbol: "chart.pie", title: "Find what's using space", detail: "Your disk is \(Int(v.usedFraction * 100))% full. Storage Intelligence shows the largest folders.", target: .storage))
        }
        if let t = app.dashboard.trash, t.size.allocated > 1_000_000_000 {
            r.append(.init(id: "trash", symbol: "trash", title: "The Trash holds \(Formatting.bytes(t.size.allocated))", detail: "That space isn't free until the Trash is emptied.", target: .trash))
        }
        if app.duplicates.report == nil {
            r.append(.init(id: "dupes", symbol: "doc.on.doc", title: "Look for duplicates", detail: "Identical files in Documents, Downloads and Pictures.", target: .duplicates))
        }
        return Array(r.prefix(4))
    }

    var body: some View {
        Panel {
            VStack(alignment: .leading, spacing: Theme.Spacing.sm) {
                SectionTitle(text: "Recommended")
                if recs.isEmpty {
                    Text("Nothing needs attention right now.").font(Theme.Typography.body).foregroundStyle(.secondary)
                }
                ForEach(recs) { rec in
                    Button { app.selection = rec.target } label: {
                        HStack(spacing: Theme.Spacing.sm) {
                            Image(systemName: rec.symbol).frame(width: 22).foregroundStyle(Theme.Palette.violet)
                            VStack(alignment: .leading, spacing: 1) {
                                Text(rec.title).font(Theme.Typography.body.weight(.medium))
                                Text(rec.detail).font(Theme.Typography.caption).foregroundStyle(.secondary)
                            }
                            Spacer()
                            Image(systemName: "chevron.right").foregroundStyle(.tertiary)
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
        }
    }
}

struct RecentActivityPanel: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        Panel {
            VStack(alignment: .leading, spacing: Theme.Spacing.sm) {
                SectionTitle(text: "Recent cleanup activity")
                if app.dashboard.recent.isEmpty {
                    Text("No cleanups yet. Everything AURORA moves is recorded here and can be restored from History.")
                        .font(Theme.Typography.body).foregroundStyle(.secondary)
                }
                ForEach(app.dashboard.recent) { t in
                    HStack {
                        VStack(alignment: .leading, spacing: 1) {
                            Text(t.title).font(Theme.Typography.body.weight(.medium))
                            Text("\(Formatting.relative(t.startedAt)) · \(t.trashedCount) moved\(t.restoredCount > 0 ? " · \(t.restoredCount) restored" : "")")
                                .font(Theme.Typography.caption).foregroundStyle(.secondary)
                        }
                        Spacer()
                        Text(Formatting.bytes(t.allocatedBytes)).font(Theme.Typography.body.monospacedDigit())
                    }
                }
                if !app.dashboard.recent.isEmpty {
                    Button("Open History") { app.selection = .history }.buttonStyle(.link)
                }
            }
        }
    }
}
