import SwiftUI
import AuroraKit

/// Treemap of the current Storage Intelligence folder: area is proportional
/// to space on disk. Click a tile to zoom in, use the breadcrumb to zoom out.
struct DiskVisualizationView: View {
    @Environment(AppModel.self) private var app
    @State private var hovered: AnalysisNode?

    var body: some View {
        let model = app.storage
        VStack(spacing: 0) {
            PageHeader(title: "Disk Visualization", subtitle: "Every rectangle is a folder, sized by the space it uses. Click to zoom in.") {
                if model.path.count > 1 {
                    Button { model.up() } label: { Label("Zoom Out", systemImage: "arrow.up.left.and.arrow.down.right") }
                }
            }
            Divider()
            if let a = model.analysis, let current = model.current {
                VStack(alignment: .leading, spacing: Theme.Spacing.xs) {
                    HStack {
                        Text(current.path).font(Theme.Typography.mono).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                        Spacer()
                        if let h = hovered {
                            Text("\(h.name) — \(Formatting.bytes(h.size.allocated))").font(Theme.Typography.body.monospacedDigit())
                        }
                    }
                    Treemap(nodes: a.children(id: current.id, limit: 60), total: current.size.allocated, hovered: $hovered) { node in
                        model.open(node.id)
                    }
                }
                .padding(Theme.Spacing.page)
            } else if model.phase == .scanning {
                ScanProgressPanel(title: "Mapping…", snapshot: model.progress) { model.cancel() }
            } else {
                ContentUnavailableView {
                    Label("No map yet", systemImage: "square.grid.3x3.square")
                } description: {
                    Text("Analyze a folder first; the map uses the same data as Storage Intelligence.")
                } actions: {
                    Button("Analyze Home Folder") { model.analyze(engine: app.engine) }
                }
            }
        }
    }
}

struct Treemap: View {
    let nodes: [AnalysisNode]
    let total: UInt64
    @Binding var hovered: AnalysisNode?
    let open: (AnalysisNode) -> Void

    var body: some View {
        GeometryReader { geo in
            let rect = CGRect(origin: .zero, size: geo.size)
            let others = Double(total) - nodes.reduce(0.0) { $0 + Double($1.size.allocated) }
            let values = nodes.map { Double($0.size.allocated) } + [max(0, others)]
            let rects = TreemapLayout.layout(values: values, in: rect)
            ZStack(alignment: .topLeading) {
                ForEach(Array(nodes.enumerated()), id: \.element.id) { i, n in
                    tile(n, rect: rects[i], color: Theme.Palette.series[i % 3])
                }
                if let r = rects.last, r.width > 2, r.height > 2 {
                    RoundedRectangle(cornerRadius: 4)
                        .fill(Theme.Palette.track)
                        .overlay(Text(r.width > 80 && r.height > 24 ? "Files in this folder" : "").font(Theme.Typography.caption).foregroundStyle(.secondary))
                        .frame(width: max(0, r.width - 2), height: max(0, r.height - 2))
                        .offset(x: r.minX + 1, y: r.minY + 1)
                }
            }
        }
        .accessibilityElement(children: .contain)
    }

    private func tile(_ n: AnalysisNode, rect r: CGRect, color: Color) -> some View {
        let isHovered = hovered?.id == n.id
        return RoundedRectangle(cornerRadius: 4, style: .continuous)
            .fill(color.opacity(isHovered ? 0.55 : 0.32))
            .overlay(RoundedRectangle(cornerRadius: 4, style: .continuous).strokeBorder(color.opacity(0.7), lineWidth: isHovered ? 2 : 0.5))
            .overlay(alignment: .topLeading) {
                if r.width > 70 && r.height > 34 {
                    VStack(alignment: .leading, spacing: 1) {
                        Text(n.name).font(Theme.Typography.caption.weight(.semibold)).lineLimit(1)
                        Text(Formatting.bytes(n.size.allocated)).font(.system(size: 10).monospacedDigit()).foregroundStyle(.secondary)
                    }
                    .padding(6)
                }
            }
            .frame(width: max(0, r.width - 2), height: max(0, r.height - 2))
            .offset(x: r.minX + 1, y: r.minY + 1)
            .onHover { inside in hovered = inside ? n : (hovered?.id == n.id ? nil : hovered) }
            .onTapGesture { open(n) }
            .contextMenu { Button("Reveal in Finder") { Finder.reveal(n.path) } }
            .help("\(n.path)\n\(Formatting.bytes(n.size.allocated))")
            .accessibilityElement()
            .accessibilityLabel("\(n.name), \(Formatting.bytes(n.size.allocated))")
            .accessibilityAddTraits(.isButton)
            .animation(Theme.Motion.quick, value: isHovered)
    }
}
