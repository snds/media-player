# Surface plan: tvOS (Apple TV)

_Status: engineering plan. Nothing is built. Written 2026-10-29._
_Surface ID: `tvos` · Tier 1 · Owner: Apple team · Backlog prefix `APL`._
_Reads with: [core/05-surface-adapter-contract.md](../core/05-surface-adapter-contract.md), [core/02-playback-core.md](../core/02-playback-core.md), [plans/05-apple.md](../../plans/05-apple.md), [research/surfaces/apple.md §3](../../research/surfaces/apple.md), [parity-matrix.md](../parity-matrix.md), and the experience set in [experience/](../../experience/) (00 golden path, 02 surface variances, 03 journeys by surface)._

## 1. Intent

**Apple TV is one of the two reference surfaces for the golden path.** The other is [android-tv.md](android-tv.md).
Every other surface is measured against what the user sees and hears here.

It must feel like Apple's own TV app, only library-first: fast from cache, quiet, artwork-led, with focus that is never lost.
The picture must be right first time: Dolby Vision badge on the TV, the display switched to the film's frame rate, and the best sound the Apple TV can send.
When the Apple TV cannot do something (TrueHD or DTS bitstream, Dolby Vision profile 7 full enhancement layer), the app says so in one plain sentence. It never fails silently.

**Who uses it.** The whole household in a shared room (P1–P3, P7 children; see [docs/01-user-roles-and-personas.md](../../docs/01-user-roles-and-personas.md)). The enthusiast (P8-type) cares about the stream panel. Nobody types on it ([research/surfaces/context-of-use.md §4.1](../../research/surfaces/context-of-use.md) rule 7).

**Tier 1.** Golden-path parity is required. Ships as a TestFlight beta in Phase 2 and at 1.0 in Phase 5.

## 2. Targets

| Item | Decision | Source |
|---|---|---|
| Minimum OS | **tvOS 26.** Covers Apple TV 4K 2nd gen and later (and the 1st gen 4K, which stops at 26). Revisit tvOS 27 (drops A10X) in `APL-007` with lab data. | [apple.md §3.1](../../research/surfaces/apple.md), `APL-007` |
| Dropped | Apple TV HD (A8). tvOS 27 dropped it. Close `APL-008` as "No". | [apple.md §3.1](../../research/surfaces/apple.md) |
| Chips | A10X (1st gen 4K, tvOS 26 only), A12 (2nd gen), A15 (3rd gen, adds HDR10+), **A19 (4th gen, ships 13 Nov 2026: AV1 hardware decode, DV profiles 8.1 and 5 listed, HDR10+, HLG, HDMI 2.1 with QMS, Wi-Fi 7)** | [apple.md §3.1](../../research/surfaces/apple.md) |
| Max output | 2160p60. No 4K120, no 8K. | [apple.md §3.3](../../research/surfaces/apple.md) |
| Expected install base | 2nd and 3rd gen dominate for years (4th gen is $299). AV1 on Apple TV stays rare. | [apple.md §3.1](../../research/surfaces/apple.md) |

**Lab devices** (replaces the Apple TV rows in `APL-117` and plan §8):

| Device | Why |
|---|---|
| Apple TV 4K 2nd gen (A12) | Lowest supported chip; memory and focus budgets are set here |
| Apple TV 4K 3rd gen (A15, Ethernet) | Most common unit; HDR10+ |
| Apple TV 4K 4th gen (A19) | AV1, DV 8.1/5 as listed, new remote |
| LG C-series OLED (DV, HDR10, no HDR10+) + Samsung (HDR10+, no DV) | Both sides of the HDR format split |
| Denon/Marantz Atmos receiver | Checks MAT/Atmos and LPCM 7.1 actually reach the receiver |

## 3. Store & distribution

