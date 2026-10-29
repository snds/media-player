# Surface plan: Tier 3 platforms (later, business case needed)

_Status: engineering plan, documents only. Nothing is built. Written 2026-10-29._
_Each section uses the surface template headings in condensed form and ends with a **business case trigger**: the evidence that would promote the platform to Tier 2. Until a trigger fires, the only work is the zero-cost items listed._
_Contract: [core/05-surface-adapter-contract.md](../core/05-surface-adapter-contract.md). Research: [smart-tv.md §3–7](../../research/surfaces/smart-tv.md), [desktop-console-web-server.md §2, §4–5](../../research/surfaces/desktop-console-web-server.md), [apple.md §5](../../research/surfaces/apple.md), [context-of-use.md](../../research/surfaces/context-of-use.md). Program: [plans/00 §2 "Later"](../../plans/00-program-plan.md), Phase 7._

## Summary

| Platform | Code reuse | Gate | Cheapest next step | Trigger in one line |
|---|---|---|---|---|
| Roku | **None** (BrightScript) | Certification rules | Check on-device-auth rule | US demand + a funded second team |
| Xbox | UI tokens/components only (UWP app) | 1 GB memory cap | Spike Solid TV UI + 4K HDR on Series S | HTPC demand + spike passes |
| VIDAA | TV-web build | Partner contract, 2–6 months | Enquiry after brand decision | EU growth + entity exists |
| Titan OS | TV-web build (hosted) | Business terms | Hosted build + DevView test | After webOS/Tizen 1.0; EU demand |
| Vizio OS | TV-web build (hosted) | Partner-only, US | None (Cast covers it) | Walmart opens a self-serve path |
| Xumo / Entertainment OS | TV-web on WPE WebKit, or Lightning | Partner-only | None | Lightning renderer exists + partner interest |
| visionOS | iPad app for free; native later | None technical | "Designed for iPad" on day one | Vision Pro installed base + iPad app usage |
| PlayStation 5 | None | Partner program, dev kit | None | A company with traction and Sony interest |
| SteamOS game mode | Linux Flatpak | None | Game-mode profile (Linux plan) | Steam Machine usage share |

Not listed: **Nintendo Switch 2** (n/a; no media-app program) and **Meta Quest** (Android app as a 2D panel; covered by the Android plan as an optional build, [desktop-console-web-server.md §6–7](../../research/surfaces/desktop-console-web-server.md)).

---

## 1. Roku (`roku`)

