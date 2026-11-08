# Core 01 — The headless app core

_Status: plan for review. Nothing is built. Written 2026-10-29._
_Extends [plans/02-shared-core.md](../../plans/02-shared-core.md). Backlog prefix `CORE`. Parent: [00-engineering-plan.md](../00-engineering-plan.md)._

## 1. The answer first

The app core is **every app's brain without a face**.
It knows what is on each screen, in what order, which actions are possible, what happens when one is pressed, and what to say when something goes wrong.
It does not know what a pixel, a focus ring or a touch is.

Each surface asks the core for a **view-state** (a plain data snapshot of one screen), draws it, and sends back **actions** (what the user asked for).
The core runs the action, talks to the server, updates the view-state, and tells the surface which screen changed.

This is the same loop Stremio uses on Android and web (Action → state update → effects), which the decompile found "clean and testable" ([stremio-channels.md §"What one core buys"](../../research/teardown/decompile/stremio-channels.md)).
We add what Stremio left out: the playback decision and the player state machine live inside the core too, and every binding is generated from one definition.

## 2. What moves into the core (and what does not)

### 2.1 Feature logic that lives in Rust

| Feature | What the core owns | What the surface owns |
|---|---|---|
| Server choice and onboarding (GP-1) | Discovery results, "server missing / unreachable / waiting for approval" states and copy keys ([context-of-use.md §2.8](../../research/surfaces/context-of-use.md)) | The screens; the OS permission prompt |
| Pairing and sign-in (GP-2) | Device-code flow, local-approval flow, QR payload, countdown, retry rules ([core/04](04-identity-pairing-networking.md)) | Rendering the code and QR; passkey UI on phones |
| Who's watching (GP-3) | Profile list, "ask on launch" rule, PIN gate state, child-lock rules, mapping of OS users to profiles | Avatar layout; PIN pad; tvOS/Google TV user signals via `Lifecycle` |
| Home (GP-4) | Rail list and order, items per rail, Continue Watching rules, "remove from Continue Watching", empty and offline states (CORE-062/063) | Rails as rows, grids or lists per size class |
| Find (GP-5) | Search index, typo-tolerant ranking, recent searches, "popular in your library", filters and sort (CORE-064) | Keyboard, voice entry, result layout |
| Detail (GP-6) | Item facts, versions/editions, primary action ("Resume 38 min left" vs "Play"), season/episode lists, track summary, "why might this not play here" hints | Hero artwork, layout |
| Start playback (GP-7) | Capability model, decision, engine choice, display/audio requests, reasons ([core/02](02-playback-core.md)) | Running the engine and the display switch |
| Watching (GP-8) | Player state machine, on-screen control model, track lists and labels, skip intro/credits, chapter list, stream-details panel content | Drawing the controls; gesture and key mapping |
| Finish (GP-9) | Up-next countdown, mark watched, rating prompt rules, return target | Countdown card animation |
| Continue elsewhere (GP-10) | Progress sync, handoff banner state, take-over protocol ([core/03](03-data-sync-offline.md), [core/04](04-identity-pairing-networking.md)) | Banner placement |
| Downloads | Rules, queue, quotas, states and reasons (CORE-070–076) | The OS transfer service through `BackgroundWork` |
| Music mode | Queue, shuffle/repeat, gapless hints, "continue listening", radio seeds | Now Playing screen, car templates |
| Kids profiles | Rating ceiling, allowed libraries, time windows, artwork filtering, PIN rules (SRV-037 enforced server-side too) | PIN pad |
| Phone-as-remote, take-over | Remote session protocol, target list, latency budget ([core/04 §7](04-identity-pairing-networking.md)) | Remote screen; receiving key events on TV |
| Settings | Setting schema, defaults per surface, validation, sync scope (device vs profile) | Settings screen layout |
| Diagnostics | Session timeline, capability dump, support bundle builder (CORE-061, CORE-083) | "Report a problem" entry point |
| Launcher feeds | One **media-browse view** (tree + Continue Watching + Recently Added + Now Playing) that Top Shelf, Engage, Watch Next, Fire TV rows, widgets, CarPlay and Android Auto all read | The OS-specific publishing through `LauncherIntegration` |

