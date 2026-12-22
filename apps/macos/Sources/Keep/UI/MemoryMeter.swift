import SwiftUI
import AppKit
import Darwin

/// The computer's RAM in use, read the way Activity Monitor adds it up:
/// app memory (anonymous pages that are not purgeable), wired and compressed.
/// The whole machine's, not this app's.
struct MemoryReading: Equatable {
    var used: UInt64
    var total: UInt64

    var percent: Double {
        total == 0 ? 0 : min(100, Double(used) / Double(total) * 100)
    }

    /// nil when the kernel does not answer.
    static func now() -> MemoryReading? {
        var stats = vm_statistics64()
        // Counted up to the fields read below, not the whole struct: an SDK
        // newer than the running kernel declares more of it than the kernel
        // fills (104 integers against its 62 on macOS 26), and the kernel
        // logs a larger count as a bug in the caller, at every reading.
        // This is C's HOST_VM_INFO64_REV1_COUNT.
        var count = mach_msg_type_number_t(
            MemoryLayout<vm_statistics64>.offset(of: \.swapped_count)! / MemoryLayout<integer_t>.stride)
        let status = withUnsafeMutablePointer(to: &stats) { pointer in
            pointer.withMemoryRebound(to: integer_t.self, capacity: Int(count)) {
                host_statistics64(mach_host_self(), HOST_VM_INFO64, $0, &count)
            }
        }
        guard status == KERN_SUCCESS else { return nil }
        let page = UInt64(vm_kernel_page_size)
        let pages = UInt64(stats.internal_page_count)
            &- UInt64(stats.purgeable_count)
            &+ UInt64(stats.wire_count)
            &+ UInt64(stats.compressor_page_count)
        return MemoryReading(used: pages * page, total: ProcessInfo.processInfo.physicalMemory)
    }

    /// The bar's colour: the kernel's memory pressure, as Activity Monitor paints it. In use counts the compressed
    /// memory, and a Mac with room to spare passed 75% (pedido de 21/12/2026: "está com bastante memória livre e já está
    /// amarelo"). nil when the kernel does not say.
    static func pressureLevel() -> UsageText.Level? {
        var value: Int32 = 0
        var size = MemoryLayout<Int32>.size
        guard sysctlbyname("kern.memorystatus_vm_pressure_level", &value, &size, nil, 0) == 0 else { return nil }
        return value >= 4 ? .critical : value >= 2 ? .attention : .normal
    }

    /// "11,2 GB", in the reader's language.
    static func gigabytes(_ bytes: UInt64) -> String {
        let formatter = NumberFormatter()
        formatter.locale = Locale(identifier: "pt_BR")
        formatter.minimumFractionDigits = 1
        formatter.maximumFractionDigits = 1
        let value = Double(bytes) / 1_073_741_824
        return (formatter.string(from: NSNumber(value: value)) ?? String(format: "%.1f", value)) + " GB"
    }
}

/// What the memory queue reads, under the bar (pedido de 11/12/2026): the bar counts the RAM in use, the queue the
/// memory still free and the kernel's pressure, which hold new conversations back while the bar still looks roomy.
struct QueueMemory: Equatable {
    /// "pressão em alerta · swap 1,8 GB": sem a memória livre nem o total do swap (pedido de 22/12/2026).
    var reading: String
    /// "2 na fila: pressão de memória em alerta"; nil with nothing waiting.
    var waiting: String?

    /// `keep restauro memoria`'s answer read; nil without a reading.
    init?(_ answer: [String: Any]) {
        let number = { (value: Any?) in (value as? NSNumber)?.uint64Value }
        guard let l = answer["leitura"] as? [String: Any] else { return nil }
        var parts: [String] = []
        switch number(l["pressao"]) ?? 0 {
        case 1: parts.append("pressão normal")
        case 2: parts.append("pressão em alerta")
        case 4...: parts.append("pressão crítica")
        default: break
        }
        if let total = number(l["swapTotal"]), total > 0 {
            parts.append("swap \(MemoryReading.gigabytes(number(l["swapUsado"]) ?? 0))")
        }
        reading = parts.joined(separator: " · ")
        let queued = number(answer["fila"]) ?? 0
        waiting = queued > 0 ? "\(queued) na fila: \(answer["falta"] as? String ?? "abre na próxima rodada")" : nil
    }
}

