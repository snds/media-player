# Surface plan: Android TV and Google TV

_Status: engineering plan. Nothing is built. Written 2026-10-29._
_Surface ID: `android-tv` · Tier 1 · Owner: Android team · Backlog prefix `AND`._
_Covers Google TV and Android TV devices: OEM TVs (Sony, TCL, Hisense, Philips and others), Nvidia Shield, Google TV Streamer, Chromecast with Google TV. Fire TV on Fire OS uses the same codebase: see [fire-os.md](fire-os.md). Vega OS is a separate surface (`vega-os`, another plan)._
_Reads with: [core/05-surface-adapter-contract.md](../core/05-surface-adapter-contract.md), [core/02-playback-core.md](../core/02-playback-core.md), [plans/06-android.md](../../plans/06-android.md), [research/surfaces/google-amazon.md §3](../../research/surfaces/google-amazon.md), [research/teardown/decompile/android-jellyfin-clients.md](../../research/teardown/decompile/android-jellyfin-clients.md), [standalone-players.md](../../research/teardown/decompile/standalone-players.md) (Just Player, Kodi, VLC Android), [experience/](../../experience/) (00 golden path, 03 journeys by surface)._

## 1. Intent

**Android TV is the second reference surface for the golden path,** next to [tvos.md](tvos.md). It is also the hardest one, because the same file must behave well on a $30 stick and on a Shield.
It must feel calm and fast on the cheap reference device (Chromecast with Google TV HD), not just on the Shield.
It must pass through the best audio the receiver accepts, switch the TV to the film's frame rate, show Dolby Vision where the device is licensed, and say in one sentence why when it cannot.
Every claim the app makes about the device comes from **probes of the decoder, the display and the audio sink**. No Jellyfin client does all three today ([android-jellyfin-clients.md, cross-client comparison](../../research/teardown/decompile/android-jellyfin-clients.md)). That gap is our advantage.

**Who uses it.** The whole household in a shared room. Enthusiasts with Shield and AV receivers are vocal and judge us on passthrough and DV.

**Tier 1.** Golden-path parity required. Play closed-track beta in Phase 2; 1.0 in Phase 5.

## 2. Targets

| Item | Decision | Source |
|---|---|---|
| Reach | Google TV + Android TV: **300M+ monthly active devices** (May 2026); growth slowing | [google-amazon.md §3.1](../../research/surfaces/google-amazon.md) |
| OS versions | Android TV 14 common; Android TV 16 rolling out (15 skipped; adds picture profiles, spatial audio, 64-bit kernels; rollout per device: verify) | same |
| `minSdk` | **API 28** (raise from 26). Google's TV checklist requires minSdk ≤ 31 (TV-PS). API 28 matches Fire OS 7 exactly and drops little (verify device share in `AND-008`). | [google-amazon.md §3.1](../../research/surfaces/google-amazon.md) |
| `targetSdk` | API 36 now (one listing with phone; phone rule applies). **API 37 by Aug 2027** → local-network permission (§5). | [google-amazon.md §1.7, §3.7](../../research/surfaces/google-amazon.md) |
| ABIs | **`armeabi-v7a` and `arm64-v8a`, both 16 KB page-aligned**, required for TV apps with native code from 1 Aug 2026 (TV-G6). Plus `x86_64` for emulators. | [google-amazon.md §3.2](../../research/surfaces/google-amazon.md) |

**Hardware tiers** ([google-amazon.md §3.1, §3.3](../../research/surfaces/google-amazon.md)):