- **Store:** App Store only. tvOS has no EU or Japan alternative distribution ([apple.md §3.7](../../research/surfaces/apple.md)).
- **Account:** Apple Developer Program, organisation account with D-U-N-S (`APL-006`). Only the Account Holder can request entitlements and accept new agreements ([apple.md §8.1](../../research/surfaces/apple.md)).
- **One App Store record** with iOS, iPadOS and macOS (universal purchase, recommended in `APL-010`). Bundle and extension IDs per `APL-009`.
- **Review:** about 24–48 h; every update reviewed. Main risks ([apple.md §8.5](../../research/surfaces/apple.md)):
  - Guideline 2.1: reviewers need a **working demo server and login**. This is a launch blocker shared with every store (`APL-121`, and `SRV-236` proposed in [server-targets.md](server-targets.md)).
  - Guideline 4.2: a screen that only says "enter server address" invites rejection. First launch shows discovery, the demo server and a "set up a server" explainer.
  - Guidelines 5.2.1–5.2.3: no copyrighted posters in screenshots or on the demo server; no store copy about downloading or indexers.
  - Guideline 2.5.2: no downloaded code. Server-sent layouts are data, never code.
- **Beta:** TestFlight internal (100) and external (10,000) groups; builds expire after 90 days ([apple.md §8.2](../../research/surfaces/apple.md), `APL-119`).
- **Signing and updates:** Apple signs; store updates only. Every spring, Apple raises the minimum Xcode/SDK (next: Xcode 27 SDK around April 2027, verify date).
- **Licensing:** FFmpeg (LGPL, demux and selected decoders) and MPVKit as dynamic frameworks we sign; relinking materials published (`APL-021`, `APL-122`, `PGM-010`).
- **Privacy:** privacy manifest and "Data Not Collected" except opt-in diagnostics (`APL-120`). Accessibility Nutrition Labels: voluntary now, mandatory later (no date) ([apple.md §1.5](../../research/surfaces/apple.md)).

## 4. Tech stack & how the core links

- **UI:** SwiftUI, with UIKit focus views wrapped where SwiftUI focus falls short (plan §4; Swiftfin lesson). No web views exist on tvOS ([apple.md §3.2](../../research/surfaces/apple.md)).
- **Shared Swift:** the `CoreBridge`, `DesignSystem`, `Features/*`, `Playback`, `Playback/Output` and `Platform` modules from [plans/05-apple.md §6.1](../../plans/05-apple.md). The tvOS target adds the Top Shelf extension.
- **Core:** the Rust app core as a static library inside an `.xcframework`, with Swift bindings generated by UniFFI (`APL-014`, `CORE-010`). `aarch64-apple-tvos` and `aarch64-apple-tvos-sim` are now Tier 2 Rust targets (without host tools). Confirm which stable Rust release ships prebuilt std before `APL-014` (verify) ([apple.md §3.2](../../research/surfaces/apple.md)).
- **What the core owns here:** the API client, sync, the view-state models for every screen, navigation intents, the playback decision with reason codes, the player state machine, track selection, the media-browse API (which feeds Top Shelf), feature flags, strings, diagnostics. See [core/01-app-core.md](../core/01-app-core.md) and [core/02-playback-core.md](../core/02-playback-core.md).
- **What Swift owns:** views, focus, the engines, the output service, and the OS integrations listed in §5.
- **Storage rule that changes the core on this surface.** tvOS guarantees only about **500 KB** of persistent storage (`UserDefaults`) plus the Keychain. Caches can be purged whenever the app is not running ([apple.md §3.2](../../research/surfaces/apple.md); old guidance, verify current docs, but every major app behaves as if it applies). So on tvOS **the core database is a rebuildable cache**, not a store of record. The server is the source of truth (A4). Unsynced events (watch progress) are flushed to the server on every pause, stop and backgrounding, and the tiny unsent tail is mirrored into `UserDefaults`.

## 5. Adapter contract implementation

Generated interfaces to implement (contract v0, CORE-127): Swift [`CoreAdapters.swift`](../../core/bindings/adapters/swift/CoreAdapters.swift), in [`core/bindings/adapters/`](../../core/bindings/adapters/).

One row per interface in [core/05-surface-adapter-contract.md](../core/05-surface-adapter-contract.md).

