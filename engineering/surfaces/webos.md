# Surface plan: LG webOS (`webos`)

_Status: engineering plan, documents only. Nothing is built. Written 2026-10-29._
_Contract: [core/05-surface-adapter-contract.md](../core/05-surface-adapter-contract.md). Playback rules: [core/02-playback-core.md](../core/02-playback-core.md). Tests: [core/06-conformance-and-quality.md](../core/06-conformance-and-quality.md)._
_Deep-dive plan: [plans/03-web-and-tv-web.md](../../plans/03-web-and-tv-web.md). Backlog: [backlog/web.md](../../backlog/web.md) (`TVW`, `WEB`). Research: [research/surfaces/smart-tv.md §2](../../research/surfaces/smart-tv.md)._

## 1. Intent

**The LG app must feel like a native TV app, not a web page on a TV.**
One focus that is always visible, D-pad and Magic Remote both work, and play starts on the first OK press.
LG is the best smart-TV home for enthusiasts in our set, because it plays **Dolby Vision** inside the TV's own pipeline ([smart-tv.md §2.3](../../research/surfaces/smart-tv.md)).

- **Tier:** Tier 1. Golden-path parity is required; any deviation below is documented with its reason.
- **Who uses it:** the whole household on a shared living-room TV (P3 Casual Watcher, P8 Parent with R6 child profiles), and P1 Enthusiasts with LG OLEDs. Admin work (R1/R2) never happens here; the TV has no manage surface ([plans/03 §4.1](../../plans/03-web-and-tv-web.md)).
- **Feel:** identical content model, words and order to the tvOS and Android TV apps (experience/00 golden path). Differences are only those LG forces: the pointer remote, no system "Continue watching" row we can write to, and no app control over audio passthrough.

## 2. Targets

**Floor: webOS 6 (2021 sets, Chromium 79).** Pre-2021 sets are a fallback list only ([TVW-004](../../backlog/web.md)).

| webOS TV | Model year | Chromium | Status |
|---|---|---|---|
| 5.x | 2020 | 68 | Not supported (polyfill and speed cost too high) |
| 6.x | 2021 | 79 | **Floor** |
| 22 | 2022 | 87 | Supported |
| 23 | 2023 | 94 | Supported; first year DTS returns on OLED/QNED85+ |
| 24 | 2024 | 108 | Supported |
| 25 | 2025 | 120 | Supported |
| 26 | 2026 | 132 | Supported |

Source: [smart-tv.md §2.1](../../research/surfaces/smart-tv.md).

- **OS upgrades.** webOS Re:New gives 2022+ sets up to four upgrades in five years. A 2022 set may now run webOS 25. Whether its web engine also moves up is **not confirmed (verify on lab)**. We assume the launch-year engine until a lab set proves otherwise.
- **Shared build target.** All TV-web shells build to **Chromium 76** (Tizen 2021), the lowest engine in the family. webOS 6 at Chromium 79 sits above it, so one TV bundle serves both ([smart-tv.md §A.1](../../research/surfaces/smart-tv.md), [TVW-005](../../backlog/web.md)).
- **Hardware tiers.** `webOS.deviceInfo.ddrSize` reports RAM. Low-end UHD LCD sets have about 1.5 GB with a weak CPU (verify). These sets set our performance floor, not the OLEDs.
- **webOS Hub sets** (other brands licensing webOS) may appear in the store (verify reach). They use the same build and the same probes; the per-model table decides formats.

**Lab devices** (proposal; buy under [PGM-020](../../backlog/program.md)):

| Device | Why |
|---|---|
| LG 2021 mid-range UHD LCD, webOS 6, ~1.5 GB (assumption: UP/NANO series) | Engine floor and performance floor |
| LG 2023 OLED (C3 or G3), webOS 23 | DTS in-app probe; Dolby Vision; Re:New upgrade check |
| LG 2025 or 2026 OLED, webOS 25/26 | Current engine; current Magic Remote |
| One 2023+ non-OLED, non-QNED85 set (assumption) | Proves the DTS rule does not over-reach |

Plan 03 named "LG 2021/2024". We add the 2023 OLED because the DTS rule depends on it.

## 3. Store & distribution

