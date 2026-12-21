# Surface plan: Amazon Fire TV on Vega OS (`vega-os`)

_Status: engineering plan, documents only. Nothing is built. Written 2026-10-29._
_Contract: [core/05-surface-adapter-contract.md](../core/05-surface-adapter-contract.md). Playback rules: [core/02-playback-core.md](../core/02-playback-core.md). Tests: [core/06-conformance-and-quality.md](../core/06-conformance-and-quality.md)._
_Deep-dive plan: [plans/03-web-and-tv-web.md](../../plans/03-web-and-tv-web.md). Backlog: [backlog/web.md](../../backlog/web.md) (`TVW`). Research: [research/surfaces/google-amazon.md §7–8](../../research/surfaces/google-amazon.md). Fire OS devices are a separate surface (`fire-os`, Android plan)._

## 1. Intent

**The Vega app must feel like the same TV app a Fire TV owner already knows from our Fire OS build**: same rails, same words, same remote behaviour.
Vega is where Fire TV is going. Amazon ships three Vega sticks and says it will ship **no new Android-based sticks** ([google-amazon.md short answer §2](../../research/surfaces/google-amazon.md)).

- **Tier:** **Tier 2 at 1.0** (launch-or-soon, with documented deviations), promoted to Tier 1 once the Phase 0 spike passes and memory budgets hold (proposal). Deviations: no Dolby Vision on any Vega device, 1 GB RAM, LAN rules that force TLS.
- **Who uses it:** P3 Casual Watchers on cheap sticks plugged into older TVs, often a second or bedroom TV. Many households will have a Fire OS stick in one room and a Vega stick in another.
- **Feel:** the same golden path as Fire OS. Fire TV remotes on Vega have no number pad and fewer keys, so every action is reachable with D-pad + OK + Back + Play/Pause + Menu ([plans/03 §4.4](../../plans/03-web-and-tv-web.md)).

## 2. Targets

| Device | SoC | RAM | DV | HDR10+ | AV1 | Wi-Fi | Role |
|---|---|---|---|---|---|---|---|
| **Fire TV Stick 4K (3rd gen, 2026)** | MT8698E | 1 GB | **No** | Yes | Yes | Wi-Fi 6 | **Reference lab device** |
| Fire TV Stick 4K Select (2025) | MT8698 | 1 GB | No | Yes | Yes | Wi-Fi 5 | Lab: oldest Vega, "Basic Profile" DTS |
| Fire TV Stick HD (2026) | MT8698D | 1 GB | No | Yes | Yes | Wi-Fi 6 | Lab: 1080p tier |

Source: [google-amazon.md §7.1](../../research/surfaces/google-amazon.md).

- **Correction:** the plan's reference "Fire TV Stick 4K Max on Vega OS" **does not exist**. The 4K Max runs Fire OS 8 and belongs to the `fire-os` surface. The Vega reference device is the **Fire TV Stick 4K 3rd gen (2026)**.
- **OS version.** Amazon device pages say "Vega OS 2.0"; SDK 0.24 docs name OS 1.2 as the only target (**verify current SDK/OS pairing**). Min OS = whatever the current SDK targets; there is no long tail of old Vega versions yet.
- **SDK churn.** 0.21 → 0.24 in a year; React Native 0.72 → 0.83 (early access in SDK 0.24, needs OS 1.2+). We pin one SDK per release and upgrade on a schedule.

## 3. Store & distribution

- **Account and listing.** Same Amazon Developer Console and **the same listing as our Fire OS app**. The **package name must match**; Fire OS version codes and Vega build numbers are independent ([google-amazon.md §7.7](../../research/surfaces/google-amazon.md)). This ties Vega release timing to the Fire OS listing owned by the Android plan ([TVW-045](../../backlog/web.md)).
- **No sideloading.** Store installs only; **developer mode** for testing. Amazon requires testing on a physical Vega stick before submission.
- **Manifest.** Main launcher category; static HTTP allow-list (§5, NetworkAccess).
- **Review.** Typically 3–10 working days by third-party report (verify). Fire TV test criteria: D-pad UI, landscape, no `CAMERA` permission, physical-device testing ([google-amazon.md §8.2](../../research/surfaces/google-amazon.md)).
- **Beta.** Amazon **Live App Testing** is the beta channel for Fire OS ([AND-119](../../backlog/android.md)); whether it covers Vega builds is **(verify)**.
- **Payments.** Amazon In-App Purchasing is required for digital goods sold in-app (verify). We sell nothing in-app.
- **KPIs.** Amazon's guidelines: cold-start TTFF < 1.5 s, warm < 0.5 s, **memory < 400 MiB**, first video frame < 2.5 s ([google-amazon.md §7.3](../../research/surfaces/google-amazon.md)). Whether they gate approval is unconfirmed; we treat them as hard budgets.
- **Demo server.** Credentials in submission notes ([server-targets.md §3](server-targets.md), `SRV-236`).

