# Plan: Android apps (phone, tablet, Android TV, Google TV, Fire TV on Fire OS)

_Status: plan for review. Nothing is built. Backlog: [backlog/android.md](../backlog/android.md) (prefix `AND`)._
_Inputs: [program plan](00-program-plan.md), [tech-stack evaluation](../docs/tech-stack-evaluation.md) §1–3 and §7, [design-system evaluation](../design-system/evaluation.md) §6 and §8, [mobile/TV teardown](../research/teardown/mobile-tv.md), [journeys](../docs/02-user-journeys.md), [experience deltas](../docs/03-experience-deltas.md)._

## 1. The answer first

We build **one Kotlin codebase** with **Jetpack Compose** for phones and tablets and **Compose for TV** for the big screen.
It ships as two packages from one repository: a **mobile app** and a **TV app**.
About **65–70% of the code is shared** between them: the core bridge, data, playback and view models. Screens differ.

Playback runs on **Media3/ExoPlayer**, Google's media library. It gives hardware decoding, tunneled playback (video goes straight from the decoder to the display for the best A/V sync), Dolby Vision on licensed devices, audio passthrough and frame-rate matching.
**libmpv** (the mpv library, LGPL build) is the automatic fallback for files Media3 can't handle well. The app picks the engine per file from a capability probe. The user never has to choose.

All business logic lives in the **shared Rust core**, called from Kotlin through **UniFFI** (a tool that generates Kotlin bindings for Rust code).

### Which Fire TV devices this covers

**This plan covers Fire TV devices running Fire OS (Android-based) only.**
Amazon's newer Fire TV devices run **Vega OS** (launched 2025). Vega accepts only React Native or web apps, so an Android app cannot run there.
Vega is covered by the **TV-web package** of the Solid web app in Phase 5 (see the [program plan](00-program-plan.md) and [plans/03-web-and-tv-web.md](03-web-and-tv-web.md)).
We still use Amazon's Fire OS port of Media3 and follow Amazon's Dolby guidance for Fire OS devices.

## 2. Goals and non-goals

### Goals
- The best playback on Android TV, Google TV and Fire OS: direct play nearly everything, Dolby Vision where the device is licensed, HDR10/HDR10+/HLG, passthrough of TrueHD/Atmos and DTS-HD on capable devices (Shield, many TVs and receivers), automatic frame-rate matching.
- A TV app that is fast on cheap sticks, not just on Nvidia Shield. Focus behaves perfectly.
- Phone and tablet apps with reliable downloads, background audio, Picture in Picture, Chromecast and Android Auto (music mode).
- One TV focus system, built and tested as part of the design system.
- Works at home with no internet and no cloud account.
- A "libre" build without Google Play Services (for F-Droid-minded users), alongside the standard build.

### Non-goals (for v1)
- Fire TV devices on Vega OS (covered by the TV-web package).
- Live TV and DVR (Phase 7).
- Wear OS, Android Automotive OS (built-in car systems). Android Auto (phone projection) for music is in scope.
- Watch together (Phase 6, `AND-E19`).
- In-app purchases. Planned for (Play Billing and Amazon IAP abstraction) but not built until the business model is decided.

## 3. Journeys and deltas covered

| Journey | TV (Android TV / Google TV / Fire OS) | Phone / tablet | Notes |
|---|---|---|---|
| J3 Pair a device | ● | ● | Device code + QR on TV; phone approves. |
| J4 Browse and play | ● | ● | Core loop. |
| J5 Enthusiast playback | ● | ○ | Full stream panel on TV; simpler on phone. |
| J6 Accept an invite | ○ | ● | App Links open invites. |
| J7 Download and sync | — | ● | Not on TV. |
| J8 Music | ● | ● | Music mode; Android Auto on phone. |
| J9 Audio and subtitles | ● | ● | libass rendering on both engines. |
| J10 Child profile | ● | ● | |
| J12 Report a problem | ● | ● | Diagnostics bundle. |
| J13 Hand-off and casting | ● | ● | Our own hand-off plus Chromecast. |
| J14 Search incl. voice | ● | ● | Google Assistant / Alexa voice entry on TV. |

● full · ○ partial · — not applicable.

Deltas: **D1, D2, D3, D4, D5, D6, D7, D8, D10, D12, D15, D16, D17.**

## 4. Lessons from the teardown