- **Account.** LG Seller Lounge. Free. **Individuals and companies may publish** ([smart-tv.md §2.7](../../research/surfaces/smart-tv.md)). An individual seller shows a personal name as Seller ID, so register as the company once the legal entity exists (depends on [PGM-002](../../backlog/program.md) name decision). LG is self-serve, so it is **not** on the critical path the way Samsung is.
- **Review.** Submit the `.ipk`, images, a **UX scenario document** and LG's **self-checklist** (current template, or the app is rejected). Steps: pre-check → function test → content test → launch. **Every update is re-reviewed.** Review time is not published; vendors say weeks (verify). Add these documents to [TVW-043](../../backlog/web.md).
- **Signing.** LG signs at publication; no developer certificate setup needed (verify). This removes LG from the "signing is deferred" worry in plan 03 §5.4.
- **Beta.** No public beta track found in research (verify). Lab and trusted testers use Developer Mode.
- **Developer Mode.** Install LG's Developer Mode app, sign in with an LG developer account, connect with the webOS CLI and a 6-character passphrase. **Sessions expire.** After expiry, or ten offline reboots, sideloaded apps are removed ([smart-tv.md §2.7](../../research/surfaces/smart-tv.md)). The nightly lab ([TVW-006](../../backlog/web.md)) needs a scripted **auto-extend** step that runs while the TV is online, plus an alert when a session is within 24 h of expiry.
- **Updates.** Store-delivered only. Because every update is reviewed, we batch TV-web releases (proposal: monthly) and keep server-side behaviour changes behind feature flags in the core so we don't need a store update to fix a decision rule.
- **Regions.** Per-country Content Stores. Jellyfin users report gaps in some EU stores. We request all countries at first submission.
- **Policy risk.** Low. Plex, Emby and Jellyfin are all listed. jellyfin-webos is a thin wrapper that loads UI from the user's server, which LG accepted. **We do not copy that model**: we bundle our UI in the package (decompile finding 9, [00-summary](../../research/teardown/decompile/00-summary.md)). Listing copy stays "your own media server"; no "play any URL" feature ([smart-tv.md §B.3](../../research/surfaces/smart-tv.md)).
- **Demo server.** LG reviewers test real playback. They use the shared public demo server ([server-targets.md §3](server-targets.md), `SRV-236`). The reviewer account and server address go in the submission notes.

## 4. Tech stack & how the core links

- **UI:** the shared **SolidJS + TypeScript** TV build (`web/apps/tv-webos`), with Ark UI behaviour, our tokens as CSS variables, and the focus package over Norigin Spatial Navigation (decision A10; [plans/03 §5.1](../../plans/03-web-and-tv-web.md)).
- **Package:** `.ipk` via `ares-package`, `appinfo.json` ([TVW-040](../../backlog/web.md)). The UI is **bundled**, never loaded from a server.
- **Platform libraries:** `webOSTV.js` (≥ 1.2.6 for the Atmos-aware `dolbyAtmos` flag) and Luna services via `webOS.service.request`. Some Luna services are partner-only; we use only public ones.
- **How the core links.** Store web apps cannot load native code, so the Rust app core reaches webOS as **WebAssembly**:
  - The **decision engine and capability model** compile to a **single-thread, non-SIMD WASM** build. Threads and SIMD are not assumed on the 2021 floor (verify per engine) ([smart-tv.md §A.2](../../research/surfaces/smart-tv.md)).
  - If WASM size or start time breaks budgets, the TS port of decision ([CORE-048](../../backlog/core.md)) is the fallback, loaded by [WEB-015](../../backlog/web.md). Golden tests ([CORE-046](../../backlog/core.md)) run against both so they cannot drift.
  - View-state models, navigation intents and feature flags come from the app core in the same WASM module where size allows. Otherwise the TypeScript generated contract (core/01) drives the same state machines. Either way, webOS renders; it does not re-implement logic.
- **Data:** cache-first on IndexedDB ([WEB-011](../../backlog/web.md)). Storage quota on TVs is small (verify; budget a few MB of metadata, no artwork cache beyond the HTTP cache).

## 5. Adapter contract implementation

Generated interfaces to implement (contract v0, CORE-127): TypeScript [`adapters.ts`](../../core/bindings/adapters/ts/adapters.ts), in [`core/bindings/adapters/`](../../core/bindings/adapters/).

