// One SwiftUI home screen for tvOS, iOS and macOS, drawn only from the core's view-state.
import SwiftUI
#if os(macOS)
import AppKit
#endif

func arg(_ name: String, _ fallback: String) -> String {
    let a = CommandLine.arguments
    if let i = a.firstIndex(of: name), i + 1 < a.count { return a[i + 1] }
    return fallback
}
let serverURL = arg("--server", "http://127.0.0.1:8810")
func nowNs() -> UInt64 { DispatchTime.now().uptimeNanoseconds }
func ms(_ ns: UInt64) -> Double { Double(ns) / 1e6 }

final class Bridge: ChangeListener, @unchecked Sendable {
    let handler: @Sendable () -> Void
    init(_ handler: @escaping @Sendable () -> Void) { self.handler = handler }
    func onChanged(screen: ScreenId, version: UInt64) { handler() }
}

/// Longest gap between 4 ms main-thread ticks, same method as CORE-002.
@MainActor
final class StallMonitor {
    private var timer: DispatchSourceTimer?
    private var last: UInt64 = 0
    private(set) var gaps: [Double] = []
    func start() {
        last = nowNs(); gaps = []
        let t = DispatchSource.makeTimerSource(queue: .main)
        t.schedule(deadline: .now(), repeating: .milliseconds(4), leeway: .nanoseconds(0))
        t.setEventHandler { [weak self] in
            MainActor.assumeIsolated {
                guard let self else { return }
                let n = nowNs()
                self.gaps.append(ms(n - self.last) - 4)
                self.last = n
            }
        }
        t.resume(); timer = t
    }
    func stop() -> String {
        timer?.cancel(); timer = nil
        let s = gaps.sorted()
        guard let worst = s.last else { return "no samples" }
        let p99 = s[Int(Double(s.count - 1) * 0.99)]
        return String(format: "worst %.1f ms, p99 %.1f ms, over-16ms %d of %d ticks", worst, p99, s.filter { $0 > 16 }.count, s.count)
    }
}

@MainActor
final class HomeModel: ObservableObject {
    @Published var snap = HomeSnapshot(version: 0, state: HomeState(status: .idle, profile: nil, rails: [], banner: nil))
    @Published var footer = "starting"
    let core = Core(config: CoreConfig(serverUrl: serverURL, scenario: "small"))
    private(set) var events = 0
    var redraws = 0
    private var waiters: [(pred: (HomeSnapshot) -> Bool, cont: CheckedContinuation<Void, Never>)] = []
    private var started = false
    var failed = 0, total = 0

    func attach(_ c: Core) {
        c.subscribe(listener: Bridge { [weak self] in
            Task { @MainActor in self?.changed() }
        })
    }
    func changed() {
        events += 1
        let s = core.snapshot()
        if s.version > snap.version { snap = s }
        let ready = waiters.filter { $0.pred(snap) }
        waiters.removeAll { $0.pred(snap) }
        ready.forEach { $0.cont.resume() }
    }
    func until(_ pred: @escaping (HomeSnapshot) -> Bool) async {
        if pred(snap) { return }
        await withCheckedContinuation { waiters.append((pred, $0)) }
    }
    func check(_ ok: Bool, _ name: String, _ detail: String = "") {
        total += 1; if !ok { failed += 1 }
        print("CHECK \(ok ? "PASS" : "FAIL") \(name) \(detail)")
    }
    func render(_ phase: String) {
        let st = snap.state
        print("RENDER \(phase) status=\(st.status.short) profile=\(st.profile?.name ?? "-") banner=\(st.banner ?? "-")")
        for r in st.rails {
            print("RENDER \(phase) rail=\(r.id)|\(r.title)|\(r.items.count)")
            for c in r.items {
                print("RENDER \(phase) card=\(c.itemId)|\(c.title)|\(c.subtitle ?? "-")|\(c.artColor)|\(c.progress.map { "\($0.percent):\($0.label)" } ?? "-")|\(c.badges.joined(separator: ","))|\(c.primaryLabel)|\(c.context.count)|\(c.a11y)")
            }
        }
        print("DIGEST \(phase) \(core.snapshotDigest())")
    }