## 4. Tech stack & how the core links

**A Vega "web app" is really a React Native app with a WebView inside it.** There is no pure web package ([google-amazon.md §7.2](../../research/surfaces/google-amazon.md)). So plan 03's framing ("web path first, React Native for Vega as fallback") is wrong: **both options are React Native**. The real question is who draws the UI.

### 4.1 Options compared

| | **A. RN shell + WebView only** | **B. Hybrid: RN shell + WebView UI + native Vega player** | **C. RN-native UI + native Vega player** |
|---|---|---|---|
| Who draws the UI | Solid TV build inside `@amazon-devices/webview` | Solid TV build inside the WebView | React Native components, rebuilt from our tokens |
| Who plays video | `<video>` + hls.js/Shaka **inside the WebView** | **Vega media player** (W3C-style HTMLMediaElement/MSE on GStreamer, via Turbo Module) driven from RN | Vega media player |
| UI reuse with webOS/Tizen | Full | Full | **None** (second UI codebase) |
| MKV direct play | No (MSE in WebView; server remuxes) | **Yes** (player URL mode plays MKV) | Yes |
| AV1 HDR | **No** in WebView (not yet supported) | Yes (native player) | Yes |
| Memory | WebView Chromium + JS player + RN host | WebView Chromium + RN host + native player | RN (Hermes) + native player; **lowest** |
| Core (Rust) | WASM in WebView | WASM in WebView, or Turbo Module | Turbo Module only (Hermes has no WASM, verify); else TS port |
| Discovery, secure storage | RN host via messages | RN host | RN directly |
| Key risk | Memory; codec reach | **Video-under-transparent-WebView layering unverified** | Cost; breaks "one UI paradigm" ([WEB-005](../../backlog/web.md)) |

Messaging between RN and the WebView uses `injectJavaScript` and `window.ReactNativeWebView.postMessage`.

### 4.2 Recommendation

**Build B (hybrid), spike A and B side by side, keep C as the documented fallback.**
- B keeps one UI paradigm and one focus engine across every TV-web shell, which is the main lesson from the Jellyfin wrappers (focus bugs) ([plans/03 §1](../../plans/03-web-and-tv-web.md)).
- B gets the native player's MKV direct play and AV1 HDR, and drops a JS player from WebView memory.
- The Vega player already looks like `HTMLMediaElement`, so our `PlayerAdapter` ([WEB-013](../../backlog/web.md)) maps onto it over the message bridge with little glue.
- **Go/no-go for B:** the WebView must render **transparent over the native video surface** with our OSD on top, and the whole app must stay **< 400 MiB** during 4K HDR playback. If layering fails but memory passes, fall back to A (server remuxes MKV; AV1 HDR becomes HEVC or SDR). If memory fails for both A and B, go to **C** and accept a second UI codebase scoped to TV screens only.
- This replaces S-WEB-5 / [TVW-002](../../backlog/web.md) "web path vs RN fallback" with "A vs B, C as fallback" ([google-amazon.md §7.9](../../research/surfaces/google-amazon.md)).

### 4.3 Core linkage

- **Preferred: Rust core as a C++ Turbo Module.** Compile Rust as a static library with a C ABI, wrap it in a C++ Turbo Module with Vega codegen, autolink via `kepler/AutoLinkInit.cpp`. **This is unverified.** Unknowns: target triple and libc (aarch64 vs armv7; glibc vs musl), whether the SDK toolchain accepts an external static library, and sandbox rules ([google-amazon.md §7.2](../../research/surfaces/google-amazon.md)). Spike `TVW-107`.
- **Fallback (options A/B): WASM in the WebView**, same single-thread non-SIMD build as webOS/Tizen.
- **Fallback (option C): the TS decision port** ([CORE-048](../../backlog/core.md)), since Hermes runs no WASM (verify).
- A Turbo Module also gives us **mDNS discovery** (if Vega allows multicast sockets — verify) and secure storage without crossing into the WebView.
- Sandbox paths: `/pkg` read-only (bundled UI goes in `/pkg/assets`), `/data` persists, `/tmp` cleared on reboot.

