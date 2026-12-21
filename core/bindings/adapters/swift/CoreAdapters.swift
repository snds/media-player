// The surface adapter contract v0 (CORE-127, engineering/core/05-surface-adapter-contract.md).
// Copied from the generated core_api.swift by core/scripts/publish_adapters.py. Do not edit.
// For reading: an app builds against the whole generated module, which has these and more.
// Module: the core's Swift package (core-uniffi).

import Foundation

/**
 * Where an adapter sends its events. The core implements it and passes it to
 * `listen`; a second `listen` replaces the first. Never call it from inside a call
 * the core made; any thread is fine.
 */
public protocol AdapterEvents: AnyObject, Sendable {
    func onEvent(event: AdapterEvent)
}

/**
 * Loads, plays, seeks and reports (core/05 section 3.1). Subtitles are drawn by the
 * engine side; the core only selects and times them.
 */
public protocol PlayerEngine: AnyObject, Sendable {
    func capabilities()  -> PlayerEngineCaps
    func listen(events: AdapterEvents)
    /**
     * Returns a work number at once; `WorkDone` when ready to play.
     */
    func load(request: EngineLoad) throws  -> UInt32
    func play() throws
    func pause() throws
    func seek(positionMs: UInt32) throws
    /**
     * Only if `capabilities()` allows choosing tracks.
     */
    func selectAudio(track: String) throws
    /**
     * None turns subtitles off. Only if `capabilities()` allows choosing tracks.
     */
    func selectSubtitle(track: String?) throws
    /**
     * Only if `capabilities()` allows changing the rate.
     */
    func setRate(rate: Float) throws
    func stop() throws
}

/**
 * What the screen accepts, and switching its mode (3.2).
 */
public protocol DisplayCaps: AnyObject, Sendable {
    func capabilities()  -> DisplayCapsReport
    func listen(events: AdapterEvents)
    /**
     * Needs `SeamlessOnly` or `Full`. The outcome comes as `DisplaySwitched`.
     */
    func request(request: DisplayRequest) throws  -> UInt32
    /**
     * Puts back the mode from before. Safe at any time, any number of times, and
     * on every device, even one with no control.
     */
    func restore() throws
}

/**
 * What the audio route accepts (3.3).
 */
public protocol AudioOutputCaps: AnyObject, Sendable {
    func capabilities()  -> AudioOutputReport
    func listen(events: AdapterEvents)
    /**
     * Needs `Passthrough`, or `Exclusive` when asked for. `WorkDone` once ready.
     */
    func prepare(request: AudioRequest) throws  -> UInt32
}

/**
 * Now Playing and the system's media controls (3.4).
 */
public protocol MediaSession: AnyObject, Sendable {
    func capabilities()  -> MediaSessionCaps
    func listen(events: AdapterEvents)
    /**
     * Only if `capabilities()` says the system shows Now Playing.
     */
    func publish(now: NowPlaying) throws
    /**
     * Safe at any time.
     */
    func clear() throws
}

/**
 * Where the core's files go, and how long they last (3.6).
 */
public protocol FileStore: AnyObject, Sendable {
    func capabilities()  -> FileStoreCaps
    func listen(events: AdapterEvents)
    func freeMib() throws  -> UInt32
}

/**
 * The local network and the connection (3.7). HTTP and WebSocket run in the core.
 */
public protocol NetworkAccess: AnyObject, Sendable {
    func capabilities()  -> NetworkCaps
    func listen(events: AdapterEvents)
    func localNetworkStatus() throws  -> LocalNetworkStatus
    /**
     * Only where the OS asks before the app may reach the LAN. `WorkDone` once the
     * person answered, after a `LocalNetworkChanged`.
     */
    func requestLocalNetwork() throws  -> UInt32
    func reachability() throws  -> NetState
}

/**
 * Downloads and sync while the app is not in front (3.8).
 */
public protocol BackgroundWork: AnyObject, Sendable {
    func capabilities()  -> BackgroundCaps
    func listen(events: AdapterEvents)
    /**
     * Needs the task's kind in `kinds`.
     */
    func schedule(task: BgTask) throws  -> UInt32
    /**
     * Safe for work that already ended. Cancelled work sends `WorkFailed`.
     */
    func cancel(work: UInt32) throws
}

