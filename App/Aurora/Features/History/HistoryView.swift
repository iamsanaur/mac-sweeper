import SwiftUI
import AuroraKit

@MainActor
@Observable
final class HistoryModel {
    private(set) var transactions: [TransactionRecord] = []
    private(set) var items: [TransactionItem] = []
    var focused: Int64?
    var restoreMessages: [RestoreResult] = []
    var error: String?

    func refresh(engine: AuroraEngine?) {
        guard let engine else { return }
        do {
            transactions = try engine.history(limit: 200)
            if let f = focused { items = try engine.transactionItems(transactionId: f) }
        } catch {
            self.error = error.localizedDescription
        }
    }

    func select(_ id: Int64?, engine: AuroraEngine?) {
        focused = id
        restoreMessages = []
        guard let engine, let id else { items = []; return }
        items = (try? engine.transactionItems(transactionId: id)) ?? []
    }

    func restore(engine: AuroraEngine?, itemIDs: [Int64]?) {
        guard let engine, let tx = focused else { return }
        do {
            restoreMessages = try engine.restore(transactionId: tx, itemIds: itemIDs)
            refresh(engine: engine)
        } catch {
            self.error = error.localizedDescription
        }
    }
}

struct HistoryView: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        let model = app.history
        VStack(spacing: 0) {
            PageHeader(title: "Cleanup History", subtitle: "A local record of everything AURORA moved, skipped or failed to move. Restore items that are still in the Trash.") {
                Button { model.refresh(engine: app.engine) } label: { Label("Refresh", systemImage: "arrow.clockwise") }
            }
            Divider()
            if model.transactions.isEmpty {
                ContentUnavailableView("No cleanups yet", systemImage: "clock.arrow.circlepath", description: Text("Each cleanup will appear here with its exact list of files."))
            } else {
                HSplitView {
                    List(selection: Binding(get: { model.focused }, set: { model.select($0, engine: app.engine) })) {
                        ForEach(model.transactions) { t in
                            VStack(alignment: .leading, spacing: 2) {
                                Text(t.title).font(Theme.Typography.body.weight(.medium))
                                Text(Formatting.date(t.startedAt).formatted(date: .abbreviated, time: .shortened)).font(Theme.Typography.caption).foregroundStyle(.secondary)
                                HStack(spacing: Theme.Spacing.xs) {
                                    Text("\(t.trashedCount) moved").foregroundStyle(Theme.Palette.safe)
                                    if t.skippedCount > 0 { Text("\(t.skippedCount) skipped").foregroundStyle(.secondary) }
                                    if t.failedCount > 0 { Text("\(t.failedCount) failed").foregroundStyle(Theme.Palette.protected) }
                                    if t.restoredCount > 0 { Text("\(t.restoredCount) restored").foregroundStyle(Theme.Palette.blue) }
                                }
                                .font(Theme.Typography.caption)
                            }
                            .tag(t.id)
                        }
                    }
                    .frame(minWidth: 260, idealWidth: 300, maxHeight: .infinity)
                    TransactionDetail(model: model)
                        .frame(minWidth: 440, maxHeight: .infinity)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .onAppear { model.refresh(engine: app.engine) }
    }
}

struct TransactionDetail: View {
    let model: HistoryModel
    @Environment(AppModel.self) private var app

    var body: some View {
        if let t = model.transactions.first(where: { $0.id == model.focused }) {
            VStack(alignment: .leading, spacing: Theme.Spacing.md) {
                HStack(alignment: .top, spacing: Theme.Spacing.lg) {
                    StatBlock(title: "Moved to Trash", value: Formatting.bytes(t.allocatedBytes), caption: "\(Formatting.bytes(t.logicalBytes)) logical")
                    StatBlock(title: "Free space change", value: t.measuredFreeChange.map { Formatting.bytes($0) } ?? "—",
                              caption: "Measured before/after. Usually near zero until the Trash is emptied; other apps' activity also affects it.")
                }
                if !model.restoreMessages.isEmpty {
                    let ok = model.restoreMessages.filter(\.restored).count
                    InlineNotice(kind: ok == model.restoreMessages.count ? .success : .warning,
                                 text: "Restored \(ok) of \(model.restoreMessages.count). " + model.restoreMessages.filter { !$0.restored }.prefix(3).map { "\(URL(fileURLWithPath: $0.originalPath).lastPathComponent): \($0.message)" }.joined(separator: " "))
                }
                Table(model.items) {
                    TableColumn("Item") { i in
                        Text(i.originalPath).font(Theme.Typography.mono).lineLimit(1).truncationMode(.middle).help(i.originalPath)
                    }
                    TableColumn("Status") { i in statusView(i) }.width(140)
                    TableColumn("Size") { i in Text(Formatting.bytes(i.allocatedBytes)).monospacedDigit() }.width(80)
                    TableColumn("") { i in
                        if i.restorable {
                            Button("Restore") { model.restore(engine: app.engine, itemIDs: [i.id]) }.controlSize(.small)
                        }
                    }
                    .width(80)
                }
                HStack {
                    Text("Restoring works while an item is still in the Trash and nothing has taken its original place. Emptying the Trash makes removal permanent.")
                        .font(Theme.Typography.caption).foregroundStyle(.secondary)
                    Spacer()
                    Button("Restore All") { model.restore(engine: app.engine, itemIDs: nil) }
                        .disabled(!model.items.contains { $0.restorable })
                }
            }
            .padding(Theme.Spacing.md)
        } else {
            ContentUnavailableView("Select a cleanup", systemImage: "list.bullet.rectangle")
        }
    }

    @ViewBuilder private func statusView(_ i: TransactionItem) -> some View {
        switch i.status {
        case .trashed: Label(i.restorable ? "In Trash" : "No longer in Trash", systemImage: "trash").foregroundStyle(.secondary)
        case .restored: Label("Restored", systemImage: "arrow.uturn.backward").foregroundStyle(Theme.Palette.blue)
        case .skipped: Label("Skipped", systemImage: "forward").foregroundStyle(.secondary).help(i.message)
        case .failed: Label("Failed", systemImage: "xmark.circle").foregroundStyle(Theme.Palette.protected).help(i.message)
        }
    }
}
