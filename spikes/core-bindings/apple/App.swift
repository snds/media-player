import SwiftUI

/// Measures the longest gap between main-thread ticks while the checks run.
@MainActor
final class StallMonitor {
    private var timer: DispatchSourceTimer?
    private var last = DispatchTime.now()
    private(set) var worstMs = 0.0
    private let intervalMs = 4.0

    func start() {
        last = .now()
        let t = DispatchSource.makeTimerSource(queue: .main)
        t.schedule(deadline: .now(), repeating: .milliseconds(Int(intervalMs)), leeway: .nanoseconds(0))
        t.setEventHandler { [weak self] in
            MainActor.assumeIsolated {
                guard let self else { return }
                let now = DispatchTime.now()
                let gap = Double(now.uptimeNanoseconds - self.last.uptimeNanoseconds) / 1e6 - self.intervalMs
                self.worstMs = max(self.worstMs, gap)
                self.last = now
            }
        }
        t.resume()
        timer = t
    }

    func stop() { timer?.cancel(); timer = nil }
}

@MainActor
final class Model: ObservableObject {
    @Published var checks: [Check] = []
    @Published var ticks = 0
    @Published var summary = "Running…"
    private var started = false

    func run() async {
        guard !started else { return }
        started = true
        // Skip launch work, then prove live updates reach SwiftUI from a Rust stream.
        try? await Task.sleep(for: .seconds(1))
        let monitor = StallMonitor()
        monitor.start()
        let core = Core()
        let (stream, sub) = coreEvents(core, count: 300, intervalMs: 2)
        for await event in stream {
            if case .progress = event { ticks += 1 }
        }
        _ = sub
        let uiOK = ticks == 300
        print("CHECK \(uiOK ? "PASS" : "FAIL") swiftui-live-updates: \(ticks)/300 @Published updates")
        print(String(format: "STALL during stream to SwiftUI: worst %.1f ms", monitor.worstMs))
        let streamStall = monitor.worstMs

        let results = await Task.detached { await runChecks() }.value
        monitor.stop()
        checks = results
        let failed = results.filter { !$0.passed }.count + (uiOK ? 0 : 1)
        print(String(format: "STALL over all checks (run off main): worst %.1f ms", monitor.worstMs))
        summary = "\(results.count + 1 - failed)/\(results.count + 1) passed · stall \(String(format: "%.1f", streamStall)) ms"
        print("SPIKE-DONE failed=\(failed) total=\(results.count + 1)")
        if CommandLine.arguments.contains("--exit") { exit(failed == 0 ? 0 : 1) }
    }
}

struct SpikeApp: App {
    @StateObject private var model = Model()
    var body: some Scene {
        WindowGroup {
            List {
                Section("UniFFI spike") {
                    Text(model.summary)
                    Text("Live ticks from Rust: \(model.ticks)")
                }
                ForEach(model.checks) { c in
                    Button { } label: {
                        VStack(alignment: .leading) {
                            Text("\(c.passed ? "✅" : "❌") \(c.name)")
                            Text(c.detail).font(.caption)
                        }
                    }
                }
            }
            .task { await model.run() }
        }
    }
}

@main
enum Main {
    static func main() { SpikeApp.main() }
}
