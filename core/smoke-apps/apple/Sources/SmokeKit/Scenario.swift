// The shared smoke scenario (CORE-092), the same checks as smoke.ts and the Kotlin app's
// Scenario.kt. Returns one line per check; every binding must return the same lines.
// The smoke scripts compile this file too, next to the generated Swift, where there is no
// AppCore module to import.
#if canImport(AppCore)
    import AppCore
#endif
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

/// Runs every check. `fixtures` is the folder holding the JSON inputs (core/scripts/smoke).
public func runSmokeScenario(fixtures: String) async throws -> [String] {
    var out: [String] = []
    func read(_ name: String) throws -> String {
        try String(contentsOfFile: (fixtures as NSString).appendingPathComponent(name), encoding: .utf8)
    }
    let core = try CoreHandle.start(config: CoreConfig(installId: "smoke", profileId: "p", appVersion: "0", surface: "smoke"))
    let counter = Counter()
    core.subscribe(listener: counter)
    out.append("abi=\(core.abiVersion())")
    core.dispatch(action: .reportProgress(item: "film", positionSecs: 3000))
    out.append("progress \(play(core))")
    core.dispatch(action: .reportProgress(item: "film", positionSecs: 1200))
    out.append("rewind \(play(core))")
    core.dispatch(action: .markUnwatched(item: "film"))
    out.append("unwatched \(play(core))")
    out.append("changes=\(counter.count)")
    guard case let .syncStatus(queued, nearlyFull, _) = core.snapshot(screen: .syncStatus) else {
        return out + ["wrong screen"]
    }
    out.append("queued=\(queued) nearlyFull=\(nearlyFull)")

    if case let .serverAddress(host, port) = try await core.call(request: .validateServerAddress(address: "media.local:8096")) {
        out.append("address host=\(host) port=\(port)")
    }
    do {
        _ = try await core.call(request: .validateServerAddress(address: "nope"))
    } catch let CoreError.Failed(code, _, _, _, fix) {
        out.append("error code=\(code) fix=\(String(describing: fix!))")
    }
    if case let .errorEntry(entry) = try await core.call(request: .describeError(code: "AUTH.TOKEN_REVOKED")) {
        out.append("catalogue id=\(entry.id) severity=\(entry.severity) fix=\(String(describing: entry.fix!)) adminOnly=\(entry.adminOnly) fromServer=\(entry.fromServer)")
    }
    let requestJson = try read("plan-request.json")
    if case let .playbackPlan(p) = try await core.call(request: .planPlayback(requestJson: requestJson)) {
        out.append("plan status=\(p.status) delivery=\(p.delivery) video=\(p.video) step=\(p.ladderStep) first=\(p.reasons[0].code) alternatives=\(p.alternatives.count)")
    }
    let subsJson = try read("plan-subtitle-error.json")
    if case let .playbackPlan(subs) = try await core.call(request: .planPlayback(requestJson: subsJson)), let e = subs.subtitleError {
        let flagged = subs.reasons.first { $0.code == "SUBS.NOT_SHOWN" }!.subtitleError
        out.append("subtitle error status=\(subs.status) subtitles=\(subs.subtitles) track=\(e.track) why=\(e.why) steps=\(e.nextSteps.count) flagged=\(flagged)")
        for case let .turnSubtitlesOff(choiceJson) in e.nextSteps {
            let before = subsJson.components(separatedBy: "\"choice\":")[0]
            if case let .playbackPlan(off) = try await core.call(request: .planPlayback(requestJson: before + "\"choice\":" + choiceJson + "}")) {
                out.append("subtitles off status=\(off.status) subtitles=\(off.subtitles) video=\(off.video) audio=\(off.audio) error=\(off.subtitleError != nil)")
            }
        }
    }
    let settingsJson = try read("subtitle-settings.json")
    if case let .subtitleSettings(settings) = try await core.call(request: .readSubtitleSettings(settingsJson: settingsJson)) {
        let services = settings.services
        out.append("settings services=\(services.count) first=\(services[0].id) audio=\(services[0].canSendAudio) second=\(services[1].id) audio=\(services[1].canSendAudio)")
    }
    core.dispatch(action: .player(item: "clip", positionSecs: 0, event: .started))
    core.dispatch(action: .player(item: "clip", positionSecs: 40, event: .paused))
    core.dispatch(action: .player(item: "clip", positionSecs: 40, event: .stopped))
    guard case let .playState(_, clipPosition, _, _, _) = core.snapshot(screen: .playState(item: "clip")) else {
        return out + ["wrong screen"]
    }
    let logs = core.logsJsonLines()
    let lines = logs.split(separator: "\n")
    let playback = lines.filter { $0.contains("\"target\":\"playback\"") }.count
    out.append("session position=\(clipPosition) log lines=\(lines.count) playback=\(playback)")
    core.restoreLogs(jsonLines: logs)
    out.append("restored lines=\(core.logsJsonLines().split(separator: "\n").count)")
    return out
}
