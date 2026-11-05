# Plan: shared core (Rust)

_Status: plan for review. Nothing is built. Backlog: [backlog/core.md](../backlog/core.md) (prefix `CORE`)._
_Inputs: [program plan](00-program-plan.md), [tech-stack evaluation §1, §3, §6](../docs/tech-stack-evaluation.md)._

## 1. The answer first

The shared core is **one Rust library that every app and the server link**.
It holds the logic that must behave the same everywhere: talking to the server, syncing watch state, storing data offline, downloading, and deciding how a file should play.
It does **not** draw anything, own focus, or play video. Each platform does that natively.

It reaches each app in one of three ways:

| App | How it links the core |
|---|---|
| Apple (Swift) | UniFFI-generated Swift bindings, shipped as an XCFramework |
| Android (Kotlin) | UniFFI-generated Kotlin bindings, shipped as an AAR with `.so` files per CPU type |
| Windows/Linux desktop (Tauri) | Linked in-process; Tauri commands expose it to the web UI |
| Browser, webOS, Tizen | Only small pure modules (playback decision, media-info parsing) compiled to WebAssembly. The API client stays TypeScript, generated from the same OpenAPI spec. |
| Server | Normal Rust crates (`decision`, `mediainfo`, `sync-model`) shared directly |

**Why this matters to people:** "continue watching" is right on every device (D8), a file plays the same way on every device that can play it (D1), and downloads behave the same on phone and desktop (D15).

## 2. Goals and non-goals

**Goals**
1. One implementation of sync, playback decisions, downloads and offline caching.
2. Offline-first: every app works from its local cache and queues changes while offline.
3. Small and fast: adds ≤ 6 MB per app per CPU type; cold open of the local database ≤ 50 ms on a mid-range phone.
4. Stable, versioned interface to the apps, so a core update never surprises a UI team.
5. Testable on a laptop without any device: the core has its own simulator for servers and networks.

**Non-goals**
- UI, focus, gestures, accessibility, video rendering, OS integrations (Now Playing, PiP, notifications).
- Subtitle *rendering* (stays native: libass via mpv, platform renderers). The core handles subtitle *selection, search and timing data*.
- A full CRDT library. We use a simpler event log (decision A5).

## 3. Journeys and deltas covered

| ID | How the core serves it |
|---|---|
| J3 Pair a device | Server discovery (LAN mDNS + cloud directory), device-code login flow |
| J4 Browse and play | Cached home screen, view-model ordering for rails, resume points |
| J5 Enthusiast playback | Capability model and playback decision with a human-readable "why" |
| J7 Offline | Download manager, storage rules, offline progress queue |
| J9 Tracks | Track selection rules and per-show/per-profile memory |
| J12 Diagnose | Structured playback-session log the app can show and send |
| J13 Handoff | Session handoff messages over the server's WebSocket |
| D1, D2, D3, D4, D7, D8, D15, D17 | See modules below |

## 4. Design plan (what designers own here)

The core has no screens, but it decides much of what screens *say*. Design owns:

1. **Decision explanations.** Every playback decision returns a structured reason (`reason_code` + parameters). Design writes the plain-language strings for each code, in every supported language. Example: `AUDIO_TRUEHD_NOT_SUPPORTED_BY_DEVICE` → "Your TV can't play this soundtrack directly, so we're converting it to Dolby Digital Plus."
2. **Error vocabulary.** One error catalogue shared by all apps: code, severity, user message, admin message, suggested fix action. Design owns the messages; engineering owns the codes.
3. **Rail and ranking rules.** "Continue watching", "Next up", "Recently added" ordering rules are product decisions, written down as specs the core implements.
4. **Download rules UI model.** The rule types ("keep next N unwatched", "whole season", "this playlist") are designed first, then implemented as data types.
5. **Sync conflict copy.** For the rare visible conflict (for example, two devices renamed the same playlist), design writes the resolution messages.

## 5. Engineering plan

### 5.1 Crate layout