### 2.2 What stays out of the core

- Pixels, layout, focus movement, gestures, motion, haptics.
- The accessibility tree (the core provides labels, roles and positions such as "4 of 20"; the surface builds the tree through `A11yBridge`).
- Video and audio decode, rendering, subtitle rendering (the core picks the track and gives timing; libass, PGS and platform renderers draw).
- OS integrations themselves (the core provides the data they show).

**Test of the boundary:** if a bug would make Apple TV and Android TV disagree about *what* is shown or *what* happens, it is a core bug. If it only changes *how it looks or feels*, it is a surface bug.

## 3. Module list

This extends the crate layout in [plans/02 §5.1](../../plans/02-shared-core.md). New crates are marked **new**.

```
core/crates/
  runtime/        new  action → update → effects loop; Env trait; single-writer state actor
  screens/        new  view-state models per screen (replaces/absorbs `viewmodels`)
  nav/            new  navigation intents, route model, back-stack semantics, deep-link parser
  flags/          new  feature flags: build, surface, server-feature negotiation, kill switches
  i18n/           new  Fluent bundles; formats reasons, errors, plurals, durations; locale fallback
  profiles/       new  who's watching, PIN gate, child policy (client side), OS-user mapping
  media-browse/   new  launcher/car/widget feed model (one tree for every OS integration)
  remote/         new  phone-as-remote, take-over, handoff state (over server WebSocket)
  music/          new  queue, shuffle/repeat, gapless and crossfade hints, continue listening
  search/         new  local index + ranking (absorbs the search helper in `viewmodels`)
  telemetry/      new  event schema; routes to TelemetrySink; local-only default (A12)
  capabilities/   new  capability model, probe normaliser, model tables, quirks (core/02)
  player/         new  engine-agnostic player state machine, OSD model, markers, up next (core/02)
  decision/            direct play / remux / transcode + reasons (shared with server)
  mediainfo/           codec strings, HDR/DV detection, container facts (shared with server)
  tracks/              audio/subtitle selection and memory
  session/             playback session, progress reporting, session timeline (core/02 §9)
  api-client/          generated from OpenAPI; auth refresh; retries
  discovery/           mDNS/SSDP logic (sockets via NetworkAccess), cloud directory
  connect/             direct → iroh QUIC → relay ladder
  auth/                device code, local approval, token refresh (SecureStore)
  store/               storage abstraction; SQLite backend (native), KV backend (WASM)
  sync/                HLC event log, merge rules, offline queue
  downloads/           queue, rules, quotas, renditions (BackgroundWork)
  errors/              error catalogue
  diagnostics/         log ring buffer, capability dump, support bundle
core/bindings/
  api/            new  the ONE interface definition (Rust types + facade, annotated for every binding)
  uniffi/              Swift + Kotlin generated from `api/`
  wasm/                wasm-bindgen + generated TypeScript types from `api/`; Web Worker host
  tauri/               Tauri commands/events generated from `api/`; same TS types as wasm
  c/              new  optional C ABI (cbindgen) — only if the Vega Turbo Module route is chosen
core/sim/              fake server, fake adapters, scripted scenarios
```

Build features let one crate set produce several cores: `full` (native apps, desktop, browser), `tv-lite` (webOS, Tizen, Vega WebView: no iroh, KV store, smaller search index), `receiver` (Cast receiver: capabilities + decision + player FSM only), `server` (decision, mediainfo, sync model).

## 4. State model: unidirectional, observable view-state

### 4.1 The loop

```
 surface                    core (single-writer actor)                 adapters / server
 ───────                    ──────────────────────────                 ─────────────────
 dispatch(Action) ───────▶  update(state, action) → (state', effects)
                            effects ────────────────────────────────▶ Env: api, store, PlayerEngine,
                                                                       DisplayCaps, SecureStore …
                            ◀──────────────────────────── results arrive as Actions (EffectDone…)
 on_changed([ScreenId, version]) ◀── state' published as immutable snapshots
 snapshot(ScreenId) ──────▶ returns ViewState (Arc, cheap)
```