## 5. Adapter contract implementation

Generated interfaces to implement (contract v0, CORE-127): TypeScript [`adapters.ts`](../../core/bindings/adapters/ts/adapters.ts), in [`core/bindings/adapters/`](../../core/bindings/adapters/).

Assumes option B. Rows marked (C) change if we fall back to RN-native UI.

| Interface | Vega implementation | Notes / limits |
|---|---|---|
| `PlayerEngine` | **Vega media player** in RN (URL mode for MP4/**MKV**/WebM/TS; MSE mode for HLS fMP4/TS and DASH), controlled from the WebView through the message bridge ([TVW-032](../../backlog/web.md)). Shaka/hls.js only in option A. | Native video surface under a transparent WebView (unverified). |
| `DisplayCaps` | `canPlayType()` and `MediaSource.isTypeSupported()`; **not** `MediaCapabilities.decodingInfo()` (buggy, misreports VP9 P2). Capability checks "factor in the connected TV or AVR" (per Amazon). Per-model table wins ([TVW-033](../../backlog/web.md)). | No refresh-rate or HDR mode-switch API found (verify). |
| `AudioOutputCaps` | Same queries; table: AC-3/E-AC-3/AC-4 decode, **DTS and DTS-HD passthrough only**, no TrueHD. | Passthrough is HDMI-only and decided by the system. |
| `MediaSession` | `VegaMediaControl` package, or `navigator.mediaSession` with default media control enabled. Keys: Play/Pause 179, FF 228, RW 227. | — |
| `SecureStore` | RN-side secure storage in `/data` (Vega keystore API **verify**); tokens never held by WebView JS beyond the session. | Better than webOS/Tizen if a keystore exists. |
| `FileStore` | `/data` for cache and metadata; IndexedDB in the WebView for UI cache. | No downloads on TV. |
| `NetworkAccess` | **Cleartext HTTP is blocked by default.** The `manifest.toml` allow-list is **static**, so arbitrary LAN IPs on plain HTTP are likely impossible (verify). **Therefore Vega always reaches the server by its DNS name over real TLS** (`<server-id>.<domain>`, A6, [SRV-180](../../backlog/server.md), [CLD-020](../../backlog/cloud.md)). Discovery: cloud directory ([CORE-026](../../backlog/core.md)), phone QR hand-off, or Turbo Module mDNS (verify). | Hard dependency on the cloud DNS-01 helper for LAN use on Vega. A server with no cloud link needs expert mode (own domain + cert). |
| `BackgroundWork` | None beyond the platform. Sync on resume. | — |
| `LauncherIntegration` | Deep links via launch intents (verify Vega API). Home-screen rows and Alexa integration: **not found in docs (verify)**. | Likely Reduced. |
| `InputModel` | WebView's default D-pad spatial navigation is **on by default**; we call `preventDefault` and run our focus engine (Norigin). Back = key 27 with `allowSystemKeyEvents`; Enter 13; arrows 37–40. | No number pad, no colour keys. |
| `A11yBridge` | VoiceView screen reader and caption settings exist; how RN/WebView exposes them is **(verify)**. Same "real DOM focus + ARIA" rule inside the WebView. (C): RN `accessibilityLabel`. | Spike item in `TVW-108`. |
| `Notifications` | None. | — |
| `CastHandoff` | "Play on TV" via the server session API. Not a Cast receiver. | — |
| `Entitlements` | None in-app. | — |
| `TelemetrySink` | No-op default; opt-in to the server (A12). | — |
| `Lifecycle` | RN app lifecycle events → WebView `visibilitychange`; release the native player on background; re-probe on resume. Low-memory kills likely on 1 GB; restore last screen from cache. | — |

## 6. Playback specifics

**Engine (option B).** Vega media player on GStreamer. URL mode plays MKV directly, which saves server remux work that webOS/Tizen sometimes need.