```
core/
  crates/
    api-client/        typed client generated from server OpenAPI; auth refresh; retries; backoff
    discovery/         LAN mDNS/SSDP discovery; cloud directory lookup; reachability probe
    connect/           connection strategy: direct → iroh QUIC peer-to-peer → relay (A6)
    auth/              device-code flow; token storage interface (platform keychain via callback)
    store/             local SQLite (rusqlite), migrations, metadata cache, image-cache index
    sync/              event log with hybrid logical clocks (HLC); per-field merge rules; offline queue
    decision/          capability model + direct play / remux / transcode decision + reasons  (shared with server)
    mediainfo/         codec strings, HDR/Dolby Vision profile detection, container facts  (shared with server)
    tracks/            audio/subtitle selection rules; per-show/per-profile memory; subtitle search client
    downloads/         download queue; resume; quotas; rules engine; transcode-for-download requests
    session/           playback session tracking; progress reporting; handoff; structured session log
    viewmodels/        home rails ordering, continue-watching rules, search ranking helpers
    errors/            shared error catalogue (codes, severity, fix actions)
    diagnostics/       local log ring buffer; opt-in crash/diagnostic bundle builder (D17)
  bindings/
    uniffi/            the one UDL/proc-macro surface exported to Swift and Kotlin
    wasm/              wasm-bindgen exports for decision + mediainfo only
    tauri/             thin Tauri command layer for desktop
  sim/                 fake server, fake network conditions, scripted scenarios for tests
```

### 5.2 The public interface

- **One facade per concern** (`Library`, `Playback`, `Downloads`, `Sync`, `Account`, `Diagnostics`). Apps never see internal crates.
- **Async everywhere.** UniFFI async functions map to Swift `async` and Kotlin coroutines.
- **Observation by streams.** Apps subscribe to changes (for example "continue watching changed") instead of polling. Exposed as callback interfaces in UniFFI and as events in Tauri.
- **Platform services injected by the app** through callback interfaces: secure storage (Keychain / Android Keystore / OS credential store), background-task scheduling, network-reachability signals, file paths.
- **Versioning.** The interface is semver-versioned. A breaking change needs a decision ticket and a migration note. UniFFI is pre-1.0, so we pin its version and upgrade deliberately.

### 5.3 Playback decision ("the brain")