/**
 * Home rows, Top Shelf, widgets, and links into the app (3.9).
 */
public protocol LauncherIntegration: AnyObject, Sendable {
    func capabilities()  -> LauncherCaps
    func listen(events: AdapterEvents)
    /**
     * Needs at least one hook.
     */
    func publish(feed: BrowseFeed) throws
}

/**
 * What input exists and what keys mean (3.10). Focus stays in the surface.
 */
public protocol InputModel: AnyObject, Sendable {
    func capabilities()  -> InputCaps
    /**
     * Each code once. A device whose `back_key` is Yes maps a key to `Back`.
     */
    func keyMap() throws  -> [KeyBinding]
    func textEntryRoutes() throws  -> [TextEntryRoute]
}

/**
 * Screen readers and accessibility settings (3.11).
 */
public protocol A11yBridge: AnyObject, Sendable {
    func capabilities()  -> A11yCaps
    func listen(events: AdapterEvents)
    /**
     * Needs `settings`.
     */
    func settings() throws  -> A11ySettings
    /**
     * Needs `announce`.
     */
    func announce(text: String, politeness: Politeness) throws
}

/**
 * Local notifications (3.12). Push registration is reserved.
 */
public protocol Notifications: AnyObject, Sendable {
    func capabilities()  -> NotificationCaps
    /**
     * Needs `local`.
     */
    func notify(notification: LocalNotification) throws
    /**
     * Needs `local`. Safe for an id that isn't showing.
     */
    func cancel(id: String) throws
}

/**
 * Sending playback to another screen (3.13). The receiver side is reserved.
 */
public protocol CastHandoff: AnyObject, Sendable {
    func capabilities()  -> CastCaps
    func listen(events: AdapterEvents)
    /**
     * Needs `sender`. Only kinds `capabilities()` lists.
     */
    func targets() throws  -> [CastTarget]
    /**
     * Needs `sender`. `WorkDone` once the target has it.
     */
    func send(sessionId: String, targetId: String) throws  -> UInt32
}

/**
 * Store purchases, if the business model needs them (3.14).
 */
public protocol Entitlements: AnyObject, Sendable {
    func capabilities()  -> EntitlementCaps
    /**
     * `Free` when there is no store.
     */
    func current() throws  -> Entitlement
}

/**
 * Where telemetry goes: the local ring buffer unless the person opted in (3.15).
 */
public protocol TelemetrySink: AnyObject, Sendable {
    func capabilities()  -> TelemetryCaps
    /**
     * One event from the core's schema, as JSON. Never `NotSupported`.
     */
    func emit(eventJson: String) throws
}

/**
 * Start, foreground, background, suspend, low memory (3.16). Events only.
 */
public protocol Lifecycle: AnyObject, Sendable {
    func capabilities()  -> LifecycleCaps
    /**
     * `Started` comes first, once, even when the app started before `listen`.
     */
    func listen(events: AdapterEvents)
}

public struct A11yCaps: Equatable, Hashable {
    /**
     * `announce` works.
     */
    public var announce: Bool
    /**
     * `settings` works.
     */
    public var settings: Bool
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(
        /**
         * `announce` works.
         */announce: Bool,
        /**
         * `settings` works.
         */settings: Bool) {
        self.announce = announce
        self.settings = settings
    }
}

public struct A11ySettings: Equatable, Hashable {
    public var screenReader: Bool
    public var reduceMotion: Bool
    public var largerText: Bool
    public var boldText: Bool
    public var highContrast: Bool
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(screenReader: Bool, reduceMotion: Bool, largerText: Bool, boldText: Bool, highContrast: Bool) {
        self.screenReader = screenReader
        self.reduceMotion = reduceMotion
        self.largerText = largerText
        self.boldText = boldText
        self.highContrast = highContrast
    }
}

/**
 * Why an adapter call didn't do what was asked. No field may be named `message` (CORE-002).
 */
public enum AdapterError: Swift.Error, Equatable, Hashable, Foundation.LocalizedError {
    /**
     * Not on this device. Only for what `capabilities()` already ruled out.
     */
    case NotSupported
    /**
     * It is supported, but it failed this time.
     */
    case Failed(reason: String
    )
    public var errorDescription: String? {
        String(reflecting: self)
    }
}

/**
 * What an adapter tells the core through [`AdapterEvents`]. Never from inside a call.
 */