| Lesson | Source | What we do |
|---|---|---|
| Jellyfin's Android TV app spent ~5 years half-migrated: Leanback + Compose, old + new playback side by side. Focus differs between screen types; refresh-rate switching still lives in legacy Java and crashes. | [Teardown §2.4](../research/teardown/mobile-tv.md) | Pure Compose for TV from day one. No Leanback. Frame rate, HDR and audio route live in one **output service** (§6.4). |
| Jellyfin ATV builds its device profile at runtime from `MediaCodec` queries and lets users override. | Teardown §2.4 | Same approach: runtime capability probe sent to the core and server. |
| Wholphin (2025, Compose for TV, Media3 + MPV + dav1d + libass, own `RefreshRateService`) shipped 67 releases in a year on a clean stack. | Teardown §2.12 | Proof that our chosen stack works for a small team. |
| Jellyfin's phone app is a WebView: scroll jank, no offline browsing, UI breaks when server and app versions differ. Emby's is the same. | Teardown §2.3, §2.13 | Fully native Compose UI; offline browsing from the local database. |
| Streamyfin's APK is 208 MB (two FFmpeg copies, ML Kit, Firebase, CameraX). | Teardown §2.8 | One shared FFmpeg build for both engines; ABI splits; no ML Kit for QR (use a small decoder or the camera intent); size budget in CI. |
| Findroid only switches refresh rate in its mpv path. Behaviour differs by engine. | Teardown §2.9 | Output service is engine-independent. |
| ExoPlayer's ASS styling is weak. | Teardown §2.9, §5.11 | libass renders styled subtitles for both engines. |
| The same file direct-plays on Shield and transcodes on a cheap stick. | Teardown §2.4 | Stream panel explains the device limit; server picks the lightest fix (audio-only transcode, remux). |
| Jellyfin offers "libre" and "proprietary" flavours (Cast needs Google Play Services). | Teardown §2.3 | Two flavours: `standard` (Play Services, Cast) and `libre` (no Play Services). |
| Android Auto, TV home channels, voice search and casting all want "tree + search + now playing". | Teardown §4.5, §5.12 | One core **media-browse API** behind a Media3 `MediaLibraryService`. |
| Downloads done well are packages with offline progress sync (Findroid, Streamyfin). | Teardown §4.1 | Download packages: video, chosen audio, subtitles, trickplay, markers, artwork. |

## 5. Design plan

### 5.1 Information architecture

Same mental model as every other app: **Home · Libraries · Search · (Music) · Profile/Settings**.

| Form factor | Navigation pattern | Why |
|---|---|---|
| **TV** | A **navigation drawer on the left that collapses to icons** (Compose for TV `NavigationDrawer`), listing Home, Search, the user's pinned libraries, Music, Settings. Pressing Left from any row edge opens it. | Libraries one press away (D6). Matches Google TV and the pre-2026 Plex layout users asked to get back. |
| **Phone** | Bottom navigation bar: Home, Libraries, Search, Downloads, Music (when on). | Material convention, thumb reach. |
| **Tablet / foldable / ChromeOS** | Navigation rail on the left; list-detail layouts on wide screens (Material 3 adaptive). | Uses width; adapts to window size classes. |

Home is rails: Continue Watching, Next Up, Recently Added per library, Collections, user-pinned rails. Users hide, pin and reorder rails (synced per profile).

### 5.2 Key screens and states

Every screen is designed in **loading (skeleton), cached, empty, error, offline and child-profile** states.

| Screen | TV | Phone / tablet |
|---|---|---|
| Profile picker | Large avatars, last profile remembered, PIN with D-pad number pad | Same, compact |
| Home | Hero billboard + rails; feeds TV home-screen channels | Hero + rails, pull to refresh |
| Library | Grid with sort/filter, jump-to-letter | Grid/list toggle, filter sheet |
| Details | Backdrop, title logo, Play/Resume, Restart, Versions, Trailer, Mark watched, episodes, cast, related | Same, vertical scroll; two-pane on tablets |
| Player | §5.3 | §5.3 |
| Search | On-screen keyboard + voice (Google Assistant, Alexa on Fire OS) | Search bar with recent searches |
| Downloads | — | Items, queue, storage meter, rules |
| Music | Albums, artists, playlists, now playing | Plus mini-player, Android Auto |
| Settings | Playback (quality, frame-rate match, passthrough per format), subtitle style, profiles | Plus downloads and mobile data |
| Pairing | Device code + QR; LAN server list | QR scan to approve; sign-in |
| Diagnostics | "Report a problem" from player menu | Same, plus share sheet |

