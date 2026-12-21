# Core 05 — Surface adapter contract

_Status: **Approved by Sean as v0 on 2026-11-09.** Written 2026-10-29. v0 may change as the apps are built. The generated interfaces are published in [`core/bindings/adapters/`](../../core/bindings/adapters/) (CORE-127, §1.1)._
_The interfaces every surface implements so the app core can reach the device. Surface plans ([../surfaces/](../surfaces/)) say how they implement each one in their §5._

## 1. The answer first

The core needs sixteen things from a device: a way to play video, to learn what the screen and the receiver accept, to show system media controls, to keep secrets, to store files, to reach the network, to run background work, to feed the home screen, to read input, to speak to screen readers, to notify, to hand off to other screens, to handle store purchases, to emit telemetry, and to know when the app starts, sleeps or runs low on memory.

Each of those is one **adapter interface**. Each surface implements all sixteen. An adapter may answer "not supported here" — that is a valid implementation, and it is how `N/A` cells in the [parity matrix](../parity-matrix.md) come about.

**Rules for every adapter:**
1. **Defined once** in `core/bindings/api` and generated into Swift protocols, Kotlin interfaces and TypeScript interfaces (core/01 §5). Published in [`core/bindings/adapters/`](../../core/bindings/adapters/) (§1.1).
2. **Capabilities first.** Every adapter has a `capabilities()` call. The core never calls a method the adapter said it lacks.
3. **Async and non-blocking.** No adapter call may block the core's actor. Long work returns a handle and reports progress as events.
4. **Facts with provenance.** Anything describing hardware returns `Fact<T>` (Yes/No/Unknown + source), as in [core/02 §2](02-playback-core.md).
5. **Has a fake.** Each adapter has a fake in `core/sim` and a **contract test suite** that a real implementation must pass (CORE-128).

### 1.1 Generated interfaces (CORE-127)

The contract is defined once, in `core_adapters!` in [`core/bindings/api/src/adapters.rs`](../../core/bindings/api/src/adapters.rs), and generated into each language. Surface teams implement these:

| Language | File | Who implements it |
|---|---|---|
| Swift | [`swift/CoreAdapters.swift`](../../core/bindings/adapters/swift/CoreAdapters.swift) | Apple apps (tvOS, iOS, iPadOS, macOS, CarPlay) |
| Kotlin | [`kotlin/CoreAdapters.kt`](../../core/bindings/adapters/kotlin/CoreAdapters.kt) | Android TV, Google TV, Fire OS, Android phones, Android Auto |
| TypeScript | [`ts/adapters.ts`](../../core/bindings/adapters/ts/adapters.ts) and the type files beside it | Browser, webOS, Tizen, Vega, Cast receiver, the desktop web view |
| Rust | [`adapters.rs`](../../core/bindings/api/src/adapters.rs) | The Tauri desktop host |

The Swift and Kotlin files are excerpts for reading; an app builds against the whole generated module from `core/scripts/generate-bindings.sh`. `core/scripts/abi-check.py write` refreshes the folder, and CI's ABI gate fails when it is stale. Adding a method or an adapter is a MINOR `CORE_ABI` bump; changing one is MAJOR.

**How v0 code differs from the sketches in §3:**
- **One `capabilities()` per adapter.** `PlayerEngine.id()` is `engine_id` inside it; `DisplayCaps.report()`/`control()`, `AudioOutputCaps.report()`/`control()` and `NetworkAccess.tls_policy()` are folded into it.
- **Non-blocking without `async`.** Every call returns at once. Long work (`load`, a display switch, `prepare`, the local-network prompt, background tasks, `send`) returns a work number, and exactly one outcome follows as an event. Each adapter's events go to the one `AdapterEvents` the core passes to `listen`, instead of a `Stream` per adapter. Events never come from inside a call.
- **Facts.** `FactFlag`, `FactCount` and `FactName` carry Yes/No/Unknown and the source (`Default`, `Probe`, `ModelTable`, `UserOverride`). Fact lists leave out what is No.
- **"Not supported here"** is the error `AdapterError.NotSupported`, only for what `capabilities()` ruled out. TypeScript throws `AdapterFailure`.

