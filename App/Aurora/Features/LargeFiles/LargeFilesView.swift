import SwiftUI
import AuroraKit

@MainActor
@Observable
final class LargeFilesModel {
    enum SizeFilter: UInt64, CaseIterable, Identifiable {
        case mb100 = 100_000_000, mb500 = 500_000_000, gb1 = 1_000_000_000
        var id: UInt64 { rawValue }
        var title: String { "Larger than " + Formatting.bytes(rawValue) }
    }

    enum AgeFilter: UInt32, CaseIterable, Identifiable {
        case any = 0, days30 = 30, days90 = 90, year = 365
        var id: UInt32 { rawValue }
        var title: String {
            switch self {
            case .any: "Any age"
            case .days30: "Not modified for 30 days"
            case .days90: "Not modified for 90 days"
            case .year: "Not modified for a year"
            }
        }
    }

    enum Phase: Equatable { case idle, scanning, results, cleaning, failed(String) }

    private(set) var phase: Phase = .idle
    private(set) var progress: ProgressSnapshot?
    private(set) var report: LargeFileReport?
    var selection = CleanupSelection(items: [], preselectRecommended: false)
    var lastCleanup: CleanupReport?
    var size: SizeFilter = .mb100
    var customMinMB: Int?
    var age: AgeFilter = .any
    var kind: FileKind?
    var sortByDate = false
    /// Also search local disks other than the startup disk (external SSDs).
    var includeExternalDrives = true
    var focused: String?
    var showConfirmation = false
    @ObservationIgnored var onCleanupFinished: (() -> Void)?
    @ObservationIgnored private var op: BackgroundOperation?

    var isBusy: Bool { phase == .scanning || phase == .cleaning }

    var minSize: UInt64 { customMinMB.map { UInt64(max(1, $0)) * 1_000_000 } ?? size.rawValue }

    var rows: [LargeFile] {
        let alive = Set(selection.items.map(\.path))
        var files = (report?.files ?? []).filter { alive.contains($0.item.path) }
        if let kind { files = files.filter { $0.kind == kind } }
        if sortByDate { files.sort { $0.item.modifiedSecs < $1.item.modifiedSecs } }
        return files
    }

    func start(engine: AuroraEngine?, externalDrives: [String] = []) {
        guard let engine, !isBusy else { return }
        let op = BackgroundOperation()
        self.op = op
        phase = .scanning
        lastCleanup = nil
        let roots = [EngineFactory.realHomeDirectory.path] + (includeExternalDrives ? externalDrives : [])
        let filter = LargeFileFilter(roots: roots, minSize: minSize,
                                     minAgeDays: age == .any ? nil : age.rawValue, kinds: nil,
                                     includePackageContents: false, exclude: [], limit: 2000)
        Task {
            let poll = Task { for await p in op.progressUpdates() { self.progress = p } }
            defer { poll.cancel() }
            do {
                let r = try await op.run { try engine.findLargeFiles(filter: filter, cancel: $0.cancel, progress: $0.progress) }
                report = r
                selection = CleanupSelection(items: r.files.map(\.item), preselectRecommended: false)
                phase = .results
            } catch is CancellationError {
                phase = report == nil ? .idle : .results
            } catch {
                phase = .failed(error.localizedDescription)
            }
        }
    }

    func cancel() { op?.requestCancel() }

    func clean(engine: AuroraEngine?, trasher: Trasher) {
        guard let engine, !selection.selected.isEmpty else { return }
        let requests = selection.requests()
        phase = .cleaning
        Task {
            do {
                let r = try await BackgroundOperation().run {
                    try engine.executeCleanup(kind: "large-files", title: "Large & old files", requests: requests, trasher: trasher, cancel: $0.cancel)
                }
                lastCleanup = r
                var moved = Set<String>()
                for res in r.results { if case .trashed = res.outcome { moved.insert(res.path) } }
                selection.remove(paths: moved)
                phase = .results
                onCleanupFinished?()
            } catch {
                phase = .failed(error.localizedDescription)
            }
        }
    }
}