One row per interface in [core/05](../core/05-surface-adapter-contract.md).

| Interface | webOS implementation | Notes / limits |
|---|---|---|
| `PlayerEngine` | Platform **HTML5 `<video>`**: direct file URL (MKV/MP4) or HLS via MSE. LG's pipeline handles HDR10, HLG and Dolby Vision inside `<video>` ([TVW-030](../../backlog/web.md)). | Video is decoded and composited by the TV. The UI overlays it (A1). |
| `DisplayCaps` | `webOS.deviceInfo`: `uhd`, `uhd8K`, `oled`, `hdr10`, `dolbyVision`, `sdkVersion`, `modelName`, `ddrSize`. Then `MediaCapabilities.decodingInfo` and `MediaSource.isTypeSupported`. **Per-model table wins** ([TVW-033](../../backlog/web.md), [TVW-034](../../backlog/web.md)). | Best capability API of any TV OS ([smart-tv.md §2.3](../../research/surfaces/smart-tv.md)). |
| `AudioOutputCaps` | `webOS.deviceInfo.dolbyAtmos` (accounts for ARC device and sound setting from webOSTV.js 1.2.6). DTS from the per-model table plus an in-app probe on 2023+ OLED/QNED85+. | **No app API forces passthrough.** The TV's sound setting decides. We report "unknown" honestly when we can't tell. |
| `MediaSession` | Remote media keys (Play/Pause/Stop/FF/RW) via key events; Back `461`. `navigator.mediaSession` if present (verify on webOS 6). | No system now-playing surface to integrate with (verify). |
| `SecureStore` | No secure enclave for web apps. Store the device refresh token in IndexedDB, bound to a device key, short-lived access tokens in memory ([core/04](../core/04-identity-pairing-networking.md)). | Accepted risk: a TV is a shared device; tokens are per-device and revocable ([WEB-074](../../backlog/web.md)). |
| `FileStore` | IndexedDB + Cache Storage for metadata and small images. | No downloads on TV. |
| `NetworkAccess` | `fetch`/WebSocket to the server. **No mDNS/SSDP from a web app** (verify Luna discovery services). Discovery = cloud directory ([CORE-026](../../backlog/core.md)), QR pairing ([TVW-015](../../backlog/web.md)), or a typed address. Prefer the server's DNS name + real TLS certificate ([SRV-180](../../backlog/server.md), [CLD-020](../../backlog/cloud.md)); plain HTTP to a LAN IP is allowed from a packaged app. | Connection-manager Luna service tells us when the network drops. |
| `BackgroundWork` | None. One foreground app; Home **suspends** us (`visibilitychange`). Sync runs on resume. | No background playback, no downloads. |
| `LauncherIntegration` | Deep links via launch `params` and `webOSLaunch` / `webOSRelaunch` events. | Home "Preview"/recents rows are not openly documented for third parties (verify; likely partner-only). |
| `InputModel` | D-pad + OK + Back through the focus engine. **Magic Remote pointer**: `cursorStateChange` shows/hides the pointer; hover sets focus; arrows resume from that item ([TVW-018](../../backlog/web.md)). System keyboard on `input` focus; `webOS.keyboard.isShowing()`. Voice search hand-off via Luna (verify public). | LG requires apps to work in 5-way mode as well as pointer mode ([context-of-use.md §1.1](../../research/surfaces/context-of-use.md)). |
| `A11yBridge` | **Audio Guidance** reads the focused content. The focus engine moves **real DOM focus** with ARIA roles and labels, the same rule as Samsung ([TVW-019](../../backlog/web.md)). LG's ARIA support is not documented (verify); we test it per release. | High-contrast/grey-scale system modes are not exposed to apps (verify); we ship our own high-contrast theme. |
| `Notifications` | None outward. In-app toasts only. | — |
| `CastHandoff` | Receive "play this on TV" from a phone via the server's session API (J13). Not a Cast receiver. LG TVs with AirPlay 2 are reached by the Apple sender, not by us. | Phone-as-remote works over the server (context-of-use §2.4). |
| `Entitlements` | None. TV stays free with no in-app purchase ([smart-tv.md §B.4](../../research/surfaces/smart-tv.md)). Server-side entitlement tokens ([CLD-080](../../backlog/cloud.md)) still apply if a paid tier exists. | LG billing rules unconfirmed (verify); we avoid them. |
| `TelemetrySink` | No-op by default (A12). Opt-in sink posts to the server, never direct to a third party. "Report a problem" bundle ([WEB-059](../../backlog/web.md)). | — |
| `Lifecycle` | `visibilitychange` for suspend/resume; `webOSRelaunch` for deep links while running; re-probe capabilities on resume and on output change ([TVW-035](../../backlog/web.md)). Back on root → `webOS.platformBack()` (exit popup on webOS 6+). | Low-memory kills are silent; we restore the last screen from cache. |