    func run() async {
        guard !started else { return }
        started = true
        attach(core)
        try? await Task.sleep(for: .seconds(1)) // Skip launch work.

        // A: first load, through update → effect → fake server → update.
        let t0 = nowNs()
        core.dispatch(action: .start)
        await until { $0.state.status == .fresh || $0.state.status.isFailed }
        guard snap.state.status == .fresh else {
            print("CHECK FAIL load-fresh is the fake server running at \(serverURL)?")
            print("SPIKE-DONE failed=1 total=1")
            exit(1)
        }
        print(String(format: "LOAD dispatch(Start) to Fresh on main: %.1f ms", ms(nowNs() - t0)))
        check(snap.state.rails.map(\.items.count) == [3, 4], "load-fresh", "rails \(snap.state.rails.map(\.items.count))")
        render("A")
        let digestA = core.snapshotDigest()
        let snapA = snap

        // B: a context action from the view-state changes the view-state.
        let dune = snap.state.rails[0].items[0]
        core.dispatch(action: dune.context[0])
        var v = snap.version
        await until { $0.version >= v + 1 }
        check(snap.state.rails[0].items.count == 2, "remove-optimistic")
        render("B")
        let digestB = core.snapshotDigest()
        let snapB = snap

        // C: refresh returns to A byte for byte. The fake server is stateless.
        v = snap.version
        core.dispatch(action: .refresh)
        await until { $0.version >= v + 2 && $0.state.status == .fresh }
        render("C")
        check(core.snapshotDigest() == digestA && digestA != digestB, "refresh-restores-a")

        // D: the primary action of a card, then refresh.
        v = snap.version
        core.dispatch(action: snap.state.rails[1].items[0].primary)
        await until { $0.version >= v + 1 }
        check(snap.state.banner == "Opening Blade Runner 2049", "open-details", snap.state.banner ?? "nil")
        render("D")
        v = snap.version
        core.dispatch(action: .refresh)
        await until { $0.version >= v + 2 && $0.state.status == .fresh }

        // Async calls and error mapping.
        let pong = try? await core.pingServer()
        check(pong == "pong", "async-call", pong ?? "nil")
        let dead = Core(config: CoreConfig(serverUrl: "http://127.0.0.1:8819", scenario: "small"))
        var mapped = false
        do { _ = try await dead.pingServer() } catch CoreError.Unreachable { mapped = true } catch {}
        check(mapped, "async-error-mapped")
        // A dead server is a view-state, not an exception.
        dead.dispatch(action: .start)
        var deadStatus = dead.snapshot().state.status
        for _ in 0..<500 where !deadStatus.isFailed {
            try? await Task.sleep(for: .milliseconds(10))
            deadStatus = dead.snapshot().state.status
        }
        check(deadStatus.isFailed, "server-down-is-view-state", deadStatus.short)

        // Stall: the full loop with SwiftUI redrawing, against a control with no Rust calls.
        let before = events
        let cycles = 100
        let frameMs = 16 // One update per frame, so SwiftUI really redraws each one.
        for round in 1...2 {
            let mon = StallMonitor()
            let r0 = redraws
            mon.start()
            let t1 = nowNs()
            for _ in 0..<cycles {
                v = snap.version
                core.dispatch(action: dune.context[0])
                await until { $0.version >= v + 1 }
                try? await Task.sleep(for: .milliseconds(frameMs))
                core.dispatch(action: .refresh)
                await until { $0.version >= v + 3 && $0.state.status == .fresh }
                try? await Task.sleep(for: .milliseconds(frameMs))
            }
            let perCycle = ms(nowNs() - t1) / Double(cycles)
            let r1 = redraws - r0
            print("STALL rust round \(round): \(mon.stop()); \(String(format: "%.1f", perCycle)) ms per cycle, \(r1) redraws")

            let loading = HomeSnapshot(version: 0, state: HomeState(status: .loading, profile: snapB.state.profile, rails: snapB.state.rails, banner: nil))
            let ctl = StallMonitor()
            let r2 = redraws
            ctl.start()
            for _ in 0..<cycles {
                for s in [snapB, loading, snapA] {
                    snap = s
                    try? await Task.sleep(for: .milliseconds(frameMs))
                }
            }
            print("STALL control round \(round) (same redraws, no Rust): \(ctl.stop()); \(redraws - r2) redraws")
            snap = core.snapshot()
        }
        check(events - before >= cycles * 3, "callback-stream", "\(events - before) events in the rust rounds")

        // Cost of one snapshot on the main thread: this screen, then 6 rails of 20 cards.
        let big = Core(config: CoreConfig(serverUrl: serverURL, scenario: "big"))
        big.dispatch(action: .start)
        while big.snapshot().state.status != .fresh { try? await Task.sleep(for: .milliseconds(5)) }
        for (name, c) in [("small", core), ("big", big)] {
            var times: [Double] = []
            for _ in 0..<500 {
                let t = nowNs()
                let s = c.snapshot()
                times.append(ms(nowNs() - t))
                _ = s.version
            }
            times.sort()
            let cards = c.snapshot().state.rails.reduce(0) { $0 + $1.items.count }
            print(String(format: "SNAPSHOT \(name) \(cards) cards, json \(c.snapshotJson().utf8.count) bytes: mean %.3f ms, p99 %.3f ms, worst %.3f ms", times.reduce(0, +) / 500, times[494], times[499]))
        }

        render("Z")
        footer = "view-state digest \(core.snapshotDigest()) · \(platformName)"
        print("SPIKE-DONE failed=\(failed) total=\(total)")
        #if os(macOS)
        try? await Task.sleep(for: .seconds(1))
        selfShot(ProcessInfo.processInfo.environment["SHOT_PATH"] ?? "") // Not an argument: AppKit treats a bare file path as a document to open and then shows no window.
        if CommandLine.arguments.contains("--exit") { exit(failed == 0 ? 0 : 1) }
        #endif
    }

