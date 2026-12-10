import SwiftUI
import AuroraKit

// MARK: - Page scaffolding

/// Standard page header: title, one-line explanation, trailing actions.
struct PageHeader<Trailing: View>: View {
    let title: String
    let subtitle: String
    @ViewBuilder var trailing: Trailing

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Theme.Spacing.md) {
            VStack(alignment: .leading, spacing: Theme.Spacing.xxs) {
                Text(title).font(Theme.Typography.pageTitle)
                    .accessibilityAddTraits(.isHeader)
                // No `.fixedSize(vertical:)` here: when AppKit asks the split view for its
                // minimum size, SwiftUI measures at a near-zero width, and a fixed-size
                // subtitle then reports thousands of points of height. That became the
                // window's minimum height and pushed the whole layout off-screen.
                Text(subtitle).font(Theme.Typography.body).foregroundStyle(.secondary)
                    .lineLimit(1...3)
            }
            Spacer(minLength: Theme.Spacing.md)
            trailing
        }
        .padding(.horizontal, Theme.Spacing.page)
        .padding(.top, Theme.Spacing.lg)
        .padding(.bottom, Theme.Spacing.md)
    }
}

extension PageHeader where Trailing == EmptyView {
    init(title: String, subtitle: String) {
        self.init(title: title, subtitle: subtitle) { EmptyView() }
    }
}

/// A quiet grouped surface. Used for meaningful groups only — not every element.
struct Panel<Content: View>: View {
    var padding: CGFloat = Theme.Spacing.md
    @ViewBuilder var content: Content

    var body: some View {
        content
            .padding(padding)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Theme.Palette.surface, in: RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous).strokeBorder(Theme.Palette.hairline))
    }
}

struct SectionTitle: View {
    let text: String
    var detail: String? = nil

    var body: some View {
        HStack(alignment: .firstTextBaseline) {
            Text(text).font(Theme.Typography.sectionTitle).accessibilityAddTraits(.isHeader)
            if let detail { Text(detail).font(Theme.Typography.caption).foregroundStyle(.secondary) }
            Spacer()
        }
    }
}

// MARK: - Figures

struct StatBlock: View {
    let title: String
    let value: String
    var caption: String? = nil
    var tint: Color = .primary

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title).font(Theme.Typography.label).foregroundStyle(.secondary)
            Text(value).font(Theme.Typography.figure).foregroundStyle(tint)
                .contentTransition(.numericText())
            if let caption {
                Text(caption).font(Theme.Typography.caption).foregroundStyle(.secondary).lineLimit(2)
            }
        }
        .accessibilityElement(children: .combine)
    }
}

struct RiskBadge: View {
    let risk: Risk
    var compact = false

    var body: some View {
        Label {
            if !compact { Text(risk.title) }
        } icon: {
            Image(systemName: risk.symbolName)
        }
        .font(Theme.Typography.caption.weight(.medium))
        .foregroundStyle(Theme.Palette.color(for: risk))
        .padding(.horizontal, compact ? 4 : 7)
        .padding(.vertical, 2)
        .background(Theme.Palette.color(for: risk).opacity(0.12), in: Capsule())
        .help(risk.explanation)
        .accessibilityLabel("Risk: \(risk.title)")
    }
}

/// Horizontal stacked bar with labeled segments.
struct CapacityBar: View {
    struct Segment: Identifiable {
        let id = UUID()
        let label: String
        let value: Double
        let color: Color
    }

    let segments: [Segment]
    let total: Double
    var height: CGFloat = 12

    var body: some View {
        GeometryReader { geo in
            HStack(spacing: 1.5) {
                ForEach(segments) { s in
                    Rectangle()
                        .fill(s.color)
                        .frame(width: max(0, geo.size.width * CGFloat(s.value / max(total, 1)) - 1.5))
                        .help("\(s.label): \(Formatting.bytes(UInt64(max(0, s.value))))")
                }
                Spacer(minLength: 0)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Theme.Palette.track)
            .clipShape(RoundedRectangle(cornerRadius: height / 2, style: .continuous))
        }
        .frame(height: height)
        .accessibilityElement()
        .accessibilityLabel(segments.map { "\($0.label) \(Formatting.bytes(UInt64(max(0, $0.value))))" }.joined(separator: ", "))
    }
}

struct LegendDot: View {
    let color: Color
    let label: String
    var value: String? = nil

    var body: some View {
        HStack(spacing: 6) {
            Circle().fill(color).frame(width: 8, height: 8)
            Text(label).font(Theme.Typography.caption)
            if let value { Text(value).font(Theme.Typography.caption).foregroundStyle(.secondary).monospacedDigit() }
        }
    }
}

// MARK: - Progress

