import SwiftUI
import AuroraKit

@MainActor
@Observable
final class DuplicatesModel {
    enum Phase: Equatable { case idle, scanning, results, cleaning, failed(String) }
    private(set) var phase: Phase = .idle
    private(set) var progress: ProgressSnapshot?
    private(set) var report: DuplicateReport?
    var selection: DuplicateSelection?
    var lastCleanup: CleanupReport?
    var roots: [String] = {
        let home = EngineFactory.realHomeDirectory
        return ["Documents", "Desktop", "Downloads", "Pictures", "Movies", "Music"].map { home.appendingPathComponent($0).path }
            .filter { FileManager.default.fileExists(atPath: $0) }
    }()
    var focusedGroup: String?
    var showConfirmation = false
    @ObservationIgnored var onCleanupFinished: (() -> Void)?
    @ObservationIgnored private var op: BackgroundOperation?

    var isBusy: Bool { phase == .scanning || phase == .cleaning }

    func start(engine: AuroraEngine?, settings: AppSettings) {
        guard let engine, !isBusy else { return }
        let op = BackgroundOperation()
        self.op = op
        phase = .scanning
        lastCleanup = nil
        let options = DuplicateOptions(roots: roots, minSize: UInt64(max(1, settings.duplicateMinSizeKB)) * 1024,
                                       includeHidden: settings.duplicateIncludeHidden, includePackageContents: false, exclude: [])
        Task {
            let poll = Task { for await p in op.progressUpdates() { self.progress = p } }
            defer { poll.cancel() }
            do {
                let r = try await op.run { try engine.findDuplicates(options: options, cancel: $0.cancel, progress: $0.progress) }
                report = r
                selection = DuplicateSelection(groups: r.groups)
                focusedGroup = r.groups.first?.contentHash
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
        guard let engine, let sel = selection, !sel.selected.isEmpty else { return }
        let requests = sel.requests()
        phase = .cleaning
        Task {
            do {
                let r = try await BackgroundOperation().run {
                    try engine.executeCleanup(kind: "duplicates", title: "Duplicate cleanup", requests: requests, trasher: trasher, cancel: $0.cancel)
                }
                lastCleanup = r
                let moved = Set(r.results.compactMap { res -> String? in
                    if case .trashed = res.outcome { return res.path }
                    return nil
                })
                selection?.removeFiles(moved)
                phase = .results
                onCleanupFinished?()
            } catch {
                phase = .failed(error.localizedDescription)
            }
        }
    }
}

struct DuplicatesView: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        @Bindable var model = app.duplicates
        VStack(spacing: 0) {
            PageHeader(title: "Duplicate Finder", subtitle: "Files with identical contents, verified byte-for-byte by hash — never by name. Nothing is selected for you.") {
                if model.phase == .results {
                    Button { model.start(engine: app.engine, settings: app.settings) } label: { Label("Rescan", systemImage: "arrow.clockwise") }
                }
            }
            Divider()
            switch model.phase {
            case .idle:
                VStack(spacing: Theme.Spacing.lg) {
                    Image(systemName: "doc.on.doc").font(.system(size: 44, weight: .light)).foregroundStyle(Theme.Palette.brandGradient)
                    RootsEditor(roots: $model.roots, drives: app.externalVolumes)
                        .frame(maxWidth: 520)
                    Text("Files smaller than \(app.settings.duplicateMinSizeKB) KB, hidden files and the insides of app bundles and libraries are skipped. Change this in Scan Settings.")
                        .font(Theme.Typography.caption).foregroundStyle(.secondary).multilineTextAlignment(.center).frame(maxWidth: 460)
                    Button("Find Duplicates") { model.start(engine: app.engine, settings: app.settings) }
                        .buttonStyle(.brand).keyboardShortcut(.defaultAction)
                        .disabled(model.roots.isEmpty || app.engine == nil)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            case .scanning:
                ScanProgressPanel(title: "Comparing files…", snapshot: model.progress) { model.cancel() }
            case .cleaning:
                ProgressView("Moving selected copies to the Trash…").frame(maxWidth: .infinity, maxHeight: .infinity)
            case .failed(let m):
                ContentUnavailableView("Duplicate scan failed", systemImage: "exclamationmark.triangle", description: Text(m))
            case .results:
                DuplicateResults(model: model)
            }
        }
        .sheet(isPresented: $model.showConfirmation) {
            DuplicateConfirmation(files: model.selection?.selectedFiles ?? []) {
                model.showConfirmation = false
                model.clean(engine: app.engine, trasher: app.trasher)
            }
        }
    }
}

struct RootsEditor: View {
    @Binding var roots: [String]
    var drives: [VolumeInfo] = []

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Spacing.xs) {
            Text("Search in").font(Theme.Typography.label).foregroundStyle(.secondary)
            ForEach(roots, id: \.self) { r in
                HStack {
                    Image(nsImage: Finder.icon(for: r)).resizable().frame(width: 16, height: 16)
                    Text(r).font(Theme.Typography.body).lineLimit(1).truncationMode(.middle)
                    Spacer()
                    Button { roots.removeAll { $0 == r } } label: { Image(systemName: "minus.circle") }
                        .buttonStyle(.borderless).accessibilityLabel("Remove \(r)")
                }
            }
            HStack {
                Button("Add Folder…") {
                    roots.append(contentsOf: FolderAccess.chooseFolders(message: "Choose folders to search").map(\.path).filter { !roots.contains($0) })
                }
                let missing = drives.filter { !roots.contains($0.mountPoint) }
                if !missing.isEmpty {
                    Menu("Add External Drive") {
                        ForEach(missing, id: \.mountPoint) { v in
                            Button(v.name) { roots.append(v.mountPoint) }
                        }
                    }
                    .fixedSize()
                }
            }
        }
        .padding(Theme.Spacing.md)
        .background(Theme.Palette.surface, in: RoundedRectangle(cornerRadius: Theme.Radius.md))
    }
}