/// The RAM bar above the AI usage footer: how much of the computer's memory
/// is in use, written in gigabytes beside the bar. Quiet like the footer's
/// bars — amber only when the kernel's pressure is on alert, red when critical.
struct MemoryMeter: View {
    @State private var zoom = GhosttyApp.shared.zoomLevel
    @State private var queue: QueueMemory?

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            TimelineView(.periodic(from: .now, by: 3)) { context in
                if let reading = MemoryReading.now() {
                    content(reading, readAt: context.date)
                }
            }
            if let waiting = queue?.waiting { waitingLine(waiting) }
        }
        .onReceive(NotificationCenter.default.publisher(for: GhosttyApp.textSizeDidChange)) { _ in
            zoom = GhosttyApp.shared.zoomLevel
        }
        // The queue's own reading takes the core a few hundredths of a second: every 10 s, off the main thread.
        .task {
            while !Task.isCancelled {
                queue = await Task.detached(priority: .utility) { TabRestore.memory().flatMap(QueueMemory.init) }.value
                try? await Task.sleep(for: .seconds(10))
            }
        }
    }

    /// "2 na fila: …", under the bar: only while something waits on the memory.
    private func waitingLine(_ waiting: String) -> some View {
        Text(waiting)
            .foregroundStyle(UsageInk.fill(.attention))
            .font(Font(GhosttyApp.shared.tabNameFont))
            .monospacedDigit()
            .lineLimit(2)
            .padding(.horizontal, 17)
            .padding(.top, -3)
            .padding(.bottom, 8)
            .accessibilityIdentifier("memory-waiting")
    }

    /// The reading is taken as the bar is drawn, every 3 s: its age, beside the title, says so — as the phone's
    /// footer says how old the reading it brought from here is (pedido de 10/12/2026: "a atualização do uso de
    /// memória RAM está com delay").
    private func content(_ reading: MemoryReading, readAt: Date) -> some View {
        let level = MemoryReading.pressureLevel() ?? UsageText.level(reading.percent)
        let figures = "\(MemoryReading.gigabytes(reading.used)) / \(MemoryReading.gigabytes(reading.total))"
        let age = UsageText.ago(readAt, now: Date())
        return VStack(alignment: .leading, spacing: 0) {
            Rectangle()
                .fill(UsageInk.wash(0.08))
                .frame(height: 1)
            // The queue's reading on the title's line, and no age: it is read every 3 s (pedido de 22/12/2026: "agora"
            // não serve).
            HStack(spacing: 6) {
                Text("Memória RAM")
                    .lineLimit(1)
                    .fixedSize()
                Spacer(minLength: 4)
                if let queue, !queue.reading.isEmpty {
                    // Smaller before cut: the swap's figure, at its end, is what the line is for (22/12/2026: "swa…").
                    Text(queue.reading)
                        .monospacedDigit()
                        .lineLimit(1)
                        .minimumScaleFactor(0.6)
                        .truncationMode(.head)
                        .help("O que a fila de memória mede para abrir conversas: a pressão do kernel e o swap em uso.")
                }
            }
            .font(Font(GhosttyApp.shared.tabNameFont))
            .foregroundStyle(UsageInk.inkFaint)
            .padding(.horizontal, 17)
            .padding(.top, 7)
            .padding(.bottom, 5)
            HStack(spacing: 6) {
                GeometryReader { space in
                    ZStack(alignment: .leading) {
                        Capsule().fill(UsageInk.wash(0.12))
                        Capsule()
                            .fill(UsageInk.fill(level))
                            .frame(width: max(2, space.size.width * reading.percent / 100))
                    }
                }
                .frame(height: 4)
                Text(figures)
                    .font(Font(GhosttyApp.shared.tabNameFont))
                    .monospacedDigit()
                    .foregroundStyle(level == .normal ? UsageInk.inkResting : UsageInk.fill(level))
                    .lineLimit(1)
                    .fixedSize()
            }
            .frame(height: 16)
            .padding(.horizontal, 17)
            .padding(.bottom, 8)
        }
        // The whole panel is the button, the gap round the bar included.
        .contentShape(Rectangle())
        .onTapGesture { ActivityMonitor.showMemory() }
        .help("Memória RAM do computador em uso (\(Int(reading.percent.rounded()))%), lida \(age), às "
            + "\(readAt.formatted(date: .omitted, time: .standard)). Clique para ver os processos.")
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Memória RAM em uso: \(figures)"
            + (queue.map { "; Fila de memória: \($0.reading)" + ($0.waiting.map { "; \($0)" } ?? "") } ?? ""))
        .accessibilityAddTraits(.isButton)
        .accessibilityAction { ActivityMonitor.showMemory() }
    }
}

