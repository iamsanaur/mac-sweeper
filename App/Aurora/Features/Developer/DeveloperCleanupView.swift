import SwiftUI
import AuroraKit

struct DeveloperCleanupView: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        ScanModuleView(model: app.developer, descriptor: .developer) {
            VStack(alignment: .leading, spacing: Theme.Spacing.xs) {
                HStack(spacing: Theme.Spacing.xs) {
                    Image(systemName: "folder").foregroundStyle(.secondary)
                    Text(rootsDescription).font(Theme.Typography.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                    Button("Change…") { app.selection = .scanSettings }.buttonStyle(.link).font(Theme.Typography.caption)
                }
                HStack(spacing: Theme.Spacing.md) {
                    LegendDot(color: Theme.Palette.safe, label: "Regenerable caches")
                    LegendDot(color: Theme.Palette.review, label: "Build artifacts & dependencies — rebuilt, but slower next time")
                }
                Text("Source code, repositories and folders without a matching project file (package.json, Cargo.toml, Package.swift…) are never listed. Docker images are not touched; use `docker system df` and `docker system prune` yourself.")
                    .font(Theme.Typography.caption).foregroundStyle(.tertiary).fixedSize(horizontal: false, vertical: true)
            }
            .padding(.horizontal, Theme.Spacing.page)
            .padding(.bottom, Theme.Spacing.sm)
        }
    }

    private var rootsDescription: String {
        let roots = app.settings.developerRoots.isEmpty ? (app.engine?.defaultDeveloperRoots() ?? []) : app.settings.developerRoots
        let home = EngineFactory.realHomeDirectory.path
        return roots.isEmpty ? "No project folders found" : "Searching " + roots.map { $0.replacingOccurrences(of: home, with: "~") }.joined(separator: ", ")
    }
}
