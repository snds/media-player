# Surface plan: Samsung Tizen (`tizen`)

_Status: engineering plan, documents only. Nothing is built. Written 2026-10-29._
_Contract: [core/05-surface-adapter-contract.md](../core/05-surface-adapter-contract.md). Playback rules: [core/02-playback-core.md](../core/02-playback-core.md). Tests: [core/06-conformance-and-quality.md](../core/06-conformance-and-quality.md)._
_Deep-dive plan: [plans/03-web-and-tv-web.md](../../plans/03-web-and-tv-web.md). Backlog: [backlog/web.md](../../backlog/web.md) (`TVW`, `WEB`). Research: [research/surfaces/smart-tv.md §1](../../research/surfaces/smart-tv.md)._

## 1. Intent

**The Samsung app must feel like a native TV app on the world's largest TV-native platform** (about 12.9% of smart TVs; ~17% of North American shipments in 2025, [smart-tv.md §1.1](../../research/surfaces/smart-tv.md)).
Same golden path as every TV: one visible focus, D-pad does everything, play on the first OK.

- **Tier:** Tier 1, with two documented format gaps Samsung imposes: **no Dolby Vision** and **no DTS**.
- **Who uses it:** the household on a shared TV (P3, P8 with R6 child profiles), and many P1 Enthusiasts with Samsung QD-OLEDs who care about HDR10+.
- **Feel:** identical content model and words to the other TV apps (experience/00). Differences: Samsung's player plane (AVPlay), its screen reader (Voice Guide) needing real focus, and its partner gate for non-US launch.

**The biggest Samsung risk is business, not code.** Launching outside the US needs **Partner Seller** status. That process starts in Phase 1–2 (§3).

## 2. Targets

**Floor: Tizen 6.0 (2021 sets, Chromium 76).** This is also the lowest engine across all TV-web shells, so it sets the shared build target ([TVW-005](../../backlog/web.md)).

| Model year | Tizen | Chromium | Status |
|---|---|---|---|
| 2019 | 5.0 | 63 | Not supported |
| 2020 | 5.5 | 69 | Not supported |
| 2021 | 6.0 | 76 | **Floor** |
| 2022 | 6.5 | 85 | Supported |
| 2023 | 7.0 | 94 | Supported |
| 2024 | 8.0 | 108 | Supported |
| 2025 | 9.0 | 120 | Supported |
| 2026 | 10.0 | 130 | Supported |

Source: [smart-tv.md §1.1](../../research/surfaces/smart-tv.md). Jellyfin's own Tizen floor is also Tizen 6+.

- **OS upgrades.** Samsung promises up to seven years of One UI Tizen upgrades for 2023+ sets; 2023 sets began getting Tizen 9 in late 2025. Whether the **web engine** upgrades with the OS is **not documented (verify)**. Assume the launch-year engine.
- **Hardware tiers.** Samsung's 2025 video spec splits sets into eight groups: PREMIUM1/2 (8K), PREMIUM3/4, STANDARD1, BASIC1, BASIC3 (UHD), BASIC2 (FHD). Tier matters. PREMIUM3/4 list **HEVC Main only** (no Main10) in the 2025 table, which would block 10-bit HDR there (**verify; possibly a table error**).
- **WASM.** Supported on Chromium 76; SIMD and threads not assumed (verify per year).

**Lab devices** (proposal; [PGM-020](../../backlog/program.md)):

| Device | Why |
|---|---|
| Samsung 2021 mid-range UHD (Tizen 6.0) | Engine floor and performance floor |
| Samsung 2024 QD-OLED or Neo QLED (Tizen 8.0) | HDR10+, AVPlay 4K, Voice Guide on One UI |
| Samsung 2025 set in a PREMIUM3/4 group (assumption) | Checks the "HEVC Main only" listing |
| Samsung 2026 set (Tizen 10.0) | Current engine |

