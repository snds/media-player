// The surface adapter contract v0 (CORE-127, engineering/core/05-surface-adapter-contract.md).
// Copied from the generated core_api.kt by core/scripts/publish_adapters.py. Do not edit.
// For reading: an app builds against the whole generated module, which has these and more.

package uniffi.core_api

/**
 * Where an adapter sends its events. The core implements it and passes it to
 * `listen`; a second `listen` replaces the first. Never call it from inside a call
 * the core made; any thread is fine.
 */
public interface AdapterEvents {
    fun `onEvent`(`event`: AdapterEvent)
    companion object
}

/**
 * Loads, plays, seeks and reports (core/05 section 3.1). Subtitles are drawn by the
 * engine side; the core only selects and times them.
 */
public interface PlayerEngine {
    fun `capabilities`(): PlayerEngineCaps
    fun `listen`(`events`: AdapterEvents)
    /**
     * Returns a work number at once; `WorkDone` when ready to play.
     */
    fun `load`(`request`: EngineLoad): kotlin.UInt
    fun `play`()
    fun `pause`()
    fun `seek`(`positionMs`: kotlin.UInt)
    /**
     * Only if `capabilities()` allows choosing tracks.
     */
    fun `selectAudio`(`track`: kotlin.String)
    /**
     * None turns subtitles off. Only if `capabilities()` allows choosing tracks.
     */
    fun `selectSubtitle`(`track`: kotlin.String?)
    /**
     * Only if `capabilities()` allows changing the rate.
     */
    fun `setRate`(`rate`: kotlin.Float)
    fun `stop`()
    companion object
}

/**
 * What the screen accepts, and switching its mode (3.2).
 */
public interface DisplayCaps {
    fun `capabilities`(): DisplayCapsReport
    fun `listen`(`events`: AdapterEvents)
    /**
     * Needs `SeamlessOnly` or `Full`. The outcome comes as `DisplaySwitched`.
     */
    fun `request`(`request`: DisplayRequest): kotlin.UInt
    /**
     * Puts back the mode from before. Safe at any time, any number of times, and
     * on every device, even one with no control.
     */
    fun `restore`()
    companion object
}

/**
 * What the audio route accepts (3.3).
 */
public interface AudioOutputCaps {
    fun `capabilities`(): AudioOutputReport
    fun `listen`(`events`: AdapterEvents)
    /**
     * Needs `Passthrough`, or `Exclusive` when asked for. `WorkDone` once ready.
     */
    fun `prepare`(`request`: AudioRequest): kotlin.UInt
    companion object
}

/**
 * Now Playing and the system's media controls (3.4).
 */
public interface MediaSession {
    fun `capabilities`(): MediaSessionCaps
    fun `listen`(`events`: AdapterEvents)
    /**
     * Only if `capabilities()` says the system shows Now Playing.
     */
    fun `publish`(`now`: NowPlaying)
    /**
     * Safe at any time.
     */
    fun `clear`()
    companion object
}

/**
 * Where the core's files go, and how long they last (3.6).
 */
public interface FileStore {
    fun `capabilities`(): FileStoreCaps
    fun `listen`(`events`: AdapterEvents)
    fun `freeMib`(): kotlin.UInt
    companion object
}

/**
 * The local network and the connection (3.7). HTTP and WebSocket run in the core.
 */
public interface NetworkAccess {
    fun `capabilities`(): NetworkCaps
    fun `listen`(`events`: AdapterEvents)
    fun `localNetworkStatus`(): LocalNetworkStatus
    /**
     * Only where the OS asks before the app may reach the LAN. `WorkDone` once the
     * person answered, after a `LocalNetworkChanged`.
     */
    fun `requestLocalNetwork`(): kotlin.UInt
    fun `reachability`(): NetState
    companion object
}

/**
 * Downloads and sync while the app is not in front (3.8).
 */
public interface BackgroundWork {
    fun `capabilities`(): BackgroundCaps
    fun `listen`(`events`: AdapterEvents)
    /**
     * Needs the task's kind in `kinds`.
     */
    fun `schedule`(`task`: BgTask): kotlin.UInt
    /**
     * Safe for work that already ended. Cancelled work sends `WorkFailed`.
     */
    fun `cancel`(`work`: kotlin.UInt)
    companion object
}