### 5.3 Player experience

Shared rules: quiet by default (controls hide after 4 s on TV, 3 s on touch); every quality change visible with a reason; skip intro/credits and up next from server markers.

| Element | TV | Phone / tablet |
|---|---|---|
| Transport | Centre = play/pause; Left/Right = skip 10 s (hold to scrub with trickplay, accelerating); Up = info/tracks panel; Down = chapters/episodes; media keys honoured | Tap to show; double-tap sides to skip; drag scrubber; brightness/volume swipes (optional setting) |
| Tracks | Side panel: Audio, Subtitles, Quality, Speed, Stream | Bottom sheet |
| Stream panel | Codec, resolution, HDR/DV profile, frame rate and display mode, audio format and output path (passthrough or decoded), engine, play method and reason | Simplified, expandable |
| PiP | Android TV PiP where the device supports it | Auto PiP on Home gesture |
| Subtitle style | Android caption settings unless the file is styled ASS | Same |

### 5.4 TV focus model

- Built on **Compose for TV** focus (`focusRestorer`, `focusGroup`, `FocusRequester`), wrapped in a design-system **focus contract** with tests (teardown lesson §3.1).
- **Focus memory:** each rail restores its last item; Home restores the last rail; returning from the player lands on the item just played.
- **Edges:** Left from the first item opens the drawer; Right at the end of a rail stops (no wrap); Up from the top rail goes to the hero.
- **Back:** goes up one level; on Home, first scrolls to top, then a second press exits (with a no-surprise toast on Fire OS where Back normally exits).
- **Focus look:** scale ~1.08 + glow + lift; never colour alone. Selected ≠ focused.
- **Budget:** focus change visible ≤ 100 ms on a Chromecast with Google TV (HD) — our "cheap device" reference.
- **Automated focus tests:** a test harness drives D-pad events through every screen and asserts the focused node (`AND-114`).

### 5.5 Mobile specifics

- **Downloads:** per item or by rule ("next 3 unwatched, keep updated"); quality picker with size estimates; Wi-Fi only by default; runs as a foreground service with notification (Android 14+ data-sync type) and resumes after reboot; clear states and reasons.
- **Mini-player** above the bottom bar for music and audio.
- **Picture in Picture:** automatic on Home gesture during video (`setAutoEnterEnabled`).
- **Chromecast:** Google Cast SDK in the `standard` flavour; receiver app built by the web team.
- **Android Auto (music mode):** Media3 `MediaLibraryService` exposes the media-browse tree: Recently played, Playlists, Albums, Artists, Downloads; voice search.
- **Background audio:** Media3 `MediaSessionService` with notification and lock-screen controls.
- **Widgets:** Continue Watching (Glance) — Should, not Must.
- **Large screens:** tablet, foldable and ChromeOS layouts tested at each window size class.

### 5.6 Accessibility

- **TalkBack on phone and TV.** Every focusable node has a content description and state. Rails announce "Continue Watching, item 3 of 12".
- Font scale up to 200% (Android 14+ nonlinear scaling); layouts hold without hiding key actions.
- High-contrast text, remove animations (system setting) → reduced-motion tokens.
- Captions follow `CaptioningManager` style unless the user overrides.
- Switch Access and external keyboard navigation on tablets/ChromeOS.
- Release script: TalkBack pass on phone and on TV (`AND-110`).

### 5.7 Motion

- Generated Kotlin motion tokens. Focus grow/lift (150–200 ms spring), shared-element poster → details (Compose shared transitions), hero crossfade, player chrome fade.
- On TV, animate only scale, translation and alpha. No blur or large re-layouts during focus moves.
- Reduced-motion variant for every animation.

### 5.8 Performance budgets

"Cheap TV" = Chromecast with Google TV (HD) / Fire TV Stick (3rd gen, Fire OS). "Good TV" = Shield Pro / Google TV Streamer. "Phone" = Pixel 7a; "low phone" = a 4 GB RAM Android Go-class device.