Lab TVs must be listed by **DUID** in our distributor certificate (§3).

## 3. Store & distribution

- **Account.** Free Samsung account → **TV Seller Office**. New members are **Public Sellers, US launch only**. Launching in any other country, or using "certain APIs", needs **Partner Seller** status, approved by a named **Samsung Content Manager**. One Samsung page says an offline contract with Samsung HQ or a subsidiary comes first. Requests pending for a month are common ([smart-tv.md §1.7](../../research/surfaces/smart-tv.md)).
- **Partner Seller gate: start in Phase 1–2, not Phase 5.** It needs a legal entity and a product name ([PGM-002](../../backlog/program.md)). Steps (proposal, `TVW-099`):
  1. Phase 1: create the Seller Office account as the company; register the app name.
  2. Phase 1–2: request partnership in Membership → Partnership, with a short deck (audience, the free-forever charter [PGM-004](../../backlog/program.md), Plex/Emby/Jellyfin precedent).
  3. Phase 2–3: follow up monthly; if refused, record the decision and plan a **US-only Samsung launch** at 1.0.
- **Process.** Upload `.wgt` (automatic pre-test) → app info, countries, **test info** → choose **TV model groups** → Samsung review and verification test → launch per model group and country. Updates repeat the review. **Beta distribution** to testers works per model group ([smart-tv.md §1.7](../../research/surfaces/smart-tv.md)).
- **Assets.** Icons ≤ 300 KB PNG; screenshots 1280×720 or 1920×1080 ≤ 500 KB; a **PPTX UI description** ([TVW-046](../../backlog/web.md)).
- **Review time.** No SLA; reports range from ~4 to ~30 days.
- **Signing.** Samsung **author certificate** + Samsung **distributor certificate** (not the generic Tizen one). Lab installs need each TV's **DUID** in the distributor certificate. Partner-level distributor certificates are restricted. Plan 03 deferred signing; for Samsung we can't install on lab TVs without it, so certificates are created in Phase 2 with the lab (`TVW-100`).
- **Developer Mode.** Apps → type 12345 → set host PC IP; install via Tizen Studio, `tizen install` or `sdb`. Works on retail sets.
- **Payments.** Samsung Checkout exists (likely partner-only, verify). We ship free with no in-app purchase.
- **Policy risk.** Plex and Emby are long-standing; **Jellyfin's official Tizen app arrived in February 2026**. Generic IPTV players have been pulled after copyright complaints. So: **no "play any URL / M3U" feature on TV**, listing strictly "your own media server" ([smart-tv.md §1.7, §B.3](../../research/surfaces/smart-tv.md)).
- **Demo server.** Reviewers need working playback. Use the shared public demo server ([server-targets.md §3](server-targets.md), `SRV-236`); credentials go in "test info".

## 4. Tech stack & how the core links

- **UI:** the shared Solid TV build (`web/apps/tv-tizen`) with the focus package, Ark UI behaviour and CSS-variable tokens (A10).
- **Package:** `.wgt` with `config.xml` ([TVW-041](../../backlog/web.md)). UI bundled in the package.
- **Platform APIs:** `webapis.*` loaded from `$WEBAPIS/webapis/webapis.js`: `avplay`, `productinfo`, `avinfo`, `tvinputdevice`. Some APIs need partner privilege; v1 uses only public ones.
- **Tizen .NET** exists but gives no playback advantage; not used.
- **Core linking.** No native code for store web apps, so the Rust core arrives as **single-thread, non-SIMD WASM**, with the TS decision port ([CORE-048](../../backlog/core.md)) as fallback, the same as webOS ([webos.md §4](webos.md)). One TV-web bundle serves both, with per-shell adapters stripped at build time.

## 5. Adapter contract implementation

Generated interfaces to implement (contract v0, CORE-127): TypeScript [`adapters.ts`](../../core/bindings/adapters/ts/adapters.ts), in [`core/bindings/adapters/`](../../core/bindings/adapters/).