/**
 * Home rows, Top Shelf, widgets, and links into the app (3.9).
 */
public interface LauncherIntegration {
    fun `capabilities`(): LauncherCaps
    fun `listen`(`events`: AdapterEvents)
    /**
     * Needs at least one hook.
     */
    fun `publish`(`feed`: BrowseFeed)
    companion object
}

/**
 * What input exists and what keys mean (3.10). Focus stays in the surface.
 */
public interface InputModel {
    fun `capabilities`(): InputCaps
    /**
     * Each code once. A device whose `back_key` is Yes maps a key to `Back`.
     */
    fun `keyMap`(): List<KeyBinding>
    fun `textEntryRoutes`(): List<TextEntryRoute>
    companion object
}

/**
 * Screen readers and accessibility settings (3.11).
 */
public interface A11yBridge {
    fun `capabilities`(): A11yCaps
    fun `listen`(`events`: AdapterEvents)
    /**
     * Needs `settings`.
     */
    fun `settings`(): A11ySettings
    /**
     * Needs `announce`.
     */
    fun `announce`(`text`: kotlin.String, `politeness`: Politeness)
    companion object
}

/**
 * Local notifications (3.12). Push registration is reserved.
 */
public interface Notifications {
    fun `capabilities`(): NotificationCaps
    /**
     * Needs `local`.
     */
    fun `notify`(`notification`: LocalNotification)
    /**
     * Needs `local`. Safe for an id that isn't showing.
     */
    fun `cancel`(`id`: kotlin.String)
    companion object
}

/**
 * Sending playback to another screen (3.13). The receiver side is reserved.
 */
public interface CastHandoff {
    fun `capabilities`(): CastCaps
    fun `listen`(`events`: AdapterEvents)
    /**
     * Needs `sender`. Only kinds `capabilities()` lists.
     */
    fun `targets`(): List<CastTarget>
    /**
     * Needs `sender`. `WorkDone` once the target has it.
     */
    fun `send`(`sessionId`: kotlin.String, `targetId`: kotlin.String): kotlin.UInt
    companion object
}

/**
 * Store purchases, if the business model needs them (3.14).
 */
public interface Entitlements {
    fun `capabilities`(): EntitlementCaps
    /**
     * `Free` when there is no store.
     */
    fun `current`(): Entitlement
    companion object
}

/**
 * Where telemetry goes: the local ring buffer unless the person opted in (3.15).
 */
public interface TelemetrySink {
    fun `capabilities`(): TelemetryCaps
    /**
     * One event from the core's schema, as JSON. Never `NotSupported`.
     */
    fun `emit`(`eventJson`: kotlin.String)
    companion object
}

/**
 * Start, foreground, background, suspend, low memory (3.16). Events only.
 */
public interface Lifecycle {
    fun `capabilities`(): LifecycleCaps
    /**
     * `Started` comes first, once, even when the app started before `listen`.
     */
    fun `listen`(`events`: AdapterEvents)
    companion object
}

data class A11yCaps (
    /**
     * `announce` works.
     */
    var `announce`: kotlin.Boolean
    ,
    /**
     * `settings` works.
     */
    var `settings`: kotlin.Boolean
){
    companion object
}

data class A11ySettings (
    var `screenReader`: kotlin.Boolean
    ,
    var `reduceMotion`: kotlin.Boolean
    ,
    var `largerText`: kotlin.Boolean
    ,
    var `boldText`: kotlin.Boolean
    ,
    var `highContrast`: kotlin.Boolean
){
    companion object
}

/**
 * Why an adapter call didn't do what was asked. No field may be named `message` (CORE-002).
 */
sealed class AdapterException: kotlin.Exception() {
    /**
     * Not on this device. Only for what `capabilities()` already ruled out.
     */
    class NotSupported(
        ) : AdapterException() {
        override val message
            get() = ""
    }
    /**
     * It is supported, but it failed this time.
     */
    class Failed(
        val `reason`: kotlin.String
        ) : AdapterException() {
        override val message
            get() = "reason=${ `reason` }"
    }
    companion object ErrorHandler : UniffiRustCallStatusErrorHandler<AdapterException> {
        override fun lift(error_buf: RustBuffer.ByValue): AdapterException = FfiConverterTypeAdapterError.lift(error_buf)
    }
}