/// The system's own Activity Monitor, on its Memory tab: the processes that
/// are using the computer's RAM, most hungry first.
enum ActivityMonitor {
    private static let bundleID = "com.apple.ActivityMonitor"
    private static let memoryTab = 1

    @MainActor
    static func showMemory() {
        let running = NSRunningApplication.runningApplications(withBundleIdentifier: bundleID).first
        // Already on the Memory tab: bring it forward, nothing to restart.
        if let running, selectedTab() == memoryTab {
            running.activate()
            return
        }
        // The app reads its tab when it starts, and offers no way to be told
        // another from outside without Accessibility permission; so the tab is
        // written to its preferences and an open instance is closed first.
        CFPreferencesSetAppValue("SelectedTab" as CFString, memoryTab as CFNumber, bundleID as CFString)
        CFPreferencesAppSynchronize(bundleID as CFString)
        guard let running else { return launch() }
        running.terminate()
        Task { @MainActor in
            for _ in 0..<40 where !running.isTerminated {
                try? await Task.sleep(for: .milliseconds(50))
            }
            if running.isTerminated {
                // It writes its preferences on the way out; the tab is ours again.
                CFPreferencesSetAppValue("SelectedTab" as CFString, memoryTab as CFNumber, bundleID as CFString)
                CFPreferencesAppSynchronize(bundleID as CFString)
            }
            launch()
        }
    }

    private static func selectedTab() -> Int? {
        CFPreferencesAppSynchronize(bundleID as CFString)
        return (CFPreferencesCopyAppValue("SelectedTab" as CFString, bundleID as CFString) as? NSNumber)?.intValue
    }

    @MainActor
    private static func launch() {
        guard let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: bundleID) else { return }
        NSWorkspace.shared.openApplication(at: url, configuration: NSWorkspace.OpenConfiguration())
    }
}

extension GhosttyApp {
    /// The face and size of a tab's name in the sidebar (12.5 points, a quarter
    /// up and at the terminal's zoom), which the footers under the list write
    /// in as well, so everything in the sidebar's column reads as one text.
    var tabNameFont: NSFont { terminalFont(size: 12.5 * textScale) }

    /// The chrome's text is set a quarter above the size it was drawn at: at
    /// 100% it was too small to read (asked for 13/10/2026: "como ficam em 125%").
    static let textBoost = 1.25

    /// What the chrome's text is multiplied by: the zoom, and the boost.
    var textScale: Double { zoomLevel * Self.textBoost }

    /// What the chrome's icons are multiplied by: the zoom, held at 130% so
    /// that the zoom control's percentage still fits its capsule. The icons
    /// are as drawn at 100% (they were right there) and follow the zoom.
    var iconScale: Double { min(zoomLevel, 1.3) }
}