    #if os(macOS)
    /// Draws the same CardTile views from the live view-state off-screen. cacheDisplay comes
    /// back blank for a Metal-backed SwiftUI window, and screencapture needs a user permission.
    func selfShot(_ path: String) {
        guard !path.isEmpty else { print("SHOT none"); return }
        let st = snap.state
        let page = VStack(alignment: .leading, spacing: 24) {
            HStack { Text("Home").font(.largeTitle.bold()); Spacer(); Text(st.profile?.name ?? "").font(titleFont) }
            ForEach(st.rails, id: \.id) { rail in
                Text(rail.title).font(.title2.bold())
                HStack(alignment: .top, spacing: 24) { ForEach(rail.items, id: \.itemId) { CardTile(card: $0, plainBar: true) } }
            }
            Text(footer).font(smallFont).foregroundStyle(.secondary)
        }.padding(40).frame(width: 1200, alignment: .leading).background(Color.white).environment(\.colorScheme, .light)
        let r = ImageRenderer(content: page)
        r.scale = 2
        guard let cg = r.cgImage else { print("SHOT failed"); return }
        try? NSBitmapImageRep(cgImage: cg).representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: path))
        print("SHOT \(path)")
    }
    #endif
}

extension LoadStatus {
    var short: String {
        switch self {
        case .idle: "Idle"
        case .loading: "Loading"
        case .fresh: "Fresh"
        case .failed: "Failed"
        }
    }
    var isFailed: Bool { if case .failed = self { true } else { false } }
}

#if os(tvOS)
let platformName = "SwiftUI tvOS"; let cardW: CGFloat = 340; let cardH: CGFloat = 190; let titleFont = Font.title3; let smallFont = Font.caption
#elseif os(iOS)
let platformName = "SwiftUI iOS"; let cardW: CGFloat = 200; let cardH: CGFloat = 112; let titleFont = Font.subheadline.bold(); let smallFont = Font.caption2
#else
let platformName = "SwiftUI macOS"; let cardW: CGFloat = 240; let cardH: CGFloat = 134; let titleFont = Font.headline; let smallFont = Font.caption
#endif