1. **Intent.** Reach the **#1 US streaming platform** with the same golden path; ~6.4% of smart TVs worldwide, < 5% in Europe ([smart-tv.md §3.1](../../research/surfaces/smart-tv.md)).
2. **Targets.** Roku OS 15.x. Every app must run on all current-OS devices: low end 512 MB RAM, 720p UI, no HDR; mid 1 GB with HDR10/10+/HLG (DV on Streaming Stick 4K); high Roku Ultra 2 GB with DV, HDR10+, Atmos.
3. **Store.** Free developer account. **Package ≤ 4 MB.** Speed rules: home < 15 s, screen change < 3 s, key response < 250 ms, playback start < 8 s. Deep linking for all media required; "Direct to Play" voice required. **On-device sign-in only** (no "go to a website") — our device-code pairing may conflict (**verify, high impact**). Beta channels expire after 120 days. Certification criteria updated 2026-10-05; no grandfathering. Roku Pay only, and no steering to outside payment ([smart-tv.md §3.7](../../research/surfaces/smart-tv.md)). Needs the demo server ([server-targets.md §3.2](server-targets.md)).
4. **Tech & core.** **BrightScript + SceneGraph only.** No web view, JS, WASM or native code; embedded browsers banned. **The Rust core cannot run.** All logic lives on the server (decision already does) or is rewritten in BrightScript. Tokens via SceneGraph output ([DS-153](../../backlog/design-system.md)).
5. **Adapter notes.** `PlayerEngine` = `Video` node; `DisplayCaps`/`AudioOutputCaps` = `roDeviceInfo` `CanDecodeVideo/Audio` + display HDR queries; `InputModel` = simple remote + mandatory voice; `A11yBridge` = Audio Guide reads SceneGraph labels (verify hooks); `NetworkAccess` = LAN HTTP fine, ECP/SSDP at OS level; no proxy/relay role allowed.
6. **Playback.** MKV/MP4 with HEVC ≤ 4K, H.264 ≤ 1080p, AV1 DASH only; HDR10, HLG, DV P5 (P8 not listed, verify); **DTS passthrough only**; no TrueHD; always include an AAC stereo fallback. Subtitles WebVTT, TTML, SRT, 608/708 — **no ASS, no PGS** → server burn-in.
7. **Parity.** GP-2 at risk (auth rule); GP-7 Reduced (no DV P8 verify, no TrueHD); GP-8 Reduced (no ASS/PGS); everything else Adapted via a separate UI.
8. **Specific.** Caption menu must offer On / Off / On replay / On mute; instant replay 10–25 s; trick-play thumbnails and 30-day bookmarks for VOD > 15 min.
9. **Budgets.** Roku's own speed rules above, on Streaming Stick+ class devices; 512 MB devices.
10. **Risks.** Whole new codebase (High cost); auth rule (High, verify); 4 MB package (Medium).
11. **Changes.** None now; keep Phase 7 and [DS-153](../../backlog/design-system.md).
12. **Tickets.** `TVW-114` (auth-rule check).
13. **Phase.** 7.
- **Business case trigger:** US users are ≥ 30% of active households (opt-in counts or download data) **and** ≥ 15% of support requests or forum asks name Roku **and** the on-device-auth check (`TVW-114`) says our pairing is allowed **and** funding exists for a dedicated BrightScript team for 6+ months (proposal thresholds).

## 2. Xbox Series X|S / One (`xbox`)