| Interface | tvOS implementation |
|---|---|
| `PlayerEngine` | Four implementations behind one Swift `PlaybackEngine` protocol, chosen per item by the core decision, never by the user: `AVPlayerEngine` (server HLS, native MP4), `RemuxAVPlayerEngine` (new; in-process MKV → fMP4 into `AVPlayer`), `NativePipelineEngine` (FFmpeg demux → compressed samples → `AVSampleBufferDisplayLayer`), `MPVEngine` (fallback for VC-1/MPEG-2). Details in §6. |
| `DisplayCaps` | `AVPlayer.availableHDRModes`, `eligibleForHDRPlayback`, `UIScreen` mode, `AVDisplayManager.isDisplayCriteriaMatchingEnabled` (Match Content on/off), chip-derived AV1 flag (A19 only). Re-read on `UIScreen` mode change and on app foreground. |
| `AudioOutputCaps` | `AVAudioSession` current route (HDMI, AirPlay, Bluetooth), `maximumOutputNumberOfChannels`, spatial/Atmos availability, plus the derived flag **"MAT available via AVFoundation"**. Never reports TrueHD/DTS bitstream (impossible on Apple TV). |
| `MediaSession` | `MPNowPlayingInfoCenter` + `MPRemoteCommandCenter`; Siri Remote play/pause, skip and scrub; Control Center on iPhone shows Apple TV playback. |
| `SecureStore` | Keychain (device-local; tokens, server certificates pinned on pairing). Uses the tvOS user-management entitlement so each tvOS user can get their own keychain (entitlement name verify). |
| `FileStore` | **Purgeable only.** Core SQLite and image cache live in `Caches`. The adapter reports durability class `purgeable` so the core treats a missing database as "cold start, rebuild from server" (core side: `CORE-117` in [core/03-data-sync-offline.md](../core/03-data-sync-offline.md); the contract needs a durability flag). Settings live in `UserDefaults` under a 64 KB self-imposed budget. |
| `NetworkAccess` | `NWBrowser` for Bonjour (our `_<service>._tcp` type). **No Local Network prompt on tvOS** ([apple.md §3.6](../../research/surfaces/apple.md)). Multicast entitlement need on tvOS: verify. TLS: our DNS name + real certificate (A6) first; trust-on-first-use pin for self-signed LAN servers only where `AVPlayer` accepts it (see §10). |
| `BackgroundWork` | None beyond audio. No background downloads, no background sync. Sync runs in foreground and on `sceneDidEnterBackground` (short finite task). No downloads feature on tvOS (plan J7 "—"). |
| `LauncherIntegration` | **Top Shelf only** (`TVTopShelfContentProvider`, sectioned style: Continue Watching + Recently Added), fed from the core media-browse API via an App Group (`APL-097`, `APL-131`). Deep links via our URL scheme. **No Apple TV app "Up Next"**: that needs the Video Partner Program for paid subscription catalogues ([apple.md §1.4](../../research/surfaces/apple.md)). |
| `InputModel` | tvOS focus engine (`focusSection`, `prefersDefaultFocus`, focus memory per rail, `APL-028`). Siri Remote clickpad and touch ring; older touch remote; game controllers; Continuity Keyboard from iPhone appears on text fields automatically; Siri dictation for search. |
| `A11yBridge` | VoiceOver labels/values/hints and rail position ("Row: Continue Watching, 3 of 12", `APL-109`, `APL-110`); Bold Text, Reduce Motion, Increase Contrast, Reduce Transparency; caption style and audio-description preference via `MediaAccessibility`; tvOS 27 larger-text option (how apps read it: verify). |
| `Notifications` | None user-facing on tvOS. In-app toasts only. |
| `CastHandoff` | Receives our own hand-off ("Play on Living Room") via the server WebSocket session commands (`CORE-065`). Is an AirPlay *target* as a system feature (see [airplay.md](airplay.md)). No Google Cast receiver on tvOS. |
| `Entitlements` | None in v1 (free app). StoreKit 2 adapter stubbed behind a flag until the business model is decided (`PGM-001`, `APL-010`). |
| `TelemetrySink` | Off by default (A12). Opt-in crash reports to a self-hostable endpoint (`APL-124`); diagnostics bundle on "Report a problem" (`APL-070`, `CORE-083`), including the full capability dump. |
| `Lifecycle` | `scenePhase` → core suspend/resume. On background: save progress, restore display mode, stop engines. On memory warning: drop image cache and decoded subtitle bitmaps, keep the player. On cold start with a purged database: show cached-nothing skeleton, then rebuild Home from server in priority order (Continue Watching first). |