**Reserved: named in §3, not in v0, because the core doesn't use them yet.** `PlayerEngine`: `set_subtitle_style`, `set_subtitle_offset`, `set_audio_delay`, `EngineOpts`, request headers, and the `Buffered`, `Stats` and `TracksChanged` events. `DisplayCaps`: the `SwitchInProgress` event. `AudioOutputCaps`: `DeviceAdded`/`DeviceRemoved`. `FileStore`: the web's key-value handle (the browser store is wired through CORE-118 instead). `NetworkAccess`: `browse`/`resolve`, SSDP, and `fetch`/`WebSocket` for WebAssembly. `InputModel`: focus hints. `A11yBridge`: caption style. `Notifications`: push registration. `CastHandoff`: the receiver side (`TakeOver`, Cast Connect). `Entitlements`: `products`, `purchase`, `restore`. Each comes back as a MINOR bump when the core first needs it.

**`SecureStore`** stays as CORE-024 shipped it (`get`, `set`, `delete`, in the `core_uniffi` module). Its `capabilities()` is not in code yet: apps already implement the protocol, so adding a method is a MAJOR `CORE_ABI` bump. Its fake and contract suite exist.

**Fakes and suites.** [`core/sim/src/adapters/`](../../core/sim/src/adapters/) has a fake for every adapter and one contract suite each (CORE-128 started). The suites check capabilities are honoured both ways, no event comes from inside a call, each piece of long work has exactly one outcome, fact lists are well formed, the calls that must always work do (`restore`, `clear`, `cancel`, `emit`, `free_mib`, a 4 KB secret), and each adapter's own rules (`Started` first and once, a `Back` key when `back_key` is Yes, `Free` with no store). Not yet checked: timing (`Position` at 1–4 Hz, `Ended` once after real playback), `restore` after a simulated crash, events a suite can't cause, a second `listen` replacing the first, and running the suites on device against the Swift, Kotlin and TypeScript adapters.

## 2. Interface list

