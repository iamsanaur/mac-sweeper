import SwiftUI
import AuroraKit

@MainActor
@Observable
final class StartupModel {
    private(set) var items: [LaunchItem] = []
    private(set) var loading = false
    var focused: String?
    var lastCleanup: CleanupReport?
    var confirmRemoval: LaunchItem?
    @ObservationIgnored var onCleanupFinished: (() -> Void)?

    func load(engine: AuroraEngine?) {
        guard let engine else { return }
        loading = true
        Task {
            items = (try? await BackgroundOperation().run(qos: .utility) { _ in engine.launchItems() }) ?? []
            loading = false
        }
    }

    /// Only user launch agents whose program no longer exists can be removed.
    func remove(_ item: LaunchItem, engine: AuroraEngine?, trasher: Trasher) {
        guard let engine, item.removable else { return }
        let req = CleanupRequest(path: item.plistPath, identity: item.identity, proposedRisk: item.risk, category: .applicationLeftover,
                                 ruleId: "orphaned-launch-agent", userConfirmed: true, logicalBytes: 0, allocatedBytes: 0)
        Task {
            if let r = try? await BackgroundOperation().run({ try engine.executeCleanup(kind: "startup", title: "Remove \(item.label)", requests: [req], trasher: trasher, cancel: $0.cancel) }) {
                lastCleanup = r
                load(engine: engine)
                onCleanupFinished?()
            }
        }
    }
}

struct StartupView: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        @Bindable var model = app.startup
        VStack(spacing: 0) {
            PageHeader(title: "Startup Manager", subtitle: "Programs macOS starts automatically, explained. Turning items on or off happens in System Settings, where macOS controls it.") {
                Button("Open Login Items Settings") { Finder.openSettings(Finder.loginItemsSettings) }
            }
            if let c = model.lastCleanup {
                CleanupSummaryBanner(report: c) { model.lastCleanup = nil }.padding(.horizontal, Theme.Spacing.page)
            }
            InlineNotice(kind: .info, text: "AURORA reads launch agent and daemon files but never loads, unloads or edits them, and never touches system services. Removing startup items does not reliably make a Mac boot faster; AURORA doesn't claim it will.")
                .padding(.horizontal, Theme.Spacing.page).padding(.bottom, Theme.Spacing.sm)
            Divider()
            if model.loading && model.items.isEmpty {
                ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
            } else if model.items.isEmpty {
                ContentUnavailableView("No launch items found", systemImage: "power", description: Text(FolderAccess.isSandboxed ? "The App Store version can only read your own LaunchAgents folder." : "No launch agents or daemons are installed."))
            } else {
                List(selection: $model.focused) {
                    ForEach([LaunchScope.userAgent, .globalAgent, .globalDaemon], id: \.self) { scope in
                        let group = model.items.filter { $0.scope == scope }
                        if !group.isEmpty {
                            Section(title(scope)) {
                                ForEach(group) { item in row(item, model: model).tag(item.plistPath) }
                            }
                        }
                    }
                }
                .listStyle(.inset)
            }
        }
        .onAppear { if model.items.isEmpty { model.load(engine: app.engine) } }
        .confirmationDialog("Move this launch agent to the Trash?", isPresented: Binding(get: { model.confirmRemoval != nil }, set: { if !$0 { model.confirmRemoval = nil } }), presenting: model.confirmRemoval) { item in
            Button("Move to Trash") { model.remove(item, engine: app.engine, trasher: app.trasher) }
            Button("Cancel", role: .cancel) {}
        } message: { item in
            Text("“\(item.label)” points to a program that no longer exists. Moving its file to the Trash stops macOS from trying to start it after your next login. You can restore it from History.")
        }
    }

    private func title(_ s: LaunchScope) -> String {
        switch s {
        case .userAgent: "Your launch agents"
        case .globalAgent: "Launch agents for all users"
        case .globalDaemon: "System daemons (read-only)"
        }
    }

    private func row(_ item: LaunchItem, model: StartupModel) -> some View {
        HStack(alignment: .top, spacing: Theme.Spacing.sm) {
            Image(systemName: item.programExists ? "gearshape" : "exclamationmark.triangle")
                .foregroundStyle(item.programExists ? Color.secondary : Theme.Palette.review)
                .frame(width: 20)
            VStack(alignment: .leading, spacing: 3) {
                Text(item.label).font(Theme.Typography.body.weight(.medium)).textSelection(.enabled)
                Text(item.explanation).font(Theme.Typography.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                if let p = item.program { Text(p).font(Theme.Typography.mono).foregroundStyle(.tertiary).lineLimit(1).truncationMode(.middle) }
            }
            Spacer()
            VStack(alignment: .trailing, spacing: 4) {
                if item.runAtLoad { Text("At login").font(Theme.Typography.caption).foregroundStyle(.secondary) }
                if item.keepAlive { Text("Always running").font(Theme.Typography.caption).foregroundStyle(.secondary) }
                HStack {
                    Button { Finder.reveal(item.plistPath) } label: { Image(systemName: "magnifyingglass") }
                        .buttonStyle(.borderless).help("Reveal in Finder").accessibilityLabel("Reveal \(item.label) in Finder")
                    if item.removable {
                        Button("Remove…") { model.confirmRemoval = item }.controlSize(.small)
                    }
                }
            }
        }
        .padding(.vertical, 4)
    }
}