1. **Intent.** Many households already have an Xbox under the TV; HTPC-class playback on a console.
2. **Targets.** Current Xbox OS, **x64 only**. Series X|S primary; One weaker (no AV1, limited HDR on base One).
3. **Store.** Partner Center (free for individuals since 2025); same ingestion as Windows plus extra Xbox review. **Dev Mode** on any retail console via the Dev Mode app (limited activations). No test track (Kodi ships release candidates straight to the store). Demo server needed.
4. **Tech & core.** **UWP only** for non-game apps (C++/WinRT, C#/XAML, or packaged web). **Tauri/WinUI 3/Win32 don't run** (verify WinAppSDK). So **a separate app**, not a desktop port. Core as a DLL behind a C ABI (UWP Rust targets are tier 3, verify). Player: `Windows.Media.Playback.MediaPlayer` + FFmpeg demux ("FFmpegInteropX" pattern) is safer than libmpv on UWP (unproven) ([desktop-console-web-server.md §4.2](../../research/surfaces/desktop-console-web-server.md)). UI: XAML with our tokens, or our Solid TV build in WebView2-for-UWP (verify availability).
5. **Adapter notes.** `DisplayCaps` + mode switching via `HdmiDisplayInformation` (HDR10 + refresh, as Kodi does, verify details); `MediaSession` via SMTC; `BackgroundWork` = `backgroundMediaPlayback`, 128 MB, audio only; `NetworkAccess` needs `privateNetworkClientServer`; `A11yBridge` = Narrator over UIA.
6. **Playback.** H.264, HEVC 10-bit, VP9, AV1 on Series (verify). **HDR10 proven by Kodi; DV for third-party apps unconfirmed; no DV P7.** Atmos needs Dolby Access; HD-audio passthrough seen via MediaPlayer with bitstream on (TrueHD/DTS-HD for third parties verify). Subtitles: our renderer.
7. **Parity.** GP-7 unknown until DV/passthrough are proven; marketing must not promise parity before then.
8. **Specific.** Y = search shortcut with a visible search entry too; controller-first input.
9. **Budgets.** **1 GB foreground memory** for apps (games get 5 GB); 2–4 core share; 45% GPU share.
10. **Risks.** 1 GB cap (High); separate codebase (High cost); UWP in maintenance mode (Medium).
11. **Changes.** None; Phase 7 stays.
12. **Tickets.** `DSK-096` (spike).
13. **Phase.** 7.
- **Business case trigger:** HTPC-mode users on Windows are ≥ 10% of desktop installs **and** `DSK-096` shows Solid TV UI + 4K HDR10 playback within 1 GB on a Series S **and** DV or HD-audio passthrough is proven for third-party UWP apps (else launch as HDR10-only Tier 2 with that stated).

## 3. VIDAA — Hisense / Toshiba (`vidaa`)

1. **Intent.** Reach a fast-growing European budget TV base (~14% of EU shipments in 2025, forecast to pass webOS in Europe) ([smart-tv.md §4](../../research/surfaces/smart-tv.md)).
2. **Targets.** VIDAA U5–U9 / VIDAA OS 9 (verify); engine version unknown (verify); many low-power sets.
3. **Store.** **Partner-only.** Apply as a content partner → Partner Portal → testing and review; **2–6 months** from start. No public developer mode (VIDAA OS 9 appears to block the debug sideload). Plex has an app in limited regions; no official Jellyfin/Emby.
4. **Tech & core.** HTML5; **hosted app (URL) recommended** → we'd host the TV build on our CDN, not load it from the user's server. Core via WASM.
5. **Adapter notes.** MSE `isTypeSupported` only (verify); per-model table needed; normal web networking limits.
6. **Playback.** HEVC, VP9, AV1 on recent chips; HDR10, HLG, HDR10+, DV on many models (verify per model). WebVTT universal; ASS/PGS burn-in on low-end sets.
7. **Parity.** As Tizen/webOS if the engine is Chromium ≥ 76.
8.–10. Hosted-URL model means our CDN is a dependency (Medium); partner gate (High); unknown engine (Medium).
11. **Changes.** None.
12. **Tickets.** `TVW-115`.
13. **Phase.** 6 business development, after [PGM-002](../../backlog/program.md).
- **Business case trigger:** legal entity and brand exist **and** EU households are ≥ 25% of users **and** VIDAA confirms a Chromium ≥ 76 engine on current sets.

## 4. Titan OS — Philips, JVC, Sharp (`titan-os`)

1. **Intent.** The **cheapest extra TV-web shell**: good docs, short QA, ~5% of EU shipments ([smart-tv.md §6](../../research/surfaces/smart-tv.md)).
2. **Targets.** Chrome 84 (2020–2022 Philips), Chrome 112 (2023–2024), Chromium 122 (2025–2027).
3. **Store.** Partner Portal → test URL + test credentials → intake test (playback and keys) → QA on production URL; **2–4 weeks**; release needs terms with Titan OS Business Development. **DevView** app on retail TVs tests our URL before submission. Demo server for the test credentials.
4. **Tech & core.** Hosted HTML5 at a URL; optional Titan SDK. Same Solid TV build, hosted on our CDN; core via WASM.
5. **Adapter notes.** Key handling checked at intake; voice/launcher via Titan SDK (verify); per-model table from Titan's docs.
6. **Playback.** DASH, HLS, MSE; AAC, E-AC-3, Opus; Atmos on mid/high. HDR10 and HLG everywhere; **HDR10+ and DV only on some models** (e.g. DV on NT676, MT9620; not NT690/MT9676 2025). DTS not listed. WebVTT universal.
7. **Parity.** Close to webOS/Tizen; GP-7 per model.
8.–10. Business terms gate (Medium); hosted model (Medium); small market (Low).
11. **Changes.** Research suggests a Phase 6 ticket; we agree but keep it Tier 3 until the trigger.
12. **Tickets.** `TVW-116`.
13. **Phase.** 6.
- **Business case trigger:** webOS and Tizen 1.0 have shipped **and** EU users are ≥ 20% **and** Titan BD terms allow a free app with no revenue share.

## 5. Vizio OS, formerly SmartCast (`vizio`)

1. **Intent.** US Vizio and Walmart onn TVs. Walmart owns Vizio; new sets need a Walmart account for smart features ([smart-tv.md §5](../../research/surfaces/smart-tv.md)).
2. **Targets.** Engine unknown (verify).
3. **Store.** **Partner-only** through Vizio's content-partner team; pre-production and production URLs.
4. **Tech & core.** Hosted HTML5/JS in Chromium + Vizio's JS library for remote keys.
5.–6. DV and HDR10 on most sets, HDR10+ on some (verify).
7. **Parity.** **Every Vizio TV has Chromecast built-in**, so our Android/iOS Cast sender and custom receiver (`cast-receiver` surface) already reach Vizio users. That is GP-7/GP-8 "Adapted" today with zero Vizio work.
8.–10. Partner gate (High); platform in transition (Medium).
11. **Changes.** Make Cast-to-Vizio a named row in the Cast receiver test matrix (proposal).
12. **Tickets.** None.
13. **Phase.** 7.
- **Business case trigger:** Vizio/Walmart open a self-serve developer path **or** Cast-to-Vizio support requests exceed 5% of TV tickets.

## 6. Xumo / Comcast Entertainment OS (`xumo`, `entertainment-os`)

1. **Intent.** Xumo TVs and Stream Box (US), Xfinity Flex, **Sky Glass / Sky Stream** (UK/EU), all on Comcast's RDK Entertainment OS ([smart-tv.md §7](../../research/surfaces/smart-tv.md)).
2. **Targets.** **WPE WebKit, not Chromium**; versions unknown.
3. **Store.** Partner-only; partner manager assigns the stack; certification and payment rules not public.
4. **Tech & core.** HTML5/JS or **Lightning** (canvas/WebGL UI) with Firebolt APIs. Our DOM-based Solid app would need full WebKit testing; Lightning is Comcast's recommended path. Core via WASM.
5.–6. Firebolt for keys, voice, deep links, discovery (verify which are open); hls.js/dash.js/Shaka recommended; codec lists not public.
7. **Parity.** Unknown until an engine and codec list are known.
8.–10. WebKit engine (Medium); partner gate (High); US/UK only.
11. **Changes.** Note in [TVW-090](../../backlog/web.md) that a Lightning renderer also unlocks Entertainment OS.
12. **Tickets.** None.
13. **Phase.** 7.
- **Business case trigger:** the Lightning renderer ([TVW-090](../../backlog/web.md)) exists for low-end TVs **and** Comcast or Sky shows partner interest.

## 7. visionOS — Apple Vision Pro (`visionos`)

1. **Intent.** A cinema-style player for a solo viewer; TV components with visionOS materials ([context-of-use.md §1.9](../../research/surfaces/context-of-use.md)).
2. **Targets.** visionOS 27 current; suggested minimum visionOS 26; Vision Pro (M2) and a second model with M5 (verify) ([apple.md](../../research/surfaces/apple.md)).
3. **Store.** Same App Store record (universal purchase, [APL-010](../../backlog/apple.md)); TestFlight works for visionOS; demo server for review ([APL-121](../../backlog/apple.md)).
4. **Tech & core.** SwiftUI + RealityKit; same Rust xcframework (visionOS Rust targets were Tier 3; promotion proposal exists, verify). **Most of our iPad code runs as an iPad app on visionOS for free.**
5. **Adapter notes.** As iPadOS, with `InputModel` = eyes + pinch (60 × 60 pt targets, 60 pt centre spacing).
6. **Playback.** AVPlayer path as on iPad (HDR10, DV 5/8); no passthrough (headset audio).
7. **Parity.** iPad-compatible app: GP-1–GP-10 Adapted from iPad. Native target adds an immersive theatre.
8. **Specific.** Never launch into full immersion without warning.
9.–10. Low risk; small audience.
11. **Changes.** Make the iPad build "Designed for iPad" compatible on visionOS from day one (zero cost) — already in apple.md §5; keep [APL-128](../../backlog/apple.md) at Phase 7.
12. **Tickets.** `APL-148`.
13. **Phase.** iPad-compatible at Phase 3; native at 7.
- **Business case trigger:** ≥ 2% of iPad-app sessions come from visionOS **or** Apple's installed base passes a level worth a native target (proposal: 5 M headsets), plus a design for the immersive theatre that passes usability tests.

## 8. PlayStation 5 (`playstation`)

1. **Intent.** Large base (~90 M, verify) but closed.
2. **Targets.** Sony SDK only.
3. **Store.** Become a PlayStation Partner, get approval, **buy a dev kit**; gated certification (Bitmovin reports 40+ items). **No sideloading.** No Jellyfin app exists.
4. **Tech & core.** Sony's own SDK; no reuse confirmed.
5.–6. HDR10 and 4K in partner apps; no DV (verify); Plex's PS5 app had weak format support at launch.
7. **Parity.** Unknown. The PS5 browser is hidden, so even the web app is not a fallback.
8.–10. Approval itself (High); a self-hosted media app may not fit Sony's partner model.
11.–12. None.
13. **Phase.** Not planned.
- **Business case trigger:** a legal entity with traction (proposal: ≥ 250k monthly active households) **and** Sony accepts a self-hosted media client in its partner program.

## 9. SteamOS game mode (`steamos`)

1. **Intent.** A remote/controller-first experience on Steam Machine and Steam Deck in **game mode**, beyond the Linux Flatpak's desktop-mode install ([linux.md](linux.md)).
2. **Targets.** SteamOS 3.7+; Steam Machine (June 2026), Steam Deck LCD/OLED.
3. **Store.** **No Steam store** (Steam Direct is for games; a media player is unlikely to be accepted, verify with Valve). Flatpak from Discover + "Add a non-Steam game".
4. **Tech & core.** The Linux Tauri build unchanged.
5. **Adapter notes.** `InputModel` via Steam Input (controller → keyboard/mouse) or direct gamepad; `LauncherIntegration` = none (no continue-watching integration in Steam's UI); `SecureStore` may lack an unlocked keyring (verify).
6. **Playback.** Runs inside **gamescope**; HDR through gamescope for mpv is untested (verify); passthrough via HDMI/dock (verify); CEC on Steam Machine unknown.
7. **Parity.** As Linux, with GP-10 Reduced (no system continue row).
8. **Specific.** Game-mode profile and Steam Input template (`DSK-095` in linux.md).
9.–10. Low risk; depends on Valve's UI.
11. **Changes.** Drop "Steam store listing" anywhere it appears.
12. **Tickets.** `DSK-097`.
13. **Phase.** Game-mode profile at Phase 5 (Linux plan); deeper integration Phase 7.
- **Business case trigger:** Steam Machine/Deck are ≥ 15% of Linux installs **or** Valve offers a listing route for media apps.

---

## Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| TVW-114 | Check Roku on-device-authentication rule against device-code pairing | spike | P3 | 6 | S | TVW-015 | smart-tv.md §3.7 | Written answer (from Roku docs or partner support) on whether QR/code pairing passes certification. |
| DSK-096 | Spike: Solid TV UI + 4K HDR10 playback under 1 GB on Xbox Series S | spike | P3 | 7 | M | WEB-016, DSK-002 | desktop-console-web-server.md §4 | Memory, HDR10 mode switch, passthrough and DV behaviour measured on a Dev Mode Series S; go/no-go recorded. |
| TVW-115 | VIDAA partner enquiry and engine/codec questionnaire | decision | P3 | 6 | S | PGM-002 | smart-tv.md §4 | Enquiry sent; engine version and partner terms recorded. |
| TVW-116 | Titan OS hosted TV build, key map and per-model table | feature | P3 | 6 | M | TVW-013, TVW-034 | smart-tv.md §6 | Build passes DevView self-test on a 2025 Philips set; intake test passes. |
| APL-148 | Verify iPad app runs well on visionOS ("Designed for iPad") | test | P2 | 3 | S | APL-055 | APL-128 | Golden path completes on Vision Pro using the iPad build; issues logged. |
| DSK-097 | Ask Valve about a Steam listing route for a media player | decision | P3 | 6 | S | PGM-002 | linux.md §3 | Written answer recorded. |
| PGM-039 | Tier 3 trigger review each phase (usage, support asks, partner replies) | docs | P2 | 3 | S | SRV-182 | this file | Each phase review lists every trigger with its current value and a promote/hold call. |