## 6. Playback specifics

**Engine.** One adapter on platform `<video>`. Direct URL for MKV/MP4 the TV can play; HLS (fMP4) when the server remuxes or transcodes ([SRV-074](../../backlog/server.md)). We use the platform's native HLS where it works and hls.js over MSE only where it doesn't (decided in [TVW-030](../../backlog/web.md) testing).

**Capability probe order** (feeds [core/02](../core/02-playback-core.md)'s capability model and the server's capability-report contract, [SRV-218](../../backlog/server.md)):
1. `webOS.deviceInfo` (display and Atmos flags, model, RAM).
2. `MediaCapabilities.decodingInfo` with HDR fields, and `MediaSource.isTypeSupported`.
3. Per-model table override (`capabilities/` package). The table always wins where it has a row.

**Per-model table rows for LG** (replaces the current [TVW-034](../../backlog/web.md) text):

| LG set | Dolby Vision | HDR10+ | DTS | TrueHD | Notes |
|---|---|---|---|---|---|
| 2021–2022 (webOS 6, 22) | Yes (P5, P8) | **No** | **No** | No | |
| 2023+ OLED and QNED85+ | Yes (P5, P8) | **No** | **Probe**: allow DTS/DTS:X if the in-app probe passes | No | LG restored DTS on these sets; in-app path unconfirmed |
| Other 2023+ sets | Yes | No | No (verify) | No | |

Source: [smart-tv.md §2.3, §A.3](../../research/surfaces/smart-tv.md).

- **HDR and Dolby Vision.** HDR10, HLG and Dolby Vision play directly. **Profile 7 does not** (verify per year): the server rewrites P7 to P8.1 ([CORE-044](../../backlog/core.md), [SRV-003](../../backlog/server.md)). **No HDR10+ on any LG TV**, so HDR10+ files play their HDR10 base layer. The stream panel says "HDR10 (this TV has no HDR10+)".
- **Audio.** AAC, AC-3, E-AC-3 with Atmos, AC-4 decode. DTS per the table above. **TrueHD is never sent**: the core picks the file's E-AC-3/AC-3 track if one exists, else the server converts audio only ([SRV-079](../../backlog/server.md)). **No TV OS lets an app force passthrough.** The TV's sound setting decides what reaches a soundbar. The stream panel says "Your TV sends this to your soundbar as …" only when we know.
- **Frame rate.** The TV matches frame rate automatically in its pipeline (verify "Real Cinema" 24p from apps). No app API. GP-7 lists this as Full on the evidence we have; the lab confirms.
- **Subtitles.** **WebVTT is the universal path** on every TV ([smart-tv.md §A.5](../../research/surfaces/smart-tv.md)). The server converts SRT and other text formats to WebVTT. ASS renders with JASSUB where the CPU allows (gated by [WEB-004](../../backlog/web.md) results and `ddrSize`); otherwise the server burns it in and the stream panel says why. PGS uses the canvas renderer or burn-in ([TVW-036](../../backlog/web.md)).
- **Known quirks (watch list).** `MediaCapabilities` answers on TVs are unreliable; the table wins. In-app DTS on 2023 OLEDs is unproven. Re:New upgrades may change behaviour mid-life, so the table keys on model *and* `sdkVersion`.

## 7. Parity vs golden path