public enum AdapterEvent: Equatable, Hashable {
    /**
     * Work that returned `work` moved on. `percent` is 0 to 100 where known.
     */
    case workProgress(work: UInt32, percent: UInt8?
    )
    /**
     * Work that returned `work` finished.
     */
    case workDone(work: UInt32
    )
    /**
     * Work that returned `work` failed. Sent instead of `WorkDone`, never as well.
     */
    case workFailed(work: UInt32, reason: String
    )
    /**
     * `PlayerEngine`: the engine's state changed.
     */
    case engineState(state: EngineState
    )
    /**
     * `PlayerEngine`: where playback is, 1 to 4 times a second while playing.
     */
    case enginePosition(positionMs: UInt32
    )
    /**
     * `PlayerEngine`: the film reached its end. Once per load.
     */
    case engineEnded
    /**
     * `PlayerEngine`: playback stopped with an error.
     */
    case engineError(reason: String
    )
    /**
     * `DisplayCaps`: what the screen accepts changed (hot-plug, a setting). Ask again.
     */
    case displayChanged
    /**
     * `DisplayCaps`: how the switch that returned `work` ended.
     */
    case displaySwitched(work: UInt32, outcome: SwitchOutcome
    )
    /**
     * `AudioOutputCaps`: the audio route changed. Ask `capabilities()` again.
     */
    case audioRouteChanged(route: String
    )
    /**
     * `MediaSession`: the system asked for this, from a remote, headset or lock screen.
     * `position_ms` comes with `SeekTo`.
     */
    case mediaCommand(command: MediaCommandKind, positionMs: UInt32?
    )
    /**
     * `FileStore`: free space ran low.
     */
    case lowSpace(freeMib: UInt32
    )
    /**
     * `NetworkAccess`: the local-network permission changed.
     */
    case localNetworkChanged(status: LocalNetworkStatus
    )
    /**
     * `NetworkAccess`: the connection changed.
     */
    case networkChanged(state: NetState
    )
    /**
     * `LauncherIntegration`: the app was opened at this link.
     */
    case deepLink(uri: String
    )
    /**
     * `A11yBridge`: an accessibility setting changed.
     */
    case a11ySettingsChanged(settings: A11ySettings
    )
    /**
     * `CastHandoff`: the targets in reach changed.
     */
    case castTargetsChanged(targets: [CastTarget]
    )
    /**
     * `Lifecycle`: the app's life moved on.
     */
    case lifecycle(event: LifecycleEvent
    )
}

public enum AudioControl: UInt8, Equatable, Hashable {
    /**
     * The app can't choose; the TV or OS decides.
     */
    case noControl = 1
    /**
     * The app can send compressed audio through.
     */
    case passthrough = 2
    /**
     * The app can take the device for itself (WASAPI exclusive) as well.
     */
    case exclusive = 3
}

/**
 * What the audio route accepts now.
 */
public struct AudioOutputReport: Equatable, Hashable {
    public var control: AudioControl
    /**
     * For example `hdmi`, `speaker`, `bluetooth`.
     */
    public var route: String
    /**
     * Formats that pass through untouched: `ac3`, `eac3`, `truehd`, `dtsHdMa`, `mat` …
     */
    public var passthrough: [FactName]
    public var pcmMaxChannels: FactCount
    public var spatial: FactFlag
    public var matAvailable: FactFlag
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(control: AudioControl,
        /**
         * For example `hdmi`, `speaker`, `bluetooth`.
         */route: String,
        /**
         * Formats that pass through untouched: `ac3`, `eac3`, `truehd`, `dtsHdMa`, `mat` …
         */passthrough: [FactName], pcmMaxChannels: FactCount, spatial: FactFlag, matAvailable: FactFlag) {
        self.control = control
        self.route = route
        self.passthrough = passthrough
        self.pcmMaxChannels = pcmMaxChannels
        self.spatial = spatial
        self.matAvailable = matAvailable
    }
}

public struct AudioRequest: Equatable, Hashable {
    /**
     * Formats to pass through, from `AudioOutputReport::passthrough`.
     */
    public var passthrough: [String]
    /**
     * Take the device for this app alone. Needs `AudioControl::Exclusive`.
     */
    public var exclusive: Bool
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(
        /**
         * Formats to pass through, from `AudioOutputReport::passthrough`.
         */passthrough: [String],
        /**
         * Take the device for this app alone. Needs `AudioControl::Exclusive`.
         */exclusive: Bool) {
        self.passthrough = passthrough
        self.exclusive = exclusive
    }
}