| Interface | Tizen implementation | Notes / limits |
|---|---|---|
| `PlayerEngine` | **AVPlay** (`webapis.avplay`) is the default ([TVW-031](../../backlog/web.md)). It plays progressive MKV/MP4, HLS and DASH; lists tracks with `getTotalTrackInfo()`; switches audio/text with `setSelectTrack()`. HTML5 `<video>`/MSE is a per-model fallback only. | AVPlay draws video on a plane behind the web layer, so the UI overlays it (A1). Text-track switching does not work for DASH; we use HLS. |
| `DisplayCaps` | `webapis.productinfo` (model, firmware, `isUdPanelSupported()`, 8K checks) + `webapis.avinfo.isHdrTvSupport()` + `MediaCapabilities` (unreliable on TVs). **No API reports HDR10+ or Atmos**, so the **per-model table** (keyed on model group and year) decides ([TVW-034](../../backlog/web.md)). | Table upkeep is a standing cost. |
| `AudioOutputCaps` | Table only: no DTS, no TrueHD; AC-3/E-AC-3 (Atmos-in-DD+ verify), AC-4. | **No app API forces passthrough.** The TV's "Digital Output Audio Format" setting decides (verify per year). |
| `MediaSession` | Register media keys with `tizen.tvinputdevice.registerKey()`: Play/Pause/Stop/FF/RW, colour keys. Back `10009`. | Some Smart Remotes have fewer keys; every action stays reachable with D-pad + OK + Back. |
| `SecureStore` | IndexedDB/localStorage with device-bound refresh token; short-lived access tokens in memory ([core/04](../core/04-identity-pairing-networking.md)). | No secure enclave for web apps. |
| `FileStore` | IndexedDB + Cache Storage (small quotas, verify). AVPlay external subtitles need a **local path**, so subtitle files are written to the app's local storage first (verify API: `tizen.filesystem`). | No downloads feature. |
| `NetworkAccess` | `internet` privilege. No raw sockets → no mDNS/SSDP. Discovery = cloud directory ([CORE-026](../../backlog/core.md)), QR ([TVW-015](../../backlog/web.md)), typed address. Prefer DNS name + real TLS ([SRV-180](../../backlog/server.md)). Plain HTTP to a LAN IP works from a packaged app (verify mixed-content behaviour). | — |
| `BackgroundWork` | None. Home suspends the app (`visibilitychange`). | No background playback. |
| `LauncherIntegration` | **Smart Hub Preview**: up to 40 deep-link tiles shown when our icon is focused, configured by a JSON URL in `config.xml`. Samsung says all 2016–2021 TVs support it; forums report failures on Tizen 4–6; 2022+ One UI behaviour undocumented (verify). Deep links arrive as app-control launch data. | "Continue watching" on the Samsung home is likely partner-only. Treat Preview as best effort. |
| `InputModel` | D-pad via focus engine; registered media and colour keys; system IME for text; voice via Bixby/Alexa built in. A Voice Interaction API exists (name, version and privilege **verify**). | Anynet+ (CEC) is handled by the TV; we see normal key events. |
| `A11yBridge` | **Voice Guide reads the focused HTML element** and its children, honours WAI-ARIA, skips `display:none` ([smart-tv.md §1.5](../../research/surfaces/smart-tv.md)). The focus engine must move **real DOM focus**, not a CSS class ([TVW-019](../../backlog/web.md)). Samsung's TTS API announces player state changes. | System caption styles are not exposed (verify); we ship our own caption settings. |
| `Notifications` | None outward. | — |
| `CastHandoff` | Receive "play on TV" via the server session API (J13). Samsung sets with AirPlay 2 are reached by the Apple sender. | — |
| `Entitlements` | None in-app. | Samsung Checkout not used. |
| `TelemetrySink` | No-op default; opt-in to the server (A12). | — |
| `Lifecycle` | `visibilitychange` suspend/resume; re-probe on resume and output change ([TVW-035](../../backlog/web.md)); AVPlay must be `close()`d on suspend and reopened on resume (verify) so we don't hold the decoder. | — |

