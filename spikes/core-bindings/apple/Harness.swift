// CORE-002 spike harness. Shared by the macOS, iOS and tvOS builds.
import Foundation

struct Check: Identifiable, Sendable {
    let id = UUID()
    let name: String
    let passed: Bool
    let detail: String
}

/// Bridges the Rust callback to an AsyncStream, the shape the plan calls for.
final class StreamListener: EventListener, @unchecked Sendable {
    let continuation: AsyncStream<CoreEvent>.Continuation
    init(_ continuation: AsyncStream<CoreEvent>.Continuation) { self.continuation = continuation }
    func onEvent(event: CoreEvent) {
        continuation.yield(event)
        if case .done = event { continuation.finish() }
    }
}

func coreEvents(_ core: Core, count: UInt32, intervalMs: UInt64) -> (AsyncStream<CoreEvent>, Subscription) {
    var cont: AsyncStream<CoreEvent>.Continuation!
    let stream = AsyncStream<CoreEvent>(bufferingPolicy: .unbounded) { cont = $0 }
    let sub = core.subscribe(count: count, intervalMs: intervalMs, listener: StreamListener(cont))
    return (stream, sub)
}

func ms(_ start: ContinuousClock.Instant) -> Double {
    let d = ContinuousClock.now - start
    return Double(d.components.seconds) * 1000 + Double(d.components.attoseconds) / 1e15
}

func runChecks() async -> [Check] {
    var out: [Check] = []
    func add(_ name: String, _ passed: Bool, _ detail: String) {
        out.append(Check(name: name, passed: passed, detail: detail))
        print("CHECK \(passed ? "PASS" : "FAIL") \(name): \(detail)")
    }
    let core = Core()

    do {
        let item = try await core.fetchItem(id: "abc")
        let ok = item.id == "abc" && item.tags == ["hdr10", "atmos"] && item.rating == 8.5 && item.durationMs == 7_200_000
        add("async-record", ok, "\(item.title), \(item.tags.count) tags")
    } catch { add("async-record", false, "\(error)") }

    do {
        _ = try await core.fetchItem(id: "missing")
        add("error-with-field", false, "no error thrown")
    } catch let CoreError.NotFound(id) {
        add("error-with-field", id == "missing", "NotFound(id: \(id))")
    } catch { add("error-with-field", false, "wrong type: \(error)") }

    do {
        _ = try await core.fetchItem(id: "offline")
        add("error-no-field", false, "no error thrown")
    } catch CoreError.Offline {
        add("error-no-field", true, "Offline")
    } catch { add("error-no-field", false, "wrong type: \(error)") }

    do {
        _ = try await core.fetchItem(id: "server")
        add("error-many-fields", false, "no error thrown")
    } catch let CoreError.Server(code, detail) {
        add("error-many-fields", code == 503 && detail == "busy", "Server(\(code), \(detail))")
    } catch { add("error-many-fields", false, "wrong type: \(error)") }

    do {
        var seqs: [UInt32] = []
        var sawItem = false, sawDone = false
        let (stream, sub) = coreEvents(core, count: 100, intervalMs: 1)
        for await event in stream {
            switch event {
            case .progress(let seq): seqs.append(seq)
            case .item: sawItem = true
            case .done: sawDone = true
            case .failed: break
            }
        }
        _ = sub
        add("callback-stream", seqs == Array(0..<100) && sawItem && sawDone, "\(seqs.count) ordered, item \(sawItem), done \(sawDone)")
    }

    do {
        let box = CountBox()
        let (stream, sub) = coreEvents(core, count: 100_000, intervalMs: 5)
        let reader = Task { for await _ in stream { box.increment() } }
        try? await Task.sleep(for: .milliseconds(100))
        sub.cancel()
        try? await Task.sleep(for: .milliseconds(100))
        let atCancel = box.value
        try? await Task.sleep(for: .milliseconds(200))
        let later = box.value
        reader.cancel()
        add("callback-cancel", atCancel > 0 && later == atCancel && atCancel < 100_000, "stopped at \(atCancel), still \(later) later")
    }

    do {
        let stream = core.openStream(count: 1000)
        var seqs: [UInt32] = []
        while let event = await stream.next() {
            if case .progress(let seq) = event { seqs.append(seq) }
        }
        add("pull-stream", seqs == Array(0..<1000), "\(seqs.count) ordered, ended with nil")
    }

    do {
        // Known UniFFI limit: the Swift bindings never cancel the Rust future.
        // Recorded so a future UniFFI upgrade shows up here. Not a pass or fail.
        let before = core.droppedFutures()
        let task = Task { try await core.slowCall(seconds: 600) }
        try? await Task.sleep(for: .milliseconds(50))
        task.cancel()
        try? await Task.sleep(for: .milliseconds(300))
        let reached = core.droppedFutures() > before
        print("LIMIT swift-task-cancel-alone: \(reached ? "reaches Rust now, recheck the wrapper" : "does not reach Rust")")
    }

    do {
        // The workaround: tie a token to Swift's cancellation handler.
        let token = CancelToken()
        let task = Task {
            try await withTaskCancellationHandler {
                try await core.slowCallCancellable(seconds: 600, token: token)
            } onCancel: {
                token.cancel()
            }
        }
        try? await Task.sleep(for: .milliseconds(50))
        let start = ContinuousClock.now
        task.cancel()
        do {
            try await task.value
            add("async-cancel-with-token", false, "finished without cancelling")
        } catch CoreError.Cancelled {
            add("async-cancel-with-token", ms(start) < 100, String(format: "stopped in %.1f ms", ms(start)))
        } catch { add("async-cancel-with-token", false, "wrong error: \(error)") }
    }

    do {
        do {
            try core.triggerPanic()
            add("panic-is-error", false, "no error thrown")
        } catch {
            add("panic-is-error", true, "caught: \(String(describing: error).prefix(50))")
        }
        let alive = core.ping(value: 1) == 2
        add("alive-after-panic", alive, "core still answers")
    }

    do {
        let start = ContinuousClock.now
        let okCount = await withTaskGroup(of: Bool.self) { group in
            for i in 0..<500 {
                group.addTask { ((try? await core.fetchItem(id: "item-\(i)"))?.id == "item-\(i)") }
            }
            var n = 0
            for await ok in group where ok { n += 1 }
            return n
        }
        add("concurrent-async", okCount == 500, "\(okCount)/500 in \(Int(ms(start))) ms")
    }

    do {
        let start = ContinuousClock.now
        var received = 0
        let (stream, sub) = coreEvents(core, count: 10_000, intervalMs: 0)
        for await _ in stream { received += 1 }
        _ = sub
        let t = ms(start)
        add("stream-throughput", received == 10_002, "\(received) events in \(Int(t)) ms, \(Int(Double(received) / t * 1000)) per s")
    }

    do {
        let n = 100_000
        let start = ContinuousClock.now
        var v: UInt64 = 0
        for _ in 0..<n { v = core.ping(value: v) }
        let t = ms(start)
        add("sync-call-cost", v == UInt64(n), String(format: "%.0f ns per call", t * 1e6 / Double(n)))
    }

    return out
}

final class CountBox: @unchecked Sendable {
    private let lock = NSLock()
    private var n = 0
    func increment() { lock.lock(); n += 1; lock.unlock() }
    var value: Int { lock.lock(); defer { lock.unlock() }; return n }
}