- **Actions** are plain enums: user intents (`OpenDetails{item}`, `Play{item, from}`, `SelectSubtitle{track}`, `RemoveFromContinueWatching{item}`), system events (`AppForegrounded`, `DisplayChanged`, `AudioRouteChanged`, `NetworkChanged`), and effect results.
- **`update` is pure.** It takes the old state and an action and returns the new state plus a list of effects. No I/O inside. This makes every rule testable on a laptop with the `sim/` harness.
- **Effects** run through the `Env` trait. `Env` is implemented by core services (API client, store) and by the surface adapters ([core/05](05-surface-adapter-contract.md)). Tests swap in fakes.
- **Change events name what changed** (`[Home v42, Player v918]`), and the surface re-reads only those screens. This is Stremio's "event names the change, re-read that" pattern ([stremio-channels.md §"Lessons" 1](../../research/teardown/decompile/stremio-channels.md)). It keeps the bridge small and avoids pushing large payloads on every tick.

### 4.2 View-state is semantic, not visual

A view-state says *what* is there, never *how* it looks.

```rust
pub struct HomeState {
    pub status: LoadStatus,                 // Fresh | Cached{age} | Offline | Error(CoreError)
    pub profile: ProfileChip,               // avatar id, name, is_child
    pub rails: Vec<Rail>,                   // order is product-defined (CORE-063)
    pub banner: Option<Banner>,             // e.g. handoff "Playing on Bedroom iPad — continue here?"
}
pub struct Rail { pub id: RailId, pub title: Msg, pub kind: RailKind, pub items: Vec<CardModel>, pub more: Option<Intent> }
pub struct CardModel {
    pub item: ItemRef, pub title: String, pub subtitle: Option<Msg>,
    pub art: ArtRefs,                        // poster/backdrop/logo ids + server colour (A11)
    pub progress: Option<Progress>,          // fraction + Msg "38 min left"
    pub badges: Vec<Badge>,                  // 4K, DV, Atmos — only if this device will actually get them
    pub primary: Intent,                     // what OK/tap does
    pub context: Vec<Action>,                // long-press / menu items (same list on every surface)
    pub a11y: A11yLabel,                     // "Dune, film, 2021, 38 minutes left, 4 of 20"
}
```

- `Msg` is an i18n key plus arguments. The core formats it with Fluent when the surface asks, so plural and number rules are identical everywhere (§7).
- **Badges are honest.** A "Dolby Vision" badge appears only if the decision engine expects this device to output DV for that file. That is a product rule (principle 1, "play it as it was made") that only a core-level decision can enforce.
- Surfaces map snapshots onto their own observation systems: Swift `@Observable` models, Kotlin `StateFlow`, Solid signals. They hold no business state of their own beyond transient UI state (scroll offset, which card is focused).

### 4.3 Navigation intents

The core decides *where* an action leads; the surface decides *how* to get there.

- `Intent::Navigate(Route)` with `Route` = `Home`, `Library{id}`, `Details{item}`, `Season{show, n}`, `Person{id}`, `Search{query?}`, `Player{session}`, `Settings{section}`, `Profiles`, `Pairing`, `Downloads`, `Diagnostics{session?}`, `Music(...)`.
- `Intent::Back` means "go to the parent" in one shared hierarchy. Each surface maps it to its own back mechanism: hardware Back on TV, navigation bar and edge swipe on iOS, system back on Android, browser history on web ([context-of-use.md §4.2](../../research/surfaces/context-of-use.md)).
- Deep links (`/item/<id>`, `/play/<id>?t=`, invite and pairing links) are parsed by `nav` into routes, so Top Shelf, Engage cards, App Links, universal links and `webOSLaunch` params all land the same way.
- The core never holds a back stack of rendered screens. It holds the *route history* so it can answer "what is the parent?" and restore after a process kill.

### 4.4 Transient UI state stays in the surface

Focus position, scroll offset, open/closed menus and animation progress never cross the bridge. The surface may save them in `Lifecycle` restore data. Crossing the bridge on every focus move would break the TV's 100 ms focus budget ([context-of-use.md §4.1](../../research/surfaces/context-of-use.md) rule 9).

