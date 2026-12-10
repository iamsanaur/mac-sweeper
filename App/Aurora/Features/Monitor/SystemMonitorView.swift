import Charts
import SwiftUI
import AuroraKit

@MainActor
@Observable
final class MonitorModel {
    struct Point: Identifiable {
        let id = UUID()
        let t: Date
        let value: Double
    }

    private(set) var latest: SystemSnapshot?
    private(set) var host: HostInfo?
    private(set) var cpu: [Point] = []
    private(set) var memory: [Point] = []
    private(set) var diskRead: [Point] = []
    private(set) var diskWrite: [Point] = []
    private(set) var battery: BatteryInfo?
    private(set) var thermal: Foundation.ProcessInfo.ThermalState = .nominal
    var processSort: ProcessSort = .cpu
    @ObservationIgnored private var task: Task<Void, Never>?

    enum ProcessSort: String, CaseIterable, Identifiable {
        case cpu = "CPU", memory = "Memory"
        var id: String { rawValue }
    }

    var processes: [ProcessSample] {
        let p = latest?.processes ?? []
        return processSort == .cpu ? p.sorted { $0.cpuPercent > $1.cpuPercent } : p.sorted { $0.memory > $1.memory }
    }

    /// Samples every 2 s only while the monitor screen is visible.
    func start(engine: AuroraEngine?) {
        guard let engine, task == nil else { return }
        task = Task {
            let h = try? await BackgroundOperation().run(qos: .utility) { _ in engine.hostInfo() }
            host = h
            while !Task.isCancelled {
                if let s = try? await BackgroundOperation().run(qos: .utility, { _ in engine.systemSample(topProcesses: 40) }) {
                    append(s)
                }
                battery = BatteryInfo.current()
                thermal = ThermalStatus.current
                try? await Task.sleep(for: .seconds(2))
            }
        }
    }

    func stop() {
        task?.cancel()
        task = nil
    }

    private func append(_ s: SystemSnapshot) {
        latest = s
        let now = Date()
        func push(_ arr: inout [Point], _ v: Double) {
            arr.append(Point(t: now, value: v))
            if arr.count > 90 { arr.removeFirst(arr.count - 90) }
        }
        push(&cpu, Double(s.cpuPercent))
        push(&memory, s.memoryTotal == 0 ? 0 : Double(s.memoryUsed) / Double(s.memoryTotal) * 100)
        push(&diskRead, Double(s.diskReadPerSec))
        push(&diskWrite, Double(s.diskWrittenPerSec))
    }
}

