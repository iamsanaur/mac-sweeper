import SwiftUI
import AuroraKit

/// The Trash is where AURORA puts everything. Emptying it is permanent, so
/// AURORA leaves that final step to Finder, where macOS confirms it.
struct TrashView: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        let t = app.dashboard.trash
        VStack(alignment: .leading, spacing: 0) {
            PageHeader(title: "Trash", subtitle: "Items in the Trash still use disk space until the Trash is emptied.") {
                Button { app.dashboard.refresh(engine: app.engine) } label: { Label("Refresh", systemImage: "arrow.clockwise") }
            }
            Divider()
            VStack(spacing: Theme.Spacing.lg) {
                Image(systemName: (t?.itemCount ?? 0) > 0 ? "trash.fill" : "trash").font(.system(size: 52, weight: .light)).foregroundStyle(.secondary)
                if let t {
                    Text(Formatting.bytes(t.size.allocated)).font(Theme.Typography.heroFigure)
                    Text("\(t.itemCount) item\(t.itemCount == 1 ? "" : "s") in your Trash\(t.size.unreadable > 0 ? " (some contents could not be measured)" : "")")
                        .font(Theme.Typography.body).foregroundStyle(.secondary)
                    if t.otherDisksItemCount > 0 {
                        Text("Includes \(Formatting.bytes(t.otherDisksSize.allocated)) (\(t.otherDisksItemCount) item\(t.otherDisksItemCount == 1 ? "" : "s")) trashed from external drives. That space is freed on those drives when the Trash is emptied.")
                            .font(Theme.Typography.caption).foregroundStyle(.secondary).multilineTextAlignment(.center).frame(maxWidth: 520)
                    }
                } else {
                    ProgressView()
                }
                Button("Open Trash in Finder") { Finder.openTrash() }.buttonStyle(.brand)
                Text("To reclaim the space, choose Finder › Empty Trash. Emptying the Trash permanently deletes its contents and can't be undone; after that, AURORA's History can no longer restore those items. AURORA does not empty the Trash for you.")
                    .font(Theme.Typography.caption).foregroundStyle(.secondary).multilineTextAlignment(.center).frame(maxWidth: 520)
                if FolderAccess.isSandboxed || app.fullDiskAccess == .notGranted {
                    Text("Measuring the Trash may require Full Disk Access.").font(Theme.Typography.caption).foregroundStyle(.tertiary)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .onAppear { app.dashboard.refresh(engine: app.engine) }
    }
}