| Metric | Cheap TV | Good TV | Phone | Low phone |
|---|---|---|---|---|
| Cold start to cached Home | ≤ 2.0 s | ≤ 1.2 s | ≤ 1.0 s | ≤ 2.0 s |
| Focus change visible | ≤ 100 ms | ≤ 60 ms | n/a | n/a |
| Rail scroll | No dropped frames at 60 fps | Same | 60/120 fps | 60 fps |
| Play start, LAN direct play | ≤ 2.0 s | ≤ 1.5 s | ≤ 1.5 s | ≤ 2.0 s |
| Memory, browsing | ≤ 250 MB | ≤ 350 MB | ≤ 250 MB | ≤ 180 MB |
| Download size (per-ABI APK / AAB split) | ≤ 45 MB | ≤ 45 MB | ≤ 45 MB | ≤ 45 MB |

Baseline Profiles and Macrobenchmark tests run in CI; failures block merges (`AND-111`).

## 6. Engineering plan

### 6.1 Module structure (Gradle)

| Module | Contains | Used by |
|---|---|---|
| `core-bridge` | UniFFI-generated Kotlin bindings to the Rust core (`.so` per ABI), coroutine/Flow adapters | All |
| `designsystem` | Generated Kotlin tokens, Compose components, `designsystem-tv` (Compose for TV components + focus contract) | All |
| `data` | Repositories over the core; image loading (Coil) with artwork tiers | All |
| `feature-*` | home, library, details, search, profiles, settings, downloads, music, pairing, diagnostics — view models shared; `ui-mobile` and `ui-tv` screen sets | Both apps |
| `playback-api` | `PlaybackEngine` interface, engine selector, track model | All |
| `playback-media3` | Media3 engine, FFmpeg audio extension (shared FFmpeg build), dav1d, tunneling | All |
| `playback-mpv` | libmpv engine (LGPL), same FFmpeg build | All |
| `playback-output` | **Output service:** frame-rate and display-mode switching, HDR signalling, audio route and passthrough decisions; restores display on stop/error | All |
| `playback-subtitles` | libass renderer and bitmap subtitle compositor shared by both engines | All |
| `playback-session` | Media3 `MediaLibraryService`: notifications, Android Auto, TV home channels, voice, casting bridge — fed by the core **media-browse API** | All |
| `app-mobile`, `app-tv` | Application modules, navigation graphs, manifests (TV: `LEANBACK_LAUNCHER`, `android.software.leanback` not required; touchscreen not required) | — |
| Flavours | `standard` (Play Services: Cast, Play Billing later) and `libre` (no Play Services); `amazon` store variant of `app-tv` for Fire OS (Amazon IAP later, Amazon-specific manifest bits) | — |

**Shared code estimate:** core bridge, data, playback, view models ≈ 65–70% of Kotlin code is shared between mobile and TV. Screens are separate but use the same design-system components.

### 6.2 Rust core via UniFFI

- Core built as `.so` for `arm64-v8a`, `armeabi-v7a` (many TV sticks are still 32-bit userland), `x86_64` (emulators/ChromeOS).
- Kotlin wrappers turn callbacks into `Flow`s; long calls run on `Dispatchers.IO`.
- The core owns: API client, auth tokens (stored via Android Keystore-backed encrypted storage through a callback), offline SQLite DB, sync engine, download scheduler, playback decision, subtitle metadata, media-browse API, diagnostics bundle.
- Kotlin owns: UI, engines, OS integrations, WorkManager/foreground services executing downloads.
- UniFFI is pre-1.0; versions pinned; binding tests in CI (`AND-015`). UniFFI 0.32 changed Kotlin byte buffers — check on upgrade.

### 6.3 Playback engines

| Engine | When used | Notes |
|---|---|---|
| **Media3 (primary)** | Anything the device decodes in hardware: H.264, HEVC (incl. DV on licensed devices), AV1 (hardware or dav1d), VP9; MKV/MP4/TS containers | Tunneled playback on TV when supported; `DefaultRenderersFactory` with FFmpeg audio extension for formats the device can't decode (e.g. DTS on phones); Amazon's Fire OS Media3 port where it helps. |
| **libmpv (fallback)** | Codecs or container features Media3 can't handle well (VC-1, some MPEG-2 cases, odd streams), or when the user forces it for testing | LGPL build; renders to `SurfaceView`; HDR passthrough where the device allows; shares the FFmpeg build with Media3. |

