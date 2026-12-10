import Charts
import SwiftUI
import AuroraKit

struct StorageIntelligenceView: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        let model = app.storage
        VStack(spacing: 0) {
            PageHeader(title: "Storage Intelligence", subtitle: "What is using space, where, and since when. Sizes are space allocated on disk; hard-linked files are counted once.") {
                Menu {
                    Button("Home Folder") { model.analyze(engine: app.engine, root: EngineFactory.realHomeDirectory.path) }
                    if !FolderAccess.isSandboxed {
                        Button("Entire Data Volume") { model.analyze(engine: app.engine, root: StorageModel.dataVolumeRoot) }
                    }
                    if !app.externalVolumes.isEmpty {
                        Section("External Drives") {
                            ForEach(app.externalVolumes, id: \.mountPoint) { v in
                                Button("\(v.name) (\(Formatting.bytes(v.total - min(v.total, v.available))) used)") {
                                    model.analyze(engine: app.engine, root: v.mountPoint)
                                }
                            }
                        }
                    }
                    Button("Choose Folder…") {
                        if let url = FolderAccess.chooseFolders(message: "Choose a folder to analyze").first {
                            model.analyze(engine: app.engine, root: url.path)
                        }
                    }
                } label: {
                    Label(model.analysis == nil ? "Analyze" : "Analyze Again", systemImage: "chart.pie")
                }
                .disabled(model.phase == .scanning)
                .fixedSize()
            }
            Divider()
            switch model.phase {
            case .idle:
                VStack(spacing: Theme.Spacing.lg) {
                    Image(systemName: "chart.pie").font(.system(size: 44, weight: .light)).foregroundStyle(Theme.Palette.brandGradient)
                    Text("Map your home folder to see the largest folders and files, what types of files use the most space, and how old they are.")
                        .font(Theme.Typography.body).foregroundStyle(.secondary).multilineTextAlignment(.center).frame(maxWidth: 440)
                    Button("Analyze Home Folder") { model.analyze(engine: app.engine) }.buttonStyle(.brand).keyboardShortcut(.defaultAction)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            case .scanning:
                ScanProgressPanel(title: "Mapping \(URL(fileURLWithPath: model.root).lastPathComponent)…", snapshot: model.progress) { model.cancel() }
            case .failed(let m):
                ContentUnavailableView("Analysis failed", systemImage: "exclamationmark.triangle", description: Text(m))
            case .ready:
                if let a = model.analysis { StorageReport(model: model, analysis: a) }
            }
        }
    }
}

struct StorageReport: View {
    @Bindable var model: StorageModel
    let analysis: StorageAnalysis

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Theme.Spacing.lg) {
                let root = analysis.root()
                HStack(alignment: .top, spacing: Theme.Spacing.lg) {
                    StatBlock(title: "Analyzed", value: Formatting.bytes(root.size.allocated), caption: root.path)
                    StatBlock(title: "Files", value: root.size.fileCount.formatted(), caption: "\(root.size.dirCount.formatted()) folders")
                    StatBlock(title: "Logical size", value: Formatting.bytes(root.size.logical), caption: "Sum of file lengths; can differ from space on disk")
                    StatBlock(title: "Duration", value: String(format: "%.1f s", Double(analysis.durationMs()) / 1000))
                }
                if !analysis.inaccessible().isEmpty {
                    PermissionGapNotice(paths: analysis.inaccessible())
                }
                FolderBrowser(model: model, analysis: analysis)
                HStack(alignment: .top, spacing: Theme.Spacing.md) {
                    KindChart(buckets: analysis.kinds())
                    AgeChart(buckets: analysis.ages())
                }
                HStack(alignment: .top, spacing: Theme.Spacing.md) {
                    Panel {
                        VStack(alignment: .leading, spacing: Theme.Spacing.xs) {
                            SectionTitle(text: "Largest folders", detail: "No folder appears inside another")
                            ForEach(analysis.largestDirectories(limit: 10)) { n in
                                HStack {
                                    Image(nsImage: Finder.icon(for: n.path)).resizable().frame(width: 16, height: 16)
                                    Button(n.name) { model.open(n.id) }.buttonStyle(.link).lineLimit(1)
                                    Spacer()
                                    Text(Formatting.bytes(n.size.allocated)).font(Theme.Typography.caption.monospacedDigit())
                                }
                                .help(n.path)
                            }
                        }
                    }
                    Panel {
                        VStack(alignment: .leading, spacing: Theme.Spacing.xs) {
                            SectionTitle(text: "Largest files")
                            ForEach(analysis.largestFiles(limit: 10), id: \.path) { f in
                                HStack {
                                    FileThumbnail(path: f.path, size: 16)
                                    Text(URL(fileURLWithPath: f.path).lastPathComponent).lineLimit(1)
                                    Spacer()
                                    Text(Formatting.bytes(f.allocatedBytes)).font(Theme.Typography.caption.monospacedDigit())
                                }
                                .font(Theme.Typography.body)
                                .contextMenu { Button("Reveal in Finder") { Finder.reveal(f.path) } }
                                .help(f.path)
                            }
                        }
                    }
                }
            }
            .padding(Theme.Spacing.page)
        }
    }
}

/// Drill-down folder list with proportional bars, breadcrumbs and search.
struct FolderBrowser: View {
    @Bindable var model: StorageModel
    let analysis: StorageAnalysis