/**
 * What an adapter tells the core through [`AdapterEvents`]. Never from inside a call.
 */
sealed class AdapterEvent {
    /**
     * Work that returned `work` moved on. `percent` is 0 to 100 where known.
     */
    data class WorkProgress(
        val `work`: kotlin.UInt,
        val `percent`: kotlin.UByte?) : AdapterEvent()
    {
        companion object
    }
    /**
     * Work that returned `work` finished.
     */
    data class WorkDone(
        val `work`: kotlin.UInt) : AdapterEvent()
    {
        companion object
    }
    /**
     * Work that returned `work` failed. Sent instead of `WorkDone`, never as well.
     */
    data class WorkFailed(
        val `work`: kotlin.UInt,
        val `reason`: kotlin.String) : AdapterEvent()
    {
        companion object
    }
    /**
     * `PlayerEngine`: the engine's state changed.
     */
    data class EngineState(
        val `state`: uniffi.core_api.EngineState) : AdapterEvent()
    {
        companion object
    }
    /**
     * `PlayerEngine`: where playback is, 1 to 4 times a second while playing.
     */
    data class EnginePosition(
        val `positionMs`: kotlin.UInt) : AdapterEvent()
    {
        companion object
    }
    /**
     * `PlayerEngine`: the film reached its end. Once per load.
     */
    object EngineEnded : AdapterEvent()
    /**
     * `PlayerEngine`: playback stopped with an error.
     */
    data class EngineError(
        val `reason`: kotlin.String) : AdapterEvent()
    {
        companion object
    }
    /**
     * `DisplayCaps`: what the screen accepts changed (hot-plug, a setting). Ask again.
     */
    object DisplayChanged : AdapterEvent()
    /**
     * `DisplayCaps`: how the switch that returned `work` ended.
     */
    data class DisplaySwitched(
        val `work`: kotlin.UInt,
        val `outcome`: uniffi.core_api.SwitchOutcome) : AdapterEvent()
    {
        companion object
    }
    /**
     * `AudioOutputCaps`: the audio route changed. Ask `capabilities()` again.
     */
    data class AudioRouteChanged(
        val `route`: kotlin.String) : AdapterEvent()
    {
        companion object
    }
    /**
     * `MediaSession`: the system asked for this, from a remote, headset or lock screen.
     * `position_ms` comes with `SeekTo`.
     */
    data class MediaCommand(
        val `command`: uniffi.core_api.MediaCommandKind,
        val `positionMs`: kotlin.UInt?) : AdapterEvent()
    {
        companion object
    }
    /**
     * `FileStore`: free space ran low.
     */
    data class LowSpace(
        val `freeMib`: kotlin.UInt) : AdapterEvent()
    {
        companion object
    }
    /**
     * `NetworkAccess`: the local-network permission changed.
     */
    data class LocalNetworkChanged(
        val `status`: uniffi.core_api.LocalNetworkStatus) : AdapterEvent()
    {
        companion object
    }
    /**
     * `NetworkAccess`: the connection changed.
     */
    data class NetworkChanged(
        val `state`: uniffi.core_api.NetState) : AdapterEvent()
    {
        companion object
    }
    /**
     * `LauncherIntegration`: the app was opened at this link.
     */
    data class DeepLink(
        val `uri`: kotlin.String) : AdapterEvent()
    {
        companion object
    }
    /**
     * `A11yBridge`: an accessibility setting changed.
     */
    data class A11ySettingsChanged(
        val `settings`: uniffi.core_api.A11ySettings) : AdapterEvent()
    {
        companion object
    }
    /**
     * `CastHandoff`: the targets in reach changed.
     */
    data class CastTargetsChanged(
        val `targets`: List<uniffi.core_api.CastTarget>) : AdapterEvent()
    {
        companion object
    }
    /**
     * `Lifecycle`: the app's life moved on.
     */
    data class Lifecycle(
        val `event`: uniffi.core_api.LifecycleEvent) : AdapterEvent()
    {
        companion object
    }
    companion object
}

enum class AudioControl(val value: kotlin.UByte) {
    /**
     * The app can't choose; the TV or OS decides.
     */
    NO_CONTROL(1u),
    /**
     * The app can send compressed audio through.
     */
    PASSTHROUGH(2u),
    /**
     * The app can take the device for itself (WASAPI exclusive) as well.
     */
    EXCLUSIVE(3u);
    companion object
}