## 6. Playback specifics

### 6.1 Engines and when each runs

| Engine | Use | Keeps |
|---|---|---|
| `AVPlayerEngine` | Stage 1 default: server fMP4/CMAF HLS remux (`SRV-074`), native MP4/MOV. Always for AirPlay. | DV, HDR10, HLG, Match Content (automatic), E-AC-3 Atmos as MAT, PiP |
| `RemuxAVPlayerEngine` (**new**) | Stage 2 candidate A: MKV direct play by remuxing MKV → fragmented MP4 **inside the app** and feeding `AVPlayer` (the Nuvio "Aether" design) | Everything `AVPlayer` gives, including Atmos-as-MAT, with no server remux |
| `NativePipelineEngine` | Stage 2 candidate B: FFmpeg demux → **compressed** HEVC/AV1 samples with a DV format description (`dvh1`/`dvhe` + `dvcC`) → `AVSampleBufferDisplayLayer`; audio via `AVSampleBufferAudioRenderer` + `AVSampleBufferRenderSynchronizer` | DV signalling (proven by Infuse on tvOS 17+), PiP via `ContentSource`. **Atmos/MAT unconfirmed.** |
| `MPVEngine` | Fallback for codecs without hardware decode (VC-1, some MPEG-2) | Plays locally instead of transcoding; tone-maps HDR in software; no DV badge |

**Rule for the native pipeline:** enqueue compressed samples. Do not decode to pixel buffers with VideoToolbox and draw them ourselves; that path loses Dolby Vision signalling ([apple.md §3.3](../../research/surfaces/apple.md); verify, but consistent with all reports). This corrects plan §6.3, which allowed either.

**Choosing between A and B is the job of `APL-001`.** The spike tests both on the same file. Pass criteria are extended (see §11):
1. DV badge on the TV; 23.976 Hz switch; A/V drift ≤ ±20 ms over 2 h; seek ≤ 1 s (unchanged).
2. **An E-AC-3 JOC (Atmos) track reaches the receiver as Dolby MAT / Atmos from the custom pipeline.** If `AVSampleBufferAudioRenderer` cannot emit MAT, candidate B loses Atmos, and either B sends audio through an AVFoundation path or A wins outright.
3. PGS subtitles render correctly over both.
Decision rule: if A passes items 1–3, A becomes the Stage 2 default because one engine then gives DV, Atmos, Match Content, AirPlay and PiP. B is kept only for cases A cannot remux (verify which).

### 6.2 Capability probes (sent to the core as the device capability profile, `CORE-040`, `APL-057`)
- Video: `availableHDRModes` (HDR10, DV, HLG bitmask), HDR10+ (A15 and A19), `VTIsHardwareDecodeSupported` per codec, AV1 = A19 only, max 2160p60.
- Display: current mode, Match Content enabled, user's tvOS format setting (SDR/HDR10/DV).
- Audio: route type, max channels, "MAT available", "LPCM multichannel max = 8".
- Subtitles: all formats renderable by our overlay (text, ASS via libass, PGS/VobSub bitmaps).
- Re-probe on display change, audio-route change and foreground.

### 6.3 HDR and Dolby Vision
- DV profiles 5 and 8.1 play natively (8.4 also reported). Profile 7 plays base layer only; **FEL is impossible on any Apple device** ([apple.md §3.3](../../research/surfaces/apple.md)). The server converts P7 → P8.1 (`SRV-003`, `SRV-081`, `CORE-044`). The stream panel says "Dolby Vision (converted from profile 7; enhancement layer not supported on Apple TV)".
- HDR10+ on 3rd and 4th gen; 2nd gen plays HDR10.
- If the TV reports no DV, the core picks HDR10 base (P8.1) or asks the server for tone-mapping (P5 has no HDR10 base; `SRV-077`).