public struct BackgroundCaps: Equatable, Hashable {
    /**
     * Kinds the device can run while the app is not in front. Empty on tvOS and TV web.
     */
    public var kinds: [BgKind]
    /**
     * Outcomes still arrive after the app is relaunched.
     */
    public var survivesRelaunch: Bool
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(
        /**
         * Kinds the device can run while the app is not in front. Empty on tvOS and TV web.
         */kinds: [BgKind],
        /**
         * Outcomes still arrive after the app is relaunched.
         */survivesRelaunch: Bool) {
        self.kinds = kinds
        self.survivesRelaunch = survivesRelaunch
    }
}

public enum BgKind: UInt8, Equatable, Hashable {
    case download = 1
    case syncPush = 2
    case housekeeping = 3
}

public struct BgTask: Equatable, Hashable {
    public var kind: BgKind
    public var wifiOnly: Bool
    public var charging: Bool
    /**
     * Milliseconds from now.
     */
    public var deadlineMs: UInt32?
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(kind: BgKind, wifiOnly: Bool, charging: Bool,
        /**
         * Milliseconds from now.
         */deadlineMs: UInt32?) {
        self.kind = kind
        self.wifiOnly = wifiOnly
        self.charging = charging
        self.deadlineMs = deadlineMs
    }
}

/**
 * The core's single feed (core/01 section 2.1). The adapter trims it to each hook's limit.
 */
public struct BrowseFeed: Equatable, Hashable {
    public var rows: [BrowseRow]
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(rows: [BrowseRow]) {
        self.rows = rows
    }
}

public struct BrowseItem: Equatable, Hashable {
    public var id: String
    public var title: String
    public var imageUrl: String?
    /**
     * 0.0 to 1.0, for Continue Watching.
     */
    public var progress: Float?
    public var deepLink: String
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(id: String, title: String, imageUrl: String?,
        /**
         * 0.0 to 1.0, for Continue Watching.
         */progress: Float?, deepLink: String) {
        self.id = id
        self.title = title
        self.imageUrl = imageUrl
        self.progress = progress
        self.deepLink = deepLink
    }
}

public struct BrowseRow: Equatable, Hashable {
    public var kind: BrowseRowKind
    public var items: [BrowseItem]
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(kind: BrowseRowKind, items: [BrowseItem]) {
        self.kind = kind
        self.items = items
    }
}

public enum BrowseRowKind: UInt8, Equatable, Hashable {
    case continueWatching = 1
    case recentlyAdded = 2
    case upNext = 3
}

public struct CastCaps: Equatable, Hashable {
    /**
     * `targets` and `send` work.
     */
    public var sender: Bool
    /**
     * Other devices can hand playback to this one.
     */
    public var receiver: Bool
    /**
     * Kinds of target this device can send to.
     */
    public var targetKinds: [CastTargetKind]
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(
        /**
         * `targets` and `send` work.
         */sender: Bool,
        /**
         * Other devices can hand playback to this one.
         */receiver: Bool,
        /**
         * Kinds of target this device can send to.
         */targetKinds: [CastTargetKind]) {
        self.sender = sender
        self.receiver = receiver
        self.targetKinds = targetKinds
    }
}

public struct CastTarget: Equatable, Hashable {
    public var id: String
    public var name: String
    /**
     * So the decision uses the right fixed limits (core/02 section 2.4).
     */
    public var kind: CastTargetKind
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(id: String, name: String,
        /**
         * So the decision uses the right fixed limits (core/02 section 2.4).
         */kind: CastTargetKind) {
        self.id = id
        self.name = name
        self.kind = kind
    }
}

public enum CastTargetKind: UInt8, Equatable, Hashable {
    /**
     * One of our own apps, through a server session.
     */
    case ourApp = 1
    case castReceiver = 2
    case airPlayReceiver = 3
}

/**
 * What the screen accepts now.
 */