| GP | Level | Why |
|---|---|---|
| GP-1 Server ready | Adapted | No mDNS from a web app. The TV finds the server through the cloud directory or a phone QR hand-off instead of local discovery. Same screens and words ("Let's find your library"). |
| GP-2 Pair/sign in | Adapted | QR + short code works as designed ([TVW-015](../../backlog/web.md)). "Local-first approval with no code" needs discovery, so it works only once the server is known. |
| GP-3 Who's watching | Full | Same picker, child PIN, R7 device mode. |
| GP-4 Home | Full | Same rails and order. |
| GP-5 Find | Adapted | System on-screen keyboard plus phone-as-keyboard; platform voice hand-off only if a public Luna intent exists ([TVW-014](../../backlog/web.md)). |
| GP-6 Detail | Full | — |
| GP-7 Start playback | Full | DV, HDR10, HLG direct; frame-rate automatic. DTS/TrueHD become E-AC-3 where the TV can't take them (reason shown). |
| GP-8 Watching | Full / Reduced for heavy ASS | Tracks, skip intro, stream panel all present. Heavy ASS on low-end sets is burned in. |
| GP-9 Finish | Full | Up next, progress saved. |
| GP-10 Continue elsewhere | Reduced | In-app Continue Watching and handoff banner are Full. LG's home screen has no writable "continue" row for us (verify), so the system-level part is missing. |

## 8. Surface-specific features

- **Magic Remote pointer** with hover focus, scroll-wheel rails, and a clean switch back to D-pad ([TVW-018](../../backlog/web.md)). Hover states exist on LG only.
- **Exit behaviour.** webOS 6+ shows a system exit popup through `webOS.platformBack()`. Google's TV rule says "no exit dialog". On LG we use the platform popup (platform convention wins), and the per-platform variance goes in experience/02.
- **Colour keys** (red/green/yellow/blue) mapped to optional shortcuts; never required ([TVW-017](../../backlog/web.md)).
- **Relaunch with params** so a phone "Play on TV" can start our app on a known title, where LG permits (verify; may need the TV to be on).

## 9. Performance & resource budgets

From [plans/03 §4.7](../../plans/03-web-and-tv-web.md), measured on the **2021 mid-range LCD**, not the OLED:

| Metric | Budget |
|---|---|
| JS initial (gzipped) | ≤ 220 KB, including WASM loader; WASM decision module ≤ 300 KB compressed (proposal) |
| Time to home, warm / cold | ≤ 2.5 s / ≤ 4.0 s |
| Focus move | ≤ 100 ms p95 |
| Rail scroll | ≥ 50 fps p95 |
| Play start, direct play LAN | ≤ 2.0 s |
| Memory | ≤ 250 MB |

- Transform and opacity animation only. Virtualised rails. No blur filters.
- If `ddrSize` reports ≤ 1.5 GB, the app lowers poster resolution and turns JASSUB off by default (proposal).
- Budgets run nightly on the lab ([TVW-006](../../backlog/web.md)) and gate release per [core/06](../core/06-conformance-and-quality.md).

## 10. Risks & spikes

| Risk | Severity | Response |
|---|---|---|
| Solid misses focus/scroll budgets on the 2021 LCD | High | [WEB-002](../../backlog/web.md) in Phase 0; fallback is a reduced DOM, then the Lightning renderer ([TVW-090](../../backlog/web.md)) |
| DTS rule wrong either way (needless transcodes or silent audio) | Low–Medium | In-app DTS probe on the 2023 OLED (`TVW-092`) |
| DV profile coverage differs by year (P7 none; P5/P8 assumed) | Medium | Lab matrix row per year ([TVW-037](../../backlog/web.md)); server P7→P8.1 |
| Developer Mode expiry breaks the nightly lab | Low | Auto-extend script (`TVW-093`) |
| Magic Remote pointer fights spatial focus | Medium | Walk tests with pointer events ([WEB-017](../../backlog/web.md)) |
| Re:New upgrades change the engine under us | Medium | Table keyed on `sdkVersion`; lab set kept on auto-update (`TVW-094`) |
| Every update re-reviewed → slow fixes | Medium | Core feature flags and server-side rules carry fixes without a store update |

Spikes this surface depends on: [WEB-002](../../backlog/web.md) (S-WEB-1), [WEB-004](../../backlog/web.md) (S-WEB-3), [TVW-001](../../backlog/web.md) (engine versions).

## 11. Changes to existing plans

