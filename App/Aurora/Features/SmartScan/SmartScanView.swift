import SwiftUI
import AuroraKit

/// The flagship scan: every Smart Scan rule, with insights on top of results.
struct SmartScanView: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        let model = app.smartScan
        switch model.phase {
        case .idle:
            SmartScanHero()
        default:
            ScanModuleView(model: model, descriptor: ModuleDescriptor(
                title: "Smart Scan",
                subtitle: "Caches, logs, developer data, installers and leftovers across your home folder, plus build products in project folders on external drives — each with an explanation.",
                symbol: "sparkle.magnifyingglass", scanButton: "Start Smart Scan",
                emptyTitle: "Nothing to clean", emptyDetail: "AURORA found no cleanup candidates."
            )) {
                if model.phase == .results, let insights = model.report?.insights, !insights.isEmpty {
                    InsightStrip(insights: insights)
                        .padding(.horizontal, Theme.Spacing.page)
                        .padding(.bottom, Theme.Spacing.sm)
                }
            }
        }
    }
}

struct SmartScanHero: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        VStack(spacing: Theme.Spacing.xl) {
            Spacer()
            ZStack {
                AuroraRing(progress: 1, lineWidth: 3).frame(width: 190, height: 190).opacity(0.35)
                AuroraRing(progress: 1, lineWidth: 10).frame(width: 150, height: 150)
                Image(systemName: "sparkle.magnifyingglass").font(.system(size: 40, weight: .light))
            }
            VStack(spacing: Theme.Spacing.xs) {
                Text("Smart Scan").font(Theme.Typography.pageTitle)
                Text("A read-only pass over caches, logs, developer data, old installers and app leftovers\(app.externalVolumes.isEmpty ? "" : ", plus build products in project folders on \(app.externalVolumes.map(\.name).joined(separator: ", "))"). You review everything before anything moves, and nothing is ever deleted permanently.")
                    .font(Theme.Typography.body).foregroundStyle(.secondary).multilineTextAlignment(.center).frame(maxWidth: 480)
            }
            Button("Start Smart Scan") { app.smartScan.start(engine: app.engine) }
                .buttonStyle(.brand)
                .controlSize(.large)
                .keyboardShortcut(.defaultAction)
                .disabled(app.engine == nil)
            if app.fullDiskAccess == .notGranted {
                InlineNotice(kind: .info, text: "Without Full Disk Access some protected folders are skipped. Results will say where.",
                             actionTitle: "Learn More") { app.selection = .security }
                    .frame(maxWidth: 520)
            }
            Spacer()
        }
        .padding(Theme.Spacing.xl)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

struct InsightStrip: View {
    let insights: [Insight]
    @Environment(AppModel.self) private var app

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: Theme.Spacing.sm) {
                ForEach(insights, id: \.title) { i in
                    VStack(alignment: .leading, spacing: 4) {
                        Label(i.title, systemImage: symbol(i.action)).font(Theme.Typography.body.weight(.semibold))
                        Text(i.detail).font(Theme.Typography.caption).foregroundStyle(.secondary).lineLimit(3)
                    }
                    .frame(width: 280, alignment: .leading)
                    .padding(Theme.Spacing.sm)
                    .background(Theme.Palette.surface, in: RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous))
                    .overlay(RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous).strokeBorder(Theme.Palette.hairline))
                    .onTapGesture { route(i.action) }
                    .accessibilityAddTraits(.isButton)
                }
            }
        }
    }

    private func symbol(_ action: String) -> String {
        switch action {
        case "developer": "hammer"
        case "smart-scan": "checkmark.shield"
        case "review": "eye"
        case "permissions": "lock.shield"
        default: "lightbulb"
        }
    }

    private func route(_ action: String) {
        switch action {
        case "developer": app.selection = .developer
        case "permissions": app.selection = .security
        case "review": app.smartScan.categoryFilter = nil
        default: break
        }
    }
}