**Capability probe** (runtime, not hard-coded; teardown lesson §5.2):
- `MediaCodecList` per codec/profile/level, incl. Dolby Vision profiles and HDR types; `Display.getHdrCapabilities()` / `Display.Mode` list; `AudioManager`/`AudioCapabilities` for encoded output formats (AC3, E-AC3, E-AC3-JOC, DTS, DTS-HD, TrueHD via IEC 61937); tunneling support.
- Re-probed on HDMI hot-plug and audio-route change. Sent to the core; the same profile drives the server's direct-play/remux/transcode choice.
- Users can override per format (e.g. "my receiver supports DTS-HD") in Settings → Playback.

**Frame-rate and dynamic-range matching** (in `playback-output`):
- Android 11+: `Surface.setFrameRate(rate, FIXED_SOURCE, CHANGE_FRAME_RATE_ALWAYS)` for seamless switches.
- Older devices and resolution changes: `preferredDisplayModeId` on the window, then wait for the mode change before starting playback.
- Settings: Off / Seamless only / Always. Display mode restored on stop, error, or leaving the app.

**Audio passthrough:** Media3 `AudioSink` encoded output when the sink reports support; otherwise decode via platform or FFmpeg extension to PCM, or ask the server for E-AC-3 / AAC. Stream panel shows which path ran.

**Dolby Vision:** native DV on licensed devices (Shield, Google TV Streamer, many Fire OS 4K devices, TVs); on others, play the HDR10 base layer of profile 8.1 or ask the server for HDR10/SDR tone-mapped output. Profile 7 is converted to 8.1 by the server.

**Subtitles:** `playback-subtitles` renders ASS via libass and bitmap formats (PGS, VobSub, DVB) for both engines; text styles from `CaptioningManager`. No server burn-in needed except where a device can't overlay during tunneled HDR playback (verify per device in the lab).

### 6.4 Downloads and offline

- The core decides what to download and at which quality (rules, storage budget, transcode-for-download requests).
- Kotlin executes with WorkManager + a foreground data-sync service; resumable HTTP range requests; survives reboot.
- Packages stored in app-specific storage (optionally SD card); offline DB holds metadata; offline playback via either engine.
- Offline watch progress goes to the core's event log and syncs later (A5).

### 6.5 Casting, hand-off, remote control

- **Chromecast:** Cast SDK (standard flavour). The phone sends server URLs and a receiver-device profile; the web team builds the receiver.
- **Our hand-off:** "Play on…" via server WebSocket session commands; phone becomes a remote.
- **Cast *to* our TV app:** our TV app registers as a Cast receiver only if Google allows custom receivers on Google TV for this use; otherwise hand-off covers it (`AND-097` decision).

### 6.6 OS integrations

| Integration | Where | Ticket |
|---|---|---|
| TV home-screen channels and Watch Next (`tvprovider`) | Android TV / Google TV | `AND-100` |
| Fire OS content recommendations / "Recents" row | Fire OS | `AND-102` |
| Voice search (Google Assistant, Alexa on Fire OS) | TV | `AND-103` |
| Screensaver (DreamService) with library artwork | TV | `AND-104` |
| Android Auto media browsing | Phone | `AND-094` |
| App Links (invites, pairing, item links) | All | `AND-101` |
| Glance widget (Continue Watching) | Phone/tablet | `AND-105` |
| Media notifications and lock screen | All | `AND-093` |

### 6.7 Store distribution and identity (signing later, planned now)

- **Application IDs (placeholders):** `com.<brand>.player` (mobile), `com.<brand>.player.tv` (TV). One Play Console app with separate form-factor tracks is also possible — decision `AND-010`.
- **Stores:** Google Play (phone, tablet, TV), Amazon Appstore (Fire OS TV and Fire tablets), F-Droid or our own repo for the `libre` flavour (decision `AND-011`; F-Droid needs fully open-source code, which depends on the business-model decision).
- **Keys:** Play App Signing with an upload key per app; a separate key for Amazon; a separate key for libre builds. Keys held in a hardware-backed secret store, never in the repo (`AND-012`).
- **Android TV requirements:** banner, `LEANBACK_LAUNCHER`, no touchscreen requirement, D-pad complete, TV quality guidelines review before submission.
- **LGPL compliance:** libmpv and FFmpeg as shared `.so` files; relinking materials published; in-app licence screen.
- **Play policy:** declare foreground-service types (media playback, data sync); no "all files access" unless local-file mode is approved.

### 6.8 Security and privacy