## 6. Playback specifics

**Engine choice.** [TVW-003](../../backlog/web.md) (S-WEB-4) decides, but research already points one way: **AVPlay for 4K and HDR10+; `<video>` only for simple streams** ([smart-tv.md §1.9](../../research/surfaces/smart-tv.md)). Two reasons:
1. Samsung's 2025 spec says **"MSE supports resolutions up to FHD"** for H.264. 4K H.264 needs AVPlay (or HEVC).
2. Whether HDR10+ dynamic metadata survives through `<video>` is unknown. AVPlay is Samsung's own path.

**Recommendation:** AVPlay as the **single default engine** for all content, with `<video>` selectable per model row only if AVPlay fails a matrix case. One default engine halves the test matrix.

**4K.** Use `ADAPTIVE_INFO` with `FIXED_MAX_RESOLUTION`; the old `SET_MODE_4K` is deprecated on Retail TVs from Tizen 5.0.

**Per-model table rows for Samsung** ([smart-tv.md §A.3](../../research/surfaces/smart-tv.md)):

| Samsung | Dolby Vision | HDR10+ | DTS | TrueHD | Notes |
|---|---|---|---|---|---|
| All years | **No** | Yes | **No** (confirmed on 2025 spec) | No | H.264 via MSE ≤ 1080p; AVPlay for 4K |
| 2025 PREMIUM3/4 | No | Yes | No | No | HEVC Main only listed (verify) → if true, 10-bit HDR via AV1 or transcode |
| 2025+ all | No | Yes | No | No | WMV/VC-1/WMA removed |

- **Dolby Vision.** No Samsung TV plays DV. The core asks for the **HDR10 base layer** (P8.1 base, or P7 base after the server rewrite); P5 (no HDR10 base) is tone-mapped on the server ([SRV-077](../../backlog/server.md); P5→HDR10 is verify). The stream panel says "Dolby Vision isn't supported on Samsung TVs; playing HDR10".
- **HDR10+.** Supported; it's Samsung's own format. Played through AVPlay.
- **Audio.** AAC, AC-3, E-AC-3 (Atmos in DD+ verify), AC-4, FLAC, ALAC, Opus. **DTS is not supported on 2025 TVs**, and is treated as unsupported on all years. TrueHD unsupported. The core prefers an existing E-AC-3/AC-3 track; else the server converts audio only ([SRV-079](../../backlog/server.md)). **No app can force passthrough.**
- **Video.** HEVC Main/Main10 (per tier), AV1 on all tiers (4K120 on several, 8K on PREMIUM1/2), VP9 profiles 0 and 2.
- **Frame rate.** The panel follows content automatically when the decoder plays it; no app API (verify interaction with "Picture Clarity / Auto Motion Plus").
- **Subtitles.** **WebVTT is the universal path.** AVPlay fires `onsubtitlechange` with cue text, so we **draw cues ourselves** in our caption layer with our caption styles. External subtitles via `setExternalSubtitlePath()` need a local path (download first). ASS needs JASSUB over the AVPlay plane (CPU permitting, [WEB-004](../../backlog/web.md)) or server burn-in; PGS via canvas or burn-in ([TVW-036](../../backlog/web.md)).
- **Quirks watch list.** HDR10+ through `<video>`; PREMIUM3/4 HEVC listing; DTS on pre-2025 sets (assume no); AVPlay suspend/resume behaviour.

## 7. Parity vs golden path