| Tier | Device | SoC / RAM | DV | AV1 | Passthrough | Notes |
|---|---|---|---|---|---|---|
| Low | Chromecast with Google TV (HD); cheap OEM sets | Amlogic S805X2, 1.5–2 GB | No (HD) | No | E-AC-3 typical | Low-RAM limits (TV-ME); often 32-bit userland |
| Mid | Chromecast with Google TV (4K); Sony/TCL/Hisense | Amlogic S905D3G / MediaTek MT9xxx / Realtek | Usually | Newer MediaTek only | TrueHD often missing | Line discontinued but huge install base |
| High | **Google TV Streamer** | MediaTek MT8696, 4 GB | Yes | **Yes** (4K60) | Atmos; TrueHD: verify | Google's own reference |
| High | **Nvidia Shield (2019)** | Tegra X1+ | P5 and P8 only; P7 base layer only | **No** | TrueHD, DTS-HD MA | Enthusiast favourite |

**Lab devices** (updates `AND-116`, `AND-131`): Shield Pro, Google TV Streamer, Chromecast with Google TV HD and 4K, one Sony (MediaTek) and one TCL Google TV set, one Realtek-based TV (verify model), the lab Atmos/DTS:X receiver, and an HDR10+-only TV to test the no-DV path.

## 3. Store & distribution