- Tokens in Keystore-backed storage; per-device revocable tokens (R7).
- No analytics SDKs; crash reports opt-in only, to the user's server or our endpoint (A12). No Firebase in either flavour.
- Network security config: our TLS for remote; trust-on-first-use pinning for local self-signed servers.

## 7. Phase 0 spikes (pass/fail)

| Spike | Pass criteria | Fail → |
|---|---|---|
| **S-AND-1** Media3 test matrix on Shield Pro, Google TV Streamer, Chromecast with Google TV (HD), Fire TV Stick 4K Max (Fire OS) (`AND-001`) | DV 5 and 8.1 show DV where licensed; tunneling works; TrueHD/DTS-HD passthrough on Shield to the lab receiver; frame-rate switch seamless on Android 12+ devices; results table per device | Narrow "certified device" list; lean on server for the rest |
| **S-AND-2** libmpv LGPL fallback on the same devices (`AND-002`) | VC-1, MPEG-2 and styled ASS play; HDR10 output on Shield; shared FFmpeg build with Media3 works | Server transcodes those formats |
| **S-AND-3** UniFFI core in a Compose app (mobile + TV) (`AND-003`) | Flow-based callbacks; adds ≤ 8 MB per ABI; works on armeabi-v7a | Thin Kotlin API client; Rust for decisions only |
| **S-AND-4** Compose for TV performance on the cheap reference device (`AND-004`) | Home with 8 rails × 40 posters: focus ≤ 100 ms, no dropped frames | Simplify motion; reduce rail density; reconsider image tiers |
| **S-AND-5** libass overlay over Media3 in tunneled HDR mode (`AND-005`) | Subtitles visible and synced in tunneled HDR on Shield and Google TV Streamer | Disable tunneling when styled subs are on, or server burn-in for that device |

## 8. Testing

- **Unit:** view models with a fake core; core tested in Rust.
- **Screenshot tests:** Compose components and screens (phone, tablet, TV; font scales; focus states).
- **UI tests:** Compose UI tests and a D-pad focus harness for every TV screen.
- **Macrobenchmark + Baseline Profiles:** start-up, scroll and focus on lab devices.
- **Playback automation:** nightly reference-library runs on lab devices, recording engine, play method, display mode, passthrough path, dropped frames, A/V drift.
- **Device lab (Android):** Nvidia Shield Pro, Google TV Streamer, Chromecast with Google TV (4K and HD), Fire TV Stick 4K Max and Fire TV Stick 3rd gen (Fire OS), a Sony or TCL Google TV set, Pixel 7a, Samsung Galaxy S-series, a 4 GB budget phone, a Galaxy Tab, a foldable, a Chromebook; Atmos/DTS:X receiver.
- **Accessibility:** TalkBack script on phone and TV every release.
- **Betas:** Play internal/closed tracks; Amazon Live App Testing.

## 9. Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Device fragmentation: the same file behaves differently on each SoC | Support load, bad reviews | Runtime probing; certified-device list; stream panel explains; device-specific quirks table in the core |
| Fire TV moves fully to Vega OS | Android TV app reaches fewer new Fire TV buyers | Vega covered by TV-web package; Fire OS install base remains large for years |
| Tunneled playback + subtitle overlays conflict | Missing subtitles in HDR | Spike S-AND-5; per-device fallback |
| APK size grows with two engines | Install friction on TV sticks with little storage | Shared FFmpeg, ABI splits, size budget in CI |
| UniFFI breaking changes | Build breaks | Pin versions; binding tests |
| Play policy changes on foreground services | Downloads break | Follow Android 14+ service types; WorkManager-first design |

## 10. Milestones

| Phase | Android milestone |
|---|---|
| 0 | Spikes S-AND-1…5 with pass/fail; device lab; app ID and key plan; TV IA design |
| 1 | Gradle project, core bridge, design-system tokens; TV + mobile skeletons sign in to alpha server (internal) |
| 2 | **TV beta** (Play closed track + Amazon Live App Testing): pairing, home, library, details, search, Media3 engine, output service, stream panel, subtitles, home channels |
| 3 | **Phone/tablet beta:** downloads, PiP, Cast, mini-player, music mode, Android Auto; mpv fallback on all form factors |
| 5 | **1.0** on Google Play and Amazon Appstore (Fire OS); `libre` build published; accessibility audit passed; budgets green |
| 6 | Watch together, standalone music app (shares modules), widgets polish |