public struct DisplayCapsReport: Equatable, Hashable {
    public var control: DisplayControl
    /**
     * HDR formats the screen accepts now, such as `hdr10`, `hlg`, `dolbyVision`.
     */
    public var hdrAccepted: [FactName]
    /**
     * The person's "match frame rate" setting, or the platform's.
     */
    public var matchFrameRate: FactFlag
    public var peakNits: FactCount?
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(control: DisplayControl,
        /**
         * HDR formats the screen accepts now, such as `hdr10`, `hlg`, `dolbyVision`.
         */hdrAccepted: [FactName],
        /**
         * The person's "match frame rate" setting, or the platform's.
         */matchFrameRate: FactFlag, peakNits: FactCount?) {
        self.control = control
        self.hdrAccepted = hdrAccepted
        self.matchFrameRate = matchFrameRate
        self.peakNits = peakNits
    }
}

/**
 * How far the app may change the display mode.
 */
public enum DisplayControl: UInt8, Equatable, Hashable {
    /**
     * Not at all.
     */
    case noControl = 1
    /**
     * The TV follows the content by itself (webOS, Tizen). The core skips the switch.
     */
    case automatic = 2
    /**
     * Only switches that don't blank the screen.
     */
    case seamlessOnly = 3
    case full = 4
}

/**
 * The mode the core wants for this film.
 */
public struct DisplayRequest: Equatable, Hashable {
    /**
     * Frames per 1000 seconds, so 23.976 fps is 23976.
     */
    public var frameRateMilli: UInt32?
    /**
     * `sdr`, `hdr10`, `hlg` or `dolbyVision`.
     */
    public var dynamicRange: String?
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(
        /**
         * Frames per 1000 seconds, so 23.976 fps is 23976.
         */frameRateMilli: UInt32?,
        /**
         * `sdr`, `hdr10`, `hlg` or `dolbyVision`.
         */dynamicRange: String?) {
        self.frameRateMilli = frameRateMilli
        self.dynamicRange = dynamicRange
    }
}

public enum Durability: UInt8, Equatable, Hashable {
    /**
     * Kept until the app removes it.
     */
    case durable = 1
    /**
     * The OS may remove it when space runs low (tvOS Caches).
     */
    case purgeable = 2
    /**
     * Gone at the next start, or sooner.
     */
    case temporary = 3
}

/**
 * What to play, and from where in it.
 */
public struct EngineLoad: Equatable, Hashable {
    public var url: String
    public var startMs: UInt32
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(url: String, startMs: UInt32) {
        self.url = url
        self.startMs = startMs
    }
}

public enum EngineState: UInt8, Equatable, Hashable {
    case idle = 1
    case loading = 2
    case ready = 3
    case playing = 4
    case paused = 5
    case buffering = 6
    case ended = 7
    case failed = 8
}

public enum Entitlement: Equatable, Hashable {
    case free
    case paid(productId: String
    )
}

public struct EntitlementCaps: Equatable, Hashable {
    /**
     * A store is wired up. False by default: free, nothing to buy.
     */
    public var store: Bool
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(
        /**
         * A store is wired up. False by default: free, nothing to buy.
         */store: Bool) {
        self.store = store
    }
}

/**
 * A number about the hardware, such as the most PCM channels or the peak brightness.
 */
public struct FactCount: Equatable, Hashable {
    public var value: UInt32
    public var state: FactState
    public var source: FactSource
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(value: UInt32, state: FactState, source: FactSource) {
        self.value = value
        self.state = state
        self.source = source
    }
}

/**
 * A yes-or-no fact about the hardware.
 */
public struct FactFlag: Equatable, Hashable {
    public var state: FactState
    public var source: FactSource
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(state: FactState, source: FactSource) {
        self.state = state
        self.source = source
    }
}

/**
 * One named thing the hardware may accept, such as `hdr10` or `eac3`, in the core's
 * capability names (core/02 section 2.1), camelCase.
 */
public struct FactName: Equatable, Hashable {
    public var name: String
    public var state: FactState
    public var source: FactSource
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(name: String, state: FactState, source: FactSource) {
        self.name = name
        self.state = state
        self.source = source
    }
}

/**
 * Where a fact came from, weakest first (core/02 section 2.2).
 */
public enum FactSource: UInt8, Equatable, Hashable {
    /**
     * Nobody checked; the platform's usual answer.
     */
    case `default` = 1
    /**
     * The device was asked at run time.
     */
    case probe = 2
    /**
     * The core's table of known models.
     */
    case modelTable = 3
    /**
     * The person set it by hand.
     */
    case userOverride = 4
}