/**
 * What the audio route accepts now.
 */
data class AudioOutputReport (
    var `control`: AudioControl
    ,
    /**
     * For example `hdmi`, `speaker`, `bluetooth`.
     */
    var `route`: kotlin.String
    ,
    /**
     * Formats that pass through untouched: `ac3`, `eac3`, `truehd`, `dtsHdMa`, `mat` …
     */
    var `passthrough`: List<FactName>
    ,
    var `pcmMaxChannels`: FactCount
    ,
    var `spatial`: FactFlag
    ,
    var `matAvailable`: FactFlag
){
    companion object
}

data class AudioRequest (
    /**
     * Formats to pass through, from `AudioOutputReport::passthrough`.
     */
    var `passthrough`: List<kotlin.String>
    ,
    /**
     * Take the device for this app alone. Needs `AudioControl::Exclusive`.
     */
    var `exclusive`: kotlin.Boolean
){
    companion object
}

data class BackgroundCaps (
    /**
     * Kinds the device can run while the app is not in front. Empty on tvOS and TV web.
     */
    var `kinds`: List<BgKind>
    ,
    /**
     * Outcomes still arrive after the app is relaunched.
     */
    var `survivesRelaunch`: kotlin.Boolean
){
    companion object
}

enum class BgKind(val value: kotlin.UByte) {
    DOWNLOAD(1u),
    SYNC_PUSH(2u),
    HOUSEKEEPING(3u);
    companion object
}

data class BgTask (
    var `kind`: BgKind
    ,
    var `wifiOnly`: kotlin.Boolean
    ,
    var `charging`: kotlin.Boolean
    ,
    /**
     * Milliseconds from now.
     */
    var `deadlineMs`: kotlin.UInt?
){
    companion object
}

/**
 * The core's single feed (core/01 section 2.1). The adapter trims it to each hook's limit.
 */
data class BrowseFeed (
    var `rows`: List<BrowseRow>
){
    companion object
}

data class BrowseItem (
    var `id`: kotlin.String
    ,
    var `title`: kotlin.String
    ,
    var `imageUrl`: kotlin.String?
    ,
    /**
     * 0.0 to 1.0, for Continue Watching.
     */
    var `progress`: kotlin.Float?
    ,
    var `deepLink`: kotlin.String
){
    companion object
}

data class BrowseRow (
    var `kind`: BrowseRowKind
    ,
    var `items`: List<BrowseItem>
){
    companion object
}

enum class BrowseRowKind(val value: kotlin.UByte) {
    CONTINUE_WATCHING(1u),
    RECENTLY_ADDED(2u),
    UP_NEXT(3u);
    companion object
}

data class CastCaps (
    /**
     * `targets` and `send` work.
     */
    var `sender`: kotlin.Boolean
    ,
    /**
     * Other devices can hand playback to this one.
     */
    var `receiver`: kotlin.Boolean
    ,
    /**
     * Kinds of target this device can send to.
     */
    var `targetKinds`: List<CastTargetKind>
){
    companion object
}

data class CastTarget (
    var `id`: kotlin.String
    ,
    var `name`: kotlin.String
    ,
    /**
     * So the decision uses the right fixed limits (core/02 section 2.4).
     */
    var `kind`: CastTargetKind
){
    companion object
}

enum class CastTargetKind(val value: kotlin.UByte) {
    /**
     * One of our own apps, through a server session.
     */
    OUR_APP(1u),
    CAST_RECEIVER(2u),
    AIR_PLAY_RECEIVER(3u);
    companion object
}

/**
 * What the screen accepts now.
 */
data class DisplayCapsReport (
    var `control`: DisplayControl
    ,
    /**
     * HDR formats the screen accepts now, such as `hdr10`, `hlg`, `dolbyVision`.
     */
    var `hdrAccepted`: List<FactName>
    ,
    /**
     * The person's "match frame rate" setting, or the platform's.
     */
    var `matchFrameRate`: FactFlag
    ,
    var `peakNits`: FactCount?
){
    companion object
}

/**
 * How far the app may change the display mode.
 */