struct LargeFilesView: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        @Bindable var model = app.largeFiles
        VStack(spacing: 0) {
            PageHeader(title: "Large & Old Files", subtitle: "Big files in your home folder\(app.externalVolumes.isEmpty ? "" : " and on external drives"). Size and age alone never make a file junk — nothing here is preselected.")
            HStack(spacing: Theme.Spacing.sm) {
                Picker("Size", selection: $model.size) {
                    ForEach(LargeFilesModel.SizeFilter.allCases) { Text($0.title).tag($0) }
                }
                .frame(width: 210)
                .disabled(model.customMinMB != nil)
                TextField("Custom MB", value: $model.customMinMB, format: .number)
                    .frame(width: 90)
                    .help("Custom minimum size in megabytes. Clear to use the preset.")
                Picker("Age", selection: $model.age) {
                    ForEach(LargeFilesModel.AgeFilter.allCases) { Text($0.title).tag($0) }
                }
                .frame(width: 250)
                if !app.externalVolumes.isEmpty {
                    HStack(spacing: 4) {
                        Toggle("Include external drives", isOn: $model.includeExternalDrives).toggleStyle(.checkbox)
                        Text("Include external drives").onTapGesture { model.includeExternalDrives.toggle() }
                            .accessibilityHidden(true)
                    }
                    .help(app.externalVolumes.map(\.name).joined(separator: ", "))
                }
                Button(model.phase == .results ? "Search Again" : "Find Files") {
                    model.start(engine: app.engine, externalDrives: app.externalVolumes.map(\.mountPoint))
                }
                    .buttonStyle(.brand)
                    .disabled(model.isBusy || app.engine == nil)
                Spacer()
            }
            .labelsHidden()
            .padding(.horizontal, Theme.Spacing.page).padding(.bottom, Theme.Spacing.sm)
            Divider()
            switch model.phase {
            case .idle:
                ContentUnavailableView("Choose filters and search", systemImage: "externaldrive",
                                       description: Text("App bundles and photo libraries are measured as a whole and not listed file by file."))
            case .scanning:
                ScanProgressPanel(title: "Looking for large files…", snapshot: model.progress) { model.cancel() }
            case .cleaning:
                ProgressView("Moving to the Trash…").frame(maxWidth: .infinity, maxHeight: .infinity)
            case .failed(let m):
                ContentUnavailableView("Search failed", systemImage: "exclamationmark.triangle", description: Text(m))
            case .results:
                LargeFileResults(model: model)
            }
        }
        .sheet(isPresented: $model.showConfirmation) {
            CleanupConfirmation(items: model.selection.selectedItems, title: "Large & Old Files") {
                model.showConfirmation = false
                model.clean(engine: app.engine, trasher: app.trasher)
            }
        }
    }
}

struct LargeFileResults: View {
    @Bindable var model: LargeFilesModel

    var body: some View {
        VStack(spacing: 0) {
            if let c = model.lastCleanup {
                CleanupSummaryBanner(report: c) { model.lastCleanup = nil }.padding(.horizontal, Theme.Spacing.page).padding(.top, Theme.Spacing.sm)
            }
            HStack {
                Picker("Type", selection: $model.kind) {
                    Text("All types").tag(FileKind?.none)
                    ForEach([FileKind.video, .image, .audio, .document, .archive, .diskImage, .code, .other], id: \.self) { Text($0.title).tag(Optional($0)) }
                }
                .frame(width: 180)
                Toggle("Oldest first", isOn: $model.sortByDate).toggleStyle(.checkbox)
                Spacer()
                Text("\(model.rows.count) files · \(Formatting.bytes(model.rows.reduce(0) { $0 + $1.item.size.allocated }))").foregroundStyle(.secondary).monospacedDigit()
            }
            .labelsHidden()
            .font(Theme.Typography.body)
            .padding(.horizontal, Theme.Spacing.page).padding(.vertical, Theme.Spacing.xs)
            if model.rows.isEmpty {
                ContentUnavailableView("No files match", systemImage: "line.3.horizontal.decrease.circle")
            } else {
                List(selection: $model.focused) {
                    ForEach(model.rows) { f in
                        HStack(spacing: Theme.Spacing.sm) {
                            Toggle("", isOn: Binding(get: { model.selection.isSelected(f.item) }, set: { _ in model.selection.toggle(f.item) }))
                                .toggleStyle(.checkbox).labelsHidden().disabled(!f.item.trashEligible)
                            FileThumbnail(path: f.item.path, size: 30)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(f.item.name).font(Theme.Typography.body.weight(.medium)).lineLimit(1)
                                Text(URL(fileURLWithPath: f.item.path).deletingLastPathComponent().path).font(Theme.Typography.mono).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                            }
                            Spacer()
                            Text(f.kind.title).font(Theme.Typography.caption).foregroundStyle(.secondary).frame(width: 90, alignment: .trailing)
                            Text(Formatting.relative(f.item.modifiedSecs)).font(Theme.Typography.caption).foregroundStyle(.secondary).frame(width: 110, alignment: .trailing)
                            Text(Formatting.bytes(f.item.size.allocated)).font(Theme.Typography.body.monospacedDigit()).frame(width: 80, alignment: .trailing)
                        }
                        .tag(f.item.path)
                        .contextMenu {
                            Button("Reveal in Finder") { Finder.reveal(f.item.path) }
                            Button("Open") { Finder.open(f.item.path) }
                        }
                    }
                }
                .listStyle(.inset)
            }
            HStack {
                Text("\(model.selection.selected.count) selected · \(Formatting.bytes(model.selection.selectedAllocatedBytes))").monospacedDigit()
                Spacer()
                Button("Review & Move to Trash…") { model.showConfirmation = true }
                    .buttonStyle(.brand).disabled(model.selection.selected.isEmpty)
            }
            .padding(.horizontal, Theme.Spacing.page).padding(.vertical, Theme.Spacing.sm).background(.bar)
        }
    }
}