/**
 * Whether a fact holds (core/02 section 2).
 */
public enum FactState: UInt8, Equatable, Hashable {
    case yes = 1
    case no = 2
    /**
     * Nobody could tell. What that means for a decision is the core's call.
     */
    case unknown = 3
}

public struct FileStoreCaps: Equatable, Hashable {
    public var database: StoreLocation
    public var cache: StoreLocation
    /**
     * None where the app can't keep downloads.
     */
    public var downloads: StoreLocation?
    /**
     * Space that is never purged, in KiB, where the platform caps it (tvOS about 500).
     */
    public var guaranteedKib: UInt32?
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(database: StoreLocation, cache: StoreLocation,
        /**
         * None where the app can't keep downloads.
         */downloads: StoreLocation?,
        /**
         * Space that is never purged, in KiB, where the platform caps it (tvOS about 500).
         */guaranteedKib: UInt32?) {
        self.database = database
        self.cache = cache
        self.downloads = downloads
        self.guaranteedKib = guaranteedKib
    }
}

/**
 * What input the device has.
 */
public struct InputCaps: Equatable, Hashable {
    public var dpad: FactFlag
    public var pointer: FactFlag
    public var touch: FactFlag
    public var keyboard: FactFlag
    public var gamepad: FactFlag
    public var voiceSearch: FactFlag
    public var numberKeys: FactFlag
    public var colorKeys: FactFlag
    public var mediaKeys: FactFlag
    public var backKey: FactFlag
    public var menuKey: FactFlag
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(dpad: FactFlag, pointer: FactFlag, touch: FactFlag, keyboard: FactFlag, gamepad: FactFlag, voiceSearch: FactFlag, numberKeys: FactFlag, colorKeys: FactFlag, mediaKeys: FactFlag, backKey: FactFlag, menuKey: FactFlag) {
        self.dpad = dpad
        self.pointer = pointer
        self.touch = touch
        self.keyboard = keyboard
        self.gamepad = gamepad
        self.voiceSearch = voiceSearch
        self.numberKeys = numberKeys
        self.colorKeys = colorKeys
        self.mediaKeys = mediaKeys
        self.backKey = backKey
        self.menuKey = menuKey
    }
}

/**
 * What a key means to the core.
 */
public enum InputVerb: UInt8, Equatable, Hashable {
    case up = 1
    case down = 2
    case left = 3
    case right = 4
    case select = 5
    case back = 6
    case menu = 7
    case playPause = 8
    case play = 9
    case pause = 10
    case stop = 11
    case fastForward = 12
    case rewind = 13
    case next = 14
    case previous = 15
    case search = 16
}

/**
 * One platform key code and what it means (webOS Back 461, Tizen Back 10009 …).
 */
public struct KeyBinding: Equatable, Hashable {
    public var code: UInt32
    public var verb: InputVerb
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(code: UInt32, verb: InputVerb) {
        self.code = code
        self.verb = verb
    }
}

public struct LauncherCaps: Equatable, Hashable {
    /**
     * Empty when the device has none; `publish` then answers `NotSupported`.
     */
    public var hooks: [LauncherHook]
    /**
     * The app can be opened at a link (`DeepLink` events).
     */
    public var deepLinks: Bool
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(
        /**
         * Empty when the device has none; `publish` then answers `NotSupported`.
         */hooks: [LauncherHook],
        /**
         * The app can be opened at a link (`DeepLink` events).
         */deepLinks: Bool) {
        self.hooks = hooks
        self.deepLinks = deepLinks
    }
}

/**
 * One place outside the app that shows the core's feed: Top Shelf, Engage, a widget …
 */
public struct LauncherHook: Equatable, Hashable {
    public var name: String
    /**
     * The most items it shows, where it has a limit (Engage 5, Smart Hub 40).
     */
    public var maxItems: UInt32?
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(name: String,
        /**
         * The most items it shows, where it has a limit (Engage 5, Smart Hub 40).
         */maxItems: UInt32?) {
        self.name = name
        self.maxItems = maxItems
    }
}