### 6.4 Frame rate and dynamic range
- The **output service** (`APL-130`) owns `UIWindow.avDisplayManager`. For non-`AVPlayer` engines it sets `preferredDisplayCriteria = AVDisplayCriteria(refreshRate:formatDescription:)` before the first frame, waits for `isDisplayModeSwitchInProgress` to clear, and sets it to `nil` on stop, error, early exit and backgrounding (Plex bug lesson, `APL-058`).
- Honours the user's tvOS Match Content settings. Our own override in Settings.
- Newer initializers in the tvOS 26/27 SDK: check Xcode 27 headers (verify).
- Per-display-mode audio delay saved in settings (MPC-HC idea, [standalone-players.md lesson 9](../../research/teardown/decompile/standalone-players.md)).

### 6.5 Audio
- Apple TV **never bitstreams** TrueHD, DTS, DTS-HD MA or DTS:X. HDMI carries LPCM up to 7.1, or Dolby MAT 2.0 with Atmos, plus Dolby Digital for some content ([apple.md §3.3](../../research/surfaces/apple.md)).
- Order of preference, decided by the core with reason codes:
  1. E-AC-3 JOC track present → play it through Apple's stack → Atmos as MAT.
  2. TrueHD Atmos → **option chosen in `APL-011`** (now three options, see §11): (a) Dolby MAT licence; (b) **APAC route**: decode TrueHD objects with the Apache-2.0 decoder, render to 7.1.4, encode to APAC, play through Apple's stack, which sends MAT/Atmos (tvOS 26+, 48 kHz reported, experimental, lossy, licence unclear); (c) LPCM 7.1 (default until decided).
  3. DTS / DTS-HD MA → FFmpeg decode to LPCM; DTS:X objects lost (APAC route also claimed for DTS:X, verify).
- The stream panel states what happened ("TrueHD Atmos → 7.1 PCM. Apple TV cannot send TrueHD to receivers.").

### 6.6 Subtitles
- `AVPlayer` renders WebVTT and CEA-608/708 natively. Everything else goes through one overlay renderer for all engines: text with system caption style, ASS via libass into a Metal texture, PGS/VobSub bitmaps (`APL-072`, `APL-004`).
- tvOS 27 adds larger, customisable subtitle styles in system settings; read via `MediaAccessibility` (`APL-075`).

### 6.7 Known model quirks
| Model | Quirk |
|---|---|
| 1st gen 4K (A10X) | HDMI 2.0; tvOS 26 maximum. If kept, test HEVC 10-bit high bitrates. |
| 2nd gen (A12) | No HDR10+; tightest memory. |
| 4th gen (A19) | Only model with AV1. DV profiles listed explicitly; earlier models' DV profiles are inferred from practice (verify on lab units). |
| All | No refresh-rate switch unless Match Content is on in tvOS settings. |

## 7. Parity vs golden path

| GP | Parity | Why |
|---|---|---|
| GP-1 Server ready | **Adapted** | The TV cannot set up a server. It finds servers by Bonjour with no prompt, offers the demo server, and shows a QR code that opens setup instructions on a phone or computer. |
| GP-2 Pair/sign in | **Full** (reference) | Device code + QR; the phone approves (`APL-034`, `APL-035`). No typing. |
| GP-3 Who's watching | **Full** (reference) | Large avatars, PIN by remote (`APL-038`). Adds an optional mapping from tvOS user to our profile so the picker can be skipped when the tvOS user is known. |
| GP-4 Home | **Full** (reference) | Cache-first rails (`APL-042`, `APL-043`). After a cache purge the first launch is a network cold start; the budget in §9 covers it. |
| GP-5 Find | **Full** | On-screen keyboard, Siri dictation, iPhone Continuity Keyboard (`APL-051`, `APL-052`). |
| GP-6 Detail | **Full** (reference) | `APL-047`. |
| GP-7 Start playback | **Full** (reference) | DV, Match Content, Atmos-as-MAT where the source has E-AC-3. Lossless bitstream is N/A by hardware; explained in the stream panel. |
| GP-8 Watching | **Full** (reference) | Track pickers, stream panel, skip intro, PiP (tvOS 14+). |
| GP-9 Finish | **Full** | Up next from server markers; display mode restored; progress saved. |
| GP-10 Continue elsewhere | **Adapted** | Continue Watching rail and Top Shelf work. The Apple TV app's Up Next row is **N/A** (Video Partner Program only). Hand-off from phone arrives via server session commands. |

