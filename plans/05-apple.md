# Plan: Apple apps (iPhone, iPad, Apple TV, Mac)

_Status: plan for review. Nothing is built. Backlog: [backlog/apple.md](../backlog/apple.md) (prefix `APL`)._
_Inputs: [program plan](00-program-plan.md), [tech-stack evaluation](../docs/tech-stack-evaluation.md) §1–3 and §7, [design-system evaluation](../design-system/evaluation.md) §6 and §8, [journeys](../docs/02-user-journeys.md), [experience deltas](../docs/03-experience-deltas.md)._
_Lessons from the [mobile/TV teardown](../research/teardown/mobile-tv.md) (Swiftfin, Infuse, Emby, Plex) are folded into §4 and §6._

## 1. The answer first

We build **one SwiftUI codebase** that ships four apps: iPhone, iPad, Apple TV and Mac.
About **70–75% of the Swift code is shared** across them. The rest is per-form-factor layout and OS integration.

Playback is the reason this app exists. It must match Infuse, the current quality bar on Apple devices.
We get there in two stages:

1. **Stage 1 (Phase 2 beta):** `AVPlayer`, Apple's built-in player, fed by the server.
   The server repackages MKV files into fMP4 HLS (a stream format Apple can play) *without re-encoding*.
   This already gives native Dolby Vision, HDR10, frame-rate matching and Atmos (via Dolby Digital Plus) on Apple TV.
2. **Stage 2 (Phase 2–3):** our own pipeline. FFmpeg reads the file (demuxing only). VideoToolbox, Apple's hardware decoder, decodes it. `AVSampleBufferDisplayLayer` shows it.
   This plays local and remote MKV files directly, with native Dolby Vision and HDR, no server repackaging.
   **MPVKit** (the mpv library, LGPL build) is the fallback for rare formats Apple can't decode in hardware (VC-1, some MPEG-2).

All business logic — the API client, sync, offline database, downloads and "can this device play this file?" — lives in the **shared Rust core**, called from Swift through **UniFFI** (a tool that generates Swift bindings for Rust code).

## 2. Goals and non-goals