public struct LifecycleCaps: Equatable, Hashable {
    /**
     * `Suspending` comes with a real deadline.
     */
    public var suspendDeadline: Bool
    public var memoryWarnings: Bool
    /**
     * `OsUserChanged` comes (tvOS, Google TV).
     */
    public var osUser: Bool
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(
        /**
         * `Suspending` comes with a real deadline.
         */suspendDeadline: Bool, memoryWarnings: Bool,
        /**
         * `OsUserChanged` comes (tvOS, Google TV).
         */osUser: Bool) {
        self.suspendDeadline = suspendDeadline
        self.memoryWarnings = memoryWarnings
        self.osUser = osUser
    }
}

public enum LifecycleEvent: Equatable, Hashable {
    /**
     * Always the first event after `listen`, once.
     */
    case started(cold: Bool, launchUri: String?
    )
    case foreground
    case background
    /**
     * The app is about to be suspended. Persist before `deadline_ms` from now.
     */
    case suspending(deadlineMs: UInt32
    )
    /**
     * 1 is a hint, 3 is about to be killed.
     */
    case memoryWarning(level: UInt8
    )
    case terminating
    case osUserChanged(id: String
    )
    case appUpdated(from: String, to: String
    )
    /**
     * Locale or size class changed.
     */
    case configChanged
}

public enum LocalNetworkStatus: UInt8, Equatable, Hashable {
    /**
     * This platform has no such permission.
     */
    case notNeeded = 1
    case notAsked = 2
    case granted = 3
    case denied = 4
}

public struct LocalNotification: Equatable, Hashable {
    /**
     * The app's own id. A second `notify` with the same id replaces the first.
     */
    public var id: String
    public var title: String
    public var body: String
    public var deepLink: String?
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(
        /**
         * The app's own id. A second `notify` with the same id replaces the first.
         */id: String, title: String, body: String, deepLink: String?) {
        self.id = id
        self.title = title
        self.body = body
        self.deepLink = deepLink
    }
}

public enum MediaCommandKind: UInt8, Equatable, Hashable {
    case play = 1
    case pause = 2
    case togglePlayPause = 3
    case stop = 4
    case next = 5
    case previous = 6
    case skipForward = 7
    case skipBackward = 8
    case seekTo = 9
}

public struct MediaSessionCaps: Equatable, Hashable {
    /**
     * The system shows Now Playing (`publish` works).
     */
    public var nowPlaying: Bool
    /**
     * The commands the system can send. Empty when there are none.
     */
    public var commands: [MediaCommandKind]
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(
        /**
         * The system shows Now Playing (`publish` works).
         */nowPlaying: Bool,
        /**
         * The commands the system can send. Empty when there are none.
         */commands: [MediaCommandKind]) {
        self.nowPlaying = nowPlaying
        self.commands = commands
    }
}

public enum NetKind: UInt8, Equatable, Hashable {
    case offline = 1
    case wifi = 2
    case ethernet = 3
    case cellular = 4
    case other = 5
}

public struct NetState: Equatable, Hashable {
    public var kind: NetKind
    public var metered: Bool
    /**
     * Low Data Mode, Data Saver and the like.
     */
    public var constrained: Bool
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(kind: NetKind, metered: Bool,
        /**
         * Low Data Mode, Data Saver and the like.
         */constrained: Bool) {
        self.kind = kind
        self.metered = metered
        self.constrained = constrained
    }
}

public struct NetworkCaps: Equatable, Hashable {
    /**
     * The OS asks the person before the app may reach the LAN (`request_local_network`).
     */
    public var localNetworkPrompt: Bool
    public var mdns: Bool
    public var ssdp: Bool
    /**
     * Plain HTTP to LAN addresses is allowed.
     */
    public var cleartextLan: Bool
    /**
     * A self-signed server certificate can be pinned.
     */
    public var selfSignedPinning: Bool
    /**
     * Domains the platform limits the app to (Vega manifest). Empty means no limit.
     */
    public var allowedDomains: [String]
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(
        /**
         * The OS asks the person before the app may reach the LAN (`request_local_network`).
         */localNetworkPrompt: Bool, mdns: Bool, ssdp: Bool,
        /**
         * Plain HTTP to LAN addresses is allowed.
         */cleartextLan: Bool,
        /**
         * A self-signed server certificate can be pinned.
         */selfSignedPinning: Bool,
        /**
         * Domains the platform limits the app to (Vega manifest). Empty means no limit.
         */allowedDomains: [String]) {
        self.localNetworkPrompt = localNetworkPrompt
        self.mdns = mdns
        self.ssdp = ssdp
        self.cleartextLan = cleartextLan
        self.selfSignedPinning = selfSignedPinning
        self.allowedDomains = allowedDomains
    }
}

