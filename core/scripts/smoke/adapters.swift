// CORE-127: the generated adapter protocols compile, implemented the way an app would, for a
// device that has nothing ("not supported here" is a valid adapter, core/05 section 1). Prints
// nothing, so the smoke lines stay the same in every language.
import Foundation

private let unknown = FactFlag(state: .unknown, source: .default)

final class NoPlayerEngine: PlayerEngine {
    func capabilities() -> PlayerEngineCaps {
        PlayerEngineCaps(engineId: "none", containers: [], video: [], audio: [], subtitles: [],
                         selectTracks: false, setRate: false)
    }
    func listen(events: AdapterEvents) {}
    func load(request: EngineLoad) throws -> UInt32 { throw AdapterError.Failed(reason: "nothing to play with") }
    func play() throws {}
    func pause() throws {}
    func seek(positionMs: UInt32) throws {}
    func selectAudio(track: String) throws { throw AdapterError.NotSupported }
    func selectSubtitle(track: String?) throws { throw AdapterError.NotSupported }
    func setRate(rate: Float) throws { throw AdapterError.NotSupported }
    func stop() throws {}
}

final class NoDisplayCaps: DisplayCaps {
    func capabilities() -> DisplayCapsReport {
        DisplayCapsReport(control: .noControl, hdrAccepted: [], matchFrameRate: unknown, peakNits: nil)
    }
    func listen(events: AdapterEvents) {}
    func request(request: DisplayRequest) throws -> UInt32 { throw AdapterError.NotSupported }
    func restore() throws {}
}

final class NoAudioOutputCaps: AudioOutputCaps {
    func capabilities() -> AudioOutputReport {
        AudioOutputReport(control: .noControl, route: "speaker", passthrough: [],
                          pcmMaxChannels: FactCount(value: 2, state: .unknown, source: .default),
                          spatial: unknown, matAvailable: unknown)
    }
    func listen(events: AdapterEvents) {}
    func prepare(request: AudioRequest) throws -> UInt32 { throw AdapterError.NotSupported }
}

final class NoMediaSession: MediaSession {
    func capabilities() -> MediaSessionCaps { MediaSessionCaps(nowPlaying: false, commands: []) }
    func listen(events: AdapterEvents) {}
    func publish(now: NowPlaying) throws { throw AdapterError.NotSupported }
    func clear() throws {}
}

final class NoFileStore: FileStore {
    func capabilities() -> FileStoreCaps {
        FileStoreCaps(database: StoreLocation(path: nil, durability: .purgeable),
                      cache: StoreLocation(path: nil, durability: .temporary),
                      downloads: nil, guaranteedKib: 500)
    }
    func listen(events: AdapterEvents) {}
    func freeMib() throws -> UInt32 { 0 }
}

final class NoNetworkAccess: NetworkAccess {
    func capabilities() -> NetworkCaps {
        NetworkCaps(localNetworkPrompt: false, mdns: false, ssdp: false, cleartextLan: false,
                    selfSignedPinning: false, allowedDomains: [])
    }
    func listen(events: AdapterEvents) {}
    func localNetworkStatus() throws -> LocalNetworkStatus { .notNeeded }
    func requestLocalNetwork() throws -> UInt32 { throw AdapterError.NotSupported }
    func reachability() throws -> NetState { NetState(kind: .other, metered: false, constrained: false) }
}

final class NoBackgroundWork: BackgroundWork {
    func capabilities() -> BackgroundCaps { BackgroundCaps(kinds: [], survivesRelaunch: false) }
    func listen(events: AdapterEvents) {}
    func schedule(task: BgTask) throws -> UInt32 { throw AdapterError.NotSupported }
    func cancel(work: UInt32) throws {}
}

final class NoLauncherIntegration: LauncherIntegration {
    func capabilities() -> LauncherCaps { LauncherCaps(hooks: [], deepLinks: false) }
    func listen(events: AdapterEvents) {}
    func publish(feed: BrowseFeed) throws { throw AdapterError.NotSupported }
}

final class NoInputModel: InputModel {
    func capabilities() -> InputCaps {
        InputCaps(dpad: unknown, pointer: unknown, touch: unknown, keyboard: unknown, gamepad: unknown,
                  voiceSearch: unknown, numberKeys: unknown, colorKeys: unknown, mediaKeys: unknown,
                  backKey: unknown, menuKey: unknown)
    }
    func keyMap() throws -> [KeyBinding] { [] }
    func textEntryRoutes() throws -> [TextEntryRoute] { [.onScreenKeyboard] }
}

final class NoA11yBridge: A11yBridge {
    func capabilities() -> A11yCaps { A11yCaps(announce: false, settings: false) }
    func listen(events: AdapterEvents) {}
    func settings() throws -> A11ySettings { throw AdapterError.NotSupported }
    func announce(text: String, politeness: Politeness) throws { throw AdapterError.NotSupported }
}

final class NoNotifications: Notifications {
    func capabilities() -> NotificationCaps { NotificationCaps(local: false, push: .noPush) }
    func notify(notification: LocalNotification) throws { throw AdapterError.NotSupported }
    func cancel(id: String) throws { throw AdapterError.NotSupported }
}

final class NoCastHandoff: CastHandoff {
    func capabilities() -> CastCaps { CastCaps(sender: false, receiver: false, targetKinds: []) }
    func listen(events: AdapterEvents) {}
    func targets() throws -> [CastTarget] { throw AdapterError.NotSupported }
    func send(sessionId: String, targetId: String) throws -> UInt32 { throw AdapterError.NotSupported }
}

final class NoEntitlements: Entitlements {
    func capabilities() -> EntitlementCaps { EntitlementCaps(store: false) }
    func current() throws -> Entitlement { .free }
}

final class LocalTelemetrySink: TelemetrySink {
    func capabilities() -> TelemetryCaps { TelemetryCaps(destination: .localRing) }
    func emit(eventJson: String) throws {}
}

final class NoLifecycle: Lifecycle {
    func capabilities() -> LifecycleCaps { LifecycleCaps(suspendDeadline: false, memoryWarnings: false, osUser: false) }
    // `Started` comes after `listen` returns, never from inside it.
    func listen(events: AdapterEvents) {
        DispatchQueue.global().async {
            events.onEvent(event: .lifecycle(event: .started(cold: true, launchUri: nil)))
        }
    }
}