## 8. Surface-specific features

- **Top Shelf** (sectioned): Continue Watching, then Recently Added. Each item deep-links into playback or details (`APL-097`).
- **tvOS user profiles:** map tvOS users to our profiles; per-user keychain (entitlement verify).
- **Siri / App Intents:** "Play the next episode of …". tvOS 27 brings the new Siri (hands-free on 4th gen); App Intents scope on tvOS: verify (`APL-099`).
- **Continuity Keyboard** from iPhone on every text field (free; test it).
- **Stream panel** at full depth (J5): codec, HDR/DV profile, display mode, audio path, engine, play method and reason.
- **No downloads** on tvOS. Storage is a cache.

## 9. Performance & resource budgets

Measured on Apple TV 4K 2nd gen (A12) unless stated. Inherits [plans/05-apple.md §5.9](../../plans/05-apple.md).

| Metric | Budget |
|---|---|
| Cold start to cached Home | ≤ 1.2 s |
| Cold start after cache purge (network, LAN) | ≤ 2.5 s to first rail (new) |
| Focus change visible | ≤ 100 ms |
| Rail scroll | 60 fps, no dropped frames |
| Play start, LAN direct play | ≤ 1.5 s (≤ 2.0 s via `RemuxAVPlayerEngine`, spike sets the final number) |
| Play start, remote | ≤ 3 s |
| Seek, LAN | ≤ 0.8 s |
| Memory, browsing | ≤ 250 MB |
| Memory, playing 4K DV + PGS | ≤ 400 MB (new; verify against A12 limits in `APL-001`) |
| `UserDefaults` use | ≤ 64 KB (well under the ~500 KB guarantee) |
| App download size | ≤ 60 MB |
| Display restored after stop/error | 100% of lab runs |

## 10. Risks & spikes

| Risk | Severity | Response |
|---|---|---|
| `AVSampleBufferAudioRenderer` cannot emit MAT → custom pipeline loses Atmos | **High** | `APL-001` week 1 tests it; `RemuxAVPlayerEngine` is the fallback design. |
| In-process MKV → fMP4 remux misses edge cases (odd timestamps, PGS, chapter seeks) | Medium | `APL-132` spike; fall back to server remux (Stage 1). |
| APAC route licence status unknown | Medium | `APL-011` gets a legal read (`PGM-012`). Ship LPCM 7.1 until cleared. |
| Storage purge breaks offline DB and image cache | Medium | Rebuildable-cache design (§4); purge test in CI (`APL-134`). |
| `AVPlayer` against a self-signed LAN certificate needs resource-loader workarounds (verify) | Medium | Prefer A6 DNS name + real TLS on LAN too; spike `APL-135`. |
| DV P7 FEL users expect "real" DV | Medium | Plain explanation in the stream panel. |
| MPVKit Metal path unverified (decision D-3) | Medium | `APL-005` must confirm MPVKit's Metal patch on tvOS; otherwise drop `MPVEngine` on tvOS and let the server transcode VC-1/MPEG-2 ([standalone-players.md lesson 4](../../research/teardown/decompile/standalone-players.md)). |
| Rust tvOS toolchain churn | Low–Medium | Pin Rust version; CI on the tvOS simulator target. |

## 11. Changes to existing plans

