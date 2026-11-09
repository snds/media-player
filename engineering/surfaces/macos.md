# Surface plan: macOS (Mac)

_Status: engineering plan. Nothing is built. Written 2026-10-29._
_Surface ID: `macos` · Tier 1 · Owner: Apple team · Backlog prefix `APL`._
_Reads with: [core/05-surface-adapter-contract.md](../core/05-surface-adapter-contract.md), [tvos.md](tvos.md) (shared engines), [plans/05-apple.md §5.6](../../plans/05-apple.md), [research/surfaces/apple.md §4, §8](../../research/surfaces/apple.md), [research/teardown/decompile/standalone-players.md](../../research/teardown/decompile/standalone-players.md) (IINA, VLC, mpv), [experience/](../../experience/) (02 surface variances)._

## 1. Intent

**A real Mac app, not a phone app on a big screen.**
Windows, a full menu bar, keyboard shortcuts for everything, drag and drop, and Apple's HDR on Mac displays (EDR, Extended Dynamic Range).
The watch experience matches the TV: same rails, same details, same player features and words. Density, hover and shortcuts change on purpose ([context-of-use.md §4.3](../../research/surfaces/context-of-use.md)).
The Mac is also where many owners run the server, so it is the natural place to start GP-1.

**Who uses it.** Members at a desk, enthusiasts with XDR displays, owners (R1/R2) managing the server, P4 music collectors.

**Tier 1.** Ships at 1.0. Beta in Phase 4. macOS uses the Apple family, not the Tauri desktop app (program plan §2).

## 2. Targets

| Item | Decision | Source |
|---|---|---|
| Minimum OS | **macOS 26, Apple silicon only** (arm64). Raise from "macOS 14+". macOS 27 is Apple-silicon-only; macOS 26 was the last Intel release. | [apple.md §4.1](../../research/surfaces/apple.md) |
| Chip tiers | M1/M2: HEVC and DV, no AV1 hardware. **M3 and later: AV1 hardware.** | [apple.md §4.1](../../research/surfaces/apple.md) |
| Displays | XDR (1,600-nit HDR), Studio Display (SDR + EDR headroom), external HDR monitors, HDMI TVs | same |

**Lab devices:** MacBook Air M1 (floor), MacBook Pro M3 or later with XDR (AV1, HDR reference), Mac mini on HDMI to the lab TV and Atmos receiver, Studio Display, an external HDR10 monitor.

## 3. Store & distribution

**Ship two builds from one codebase** ([apple.md §4.2, §4.7](../../research/surfaces/apple.md), `APL-107`):

| Build | Signing / updates | Limits | Why |
|---|---|---|---|
| **Mac App Store** | Apple signs; store updates; same record as iOS/tvOS (universal purchase, `APL-010`) | App Sandbox (guideline 2.4.5): file access only to user-picked folders via security-scoped bookmarks | Discovery, one purchase everywhere |
| **Direct download (DMG)** | Developer ID, hardened runtime, **notarization** (`notarytool`), every bundled dylib signed by us; updates by Sparkle with signed appcasts | None beyond hardened runtime | Local-folder library mode, no sandbox prompts, faster fixes |

- Since macOS 15, users cannot Control-click past Gatekeeper for unnotarized apps (verify), so notarization is mandatory in practice.
- **The server for Mac is a separate, direct-download-only package**, run as a launchd **daemon** (see §5 `NetworkAccess` and §11). The sandbox blocks the broad file access a media server needs ([apple.md §4.7](../../research/surfaces/apple.md)).
- Beta: TestFlight for the store build; a Sparkle beta channel for the direct build.
- LGPL: FFmpeg and libmpv dynamic libraries signed by us, relinking materials published (`APL-122`).

## 4. Tech stack & how the core links

