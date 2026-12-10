import AppKit
@preconcurrency import QuickLookThumbnailing
import SwiftUI

/// Finder and workspace helpers. Nothing here modifies files.
@MainActor
enum Finder {
    static func reveal(_ path: String) {
        NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: path)])
    }

    static func open(_ path: String) {
        NSWorkspace.shared.open(URL(fileURLWithPath: path))
    }

    static func openTrash() {
        let trash = FileManager.default.urls(for: .trashDirectory, in: .userDomainMask).first
            ?? URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent(".Trash")
        NSWorkspace.shared.open(trash)
    }

    static func openSettings(_ url: URL) {
        NSWorkspace.shared.open(url)
    }

    static let loginItemsSettings = URL(string: "x-apple.systempreferences:com.apple.LoginItems-Settings.extension")!

    static func icon(for path: String) -> NSImage {
        NSWorkspace.shared.icon(forFile: path)
    }
}

/// Async Quick Look thumbnail with a Finder-icon fallback.
struct FileThumbnail: View {
    let path: String
    var size: CGFloat = 32
    @State private var image: NSImage?
    @Environment(\.displayScale) private var scale

    var body: some View {
        Image(nsImage: image ?? Finder.icon(for: path))
            .resizable()
            .aspectRatio(contentMode: .fit)
            .frame(width: size, height: size)
            .task(id: path) {
                let request = QLThumbnailGenerator.Request(
                    fileAt: URL(fileURLWithPath: path),
                    size: CGSize(width: size, height: size),
                    scale: scale,
                    representationTypes: .thumbnail
                )
                if let rep = try? await QLThumbnailGenerator.shared.generateBestRepresentation(for: request) {
                    image = rep.nsImage
                }
            }
            .accessibilityHidden(true)
    }
}