## 5. The boundary: one definition, three transports

### 5.1 What the boundary looks like

The facade stays tiny, as the decompile recommends (Stremio's whole Android app runs through five JNI calls) ([stremio-channels.md §"Lessons" 1](../../research/teardown/decompile/stremio-channels.md)):

```rust
#[export]  // one annotation set, consumed by uniffi, wasm and tauri generators
pub trait AppCore {
    fn start(config: CoreConfig, adapters: Adapters) -> Result<CoreHandle, CoreError>;
    fn dispatch(&self, action: Action);                      // non-blocking, never fails
    fn snapshot(&self, screen: ScreenId) -> ViewState;       // cheap, immutable
    fn subscribe(&self, listener: Box<dyn ChangeListener>);  // [ScreenId, version] batches
    fn format(&self, msg: Msg) -> String;                    // i18n
    async fn call(&self, req: DirectCall) -> Result<DirectReply, CoreError>; // rare request/response
}
```

- `DirectCall` covers the few things that are naturally request/response: "decide this file now" for a capability dump, "build a support bundle", "validate this server address".
- `Adapters` is a record of callback interfaces, one per adapter in [core/05](05-surface-adapter-contract.md).
- Everything else is an `Action` in and a `ViewState` out.

### 5.2 Transport options compared

| Host | Option | How | Pros | Cons | Verdict |
|---|---|---|---|---|---|
| Swift (iOS, iPadOS, tvOS, macOS) | UniFFI | Generated Swift; async → `async`; callbacks → `AsyncStream` | Proven in plans/05; typed | Pre-1.0 churn (pin version, CORE-005) | **Use** |
| Kotlin (Android, Fire OS) | UniFFI | Generated Kotlin; async → coroutines; callbacks → `Flow` | Typed; one `.so` per ABI | Same churn; JNI cost per call (keep calls coarse) | **Use** |
| Browser | (a) TS client + WASM decision only (current plans/02–03) | TS re-implements view-state, sync, offline | Small bundle | **Two implementations of feature logic — the Stremio drift** | Reject |
| | (b) Full core as WASM in a Web Worker | wasm-bindgen; JSON or `serde-wasm-bindgen` messages; TS types generated from `api/` | One logic everywhere; worker keeps the UI thread free | Bundle size; WASM memory; debugging across the worker | **Use (`full`)** |
| TV web (webOS 6, Tizen 6) | (b) with `tv-lite` | Single-thread, no SIMD (not guaranteed on Chromium 76/79) ([smart-tv.md §A.2](../../research/surfaces/smart-tv.md)) | Same logic on 1–1.5 GB sets | Start time and memory on 2021 sets unproven | **Use, gated by CORE-097** |
| | (c) TS port of the core | Hand-written | Smallest | Drift; doubles QA | Fallback for `decision` only (CORE-048) |
| Desktop (Tauri) | Native in-process + IPC | Core runs natively in the Tauri process; the Solid UI talks over Tauri commands/events using **the same generated message types as WASM** | Native speed, native SQLite, iroh | Two transports for one UI | **Use; one `CoreClient` TS package, two transports** |
| Vega (RN + WebView) | (b) WASM inside the WebView | Same as TV web | Reuses the TV build | WebView memory inside a 400 MiB guideline on 1 GB ([google-amazon.md §7.3](../../research/surfaces/google-amazon.md)) | **Use by default** |
| | (d) Rust static lib in a C++ Turbo Module | C ABI (`bindings/c`) under Vega codegen | Core outside the WebView; could feed an RN UI | Toolchain, triple, libc, sandbox all unconfirmed ([google-amazon.md §7.2](../../research/surfaces/google-amazon.md)) | **Spike (TVW-107)**; needed only if the UI moves to RN |
| Cast receiver | (b) with `receiver` features | Capabilities + decision + player FSM | Same reasons on the TV as on the phone | Receiver page weight | **Use** |

**Why not a JS binding generated from Rust instead of WASM** (for example running the core as a Node add-on)? None of our JS hosts can load native code except Tauri (already native) and Vega (Turbo Module, covered by option d). WASM is the only portable choice for browsers and TVs.

**React Native UI on Vega would change this.** Hermes (RN's JavaScript engine) has no dependable WASM support (verify), so an RN UI implies option (d). That is one more reason to keep the WebView UI on Vega (E11).

### 5.3 The Stremio lesson, applied

Stremio hand-maintains protobuf for Android and JSON for web; the Android binding went private and drifted ([stremio-channels.md §"What one core buys" and "Lessons" 2](../../research/teardown/decompile/stremio-channels.md)). Our rules:

1. **One source of truth:** the `bindings/api` crate. Swift, Kotlin and TypeScript types are generated from it in CI. Nobody edits generated files.
2. **One `CoreClient` package for every JS host** with pluggable transports (`worker-wasm`, `tauri-ipc`). The Solid app does not know which one it has.
3. **The same conformance suite runs against every binding** (CORE-092 extended in CORE-100): Swift, Kotlin, WASM-in-Node, WASM-in-TV-browser, Tauri.
4. **No private forks of a binding.** Paid features, if any (PGM-001), are flags inside the core, not separate bindings (the Stremio premium fork lesson).

## 6. Threading and scheduling

| Rule | Detail |
|---|---|
| One writer | All state lives in one actor task. `update` runs there, in order. No locks around state. |
| Cheap reads | Snapshots are `Arc`-shared immutable values. `snapshot()` never blocks on the actor. |
| Async runtime | Native: a small Tokio multi-thread runtime (2 worker threads on TV sticks, 4 elsewhere) for I/O. WASM: single-thread executor in the Web Worker. |
| Never block the UI thread | `dispatch` returns immediately. `call` is async. Bindings marshal change callbacks to the main thread (Swift `MainActor`, Kotlin `Dispatchers.Main`, worker `postMessage` → UI thread). |
| High-rate player data | Playback position, buffer level and bitrate samples go from `PlayerEngine` to the core at 1–4 Hz, not per frame. The OSD's scrub preview runs in the surface and commits a `Seek` action on release. |
| Back-pressure | Effect queues are bounded. If the server is slow, older refresh requests for the same screen are dropped, not queued (latest wins). |
| Cancellation | Leaving a screen cancels its outstanding effects (e.g. search-as-you-type keeps only the last query). |
| Background | Long work (downloads, sync push) is *requested* from `BackgroundWork`; the OS decides when it runs. The core resumes from persisted queue state. |

## 7. Feature flags and i18n

### 7.1 Feature flags

Four sources, applied in this order (later can only turn a feature **off**, never on):

1. **Build features** (`full`, `tv-lite`, `receiver`).
2. **Surface declaration** at `start`: what this surface can do (e.g. `downloads: false` on tvOS, `pip: user_initiated_only` on Android TV).
3. **Server features** from `/.well-known/server` (SRV-024): API version, enabled modules (music, live TV, watch together), owner policy.
4. **Kill switches** set by the owner on the server (e.g. disable take-over on a guest-heavy server).

There is **no remote config from our cloud.** Flags never phone home (A12, D17).
Every view-state field that depends on a flag is computed in the core, so a disabled feature disappears identically on every surface.

### 7.2 Strings and translation

- One set of **Fluent** files (`.ftl`) in the repo is the source for every string.
- The build generates platform string files from it (Xcode string catalogs, Android `strings.xml`, TS JSON), so platform tooling, store localisation and pseudo-localisation still work.
- The core embeds the subset it formats itself: reason codes, errors, durations ("38 min left"), counts, relative dates. This guarantees "Your TV can't play this soundtrack directly…" reads the same everywhere (plans/02 §4.1).
- Right-to-left and locale fallback rules are core logic; mirroring layout is the surface's job.

## 8. Error model and ABI versioning

### 8.1 Errors

```rust
pub struct CoreError {
    pub code: ErrorCode,            // e.g. NET.SERVER_UNREACHABLE, AUTH.TOKEN_REVOKED, PLAY.ENGINE_FAILED
    pub severity: Severity,         // Info | Warn | Blocking
    pub retryable: bool,
    pub user: Msg,                  // plain sentence for watchers
    pub admin: Option<Msg>,         // detail for admins (role-gated)
    pub fix: Option<FixAction>,     // Retry | WakeServer | OpenRemoteAccessHelp | UseDownloads | AskAdmin{name} …
    pub correlation_id: CorrelationId, // links client log, server log and session timeline
    pub causes: Vec<CauseFrame>,    // machine detail for the support bundle only
}
```

- Codes come from the shared catalogue (CORE-080); copy from design (CORE-081).
- **Screen-level errors live in view-state** (`LoadStatus::Error`), not in exceptions. The surface draws them; it never has to catch and translate.
- Direct calls map to native forms: a Swift `Error` enum, a Kotlin sealed exception, a TS discriminated union. All generated.
- Rule from the context research: never show a technical code first; always give one next action ([context-of-use.md §2.8](../../research/surfaces/context-of-use.md)). `fix` is required for every `Blocking` error.

### 8.2 Versioning the core ↔ surface ABI

| Layer | Version | Rule |
|---|---|---|
| Facade + message schema (`bindings/api`) | Semver `core-abi MAJOR.MINOR` | Adding a field or action = MINOR. Removing/renaming = MAJOR, needs a decision ticket and migration note (plans/02 §5.2). |
| Native apps (Swift, Kotlin) | Core is statically linked into each release | A mismatch is a build error, never a runtime surprise. |
| JS hosts | WASM file and UI bundle ship together | The loader checks `core-abi` against the UI's expected version and refuses to start with a clear error if they differ (protects against stale caches on TVs). |
| Tauri | Shell and UI bundled and signed together | Same check; matches the decompile's "freeze a versioned shell ↔ UI contract" advice ([decompile summary, finding 9](../../research/teardown/decompile/00-summary.md)). |
| Server API | OpenAPI version; server supports current and previous (SRV-025) | Core supports server N and N−1; newer server features hide behind server-feature flags (§7.1). |
| Decision rules | `decision_rules_version` | Client and server report it on every session; if they differ, the server's plan wins and the mismatch is logged (core/02 §3.5). |

**CI gate (CORE-101):** `cargo-semver-checks` on `bindings/api`, plus a diff of generated Swift/Kotlin/TS signatures. A breaking diff without a MAJOR bump fails the build.

**Enum numbers are append-only.** UniFFI (0.32) sends an enum case to Swift and Kotlin as its place in the Rust declaration, counting from 1. It ignores the Rust discriminant on the wire. So adding a case anywhere but the end shifts every case after it, which is a breaking change. The rules:
- A new case goes at the end of its enum. That's MINOR.
- Moving, renumbering or removing a case is MAJOR.
- Every enum of plain names states its numbers, from 1 in the order written (`#[repr(u8)]` or `#[repr(u16)]`, `Case = N`). Swift shows the number as the raw value and Kotlin as `value`, so an app can log or store it. It must equal the case's place, so it's the same number that crosses the boundary.
- Enums whose cases carry fields can't have raw values in Swift. For them only the order counts.
- The error catalogue (`error_catalogue!` in `core/crates/errors`) follows the same rule. A new code goes at the end of the list, with a comment naming its area. Its string form, such as `AUTH.TOKEN_REVOKED`, never changes either.
- TypeScript and WebAssembly carry the camelCase name, never a number.

`core/scripts/abi-check.py` enforces this. It fails when a number doesn't match its place, and when, against the base branch, a case moved or went without a MAJOR bump. `core/scripts/test_abi_check.py` tests it. `core-abi` 2.0 brought this in, before any app shipped: 1.5 had shifted existing `ErrorCode` numbers by adding codes in the middle.

## 9. Size and memory budgets per surface

These replace the single "≤ 6 MB per CPU type" goal (plans/02 §2 goal 3). All are **proposals** to be confirmed by CORE-099 measurements. Sizes are for the core alone, release build, stripped.

| Surface | Build | Download size added (compressed) | Installed size | Core heap at steady state | Basis |
|---|---|---|---|---|---|
| `ios`, `ipados` | `full`, arm64 | ≤ 6 MB | ≤ 14 MB | ≤ 40 MB | App Store cellular download is user-controlled; keep lean ([apple.md §8.3](../../research/surfaces/apple.md)) (assumption) |
| `tvos` | `full`, arm64 | ≤ 6 MB | ≤ 14 MB | ≤ 40 MB; DB in Caches (E12) | [apple.md §3.2](../../research/surfaces/apple.md) |
| `macos` | `full`, universal | ≤ 10 MB | ≤ 28 MB | ≤ 60 MB | (assumption) |
| `android-tv`, `fire-os` | `full`, armeabi-v7a **and** arm64-v8a, 16 KB aligned | ≤ 6 MB per ABI | ≤ 14 MB per ABI | ≤ 35 MB (1 GB sticks: 280 MB total app cap cited, verify) | [google-amazon.md §3.2, §3.6](../../research/surfaces/google-amazon.md) |
| `android-mobile` | `full`, arm64 (+armv7, x86_64) | ≤ 6 MB per ABI | ≤ 14 MB | ≤ 40 MB | plans/06 |
| `web` | `full` WASM | ≤ 1.2 MB gzipped (core); loads after first paint | — | ≤ 48 MB WASM memory | iPhone Safari WASM memory limit (verify) ([desktop-console-web-server.md §8.2](../../research/surfaces/desktop-console-web-server.md)) |
| `webos`, `tizen` | `tv-lite` WASM | ≤ 600 KB gzipped | — | ≤ 24 MB | 1–1.5 GB sets ([smart-tv.md §2.1](../../research/surfaces/smart-tv.md)) |
| `vega-os` | `tv-lite` WASM (or C ABI static lib) | ≤ 600 KB gzipped | — | ≤ 24 MB inside the < 400 MiB app guideline | [google-amazon.md §7.3](../../research/surfaces/google-amazon.md) |
| `cast-receiver` | `receiver` WASM | ≤ 300 KB gzipped | — | ≤ 12 MB | plans/02 §5.7 budget kept |
| `windows`, `linux` | `full`, native in Tauri | ≤ 10 MB | ≤ 28 MB | ≤ 60 MB | (assumption) |

**Biggest size risks:** iroh (QUIC + relay client), rustls + certificate roots, SQLite, Fluent bundles. `tv-lite` drops iroh (TVs use the server's DNS name or relay over HTTPS through `NetworkAccess`) and SQLite (KV over IndexedDB/`localStorage`).

## 10. Testing the app core

- **Pure `update` tests** for every screen: given state + action → expected state + effects. Run in milliseconds.
- **Scenario tests in `sim/`**: fake server, flaky network, server restart, clock skew, 50k items (CORE-090/091).
- **Snapshot golden tests for view-state:** the home, details and player view-state for a fixed library are stored as reviewed JSON. If a rule changes the order of rails, the diff is reviewed by design (CORE-063).
- **Binding conformance:** the same script drives Swift, Kotlin, WASM and Tauri builds and compares snapshots byte for byte (CORE-100).
- **Fakes for UI teams:** every facade and every view-state has a fake (CORE-007), so surface teams build screens before the server exists.

Details of surface-level acceptance tests are in [core/06](06-conformance-and-quality.md).

## 11. Risks

| Risk | Impact | Mitigation |
|---|---|---|
| WASM core too slow or too big on 2021 TVs | TV web falls back to a TS port and drift returns | CORE-097 measures on webOS 6 / Tizen 6 / Vega in Phase 0; `tv-lite` build; TS port only for `decision` |
| The core becomes a bottleneck for UI teams | Slower feature delivery | Interface-first with fakes (CORE-007); view-state reviewed with design before implementation |
| Over-centralising UI decisions | Surfaces feel generic | View-state is semantic only; layout, density and motion stay native; [experience/03-surface-variances.md](../../experience/03-surface-variances.md) defines deliberate differences |
| UniFFI breaking changes | Binding churn | Pin (CORE-005), quarterly upgrade ticket, conformance suite |
| Swift cancel does not reach Rust; Android calls cost 16–31 µs on emulators (spike, [RESULT](../../spikes/core-bindings/RESULT.md)) | Runaway work; slow lists if logic crosses per row | Generated cancel wrapper (CORE-146); one call per screen update; measure on hardware (AND-155) |
| Debugging across worker/FFI | Slow fixes | Correlation IDs on every action and effect; `diagnostics` ring buffer readable from every surface |

## 12. Changes to existing plans

- [plans/02](../../plans/02-shared-core.md) §1 table: web row changes from "only small pure modules" to "full core as WASM (`full` / `tv-lite`)"; desktop row adds "same message protocol as WASM".
- plans/02 §2: non-goals keep UI, focus and rendering; **add** view-state, navigation intents, flags, i18n formatting and player state machine to goals.
- plans/02 §5.1: crate layout extended as in §3; `viewmodels/` absorbed by `screens/` and `search/`.
- plans/02 §5.2: facade shrinks to `dispatch` / `snapshot` / `subscribe` / `format` / `call` (§5.1); the six named facades (`Library`, `Playback`, …) become action groups inside it.
- plans/02 §2 goal 3 and CORE-014: replaced by §9 budgets.
- [plans/03 §5.1](../../plans/03-web-and-tv-web.md): `packages/api` and `packages/state` become a thin `CoreClient` over the core; `core-wasm` becomes mandatory, not optional.

## 13. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-095 | Spike: headless runtime loop drives one screen on SwiftUI, Compose and Solid | spike | P0 | 0 | M | CORE-002 | A2, E1 | Home view-state from a fake server renders on tvOS, Android TV and browser from one `update` implementation; result recorded. |
| CORE-096 | Define `bindings/api` single interface crate with generators for UniFFI, WASM and Tauri | infra | P0 | 0 | M | CORE-005 | A2, E2 | Swift, Kotlin and TS types generate from one crate in CI; no hand-written binding files exist. |
| CORE-098 | `screens` crate: view-state models for GP-1…GP-10 screens | feature | P0 | 1 | L | CORE-095, CORE-063 | J4, D6 | Every golden-path screen has a view-state, fake and golden snapshot reviewed by design. |
| CORE-099 | Measure core size and heap per surface build | test | P0 | 1 | S | CORE-096 | — | Table in core/01 §9 filled with measured values; CI tracks them per target. |
| CORE-097 | Spike: full and `tv-lite` WASM core on webOS 6, Tizen 6 and Vega stick | spike | P0 | 0 | M | CORE-004, CORE-095 | A2, D5 | `tv-lite` loads in ≤ 400 ms cold and stays ≤ 24 MB on lab sets, or the TS-port fallback is recorded. |
| TVW-107 | Spike: Rust static library in a Vega C++ Turbo Module | spike | P2 | 0 | S | — | E11 | Static lib links and runs one `dispatch` on a Vega stick, or the blocker (triple, libc, sandbox) is recorded. |
| CORE-100 | Binding conformance suite across Swift, Kotlin, WASM and Tauri | test | P0 | 1 | M | CORE-096, CORE-092 | A2 | One scripted scenario yields identical view-state snapshots on every binding in CI. |
| CORE-101 | CI ABI-diff gate on `bindings/api` | infra | P0 | 1 | S | CORE-096 | E14 | A breaking change without a MAJOR `core-abi` bump fails the build. |
| CORE-102 | `nav` crate: routes, back semantics and deep-link parser | feature | P0 | 1 | M | CORE-098 | J4, J13 | Every deep link from Top Shelf, Engage, App Links and webOS launch params resolves to the same route in tests. |
| CORE-103 | `flags` crate with surface declarations and server-feature negotiation | feature | P0 | 1 | S | SRV-024 | A12 | A feature disabled by surface, server or owner disappears from view-state on every surface; no cloud call made. |
| CORE-104 | `i18n` crate: Fluent source → core formatting + generated platform string files | infra | P0 | 1 | M | — | D4 | One `.ftl` change updates Swift, Kotlin and TS strings in CI; reason strings format identically on all bindings. |
| CORE-105 | `media-browse` feed for launchers, widgets and car | feature | P1 | 2 | M | CORE-062 | J4, J8 | Top Shelf, Engage/Watch Next, Fire TV rows and CarPlay read one feed; golden test covers order and limits (Engage max 5). |