| Plan / ticket | Change | Reason |
|---|---|---|
| [plans/03 §1, §5.2](../../plans/03-web-and-tv-web.md) and [TVW-034](../../backlog/web.md) | Replace "LG dropped DTS around 2020 / no DTS on webOS 5+" with the three-row table in §6: no DTS 2020–2022; **probe on 2023+ OLED and QNED85+**; no HDR10+ ever. | LG restored DTS on 2023 OLEDs and QNED85+ ([smart-tv.md §2.3](../../research/surfaces/smart-tv.md)). |
| [TVW-033](../../backlog/web.md) | `webOS.deviceInfo` is the **primary** probe, then MediaCapabilities, then the table. | Best documented capability API. |
| [TVW-006](../../backlog/web.md) | Add Developer Mode session auto-extend and an expiry alert. | Sessions expire and wipe sideloaded apps. |
| [TVW-043](../../backlog/web.md) | Add UX scenario document, current self-checklist and demo-server credentials to the submission checklist. | Mandatory LG submission items. |
| [plans/03 §5.4](../../plans/03-web-and-tv-web.md) | LG needs no developer signing certificate (verify). | LG signs at publication. |
| [plans/03 §5.5](../../plans/03-web-and-tv-web.md) lab list | Add a 2023 OLED and one 2023+ non-OLED set. | DTS rule needs both sides. |

## 12. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| TVW-092 | Spike: in-app DTS and DTS:X playback on LG 2023 OLED and QNED85+ | spike | P1 | 2 | S | TVW-006 | D3, TVW-034 | DTS track plays (or fails) from our app via `<video>`; result recorded per model; table row set. |
| TVW-093 | LG Developer Mode session auto-extend and expiry alert in the lab | infra | P0 | 2 | S | TVW-006 | — | Lab TVs stay in Developer Mode for 30 days unattended; alert fires 24 h before expiry. |
| TVW-094 | Check whether webOS Re:New upgrades change the web engine | spike | P2 | 2 | S | TVW-001 | TVW-005 | A 2022/2023 lab set upgraded in place reports its engine and probe results; table keys updated. |
| TVW-095 | Register LG Seller Lounge account (company) and reserve app name | infra | P1 | 2 | S | PGM-002 | TVW-043 | Seller account active; app ID reserved; self-checklist template downloaded. |
| TVW-096 | LG UX scenario document and self-checklist for submission | docs | P0 | 5 | S | TVW-013, SRV-236 | TVW-043 | Documents match the shipped build; reviewer can play on the demo server from the notes. |
| TVW-097 | webOS exit and Back behaviour via `webOS.platformBack()` | feature | P0 | 5 | S | TVW-017 | experience/02 | Back on root shows LG's exit popup; Back elsewhere goes to parent; walk test passes. |
| TVW-098 | Low-RAM mode for sets reporting ≤ 1.5 GB `ddrSize` | feature | P1 | 5 | S | TVW-033 | D5 | Smaller posters and JASSUB off by default; budgets met on the 2021 LCD. |

## 13. Phase/milestone placement

| Phase | webOS work | Exit check |
|---|---|---|
| 0 | [WEB-002](../../backlog/web.md) on the 2021 LCD; [TVW-001](../../backlog/web.md) engine table; [TVW-004](../../backlog/web.md) floor decision | Pass/fail recorded |
| 1 | Shared TV build target ([TVW-005](../../backlog/web.md)); WASM decision + TS fallback | TV bundle builds for Chromium 76 |
| 2 | Lab up ([TVW-006](../../backlog/web.md), `TVW-093`); DTS spike `TVW-092`; seller account `TVW-095` | Nightly lab runs green |
| 4 | `.ipk` packaging ([TVW-040](../../backlog/web.md)) | Installs from CI to lab |
| 5 | Screens, adapter, probes, submission ([TVW-030](../../backlog/web.md), [TVW-033](../../backlog/web.md), [TVW-043](../../backlog/web.md)) | **TV web 1.0**: golden-path acceptance tests ([core/06](../core/06-conformance-and-quality.md)) pass on all lab LG sets; store approval |

Open question for Sean: TV is the golden surface, yet TV web ships last (Phase 5). LG is self-serve and low-risk, so a **Phase 3–4 LG beta via Developer Mode testers** is cheap if the Phase 0 spike passes (proposal, not a change).