struct DuplicateResults: View {
    @Bindable var model: DuplicatesModel

    var body: some View {
        if let sel = model.selection, let report = model.report {
            VStack(spacing: 0) {
                if let c = model.lastCleanup {
                    CleanupSummaryBanner(report: c) { model.lastCleanup = nil }.padding(.horizontal, Theme.Spacing.page).padding(.top, Theme.Spacing.sm)
                }
                if sel.groups.isEmpty {
                    ContentUnavailableView("No duplicates found", systemImage: "checkmark.seal",
                                           description: Text("\(report.filesConsidered.formatted()) files compared."))
                } else {
                    HSplitView {
                        List(selection: $model.focusedGroup) {
                            ForEach(sel.groups) { g in
                                HStack {
                                    FileThumbnail(path: g.files[Int(g.keepIndex)].path, size: 28)
                                    VStack(alignment: .leading, spacing: 1) {
                                        Text(URL(fileURLWithPath: g.files[Int(g.keepIndex)].path).lastPathComponent).lineLimit(1)
                                        Text("\(g.files.count) copies · \(Formatting.bytes(g.logicalBytes)) each").font(Theme.Typography.caption).foregroundStyle(.secondary)
                                    }
                                    Spacer()
                                    Text(Formatting.bytes(g.reclaimableBytes)).font(Theme.Typography.caption.monospacedDigit()).foregroundStyle(.secondary)
                                }
                                .tag(g.contentHash)
                            }
                        }
                        .frame(minWidth: 280, idealWidth: 340, maxHeight: .infinity)
                        if let g = sel.groups.first(where: { $0.contentHash == model.focusedGroup }) {
                            DuplicateGroupDetail(model: model, group: g)
                                .frame(minWidth: 380, maxHeight: .infinity)
                        } else {
                            ContentUnavailableView("Select a group", systemImage: "doc.on.doc")
                        }
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
                HStack {
                    Text("\(sel.selected.count) copies selected · \(Formatting.bytes(sel.selectedBytes))").monospacedDigit()
                    Text("· \(report.groups.count) groups, \(Formatting.bytes(report.reclaimableBytes)) of extra copies found").foregroundStyle(.secondary)
                    Spacer()
                    Button("Review & Move to Trash…") { model.showConfirmation = true }
                        .buttonStyle(.brand).disabled(sel.selected.isEmpty)
                }
                .font(Theme.Typography.body)
                .padding(.horizontal, Theme.Spacing.page).padding(.vertical, Theme.Spacing.sm)
                .background(.bar)
            }
        }
    }
}

struct DuplicateGroupDetail: View {
    @Bindable var model: DuplicatesModel
    let group: DuplicateGroup

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: Theme.Spacing.md) {
                HStack(alignment: .top, spacing: Theme.Spacing.md) {
                    FileThumbnail(path: group.files[Int(group.keepIndex)].path, size: 96)
                    VStack(alignment: .leading, spacing: 4) {
                        Text("\(group.files.count) identical copies").font(Theme.Typography.sectionTitle)
                        Text("Verified with a full BLAKE3 content hash.").font(Theme.Typography.caption).foregroundStyle(.secondary)
                        Text("Suggested to keep: \(URL(fileURLWithPath: group.files[Int(group.keepIndex)].path).lastPathComponent) — \(group.keepReason)")
                            .font(Theme.Typography.caption).fixedSize(horizontal: false, vertical: true)
                        HStack {
                            Button("Select All But Suggested") { model.selection?.selectAllButRecommended(in: group) }
                            Button("Clear") { model.selection?.clear(group: group) }
                        }
                        .controlSize(.small)
                    }
                }
                ForEach(Array(group.files.enumerated()), id: \.element.path) { i, f in
                    let selected = model.selection?.isSelected(f) ?? false
                    HStack(spacing: Theme.Spacing.sm) {
                        Toggle("", isOn: Binding(get: { selected }, set: { _ in _ = model.selection?.toggle(f, in: group) }))
                            .toggleStyle(.checkbox).labelsHidden()
                            .disabled(!f.trashEligible)
                        VStack(alignment: .leading, spacing: 2) {
                            HStack(spacing: 6) {
                                Text(URL(fileURLWithPath: f.path).lastPathComponent).font(Theme.Typography.body.weight(.medium))
                                if i == Int(group.keepIndex) {
                                    Text("Suggested to keep").font(Theme.Typography.caption).foregroundStyle(Theme.Palette.safe)
                                }
                                if f.risk == .red { RiskBadge(risk: .red, compact: true) }
                            }
                            Text(URL(fileURLWithPath: f.path).deletingLastPathComponent().path).font(Theme.Typography.mono).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                            Text("Modified \(Formatting.relative(f.modifiedSecs))").font(Theme.Typography.caption).foregroundStyle(.tertiary)
                        }
                        Spacer()
                        Button { Finder.reveal(f.path) } label: { Image(systemName: "magnifyingglass") }
                            .buttonStyle(.borderless).help("Reveal in Finder").accessibilityLabel("Reveal in Finder")
                    }
                    .padding(Theme.Spacing.xs)
                    .background(selected ? Theme.Palette.review.opacity(0.08) : .clear, in: RoundedRectangle(cornerRadius: Theme.Radius.sm))
                }
                Text("AURORA won't let you select every copy in a group.").font(Theme.Typography.caption).foregroundStyle(.tertiary)
            }
            .padding(Theme.Spacing.lg)
        }
    }
}

struct DuplicateConfirmation: View {
    let files: [DuplicateFile]
    let confirm: () -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Spacing.md) {
            Text("Move \(files.count) duplicate cop\(files.count == 1 ? "y" : "ies") to the Trash?").font(Theme.Typography.sectionTitle)
            Text("At least one identical copy of each file stays where it is. You can restore moved copies from Cleanup History or Finder until the Trash is emptied.")
                .font(Theme.Typography.body).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            List(files) { f in Text(f.path).font(Theme.Typography.mono).lineLimit(1).truncationMode(.middle) }
                .listStyle(.bordered).frame(height: 200)
            HStack {
                Spacer()
                Button("Cancel", role: .cancel) { dismiss() }.keyboardShortcut(.cancelAction)
                Button("Move to Trash", action: confirm).keyboardShortcut(.defaultAction)
            }
        }
        .padding(Theme.Spacing.lg).frame(width: 540)
    }
}