enum class DisplayControl(val value: kotlin.UByte) {
    /**
     * Not at all.
     */
    NO_CONTROL(1u),
    /**
     * The TV follows the content by itself (webOS, Tizen). The core skips the switch.
     */
    AUTOMATIC(2u),
    /**
     * Only switches that don't blank the screen.
     */
    SEAMLESS_ONLY(3u),
    FULL(4u);
    companion object
}

/**
 * The mode the core wants for this film.
 */
data class DisplayRequest (
    /**
     * Frames per 1000 seconds, so 23.976 fps is 23976.
     */
    var `frameRateMilli`: kotlin.UInt?
    ,
    /**
     * `sdr`, `hdr10`, `hlg` or `dolbyVision`.
     */
    var `dynamicRange`: kotlin.String?
){
    companion object
}

enum class Durability(val value: kotlin.UByte) {
    /**
     * Kept until the app removes it.
     */
    DURABLE(1u),
    /**
     * The OS may remove it when space runs low (tvOS Caches).
     */
    PURGEABLE(2u),
    /**
     * Gone at the next start, or sooner.
     */
    TEMPORARY(3u);
    companion object
}

/**
 * What to play, and from where in it.
 */
data class EngineLoad (
    var `url`: kotlin.String
    ,
    var `startMs`: kotlin.UInt
){
    companion object
}

enum class EngineState(val value: kotlin.UByte) {
    IDLE(1u),
    LOADING(2u),
    READY(3u),
    PLAYING(4u),
    PAUSED(5u),
    BUFFERING(6u),
    ENDED(7u),
    FAILED(8u);
    companion object
}

sealed class Entitlement {
    object Free : Entitlement()
    data class Paid(
        val `productId`: kotlin.String) : Entitlement()
    {
        companion object
    }
    companion object
}

data class EntitlementCaps (
    /**
     * A store is wired up. False by default: free, nothing to buy.
     */
    var `store`: kotlin.Boolean
){
    companion object
}

/**
 * A number about the hardware, such as the most PCM channels or the peak brightness.
 */
data class FactCount (
    var `value`: kotlin.UInt
    ,
    var `state`: FactState
    ,
    var `source`: FactSource
){
    companion object
}

/**
 * A yes-or-no fact about the hardware.
 */
data class FactFlag (
    var `state`: FactState
    ,
    var `source`: FactSource
){
    companion object
}

/**
 * One named thing the hardware may accept, such as `hdr10` or `eac3`, in the core's
 * capability names (core/02 section 2.1), camelCase.
 */
data class FactName (
    var `name`: kotlin.String
    ,
    var `state`: FactState
    ,
    var `source`: FactSource
){
    companion object
}

/**
 * Where a fact came from, weakest first (core/02 section 2.2).
 */
enum class FactSource(val value: kotlin.UByte) {
    /**
     * Nobody checked; the platform's usual answer.
     */
    DEFAULT(1u),
    /**
     * The device was asked at run time.
     */
    PROBE(2u),
    /**
     * The core's table of known models.
     */
    MODEL_TABLE(3u),
    /**
     * The person set it by hand.
     */
    USER_OVERRIDE(4u);
    companion object
}

/**
 * Whether a fact holds (core/02 section 2).
 */
enum class FactState(val value: kotlin.UByte) {
    YES(1u),
    NO(2u),
    /**
     * Nobody could tell. What that means for a decision is the core's call.
     */
    UNKNOWN(3u);
    companion object
}

data class FileStoreCaps (
    var `database`: StoreLocation
    ,
    var `cache`: StoreLocation
    ,
    /**
     * None where the app can't keep downloads.
     */
    var `downloads`: StoreLocation?
    ,
    /**
     * Space that is never purged, in KiB, where the platform caps it (tvOS about 500).
     */
    var `guaranteedKib`: kotlin.UInt?
){
    companion object
}

/**
 * What input the device has.
 */
data class InputCaps (
    var `dpad`: FactFlag
    ,
    var `pointer`: FactFlag
    ,
    var `touch`: FactFlag
    ,
    var `keyboard`: FactFlag
    ,
    var `gamepad`: FactFlag
    ,
    var `voiceSearch`: FactFlag
    ,
    var `numberKeys`: FactFlag
    ,
    var `colorKeys`: FactFlag
    ,
    var `mediaKeys`: FactFlag
    ,
    var `backKey`: FactFlag
    ,
    var `menuKey`: FactFlag
){
    companion object
}

