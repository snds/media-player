# Core 07 — Public facade and adapter contract v0

_Status: **Draft, awaits Sean.** Written 2026-11-04 by Claude. Interface descriptions only. No generated code, and no product code._
_Tickets: [CORE-006](../../backlog/core.md#epic-core-e01--foundations-and-spikes), [CORE-127](../../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance). Builds on [core/01](01-app-core.md), [core/05](05-surface-adapter-contract.md), [CORE-005 draft](../../docs/adr/CORE-005-bindings.md)._

## 1. The answer first

The core has one small boundary, not six separate objects.
Surfaces (each app on each device) send **actions** in, and read **view-state** out.
`Library`, `Playback`, `Downloads`, `Sync`, `Account` and `Diagnostics` are six named groups of those actions, view-states and rare direct calls.
Going the other way, the core reaches the device through sixteen **adapters**, listed in §6.

**Three things to settle first:**

1. **The six names mean groups, not objects.** [plans/02 §5.2](../../plans/02-shared-core.md#52-the-public-interface) says "one facade per concern". [core/01 §12](01-app-core.md#12-changes-to-existing-plans) says they become action groups. This draft follows core/01, because it is newer and governs plans/02 ([engineering/00 §8](../00-engineering-plan.md#8-how-this-set-maps-to-plans0108-and-the-backlog)). The CORE-006 title still reads the old way.
2. **`format(msg)` as sketched breaks the spike's call budget.** A rail of 40 cards with a formatted subtitle each would mean 40 boundary calls. §3.2 proposes that snapshots carry finished text.
3. **Async adapter methods have never run.** The spike only tested a plain callback. §6.3 lists this as the biggest unknown in the adapter contract.

### What review remains

| Ticket | Acceptance says | State | What remains |
|---|---|---|---|
| CORE-006 | "Reviewed by Apple, Android and desktop leads; fakes published" | **Not met** | Those roles are hats on a two-member team ([DR-47](../../product/00-product-plan.md#120-decision-log), [roadmap §1](../../product/01-roadmap.md#1-the-answer-first)), and Claude wrote this, so it can't also be its reviewer. Sean reviews, or names another route, such as a fresh session as a second read. Fakes are [CORE-007](../../backlog/core.md#epic-core-e01--foundations-and-spikes), which is Phase 1, so the ticket's acceptance can't close in Phase 0 as written. |
| CORE-127 | "Generated Swift/Kotlin/TS interfaces published with this document; surface plans reference them" | **Not met** | Nothing is generated. That needs [CORE-096](../../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates). This document is the v0 description only. |

## 2. Shape of the boundary

These six calls are the whole public surface, carried over from [core/01 §5.1](01-app-core.md#51-what-the-boundary-looks-like).

| Call | Direction | Blocks? | Purpose | Spike evidence |
|---|---|---|---|---|
| `start(config, adapters) → handle or error` | Surface → core | Async, once | Boot the core with its adapters | Object creation passed |
| `dispatch(action)` | Surface → core | Never, and never fails | Everything the user asks for | Not tested as such |
| `snapshot(screen) → view-state` | Surface → core | Never | Read one screen as immutable data | **Large records not measured** |
| `subscribe(listener)` | Core → surface | No | Batches of `[screen, version]` | Callback stream passed |
| `format(msg) → text` | Surface → core | No | Format one i18n message | See §3.2 |
| `call(request) → reply or error` | Surface → core | Async | Rare request and response | Async call passed; Swift needs the cancel wrapper |

The loop is the one in [core/01 §4.1](01-app-core.md#41-the-loop).
A change event names what changed, the surface re-reads that screen, and no big payload crosses on every tick.

### 2.1 How each host sees it

| Host | Actions and calls | Change events | Errors | Cancel |
|---|---|---|---|---|
| Swift | Generated functions, `async` | Bridged to `MainActor` | Generated `Error` enum | Needs a generated wrapper ([CORE-146](../../backlog/core.md#core-e16--spike-findings-2026-11-03-uniffi-bindings)) |
| Kotlin | Generated functions, coroutines | Bridged to `Dispatchers.Main` | Sealed exception | Coroutine cancel reached Rust in the spike |
| TypeScript, WebAssembly | Messages to a Web Worker | `postMessage` to the UI thread | Discriminated union | **Not tested** |
| TypeScript, Tauri | Tauri commands | Tauri events | Same union | **Not tested** |

## 3. Rules from the spike

1. **One boundary call per screen update.** Call cost on the Android emulators was 16,000–31,000 ns ([RESULT.md](../../spikes/core-bindings/RESULT.md)). No per-row calls.
2. **Snapshots carry finished text** (§3.2).
3. **Pull streams for high-volume data.** Callbacks have no backpressure. Use `next()` over a bounded channel for anything at a high rate.
4. **No field named `message` on an error.** It broke generated Kotlin. CI compiles every language on every interface change, which also catches the next clash.
5. **A panic is an error, not a crash.** The core keeps answering afterwards. The panic hook is [CORE-147](../../backlog/core.md#core-e16--spike-findings-2026-11-03-uniffi-bindings).

### 3.1 Versioning rule worth stating

Adding a new variant to an enum the surface reads is **breaking in practice**, even though [core/01 §8.2](01-app-core.md#82-versioning-the-core--surface-abi) calls an added field or action MINOR.
Swift and Kotlin `switch` and `when` must be exhaustive, so a new `ViewState` or `Route` variant stops a surface compiling.
This is safe for native apps, because the core is linked into each release and a mismatch is a build error.
Proposal: treat a new variant in an output type as MINOR, but list it in the changelog as "surfaces must handle this".

### 3.2 Proposal: `Msg` is formatted before it crosses

[core/01 §4.2](01-app-core.md#42-view-state-is-semantic-not-visual) puts a `Msg` (an i18n key with arguments) in view-state, and has the core format it "when the surface asks".
If each surface formats each card, a rail becomes dozens of calls.

| Option | Boundary calls per screen | Cost |
|---|---|---|
| A. Keep per-message `format` | One per message | Breaks rule 1 on Android |
| B. Batch `format(list)` | Two | Small; surface still handles keys |
| **C. Snapshots carry formatted strings, built for the locale set at `start` or by a `LocaleChanged` action** | One | **Recommended.** Locale change re-publishes every screen; `format` stays for rare cases such as an accessibility announcement |

Option C keeps [core/01 §7.2](01-app-core.md#72-strings-and-translation) true, because the core still does all formatting.
Golden tests in [core/06](06-conformance-and-quality.md) get simpler, as they can compare text directly.
This is a change to core/01 and needs Sean's call.

## 4. The six groups

Names are v0 and may change in [CORE-096](../../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates). Meanings should not.
Action names come from [core/01 §4.1](01-app-core.md#41-the-loop) where it names them. Names marked † are proposed here.

### 4.1 `Library`: what is in the house, and how to find it

| Part | Contents |
|---|---|
| Purpose | Home, browse, search, detail, music browsing, and the launcher feed |
| Crates | `screens`, `nav`, `search`, `media-browse`, `music`, `store`, `api-client` |
| Actions | `OpenDetails{item}`, `RemoveFromContinueWatching{item}`, `Navigate{route}`, `Back`, `Search{query}`†, `SetFilter{…}`†, `Refresh{screen}`† |
| View-states | `HomeState`, `DetailsState`†, `LibraryState`†, `SeasonState`†, `PersonState`†, `SearchState`†, music screens if [PGM-003](../../docs/adr/PGM-003-music-v1.md) says yes |
| Direct calls | None needed at v0 |
| Adapters used | `FileStore`, `LauncherIntegration` (publishing one `MediaBrowseFeed`) |
| Rules | Show cache first, then refresh ([core/03 §3](03-data-sync-offline.md#3-cache-first-reads)). A badge appears only if this device will really get that format ([core/01 §4.2](01-app-core.md#42-view-state-is-semantic-not-visual)). |
| Tickets | CORE-062, CORE-063, CORE-064, CORE-098, CORE-102, CORE-105, CORE-106 |

### 4.2 `Playback`: start, watch, stop, explain

| Part | Contents |
|---|---|
| Purpose | Decide how to play a file, drive the player state machine, and show the on-screen controls |
| Crates | `capabilities`, `decision`, `mediainfo`, `player`, `tracks`, `session`, `remote` |
| Actions | `Play{item, from}`, `SelectSubtitle{track}`, `SelectAudio{track}`†, `Pause`†, `Resume`†, `Seek{to}`†, `Stop`†, `PlayOn{target}`†, `TakeOver{session}`, plus system events `AppForegrounded`, `DisplayChanged`, `AudioRouteChanged` |
| View-states | `PlayerViewState` ([core/02 §8.2](02-playback-core.md#82-osd-model-what-the-controls-show)) |
| Direct calls | `DecideFile{item}`, returning the [`PlaybackPlan`](02-playback-core.md#31-inputs-and-output) for a capability dump |
| Adapters used | `PlayerEngine`, `DisplayCaps`, `AudioOutputCaps`, `MediaSession`, `CastHandoff`, `Lifecycle` |
| Rate limit | Position, buffer and bitrate reach the core at 1–4 Hz, never per frame ([core/01 §6](01-app-core.md#6-threading-and-scheduling)). Scrub preview stays in the surface. |
| Rules | `Stopping` always restores the display and reports final progress ([core/02 §8.1](02-playback-core.md#81-states)). |
| Tickets | CORE-040, CORE-060, CORE-065, CORE-110, CORE-136, CORE-141 |

### 4.3 `Downloads`: offline files

| Part | Contents |
|---|---|
| Purpose | Rules, queue, quotas and offline playback |
| Crates | `downloads`, `decision` (for a download version) |
| Actions | `DownloadItem{item}`†, `AddDownloadRule{rule}`†, `RemoveDownload{item}`†, `PauseDownloads`†, `CopyDownloadRule{from}`† |
| View-states | `DownloadsState`†, plus a download state on each card |
| Adapters used | `BackgroundWork`, `FileStore` |
| Where it exists | `ios`, `ipados`, `android-mobile`, `macos`, `windows`, `linux`. On every other surface the group is off through the surface declaration ([core/03 §5.1](03-data-sync-offline.md#51-where-downloads-exist)). |
| Rules | Every download ends in done or failed-with-a-reason ([core/03 §5.2](03-data-sync-offline.md#52-how-it-works-unchanged-core-clearer-split)). |
| Tickets | CORE-071 to CORE-076, CORE-143 |

### 4.4 `Sync`: keep every device honest

| Part | Contents |
|---|---|
| Purpose | Event log, offline queue, and whether this device is up to date |
| Crates | `sync`, `store` |
| Actions | Internal, driven by `AppForegrounded`, `NetworkChanged`, and effect results; `SyncNow`† for a manual retry |
| View-states | No screen of its own. A `SyncStatus`† field in the view-states that need it, including the "progress not yet synced" notice ([CORE-144](../../backlog/core.md#core-e15--planning-set-v2-2026-10-29-experience-behaviours)) |
| Adapters used | `BackgroundWork`, `FileStore`, `NetworkAccess` |
| Rules | tvOS treats the database as a rebuildable cache (E12). The core reads the durability flag from `FileStore` at `start`. |
| Tickets | CORE-003, CORE-033, CORE-117, CORE-119 |

Most of `Sync` is deliberately invisible, so this group will always look small.

### 4.5 `Account`: who, and which server

| Part | Contents |
|---|---|
| Purpose | Finding a server, connecting, pairing, tokens and profiles |
| Crates | `discovery`, `connect`, `auth`, `profiles`, `flags` |
| Actions | `AddServerManually{address}`†, `ApproveDevice{id}`†, `RequestNewCode`†, `SelectProfile{id}`†, `SignOut`† |
| View-states | `ServerPickerState`†, `PairingState`†, `ProfilesState`† |
| Direct calls | `ValidateServerAddress{address}` ([core/01 §5.1](01-app-core.md#51-what-the-boundary-looks-like)) |
| Adapters used | `SecureStore`, `NetworkAccess`, `Lifecycle` (OS user changes), `Notifications` (approval pushes) |
| Rules | Tokens go only through `SecureStore`. No account at a company is needed ([core/04 §1](04-identity-pairing-networking.md#1-the-answer-first)). |
| Tickets | CORE-023, CORE-024, CORE-125, CORE-137, CORE-145 |

### 4.6 `Diagnostics`: what happened, and why

| Part | Contents |
|---|---|
| Purpose | Session timeline, "why did that buffer?", capability dump, and support bundle |
| Crates | `diagnostics`, `session`, `telemetry`, `errors` |
| Actions | `OpenDiagnostics{session}`† (through `Route`) |
| View-states | `DiagnosticsState`† |
| Direct calls | `BuildSupportBundle{…}` ([core/01 §5.1](01-app-core.md#51-what-the-boundary-looks-like)) |
| Adapters used | `TelemetrySink` |
| Rules | Nothing leaves the device unless the user sends it (A12, E16). Every error is a catalogue entry, and every `Blocking` error has a next action. |
| Tickets | CORE-061, CORE-080, CORE-082, CORE-083, CORE-114, CORE-130 |

### 4.7 What doesn't fit the six names

These are in [core/01 §2.1](01-app-core.md#21-feature-logic-that-lives-in-rust) with no home among the six:

- **Settings:** the schema, defaults and sync scope. Proposal: a seventh group, `Settings`.
- **Navigation and flags:** `nav` and `flags` cut across every group. Proposal: treat them as boundary-level, not as a group.
- **Phone-as-remote:** placed under `Playback` here, but `Key{…}` and `Text{…}` messages drive TV navigation too. Worth a second look.
- **Music:** placed under `Library` and `Playback` here. It could become its own group if PGM-003 says yes.

Adding `Settings` changes the name set in CORE-006. It needs Sean's yes.

## 5. Shared types

| Type | Meaning | Defined in |
|---|---|---|
| `Action` | One enum of everything a surface can ask, plus system events and effect results | [core/01 §4.1](01-app-core.md#41-the-loop) |
| `ViewState` | One enum, one variant per screen; immutable | [core/01 §4.2](01-app-core.md#42-view-state-is-semantic-not-visual) |
| `Intent`, `Route` | Where an action leads, in one shared hierarchy | [core/01 §4.3](01-app-core.md#43-navigation-intents) |
| `CoreError` | Code, severity, retryable, user text, admin text, fix action, correlation ID | [core/01 §8.1](01-app-core.md#81-errors) |
| `Msg` | i18n key and arguments (see §3.2) | [core/01 §7.2](01-app-core.md#72-strings-and-translation) |
| `Fact<T>` | Yes, No or Unknown, plus where the answer came from | [core/02 §2](02-playback-core.md#2-client-capability-model) |
| `CoreConfig` | App version, surface ID, surface declaration, locale | [core/01 §7.1](01-app-core.md#71-feature-flags) |

**Note on `Entitlement`.** No type for it exists in the boundary at v0. See §6.2, row 14.

## 6. Adapter contract v0

"Adapter" means an interface the core calls and the app implements for its device.
This restates [core/05](05-surface-adapter-contract.md) in one consistent form, so that the first generated version has one clear target.
core/05 keeps the detail, and core/05 wins on meaning.

### 6.1 Rules for v0

The first five come from [core/05 §1](05-surface-adapter-contract.md#1-the-answer-first).

1. Defined once in `core/bindings/api`, and generated into Swift, Kotlin and TypeScript.
2. Every adapter answers `capabilities()`. "Not supported here" is a valid answer.
3. No adapter call may block the core's actor. Long work returns a handle and reports through events.
4. Anything describing hardware returns `Fact<T>`.
5. Every adapter has a fake and a contract test suite ([CORE-128](../../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance)).
6. **New here:** "Stream" means a pull stream with a `next()` call over a bounded channel. Low-rate notices such as a route change may use a callback. The spike tested both.
7. **New here:** adapter calls that are fast local reads may be synchronous, such as `DisplayCaps.report()`. core/05 rule 3 says async, but its own sketches show sync. Each sync call must return in under 1 ms (proposed number, no measurement).

### 6.2 The sixteen interfaces

| # | Interface | Calls | Events | "None" allowed? |
|---|---|---|---|---|
| 1 | `PlayerEngine` | `id`, `capabilities`, `load`, `play`, `pause`, `seek`, `select_audio`, `select_subtitle`, `set_subtitle_style`, `set_subtitle_offset`, `set_rate`, `set_audio_delay`, `stop` | `State`, `Position` (1–4 Hz), `Buffered`, `Stats` (every 2 s), `TracksChanged`, `Error`, `Ended` | Only on `car-audio` |
| 2 | `DisplayCaps` | `report`, `control`, `request`, `restore` | `Changed`, `SwitchInProgress` | Yes: `control` returns `None` |
| 3 | `AudioOutputCaps` | `report`, `control`, `prepare` | `RouteChanged`, `DeviceAdded`, `DeviceRemoved` | Yes: `Unknown` |
| 4 | `MediaSession` | `publish(NowPlaying)` | System commands: play, pause, seek, next, previous, skip | No |
| 5 | `SecureStore` | `capabilities`, `get`, `set`, `delete` | None | No |
| 6 | `FileStore` | `directories` (each with a durability flag), `quotas`, `free_space` | `LowSpace` | No |
| 7 | `NetworkAccess` | `capabilities`, `local_network_status`, `request_local_network`, `browse`, `resolve`, `tls_policy`; on WebAssembly also `fetch` and `WebSocket` | `Found`, `NetState` | Parts: discovery is absent on web and TV web |
| 8 | `BackgroundWork` | `capabilities`, `schedule`, `cancel` | `Progress`, `Completed`, including after relaunch | Yes |
| 9 | `LauncherIntegration` | `capabilities`, `publish(MediaBrowseFeed)` | `DeepLink(uri)` | Yes |
| 10 | `InputModel` | `capabilities`, `key_map`, `text_entry_routes` | None | No |
| 11 | `A11yBridge` | `settings`, `announce` | `SettingsChanged` | No |
| 12 | `Notifications` | `capabilities`, `post_local`, `register_push` | `Received` | Yes |
| 13 | `CastHandoff` | `targets`, `send`, `accept_takeover` | `TargetChanged` | Yes |
| 14 | `Entitlements` | `products`, `purchase`, `restore`, `current` | None | **Yes, and the default.** Keep the interface, but ship only "free, nothing to buy" at 1.0 ([DR-02](../../product/00-product-plan.md#120-decision-log), [PGM-050 draft](../../docs/adr/PGM-050-licence-unlocks.md)) |
| 15 | `TelemetrySink` | `emit(Event)` | None | No: local ring buffer by default |
| 16 | `Lifecycle` | None; it only reports | `Started`, `Foreground`, `Background`, `Suspending`, `MemoryWarning`, `Terminating`, `OsUserChanged`, `AppUpdated`, `ConfigChanged` | No |

`post_local`, `register_push`, `directories`, `quotas`, `free_space`, `publish`, `accept_takeover` and the named events are shorthand proposed here for what core/05 §3 describes in prose.

### 6.3 Open issues in the contract

| # | Issue | Why it matters | Who closes it |
|---|---|---|---|
| 1 | **Async foreign methods untested.** `load`, `request`, `restore` and `prepare` are async methods that Swift or Kotlin implement. The spike's only foreign method was a plain sync `on_event`. | If they misbehave, the adapter shape changes. | Proposed spike ([CORE-005 draft §7](../../docs/adr/CORE-005-bindings.md#7-follow-ups-not-applied-here)) |
| 2 | **Rule 2 isn't followed.** `DisplayCaps` and `AudioOutputCaps` use `control()`, and `MediaSession`, `A11yBridge` and `Lifecycle` show no `capabilities()`. | The support-bundle dump ([CORE-130](../../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance)) needs one form. | Sean, on proposal: all sixteen get `capabilities()` |
| 3 | **Large snapshots unmeasured.** The spike's records were small. A home screen with 8 rails of 40 cards may cost far more per call. | Rule 1 may not be enough on 1 GB sticks. | Proposed extension of [AND-155](../../backlog/android.md) |
| 4 | **Callbacks during teardown not tested** ([RESULT.md](../../spikes/core-bindings/RESULT.md)). | `Lifecycle.Terminating` relies on it. | Proposed: add to CORE-128 |
| 5 | **Cast receiver has no tokens** (`SecureStore` is n/a in [core/05 §4](05-surface-adapter-contract.md#4-implementation-map-summary)), but the table says `SecureStore` is required everywhere. | Contradiction, small. | Proposal: "None" allowed for `receiver` builds |
| 6 | **Vega's cells are "verify"** in core/05 §4. | Contract tests can't pass on unknowns. | Vega spikes, CP-0.3 |
| 7 | **`NetworkAccess` covers SSDP** but the [Apple entitlement plan](../surfaces/apple-identifiers.md#3-entitlements-and-permissions) recommends no multicast unless SSDP is in scope. | Decides an Apple approval request. | Sean |

### 6.4 Contract tests carried from core/05

[CORE-128](../../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) is Phase 1. It should at least prove these three, named in [core/05 §5](05-surface-adapter-contract.md#5-conformance):

- `DisplayCaps.restore` is idempotent and works after a simulated crash.
- `PlayerEngine` emits `Position` at 1–4 Hz and `Ended` exactly once.
- `SecureStore` round-trips 4 KB values.

## 7. Proposed changes, not applied

| File or ticket | Change | Reason |
|---|---|---|
| CORE-006 | Reword title to "six action groups", name Sean as reviewer, and move "fakes published" to CORE-007 | §1 |
| CORE-127 | Split: "contract v0 described" (Phase 0, this file) and "interfaces generated" (after CORE-096) | Can't generate before the generators exist |
| core/01 §4.2, §5.1 | Adopt §3.2 option C | Call budget |
| core/05 §1 | Add rules 6 and 7 from §6.1 | Spike, and core/05's own sketches |
| CORE-002 follow-up | New ticket: spike async foreign interfaces | §6.3 issue 1 |
| AND-155 | Add "large snapshot" cost to the measurements | §6.3 issue 3 |
| core/01 §5.3 rule 4 | Remove "paid features are flags inside the core" | It conflicts with DR-49's recommendation; see [PGM-050 draft §3](../../docs/adr/PGM-050-licence-unlocks.md#3-what-this-means-for-the-design) |
