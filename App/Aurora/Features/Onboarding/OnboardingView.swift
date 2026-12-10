import SwiftUI
import AuroraKit

/// First-run flow: what AURORA does, how it keeps files safe, and which
/// permissions it uses (and what happens without them).
struct OnboardingView: View {
    @Environment(AppModel.self) private var app
    @State private var step = 0

    var body: some View {
        VStack(spacing: 0) {
            Spacer(minLength: Theme.Spacing.lg)
            Group {
                switch step {
                case 0: welcome
                case 1: safety
                default: permissions
                }
            }
            .frame(maxWidth: 560)
            .transition(.opacity.combined(with: .move(edge: .trailing)))
            Spacer(minLength: Theme.Spacing.lg)
            HStack {
                HStack(spacing: 6) {
                    ForEach(0..<3) { i in Circle().fill(i == step ? AnyShapeStyle(Theme.Palette.brandGradient) : AnyShapeStyle(Theme.Palette.track)).frame(width: 7, height: 7) }
                }
                .accessibilityLabel("Step \(step + 1) of 3")
                Spacer()
                if step > 0 { Button("Back") { withAnimation(Theme.Motion.standard) { step -= 1 } } }
                Button(step == 2 ? "Start Using AURORA" : "Continue") {
                    withAnimation(Theme.Motion.standard) {
                        if step == 2 { app.settings.hasCompletedOnboarding = true } else { step += 1 }
                    }
                }
                .buttonStyle(.brand)
                .keyboardShortcut(.defaultAction)
            }
            .padding(Theme.Spacing.lg)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Theme.Palette.canvas)
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in app.refreshPermissions() }
    }

    private var welcome: some View {
        VStack(spacing: Theme.Spacing.lg) {
            ZStack {
                AuroraRing(progress: 1, lineWidth: 12).frame(width: 120, height: 120)
                Image(systemName: "sparkle").font(.system(size: 34, weight: .light))
            }
            Text("AURORA").font(.system(size: 34, weight: .semibold)).tracking(6)
            Text("Your Mac. Perfectly Understood.").font(.title3).foregroundStyle(.secondary)
            Text("AURORA shows what is using your storage and explains every recommendation. It runs entirely on your Mac, needs no account and sends nothing anywhere.")
                .multilineTextAlignment(.center).foregroundStyle(.secondary)
        }
    }

    private var safety: some View {
        VStack(alignment: .leading, spacing: Theme.Spacing.md) {
            Text("How AURORA keeps your files safe").font(Theme.Typography.pageTitle)
            bullet("eye", "Scans only read.", "Nothing changes until you review a list and confirm.")
            bullet("checkmark.shield", "Every item is rated.", "Safe to clean (green) items are regenerable caches matched by a validated rule. Review first (yellow) items are never selected for you. Protected (red) items can't be selected at all.")
            bullet("trash", "Trash, never permanent deletion.", "Items go to the Trash and can be restored from Cleanup History until you empty it.")
            bullet("arrow.triangle.2.circlepath", "Checked twice.", "Right before an item moves, AURORA re-checks it. Anything that changed since the scan is skipped.")
            bullet("lock", "System, keychains, iCloud, Mail, Photos and your keys are off-limits.", "See the full list in Security & Privacy.")
        }
    }

    private var permissions: some View {
        VStack(alignment: .leading, spacing: Theme.Spacing.md) {
            Text("Access").font(Theme.Typography.pageTitle)
            if FolderAccess.isSandboxed {
                Text("This version of AURORA runs in the App Sandbox and can only read folders you choose. Grant access to your home folder to scan caches, logs, large files and duplicates.")
                    .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                HStack {
                    Image(systemName: app.hasFolderAccess ? "checkmark.circle.fill" : "folder.badge.questionmark")
                        .foregroundStyle(app.hasFolderAccess ? Theme.Palette.safe : Theme.Palette.review)
                    Text(app.hasFolderAccess ? "Home folder access granted" : "No folder access yet")
                    Spacer()
                    Button("Choose Home Folder…") { app.requestFolderAccess() }
                }
            } else {
                Text("Without extra permissions, AURORA can scan most of your home folder: caches, logs, Downloads, developer data and apps.")
                    .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            Panel {
                VStack(alignment: .leading, spacing: Theme.Spacing.sm) {
                    HStack {
                        Image(systemName: app.fullDiskAccess == .granted ? "checkmark.circle.fill" : "lock.circle")
                            .foregroundStyle(app.fullDiskAccess == .granted ? Theme.Palette.safe : .secondary)
                        Text("Full Disk Access").font(Theme.Typography.sectionTitle)
                        Spacer()
                        Text(app.fullDiskAccess == .granted ? "Granted" : "Optional").foregroundStyle(.secondary)
                    }
                    Text("macOS protects some folders (Mail, Messages, Safari, some app containers) even from apps you run. Full Disk Access lets AURORA measure them so totals are complete. AURORA still never removes protected data.")
                        .font(Theme.Typography.body).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    Text("Only you can grant it: System Settings › Privacy & Security › Full Disk Access › turn on AURORA. Turn it off there at any time. If you don't grant it, scans skip those folders and say so.")
                        .font(Theme.Typography.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    if app.fullDiskAccess != .granted {
                        Button("Open Privacy & Security") { Finder.openSettings(FullDiskAccess.settingsURL) }
                    }
                }
            }
            Text("AURORA never asks for an administrator password and never runs as root.").font(Theme.Typography.caption).foregroundStyle(.secondary)
        }
    }

    private func bullet(_ symbol: String, _ title: String, _ detail: String) -> some View {
        HStack(alignment: .top, spacing: Theme.Spacing.sm) {
            Image(systemName: symbol).font(.title3).foregroundStyle(Theme.Palette.violet).frame(width: 28)
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(Theme.Typography.body.weight(.semibold))
                Text(detail).font(Theme.Typography.body).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}