/**
 * What a key means to the core.
 */
enum class InputVerb(val value: kotlin.UByte) {
    UP(1u),
    DOWN(2u),
    LEFT(3u),
    RIGHT(4u),
    SELECT(5u),
    BACK(6u),
    MENU(7u),
    PLAY_PAUSE(8u),
    PLAY(9u),
    PAUSE(10u),
    STOP(11u),
    FAST_FORWARD(12u),
    REWIND(13u),
    NEXT(14u),
    PREVIOUS(15u),
    SEARCH(16u);
    companion object
}

/**
 * One platform key code and what it means (webOS Back 461, Tizen Back 10009 …).
 */
data class KeyBinding (
    var `code`: kotlin.UInt
    ,
    var `verb`: InputVerb
){
    companion object
}

data class LauncherCaps (
    /**
     * Empty when the device has none; `publish` then answers `NotSupported`.
     */
    var `hooks`: List<LauncherHook>
    ,
    /**
     * The app can be opened at a link (`DeepLink` events).
     */
    var `deepLinks`: kotlin.Boolean
){
    companion object
}

/**
 * One place outside the app that shows the core's feed: Top Shelf, Engage, a widget …
 */
data class LauncherHook (
    var `name`: kotlin.String
    ,
    /**
     * The most items it shows, where it has a limit (Engage 5, Smart Hub 40).
     */
    var `maxItems`: kotlin.UInt?
){
    companion object
}

data class LifecycleCaps (
    /**
     * `Suspending` comes with a real deadline.
     */
    var `suspendDeadline`: kotlin.Boolean
    ,
    var `memoryWarnings`: kotlin.Boolean
    ,
    /**
     * `OsUserChanged` comes (tvOS, Google TV).
     */
    var `osUser`: kotlin.Boolean
){
    companion object
}

sealed class LifecycleEvent {
    /**
     * Always the first event after `listen`, once.
     */
    data class Started(
        val `cold`: kotlin.Boolean,
        val `launchUri`: kotlin.String?) : LifecycleEvent()
    {
        companion object
    }
    object Foreground : LifecycleEvent()
    object Background : LifecycleEvent()
    /**
     * The app is about to be suspended. Persist before `deadline_ms` from now.
     */
    data class Suspending(
        val `deadlineMs`: kotlin.UInt) : LifecycleEvent()
    {
        companion object
    }
    /**
     * 1 is a hint, 3 is about to be killed.
     */
    data class MemoryWarning(
        val `level`: kotlin.UByte) : LifecycleEvent()
    {
        companion object
    }
    object Terminating : LifecycleEvent()
    data class OsUserChanged(
        val `id`: kotlin.String) : LifecycleEvent()
    {
        companion object
    }
    data class AppUpdated(
        val `from`: kotlin.String,
        val `to`: kotlin.String) : LifecycleEvent()
    {
        companion object
    }
    /**
     * Locale or size class changed.
     */
    object ConfigChanged : LifecycleEvent()
    companion object
}

enum class LocalNetworkStatus(val value: kotlin.UByte) {
    /**
     * This platform has no such permission.
     */
    NOT_NEEDED(1u),
    NOT_ASKED(2u),
    GRANTED(3u),
    DENIED(4u);
    companion object
}

data class LocalNotification (
    /**
     * The app's own id. A second `notify` with the same id replaces the first.
     */
    var `id`: kotlin.String
    ,
    var `title`: kotlin.String
    ,
    var `body`: kotlin.String
    ,
    var `deepLink`: kotlin.String?
){
    companion object
}

enum class MediaCommandKind(val value: kotlin.UByte) {
    PLAY(1u),
    PAUSE(2u),
    TOGGLE_PLAY_PAUSE(3u),
    STOP(4u),
    NEXT(5u),
    PREVIOUS(6u),
    SKIP_FORWARD(7u),
    SKIP_BACKWARD(8u),
    SEEK_TO(9u);
    companion object
}

data class MediaSessionCaps (
    /**
     * The system shows Now Playing (`publish` works).
     */
    var `nowPlaying`: kotlin.Boolean
    ,
    /**
     * The commands the system can send. Empty when there are none.
     */
    var `commands`: List<MediaCommandKind>
){
    companion object
}