public struct NotificationCaps: Equatable, Hashable {
    /**
     * `notify` and `cancel` work.
     */
    public var local: Bool
    public var push: PushChannel
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(
        /**
         * `notify` and `cancel` work.
         */local: Bool, push: PushChannel) {
        self.local = local
        self.push = push
    }
}

/**
 * The one Now Playing model the core sends. The adapter maps it.
 */
public struct NowPlaying: Equatable, Hashable {
    public var title: String
    public var subtitle: String?
    public var artworkUrl: String?
    public var positionMs: UInt32
    public var durationMs: UInt32?
    /**
     * 1.0 is normal speed, 0.0 is paused.
     */
    public var rate: Float
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(title: String, subtitle: String?, artworkUrl: String?, positionMs: UInt32, durationMs: UInt32?,
        /**
         * 1.0 is normal speed, 0.0 is paused.
         */rate: Float) {
        self.title = title
        self.subtitle = subtitle
        self.artworkUrl = artworkUrl
        self.positionMs = positionMs
        self.durationMs = durationMs
        self.rate = rate
    }
}

/**
 * What one playback engine can do (core/02 section 2.1). Lists leave out what is No.
 */
public struct PlayerEngineCaps: Equatable, Hashable {
    /**
     * For example `avplayer`, `media3` or `libmpv`.
     */
    public var engineId: String
    public var containers: [FactName]
    public var video: [FactName]
    public var audio: [FactName]
    public var subtitles: [FactName]
    /**
     * `select_audio` and `select_subtitle` work.
     */
    public var selectTracks: Bool
    /**
     * `set_rate` works.
     */
    public var setRate: Bool
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(
        /**
         * For example `avplayer`, `media3` or `libmpv`.
         */engineId: String, containers: [FactName], video: [FactName], audio: [FactName], subtitles: [FactName],
        /**
         * `select_audio` and `select_subtitle` work.
         */selectTracks: Bool,
        /**
         * `set_rate` works.
         */setRate: Bool) {
        self.engineId = engineId
        self.containers = containers
        self.video = video
        self.audio = audio
        self.subtitles = subtitles
        self.selectTracks = selectTracks
        self.setRate = setRate
    }
}

public enum Politeness: UInt8, Equatable, Hashable {
    /**
     * Waits for the screen reader to finish.
     */
    case polite = 1
    /**
     * Interrupts it.
     */
    case assertive = 2
}

public enum PushChannel: UInt8, Equatable, Hashable {
    case noPush = 1
    case apns = 2
    case fcm = 3
    case webPush = 4
}

public struct StoreLocation: Equatable, Hashable {
    /**
     * A folder, or none where the host gives a key-value store instead (web).
     */
    public var path: String?
    public var durability: Durability
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(
        /**
         * A folder, or none where the host gives a key-value store instead (web).
         */path: String?, durability: Durability) {
        self.path = path
        self.durability = durability
    }
}

public enum SwitchOutcome: Equatable, Hashable {
    case done(tookMs: UInt32
    )
    case declined(reason: String
    )
    case timedOut
}

public struct TelemetryCaps: Equatable, Hashable {
    public var destination: TelemetryDestination
    // Default memberwise initializers are never public by default, so we
    // declare one manually.
    public init(destination: TelemetryDestination) {
        self.destination = destination
    }
}

public enum TelemetryDestination: UInt8, Equatable, Hashable {
    /**
     * The local ring buffer only. The default.
     */
    case localRing = 1
    /**
     * The person opted in: their own server.
     */
    case userServer = 2
    /**
     * The owner chose our cloud as well.
     */
    case ownerCloud = 3
}

public enum TextEntryRoute: UInt8, Equatable, Hashable {
    case onScreenKeyboard = 1
    /**
     * Continuity Keyboard and the like.
     */
    case platformKeyboard = 2
    /**
     * The phone remote (`remote` crate).
     */
    case phoneRemote = 3
    case voiceDictation = 4
}
