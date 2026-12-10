import SwiftUI
import AuroraKit

@main
struct AuroraApp: App {
    @State private var model = AppModel()

    var body: some Scene {
        WindowGroup("AURORA", id: "main") {
            RootView()
                .environment(model)
                .frame(minWidth: 960, minHeight: 620)
                .task { await model.start() }
        }
        .windowToolbarStyle(.unified(showsTitle: false))
        .defaultSize(width: 1180, height: 760)
        .commands { AuroraCommands(model: model) }

        Settings {
            SettingsWindow()
                .environment(model)
                .frame(width: 640, height: 520)
        }
    }
}

struct AuroraCommands: Commands {
    let model: AppModel

    var body: some Commands {
        CommandGroup(after: .newItem) {
            Button("Smart Scan") {
                model.selection = .smartScan
                model.smartScan.start(engine: model.engine)
            }
            .keyboardShortcut("r", modifiers: [.command])
            .disabled(model.engine == nil || model.smartScan.isBusy)
        }
        CommandMenu("Go") {
            ForEach(SidebarItem.navigable, id: \.self) { item in
                if let key = item.shortcut {
                    Button(item.title) { model.selection = item }
                        .keyboardShortcut(key, modifiers: [.command])
                }
            }
        }
    }
}
