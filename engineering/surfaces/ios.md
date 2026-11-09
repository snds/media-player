# Surface plan: iOS (iPhone)

_Status: engineering plan. Nothing is built. Written 2026-10-29._
_Surface ID: `ios` · Tier 1 · Owner: Apple team · Backlog prefix `APL`._
_Reads with: [core/05-surface-adapter-contract.md](../core/05-surface-adapter-contract.md), [tvos.md](tvos.md) (shared engines), [ipados.md](ipados.md) (same binary), [plans/05-apple.md](../../plans/05-apple.md), [research/surfaces/apple.md §1, §8](../../research/surfaces/apple.md), [research/surfaces/context-of-use.md §1.3](../../research/surfaces/context-of-use.md), [experience/](../../experience/) (02 surface variances, 03 journeys by surface)._

## 1. Intent

**The iPhone is the household's pocket remote, travel screen and music player.** It is personal, not shared.
It keeps the TV's content model, words and player features, but changes input and timing on purpose ([context-of-use.md §4.3](../../research/surfaces/context-of-use.md)):
- Touch, bottom tabs, actions in the thumb zone.
- Offline is a normal state, not an error. Downloads are a first-class feature.
- It approves TV pairings, types for the TV, and becomes a remote ("Play on Living Room TV").
- Background audio, lock-screen controls and Picture in Picture are core features.

**Who uses it.** Everyone, especially P6 Mobile Commuter, P4 Music Collector and P2 Family Admin (as remote and quick admin tool).

**Tier 1.** Golden-path parity required, with the documented *Adapted* rows in §7. Beta in Phase 3, 1.0 in Phase 5.

## 2. Targets