| Plan / ticket | Change | Reason |
|---|---|---|
| [plans/00-program-plan.md §2](../../plans/00-program-plan.md) app table, [plans/05-apple.md](../../plans/05-apple.md) | "tvOS 17+" → **tvOS 26+** | tvOS 27 dropped two models; SwiftUI parity ([apple.md §3.1](../../research/surfaces/apple.md)) |
| `APL-008` | Close: **No** Apple TV HD | Dropped by tvOS 27 |
| plans/05 §6.3 engines | Add `RemuxAVPlayerEngine` as Stage 2 option A; native pipeline must enqueue **compressed** samples for DV | [apple.md §3.3, §3.9](../../research/surfaces/apple.md) |
| `APL-001` acceptance | Add: "E-AC-3 Atmos reaches receiver as MAT from the custom pipeline"; test both Stage 2 options on the same file | [apple.md §3.9](../../research/surfaces/apple.md) |
| `APL-011` | Three options: Dolby MAT licence, **APAC re-render**, LPCM 7.1 | [apple.md §3.3](../../research/surfaces/apple.md) |
| plans/05 §6.2, §6.4 | On tvOS the core DB and images are a **purgeable cache**; only tokens and settings persist | ~500 KB rule |
| plans/05 §6.3 `MPVEngine` "Metal/MoltenVK" | Mark unverified; tied to decision D-3 | [decompile 00-summary D-3](../../research/teardown/decompile/00-summary.md) |
| plans/05 §8 lab | Remove Apple TV HD; add 4th gen A19 and a Samsung HDR10+ set | Hardware changes |
| plans/05 §6.8 "self-signed certs pinned on first pairing" | Keep for the API; for media URLs played by `AVPlayer`, prefer A6 real TLS | AirPlay/Cast receivers and `AVPlayer` handle self-signed poorly (verify) |

## 12. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-132 | Spike: in-process MKV → fMP4 remux into AVPlayer on tvOS | spike | P0 | 0 | M | APL-001 | J5, D1, D2 | Reference MKV (HEVC DV 8.1 + E-AC-3 JOC + PGS) plays with DV badge, MAT/Atmos at receiver, Match Content, seek ≤ 1 s; written pass/fail. |
| APL-133 | Build RemuxAVPlayerEngine (if APL-132 passes) | feature | P0 | 2 | L | APL-132, APL-053 | D1, D2, D3 | MKV files from the reference library direct-play through AVPlayer without server remux; engine and reason logged. |
| APL-134 | Treat tvOS core database and image cache as purgeable | feature | P0 | 2 | M | CORE-117, CORE-032 | D10, A4 | After a forced cache purge the app starts, rebuilds Home from server in ≤ 2.5 s on LAN, and loses no synced progress. |
| APL-135 | Spike: AVPlayer media over self-signed LAN TLS vs A6 certificate | spike | P1 | 0 | S | SRV-180, SRV-121 | A6 | Written result for both cert types on tvOS and iOS, with the chosen default. |
| APL-136 | Map tvOS users to profiles with user-management entitlement | feature | P1 | 2 | M | APL-038, CORE-125 | J10, GP-3 | When a mapped tvOS user is active, the profile picker is skipped and that user's keychain is used. |
| PGM-038 | Legal read on TrueHD → APAC → MAT route | decision | P1 | 0 | S | PGM-012 | A8 | Written counsel opinion on Dolby/DTS exposure; APL-011 updated with option C status. |
| APL-137 | Build APAC re-render path for TrueHD Atmos (if cleared) | feature | P2 | 5 | L | PGM-038, APL-059 | D3 | TrueHD Atmos test files reach the lab receiver as Atmos via MAT; stream panel names the path. |
| APL-138 | Add Apple TV 4K 4th gen and HDR10+ TV to the lab | infra | P0 | 1 | S | APL-117 | — | Devices on the lab network and in the automated playback run. |

## 13. Phase/milestone placement

| Phase | tvOS milestone |
|---|---|
| 0 | `APL-001` (both Stage 2 options), `APL-002`, `APL-003`, `APL-005` (Metal check), `APL-132`, `APL-135`, `PGM-038`. Decisions `APL-007`, `APL-008`, `APL-011`. Org account and entitlements requested by the Account Holder. |
| 1 | Workspace and CoreBridge; tvOS skeleton signs in to the alpha server; 4th gen in the lab (`APL-138`). |
| 2 | **TestFlight beta.** Golden path GP-1…GP-10 on tvOS; `AVPlayerEngine` plus the winning Stage 2 engine; output service; stream panel; Top Shelf; purgeable cache; demo server live. |
| 3–4 | Hardening; MPVEngine (if D-3 passes); Siri/App Intents. |
| 5 | **1.0 on the App Store.** VoiceOver audit, performance budgets green, review notes with demo server. APAC path only if cleared. |