- **Account:** Google Play **organisation** account with D-U-N-S (`AND-006`). New *personal* accounts must run a closed test with **≥ 12 testers opted in for 14 days in a row** before production; an organisation account avoids it ([google-amazon.md §1.7](../../research/surfaces/google-amazon.md)).
- **Listing:** one Play listing for phone and TV (`AND-010`, recommended), Android App Bundle, Play App Signing. TV form factor opted in and reviewed separately.
- **TV quality tiers** (since May 2026): Tier 3 "TV Ready" (minimum), **Tier 2 "TV Optimized"** (Baseline Profiles, 4K assets, Cast Connect when a phone app casts, seamless login, voice), Tier 1 "TV Differentiated" (Engage, frame rate, picture profile, spatial audio, accessibility). **Target: Tier 2 at 1.0, plus Tier 1 items TV-FR, TV-AO, TV-AX** which we build anyway ([google-amazon.md §3.7, §3.9](../../research/surfaces/google-amazon.md)).
- **Review blockers:** TV-G5 working login credentials → shared demo server (`SRV-236` in [server-targets.md](server-targets.md)); TV-G4 one unaltered TV screenshot; TV-LB/TV-BN 320×180 banner with the app name; TV-ML `CATEGORY_LEANBACK_LAUNCHER`; TV-MT touchscreen not required; TV-WB never open a browser app.
- **Policy:** Data Safety form ("no data collected" except opt-in crash reports, declared honestly if sent to the user's server, `AND-121`); foreground-service type declarations (`AND-122`); store copy never mentions torrents, IPTV lists or "free movies".
- **Developer verification** (sideloading): enforcement covers phones and tablets only; TV is "recommended". Register the TV package anyway with the same keys (`AND-012`).
- **Beta:** internal track (up to 100 testers, minutes), closed track for the Phase 2 beta (`AND-118`).
- **Payments:** none while free (`AND-013` deferred).

## 4. Tech stack & how the core links

- **UI:** Kotlin, **Compose for TV only** (no Leanback; Jellyfin ATV's five-year half-migration is the anti-pattern). One design-system focus contract (`AND-028`).
- **Playback:** Media3 1.10+ (adds DV profile 10 and IAMF), FFmpeg audio extension (LGPL), dav1d, libass; libmpv (LGPL) fallback. **One decode-only FFmpeg build shared by both engines** (`AND-056`).
- **Core:** Rust app core as `.so` per ABI built with `cargo-ndk`, linked with `-Wl,-z,max-page-size=16384` on NDK r28+, Kotlin bindings by UniFFI, callbacks as `Flow` (`AND-016`, `AND-017`, `CORE-011`). Every native library (Rust, FFmpeg, mpv, libass, dav1d) is built for both ABIs and checked for 16 KB alignment in CI.
- **Modules:** as plans/06 §6.1 (`core-bridge`, `designsystem-tv`, `feature-*` with `ui-tv`, `playback-*`, `playback-output`, `playback-session`, `app-tv`). Flavours `standard` (Play Services: Cast Connect, Engage) and `libre`; the `amazon` variant is in [fire-os.md](fire-os.md).
- **What the core owns:** the same app core as every surface: view-state models, navigation intents, decision engine with reason codes, player state machine, track selection, the **device quirks table** (`AND-064`), media-browse API, diagnostics. Kotlin owns views, focus, engines, the output service and OS hooks.

## 5. Adapter contract implementation

Generated interfaces to implement (contract v0, CORE-127): Kotlin [`CoreAdapters.kt`](../../core/bindings/adapters/kotlin/CoreAdapters.kt), in [`core/bindings/adapters/`](../../core/bindings/adapters/).

| Interface | Android TV implementation |
|---|---|
| `PlayerEngine` | `Media3Engine` (primary: hardware decode, tunneling where reported, FFmpeg audio extension, dav1d) and `MpvEngine` (VC-1, odd MPEG-2, edge containers). Chosen per file by the core with a logged rule (Wholphin model, [android-jellyfin-clients.md lesson 4](../../research/teardown/decompile/android-jellyfin-clients.md)). Mid-play engine failure falls back once (`AND-062`). |
| `DisplayCaps` | `Display.getMode().getSupportedHdrTypes()` on API 34+, `getHdrCapabilities()` below (deprecated at 34); `Display.getSupportedModes()` for resolutions and refresh rates; `DisplayManager.getMatchContentFrameRateUserPreference()`; re-read on `onDisplayChanged` (HDMI hot-plug). This is the **sink**, not the decoder. |
| `AudioOutputCaps` | API 33+: `AudioManager.getDirectProfilesForAttributes(attrs)` and `getDirectPlaybackSupport(format, attrs)`; below 33: HDMI audio-plug broadcast + Media3 `AudioCapabilities`. Encodings: AC3, E_AC3, E_AC3_JOC, DTS, DTS_HD, DOLBY_TRUEHD. Re-probed on route change (TV-AO). User overrides per format (`AND-063`). |
| `MediaSession` | Media3 `MediaSession` in `MediaLibraryService` (`AND-090`): remote media keys, HDMI-CEC keys (arrive as normal key events), Assistant/Gemini voice commands (TV-VS/TV-VC). |
| `SecureStore` | Android Keystore-backed encrypted storage (`AND-018`). |
| `FileStore` | App-specific internal storage: core DB (durable), image cache (cache dir, evictable). No downloads on TV. |
| `NetworkAccess` | NSD (`NsdManager`) for our mDNS type. **At target API 37, local-network access becomes the `ACCESS_LOCAL_NETWORK` runtime permission** for TCP, UDP, mDNS, SSDP and `.local` lookups in every library, including our Rust sockets. Use the **`NsdManager` system picker (`FLAG_SHOW_PICKER`) first**; ask for the permission only when the user chooses automatic discovery or types a LAN address. Detect blocks via timeouts/`EPERM` and `android_getnetworkblockedreason()` in native code ([google-amazon.md §1.6, §3.6](../../research/surfaces/google-amazon.md)). The picker's TV UX is untested (verify). Core discovery (`CORE-025`) calls this adapter instead of opening raw sockets. TLS: A6 DNS name + real cert first; trust-on-first-use pin for self-signed (`AND-127`). |
| `BackgroundWork` | WorkManager for sync and Engage/Watch Next publishing; `mediaPlayback` foreground service for music only. No downloads on TV. |
| `LauncherIntegration` | **Engage SDK** for Continue Watching on Google TV (allowlisted; ≤ 5 continuation entities; `accountId` + `profileId`; user consent for cross-device; verification app before submission), with **Watch Next (`tvprovider`) fallback** until it loses support in H2 2027; Engage is backward-compatible with Watch Next on Android TV ([google-amazon.md §3.4](../../research/surfaces/google-amazon.md)). App banner; deep links; `DreamService` screensaver (`AND-104`). |
| `InputModel` | D-pad complete (TV-DP); Back returns to the TV home from the top level (TV-DB); never require Menu (TV-DM); centre pauses, left/right seek (TV-PC); play/pause toggles (TV-PP); pointer remotes and touch on some TVs (TV-TO); in-app voice input (`AND-052`). Compose for TV `focusRestorer`/`focusGroup` with focus memory per rail; D-pad harness on every screen (`AND-114`). |
| `A11yBridge` | TalkBack with rail position (`AND-107`); `CaptioningManager` styles (`AND-078`); audio description, subtitle styles, high-contrast UI, simplified navigation and playback speed (TV-AX). |
| `Notifications` | None. Ambient/idle handled by the platform. |
| `CastHandoff` | **Cast Connect receiver in the TV app** (TV-CT, Tier 2): a cast from our phone app or any Cast sender launches our native TV app instead of the Web Receiver ([cast-receiver.md](cast-receiver.md)). Our own hand-off via server session commands. No Cast sender on TV. |
| `Entitlements` | None in v1; Play Billing abstraction later (`AND-013`). |
| `TelemetrySink` | Off by default; opt-in crash reports to a self-hostable endpoint, ideally the user's own server (`AND-126`); "Report a problem" includes a **capability dump** (decoder, display, sink, quirks hits), the jellyfin-androidtv `DeviceProfileReportKt` idea (`AND-073`). |
| `Lifecycle` | Pause video when backgrounded (TV-NP); block ambient mode only during active video (TV-BU/TV-BY); `onTrimMemory` drops image caches first; display mode restored on stop, error, Home and Back; low-RAM devices get smaller image tiers. |

## 6. Playback specifics

### 6.1 Capability probe (`AND-058`, `CORE-040`)
Three sources, always together: **decoder** (`MediaCodecList` per codec/profile/level, DV profiles, HDR types, `FEATURE_TunneledPlayback`), **display** (HDR types and modes from §5), **audio sink** (direct profiles from §5). Cached and keyed by config; rebuilt on hot-plug or route change, on a background dispatcher (Wholphin's profile service idea). A CI check fails if any capability is hard-coded "true" ([android-jellyfin-clients.md lesson 3](../../research/teardown/decompile/android-jellyfin-clients.md)).

### 6.2 Frame-rate matching (output service, `AND-059`)
Implement Google's exact flow ([google-amazon.md §3.3](../../research/surfaces/google-amazon.md)) plus teardown rules ([standalone-players.md lesson 7](../../research/teardown/decompile/standalone-players.md)):
1. Measure the real frame rate and snap to 23.976/24/25/29.97/30/50/59.94 (Just Player).
2. API 30+: `Surface.setFrameRate(rate, FRAME_RATE_COMPATIBILITY_FIXED_SOURCE, CHANGE_FRAME_RATE_ONLY_IF_SEAMLESS)` by default.
3. Non-seamless switch only if the user's "Match content frame rate" preference allows it (`CHANGE_FRAME_RATE_ALWAYS`).
4. For heavy switches and resolution changes on Android TV, set `preferredDisplayModeId`, wait for `onDisplayChanged` plus about 2 s, then start playback.
5. Clips under about 5 minutes (trailers): seamless-only, never blank the screen (VLC rule).
6. API 28–29: `preferredDisplayModeId` with an exact-multiple refresh rate.
7. At the end: `setFrameRate(0)` and restore the original mode on stop, error and leaving the app (100% in lab runs).
8. Per-display-mode audio delay stored in settings.

### 6.3 Audio passthrough (`AND-061`)
Order: **IEC 61937 wrapping first; send AC-3 as E-AC-3 when only E-AC-3 is reported; decode to PCM last** (Kodi), with the path named in the stream panel ([standalone-players.md lesson 8](../../research/teardown/decompile/standalone-players.md)). TrueHD and DTS-HD MA bitstream only where the sink reports them (in practice Shield and some TVs; verify per lab device). Otherwise decode via the FFmpeg extension, or the core asks the server for E-AC-3 (`SRV-079`).

### 6.4 HDR and Dolby Vision (`AND-060`)

| Chipset | DV | P7 |
|---|---|---|
| Amlogic (S905X4, S922X, S905D3G, S905X2) | On licensed builds | FEL only in CoreELEC-style players, not stock Android |
| MediaTek (Streamer, Fire TV 4K Max, many TVs) | P5 and 8.x on licensed devices | Unclear (verify in `AND-001`) |
| Realtek (some TVs) | Vendor players do P7 FEL; stock decoders vary (verify) | |
| Tegra X1+ (Shield) | P5 and P8 | Base layer only |

Rules: the server converts P7 → P8.1 (`SRV-081`, `CORE-044`). Where DV is missing, play P8.1's HDR10 base, or ask the server to tone-map P5 (no HDR10 base) (`SRV-077`). As an on-device fallback, convert P7 → P8.1 with **libdovi (MIT)** in our own extractor step (Kodi, upstream Wholphin), **not** by forking Media3 (`setMapDV7ToHevc` is fork-only API) ([standalone-players.md lesson 6](../../research/teardown/decompile/standalone-players.md)).

### 6.5 Codecs
H.264 and HEVC Main10 everywhere at 4K; VP9 Profile 2 on Google devices; **AV1 hardware on the Streamer and newer MediaTek TVs only, not Shield or CCwGTV 4K**. dav1d software AV1 is fine to 1080p on mid devices; at 4K on sticks the core asks the server for HEVC. MPEG-2 and VC-1 are rare in hardware → `MpvEngine` or server.

### 6.6 Tunneling and subtitles
- Tunneled playback (`AND-055`) where the decoder reports it; it gives the best A/V sync on cheap sticks. Device bugs are common → quirks table.
- libass and bitmap subtitles render in our overlay for both engines (`AND-075`). Whether the overlay works during **tunneled HDR** is spike `AND-005`; fallback is to disable tunneling while styled subtitles are on, or server burn-in for that device.

### 6.7 Picture profiles
Android TV 16 lets apps pick a cinema or low-latency picture mode (TV-PI, Tier 1; API: verify). Phase 5+ spike.

### 6.8 Known model quirks (seed for `AND-064`)
| Device | Quirk to track |
|---|---|
| Shield | No AV1; DV P7 base only; best passthrough |
| CCwGTV HD | 32-bit userland; 1.5–2 GB RAM; no DV; tight memory |
| CCwGTV 4K | No AV1; check DV + HDR10+ decoder defect class (jellyfin-androidtv keeps a `hevcDoviHdr10PlusBug` blocklist) |
| Streamer | Android TV 16 update pending (verify); Atmos "without passthrough" in Cast tables |
| OEM TVs | Tunneling bugs; vendor-specific Match Content behaviour |

## 7. Parity vs golden path

| GP | Parity | Why |
|---|---|---|
| GP-1 Server ready | **Adapted** | TV cannot set up a server. NSD picker / discovery, demo server, QR to setup guide. |
| GP-2 Pair/sign in | **Full** (reference) | Device code + QR; phone approves (`AND-034`, `AND-035`). Seamless login counts toward TV Tier 2. |
| GP-3 Who's watching | **Full** (reference) | `AND-038`; Engage needs `profileId`, so profiles map cleanly. |
| GP-4 Home | **Full** (reference) | Left drawer that collapses to icons; cache-first rails (`AND-042`, `AND-043`). |
| GP-5 Find | **Full** | On-screen keyboard, in-app voice, system voice search (`AND-051`–`AND-052`, `AND-103`). |
| GP-6 Detail | **Full** (reference) | `AND-047`. |
| GP-7 Start playback | **Full** (reference) | Probe-driven DV, frame rate and passthrough; device limits explained. |
| GP-8 Watching | **Full** (reference) | Side panel tracks, stream panel, skip intro, user-initiated PiP only (TV-IE). |
| GP-9 Finish | **Full** | Up next; display restored; progress saved (`AND-071`). |
| GP-10 Continue elsewhere | **Adapted** | In-app Continue Watching is Full. Google TV home row depends on **Engage access** (allowlisted). If refused, the home row disappears after Watch Next sunsets in H2 2027 (**Reduced**). |

## 8. Surface-specific features

- **Engage / Watch Next** Continue Watching row (≤ 5 items).
- **Cast Connect receiver** so casts from phones land in our native app.
- **Screensaver** with library artwork (`AND-104`).
- **Per-format passthrough overrides** ("my receiver supports DTS-HD").
- **Picture profile** selection on Android TV 16 (later).

## 9. Performance & resource budgets

From plans/06 §5.8; cheap = CCwGTV HD, good = Shield / Streamer.

| Metric | Cheap TV | Good TV |
|---|---|---|
| Cold start to cached Home | ≤ 2.0 s | ≤ 1.2 s |
| Focus change visible | ≤ 100 ms | ≤ 60 ms |
| Rail scroll | No dropped frames at 60 fps | Same |
| Play start, LAN direct play | ≤ 2.0 s | ≤ 1.5 s |
| Play start incl. non-seamless mode switch | ≤ 4.5 s (new: 2 s settle per Google) | ≤ 4.0 s |
| Memory, browsing | ≤ 250 MB (inside the ~280 MB TV-ME low-RAM cap on 1 GB devices, verify) | ≤ 350 MB |
| Download size per ABI split | ≤ 45 MB | ≤ 45 MB |
| Display restored after stop/error | 100% of lab runs | 100% |

Baseline Profiles and Macrobenchmark in CI (`AND-111`); size budget plus 16 KB alignment check (`AND-112`, `AND-135`).

## 10. Risks & spikes

| Risk | Severity | Response |
|---|---|---|
| Engage allowlist refuses a personal-media app → no Google TV home presence after 2027 | **High** | Apply in Phase 0 (`AND-133`); keep Watch Next fallback; in-app Continue Watching is the primary path anyway. |
| `ACCESS_LOCAL_NETWORK` at API 37 blocks discovery and LAN streaming | **High** (deadline Aug 2027) | `AND-134`; NSD picker first; A6 DNS name for LAN. |
| 32-bit + 64-bit + 16 KB doubles the native build matrix and APK size | Medium | ABI splits; shared FFmpeg; CI checks (`AND-135`). |
| DV P7 and TrueHD passthrough differ by chipset | Medium | Probes, quirks table, server conversion, stream panel. |
| Tunneling + subtitle overlay conflicts | Medium | `AND-005`. |
| Low-RAM caps on HD sticks | Medium | Image tiers; memory budget in CI on CCwGTV HD. |
| NSD picker UX on TV unknown | Medium | Spike inside `AND-134` on Streamer and an OEM TV. |

## 11. Changes to existing plans

| Plan / ticket | Change | Reason |
|---|---|---|
| `AND-100` | "tvprovider Watch Next" → **Engage SDK + Watch Next fallback**; new decision "apply for Engage" | [google-amazon.md §3.4, §3.9](../../research/surfaces/google-amazon.md) |
| `AND-009` | **Decided by policy:** ship `armeabi-v7a` + `arm64-v8a`, 16 KB aligned | TV-G6, 1 Aug 2026 |
| `AND-097` | Decided: **build Cast Connect** (Google expects it, TV-CT) | [google-amazon.md §3.7](../../research/surfaces/google-amazon.md) |
| `AND-072` | TV PiP is **user-initiated only** (TV-IE); phones keep auto-enter | [google-amazon.md §3.6](../../research/surfaces/google-amazon.md) |
| `AND-120` | Replace "TV quality guidelines review" with named tiers; target Tier 2 + TV-FR/AO/AX | same §3.7 |
| `AND-059`, plans/06 §6.3 | Seamless-only by default; `CHANGE_FRAME_RATE_ALWAYS` only with the user preference; `preferredDisplayModeId` + `onDisplayChanged` + 2 s for heavy switches (plans/06 wording implied ALWAYS is seamless) | Google frame-rate guide |
| plans/06 §6.3 probe | `getHdrCapabilities()` → `Display.getMode().getSupportedHdrTypes()` on API 34+; add audio-sink direct profiles | Deprecation; teardown lesson 1 |
| `AND-008`, program plan "Android 8+ (TV)" | TV `minSdk` 26 → **28** (verify share) | Matches Fire OS 7; simpler code |
| `AND-033`, `CORE-025` | Discovery through the Android adapter; `ACCESS_LOCAL_NETWORK` + NSD picker | API 37 rule |
| plans/06 §6.3 DV | On-device P7 fallback via libdovi in our extractor, not a Media3 fork | [standalone-players.md lesson 6](../../research/teardown/decompile/standalone-players.md) |

## 12. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-133 | Apply for Engage SDK access and record the outcome | decision | P0 | 0 | S | AND-006 | GP-10 | Application sent to Google; written outcome and fallback plan recorded. |
| AND-100 | Publish Continue Watching via Engage with Watch Next fallback | feature | P0 | 2 | M | AND-133, AND-090 | J4, GP-10 | Up to 5 items per profile appear on Google TV home and deep-link into playback; Watch Next used where Engage is unavailable. |
| AND-134 | Local-network permission (API 37): NSD picker first, runtime permission on demand | feature | P0 | 2 | M | AND-033, CORE-122 | J3, GP-1, A6 | At target API 37, servers are found via the picker without the permission; automatic discovery asks with an explanation; denial shows a recovery screen; works on TV and phone. |
| AND-135 | CI check: 32/64-bit ABIs and 16 KB alignment for every native library | infra | P0 | 1 | S | AND-016, AND-112 | — | Build fails if any `.so` lacks either ABI or is not 16 KB aligned. |
| AND-137 | Cast Connect receiver in the TV app | feature | P1 | 3 | M | AND-096 | J13 | A cast from our phone app launches the TV app at the right position; Web Receiver used when the TV app is absent. |
| AND-136 | Audio sink probe via getDirectProfilesForAttributes with pre-33 fallback | feature | P0 | 2 | S | AND-058 | D3 | Probe lists sink encodings on API 33+ and via HDMI broadcast below; re-probes on route change; result in diagnostics. |
| AND-138 | Spike: on-device DV P7 → P8.1 via libdovi in our extractor | spike | P2 | 3 | M | AND-060, CORE-044 | D2 | P7 MEL file plays as DV P8.1 on Shield and Streamer without server conversion; written pass/fail. |
| AND-139 | Spike: picture-profile API on Android TV 16 | spike | P3 | 5 | S | AND-059 | D5 | Written result on Streamer once updated: API, devices, value. |
| AND-140 | Add Realtek-based TV and HDR10+-only TV to the lab | infra | P1 | 1 | S | AND-116 | — | Both devices in the nightly playback run. |

## 13. Phase/milestone placement

| Phase | Android TV milestone |
|---|---|
| 0 | `AND-001`–`AND-005` spikes; `AND-008`/`AND-009` closed; Engage application (`AND-133`); org Play account; lab bought. |
| 1 | Gradle project with both ABIs and 16 KB check; TV skeleton signs in to alpha server. |
| 2 | **Play closed-track beta:** golden path GP-1…GP-10, Media3 + output service, probes (decoder, display, sink), stream panel, subtitles, Engage/Watch Next, local-network permission ready for API 37. |
| 3 | `MpvEngine` everywhere; Cast Connect; libdovi spike. |
| 5 | **1.0** with Tier 2 "TV Optimized" approved; TalkBack audit; budgets green. |