| # | Interface | Purpose | Required on every surface? |
|---|---|---|---|
| 1 | `PlayerEngine` | Load, play, seek, select tracks, report state and stats | Yes (except `car-audio`, which uses the phone's) |
| 2 | `DisplayCaps` | What the screen accepts; switch and restore display modes | Yes (may report "no control") |
| 3 | `AudioOutputCaps` | What the audio route accepts; passthrough; route changes | Yes (may report Unknown) |
| 4 | `MediaSession` | Now Playing, system media controls, remote media keys | Yes |
| 5 | `SecureStore` | Tokens and keys | Yes |
| 6 | `FileStore` | Paths/quotas for database, caches, downloads | Yes |
| 7 | `NetworkAccess` | Discovery sockets, local-network permission, TLS policy, reachability | Yes |
| 8 | `BackgroundWork` | Downloads and sync when the app is not in front | Yes (may report none) |
| 9 | `LauncherIntegration` | Home rows, Top Shelf, Engage/Watch Next, widgets, deep links in | Yes (may report none) |
| 10 | `InputModel` | What input exists; key mapping; voice entry; text entry routes | Yes |
| 11 | `A11yBridge` | Screen reader announcements, system a11y settings, caption style | Yes |
| 12 | `Notifications` | Local and push notifications (approvals, downloads, health) | Yes (may report none) |
| 13 | `CastHandoff` | Cast sender, AirPlay, being a take-over target | Yes (may report none) |
| 14 | `Entitlements` | Store purchases, if the business model needs them | Yes (default: none) |
| 15 | `TelemetrySink` | Where telemetry events go (local by default) | Yes |
| 16 | `Lifecycle` | Start, foreground/background, suspend, low memory, OS user, updates | Yes |

## 3. Interfaces in detail

Signatures are Rust-flavoured sketches of the shared definition. Names and fields may change in CORE-006; meanings may not.

### 3.1 `PlayerEngine`

```rust
trait PlayerEngine {
    fn id(&self) -> EngineId;
    fn capabilities(&self) -> EngineCaps;                 // core/02 §2.1
    async fn load(&self, src: MediaSource, start: Position, tracks: TrackSelection, opts: EngineOpts) -> Result<EngineSession>;
    fn play(&self); fn pause(&self); fn seek(&self, to: Position, mode: SeekMode);
    fn select_audio(&self, t: TrackId); fn select_subtitle(&self, t: Option<TrackId>);
    fn set_subtitle_style(&self, s: SubtitleStyle); fn set_subtitle_offset(&self, ms: i32);
    fn set_rate(&self, r: f32); fn set_audio_delay(&self, ms: i32);
    fn stop(&self);
    fn events(&self) -> Stream<EngineEvent>;   // State, Position(1–4 Hz), Buffered, Stats(2 s), TracksChanged, Error, Ended
}
```
- `MediaSource` = URL (+ headers where allowed), local file, or in-process stream; plus the plan's expected stream map.
- `EngineOpts` carries plan flags: tunneled, passthrough list, exclusive audio, DV signalling, tone-map target.
- Stats must include decoder hw/sw, dropped frames, buffer ahead and throughput for the session timeline ([core/02 §9](02-playback-core.md)).
- Subtitles are rendered *by the engine side* (libass overlay, PGS compositor, JASSUB, mpv) — the core only selects and times.

### 3.2 `DisplayCaps`

```rust
trait DisplayCaps {
    fn report(&self) -> DisplayCapsReport;                // HDR accepted, modes, match-content setting, source
    fn control(&self) -> DisplayControl;                  // None | Automatic(by TV) | SeamlessOnly | Full
    async fn request(&self, r: DisplayRequest) -> Result<SwitchOutcome>; // done{took_ms} | declined{reason} | timeout
    async fn restore(&self) -> Result<()>;                // MUST be idempotent and safe to call any time
    fn events(&self) -> Stream<DisplayEvent>;             // Changed (hot-plug, setting change), SwitchInProgress
}
```
- `Automatic` means the TV pipeline follows content itself (webOS, Tizen) — the core then skips the switch step ([smart-tv.md §1.3, §2.3](../../research/surfaces/smart-tv.md)).
- `restore` is called from every exit path (core/02 §4).

### 3.3 `AudioOutputCaps`

```rust
trait AudioOutputCaps {
    fn report(&self) -> AudioOutputReport;                // route, passthrough facts, PCM channels, spatial, MAT
    fn control(&self) -> AudioControl;                    // None (TV decides) | Passthrough | Exclusive
    async fn prepare(&self, r: AudioRequest) -> Result<AudioOutcome>; // e.g. WASAPI exclusive acquired
    fn events(&self) -> Stream<AudioEvent>;               // RouteChanged, DeviceAdded/Removed
}
```

### 3.4 `MediaSession`

Publishes Now Playing (title, artwork, position, duration, rate) and receives system commands (play/pause/seek/next/previous, skip ±10 s, set track where the OS supports it). Implementations: `MPNowPlayingInfoCenter` + `MPRemoteCommandCenter`; Media3 `MediaSession`; `navigator.mediaSession`; Windows SMTC; Linux MPRIS; `VegaMediaControl`; Tizen/webOS registered media keys. The core sends one `NowPlaying` model; the adapter maps it.

### 3.5 `SecureStore`

`get/set/delete(key) → bytes`, plus `capabilities()` → `{hardware_backed, survives_reinstall, synced_to_cloud_keychain}`. Implementations: Keychain (no iCloud sync for tokens), Android Keystore-backed encrypted storage, Windows Credential Manager, libsecret / portal on Linux, and — on web and TV web — an **encrypted IndexedDB entry with a non-extractable WebCrypto key** where supported (weaker; stated in the threat model, SRV-006). Tokens never go to plain files (CORE-024).

### 3.6 `FileStore`

Returns directories with a **durability flag** (`Durable`, `Purgeable`, `Temporary`) and quotas: database path, cache path, downloads path (if any), guaranteed persistent bytes, free space, and a `low_space` event. The core reads the flag at `start` and, when the database location is `Purgeable`, runs the store as a rebuildable cache with a small persisted event journal. tvOS returns `Purgeable` for the database and about 500 KB guaranteed (`UserDefaults`) plus the Keychain (E12, CORE-117, [core/03 §2.2](03-data-sync-offline.md), [apple.md §3.2](../../research/surfaces/apple.md)). Web returns a KV handle instead of a path (core/03 §2.1).

### 3.7 `NetworkAccess`

- `local_network_status()` / `request_local_network()` (iOS, macOS 15+, Android API 37).
- `browse(service) → Stream<Found>` and `resolve()` for mDNS; SSDP send/receive where raw UDP is allowed; `capabilities()` says what exists (web/TV web: none).
- `tls_policy()`: whether cleartext to LAN IPs is allowed, whether self-signed pinning is possible, allow-listed domains (Vega manifest).
- `reachability() → Stream<NetState>` (type, metered, constrained).
- HTTP and WebSocket themselves run in the core (Rust) on native targets; on WASM builds the adapter supplies `fetch` and `WebSocket`.

### 3.8 `BackgroundWork`

`schedule(task: BgTask{kind: Download|SyncPush|Housekeeping, constraints: {wifi_only, charging, deadline}})`, `cancel`, and events for progress and completion, including after relaunch. iOS background `URLSession`; Android `WorkManager` + foreground data-sync service; desktop in-process; tvOS / TV web: `capabilities() = none` ([apple.md §3.6](../../research/surfaces/apple.md), [smart-tv.md §1.6](../../research/surfaces/smart-tv.md)).

### 3.9 `LauncherIntegration`

- `publish(feed: MediaBrowseFeed)` — the core's single feed (Continue Watching, Recently Added, Up Next), see core/01 §2.1.
- `capabilities()` → which hooks exist and their limits: Top Shelf sectioned/carousel (App Group), Engage (allow-listed, max 5 continuation items, needs account and profile IDs), Watch Next (legacy, support ends H2 2027), Fire TV rows, Samsung Smart Hub Preview (≤ 40 tiles), widgets, Spotlight, jump lists, `.desktop` actions ([apple.md §3.4](../../research/surfaces/apple.md), [google-amazon.md §3.4, §6.4](../../research/surfaces/google-amazon.md), [smart-tv.md §1.4](../../research/surfaces/smart-tv.md)).
- `deep_links() → Stream<Uri>` into `nav` (core/01 §4.3).

### 3.10 `InputModel`

- `capabilities()` → `{dpad, pointer, touch, keyboard, gamepad, voice_search, number_keys, color_keys, media_keys, back_key, menu_key}`.
- `key_map()` → platform key codes to core verbs (webOS Back 461, Tizen Back 10009 with `registerKey`, Vega Back 27 with `allowSystemKeyEvents`) ([smart-tv.md §1.4, §2.4](../../research/surfaces/smart-tv.md), [google-amazon.md §7.4](../../research/surfaces/google-amazon.md)).
- `text_entry_routes()` → on-screen keyboard, platform keyboard handoff (Continuity Keyboard), phone remote (`remote` crate), voice dictation.
- Focus movement itself stays in the surface (Norigin, tvOS focus engine, Compose for TV) — the core only knows which item is the default focus target and whether a "focus hint" applies (skip intro).

### 3.11 `A11yBridge`

- `settings() → Stream<A11ySettings>`: screen reader on, reduce motion, larger text, bold, high contrast, caption style (MediaAccessibility on Apple, `CaptioningManager` on Android, Windows `ClosedCaptionProperties`, GNOME settings portal) ([apple.md §3.5](../../research/surfaces/apple.md), [desktop-console-web-server.md §1.5, §2.5](../../research/surfaces/desktop-console-web-server.md)).
- `announce(Msg, politeness)` for events like "Subtitles on" or "Matching your TV".
- The core supplies labels, roles, positions ("4 of 20") and state in view-state; the surface builds the real tree. On TV web the surface must move **real DOM focus** so Voice Guide and Audio Guidance speak ([smart-tv.md §A.6](../../research/surfaces/smart-tv.md)).

### 3.12 `Notifications`

Local notifications (download done/failed) and push (device approval, invite accepted, server health) through APNs / FCM / none. Push needs the optional cloud relay (plans/08); without it, the app polls while open. `capabilities()` reports what exists (TVs: none or in-app only).

### 3.13 `CastHandoff`

- Sender side: `targets() → Stream<Target>` (our TV apps via server sessions, Cast devices, AirPlay routes); `send(session, target)`; mini/expanded controller state comes from the core's player view-state.
- Receiver side: accept `TakeOver` / Cast Connect launch; report as a target.
- AirPlay forces `avplayer` engine and server HLS (core/02 §5.2).
- Sender reports the target's device class (`CastReceiver`, `AirPlayReceiver`, our app) so the decision uses the right fixed limits (core/02 §2.4); receivers write progress to the server with a session-scoped token (core/04 §7.2).

### 3.14 `Entitlements`

`products()`, `purchase()`, `restore()`, `current() → Entitlement`. Default implementation returns "free, nothing to buy". Only built if PGM-001 adds a paid tier; rules differ by store ([apple.md §8.6](../../research/surfaces/apple.md), [google-amazon.md §10](../../research/surfaces/google-amazon.md)). TVs stay free with no in-app purchase ([smart-tv.md §B.4](../../research/surfaces/smart-tv.md)).

### 3.15 `TelemetrySink` (E16)

`emit(Event)` where `Event` comes from the core's schema (performance marks, errors, feature use). Default implementation **writes to the local ring buffer only**. If the user opts in, events go to the user's own server first; our cloud only if the owner chooses. Crash reports follow the same rule (CORE-084). No surface may add its own analytics SDK (A12).

### 3.16 `Lifecycle`

Events: `Started{cold|warm, launch_uri}`, `Foreground`, `Background`, `Suspending{deadline}`, `MemoryWarning{level}`, `Terminating`, `OsUserChanged{id}` (tvOS, Google TV), `AppUpdated{from, to}`, `ConfigChanged` (locale, size class). The core persists pending events on `Suspending`, drops caches on `MemoryWarning`, stops video on `Background` where the platform requires it (Android TV TV-NP) ([google-amazon.md §3.6](../../research/surfaces/google-amazon.md)).

## 4. Implementation map (summary)

One line per surface family; each surface plan has the full table.

| Interface | Apple (tvOS/iOS/iPadOS/macOS) | Android (TV/Fire OS/mobile) | Browser | TV web (webOS/Tizen) | Vega | Desktop (Tauri) | Cast receiver |
|---|---|---|---|---|---|---|---|
| `PlayerEngine` | AVPlayer, in-proc remux, native pipeline, MPVKit | Media3, libmpv | hls.js/MMS, native HLS | `<video>`; AVPlay | RN host → Vega player (URL/MSE) | libmpv | Cast SDK player |
| `DisplayCaps` | `AVDisplayManager`, `availableHDRModes` | `Surface.setFrameRate`, `preferredDisplayModeId`, HDR types | CSS media queries; control none | `Automatic` | verify | DisplayConfig/DXGI; xrandr/KDE | verify |
| `AudioOutputCaps` | `AVAudioSession`, MAT flag | `getDirectProfilesForAttributes`, Media3 | none | table only | table only | WASAPI excl.; ALSA/PipeWire | receiver SDK flags |
| `MediaSession` | MPNowPlaying / RemoteCommand | Media3 MediaSession | Media Session API | registered keys | VegaMediaControl | SMTC / MPRIS | receiver media session |
| `SecureStore` | Keychain | Keystore | WebCrypto + IndexedDB | WebCrypto + IndexedDB | same (verify) | Credential Manager / libsecret | n/a (sender holds tokens) |
| `FileStore` | App container (tvOS Caches purgeable) | App storage, SD optional | KV | KV (small) | `/data` (persists) | App data dirs | none |
| `NetworkAccess` | Bonjour + LN prompt | `NsdManager` + API 37 perm | none | none | Turbo Module (verify) | OS mDNS / Avahi | none |
| `BackgroundWork` | URLSession bg (iOS); none (tvOS) | WorkManager | none | none | none | in-process | none |
| `LauncherIntegration` | Top Shelf, widgets, Spotlight | Engage / Watch Next / Fire rows / widgets | none | Smart Hub Preview / launch params | verify | jump lists / `.desktop` | none |
| `InputModel` | Focus engine, Siri Remote, touch | D-pad, touch, voice | pointer/keyboard/touch | D-pad, Magic Remote pointer | D-pad | pointer/keyboard/gamepad | remote keys via SDK |
| `A11yBridge` | VoiceOver, MediaAccessibility | TalkBack/VoiceView, CaptioningManager | DOM ARIA | real DOM focus + ARIA | verify | UIA / AT-SPI | receiver captions |
| `Notifications` | APNs / local | FCM (standard) / none (amazon) | Web Push (optional) | none | verify | OS toasts | none |
| `CastHandoff` | AirPlay, Cast sender, take-over target | Cast sender, Cast Connect, target | Cast sender (Chrome), target | target | target | target | receiver |
| `Entitlements` | StoreKit (if needed) | Play Billing / Amazon IAP (if needed) | none | none | none | none | none |
| `TelemetrySink` | local default | local default | local default | local default | local default | local default | local default |
| `Lifecycle` | scene phases, OS user (tvOS) | Activity lifecycle, low-RAM | `visibilitychange` | `visibilitychange`, suspend on Home | RN AppState | window events | receiver lifecycle |

## 5. Conformance

- Each interface has a **contract test suite** in `core/sim` (CORE-128; first suites in [`core/sim/src/adapters/contract.rs`](../../core/sim/src/adapters/contract.rs), see §1.1). Surface teams run it on device in CI or the lab. Examples: `DisplayCaps.restore` is idempotent and works after a simulated crash; `PlayerEngine` emits `Position` at 1–4 Hz and `Ended` exactly once; `SecureStore` round-trips 4 KB values.
- A surface may not ship a Tier 1 beta until every adapter's contract suite passes or the matrix records the gap ([core/06](06-conformance-and-quality.md)).
- Adapters report their `capabilities()` in the support bundle so a bug report shows what the core believed.

## 6. Changes to existing plans

- [plans/03 §5.1](../../plans/03-web-and-tv-web.md) `PlayerAdapter` (WEB-013) becomes the TS implementation of `PlayerEngine`; its event model must match §3.1.
- [plans/06](../../plans/06-android.md) AND-053 `PlaybackEngine` and [plans/05 §6.3](../../plans/05-apple.md) `PlaybackEngine` protocol become generated from this contract; engine *selection* moves to the core (core/02 §5).
- Platform-specific "output services" (Apple `Playback/Output`, Android `playback-output`, desktop `display_*`) implement `DisplayCaps` + `AudioOutputCaps`.

## 7. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-128 | Adapter contract test suites for all 16 interfaces | test | P0 | 1 | L | CORE-096 | A2 | Each interface has a suite and a fake; a reference implementation passes on one Apple, one Android and one web build. |
| CORE-127 | Publish adapter contract v0 for surface teams | docs | P0 | 0 | S | CORE-006 | A2 | Generated Swift/Kotlin/TS interfaces published with this document; surface plans reference them. |
| CORE-129 | `TelemetrySink` local-only default with opt-in routing to user's server | feature | P0 | 2 | S | CORE-082 | A12, D17 | With no opt-in, no network request carries telemetry (verified by proxy test); opt-in routes to the user's server. |
| CORE-130 | Adapter `capabilities()` dump in support bundle | feature | P1 | 2 | S | CORE-083 | J12 | Support bundle lists every adapter's capabilities and the caps report for the session. |