| GP | Level | Why |
|---|---|---|
| GP-1 Server ready | Adapted | No mDNS from web apps; cloud directory or phone QR finds the server. |
| GP-2 Pair/sign in | Adapted | QR + short code; local approval once the server is known. |
| GP-3 Who's watching | Full | — |
| GP-4 Home | Full | — |
| GP-5 Find | Adapted | System keyboard, phone-as-keyboard; Bixby/voice hand-off only if a public API exists. |
| GP-6 Detail | Full | Versions list shows "HDR10" for DV versions on Samsung. |
| GP-7 Start playback | **Reduced** | No Dolby Vision (HDR10 base instead) and no DTS (converted to E-AC-3). Samsung's hardware choice; reason shown in the stream panel. HDR10+ is Full. |
| GP-8 Watching | Full / Reduced for heavy ASS | Same as webOS. |
| GP-9 Finish | Full | — |
| GP-10 Continue elsewhere | Reduced | In-app parts Full. System "continue" row likely partner-only; Smart Hub Preview is best effort. |

## 8. Surface-specific features

- **Smart Hub Preview** tiles: Continue Watching and Next Up (max 40), from a JSON URL the server serves per device (`TVW-102`). Best effort; off if the set doesn't show it.
- **On-screen Return/Exit control.** Samsung reportedly asks for on-screen Return/Exit for apps used without a remote (verify against the Samsung UX checklist, [context-of-use.md §1.1](../../research/surfaces/context-of-use.md)). This conflicts with Google's "no on-screen Back" rule. On Samsung only, the top-left of each screen gets a focusable Back affordance if the checklist requires it. Recorded as a variance in experience/02.
- **Key registration** is explicit on Tizen: unregistered keys never reach us. The key table ([TVW-017](../../backlog/web.md)) registers exactly the keys we handle.
- **Voice Guide rule** (acceptance for every screen): focus is a real DOM focus on an element with an accessible name; position is announced ("4 of 20"); player state changes use Samsung TTS.

## 9. Performance & resource budgets

Same budgets as webOS ([webos.md §9](webos.md); [plans/03 §4.7](../../plans/03-web-and-tv-web.md)), measured on the **2021 Tizen 6.0 set**: ≤ 220 KB initial JS, home ≤ 2.5 s warm / ≤ 4.0 s cold, focus ≤ 100 ms p95, scroll ≥ 50 fps, play start ≤ 2.0 s, memory ≤ 250 MB.

Extra Tizen checks:
- AVPlay `prepareAsync` to first frame ≤ 2.0 s on LAN direct play (proposal).
- JASSUB over AVPlay must not drop video frames; if it does on a model, the table turns ASS to burn-in for that model.
- Real DOM focus costs more than CSS-class focus. [WEB-002](../../backlog/web.md) must measure focus moves **with real `focus()` calls**, or the Voice Guide rule could break the budget later.

## 10. Risks & spikes

| Risk | Severity | Response |
|---|---|---|
| Partner Seller approval slow or refused → US-only Samsung launch | **High** | Start Phase 1–2 (`TVW-099`); US-only launch is the documented fallback |
| HDR10+ works only in AVPlay or only on some tiers | Medium | [TVW-003](../../backlog/web.md) in Phase 0 |
| H.264 4K not available via MSE | Medium | AVPlay default |
| No API for HDR10+/Atmos → table upkeep | Medium | Table keyed on model group + year; lab per year |
| Real DOM focus slower than class focus on 2021 sets | Medium | Measured in [WEB-002](../../backlog/web.md) |
| IPTV-style takedown if listing looks like a stream player | Medium | No URL/M3U feature; "your own server" copy ([TVW-046](../../backlog/web.md)) |
| Smart Hub Preview flaky on 2022+ | Low | Best effort only |
| PREMIUM3/4 "HEVC Main only" is real | Low–Medium | Lab set in that group (`TVW-101`) |

## 11. Changes to existing plans