**Formats** ([google-amazon.md §7.3](../../research/surfaces/google-amazon.md)):
- **Video:** AV1 4K60 (HDR10/HDR10+/HLG), HEVC Main10 4K60 L5.1 (HDR10/HDR10+/HLG, 35 Mbps), VP9 P2 (HDR10/HLG), H.264 High L5.2.
- **In the WebView route (option A only):** HEVC Main10 and VP9 P2 HDR work; **AV1 HDR does not yet**.
- **HDR:** HDR10, HDR10+, HLG. **No Dolby Vision on any Vega device.** P8.1 plays its HDR10 base layer; P7 plays the base after server rewrite ([CORE-044](../../backlog/core.md)); **P5 needs server tone-mapping** ([SRV-077](../../backlog/server.md); P5→HDR10 verify, else SDR).
- **Audio:** AAC family, xHE-AAC, Opus, FLAC, PCM, AC-3, E-AC-3, AC-4 decode. **DTS and DTS-HD: HDMI passthrough only** — if no receiver accepts them, the server converts. **TrueHD is not listed**: use the file's E-AC-3 track or convert ([SRV-079](../../backlog/server.md)). **No app forces passthrough.**
- **Frame rate / HDR switching:** no API found (verify). Assume the system matches.
- **Subtitles:** the platform renders text tracks over video; formats are not documented (verify). **WebVTT is the universal path**, as on every TV. ASS via JASSUB in the WebView would cost memory we don't have on 1 GB, so the default is **server burn-in for ASS and PGS** on Vega, with the reason shown (proposal).

**Per-model table rows** (add to [TVW-034](../../backlog/web.md)):

| Vega device | DV | HDR10+ | DTS | TrueHD | AV1 HDR |
|---|---|---|---|---|---|
| All Vega sticks | **No** | Yes | Passthrough only | **No** | Native player yes; WebView no |
| Stick 4K Select | No | Yes | "Basic Profile" passthrough | No | As above |

## 7. Parity vs golden path

| GP | Level | Why |
|---|---|---|
| GP-1 Server ready | **Reduced** | Needs the server's DNS name + TLS (cleartext blocked). A cloud-free server without expert-mode TLS cannot be reached. |
| GP-2 Pair/sign in | Adapted | QR + code. |
| GP-3 Who's watching | Full | — |
| GP-4 Home | Full | Within memory budget; lower poster resolution by default. |
| GP-5 Find | Adapted | On-screen keyboard, phone-as-keyboard; Alexa voice hand-off unverified. |
| GP-6 Detail | Full | — |
| GP-7 Start playback | **Reduced** | No Dolby Vision; TrueHD converted; DTS only to a receiver. HDR10/HDR10+ and MKV direct play are Full (option B). |
| GP-8 Watching | Reduced | ASS/PGS burned in by default (memory). Tracks, skip intro, stream panel Full. |
| GP-9 Finish | Full | — |
| GP-10 Continue elsewhere | Reduced | In-app Full; home-screen rows unknown. |

## 8. Surface-specific features

- **One listing, two binaries.** The Fire OS (Android) build and the Vega build share a package name and listing. Release notes, store assets and the reviewer demo account are shared with the Android team ([TVW-045](../../backlog/web.md)).
- **Fire OS ↔ Vega parity check.** Because one household may own both, the conformance suite compares the two builds screen by screen (same order, words and reason codes) (`TVW-111`).
- **Explicit TLS onboarding copy.** If the server has no DNS name yet, the Vega app says so in one sentence and tells the admin the one fix ("Turn on secure connection in Remote access"), per the onboarding rules in [context-of-use.md §2.8](../../research/surfaces/context-of-use.md).

## 9. Performance & resource budgets

Amazon's KPIs are stricter than our TV-web budgets in start time; we use the stricter of the two.

| Metric | Budget |
|---|---|
| Cold start to first frame of UI (TTFF) | < 1.5 s (Amazon) |
| Warm start | < 0.5 s (Amazon) |
| Memory, whole app, during 4K HDR playback | **< 400 MiB** (Amazon) |
| Video first frame | < 2.5 s (Amazon); ≤ 2.0 s target on LAN direct play |
| Focus move | ≤ 100 ms p95 |
| Rail scroll | ≥ 50 fps p95 |

Memory plan (assumption, to be measured in `TVW-108`): RN host + WebView engine + Solid UI + WASM core + native player buffers. Levers: smaller poster sizes, fewer rails kept alive, no JASSUB, WASM core loaded lazily, player buffer caps.

## 10. Risks & spikes

| Risk | Severity | Response |
|---|---|---|
| 1 GB RAM: WebView + Solid + player > 400 MiB | **High** | `TVW-108` measures A and B; C is the fallback |
| Cleartext/LAN rules block home direct play | **High** | DNS name + TLS as the default path; `TVW-109` confirms allow-list behaviour |
| Video under transparent WebView doesn't layer | Medium–High | Part of `TVW-108`; A is the fallback |
| Rust in a Turbo Module unproven | Medium | `TVW-107`; WASM/TS fallbacks |
| SDK churn | Medium | Pin per release; scheduled upgrades |
| No DV on any Vega device | Medium | Server P7 rewrite and P5 tone-map |
| Vega share grows fast as Fire OS ages | High (priority) | Consider an earlier Vega beta (§13) |

