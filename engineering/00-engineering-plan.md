# Engineering plan

_Status: plan for Sean's review. Nothing is built. Written 2026-10-29._
_This set sits above the component plans in [plans/](../plans/). Those stay as deep-dives. Where this set changes them, §9 says what and why._
_Inputs: [plans/00–08](../plans/), [research/surfaces/](../research/surfaces/) (all five files), [decompile summary](../research/teardown/decompile/00-summary.md), [backlog/](../backlog/), [docs/01–03](../docs/)._

## 1. The answer first

We build **one product** with **one headless app core**, and every screen plays video with its **own native engine**.

- The **server** owns the library, the users and the truth ([plans/01](../plans/01-server.md)).
- The **app core** is one Rust library that holds the feature logic: talking to the server, sync, offline, the "how should this file play?" decision, the player state machine, and the *state of every screen* (what is on it, in what order, what each button does).
- Each **surface** (one device class + OS + store, for example `tvos` or `webos`) renders that state with its own UI toolkit and plays video with its own engine. It implements a fixed set of **adapter interfaces** so the core can reach the hardware.
- The result: the same golden path (server ready → pair → who's watching → home → find → detail → play with the right picture and sound → finish → continue elsewhere) behaves the same everywhere. Only the interaction changes, on purpose.

**Why "headless" matters.** The decompile found that every rival ecosystem rewrites playback logic in each client (five separate Jellyfin device-profile builders; at least three separate mpv wrappers) and that 30–55% of each client is the same plumbing ([decompile summary, finding 3](../research/teardown/decompile/00-summary.md)). Stremio shares one Rust core but kept the playback decision in JavaScript and hand-wrote two different bridges that drifted apart ([stremio-channels.md §"Lessons"](../research/teardown/decompile/stremio-channels.md)). We avoid both mistakes. Logic is written once, in Rust. Bindings are generated from one definition.

**Why TV-first.** The TV is the golden surface and the hardest one: shared room, 3 m away, six buttons, no typing ([context-of-use.md, answer first](../research/surfaces/context-of-use.md)). A design that works there transfers to every other surface, as long as input and density adapt ([context-of-use.md §4.2](../research/surfaces/context-of-use.md)).

## 2. Intent

These are the promises the engineering set exists to keep.

1. **One product, not a family of apps.** Same words, same rail order, same Continue Watching, same track memory on every surface. A user moving from the TV to the phone should never wonder "which app am I in?"
2. **Native video everywhere** (decision A1). The platform's engine owns the picture. The UI is a layer on top. The one deliberate exception is the browser, where the browser's `<video>` element *is* the native engine, so we compensate on the server ([desktop-console-web-server.md, cross-surface 4](../research/surfaces/desktop-console-web-server.md)).
3. **Near-identical playback and features, appropriate for each surface.** Every feature is rated per surface as `Full`, `Adapted`, `Reduced` or `N/A` in [parity-matrix.md](parity-matrix.md). Every rating below `Full` has a written reason. "Reduced" is allowed only when the hardware, OS or store forces it, never because a team ran out of time.
4. **TV-first.** The golden path is designed and accepted on Apple TV and Android TV first. Other surfaces are judged against it ([experience/01-golden-path-tv.md](../experience/01-golden-path-tv.md), being written in parallel).
5. **Explain, never hide.** Every degraded stream returns a reason code and a plain sentence. The same codes drive the stream-details panel, the admin's session timeline and the support bundle.

## 3. Architecture in layers

```
┌───────────────────────────────────────────────────────────────────────────┐
│ 5  SURFACE UI      SwiftUI · Compose / Compose for TV · SolidJS (browser, │
│                    TV web, Tauri, Vega WebView) · platform templates (car)│
│                    Renders view-state. Owns focus, layout, motion, a11y.  │
├───────────────────────────────────────────────────────────────────────────┤
│ 4  SURFACE ADAPTERS  PlayerEngine · DisplayCaps · AudioOutputCaps ·        │
│                    MediaSession · SecureStore · FileStore · NetworkAccess │
│                    BackgroundWork · LauncherIntegration · InputModel ·    │
│                    A11yBridge · Notifications · CastHandoff ·             │
│                    Entitlements · TelemetrySink · Lifecycle               │
│                    One implementation per surface. Contract: core/05.     │
├───────────────────────────────────────────────────────────────────────────┤
│ 3  APP CORE (Rust, headless)                                              │
│    runtime (actions → state → effects) · screens (view-state) · nav ·     │
│    flags · i18n · profiles · playback (caps, decision, player FSM,        │
│    tracks, diagnostics) · store · sync · downloads · api-client ·         │
│    discovery · connect · auth · remote/handoff · errors · telemetry       │
│    Bindings generated from one definition: UniFFI · WASM · Tauri IPC      │
├───────────────────────────────────────────────────────────────────────────┤
│ 2  CLOUD (optional) directory · DNS name + certificate helper · relay ·   │
│                    push · invite links. Never required (A4, plans/08).    │
├───────────────────────────────────────────────────────────────────────────┤
│ 1  SERVER (Rust)   library · users/roles · policy · decision (same crate) │
│                    · remux/transcode · DV rewrite · sync log · sessions   │
└───────────────────────────────────────────────────────────────────────────┘
```

**How a request flows (play a film on Apple TV):**
1. The TV UI dispatches the intent `Play(item, from: resume)` to the core.
2. The core already holds the TV's capability report (decoders, what the display accepts, what the receiver accepts). It runs the decision engine locally and asks the server to confirm and prepare the stream.
3. The server runs the *same* decision crate, applies owner policy, and returns a plan: for example "direct play the MKV; video copy; audio: decode TrueHD to 7.1 PCM on the device; reason `AUDIO.LOSSLESS_BITSTREAM_UNAVAILABLE`".
4. The core picks the engine the plan names, asks the `DisplayCaps` adapter to switch to 23.976 Hz and Dolby Vision, then tells `PlayerEngine` to load.
5. The engine reports state and position. The core's player state machine turns that into the player view-state (on-screen controls, track pickers, skip intro). The UI renders it.
6. The core reports progress to the server every 10 s and on pause (CORE-060). The phone, which subscribes to the same profile, updates Continue Watching within seconds.

Details: [core/01-app-core.md](core/01-app-core.md) (runtime, view-state), [core/02-playback-core.md](core/02-playback-core.md) (steps 2–5), [core/03-data-sync-offline.md](core/03-data-sync-offline.md) (step 6), [core/04-identity-pairing-networking.md](core/04-identity-pairing-networking.md) (how the TV reached the server), [core/05-surface-adapter-contract.md](core/05-surface-adapter-contract.md) (the adapters).

## 4. What is shared and what is per surface

The rule: **if two surfaces would have to agree on it, it lives in the core.** If it depends on pixels, input hardware or OS services, it lives in the surface.

| Concern | Where | Why |
|---|---|---|
| Server API client, auth refresh, retries | Core | One behaviour for timeouts and errors (CORE-020/021) |
| Discovery logic, connection ladder, route diagnostics | Core (raw sockets / mDNS through `NetworkAccess`) | Same fallback order everywhere (A6) |
| Local cache, sync, offline queue, downloads rules | Core (I/O through `FileStore`, `BackgroundWork`) | Continue Watching must agree on every device (D8) |
| Capability model, decision engine, reason codes | Core, same crate as server | A file plays the same way on every device that can play it (D1) |
| Player state machine, track selection, skip markers, up next | Core | Same player behaviour; the engine only decodes |
| Screen view-state (rails, details, search results, settings) | Core | Same order, same words, same empty/error states |
| Navigation intents ("open details", "back to parent") | Core emits; surface maps to its back stack | Same hierarchy so "parent" means the same thing ([context-of-use.md §4.2](../research/surfaces/context-of-use.md)) |
| Feature flags, server-feature negotiation | Core | One place decides what a surface may show |
| Strings and translations | One source (Fluent files); core formats reasons and errors; build generates platform string files | Same words everywhere, platform tools still work |
| Analytics/telemetry *events* | Core defines; `TelemetrySink` decides where they go (local by default, A12) | One schema, no silent upload |
| Layout, focus engine, motion, accessibility tree | Surface | Platform rules differ; design system tokens keep them consistent (plans/07) |
| Video and audio decode, render, display mode switching | Surface (`PlayerEngine`, `DisplayCaps`, `AudioOutputCaps`) | Only native engines get HDR, DV, passthrough right (A1) |
| OS integrations (Top Shelf, Engage, widgets, MPRIS, SMTC) | Surface (`LauncherIntegration`, `MediaSession`) fed by the core's media-browse view | Each OS has its own API |
| Store purchases | Surface (`Entitlements`), only if the business model needs them (PGM-001) | Store rules differ per platform |

## 5. Surfaces, tiers and UI-tech families

**Tier 1** = in the 1.0 launch; golden-path parity required (every GP step `Full` or `Adapted`; only format rows may be `Reduced`, with a hardware reason).
**Tier 2** = launch or soon after; documented deviations allowed.
**Tier 3** = later; needs a business case first.

| Surface ID | Tier | UI-tech family | UI toolkit | How the core links | Primary engine (fallback) | Min OS floor (recommended) | Phase | Surface plan |
|---|---|---|---|---|---|---|---|---|
| `tvos` | 1 | Apple native | SwiftUI | UniFFI → XCFramework | AVPlayer + native pipeline / in-process remux into AVPlayer (MPVKit) | **tvOS 26** ([apple.md §3.1](../research/surfaces/apple.md)) | 2 | [surfaces/tvos.md](surfaces/tvos.md) |
| `ios` | 1 | Apple native | SwiftUI | UniFFI → XCFramework | same as tvOS | **iOS 26** ([apple.md, short answer 1](../research/surfaces/apple.md)) | 3 | [surfaces/ios.md](surfaces/ios.md) |
| `ipados` | 1 | Apple native | SwiftUI | UniFFI → XCFramework | same | **iPadOS 26** | 3 | [surfaces/ipados.md](surfaces/ipados.md) |
| `macos` | 1 | Apple native | SwiftUI | UniFFI → XCFramework | AVPlayer + native pipeline (MPVKit, or mpv OpenGL + EDR per D-3) | **macOS 26**, Apple silicon only (or 15, verify) ([apple.md §4](../research/surfaces/apple.md)) | 4 | [surfaces/macos.md](surfaces/macos.md) |
| `android-tv` (Google TV, Android TV, OEM Google TVs) | 1 | Android native | Compose for TV | UniFFI → AAR; **armeabi-v7a + arm64-v8a, 16 KB aligned** ([google-amazon.md §3.2](../research/surfaces/google-amazon.md)) | Media3 (libmpv, LGPL) | **API 28**; target API 34+ for TV, 36 when sharing a listing with phones | 2 | [surfaces/android-tv.md](surfaces/android-tv.md) |
| `fire-os` | 1 | Android native | Compose for TV, `amazon` variant (no Play Services) | same AAR | Media3 / Amazon port (libmpv) | **Fire OS 7 (API 28)**; also Fire OS 8 and 14 ([google-amazon.md §6.1](../research/surfaces/google-amazon.md)) | 2 | [surfaces/fire-os.md](surfaces/fire-os.md) |
| `vega-os` | 2 | Web in a React Native shell | Solid TV build inside the Vega WebView, hosted by a thin React Native for Vega shell (RN UI only if the WebView fails, E11) | WASM in the WebView (`tv-lite`); C++ Turbo Module with a Rust static library as a spike | Vega media player (W3C/GStreamer, URL mode plays MKV) through the RN host | Current Vega OS (1.2 vs "2.0" naming, verify) ([google-amazon.md §7](../research/surfaces/google-amazon.md)) | 3–5 (E11) | [surfaces/vega-os.md](surfaces/vega-os.md) |
| `android-mobile` (phones, tablets, foldables, ChromeOS) | 1 | Android native | Compose | UniFFI → AAR (arm64, armv7, x86_64) | Media3 (libmpv) | **API 28**; target API 36 now, 37 by Aug 2027 ([google-amazon.md, short answer 4](../research/surfaces/google-amazon.md)) | 3 | [surfaces/android-mobile.md](surfaces/android-mobile.md) |
| `webos` | 1 | TV web | Solid TV build | WASM `tv-lite` (single thread, no SIMD) | `<video>` | **webOS 6 (2021, Chromium 79)** ([smart-tv.md §2.1](../research/surfaces/smart-tv.md)) | 5 | [surfaces/webos.md](surfaces/webos.md) |
| `tizen` | 1 | TV web | Solid TV build | WASM `tv-lite` | AVPlay (`<video>` for simple streams) | **Tizen 6 (2021, Chromium 76)** ([smart-tv.md §1.1](../research/surfaces/smart-tv.md)) | 5 | [surfaces/tizen.md](surfaces/tizen.md) |
| `web` (browsers; also hosts the admin console) | 1 | Web | Solid | WASM full, in a Web Worker | `<video>` + hls.js / ManagedMediaSource | Chrome/Edge last 2, Firefox ESR 140+, **Safari 17.1+** ([desktop-console-web-server.md §8.1](../research/surfaces/desktop-console-web-server.md)) | 1 | [surfaces/web.md](surfaces/web.md) |
| `windows` | 1 | Desktop | Solid in Tauri v2 + WebView2 | Native, in-process; same message protocol as WASM | libmpv `gpu-next` in a child window **or composition swapchain (D-2)** | **Windows 10 22H2 (drop Oct 2027) + Windows 11 23H2+**, x64 and ARM64 ([desktop-console-web-server.md §1.1](../research/surfaces/desktop-console-web-server.md)) | 4 | [surfaces/windows.md](surfaces/windows.md) |
| `linux` (incl. SteamOS desktop mode, Steam Machine) | 2 | Desktop | Solid in Tauri v2 + WebKitGTK | Native, in-process | **libmpv render API (OpenGL), SDR, for v1 (D-1a)**; spike mpv-owned window for HDR (D-1b) | Ubuntu 24.04, Fedora current, Debian 13, Arch/SteamOS; Flathub first ([desktop-console-web-server.md §2](../research/surfaces/desktop-console-web-server.md)) | 4 | [surfaces/linux.md](surfaces/linux.md) |
| `cast-receiver` | 2 | Web | Custom Cast Web Receiver (small TS app; tokens from the design system) | WASM decision + caps only | Cast Web Receiver SDK v3 | Web Receiver v3 ([google-amazon.md §4](../research/surfaces/google-amazon.md)) | 3 | [surfaces/cast-receiver.md](surfaces/cast-receiver.md) |
| `airplay` (as a target) | 2 | Apple system | none (system) | Sender's core | Receiver's player, fed by `AVPlayerEngine` | iOS/macOS sender floors ([apple.md §7](../research/surfaces/apple.md)) | 3 | [surfaces/airplay.md](surfaces/airplay.md) |
| `car-audio` (CarPlay, Android Auto) | 2 | Platform templates | CarPlay templates; `MediaLibraryService` | Phone app's core (media-browse view) | Phone's audio engine | Via iOS 26 / API 28 apps ([context-of-use.md §1.6](../research/surfaces/context-of-use.md)) | 3 (with music mode) | [surfaces/car-audio.md](surfaces/car-audio.md) |
| `roku` | 3 | Native, own language | BrightScript + SceneGraph | Server only (no core reuse) | Roku `Video` node | Later ([smart-tv.md §3](../research/surfaces/smart-tv.md)) | 7 | — |
| `xbox` | 3 | Separate UWP app | UWP (x64), 1 GB foreground cap | C ABI or UniFFI-C# (verify) | MediaPlayer / custom | Later ([desktop-console-web-server.md §4](../research/surfaces/desktop-console-web-server.md)) | 7 | — |
| `vidaa`, `titan-os` | 3 | TV web (hosted HTML5) | Solid TV build | WASM `tv-lite` | `<video>`/MSE | Partner contracts first ([smart-tv.md §4, §6](../research/surfaces/smart-tv.md)) | 6 | — |
| `visionos` | 3 | Apple native | SwiftUI (TV components) | UniFFI | AVPlayer | Later ([apple.md §5](../research/surfaces/apple.md)) | 7 | — |
| `steamos` game mode, `meta-quest`, watch apps | 3 | Reuse (Linux Flatpak, Android 2D panel, Now Playing) | — | — | — | Later ([desktop-console-web-server.md §2.1, §7](../research/surfaces/desktop-console-web-server.md)) | 6–7 | — |
| `ps5`, `switch2` | n/a | — | — | — | — | Partner-only / closed ([desktop-console-web-server.md §5–6](../research/surfaces/desktop-console-web-server.md)) | — | — |

**Why LG and Samsung are Tier 1 even though they ship in Phase 5:** they are the two largest TV-native platforms, and a TV-first product without them is not launched ([smart-tv.md, short answer 1](../research/surfaces/smart-tv.md)). Their format gaps (no DV on Samsung, no HDR10+ on LG, no app-controlled passthrough) are hardware facts recorded in the format rows, not golden-path deviations.

**Why Vega is Tier 2:** every new Amazon stick ships Vega, but it has 1 GB of RAM, no Dolby Vision, and an unproven core-linking route ([google-amazon.md §7.8](../research/surfaces/google-amazon.md)). It should become Tier 1 once the spike passes (E11).

## 6. Decisions

### 6.1 Carried decisions (A1–A13)

These stay in force. Two are amended (marked).

| # | Decision | Status in this set |
|---|---|---|
| A1 | Native engine owns video; UI overlays it | Kept. Browser is the declared exception (§2.2). |
| A2 | One Rust core via UniFFI (Swift, Kotlin), in-process for Tauri, WebAssembly for selected web modules | **Amended by E2/E3:** WebAssembly carries the *whole* headless core on JS hosts, not only selected modules. |
| A3 | REST + OpenAPI + WebSocket events; clients generated from the spec | Kept. The core's Rust client is generated; the TypeScript client becomes a thin transport, not a second implementation. |
| A4 | Server is the source of truth; cloud optional | Kept. E9 makes the cloud DNS helper the *default* for LAN TLS, but never required. |
| A5 | Sync = event log with hybrid logical clocks and per-field merge | Kept ([core/03](core/03-data-sync-offline.md)). |
| A6 | Remote access ladder: port map + our DNS/TLS → iroh QUIC → relay | Kept; the DNS name + certificate now also serves LAN by default (E9). |
| A7 | Passkeys + OIDC + device code for TVs | Kept ([core/04](core/04-identity-pairing-networking.md)). |
| A8 | Only LGPL mpv/FFmpeg in apps | Kept. Drives D-1. |
| A9 | W3C design tokens per platform | Kept (plans/07). |
| A10 | Behaviour layer per stack (Ark UI, SwiftUI, Compose, Norigin) | Kept. Norigin must move **real DOM focus** with ARIA labels so TV screen readers speak ([smart-tv.md §A.6](../research/surfaces/smart-tv.md)). |
| A11 | Artwork colour computed on the server | Kept. |
| A12 | No telemetry unless opted in | Kept; enforced in `TelemetrySink` (E16). |
| A13 | "Free forever" charter | Kept. |

### 6.2 New engineering decisions (E1–E16)

Each has a recommendation. Items marked **Sean** need his call; the rest are engineering defaults unless he objects.

| # | Decision | Recommendation | Detail |
|---|---|---|---|
| **E1** | Feature logic lives in a **headless app core**: domain, view-state per screen, navigation intents, feature flags, player state machine, i18n keys. Surfaces render and adapt. | Adopt. | [core/01](core/01-app-core.md) |
| **E2** | **One interface definition, generated bindings, three transports** (UniFFI for Swift/Kotlin; WASM in a Web Worker; Tauri IPC). One message schema; no hand-written second schema. | Adopt. The Stremio lesson. | [core/01 §5](core/01-app-core.md) |
| **E3** | JS hosts (browser, TV web, Vega WebView, Cast receiver) run the core as **WASM** in two builds: `full` (browser) and `tv-lite` (2021 TVs, Vega). A TypeScript port exists only as a gated fallback for the decision engine (CORE-048). | Adopt, gated by the extended spike CORE-097. | [core/01 §5.3](core/01-app-core.md) |
| **E4** | The capability model covers **decoder + display + audio output + engines**, each field tagged with where it came from (probe, model table, user override, unknown). On TVs the table beats the probe. | Adopt. Fixes decompile finding 2. | [core/02 §2](core/02-playback-core.md) |
| **E5** | Decision engine: **remux before transcode**, a fixed preference ladder, a reason code on every branch, same crate on client and server, server authoritative, rules-version handshake. | Adopt. | [core/02 §3](core/02-playback-core.md) |
| **E6** | **Per-file engine choice** in the core (the Wholphin idea), from engines the surface registers; automatic fallback on failure. | Adopt. | [core/02 §5](core/02-playback-core.md) |
| **E7** | **Dolby Vision policy:** P7 → P8.1 on the server; never claim FEL; P5 tone-mapped where DV is missing; HDR10 base layer otherwise. | Adopt (restates D2 with per-surface rules). | [core/02 §6](core/02-playback-core.md) |
| **E8** | **Atmos on Apple:** Atmos reaches a receiver only through an AVFoundation audio path; TrueHD Atmos defaults to 7.1 PCM; Dolby MAT licence and the APAC re-render are options B and C. | Adopt default; **Sean** + counsel on B/C (APL-011, PGM-012). | [core/02 §7](core/02-playback-core.md) |
| **E9** | **TLS by default on the LAN.** Every server gets our DNS name + a real certificate through the optional cloud helper (SRV-121). Local fallbacks remain (plain HTTP where the platform allows; pinned self-signed). Media URLs are **signed and short-lived** so AirPlay and Cast receivers can fetch them without headers. | Adopt. **Sean** to confirm the tension with A4 is acceptable (§10). | [core/04 §4](core/04-identity-pairing-networking.md) |
| **E10** | **OS floors:** Apple 26 everywhere; Android API 28 (TV and phone), TV ABIs 32 + 64-bit with 16 KB pages; Windows 10 22H2 until Oct 2027; webOS 6 / Tizen 6; Safari 17.1. | Adopt. | §5 |
| **E11** | **Vega:** thin React Native for Vega shell + WebView running the Solid TV build + WASM core; the RN layer owns the Vega media player and LAN discovery. Reference device: Fire TV Stick 4K (3rd gen, 2026). Ship in **Phase 3**, not Phase 5, if spike TVW-002 (reframed) passes. | Adopt the design; **Sean** on timing. | [google-amazon.md §7.9](../research/surfaces/google-amazon.md) |
| **E12** | On **tvOS the core's database is a rebuildable cache** (Caches directory); only tokens and settings persist (Keychain, `UserDefaults`). | Adopt. | [core/03 §3](core/03-data-sync-offline.md) |
| **E13** | **One public demo server** with licensed media for every store review (Apple, Google, Amazon, Samsung, LG, Microsoft, Flathub, Synology). | Adopt; new ticket SRV-236. | [core/06 §7](core/06-conformance-and-quality.md) |
| **E14** | **Core ABI versioning:** semver on the facade + a message-schema version; CI fails on an unapproved break; the core speaks server API N and N−1. | Adopt. | [core/01 §8](core/01-app-core.md) |
| **E15** | **One session timeline schema** shared by client core and server; the "why did that buffer?" classifier runs in the core and merges server events. | Adopt. | [core/02 §9](core/02-playback-core.md) |
| **E16** | `TelemetrySink` is **local-only by default**; opt-in bundles go to the user's own server first; our cloud is never the default destination. | Adopt. | [core/05](core/05-surface-adapter-contract.md) |

### 6.3 Decisions raised by the decompile (D-1, D-2, D-3)

| # | Decision | Recommendation | Effect |
|---|---|---|---|
| **D-1** | Linux desktop renderer. An LGPL mpv build drops X11 embedding, and mpv never attaches to a foreign Wayland window, so DSK-022 cannot work as written ([decompile summary, finding 6](../research/teardown/decompile/00-summary.md)). Options: (a) mpv OpenGL render API under our UI (LGPL, SDR, older renderer); (b) separate mpv-owned window with our controls in mpv's OSD or a second window; (c) GPL exception for Linux only. | **(a) for v1, spike (b) for HDR.** Do not take (c) unless the business model (PGM-001) makes the app GPL anyway. | Linux is `Reduced` on HDR rows in v1. Rewrite DSK-022; add DSK-092 spike. |
| **D-2** | Windows renderer spike scope. mpv 0.41 can render into a windowless **composition swapchain** (`--d3d11-output-mode=composition`) for WinUI-style hosts ([decompile summary, finding 7](../research/teardown/decompile/00-summary.md)). | **Add it as a third path in DSK-001**, next to child HWND under transparent WebView2 and WebView2 visual hosting ([desktop-console-web-server.md §1.2](../research/surfaces/desktop-console-web-server.md)). | DSK-001 acceptance gains one path; DSK-002 picks among three. |
| **D-3** | Apple mpv fallback. Upstream mpv has no Metal embedding; MPVKit's Metal patch is unconfirmed ([decompile summary, finding 8](../research/teardown/decompile/00-summary.md)). | **Confirm in APL-005 before relying on it.** If it fails: macOS uses IINA's OpenGL + PQ/EDR layer approach; iOS/tvOS keep MPVKit only for SDR fallback codecs (verify the iOS/tvOS rendering path). | `MPVEngine` scope depends on the result; HDR never depends on mpv on Apple. |

## 7. Phase placement (summary)

| Phase (plans/00 §4) | Engineering-set milestone |
|---|---|
| 0 | Core spikes: UniFFI (CORE-002), sync (CORE-003), **WASM full + tv-lite (CORE-004 extended → CORE-097)**, headless runtime proof (CORE-095). Engine spikes APL-001 (+ in-process remux option, MAT pass criterion), AND-001, DSK-001 (+D-2), TVW-002 (reframed for Vega). Adapter contract v0 published ([core/05](core/05-surface-adapter-contract.md)). Parity matrix v0 agreed (this set). |
| 1 | Core v0 drives the **web** surface end to end through WASM: home, details, search, player view-state, decision, sync. Server decision crate shared. Golden-path acceptance suite runs on `web`. |
| 2 | Core v1 on `tvos`, `android-tv`, `fire-os`. Capability model with display + audio output. Player FSM. GP-1…GP-10 accepted on Apple TV 4K and Shield/Streamer (reference surfaces). |
| 3 | `ios`, `ipados`, `android-mobile`, `cast-receiver`, `airplay`, `car-audio`; downloads; phone-as-remote and take-over. `vega-os` if E11 timing is accepted. |
| 4 | `macos`, `windows`, `linux` (Tauri transport). HTPC 10-foot mode reuses TV view-state. |
| 5 | `webos`, `tizen` (and `vega-os` if not earlier). ABI freeze (CORE-094). Parity matrix sign-off for every Tier 1 surface. 1.0. |
| 6–7 | Tier 3 surfaces by business case; watch together, live TV/DVR rows of the parity matrix. |

## 8. How this set maps to plans/01–08 and the backlog

| This set | Deep-dive plan it governs | Backlog it touches |
|---|---|---|
| [core/01-app-core.md](core/01-app-core.md) | [plans/02](../plans/02-shared-core.md) §1, §2, §5.1–5.2, §5.7 | CORE-E01, CORE-E02, CORE-E07, CORE-E10; WEB-015; AND-015; APL-015 |
| [core/02-playback-core.md](core/02-playback-core.md) | [plans/02](../plans/02-shared-core.md) §5.3; [plans/01](../plans/01-server.md) §5.5–5.6; plans/03 §5.2; plans/05 §6.3; plans/06 §6.3 | CORE-E05, CORE-E06, CORE-060/061; SRV-060/061, SRV-074, SRV-079–081, SRV-218; APL-001/058/059/060/072; AND-053/058–062/064; DSK-041; TVW-033/034 |
| [core/03-data-sync-offline.md](core/03-data-sync-offline.md) | [plans/02](../plans/02-shared-core.md) §5.4–5.5; plans/01 §5.10 | CORE-E04, CORE-E08; SRV-090–092, SRV-160–163 |
| [core/04-identity-pairing-networking.md](core/04-identity-pairing-networking.md) | plans/02 §5.6; plans/01 §5.8–5.9; [plans/08](../plans/08-cloud-services.md) | CORE-E03; SRV-024, SRV-030–039, SRV-120–126, SRV-180; CLD-* |
| [core/05-surface-adapter-contract.md](core/05-surface-adapter-contract.md) | plans/03 §5.1 (`PlayerAdapter`), plans/04 §5.1, plans/05 §6.1, plans/06 §6.1 | WEB-013, AND-053, APL Playback module tickets, DSK video tickets |
| [core/06-conformance-and-quality.md](core/06-conformance-and-quality.md) | plans/00 §7; plans/02 §5.8 | CORE-046, CORE-090–092, PGM-020–022, SRV-201/203, AND-112, DSK-071 |
| [parity-matrix.md](parity-matrix.md) | All app plans §3 ("journeys and deltas covered") | One acceptance row per Tier 1 surface (PGM-041) |
| [surfaces/*.md](surfaces/) | plans/03–06, one file per surface | Each surface file's §12 "Proposed tickets" |

Experience docs ([experience/00–05](../experience/)) define *what the user should experience*; this set defines *how the system guarantees it*. Where they disagree, the experience doc wins on intent and this set records the engineering consequence.

## 9. Changes to existing plans

None of these files are edited by this set. Each change is a recommendation for the owner of that plan.

| # | Plan / ticket | Change | Reason |
|---|---|---|---|
| C1 | [plans/00 §2](../plans/00-program-plan.md) app table | Apple floors **17+ → 26** (iOS, iPadOS, tvOS, macOS; Apple silicon only on Mac). Close APL-008 as "No". | tvOS 27 dropped Apple TV HD and 1st-gen 4K; by 1.0 (~mid-2028) "26 and later" is the sensible floor ([apple.md, short answer 1; §3.1](../research/surfaces/apple.md)). |
| C2 | plans/00 §2, [plans/06](../plans/06-android.md) | Android TV floor **API 26 → API 28**; ship **armeabi-v7a + arm64-v8a, 16 KB aligned** (settles AND-009). Phones: target API 36 now, 37 by Aug 2027; handle `ACCESS_LOCAL_NETWORK`. | Google TV-G6 rule from 1 Aug 2026; API 28 matches Fire OS 7 exactly ([google-amazon.md §3.1–3.2, short answer 4](../research/surfaces/google-amazon.md)). |
| C3 | plans/00 §2 "Fire TV is two platforms", [plans/03](../plans/03-web-and-tv-web.md) §1, §5.4, S-WEB-5 | Vega is **an RN shell + WebView**, not a pure web package. Reframe TVW-002 as "RN shell + WebView (Solid) vs RN shell + native Vega player under Solid UI". Reference device **Fire TV Stick 4K (3rd gen, 2026)** replaces the non-existent "4K Max on Vega". Consider Phase 3. | [google-amazon.md §7.2, §7.9](../research/surfaces/google-amazon.md). |
| C4 | [plans/02 §1, §5.1, §5.7](../plans/02-shared-core.md) | Web is no longer "only small pure modules in WASM". The whole headless core runs as WASM (`full`, `tv-lite`). The TypeScript API client and `state/` package in plans/03 §5.1 become thin transports over the core. | Avoid the two-implementation drift Stremio shows; keeps "surfaces don't re-implement logic" (E1–E3). |
| C5 | plans/02 §2 non-goals | "UI" stays a non-goal, but **view-state models, navigation intents, feature flags, i18n formatting and the player state machine move into scope**. | E1. |
| C6 | plans/02 §2 goal 3, CORE-014 | Replace "≤ 6 MB per app per CPU type" with the per-surface budget table in [core/01 §9](core/01-app-core.md). | A headless core with QUIC (iroh) and SQLite will exceed 6 MB on some targets; budgets must be per surface. |
| C7 | plans/02 §5.3, CORE-040 | Capability profile adds **display** (HDR modes the display accepts, refresh modes, Match Content setting) and **audio output** (route, passthrough list, channels, MAT/spatial), each with provenance. | Decompile finding 2; [apple.md cross-surface 5](../research/surfaces/apple.md); [google-amazon.md §3.3](../research/surfaces/google-amazon.md). |
| C8 | [plans/04](../plans/04-desktop-windows-linux.md) §5.1 Linux, DSK-003, DSK-022 | Linux v1 uses mpv's OpenGL render API (SDR). Spike an mpv-owned window for HDR (D-1). | LGPL mpv drops X11 code; no foreign Wayland attach ([decompile summary, finding 6](../research/teardown/decompile/00-summary.md)). |
| C9 | plans/04 §6, DSK-001 | Add the **composition swapchain** path; test both WebView2 hosting modes. Move code signing to first public beta. Windows 10 drop date Oct 2027. | D-2; [desktop-console-web-server.md §1.9](../research/surfaces/desktop-console-web-server.md). |
| C10 | [plans/05 §6.3](../plans/05-apple.md), APL-001, APL-005, APL-011 | Add a **third Stage-2 engine: in-process MKV → fMP4 remux into `AVPlayer`** (keeps DV, Atmos-as-MAT, Match Content, PiP, AirPlay). APL-001 gains "Atmos reaches the receiver as MAT". APL-011 gains option C (APAC). APL-005 confirms MPVKit Metal (D-3). | [apple.md §3.9, cross-surface 2–3](../research/surfaces/apple.md). |
| C11 | [plans/06 §6.6](../plans/06-android.md), AND-072, AND-097, AND-100 | AND-100 → **Engage SDK + Watch Next fallback**, plus a P0 "apply for Engage" decision. TV PiP user-initiated only. Plan Cast Connect (Tier 2 TV quality criterion). | [google-amazon.md §3.4, §3.6, §3.7](../research/surfaces/google-amazon.md). |
| C12 | [plans/01 §5.5, §5.9](../plans/01-server.md), SRV-218 | Server: **signed short-lived media URLs**; web-safe variants (fMP4/HLS, WebVTT, non-TrueHD audio) as a first-class output; capability-report contract extended per C7; shared demo server (E13). | AirPlay/Cast can't carry auth headers ([apple.md §7.1](../research/surfaces/apple.md), [google-amazon.md §4.3, cross-surface 4](../research/surfaces/google-amazon.md)). |
| C13 | [plans/08](../plans/08-cloud-services.md) | The DNS-01 certificate helper becomes the **default LAN path**, still optional. Document what breaks without it (Vega, Cast, Android API 37 + browsers). | E9. |
| C14 | plans/00 §7 device lab, PGM-020 | Lab list replaced by [core/06 §4](core/06-conformance-and-quality.md) (adds Apple TV 4K 4th gen, Fire TV Stick 4K 3rd gen on Vega, a Fire OS 14 TV, LG 2023 OLED for DTS, Steam Machine, Raspberry Pi 5 / RK3588 server tier). | Research in all five surface files. |
| C15 | backlog/web.md | Add the missing **Custom Cast Web Receiver** ticket (AND-096 and APL-093 depend on "WEB cast receiver", which does not exist). | [google-amazon.md §4.8](../research/surfaces/google-amazon.md). |
| C16 | plans/03 §5.2 table, TVW-034 | LG DTS rule: "no DTS on 2020–2022; probe on 2023+ OLED and QNED85+"; "no HDR10+ on LG". Samsung: AVPlay for 4K/HDR10+; H.264 via MSE ≤ 1080p. Vega: no DV, no TrueHD, DTS-HD passthrough only, no AV1 HDR in WebView. | [smart-tv.md §A.3](../research/surfaces/smart-tv.md), [google-amazon.md §7.3](../research/surfaces/google-amazon.md). |

## 10. Open questions for Sean

1. **Vega timing (E11). Decided 2026-11-03: Phase 3 if the spike passes (product/00 DR-27).** Original question: ship Vega in Phase 3 with mobile, instead of Phase 5? Every new Amazon stick runs Vega, so Fire TV reach shrinks on the Android build over three years ([google-amazon.md cross-surface 1](../research/surfaces/google-amazon.md)).
2. **TLS by default (E9) vs "cloud never required" (A4).** The DNS helper stays optional, but Vega, Cast and modern browsers work poorly without a real certificate on the LAN. Is "works fully with the helper, works partly without it, and we say exactly what breaks" acceptable?
3. **Linux v1 SDR-only (D-1a).** Acceptable for 1.0, with HDR as a follow-up spike? The alternative is a GPL Linux build, which depends on PGM-001.
4. **Atmos on Apple (E8).** Approve counsel time for the Dolby MAT licence and the APAC route before Phase 2 ends (APL-011, PGM-012).
5. **Tier conflict — settled 2026-10-29 by [product/00 §6](../product/00-product-plan.md): `macos` and `windows` are Tier 1; `linux` and `vega-os` stay Tier 2.** Original note: This table puts `macos`, `windows` and `linux` in Tier 2. The experience plan also puts all three desktops in Tier 2. The surface writers put `windows` and `macos` in Tier 1, and `linux` and `vega-os` in Tier 2. Engineering impact is small either way: Tier 1 would add golden-path acceptance (core/06) for those surfaces before 1.0.
6. **Engage access.** Approve applying to Google's Engage programme in Phase 0; without it, Google TV home-screen presence ends in H2 2027 ([google-amazon.md §3.8](../research/surfaces/google-amazon.md)).

## 11. Proposed tickets (program-level) (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| PGM-035 | Adopt engineering set: record E1–E16 and D-1..D-3 in the decision log | decision | P0 | 0 | S | — | A2, A4 | Each decision has an owner, status and link to its engineering doc. |
| PGM-041 | Parity matrix sign-off per Tier 1 surface before its beta | test | P0 | 2 | M | PGM-022 | D1–D8 | Every Tier 1 surface's matrix column is verified in the lab; deviations match the written reasons. |
| AND-133 | Apply for Google Engage SDK access and record the outcome | decision | P0 | 0 | S | — | D6 | Application filed; outcome and fallback (Watch Next until H2 2027) recorded. |
| PGM-038 | Counsel read on APAC re-render route for TrueHD Atmos | decision | P1 | 1 | S | PGM-012 | D3 | Written opinion on licensing; APL-011 updated with option C status. |
| PGM-037 | Decide Vega OS phase (3 vs 5) after TVW-002 result | decision | P0 | 0 | S | TVW-002 | D5 | Decision recorded with spike data and Fire TV reach estimate. |
| SRV-236 | Public demo server with licensed media for all store reviews | infra | P0 | 1 | M | PGM-021 | — | Always-on server with only licensed media and reviewer accounts; used in every store submission checklist. |
| WEB-100 | Custom Cast Web Receiver (fMP4/HLS, WebVTT, `canDisplayType` probe) | feature | P1 | 3 | L | CORE-097, SRV-074 | J13 | Phone casts to Google TV Streamer and Chromecast; receiver reports capabilities to the core; AND-096 and APL-093 unblocked. |