struct SystemMonitorView: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        @Bindable var model = app.monitor
        ScrollView {
            VStack(alignment: .leading, spacing: Theme.Spacing.lg) {
                PageHeader(title: "System Monitor", subtitle: "Live readings from macOS. AURORA doesn't “free” memory or quit processes: macOS manages memory better on its own.")
                    .padding(.horizontal, -Theme.Spacing.page)
                if let s = model.latest {
                    Grid(horizontalSpacing: Theme.Spacing.md, verticalSpacing: Theme.Spacing.md) {
                        GridRow {
                            MetricChart(title: "CPU", value: "\(Int(s.cpuPercent.rounded()))%", caption: String(format: "Load %.2f · %.2f · %.2f", s.load1, s.load5, s.load15), points: model.cpu, maxY: 100, color: Theme.Palette.blue)
                            MetricChart(title: "Memory", value: Formatting.bytes(s.memoryUsed), caption: "of \(Formatting.bytes(s.memoryTotal)) · \(pressure(s.memoryPressureLevel))", points: model.memory, maxY: 100, color: Theme.Palette.violet)
                        }
                        GridRow {
                            MetricChart(title: "Disk read", value: Formatting.bytes(s.diskReadPerSec) + "/s", caption: "Processes visible to your account", points: model.diskRead, maxY: nil, color: Theme.Palette.cyan)
                            MetricChart(title: "Disk write", value: Formatting.bytes(s.diskWrittenPerSec) + "/s", caption: "Approximate", points: model.diskWrite, maxY: nil, color: Theme.Palette.safe)
                        }
                    }
                    HStack(alignment: .top, spacing: Theme.Spacing.md) {
                        Panel {
                            VStack(alignment: .leading, spacing: Theme.Spacing.sm) {
                                SectionTitle(text: "Swap & network")
                                HStack(spacing: Theme.Spacing.lg) {
                                    StatBlock(title: "Swap used", value: Formatting.bytes(s.swapUsed), caption: "of \(Formatting.bytes(s.swapTotal))")
                                    StatBlock(title: "Download", value: Formatting.bytes(s.networkReceivedPerSec) + "/s")
                                    StatBlock(title: "Upload", value: Formatting.bytes(s.networkTransmittedPerSec) + "/s")
                                }
                            }
                        }
                        Panel {
                            VStack(alignment: .leading, spacing: Theme.Spacing.sm) {
                                SectionTitle(text: "Power & temperature")
                                HStack(alignment: .top, spacing: Theme.Spacing.lg) {
                                    StatBlock(title: "Thermal state", value: ThermalStatus.title(model.thermal), caption: ThermalStatus.explanation(model.thermal))
                                    if let b = model.battery {
                                        StatBlock(title: "Battery", value: "\(b.chargePercent)%", caption: b.onACPower ? (b.isCharging ? "Charging" : "On power adapter") : "On battery")
                                        StatBlock(title: "Cycle count", value: b.cycleCount.map(String.init) ?? "—")
                                        StatBlock(title: "Health", value: b.health.map { "\(Int(($0 * 100).rounded()))%" } ?? "—", caption: b.condition ?? "Full-charge vs. design capacity")
                                    } else {
                                        StatBlock(title: "Battery", value: "—", caption: "This Mac has no battery")
                                    }
                                }
                            }
                        }
                    }
                    Panel {
                        VStack(alignment: .leading, spacing: Theme.Spacing.sm) {
                            HStack {
                                SectionTitle(text: "Processes", detail: "\(s.processCount) running · top 40 shown")
                                Picker("Sort", selection: $model.processSort) { ForEach(MonitorModel.ProcessSort.allCases) { Text($0.rawValue).tag($0) } }
                                    .pickerStyle(.segmented).labelsHidden().frame(width: 160)
                            }
                            Table(model.processes) {
                                TableColumn("Name") { p in Text(p.name).lineLimit(1) }
                                TableColumn("PID") { p in Text(String(p.pid)).monospacedDigit().foregroundStyle(.secondary) }.width(60)
                                TableColumn("CPU") { p in Text(String(format: "%.1f%%", p.cpuPercent)).monospacedDigit() }.width(70)
                                TableColumn("Memory") { p in Text(Formatting.bytes(p.memory)).monospacedDigit() }.width(90)
                            }
                            .frame(height: 320)
                            Text("To quit a process, use Activity Monitor. AURORA never terminates processes.").font(Theme.Typography.caption).foregroundStyle(.secondary)
                        }
                    }
                    if let h = model.host {
                        Text("\(h.osName) \(h.osVersion) · \(h.cpuBrand) · \(h.cpuCount) cores · up \(Duration.seconds(Int64(h.uptimeSecs)).formatted(.units(allowed: [.days, .hours, .minutes], width: .abbreviated)))")
                            .font(Theme.Typography.caption).foregroundStyle(.secondary)
                    }
                } else {
                    ProgressView("Reading system metrics…").frame(maxWidth: .infinity, minHeight: 300)
                }
            }
            .padding(.horizontal, Theme.Spacing.page)
            .padding(.bottom, Theme.Spacing.xl)
        }
        .onAppear { model.start(engine: app.engine) }
        .onDisappear { model.stop() }
    }

    private func pressure(_ l: UInt32?) -> String {
        switch l { case 1: "pressure normal"; case 2: "pressure elevated"; case 4: "pressure critical"; default: "pressure n/a" }
    }
}

struct MetricChart: View {
    let title: String
    let value: String
    let caption: String
    let points: [MonitorModel.Point]
    let maxY: Double?
    let color: Color

    var body: some View {
        Panel {
            VStack(alignment: .leading, spacing: Theme.Spacing.xs) {
                StatBlock(title: title, value: value, caption: caption)
                Chart(points) { p in
                    AreaMark(x: .value("Time", p.t), y: .value(title, p.value))
                        .foregroundStyle(LinearGradient(colors: [color.opacity(0.35), color.opacity(0.02)], startPoint: .top, endPoint: .bottom))
                        .interpolationMethod(.monotone)
                    LineMark(x: .value("Time", p.t), y: .value(title, p.value))
                        .foregroundStyle(color)
                        .interpolationMethod(.monotone)
                }
                .chartXAxis(.hidden)
                .chartYAxis(.hidden)
                .chartYScale(domain: 0...(maxY ?? max(1, points.map(\.value).max() ?? 1)))
                .frame(height: 70)
                .accessibilityLabel("\(title) over the last 3 minutes")
            }
        }
    }
}