enum class NetKind(val value: kotlin.UByte) {
    OFFLINE(1u),
    WIFI(2u),
    ETHERNET(3u),
    CELLULAR(4u),
    OTHER(5u);
    companion object
}

data class NetState (
    var `kind`: NetKind
    ,
    var `metered`: kotlin.Boolean
    ,
    /**
     * Low Data Mode, Data Saver and the like.
     */
    var `constrained`: kotlin.Boolean
){
    companion object
}

data class NetworkCaps (
    /**
     * The OS asks the person before the app may reach the LAN (`request_local_network`).
     */
    var `localNetworkPrompt`: kotlin.Boolean
    ,
    var `mdns`: kotlin.Boolean
    ,
    var `ssdp`: kotlin.Boolean
    ,
    /**
     * Plain HTTP to LAN addresses is allowed.
     */
    var `cleartextLan`: kotlin.Boolean
    ,
    /**
     * A self-signed server certificate can be pinned.
     */
    var `selfSignedPinning`: kotlin.Boolean
    ,
    /**
     * Domains the platform limits the app to (Vega manifest). Empty means no limit.
     */
    var `allowedDomains`: List<kotlin.String>
){
    companion object
}

data class NotificationCaps (
    /**
     * `notify` and `cancel` work.
     */
    var `local`: kotlin.Boolean
    ,
    var `push`: PushChannel
){
    companion object
}

/**
 * The one Now Playing model the core sends. The adapter maps it.
 */
data class NowPlaying (
    var `title`: kotlin.String
    ,
    var `subtitle`: kotlin.String?
    ,
    var `artworkUrl`: kotlin.String?
    ,
    var `positionMs`: kotlin.UInt
    ,
    var `durationMs`: kotlin.UInt?
    ,
    /**
     * 1.0 is normal speed, 0.0 is paused.
     */
    var `rate`: kotlin.Float
){
    companion object
}

/**
 * What one playback engine can do (core/02 section 2.1). Lists leave out what is No.
 */
data class PlayerEngineCaps (
    /**
     * For example `avplayer`, `media3` or `libmpv`.
     */
    var `engineId`: kotlin.String
    ,
    var `containers`: List<FactName>
    ,
    var `video`: List<FactName>
    ,
    var `audio`: List<FactName>
    ,
    var `subtitles`: List<FactName>
    ,
    /**
     * `select_audio` and `select_subtitle` work.
     */
    var `selectTracks`: kotlin.Boolean
    ,
    /**
     * `set_rate` works.
     */
    var `setRate`: kotlin.Boolean
){
    companion object
}

enum class Politeness(val value: kotlin.UByte) {
    /**
     * Waits for the screen reader to finish.
     */
    POLITE(1u),
    /**
     * Interrupts it.
     */
    ASSERTIVE(2u);
    companion object
}

enum class PushChannel(val value: kotlin.UByte) {
    NO_PUSH(1u),
    APNS(2u),
    FCM(3u),
    WEB_PUSH(4u);
    companion object
}

data class StoreLocation (
    /**
     * A folder, or none where the host gives a key-value store instead (web).
     */
    var `path`: kotlin.String?
    ,
    var `durability`: Durability
){
    companion object
}

sealed class SwitchOutcome {
    data class Done(
        val `tookMs`: kotlin.UInt) : SwitchOutcome()
    {
        companion object
    }
    data class Declined(
        val `reason`: kotlin.String) : SwitchOutcome()
    {
        companion object
    }
    object TimedOut : SwitchOutcome()
    companion object
}

data class TelemetryCaps (
    var `destination`: TelemetryDestination
){
    companion object
}

enum class TelemetryDestination(val value: kotlin.UByte) {
    /**
     * The local ring buffer only. The default.
     */
    LOCAL_RING(1u),
    /**
     * The person opted in: their own server.
     */
    USER_SERVER(2u),
    /**
     * The owner chose our cloud as well.
     */
    OWNER_CLOUD(3u);
    companion object
}

enum class TextEntryRoute(val value: kotlin.UByte) {
    ON_SCREEN_KEYBOARD(1u),
    /**
     * Continuity Keyboard and the like.
     */
    PLATFORM_KEYBOARD(2u),
    /**
     * The phone remote (`remote` crate).
     */
    PHONE_REMOTE(3u),
    VOICE_DICTATION(4u);
    companion object
}