    var body: some View {
        Panel {
            VStack(alignment: .leading, spacing: Theme.Spacing.sm) {
                HStack {
                    Button { model.up() } label: { Image(systemName: "chevron.left") }
                        .disabled(model.path.count <= 1).accessibilityLabel("Up one level")
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 4) {
                            ForEach(Array(model.path.enumerated()), id: \.offset) { i, id in
                                if i > 0 { Image(systemName: "chevron.compact.right").foregroundStyle(.tertiary) }
                                Button(i == 0 ? URL(fileURLWithPath: analysis.root().path).lastPathComponent : (analysis.node(id: id)?.name ?? "")) {
                                    model.path = Array(model.path.prefix(i + 1))
                                }
                                .buttonStyle(.plain).font(Theme.Typography.body.weight(i == model.path.count - 1 ? .semibold : .regular))
                            }
                        }
                    }
                    TextField("Search folders", text: $model.search).textFieldStyle(.roundedBorder).frame(width: 200)
                }
                let rows: [AnalysisNode] = model.search.isEmpty
                    ? analysis.children(id: model.path.last ?? 0, limit: 40)
                    : analysis.search(query: model.search, limit: 40)
                let parentSize = Double(model.current?.size.allocated ?? 1)
                if rows.isEmpty {
                    Text(model.search.isEmpty ? "No subfolders." : "No folders match “\(model.search)”.").font(Theme.Typography.body).foregroundStyle(.secondary)
                }
                ForEach(rows) { n in
                    HStack(spacing: Theme.Spacing.sm) {
                        Image(nsImage: Finder.icon(for: n.path)).resizable().frame(width: 18, height: 18)
                        Text(n.name).lineLimit(1).frame(width: 220, alignment: .leading)
                        GeometryReader { g in
                            RoundedRectangle(cornerRadius: 3)
                                .fill(Theme.Palette.brandGradient)
                                .frame(width: max(2, g.size.width * CGFloat(Double(n.size.allocated) / max(parentSize, 1))))
                        }
                        .frame(height: 8)
                        Text(Formatting.bytes(n.size.allocated)).font(Theme.Typography.caption.monospacedDigit()).frame(width: 76, alignment: .trailing)
                        Text(Formatting.relative(n.newestModifiedSecs)).font(Theme.Typography.caption).foregroundStyle(.secondary).frame(width: 100, alignment: .trailing)
                    }
                    .contentShape(Rectangle())
                    .onTapGesture(count: 2) { model.open(n.id) }
                    .contextMenu {
                        if n.childCount > 0 { Button("Open") { model.open(n.id) } }
                        Button("Reveal in Finder") { Finder.reveal(n.path) }
                    }
                    .help("\(n.path)\nDouble-click to open")
                    .accessibilityElement(children: .combine)
                    .accessibilityAction(named: "Open") { model.open(n.id) }
                }
                if let cur = model.current, model.search.isEmpty {
                    let own = analysis.ownFilesSize(id: cur.id)
                    if own.allocated > 0 {
                        Text("Files directly in this folder: \(Formatting.bytes(own.allocated)) in \(own.fileCount.formatted()) files")
                            .font(Theme.Typography.caption).foregroundStyle(.secondary)
                    }
                }
            }
        }
    }
}

struct KindChart: View {
    let buckets: [Bucket]

    var body: some View {
        let data = buckets.filter { $0.allocatedBytes > 0 }.sorted { $0.allocatedBytes > $1.allocatedBytes }
        Panel {
            VStack(alignment: .leading, spacing: Theme.Spacing.sm) {
                SectionTitle(text: "By file type")
                Chart(Array(data.enumerated()), id: \.element.label) { i, b in
                    SectorMark(angle: .value("Size", Double(b.allocatedBytes)), innerRadius: .ratio(0.62), angularInset: 1.5)
                        .foregroundStyle(Theme.Palette.series[i % Theme.Palette.series.count])
                        .accessibilityLabel(b.label)
                        .accessibilityValue(Formatting.bytes(b.allocatedBytes))
                }
                .frame(height: 170)
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(Array(data.enumerated()), id: \.element.label) { i, b in
                        LegendDot(color: Theme.Palette.series[i % Theme.Palette.series.count], label: b.label, value: "\(Formatting.bytes(b.allocatedBytes)) · \(b.fileCount.formatted()) files")
                    }
                }
            }
        }
    }
}

struct AgeChart: View {
    let buckets: [Bucket]

    var body: some View {
        Panel {
            VStack(alignment: .leading, spacing: Theme.Spacing.sm) {
                SectionTitle(text: "By last modification")
                Chart(buckets, id: \.label) { b in
                    BarMark(x: .value("Age", b.label), y: .value("Size", Double(b.allocatedBytes)))
                        .foregroundStyle(Theme.Palette.violet.gradient)
                        .cornerRadius(4)
                        .annotation(position: .top) {
                            Text(Formatting.bytes(b.allocatedBytes)).font(.system(size: 9)).foregroundStyle(.secondary)
                        }
                }
                .chartYAxis(.hidden)
                .frame(height: 200)
                Text("Old data isn't automatically unneeded; it shows where to look first.").font(Theme.Typography.caption).foregroundStyle(.secondary)
            }
        }
    }
}
