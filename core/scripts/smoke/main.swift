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
    if case let .errorEntry(entry) = try await core.call(request: .describeError(code: "AUTH.TOKEN_REVOKED")) {
        print("catalogue id=\(entry.id) severity=\(entry.severity) fix=\(String(describing: entry.fix!)) adminOnly=\(entry.adminOnly) fromServer=\(entry.fromServer)")
    }
    let requestJson = try String(contentsOfFile: "scripts/smoke/plan-request.json", encoding: .utf8)
    if case let .playbackPlan(p) = try await core.call(request: .planPlayback(requestJson: requestJson)) {
        print("plan status=\(p.status) delivery=\(p.delivery) video=\(p.video) step=\(p.ladderStep) first=\(p.reasons[0].code) alternatives=\(p.alternatives.count)")
    }
    let subsJson = try String(contentsOfFile: "scripts/smoke/plan-subtitle-error.json", encoding: .utf8)
    if case let .playbackPlan(subs) = try await core.call(request: .planPlayback(requestJson: subsJson)), let e = subs.subtitleError {
        let flagged = subs.reasons.first { $0.code == "SUBS.NOT_SHOWN" }!.subtitleError
        print("subtitle error status=\(subs.status) subtitles=\(subs.subtitles) track=\(e.track) why=\(e.why) steps=\(e.nextSteps.count) flagged=\(flagged)")
        for case let .turnSubtitlesOff(choiceJson) in e.nextSteps {
            let before = subsJson.components(separatedBy: "\"choice\":")[0]
            if case let .playbackPlan(off) = try await core.call(request: .planPlayback(requestJson: before + "\"choice\":" + choiceJson + "}")) {
                print("subtitles off status=\(off.status) subtitles=\(off.subtitles) video=\(off.video) audio=\(off.audio) error=\(off.subtitleError != nil)")
            }
        }
    }
    let settingsJson = try String(contentsOfFile: "scripts/smoke/subtitle-settings.json", encoding: .utf8)
    if case let .subtitleSettings(settings) = try await core.call(request: .readSubtitleSettings(settingsJson: settingsJson)) {
        let services = settings.services
        print("settings services=\(services.count) first=\(services[0].id) audio=\(services[0].canSendAudio) second=\(services[1].id) audio=\(services[1].canSendAudio)")
    }
    core.dispatch(action: .player(item: "clip", positionSecs: 0, event: .started))
    core.dispatch(action: .player(item: "clip", positionSecs: 40, event: .paused))
    core.dispatch(action: .player(item: "clip", positionSecs: 40, event: .stopped))
    guard case let .playState(_, clipPosition, _, _, _) = core.snapshot(screen: .playState(item: "clip")) else { fatalError() }
    let logs = core.logsJsonLines()
    let lines = logs.split(separator: "\n")
    let playback = lines.filter { $0.contains("\"target\":\"playback\"") }.count
    print("session position=\(clipPosition) log lines=\(lines.count) playback=\(playback)")
    core.restoreLogs(jsonLines: logs)
    print("restored lines=\(core.logsJsonLines().split(separator: "\n").count)")
    done.signal()
}
done.wait()