/// Brand progress ring. `progress == nil` renders an indeterminate rotation.
struct AuroraRing: View {
    var progress: Double?
    var lineWidth: CGFloat = 10
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ZStack {
            Circle().stroke(Theme.Palette.track, lineWidth: lineWidth)
            if progress == nil && !reduceMotion {
                // Indeterminate: rotation is computed from the clock each frame. A
                // `repeatForever` animation started in onAppear leaks into the layout
                // transaction of sibling views and makes AppKit-hosted controls
                // (e.g. the Stop button) move forever, which crashes AppKit's layout.
                TimelineView(.animation) { context in
                    let t = context.date.timeIntervalSinceReferenceDate
                    arc(to: 0.28).rotationEffect(.degrees(-90 + (t.truncatingRemainder(dividingBy: 1.4) / 1.4) * 360))
                }
            } else {
                arc(to: progress.map { CGFloat(max(0.02, min(1, $0))) } ?? 0.28)
                    .rotationEffect(.degrees(-90))
                    .animation(Theme.Motion.standard, value: progress)
            }
        }
        .accessibilityElement()
        .accessibilityLabel("Progress")
        .accessibilityValue(progress.map { "\(Int($0 * 100)) percent" } ?? "In progress")
    }

    private func arc(to end: CGFloat) -> some View {
        Circle()
            .trim(from: 0, to: end)
            .stroke(Theme.Palette.brandAngular, style: StrokeStyle(lineWidth: lineWidth, lineCap: .round))
    }
}

/// Live scan status driven by the engine's progress counters.
struct ScanProgressPanel: View {
    let title: String
    let snapshot: ProgressSnapshot?
    let onCancel: () -> Void

    private var fraction: Double? {
        guard let s = snapshot, s.phaseTotal > 0 else { return nil }
        return Double(s.phaseDone) / Double(s.phaseTotal)
    }

    var body: some View {
        VStack(spacing: Theme.Spacing.lg) {
            AuroraRing(progress: fraction, lineWidth: 9)
                .frame(width: 120, height: 120)
                .overlay {
                    VStack(spacing: 0) {
                        Text(snapshot.map { Formatting.bytes($0.bytes) } ?? "—")
                            .font(Theme.Typography.smallFigure)
                            .contentTransition(.numericText())
                        Text("examined").font(Theme.Typography.caption).foregroundStyle(.secondary)
                    }
                }
            VStack(spacing: Theme.Spacing.xxs) {
                Text(title).font(Theme.Typography.sectionTitle)
                Text(snapshot?.phase.isEmpty == false ? snapshot!.phase : "Starting…")
                    .font(Theme.Typography.body).foregroundStyle(.secondary)
                if let s = snapshot {
                    Text("\(s.files.formatted()) files · \(s.directories.formatted()) folders\(s.errors > 0 ? " · \(s.errors) unreadable" : "")")
                        .font(Theme.Typography.caption).foregroundStyle(.secondary).monospacedDigit()
                    Text(s.currentPath)
                        .font(Theme.Typography.mono).foregroundStyle(.tertiary)
                        .lineLimit(1).truncationMode(.middle)
                        .frame(maxWidth: 460)
                }
            }
            Button("Stop", role: .cancel, action: onCancel)
                .keyboardShortcut(.cancelAction)
        }
        .padding(Theme.Spacing.xl)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

// MARK: - Notices

struct InlineNotice: View {
    enum Kind { case info, warning, error, success }
    let kind: Kind
    let text: String
    var actionTitle: String? = nil
    var action: (() -> Void)? = nil

    private var symbol: String {
        switch kind {
        case .info: "info.circle"
        case .warning: "exclamationmark.triangle"
        case .error: "xmark.octagon"
        case .success: "checkmark.circle"
        }
    }

    private var tint: Color {
        switch kind {
        case .info: Theme.Palette.blue
        case .warning: Theme.Palette.review
        case .error: Theme.Palette.protected
        case .success: Theme.Palette.safe
        }
    }

    var body: some View {
        HStack(alignment: .top, spacing: Theme.Spacing.xs) {
            Image(systemName: symbol).foregroundStyle(tint)
            Text(text).font(Theme.Typography.body).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: Theme.Spacing.xs)
            if let actionTitle, let action {
                Button(actionTitle, action: action).controlSize(.small)
            }
        }
        .padding(Theme.Spacing.sm)
        .background(tint.opacity(0.08), in: RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous).strokeBorder(tint.opacity(0.18)))
        .accessibilityElement(children: .combine)
    }
}

// MARK: - Buttons

struct BrandButtonStyle: ButtonStyle {
    @Environment(\.isEnabled) private var isEnabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: 13, weight: .semibold))
            .foregroundStyle(.white)
            .padding(.horizontal, 18)
            .padding(.vertical, 8)
            .background(
                Capsule().fill(Theme.Palette.brandGradient).opacity(isEnabled ? 1 : 0.4)
            )
            .overlay(Capsule().strokeBorder(.white.opacity(0.18)))
            .scaleEffect(configuration.isPressed ? 0.97 : 1)
            .animation(Theme.Motion.quick, value: configuration.isPressed)
    }
}

extension ButtonStyle where Self == BrandButtonStyle {
    static var brand: BrandButtonStyle { BrandButtonStyle() }
}