Input:
- **Device capability profile.** Reported by each app's native probe: video codecs and profiles/levels, max resolution and frame rate, HDR formats (HDR10, HDR10+, HLG, Dolby Vision profiles 5/7/8.x/10), audio codecs, passthrough formats, channel count, subtitle formats it can render, container support, max bitrate, network type.
- **Media facts** from the server's `mediainfo`.
- **User and owner policy**: quality limits, remote bitrate caps, "prefer original audio", and a transcoding on/off setting ([DR-55](../product/00-product-plan.md#120-decision-log)).

Output:
- A **plan**: `direct_play`, `direct_stream` (remux container only), `transcode_audio`, `transcode_video`, or `burn_subtitles` — per stream.
- A **reason list** with codes (see design §4).
- **Alternatives** the user can pick (for example "convert audio only", "pick the 1080p version"), found in the stream details panel.

Rules we commit to:
- Never transcode video if only audio or container is the problem.
- Never burn in subtitles if the client can render them (ASS and PGS are renderable on every native client we build; D7).
- Dolby Vision profile 7 → the server's metadata-rewrite to 8.1 when the device supports 8.1 but not 7 (D2).
- The same crate runs on the server, so server and client always agree.

### 5.4 Sync engine

_The one source for merge rules is now [core/docs/sync-rules.md](../core/docs/sync-rules.md)._

- Each change is an **event**: `(entity, field, value, HLC timestamp, device id)`.
- Per-field rules: progress = "max position unless explicitly reset"; watched flag = last writer wins; ratings = last writer wins; playlist order = operation log.
- Offline queue persists in `store`. On reconnect, the core pushes, then pulls, then rebuilds affected view models.
- Server keeps the authoritative log and compacts it.
- Property tests: random offline/online sequences across 3 simulated devices must converge.

### 5.5 Download manager

- Rules engine: "next N unwatched", "season", "playlist", "this item"; storage cap; Wi-Fi only; auto-delete watched.
- Asks the server for a **download rendition** when the original is too big or unplayable (uses `decision`).
- Resumable HTTP range downloads; checksum verify; the platform runs the actual background transfer where the OS requires it (iOS `URLSession` background, Android `WorkManager`), driven by core instructions through a callback interface.
- Every download ends in **done** or **failed with a reason** (D15).

### 5.6 Connection strategy (A6)

`connect` tries, in order: last-known good route → LAN direct → public direct (UPnP/our DNS name + TLS) → iroh QUIC hole punching → relay. It records which route worked and why the others failed, for J12 diagnostics.

### 5.7 Build and distribution

| Target | Output | Notes |
|---|---|---|
| Apple | XCFramework (iOS device, iOS sim, tvOS device, tvOS sim, macOS universal) + Swift package | Built in CI on macOS runners |
| Android | AAR with `arm64-v8a`, `armeabi-v7a` (TV sticks), `x86_64` (emulator) | cargo-ndk |
| Desktop | Static lib linked into the Tauri binary | Windows x64/ARM64, Linux x64/ARM64 |
| Web | `.wasm` for `decision` + `mediainfo` only, ≤ 300 KB gzipped | Optional on TV web; JS fallback if WebAssembly is missing |
| Server | Crates via workspace path dependencies | Same repo (monorepo) |

### 5.8 Testing

- Unit and property tests per crate (`proptest`) — sync convergence, decision rules.
- **Decision golden tests**: a table of (device profile × media file) → expected plan, checked into the repo, reviewed by the playback specialists. Built from the reference media library and the device test matrix.
- Binding tests: a tiny Swift and Kotlin test app runs a smoke suite on every core release.
- `sim/` scenarios: flaky network, server restart, clock skew of ±10 minutes, 50k-item library.
- Performance budgets in CI: DB open ≤ 50 ms, home view model ≤ 30 ms from cache on a reference laptop (scaled targets for phones measured in device lab).

## 6. Phase-0 spikes

| Spike | Question | Pass | Fail → |
|---|---|---|---|
| **S-CORE-1** UniFFI hello-world | Can one Rust crate expose async functions and callback streams to SwiftUI (iOS + tvOS) and Compose (phone + TV) cleanly? | Async call, callback stream and error mapping work on all four; binary size added ≤ 6 MB per arch; build in CI < 15 min. | Consider per-platform thin wrappers over a C ABI; re-evaluate Kotlin Multiplatform for Android-only logic. |
| **S-CORE-2** Sync convergence | Does the HLC event-log model converge under offline edits? | 10,000 random property-test runs across 3 devices converge; no lost progress. | Adopt a CRDT library (Automerge or similar) for the affected entities. |
| **S-CORE-3** WebAssembly on old TVs | Does the `decision` WASM module run on webOS 5 / Tizen 5.5? | Loads and runs in ≤ 100 ms on 2020 models. | Ship a TypeScript port of `decision` for TV web, generated from the same golden tests. |

## 7. Risks

| Risk | Impact | Mitigation |
|---|---|---|
| UniFFI breaking changes (pre-1.0) | Binding churn | Pin version; one owner; upgrade quarterly behind a ticket |
| Cross-language debugging | Slower fixes | Structured logs with correlation IDs; symbol upload for crash reports |
| Rust hiring | Slower staffing | Keep the core small; UI teams never need Rust to ship screens |
| Core becomes a bottleneck | UI teams blocked | Interface-first: publish the facade with fakes before implementation |
| Web drifts from core (TypeScript client) | Inconsistent behaviour | Same OpenAPI spec; shared golden tests run against both |

## 8. Milestones

| Phase | Milestone | Exit test |
|---|---|---|
| 0 | Spikes S-CORE-1..3 done; crate layout and facade drafted | Pass/fail recorded |
| 1 | Core v0: api-client, auth, store, sync, decision, mediainfo, errors | Web and server use `decision`; sync passes property tests |
| 2 | Core v1 for TV apps: discovery, connect, session, tracks, viewmodels | tvOS and Android TV apps run entirely on core; golden tests green on device matrix |
| 3 | Core v1.1 for mobile: downloads, diagnostics | Airplane-mode test suite passes on iOS and Android |
| 4 | Desktop binding via Tauri | Desktop app uses core in-process; same golden tests |
| 5 | 1.0 freeze | Interface frozen; changelog and migration guide published |