| Plan / ticket | Change | Reason |
|---|---|---|
| [plans/03 §1](../../plans/03-web-and-tv-web.md) | "No DTS since ~2018" becomes "no DTS, confirmed on the 2025 spec; treated as none on all years". | Primary source now available. |
| [plans/03 §5.4](../../plans/03-web-and-tv-web.md), [TVW-041](../../backlog/web.md) | Samsung certificates are created in **Phase 2** with the lab, not deferred. | Lab installs need DUIDs in the distributor certificate. |
| [TVW-044](../../backlog/web.md) | Add a separate Partner Seller ticket starting Phase 1–2 (`TVW-099`). Add PPTX UI description and demo-server test info. | Business gate is the critical path. |
| [TVW-003](../../backlog/web.md), [TVW-031](../../backlog/web.md) | Expected outcome: AVPlay as the single default; `<video>` per model only. | MSE limits H.264 to FHD. |
| [TVW-034](../../backlog/web.md) | Samsung rows per §6, including H.264-MSE ≤ 1080p and the PREMIUM3/4 check. | 2025 spec. |
| [TVW-019](../../backlog/web.md) | Acceptance adds: "Voice Guide reads every focused element; focus is real DOM focus with an accessible name." | Voice Guide reads only DOM focus. |

## 12. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| TVW-099 | Samsung Partner Seller application and follow-up | decision | P0 | 1 | M | PGM-002, PGM-004 | TVW-044 | Partnership request filed by end of Phase 1; outcome (approved, or US-only launch) recorded by end of Phase 3. |
| TVW-100 | Samsung author and distributor certificates with lab DUIDs | infra | P0 | 2 | S | TVW-099 | TVW-041 | CI signs `.wgt`; every lab TV installs it; certificate secrets in CI slots. |
| TVW-101 | Spike: HEVC Main10 and HDR10 on a 2025 PREMIUM3/4 set | spike | P2 | 2 | S | TVW-006 | TVW-034 | 10-bit HDR10 sample plays or fails; table row set. |
| TVW-102 | Smart Hub Preview tiles served per device | feature | P2 | 5 | S | TVW-015, SRV-062 | TVW-012 | Tiles show Continue Watching on a set that supports Preview; deep link opens the title. |
| TVW-103 | AVPlay caption layer: draw `onsubtitlechange` cues with our styles | feature | P0 | 5 | S | TVW-031, WEB-037 | D7 | WebVTT/SRT cues render with user caption style over AVPlay; position and timing match the reference clip. |
| TVW-104 | Samsung on-screen Return/Exit affordance (if UX checklist requires) | design | P1 | 5 | S | TVW-011 | experience/02 | Checklist requirement confirmed; affordance designed and walk-tested, or recorded as not required. |
| TVW-105 | AVPlay suspend/resume handling | feature | P0 | 5 | S | TVW-031 | — | Home → back to app resumes at the same position within 3 s; no decoder leak after 20 cycles. |

## 13. Phase/milestone placement

| Phase | Tizen work | Exit check |
|---|---|---|
| 0 | [TVW-003](../../backlog/web.md) AVPlay vs `<video>`; [WEB-002](../../backlog/web.md) on the 2021 set with real DOM focus; [TVW-001](../../backlog/web.md) | Pass/fail recorded |
| 1 | **Partner Seller request filed** (`TVW-099`); shared TV build target | Request reference number recorded |
| 2 | Certificates (`TVW-100`); lab up ([TVW-006](../../backlog/web.md)) | Nightly lab installs signed builds |
| 4 | `.wgt` packaging ([TVW-041](../../backlog/web.md)) | CI artefact installs |
| 5 | AVPlay adapter, probes, table, captions, submission ([TVW-031](../../backlog/web.md), [TVW-044](../../backlog/web.md)) | **TV web 1.0**: golden-path acceptance passes on all Samsung lab sets; approved in US (and partner countries if granted) |

Open question for Sean: if Partner Seller is refused, do we accept a **US-only Samsung launch** at 1.0, or hold Samsung until approval?