| Item | Decision | Source |
|---|---|---|
| Minimum OS | **iOS 26** (raise from 17). Covers iPhone 11 / SE 2nd gen and later, the same hardware as iOS 27. Lets us use iOS 26 SwiftUI without fallbacks. | [apple.md §1.1](../../research/surfaces/apple.md), `APL-007` |
| Reach | iOS 26 was on 79% of all active iPhones in June 2026 (86% of the last four years' models) | [apple.md §1.1](../../research/surfaces/apple.md) |
| Low tier | A13–A15 (iPhone 11–14): HEVC and DV hardware decode, no AV1; often 4 GB RAM | [apple.md §1.1](../../research/surfaces/apple.md) |
| Mid tier | A16 (iPhone 15 / 15 Plus) | same |
| High tier | A17 Pro and later (15 Pro, all 16 and 17): **AV1 hardware decode**, 8 GB RAM | same |

**Lab devices:** iPhone 11 (A13, floor), iPhone SE 3rd gen (A15, small screen), iPhone 15 Pro (first AV1), a current iPhone 17 (ProMotion, brightest HDR), AirPods Pro (spatial audio), a Bluetooth speaker, plus the Apple TV and an AirPlay TV for hand-off tests.

## 3. Store & distribution

- **Same App Store record as iPadOS, tvOS and macOS** (universal purchase, `APL-010`). Shared review risks are in [tvos.md §3](tvos.md): demo server (2.1), minimum functionality (4.2), no piracy cues (5.2.x), no downloaded code (2.5.2).
- **iPhone-specific review points:**
  - **Guideline 5.1.1:** a privacy policy link is required. If the app creates accounts (on the user's server or our optional cloud, `CLD`), it needs an in-app delete path ([apple.md §8.4](../../research/surfaces/apple.md)). Proposed `APL-142`.
  - **Downloads (5.2.3):** downloading from the user's own server is fine. Store copy must never mention ripping, indexers or torrents. "Arr" integrations stay on the server admin web side only ([apple.md §8.5](../../research/surfaces/apple.md)).
  - **Purpose strings:** `NSLocalNetworkUsageDescription`, camera (QR scan), and the Bonjour list must read clearly; reviewers test them.
- **Alternative distribution (EU web/marketplaces, Japan):** available for iOS only. **Not used in v1**: a free app gains nothing and the EU route needs extra registration (verify thresholds) ([apple.md §8.6](../../research/surfaces/apple.md)).
- **Payments:** none while free. If a paid tier ever exists, IAP by default; US link-out allowed with fee still undecided; EU 1 Oct 2026 terms apply ([apple.md §8.6](../../research/surfaces/apple.md)). Owned by `PGM-001`.
- **Beta:** TestFlight, shared groups with tvOS (`APL-119`). Age rating via Apple's 2025 questionnaire (verify tiers); do not list in the Kids category.

## 4. Tech stack & how the core links

- **One universal iOS binary for iPhone and iPad** ([apple.md §2.2](../../research/surfaces/apple.md)). This file covers iPhone layouts; iPad deltas are in [ipados.md](ipados.md).
- **UI:** SwiftUI (iOS 26 APIs, Liquid Glass respecting Reduce Transparency). Same `Features/*` view models as tvOS; phone layouts in the view layer.
- **Core:** Rust static library in the shared `.xcframework` (`aarch64-apple-ios`, Tier 2 with prebuilt std), bindings by UniFFI (`APL-014`, `APL-016`, `CORE-010`). Same app core as tvOS.
- **Differences from tvOS in what the core does here:**
  - The core database is **durable** (Application Support, excluded from backup). It is the offline store of record for downloads and queued events.
  - The core's **download manager** decides what and at which quality; iOS executes the transfers (`CORE-071`–`CORE-075`, `APL-079`).
- **No downloaded code.** No JIT, no client-side plugin system (guideline 2.5.2) ([apple.md §1.2](../../research/surfaces/apple.md)).

## 5. Adapter contract implementation

Generated interfaces to implement (contract v0, CORE-127): Swift [`CoreAdapters.swift`](../../core/bindings/adapters/swift/CoreAdapters.swift), in [`core/bindings/adapters/`](../../core/bindings/adapters/).

| Interface | iOS implementation |
|---|---|
| `PlayerEngine` | Same Swift engines as tvOS ([tvos.md §6.1](tvos.md)): `AVPlayerEngine`, `RemuxAVPlayerEngine` (if `APL-132` passes), `NativePipelineEngine`, `MPVEngine` (if D-3 passes). Offline files play through the same engines from local paths. |
| `DisplayCaps` | `AVPlayer.eligibleForHDRPlayback`, `UIScreen.potentialEDRHeadroom` / `currentEDRHeadroom`, `VTIsHardwareDecodeSupported` per codec, panel resolution and max refresh (60/120 Hz). No display-mode switching (panel adapts). Re-read when an external display or AirPlay route appears. |
| `AudioOutputCaps` | `AVAudioSession` route (built-in, wired, Bluetooth, AirPlay, CarPlay), channel count, spatial-audio availability (AirPods), "MAT available" = false except via AirPlay to Apple TV (verify). |
| `MediaSession` | `MPNowPlayingInfoCenter` + `MPRemoteCommandCenter`: lock screen, Control Center, Dynamic Island, headphone buttons, CarPlay (`APL-088`). |
| `SecureStore` | Keychain, `kSecAttrAccessibleAfterFirstUnlock` so background downloads can refresh tokens. Shared keychain group with widgets (`APL-017`). |
| `FileStore` | Durable: Application Support for the DB; `Library/Application Support/Downloads` for packages, `isExcludedFromBackup = true`. Caches for images. Storage meter reads free space. |
| `NetworkAccess` | **Local Network privacy applies.** `NSLocalNetworkUsageDescription`, `NSBonjourServices` listing our `_<service>._tcp` (and `_googlecast._tcp` plus the Cast app-ID type for the Cast SDK, verify current Cast iOS requirement). Bonjour browse of listed types needs **no** multicast entitlement; request it separately only if we add SSDP/DLNA discovery ([apple.md §1.6](../../research/surfaces/apple.md)). Pre-prompt screen before the system prompt (`APL-125`); recovery screen on denial. `NWConnection` / `waitsForConnectivity` and the `localNetworkDenied` signal detect silent blocking. Remote: core connection strategy direct → iroh → relay (`CORE-027`). |
| `BackgroundWork` | Background `URLSession` for downloads (relaunches the app on completion); `UIBackgroundModes: audio` for music and audio-only video; evaluate `BGContinuedProcessingTask` (iOS 26) for user-started "download this season" with a system progress UI (verify fit); `BGAppRefreshTask` for light sync. |
| `LauncherIntegration` | Widgets (Continue Watching, `APL-098`), Spotlight (`APL-100`), App Intents / Siri (`APL-099`), universal links + URL scheme (`APL-101`), optional Live Activity for downloads. No Apple TV app Up Next (Video Partner Program only). |
| `InputModel` | Touch and gestures (double-tap sides to skip, drag scrubber), hardware keyboard shortcuts, game controllers, voice via Siri. Rotation must never restart playback or lose position. |
| `A11yBridge` | VoiceOver, Voice Control, Switch Control, Dynamic Type up to AX5, Bold Text, Increase Contrast, Reduce Motion, Reduce Transparency (important with Liquid Glass), Smart Invert; captions and audio-description preference via `MediaAccessibility` (`APL-075`, `APL-111`). |
| `Notifications` | Local notifications for download complete/failed. Remote push only through the optional cloud relay (`CLD`), opt-in. Notification service extension reserved. |
| `CastHandoff` | AirPlay via `AVPlayerEngine` only ([airplay.md](airplay.md), `APL-092`). Google Cast sender via the Cast iOS SDK to our Web Receiver ([cast-receiver.md](cast-receiver.md), `APL-093`). Our own hand-off "Play on…" and remote mode via server session commands (`APL-094`, `APL-095`, `CORE-065`). Apple Handoff to iPad/Mac (`APL-096`). |
| `Entitlements` | None in v1. StoreKit 2 adapter stubbed. |
| `TelemetrySink` | Off by default; opt-in crash reports to a self-hostable endpoint (`APL-124`); diagnostics bundle with capability dump (`APL-070`). |
| `Lifecycle` | Save progress on every pause, background, call and route change (`APL-068`, `APL-061`). Auto-PiP on home gesture. Memory warning drops image cache. Low Power Mode lowers download concurrency and prefers hardware-decodable renditions. |

## 6. Playback specifics

- **Engines:** as tvOS. Frame-rate switching does not apply. EDR headroom tells the core how bright HDR can be; on non-HDR panels the core asks for HDR10 base or tone-mapped output.
- **Video:** H.264, HEVC Main/Main10, DV (5, 8.x via `AVPlayer`; same compressed-sample rule as tvOS for the native pipeline), AV1 hardware on A17 Pro+, VP9 in a software path for some apps (verify). HDR10+ through third-party `AVPlayer` is likely but unconfirmed (verify) ([apple.md §1.3](../../research/surfaces/apple.md)).
- **Audio:** AAC, ALAC, FLAC, AC-3, E-AC-3 (Atmos/JOC to spatial headphones and AirPlay). No TrueHD or DTS in the OS; FFmpeg LGPL decoders handle them, at a battery cost. The core prefers an existing AAC/E-AC-3 track on battery, or asks the server for audio-only transcode (`SRV-079`).
- **Subtitles:** WebVTT and 608/708 native; ASS, PGS, VobSub via the shared overlay (`APL-072`).
- **PiP:** `AVPictureInPictureController` works with `AVPlayerLayer` and, since iOS 15, with `AVSampleBufferDisplayLayer` via `ContentSource`. So every engine except `MPVEngine` supports PiP (`APL-069`).
- **Downloads:** packages (video, chosen audio, subtitles, trickplay, markers, artwork) per plan §6.4. The download stores the decision inputs and result, so offline items can be re-decided later (Plex lesson, [plex.md lesson 3](../../research/teardown/decompile/plex.md)).
- **Cellular:** core quality rules cap bitrate on cellular; Wi-Fi-only downloads by default (`CORE-073`).
- **Quirks:** low-tier phones (4 GB) cannot hold large PGS bitmap caches; cap at 32 MB. Bluetooth latency is compensated through `AVAudioSession.outputLatency`.

## 7. Parity vs golden path

| GP | Parity | Why |
|---|---|---|
| GP-1 Server ready | **Adapted** | The phone cannot host a server. It discovers servers (after the Local Network pre-prompt), offers the demo server, and opens the setup guide. Owners can do quick admin tasks (approve invites, see "why did it buffer"). |
| GP-2 Pair/sign in | **Adapted** | Passkey, OIDC or invite link on the phone itself (`APL-036`, `APL-037`, `APL-040`). The phone is also the **approver** for TV pairing by QR scan (`APL-035`). |
| GP-3 Who's watching | **Adapted** | Phones are personal: no picker at launch; profile switch lives in Settings. A child-locked phone keeps the TV behaviour ([context-of-use.md §4.2](../../research/surfaces/context-of-use.md)). |
| GP-4 Home | **Adapted** | Same rails and order; bottom tab bar; pull to refresh; works fully offline from cache. |
| GP-5 Find | **Full** | Typed search with recents; Siri. |
| GP-6 Detail | **Adapted** | Same content, vertical scroll; adds Download. |
| GP-7 Start playback | **Adapted** | Same decision engine. No frame-rate switch (panel adapts). HDR shown with EDR. Spatial audio instead of receiver Atmos. |
| GP-8 Watching | **Adapted** | Touch transport, bottom-sheet tracks, simplified stream panel (expandable), auto-PiP. |
| GP-9 Finish | **Full** | Up next, progress saved on every exit path. |
| GP-10 Continue elsewhere | **Full** | Hand-off to our TV app, phone becomes remote, AirPlay and Cast as fallbacks; offline progress syncs later (`APL-083`). |

## 8. Surface-specific features

- **Downloads and rules** ("next 3 unwatched, keep updated"), storage meter, quality picker with size estimates (`APL-078`–`APL-083`).
- **Remote-control screen** for a TV session, including typing for the TV ([context-of-use.md §2.4](../../research/surfaces/context-of-use.md), `APL-095`).
- **QR scanner** for TV pairing approval (camera, AVFoundation; no ML SDK).
- **Mini-player** above the tab bar; lock-screen and Dynamic Island Now Playing.
- **CarPlay audio** in music mode ([car-audio.md](car-audio.md)).
- **Widgets, Spotlight, App Intents.**

## 9. Performance & resource budgets

Reference device: iPhone 12-class (A14), plus the iPhone 11 floor for memory.

| Metric | Budget |
|---|---|
| Cold start to cached Home | ≤ 1.0 s |
| Scroll | 60/120 fps, no dropped frames on rails |
| Play start, LAN direct play | ≤ 1.5 s |
| Play start, remote | ≤ 3 s |
| Play start, offline file | ≤ 1.0 s (new) |
| Seek, LAN | ≤ 0.8 s |
| Memory, browsing | ≤ 200 MB |
| Memory, playing 4K HDR + ASS | ≤ 350 MB (new) |
| Background download resume after app kill | 100% in lab runs (new) |
| Battery, 1 h 1080p HEVC local playback | ≤ 8% on iPhone 15 (new; verify baseline against Apple TV app) |
| App download size | ≤ 60 MB |

## 10. Risks & spikes

| Risk | Severity | Response |
|---|---|---|
| Local Network denied → app looks broken on first run | **High** (UX) | Pre-prompt (`APL-125`), recovery screen with a Settings deep link, manual address and cloud directory always offered (`APL-140`). |
| Background permission undetermined → iOS silently blocks LAN calls | Medium | Never start LAN discovery from the background before the user has answered ([apple.md §1.6](../../research/surfaces/apple.md)). |
| TrueHD/DTS software decode drains battery | Low–Medium | Core prefers lighter tracks on battery; server audio transcode. |
| SwiftUI behaviour changes per OS | Medium | iOS 26 floor; snapshot tests per OS. |
| HDR10+ via third-party `AVPlayer` unconfirmed | Low | Lab check in `APL-115`. |
| `RemuxAVPlayerEngine` content may not AirPlay as video (local remux, verify) | Medium | AirPlay always uses server HLS URLs via `AVPlayerEngine` ([airplay.md](airplay.md)). |

## 11. Changes to existing plans

| Plan / ticket | Change | Reason |
|---|---|---|
| [plans/00-program-plan.md §2](../../plans/00-program-plan.md), plans/05 | "iOS 17+" → **iOS 26+** | [apple.md §1.1](../../research/surfaces/apple.md) |
| `APL-033` | Split: (a) Bonjour browse with `NSBonjourServices`, **no entitlement**; (b) multicast entitlement request by Account Holder in Phase 0, only for SSDP/DLNA | [apple.md §1.6, §1.9](../../research/surfaces/apple.md) |
| plans/05 §6.7 "multicast networking needed for Bonjour" | Correct it: not needed for our own listed Bonjour type | TN3179 via [apple.md §1.6](../../research/surfaces/apple.md) |
| plans/05 §6.4 downloads | Add `BGContinuedProcessingTask` evaluation; store decision inputs with each download | [apple.md §1.6](../../research/surfaces/apple.md); [plex.md lesson 3](../../research/teardown/decompile/plex.md) |
| plans/05 §5.2 profile picker on iPhone | Phones skip the picker at launch unless child-locked | [context-of-use.md §4.2](../../research/surfaces/context-of-use.md) |
| plans/05 §8 lab | Floor device iPhone 11 (A13) instead of only SE 3rd gen | iOS 26 hardware floor |

## 12. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-139 | Browse own Bonjour type with NSBonjourServices (no entitlement) | feature | P0 | 2 | S | APL-009 | J3, GP-1 | Our servers appear in ≤ 3 s on iOS without the multicast entitlement; Info.plist lists every type used. |
| APL-140 | Local-network denied recovery screen with manual address | design | P0 | 2 | S | APL-125 | D4, GP-1 | With permission denied, the app explains the cause in one sentence and offers Settings, manual address and cloud directory. |
| APL-141 | Evaluate BGContinuedProcessingTask for user-started downloads | spike | P1 | 3 | S | APL-079 | J7, D15 | Written result: fit, limits and whether it replaces or complements background URLSession. |
| APL-142 | In-app account deletion path for accounts the app creates | feature | P1 | 3 | S | SRV-030 | A4 | Any account created from the app can be deleted from the app; App Review 5.1.1 checklist passes. |
| APL-143 | Battery and thermal budget test for local and software-decoded playback | test | P1 | 3 | S | APL-115 | D1 | Lab run records battery per hour for HEVC hardware and TrueHD software decode; CI flags > 10% regressions. |

## 13. Phase/milestone placement

| Phase | iOS milestone |
|---|---|
| 0 | Shared Apple spikes (see [tvos.md §13](tvos.md)); Account Holder requests multicast (if SSDP is in scope) and CarPlay entitlements (moved from Phase 2). |
| 1 | iOS skeleton signs in to the alpha server; Local Network pre-prompt designed. |
| 2 | Pairing approver (QR scan) ships early as part of the tvOS beta, because the TV golden path needs it. |
| 3 | **iPhone beta:** downloads, PiP, AirPlay, Cast sender, mini-player, music mode, CarPlay, widgets, remote mode. |
| 5 | **1.0 on the App Store** with iPadOS, tvOS, macOS. |