struct CardTile: View {
    let card: CardModel
    var plainBar = false // ImageRenderer can't draw ProgressView, so the macOS screenshot uses a plain bar.
    @Environment(\.isFocused) private var focused
    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            ZStack(alignment: .bottomLeading) {
                RoundedRectangle(cornerRadius: 8).fill(Color(hex: card.artColor))
                VStack(alignment: .leading, spacing: 2) {
                    Text(card.badges.joined(separator: " · ")).font(smallFont).foregroundStyle(.white.opacity(0.85))
                    Text(card.title).font(titleFont).foregroundStyle(.white).lineLimit(1)
                }.padding(10)
            }
            .frame(width: cardW, height: cardH)
            if let p = card.progress {
                if plainBar {
                    ZStack(alignment: .leading) {
                        Capsule().fill(.gray.opacity(0.3)).frame(width: cardW, height: 5)
                        Capsule().fill(.blue).frame(width: cardW * Double(p.percent) / 100, height: 5)
                    }
                } else {
                    ProgressView(value: Double(p.percent), total: 100).frame(width: cardW)
                }
                Text("\(p.label) · \(card.primaryLabel)").font(smallFont)
            } else {
                Text("\(card.subtitle ?? "") · \(card.primaryLabel)").font(smallFont)
            }
        }
        .frame(width: cardW, alignment: .leading)
        .accessibilityLabel(card.a11y)
        .onChange(of: focused) { if focused { print("FOCUS \(card.itemId)") } }
    }
}

struct HomeScreen: View {
    @ObservedObject var model: HomeModel
    var body: some View {
        let _ = (model.redraws += 1)
        return ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                HStack {
                    Text("Home").font(.largeTitle.bold())
                    Spacer()
                    Text(model.snap.state.profile?.name ?? "").font(titleFont)
                }
                if let b = model.snap.state.banner { Text(b).font(titleFont).foregroundStyle(.orange) }
                if case let .failed(text, _) = model.snap.state.status { Text(text) }
                ForEach(model.snap.state.rails, id: \.id) { rail in
                    VStack(alignment: .leading, spacing: 8) {
                        Text(rail.title).font(.title2.bold())
                        ScrollView(.horizontal) {
                            LazyHStack(alignment: .top, spacing: 24) {
                                ForEach(rail.items, id: \.itemId) { card in
                                    button(card)
                                }
                            }.padding(.vertical, 12)
                        }
                    }
                }
                Text(model.footer).font(smallFont).foregroundStyle(.secondary)
            }.padding(cardW / 6)
        }
        .platformFrame()
        .task { await model.run() }
    }

    @ViewBuilder func button(_ card: CardModel) -> some View {
        let b = Button { model.core.dispatch(action: card.primary) } label: { CardTile(card: card) }
            .contextMenu {
                ForEach(Array(card.context.enumerated()), id: \.offset) { _, a in
                    Button("Remove from Continue Watching") { model.core.dispatch(action: a) }
                }
            }
        #if os(tvOS)
        b.buttonStyle(.card)
        #else
        b.buttonStyle(.plain)
        #endif
    }
}

extension Color {
    init(hex: String) {
        let v = UInt32(hex.dropFirst(), radix: 16) ?? 0
        self.init(red: Double((v >> 16) & 255) / 255, green: Double((v >> 8) & 255) / 255, blue: Double(v & 255) / 255)
    }
}

struct HomeApp: App {
    @StateObject private var model = HomeModel()
    var body: some Scene { WindowGroup { HomeScreen(model: model) } }
}

@main
enum Main {
    static func main() {
        setvbuf(stdout, nil, _IOLBF, 0)
        HomeApp.main()
    }
}

extension View {
    @ViewBuilder func platformFrame() -> some View {
        #if os(macOS)
        frame(minWidth: 1100, minHeight: 640)
        #else
        self
        #endif
    }
}
