// The same script as smoke.ts and smoke.kt. Prints one line per check.
import Foundation

final class Counter: ChangeListener, @unchecked Sendable {
    var count = 0
    func onChange(changes: [ScreenChange]) { count += changes.count }
}

func play(_ core: CoreHandle) -> String {
    guard case let .playState(_, position, watched, _, inCw) = core.snapshot(screen: .playState(item: "film")) else {
        return "wrong screen"
    }
    let w = watched.map { String($0) } ?? "null"
    return "position=\(position) watched=\(w) continueWatching=\(inCw)"
}

let core = try CoreHandle.start(config: CoreConfig(installId: "smoke", profileId: "p", appVersion: "0", surface: "smoke"))
let counter = Counter()
core.subscribe(listener: counter)
print("abi=\(core.abiVersion())")
core.dispatch(action: .reportProgress(item: "film", positionSecs: 3000))
print("progress \(play(core))")
core.dispatch(action: .reportProgress(item: "film", positionSecs: 1200))
print("rewind \(play(core))")
core.dispatch(action: .markUnwatched(item: "film"))
print("unwatched \(play(core))")
print("changes=\(counter.count)")
guard case let .syncStatus(queued, nearlyFull, _) = core.snapshot(screen: .syncStatus) else { fatalError() }
print("queued=\(queued) nearlyFull=\(nearlyFull)")

let done = DispatchSemaphore(value: 0)
Task {
    if case let .serverAddress(host, port) = try await core.call(request: .validateServerAddress(address: "media.local:8096")) {
        print("address host=\(host) port=\(port)")
    }
    do {
        _ = try await core.call(request: .validateServerAddress(address: "nope"))
    } catch let CoreError.Failed(code, _, _, _, fix) {
        print("error code=\(code) fix=\(String(describing: fix!))")
    }
    let requestJson = try String(contentsOfFile: "scripts/smoke/plan-request.json", encoding: .utf8)
    if case let .playbackPlan(p) = try await core.call(request: .planPlayback(requestJson: requestJson)) {
        print("plan status=\(p.status) delivery=\(p.delivery) video=\(p.video) step=\(p.ladderStep) first=\(p.reasons[0].code) alternatives=\(p.alternatives.count)")
    }
    done.signal()
}
done.wait()