### Goals
- Infuse-level playback on Apple TV: Dolby Vision 5 and 8.x, HDR10, HDR10+ where supported, HLG, frame-rate and dynamic-range matching, Atmos through Dolby MAT where licensed.
- A TV app that feels like the Apple TV app: fast, quiet, artwork-led, perfect focus behaviour.
- iPhone and iPad apps with reliable downloads, background audio, Picture in Picture, AirPlay and CarPlay (music mode).
- A real Mac app (not a phone app on a big screen): windows, menus, keyboard shortcuts, EDR (Apple's HDR on Mac displays).
- Full VoiceOver support on every form factor, including Apple TV.
- Works at home with no internet and no cloud account.

### Non-goals (for v1)
- Apple Vision Pro app (later epic, `APL-E20`).
- Live TV and DVR (Phase 7).
- Watch together via SharePlay (Phase 6, `APL-E19`).
- An Apple Watch app.
- In-app purchases. The business model is still open (program plan, open decision 1). We plan for StoreKit but build nothing.
- Raw TrueHD or DTS-HD bitstream on Apple TV. Apple's hardware doesn't allow it. We explain this clearly instead (see §6.6).

## 3. Journeys and deltas covered

| Journey | Apple TV | iPhone/iPad | Mac | Notes |
|---|---|---|---|---|
| J3 Pair a device | ● | ● | ● | Device code + QR on TV; phone approves. |
| J4 Browse and play | ● | ● | ● | Core loop on every form factor. |
| J5 Enthusiast playback | ● | ○ | ● | Full stream panel. Phones show a simpler version. |
| J6 Accept an invite | ○ | ● | ● | Invite links open the app (universal links). |
| J7 Download and sync | — | ● | ● | Not on Apple TV (tvOS storage is a cache). |
| J8 Music | ● | ● | ● | Music mode; CarPlay on iPhone. |
| J9 Audio and subtitles | ● | ● | ● | Native ASS and PGS rendering. |
| J10 Child profile | ● | ● | ● | |
| J12 Report a problem | ● | ● | ● | "Report a problem" builds a diagnostics bundle. |
| J13 Hand-off and AirPlay | ● | ● | ● | Our own hand-off plus AirPlay. |
| J14 Search incl. voice | ● | ● | ● | Siri dictation on TV. |

● full · ○ partial · — not applicable.

Deltas: **D1** (direct play), **D2** (HDR/DV), **D3** (passthrough, frame rate), **D4** (explain problems), **D5** (TV quality), **D6** (user-controlled navigation), **D7** (subtitles), **D8** (sync), **D10** (no cloud needed), **D12** (invites), **D15** (downloads), **D16** (music), **D17** (privacy).

## 4. Lessons from competitors

| Lesson | Source | What we do |
|---|---|---|
| Infuse wins on Apple by playing the file directly with native DV and great subtitles. | Competitive research | Stage 2 custom pipeline; libass-quality subtitle rendering. |
| Swiftfin (Jellyfin's Apple app) shipped VLCKit until 1.5, now MPV + AVPlayer. Its own docs say only AVPlayer gets tvOS frame-rate matching and AirPlay video; only MPV plays MKV, TrueHD, DTS, ASS and image subtitles. Users must pick an engine. | [Teardown §2.5](../research/teardown/mobile-tv.md) | Our native pipeline gives both in one engine. The engine is chosen per file automatically from a capability probe, never by a user setting. |
| Swiftfin's tvOS app lagged for years because SwiftUI fought the tvOS focus engine; it now needs tvOS 26.1. | Teardown §2.5, §3.1 | Focus is a tested design-system system (`APL-028`). Where SwiftUI focus falls short, wrap UIKit focus views. Pick minimum OS deliberately (`APL-007`). |
| Infuse plays MKV/DTS/TrueHD (to PCM) while keeping Apple's HDR, DV and AFR. Profile 7 FEL is out of reach on Apple hardware. | Teardown §2.14 | Stage 2 pipeline; server converts profile 7 → 8.1. |
| Plex rewrote all apps in React Native (2025) and cut features users relied on; backlash followed. | Teardown §2.1 | No big-bang rewrites: every release keeps feature parity with the last. |
| Plex's old tvOS app left the display in the wrong mode after an early stop. | Teardown §2.1, §3.4 | One **output service** owns frame rate, dynamic range and audio route, and always restores the display (§6.3). |
| Apple TV can't bitstream TrueHD/DTS. Users blame the app. | Tech-stack §1.6 | Explain it in the stream panel, offer MAT where licensed. |
| Plex's 2026 TV redesign buried libraries; users revolted. | Competitive research | Library-first navigation the user can pin and reorder (D6). |
| Many third-party apps lose focus position when returning to a row. | Pain points | Focus memory per row is a design-system rule. |
| CarPlay, Top Shelf, Siri, widgets and casting all want the same "tree + search + now playing" data. | Teardown §4.5, §5.12 | One media-browse API in the core feeds every one of them. |
| Downloads done as file copies break; good apps treat offline as a sync system. | Teardown §4.1, §5.13 | Download **packages** (video, chosen audio, subtitles, trickplay, markers, artwork) with offline progress sync. |

## 5. Design plan

### 5.1 Information architecture

One mental model everywhere: **Home · Libraries · Search · (Music) · Profile/Settings**.
How it is shown differs by form factor.

| Form factor | Navigation pattern | Why |
|---|---|---|
| **Apple TV** | Top tab bar (tvOS standard) with **Home, Search, and the user's pinned libraries**. Settings and profile on the far right. Pinned libraries are chosen and ordered by the user. | Matches Apple TV app habits; libraries one press away (D6). Avoids the Plex 2026 sidebar mistake while keeping libraries visible. |
| **iPhone** | Bottom tab bar: Home, Libraries, Search, Downloads, Music (when music mode is on). | Thumb reach; Apple convention. |
| **iPad** | Sidebar (`NavigationSplitView`) that collapses to tabs in compact width and Stage Manager windows. | Uses iPad's width; adapts to multitasking. |
| **Mac** | Window with a sidebar (libraries, downloads, music) and a toolbar with search. Separate player window or full-screen. | Native Mac pattern. |

Home is made of **rails** (rows): Continue Watching, Next Up, Recently Added per library, Collections, user-pinned rails. Users can hide, reorder and pin rails (synced per profile).

### 5.2 Key screens and their states

Every screen is designed in all states: **loading (skeleton), cached (instant), empty, error, offline, and child-profile**.

| Screen | Apple TV | iPhone/iPad | Mac |
|---|---|---|---|
| Profile picker ("who's watching") | Large avatars, remembers last profile, PIN entry with remote | Same, compact | Sheet on launch if more than one profile |
| Home | Hero billboard + rails; Top Shelf content mirrors it | Hero + rails, pull to refresh | Hero + rails, resizable grid |
| Library | Grid with sort/filter, jump-to-letter rail | Grid/list toggle, filters in a sheet | Grid/list/columns, filters in toolbar |
| Details (movie / show / season / episode) | Backdrop, title logo, actions (Play/Resume, Restart, Versions, Trailer, Mark watched), episodes, cast, related | Same content, vertical scroll | Same, two-column at wide sizes |
| Player | See §5.3 | See §5.3 | See §5.3 |
| Search | On-screen keyboard + Siri dictation, results grouped by type | Search field with recent searches | Toolbar search, `⌘F` |
| Downloads | — | Downloaded items, queue, storage meter, rules | Same |
| Music mode | Albums, artists, playlists, now playing | Plus mini-player and CarPlay | Plus menu-bar mini-player |
| Settings | Playback (quality, match content), subtitles style, profiles, about | Plus downloads and cellular | Plus audio output device |
| Pairing / sign-in | Device code + QR; local server discovery list | Scan QR, approve, or sign in | Same as iPhone |
| Diagnostics | "Report a problem" from player menu | Same | Same, plus "Copy diagnostics" |

### 5.3 Player experience

The player is the most important screen. Shared rules:
- **Quiet by default.** Controls fade after 4 s (TV) or 3 s (touch). Video is never dimmed during playback.
- **Every quality change is visible.** If the server remuxes or transcodes, a small badge says so. The stream panel says why.
- **Skip intro / skip credits / up next** appear as timed overlays from server markers.

| Element | Apple TV | iPhone/iPad | Mac |
|---|---|---|---|
| Transport | Siri Remote click-pad: click to pause; swipe/press left-right to skip 10 s; hold for scrub with trickplay thumbnails | Tap to show; double-tap sides to skip; drag scrubber with thumbnails | Space, ←/→, J/K/L, scroll to scrub; hover shows chrome |
| Tracks | Swipe down → info panel tabs: Info, Audio, Subtitles, Stream | Bottom sheet | Popover from toolbar; menu bar items |
| Stream panel ("what is happening") | Codec, resolution, HDR/DV profile, frame rate, display mode, audio format and output path, direct/remux/transcode and the reason | Simplified, expandable | Full, plus dropped frames |
| PiP | Apple TV PiP (tvOS 14+) for browsing during playback | Yes, auto-PiP on home gesture | Yes |
| Subtitle style | Uses tvOS accessibility caption style unless file is styled ASS | iOS caption style | macOS caption style |

### 5.4 Apple TV focus model

- Use the **tvOS focus engine** — never fight it. Every focusable view uses standard focus APIs (`focusable`, `focusSection`, `prefersDefaultFocus`).
- **Focus memory:** returning to a rail restores the last-focused item. Returning to Home restores the last rail.
- **Focus look:** design-system focus state (scale ~1.08, lift, soft glow; never colour alone). Selected and focused have distinct looks.
- **Back (Menu) button:** always goes back one level; on Home it goes to the top of the page, then exits.
- **Long rails:** fast scrolling with acceleration; jump-to-letter in library grids.
- **Top Shelf:** Continue Watching and Recently Added (Top Shelf extension).
- **Focus latency budget:** under 100 ms from button press to visible focus change.

### 5.5 Mobile specifics

- **Downloads:** "Download" on a movie, or a rule on a show ("next 3 unwatched, keep updated"). Quality picker with size estimates. Wi-Fi only by default. Background transfer continues when the app is closed (`URLSession` background sessions). Clear states: queued, waiting for server, downloading, paused (no Wi-Fi), done, failed with reason.
- **Mini-player:** persistent above the tab bar for music and for video when PiP is off.
- **Picture in Picture:** automatic when leaving the app during video.
- **AirPlay:** standard route picker. AirPlay 2 to Apple TV and AirPlay TVs.
- **Hand-off to our own apps:** "Play on…" lists our other apps on the same account/server; the phone becomes a remote (J13).
- **Chromecast:** Google Cast SDK for iOS so iPhone users can cast to Google TV/Chromecast devices.
- **CarPlay (music mode):** CarPlay audio app template: Recently played, Playlists, Albums, Artists, Downloads. Requires Apple's CarPlay audio entitlement (`APL-089`, `APL-090`).
- **Lock screen and Control Center:** Now Playing info with artwork and remote commands.
- **Widgets:** Continue Watching widget (iPhone home screen, iPad, Mac).
- **Background audio:** music and audio-only video playback continue with the screen off.

### 5.6 Mac specifics

- Native windows: library window plus player window; multiple windows allowed.
- **Menu bar:** File, Edit, View, Playback (Play/Pause, Skip, Audio Track, Subtitle Track, Speed), Window, Help.
- **Keyboard shortcuts** for everything, listed in a cheatsheet (`⌘/`).
- Full screen with native Spaces; floating mini-player window; music menu-bar extra.
- EDR on XDR and HDR displays; external TV frame-rate matching is limited on macOS and we say so.
- Drag a local file onto the app to play it (local-file mode, no server needed).
- Distributed via Mac App Store and direct download (notarized DMG). Two build flavors share code; the direct build may include features the store forbids (decided in `APL-107`).

### 5.7 Accessibility

- **VoiceOver everywhere, including Apple TV.** Every focusable element has a label, value and hint. Rails announce "Row: Continue Watching, 3 of 12".
- Dynamic Type on iPhone/iPad/Mac; Bold Text; Increase Contrast; Reduce Motion (swaps scale/slide for fades); Reduce Transparency.
- Captions follow the system caption style (MediaAccessibility) unless the user overrides in our settings.
- Audio descriptions: tracks marked "AD" are labelled and remembered.
- Switch Control and Full Keyboard Access on iPad and Mac.
- Test each release with VoiceOver on all four form factors (`APL-113`).

### 5.8 Motion

- Uses design-system motion tokens (generated Swift).
- Focus grow + lift (150–200 ms spring), poster → details shared-element transition (`matchedGeometryEffect`/navigation zoom transition), hero crossfade, player chrome fade.
- On Apple TV, only animate transform and opacity; no blur animation on long rails.
- Every motion has a reduced-motion alternative.

### 5.9 Performance budgets

| Metric | Apple TV 4K (2nd gen+) | iPhone 12+ | Mac (M1+) |
|---|---|---|---|
| Cold start to cached Home | ≤ 1.2 s | ≤ 1.0 s | ≤ 0.8 s |
| Focus change visible | ≤ 100 ms | n/a | n/a |
| Scroll | 60 fps, no dropped frames on rails | 60/120 fps | 60/120 fps |
| Play start, LAN direct play | ≤ 1.5 s | ≤ 1.5 s | ≤ 1.0 s |
| Play start, remote | ≤ 3 s | ≤ 3 s | ≤ 3 s |
| Seek (LAN) | ≤ 0.8 s | ≤ 0.8 s | ≤ 0.5 s |
| Memory, browsing | ≤ 250 MB | ≤ 200 MB | ≤ 400 MB |
| App download size | ≤ 60 MB | ≤ 60 MB | ≤ 80 MB |

Budgets are checked in CI with XCTest performance tests and on the device lab (`APL-114`).

## 6. Engineering plan

### 6.1 Module structure

One Xcode workspace, Swift Package Manager modules:

| Module | Contains | Used by |
|---|---|---|
| `CoreBridge` | UniFFI-generated Swift bindings to the Rust core (`.xcframework`), thin Swift wrappers, async/await adapters | All |
| `DesignSystem` | Generated tokens (Swift), components, focus styles, motion | All |
| `Features/*` | Home, Library, Details, Search, Profiles, Settings, Downloads, Music, Pairing, Diagnostics — view models + views | All (with form-factor layouts) |
| `Playback` | Engine protocol, `AVPlayerEngine`, `NativePipelineEngine`, `MPVEngine`, subtitle renderer, Now Playing | All |
| `Playback/Output` | The **output service**: one owner for frame-rate and dynamic-range switching (`AVDisplayManager`), HDR signalling, audio session and route. Always restores the display on stop, error or early exit. Unit-tested with a fake display. | All |
| `Platform` | Top Shelf, widgets, CarPlay, App Intents/Siri, Spotlight, Handoff, universal links, background tasks — all fed by the core's **media-browse API** (tree + search + now playing) | Per target |
| App targets | `App-iOS` (iPhone + iPad), `App-tvOS`, `App-macOS`; extensions (Top Shelf, widgets, notification service) | — |

**Shared code estimate:** `CoreBridge`, `DesignSystem` tokens, view models and `Playback` ≈ 70–75% shared. Views are ~50% shared (same components, different layouts). Platform integrations are per target.

### 6.2 Rust core via UniFFI

- The core is built as an `.xcframework` for iOS device + simulator, tvOS device + simulator, macOS (universal).
- UniFFI generates Swift types; we wrap callbacks into `AsyncStream` for live updates (sync events, download progress).
- The core owns: API client, auth tokens (stored in the Keychain via a Swift callback), offline SQLite database, sync engine, download scheduler, playback decision, subtitle metadata, diagnostics bundle.
- Swift owns: UI, engines, OS integrations, the actual `URLSession` background transfers (the core decides *what* to download; iOS decides *when* it runs).
- UniFFI is pre-1.0 (breaking changes happen). We pin versions and run binding-compat tests in CI (`APL-015`).

### 6.3 Playback engines

A single `PlaybackEngine` Swift protocol with three implementations. The core's playback decision picks the engine per item.

| Engine | When used | Notes |
|---|---|---|
| `AVPlayerEngine` | Stage 1 default. Server HLS (fMP4/CMAF), native MP4/MOV. Always used for AirPlay video. | Native DV/HDR, Match Content, Atmos via Dolby Digital Plus. Subtitles: WebVTT natively; ASS/PGS via our overlay renderer. |
| `NativePipelineEngine` | Stage 2 default for MKV/MP4 direct play when codecs are hardware-decodable (H.264, HEVC incl. DV, AV1 on A17 Pro/M3+). | FFmpeg (LGPL build, demux only) → `VTDecompressionSession` or compressed buffers straight into `AVSampleBufferDisplayLayer` → `AVSampleBufferAudioRenderer` + `AVSampleBufferRenderSynchronizer` for A/V sync. Dolby Vision metadata passed through sample attachments. |
| `MPVEngine` | Fallback for codecs Apple can't hardware-decode (VC-1, MPEG-2 on some devices, odd audio) | MPVKit LGPL build; Metal/MoltenVK rendering; tone-maps DV/HDR in software (no DV badge on the TV). |

**Capability probing.** At launch and when the display changes, the app builds a device capability profile and sends it to the core:
- Video: `AVPlayer.availableHDRModes` (or `eligibleForHDRPlayback`), `VTIsHardwareDecodeSupported` per codec, display size and refresh rates, `AVDisplayManager` support.
- Audio: current route (HDMI, AirPlay, Bluetooth), max channels, whether spatial/Atmos output is available.
- Subtitles: which formats we render natively (all of them, via our renderer).
The server uses the same profile to decide direct play vs remux vs transcode.

**Frame-rate and dynamic-range matching (Apple TV).** `AVPlayer` does it automatically. For the native pipeline we set `AVDisplayCriteria` (frame rate + dynamic range) on `AVDisplayManager` before the first frame and wait for the mode switch to finish (`isDisplayModeSwitchInProgress`). We honour the user's tvOS "Match Content" settings and add our own override in settings.

**Audio.** Apple TV cannot bitstream TrueHD or DTS-HD. Our behaviour:
1. E-AC-3 (incl. Atmos/JOC): pass to `AVPlayer`/sample renderer → Atmos via Dolby MAT to the receiver.
2. TrueHD Atmos: **default** = decode to multichannel LPCM (up to 7.1, losing Atmos objects). **If a Dolby licence is obtained** (program open decision 3), re-wrap as Dolby MAT for real Atmos (`APL-060`).
3. DTS / DTS-HD MA: decode core + lossless to LPCM (FFmpeg); DTS:X objects lost. Optional server transcode to E-AC-3 when the user prefers bitstream-like behaviour.
4. The stream panel states exactly what happened ("TrueHD Atmos → 7.1 PCM. Apple TV cannot send TrueHD to receivers.").

**Subtitles.** One overlay renderer for all engines:
- Text (SRT, WebVTT): native text layer styled by caption settings.
- Styled ASS/SSA: libass (ISC licence) rendering into a Metal texture overlay, synced to the engine clock.
- Image-based (PGS, VobSub, DVB): FFmpeg decodes bitmaps; we composite them. No server burn-in needed (D7).

**HLS from the server (Stage 1).** The server remuxes MKV → fMP4 HLS without re-encoding (keeps DV RPU). Profile 7 is converted to 8.1 on the server (`dovi_tool`-style metadata rewrite).

### 6.4 Downloads and offline

- The core's download manager decides what and at which quality (rules, storage budget, server transcode-for-download when needed).
- iOS executes downloads with background `URLSession`; the core receives completion callbacks and updates the offline DB.
- Files stored in the app container, excluded from iCloud backup. Offline playback uses the native pipeline on local files.
- Offline watch progress is written to the core's event log and synced later (A5 hybrid-logical-clock event log).
- Mac uses the same mechanism; user can choose a download folder.

### 6.5 Casting, hand-off and remote control

- AirPlay: system route picker; `AVPlayerEngine` handles AirPlay video.
- Google Cast: Cast iOS SDK sends server URLs to a Cast receiver app (receiver web app built by the web team).
- Our own hand-off: the server knows active devices; "Play on…" sends a command through server WebSocket; phone switches to remote mode.
- Apple Handoff (`NSUserActivity`) between iPhone, iPad and Mac for "continue on Mac".

### 6.6 OS integrations

| Integration | Platforms | Ticket |
|---|---|---|
| Top Shelf extension | tvOS | `APL-097` |
| Widgets (Continue Watching) | iOS, iPadOS, macOS | `APL-098` |
| App Intents / Siri ("play next episode of…") | All | `APL-099` |
| Spotlight indexing of library | iOS, macOS | `APL-100` |
| Universal links + custom URL scheme (invites, pairing, item links) | All | `APL-101` |
| Now Playing / remote commands | All | `APL-088` |
| CarPlay audio | iOS | `APL-090` |
| TV provider / "Up Next" in Apple TV app | **Not possible** for a self-hosted library (needs Apple partnership) | — |

### 6.7 Store distribution and identity (signing later, but planned now)

- **Bundle IDs (placeholders until the name is chosen):** `com.<brand>.player` (iOS/iPadOS universal), `com.<brand>.player.tv` or a single universal purchase app with the same ID for tvOS, `com.<brand>.player.mac`. Extensions use suffixes (`.topshelf`, `.widgets`, `.notifications`).
- **Decision `APL-010`:** universal purchase (one App Store record for iOS, tvOS, macOS) vs separate records. Recommended: universal purchase.
- **Entitlements to request early:** CarPlay audio, multicast networking (local server discovery via Bonjour on iOS 14+ needs `com.apple.developer.networking.multicast`), Background modes (audio, fetch, processing), App Groups (share data with widgets/Top Shelf), Associated Domains (universal links), Keychain sharing.
- **Apple Developer Program:** organization account (D-U-N-S number needed) — owner action before Phase 2 TestFlight (`APL-006`).
- **LGPL compliance in the App Store:** FFmpeg and MPVKit ship as dynamic frameworks; we publish relinking materials (tech-stack §7.2). Licence screen in-app.
- **App Review risks:** a self-hosted media player is an accepted category (Infuse, VLC). We avoid any content discovery that suggests piracy. Review notes include a demo server.

### 6.8 Security and privacy

- Tokens in Keychain; per-device revocable tokens (R7).
- Local-network permission prompt explained before it appears.
- No analytics SDKs. Crash reports only with opt-in (A12). Privacy manifest declares no tracking.
- Certificate handling: our TLS for remote, plus local self-signed server certs pinned on first pairing.

## 7. Phase 0 spikes (pass/fail)

| Spike | Pass criteria | Fail → |
|---|---|---|
| **S-APL-1** Native pipeline on Apple TV 4K: MKV with HEVC DV 8.1 + TrueHD Atmos + PGS subtitles (`APL-001`) | TV shows the Dolby Vision badge; frame rate switches to 23.976; A/V sync within ±20 ms over 2 h; seek ≤ 1 s; PGS rendered correctly; TrueHD decoded to 7.1 PCM | Ship Stage 1 (AVPlayer + server remux) only for v1; revisit pipeline in Phase 6 |
| **S-APL-2** AVPlayer + server fMP4 HLS remux of the same file (`APL-002`) | DV badge, Atmos via E-AC-3 track works, Match Content works, start ≤ 2 s on LAN | Escalate to server team; this is the v1 floor |
| **S-APL-3** UniFFI core in a SwiftUI app on iOS, tvOS and macOS (`APL-003`) | Async calls and streaming callbacks work; binary adds ≤ 8 MB; no main-thread stalls > 16 ms | Fallback: thin Swift API client; keep Rust for decision logic only |
| **S-APL-4** libass overlay synced to `AVPlayer` and to the native pipeline (`APL-004`) | Complex anime ASS (karaoke, positioning) renders identically to mpv reference frames; no frame drops on Apple TV | Use MPVEngine for styled ASS files |
| **S-APL-5** MPVKit LGPL on tvOS (`APL-005`) | VC-1 and MPEG-2 files play; App Store build passes validation | Server transcodes those codecs |

## 8. Testing

- **Unit:** Swift view models with a mock core; core tested in Rust.
- **Snapshot tests:** every design-system component and key screens, light/dark, Dynamic Type sizes, tvOS focus states.
- **UI tests:** XCUITest flows for J3, J4, J7, J9 on iOS and tvOS simulators.
- **Playback tests:** automated runs of the reference media library (program plan §7) on real devices in the lab; record start time, dropped frames, A/V drift, chosen engine, display mode.
- **Device lab (Apple):** Apple TV 4K (2021, 2022), Apple TV HD (lowest tvOS supported, if kept), iPhone SE (3rd gen) as low end, iPhone 15 Pro, iPad (10th gen), iPad Pro M4, MacBook Air M1, MacBook Pro XDR, Studio Display, LG C-series + Denon/Marantz Atmos receiver.
- **Accessibility:** VoiceOver script per release on all four form factors.
- **Beta:** TestFlight groups (internal, enthusiasts, families).

## 9. Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Custom pipeline A/V sync and seeking take longer than planned | Delays MKV direct play | Stage 1 AVPlayer path is the v1 floor; pipeline can ship later |
| Dolby MAT licence unavailable or costly | No real Atmos from TrueHD on Apple TV | Clear messaging. Files that already carry E-AC-3 Atmos keep Atmos. TrueHD defaults to 7.1 PCM (creating new Atmos E-AC-3 would itself need a Dolby encoder licence) |
| UniFFI breaking changes | Build breaks | Pin versions; binding tests in CI |
| App Review rejects for LGPL or content concerns | Launch delay | Dynamic frameworks + relinking docs; demo server; clean store copy |
| tvOS memory limits with large libraries | Crashes | Virtualized grids; image cache budget; offline DB paging |
| CarPlay entitlement delayed | Music mode on CarPlay late | Request in Phase 2 |

## 10. Milestones

| Phase | Apple milestone |
|---|---|
| 0 | Spikes S-APL-1…5 done with pass/fail; developer account; bundle ID plan; design direction for TV and iPhone |
| 1 | Workspace, CoreBridge, DesignSystem tokens wired; tvOS + iOS skeleton apps sign in to the alpha server (internal only) |
| 2 | **Apple TV beta (TestFlight):** pairing, home, library, details, search, AVPlayer engine, native pipeline (if spike passed), stream panel, subtitles, Top Shelf |
| 3 | **iPhone/iPad beta:** downloads, PiP, AirPlay, Cast, mini-player, music mode, CarPlay, widgets |
| 4 | **Mac beta:** windows, menus, shortcuts, EDR, local-file mode |
| 5 | **1.0 on App Store** (iOS, iPadOS, tvOS, macOS); accessibility audit passed; performance budgets green |
| 6 | SharePlay watch-together, standalone music app (shares modules), Vision Pro exploration |