- **UI:** SwiftUI with AppKit where needed (window management, menu bar extra, `NSEvent` media keys). Native macOS target, not Mac Catalyst (plan §5.6).
- **Core:** the same Rust app core, as the macOS slice of the shared `.xcframework` (arm64 only). Same view-state models as iPad; Mac layouts in the view layer.
- **Build flavours:** `AppStore` and `Direct` compile flags. The difference is limited to sandbox-related adapters (`FileStore` folder access, Sparkle, local-folder library). Feature logic stays in the core and is identical (risk in §10).
- **Local-file mode** (`APL-105`): play a dropped file with no server. The core's decision engine still runs, using the Mac's own capability profile with "server = none". No embedded mini-server (Plex "nano server" anti-pattern, [plex.md lesson 13](../../research/teardown/decompile/plex.md)).

## 5. Adapter contract implementation

Generated interfaces to implement (contract v0, CORE-127): Swift [`CoreAdapters.swift`](../../core/bindings/adapters/swift/CoreAdapters.swift), in [`core/bindings/adapters/`](../../core/bindings/adapters/).

| Interface | macOS implementation |
|---|---|
| `PlayerEngine` | `AVPlayerEngine`, `RemuxAVPlayerEngine` (if `APL-132` passes), `NativePipelineEngine` (compressed samples into `AVSampleBufferDisplayLayer`, validated by VLC 4's move to that layer, [standalone-players.md lesson 5](../../research/teardown/decompile/standalone-players.md)), `MPVEngine` via **OpenGL render API with IINA-style `itur_2100_PQ` + EDR layer**, not Metal, unless MPVKit's Metal path is proven (decision D-3). |
| `DisplayCaps` | Per `NSScreen`: `maximumPotentialExtendedDynamicRangeColorComponentValue` / current EDR headroom, HDR capability, refresh rates (ProMotion), and whether the screen is an external TV. DV signalling to external HDMI TVs is **not** available; Mac outputs HDR10/EDR (verify). Re-read on `NSApplication.didChangeScreenParametersNotification` and when a window moves between screens. |
| `AudioOutputCaps` | Core Audio device list (built-in, HDMI, USB DAC, AirPlay, Bluetooth), channel layout, sample rates. **Experimental:** AC-3/E-AC-3 passthrough over HDMI/S/PDIF via Core Audio non-mixable formats, as mpv/IINA do (verify on Apple silicon HDMI). No TrueHD/DTS bitstream. |
| `MediaSession` | `MPNowPlayingInfoCenter` + `MPRemoteCommandCenter`; media keys; Control Center Now Playing; menu bar extra for music (`APL-106`). |
| `SecureStore` | Keychain (data-protection keychain). |
| `FileStore` | Durable Application Support container. Store build: user-picked download folder and local-media folders via security-scoped bookmarks (`APL-084`). Direct build: any folder. |
| `NetworkAccess` | **Local Network privacy applies on macOS 15+**: prompt on first LAN access; no multicast entitlement needed on macOS ([apple.md §4.6](../../research/surfaces/apple.md)). Same pre-prompt and recovery screens as iOS. Bonjour via `NWBrowser`. |
| `BackgroundWork` | No OS limits. Downloads run in-process with `URLSession`; App Nap disabled only while downloading or playing. |
| `LauncherIntegration` | Widgets (`APL-098`), Spotlight (`APL-100`), App Intents (`APL-099`), Dock menu (Continue Watching), universal links (`APL-101`). |
| `InputModel` | Keyboard first (Space, ←/→, J/K/L, ⌘F, full shortcut list with a `⌘/` cheatsheet), mouse and trackpad (hover reveals chrome; scroll to scrub), game controllers. Keyboard focus uses the TV focus style with a thinner ring; hover is a separate, lighter state ([context-of-use.md §4.2](../../research/surfaces/context-of-use.md)). |
| `A11yBridge` | VoiceOver, Full Keyboard Access (`APL-112`), Reduce Motion, Increase Contrast, Reduce Transparency, caption style via `MediaAccessibility`. |
| `Notifications` | `UserNotifications` for download complete and server alerts (owners). |
| `CastHandoff` | AirPlay sender via `AVPlayerEngine` (system route picker). Our own hand-off and remote mode via server session commands. Apple Handoff with iPhone/iPad (`APL-096`). No Google Cast sender on Mac in v1 (§10). The Mac as an AirPlay *receiver* is a system feature with no app API ([airplay.md](airplay.md)). |
| `Entitlements` | None in v1. StoreKit 2 stub for the store build only; the direct build would need a separate licence path if a paid tier ever exists (`PGM-001`). |
| `TelemetrySink` | Off by default; opt-in crash reports to a self-hostable endpoint; "Copy diagnostics" in the Help menu (`APL-070`). |
| `Lifecycle` | Window and app lifecycle; closing the last window keeps music playing; sleep/wake pauses and saves progress; display reconfiguration re-probes and lets the core re-decide mid-play if HDR headroom vanished. |

## 6. Playback specifics

- **HDR via EDR.** `AVPlayerLayer`, `AVSampleBufferDisplayLayer` and the mpv OpenGL layer all render PQ content with EDR on HDR-capable screens ([apple.md §4.3](../../research/surfaces/apple.md); IINA proof in [decompile summary finding 8](../../research/teardown/decompile/00-summary.md)). On SDR screens the system tone-maps; the stream panel says "Tone-mapped for this display".
- **Dolby Vision:** through `AVPlayer` and the native pipeline on HDR displays. `MPVEngine` tone-maps DV in software (no DV).
- **Frame rate:** **no public per-app API** to switch display mode. ProMotion adapts. `CGDisplaySetDisplayMode` is a system-wide change and poor practice (App Store acceptability: verify). Decision: **no automatic mode switching in v1**; the 10-foot mode (`APL-108`) may offer an explicit, user-triggered switch in the direct build only, restored on exit (verify).
- **Audio:** LPCM over HDMI by default. Spatial audio on built-in speakers and AirPods. Optional AC-3/E-AC-3 passthrough if the spike passes (`APL-149`). TrueHD and DTS decode to PCM.
- **Subtitles:** the shared overlay (text, libass, bitmaps).
- **PiP:** public `AVPictureInPictureController` only, never IINA's private `PIP.framework` ([standalone-players.md](../../research/teardown/decompile/standalone-players.md)).
- **Per-display-mode audio delay** (MPC-HC idea) stored per output device.
- **Quirks:** moving a window between an HDR and an SDR screen mid-play must re-probe and re-render, never stall; M1/M2 have no AV1 hardware, so the core asks the server for HEVC when AV1 would need software decode at 4K.

## 7. Parity vs golden path

| GP | Parity | Why |
|---|---|---|
| GP-1 Server ready | **Adapted** | The Mac can *be* the server: the app links to the notarized server installer and shows its health. Discovery after the Local Network prompt. |
| GP-2 Pair/sign in | **Adapted** | Passkey with Touch ID, OIDC, invite link; can approve TVs by showing the TV's code entry. |
| GP-3 Who's watching | **Adapted** | Sheet on launch only when the server account has more than one profile on this Mac (plan §5.2). |
| GP-4 Home | **Adapted** | Same rails; hover arrows and "See all" grids; more cards per row. |
| GP-5 Find | **Full** | Toolbar search, ⌘F. |
| GP-6 Detail | **Adapted** | Two-column at wide sizes. |
| GP-7 Start playback | **Adapted** on Mac displays (EDR) · **Reduced** on an HDMI TV | No frame-rate switching, no DV signalling to the TV, no lossless bitstream. Stream panel explains. |
| GP-8 Watching | **Adapted** | Keyboard and mouse transport; popover track pickers; menu bar Playback menu; full stream panel with dropped frames. |
| GP-9 Finish | **Full** | |
| GP-10 Continue elsewhere | **Full** | Hand-off, AirPlay, Apple Handoff. |

## 8. Surface-specific features

- **Window model:** library window plus player windows; multiple windows; native full screen and Spaces; floating mini-player (`APL-102`).
- **Menu bar:** File, Edit, View, Playback, Window, Help (`APL-103`).
- **Local-file mode:** drag a file to play without a server (`APL-105`).
- **Music menu-bar extra** (`APL-106`).
- **10-foot mode** for a Mac on a TV, using the tvOS design (`APL-108`).
- **Server companion:** shows server status when the server runs on this Mac (owner role only).

## 9. Performance & resource budgets

Reference: MacBook Air M1.

| Metric | Budget |
|---|---|
| Cold start to cached Home | ≤ 0.8 s |
| Scroll | 60/120 fps |
| Play start, LAN direct play | ≤ 1.0 s |
| Play start, local file | ≤ 0.7 s (new) |
| Seek, LAN | ≤ 0.5 s |
| Memory, browsing | ≤ 400 MB |
| Window move HDR → SDR screen, re-render | ≤ 500 ms, no playback stop (new) |
| Download size | ≤ 80 MB |

## 10. Risks & spikes

| Risk | Severity | Response |
|---|---|---|
| Two Mac builds (store + direct) drift apart | Medium | Flavour differences limited to adapters; same CI test suite runs on both. |
| Local Network prompt for the **server** on Mac | Medium | Run the server as a launchd daemon (exempt); launchd *agents* are not exempt ([apple.md §4.6](../../research/surfaces/apple.md)). `SRV-237`. |
| MPVKit Metal path unverified (D-3) | Medium | Use IINA's OpenGL + EDR approach on macOS; `APL-005` checks Metal. |
| HDMI passthrough on Apple silicon unproven | Low | Spike `APL-149`; ship LPCM if it fails. |
| No refresh-rate switching | Low | Honest messaging; 10-foot mode explores an explicit switch. |
| No Google Cast sender on Mac | Low | Cast SDK has no macOS sender (verify); hand-off and AirPlay cover the need. |

## 11. Changes to existing plans

| Plan / ticket | Change | Reason |
|---|---|---|
| [plans/00-program-plan.md §2](../../plans/00-program-plan.md), plans/05 | "macOS 14+" → **macOS 26+, Apple silicon only** | [apple.md §4.1](../../research/surfaces/apple.md) |
| plans/05 §6.3 `MPVEngine` row ("Metal/MoltenVK") | On macOS: OpenGL render API + PQ/EDR layer (IINA model) unless D-3 proves Metal | [standalone-players.md lesson 4](../../research/teardown/decompile/standalone-players.md) |
| [plans/01-server.md](../../plans/01-server.md), `SRV-016` | Mac server packaging = notarized pkg installing a launchd **daemon** | Local Network exemption; sandbox ([apple.md §4.6, §4.9](../../research/surfaces/apple.md)) |
| plans/05 §5.6 "external TV frame-rate matching is limited" | Make explicit: none in v1; optional user-triggered switch in 10-foot mode, direct build only (verify) | No public API |

## 12. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-149 | Spike: AC-3/E-AC-3 passthrough over HDMI on Apple silicon | spike | P2 | 4 | S | APL-061 | D3 | Written result on M1 and M3 Mac mini to the lab receiver; passthrough either confirmed or dropped. |
| APL-150 | MPVEngine on macOS via OpenGL render API with PQ + EDR layer | feature | P1 | 4 | M | APL-005 | D2, D-3 | HDR10 file shows EDR highlights through MPVEngine on an XDR display; no private APIs. |
| APL-151 | Re-probe and re-render when a window moves between HDR and SDR screens | feature | P1 | 4 | S | APL-104 | D2 | Moving the player window between screens keeps playback and switches EDR/tone-map within 500 ms. |
| APL-152 | Run the same CI suite on App Store and direct Mac builds | test | P0 | 4 | S | APL-107 | — | Both flavours build and pass all tests on every merge. |
| SRV-237 | Mac server as notarized pkg installing a launchd daemon | infra | P1 | 4 | M | SRV-016 | A4 | Server installs, survives reboot, and reaches the LAN without a Local Network prompt. |

## 13. Phase/milestone placement

| Phase | macOS milestone |
|---|---|
| 0 | Shared Apple spikes; `APL-005` covers macOS Metal vs OpenGL. |
| 1 | macOS slice of the core in CI. |
| 4 | **Mac beta:** windows, menus, shortcuts, EDR, local-file mode, direct build with Sparkle, server package. |
| 5 | **1.0** on the Mac App Store and as a notarized download. |