## 11. Changes to existing plans

| Plan / ticket | Change | Reason |
|---|---|---|
| [plans/03 §1, §2, §6](../../plans/03-web-and-tv-web.md), [TVW-002](../../backlog/web.md) | Reframe S-WEB-5 as **A (WebView only) vs B (WebView UI + native Vega player)**, with **C (RN-native UI)** as fallback. Remove "React Native for Vega is the fallback only if the web path fails". | Both paths are React Native ([google-amazon.md §7.2](../../research/surfaces/google-amazon.md)). |
| [TVW-091](../../backlog/web.md) | Becomes "RN-native TV UI (option C)", still P3 unless the spike fails. | Same reason. |
| [plans/03 §4.7, §5.5](../../plans/03-web-and-tv-web.md), [TVW-002](../../backlog/web.md), [TVW-006](../../backlog/web.md) | Lab device "Fire TV Stick 4K Max on Vega" → **Fire TV Stick 4K (3rd gen, 2026)**; add 4K Select and Stick HD. | The 4K Max runs Fire OS. |
| [plans/03 §4.7](../../plans/03-web-and-tv-web.md) | Vega budgets use Amazon's KPIs (memory < 400 MiB, TTFF < 1.5 s). | Stricter than our TV-web budget. |
| [TVW-033](../../backlog/web.md), [TVW-034](../../backlog/web.md) | Vega probe uses `canPlayType`/`isTypeSupported`; table rows per §6. | `MediaCapabilities` is buggy on Vega. |
| [plans/00 §2](../../plans/00-program-plan.md) "Fire TV is two platforms" | Vega is "React Native + WebView", not "web app". | Same. |

## 12. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| TVW-107 | Spike: Rust core static library inside a Vega C++ Turbo Module | spike | P0 | 0 | M | CORE-001 | TVW-002 | A decision call returns from Rust on the Stick 4K 3rd gen; target triple, libc and toolchain steps recorded; or failure recorded and WASM/TS chosen. |
| TVW-108 | Spike: option A vs option B on Fire TV Stick 4K 3rd gen (memory, layering, playback) | spike | P0 | 0 | L | WEB-016, TVW-107 | TVW-002, D5 | Both options measured: memory during 4K HDR < 400 MiB, OSD visible over native video, MKV/HEVC HDR10 direct play, VoiceView reads focus; choice recorded. |
| TVW-109 | Spike: Vega HTTP allow-list and LAN TLS behaviour | spike | P0 | 0 | S | SRV-180 | CLD-020 | Confirmed whether LAN IP over HTTP is possible; DNS-name TLS path works against a test server. |
| TVW-110 | RN host shell: WebView, message bridge, native player, key events | feature | P0 | 5 | L | TVW-108 | TVW-032, TVW-042 | Golden path runs end to end on the lab stick within Amazon KPIs. |
| TVW-111 | Fire OS ↔ Vega parity check in the conformance suite | test | P1 | 5 | S | TVW-110, AND-116 | core/06 | Screen order, strings and reason codes match between the two builds. |
| TVW-106 | Buy Vega lab devices (Stick 4K 3rd gen, 4K Select, Stick HD) | infra | P0 | 0 | S | PGM-020 | TVW-006 | Devices in developer mode in the lab. |

## 13. Phase/milestone placement

| Phase | Vega work | Exit check |
|---|---|---|
| 0 | `TVW-107`, `TVW-108`, `TVW-109`, `TVW-106` | Option chosen; core linkage chosen |
| 1–2 | Server DNS-name + TLS on LAN is GA ([SRV-180](../../backlog/server.md), [CLD-020](../../backlog/cloud.md)) | Vega can reach a home server |
| 4 | Packaging ([TVW-042](../../backlog/web.md)) | Installs in developer mode from CI |
| 5 | Host shell, adapter, submission ([TVW-045](../../backlog/web.md)) | **Golden-path acceptance** on the Stick 4K 3rd gen; approved on the shared listing |

**Decided 2026-11-03 (DR-27):** developer alpha at CP-2.3 and a conditional beta at CP-3.4 (Phase 3) if `TVW-108` passes; otherwise the Phase 5 row above stands.
