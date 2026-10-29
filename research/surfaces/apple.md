# Surface research: Apple (iPhone, iPad, Apple TV, Mac, Vision Pro, CarPlay, AirPlay)

_Status: research for planning. Nothing is built. Facts checked on 2026-10-29. Anything marked "(verify)" is not confirmed from a primary source._
_Feeds: [plans/05-apple.md](../../plans/05-apple.md), [backlog/apple.md](../../backlog/apple.md) (`APL`). Builds on [mobile/TV teardown](../teardown/mobile-tv.md)._

## Short answer

1. **The Apple plan holds, but its minimum OS versions are too low.** tvOS 27 (released 14 Sep 2026) dropped Apple TV HD and the first Apple TV 4K. iOS 27 runs on iPhone 11 and later. macOS 27 runs on Apple silicon only. By our 1.0 (about mid-2028), "OS 26 and later" is the sensible floor, not "17+".
2. **A new Apple TV 4K (4th gen, A19 chip) ships 13 Nov 2026 at $299.** Apple's spec page now lists **Dolby Vision profiles 8.1 and 5**, HDR10+, HLG and a **hardware AV1 decoder**. It still has **no lossless audio passthrough** (no TrueHD or DTS bitstream).
3. **Our two-stage playback plan is right.** Stage 1: `AVPlayer` (Apple's built-in player) fed by server HLS. Stage 2: our own FFmpeg-demux → `AVSampleBufferDisplayLayer` pipeline. Infuse and the open-source Nuvio tvOS app prove a custom pipeline can show Dolby Vision on tvOS 17+. Profile 7 full enhancement layer (FEL) is still impossible on any Apple device.
4. **Atmos still only reaches the receiver as Dolby MAT through Apple's own playback path.** New in October 2026: an open-source route renders TrueHD Atmos objects into Apple's APAC format (Apple Positional Audio Codec), which tvOS then sends as MAT. It is lossy and experimental, but it may let us offer "TrueHD Atmos → Atmos" **without a Dolby licence** (verify licensing).
5. **The App Store accepts self-hosted media clients** (Infuse, VLC, Swiftfin, Plex, Emby). The real review risks are: guideline 2.1 (reviewers need a working **demo server and login**), 5.2.3 (nothing that looks like a piracy or download tool) and copyrighted posters in screenshots.
6. **Payments rules changed a lot.** In the **US storefront**, apps may link to outside purchases with no entitlement (court order, April 2025); an appeals court (Dec 2025) let Apple charge a cost-based fee again, and the amount is still undecided. In the **EU**, new single business terms take effect **1 Oct 2026** (5% Core Technology Commission outside the App Store). **Japan** allows other app stores since 18 Dec 2025. A free app has none of these problems.
7. **Local discovery needs paperwork on iOS.** We need the Local Network usage text, a `NSBonjourServices` list, and possibly the **multicast entitlement**, which only the account holder can request. tvOS has no Local Network prompt at all. macOS 15+ does.
8. **Two plan items are not possible.** We can't feed the Apple TV app's "Up Next" row (that needs Apple's Video Partner Program, for paid subscription services). On tvOS we also can't rely on persistent local storage beyond about 500 KB. Top Shelf is our home-screen surface. The offline database on tvOS must be a rebuildable cache.

## Comparison table

| Item | iPhone (iOS) | iPad (iPadOS) | Apple TV (tvOS) | Mac (macOS) | Vision Pro (visionOS) | CarPlay |
|---|---|---|---|---|---|---|
| Current OS (Oct 2026) | iOS 27 | iPadOS 27 | tvOS 27 | macOS 27 | visionOS 27 | (iOS 27) |
| Oldest hardware on current OS | iPhone 11 / SE 2 | (verify list) | Apple TV 4K 2nd gen (2021) | M1 Macs (Apple silicon only) | Vision Pro (M2) | — |
| Suggested minimum for 1.0 | iOS 26 | iPadOS 26 | tvOS 26 | macOS 26 (or 15) | visionOS 26 | iOS 26 |
| HW AV1 decode | A17 Pro and later | M4 / A17 Pro and later | 4th gen only | M3 and later | M5 model only (verify) | n/a |
| Dolby Vision (AVPlayer) | Yes (5, 8.x) | Yes | Yes; spec lists 8.1 + 5 (4th gen) | Yes, on HDR/EDR displays | Yes (verify profiles) | n/a |
| HDR10+ | Yes | Yes | 3rd gen and 4th gen | Yes (verify) | (verify) | n/a |
| Frame-rate / range switching | n/a (panel adapts) | n/a; external display limited | `AVDisplayManager` + `AVDisplayCriteria` | No public API (verify) | System-managed | n/a |
| Lossless bitstream (TrueHD/DTS) | No | No | No | No (except S/PDIF tricks, verify) | No | n/a |
| Atmos to receiver | AirPlay / headphones spatial | Same | E-AC-3 JOC → MAT 2.0 via AVPlayer | Built-in speakers spatial; HDMI MAT (verify) | Spatial | n/a |
| Local Network prompt | Yes (iOS 14+) | Yes | **No** | Yes (macOS 15+) | Yes | — |
| Background download | `URLSession` background | Same | No background modes except audio | Normal (no limits) | Limited | n/a |
| PiP | Yes | Yes | Yes (tvOS 14+) | Yes | Windows instead | n/a |
| Home-screen hook | Widgets, Spotlight, Siri | Same | **Top Shelf** | Widgets, Spotlight | — | Templates |
| Store | App Store, EU/Japan alt stores, web (EU) | Same | App Store only | Mac App Store or notarized download | App Store | via iOS app |

## 1. iPhone (iOS)

### 1.1 Reach
- iOS 27 shipped in September 2026. It supports the same iPhones as iOS 26: **iPhone 11 and later, plus iPhone SE 2nd gen and later** ([iClarified](https://www.iclarified.com/101122/ios-27-supported-devices-full-list-of-compatible-iphones), [TidBITS](https://tidbits.com/2026/07/20/the-real-system-requirements-for-os-27/)).
- Apple's last iOS 26 figure (7 June 2026): **79% of all active iPhones, 86% of iPhones from the last four years** ([MacRumors](https://macrumors.com/2026/06/09/ios-26-adoption-stats-wwdc/), [9to5Mac](https://9to5mac.com/2026/06/10/ios-26-adoption-grows-but-still-lags-slightly-behind-ios-18/)). These counts only include devices that used the App Store that day.
- **Recommendation: iOS 26 minimum at 1.0.** By mid-2028 iOS 28 will be current. iOS 26 still covers the iPhone 11 hardware floor. It also lets us use the iOS 26 SwiftUI and Liquid Glass APIs without fallbacks. Swiftfin learned this the hard way and now targets iOS 18.6 ([teardown](../teardown/mobile-tv.md)).
- **Hardware tiers for playback:**
  - Low: A13–A15 (iPhone 11 to 14). HEVC and Dolby Vision hardware decode, no AV1 hardware decode. 4 GB RAM on many models.
  - Mid: A16 (iPhone 15 / 15 Plus). Same codecs as low, more headroom.
  - High: A17 Pro and later (iPhone 15 Pro, all iPhone 16, 17). **Hardware AV1 decode.** 8 GB RAM.

### 1.2 App tech allowed
- Swift / SwiftUI / UIKit, Objective-C, C, C++. Web views (`WKWebView`) are allowed but can't be the whole app (guideline 4.2).
- **Rust links fine as a static library in an `.xcframework`.** UniFFI generates Swift bindings. `aarch64-apple-ios` is a Tier 2 Rust target with prebuilt standard library.
- Dynamic frameworks are allowed if they are inside the app bundle and signed by us. This is how we ship LGPL FFmpeg / MPVKit (plan A8).
- Sandbox: no code download that changes features (guideline 2.5.2). No JIT for third-party apps. This rules out any downloadable client-side plugin system (JavaScript or WASM plugins that add features) on iOS. Server-side plugins are fine.

### 1.3 Playback capability
- **Video:** H.264, HEVC Main/Main10, Dolby Vision (HEVC-based), VP9 (software path in AVPlayer for some apps, verify), AV1 hardware decode on A17 Pro and later.
- **HDR:** HDR10, HLG, Dolby Vision profiles 5 and 8.x through `AVPlayer`. HDR10+ plays as HDR10+ in Apple's TV app since iOS 16 ([iMore](https://www.imore.com/apple-adds-hdr10-tv-app-ios-16)); third-party support through `AVPlayer` is likely but verify. Profile 7 plays only the base layer (HDR10).
- **Display query:** `AVPlayer.eligibleForHDRPlayback`, `UIScreen.potentialEDRHeadroom` / `currentEDRHeadroom`, `VTIsHardwareDecodeSupported(codec)`.
- **Frame-rate switching:** not applicable. ProMotion panels adapt; there is no display-mode switch.
- **Audio:** AAC, ALAC, FLAC, AC-3, E-AC-3 (incl. Atmos/JOC to spatial headphones or AirPlay). No TrueHD or DTS decoder in the OS. We decode those with FFmpeg (LGPL decoders exist for TrueHD; DTS core decoder is in FFmpeg; mind patents, see risks).
- **Subtitles:** `AVPlayer` renders WebVTT and CEA-608/708 natively. ASS, PGS, VobSub need our overlay renderer (plan §6.3, `APL-072`).
- **Max resolution:** 4K decode is supported; output is the panel or AirPlay.
- **No DRM needed.** FairPlay exists but we don't use it.

### 1.4 Input and context
- Touch, hardware keyboard, pointer (on iPad), game controllers (GameController framework), Siri / App Intents (`APL-099`).
- Launcher hooks: widgets (`APL-098`), Spotlight (`APL-100`), Siri suggestions, Live Activities for downloads (optional), Now Playing on the lock screen (`APL-088`).
- **No Apple TV app "Up Next" integration.** That requires the [Apple Video Partner Program](https://developer.apple.com/programs/video-partner/), aimed at premium subscription video services, with a catalog feed Apple ingests ([tech talk 509](https://developer.apple.com/videos/play/tech-talks/509/)). A self-hosted per-user library can't supply a catalog feed. The plan already says this (§6.6).

### 1.5 Accessibility
- VoiceOver, Voice Control, Switch Control, Dynamic Type, Bold Text, Reduce Motion, Increase Contrast, Reduce Transparency (important with Liquid Glass), Smart Invert.
- **Captions:** `MediaAccessibility` framework (`MACaptionAppearance…`) exposes the user's caption style. `MAAudibleMediaPreferences` exposes the audio-description preference. `AVPlayer` media-selection honours both automatically for native tracks. Our overlay renderer must read them (`APL-075`).
- **App Store Accessibility Nutrition Labels** show on OS 26 devices. They are voluntary today. Apple says they will become required for new apps and updates, with no date yet ([App Store Connect Help](https://developer.apple.com/help/app-store-connect/manage-app-accessibility/overview-of-accessibility-nutrition-labels)). A feature can only be claimed if every common task works with it.
- **Law:** The EU Accessibility Act (EAA, applies since 28 June 2025) covers "services providing access to audiovisual media services" and e-commerce. Whether a free self-hosted player is in scope is unclear (verify with counsel); microenterprises are exempt. The US CVAA covers advanced communications and video-playback apparatus; its reach to third-party apps is unclear (verify). Building to WCAG 2.2 AA and Apple's label criteria covers both in practice.

### 1.6 Networking and background
- **Local Network privacy (iOS 14+):** any outgoing TCP/UDP to a LAN address, `.local` name lookups and all Bonjour operations need user approval. Add `NSLocalNetworkUsageDescription`. List our service type (e.g. `_ourapp._tcp`) in `NSBonjourServices` ([TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy)).
- **Multicast entitlement** (`com.apple.developer.networking.multicast`) is needed only for raw multicast/broadcast (SSDP, custom UDP discovery) or browsing all service types. Plain Bonjour browsing of a listed type does not need it. **Only the Account Holder can request it.** `APL-033` assumes we need it; we probably don't if we only browse our own Bonjour type. Request it anyway in Phase 0 for SSDP/DLNA discovery of other servers (verify our needs).
- Background gotcha: if the app is in the background and permission is undetermined, iOS silently blocks the local call and doesn't record a choice. Use `NWConnection` / `URLSession.waitsForConnectivity` and check `localNetworkDenied` to show a helpful screen.
- WKWebView and Safari traffic is exempt. AirPlay is exempt.
- **Background audio:** `UIBackgroundModes: audio`. Required for music mode and AirPlay continuation.
- **Background downloads:** `URLSession` background configuration. The OS schedules transfers, may delay "discretionary" ones and relaunches the app on completion. Long downloads survive app suspension. There is no hard size limit; storage is the device's free space. Mark files `isExcludedFromBackup`.
- **iOS 26 `BGContinuedProcessingTask`** lets a user-started task (e.g. "download this season") keep running with a system progress UI (verify availability and fit).
- **PiP:** `AVPictureInPictureController` works with `AVPlayerLayer` and, since iOS 15, with `AVSampleBufferDisplayLayer` via `ContentSource`. So the custom pipeline can do PiP (`APL-069`).

### 1.7 Store and distribution (shared Apple section)
See **§8 Store and distribution, all Apple platforms** below.

### 1.8 Risks
| Risk | Severity |
|---|---|
| Local Network denied → app looks broken at first run | High (UX) — needs a pre-prompt and recovery screen |
| SwiftUI behaviour changes per OS → high min OS needed | Medium |
| DTS/TrueHD software decoding battery cost on phones | Low–Medium |
| HDR10+ through third-party `AVPlayer` unconfirmed | Low |

### 1.9 What this means for our plan
- Raise the plan's minimum from iOS 17 to **iOS 26** (`APL-007`).
- `APL-033`: split into "Bonjour browse with `NSBonjourServices`" (no entitlement) and "multicast entitlement request" (Account Holder action, Phase 0).
- Add a first-run "find servers on your network" pre-prompt screen (design ticket under `APL-E` pairing).
- Keep downloads on `URLSession` background (plan §6.4). Add an evaluation of `BGContinuedProcessingTask`.

## 2. iPad (iPadOS, Stage Manager, external display)

### 2.1 Reach
- iPadOS 26 was on 79% of recent iPads and 68% of all iPads in June 2026 ([iPhoneSoft](https://iphonesoft.fr/2026/06/09/ios-26-apple-revele-taux-adoption-lancement-ios-27)). iPadOS 27 device list: (verify).
- Tiers: A-series base iPads (no AV1 decode before A17 Pro / M4, verify per model), iPad Air (M-series), iPad Pro M4/M5 (tandem OLED, HDR reference-grade, AV1).

### 2.2 App tech
- Same as iPhone. One universal iOS binary covers iPhone and iPad.

### 2.3 Playback
- Same codecs as iPhone at the same chip tier.
- **External display:** iPads with M1 or later get full external-display support with Stage Manager (iPadOS 16+). Without it, the system mirrors. `AVPlayer` can send video to an external screen in "external playback" mode. Custom pipelines can render to a second `UIWindowScene` on the external display. **HDR output and refresh-rate switching on external displays are not app-controllable** (verify). Treat external display as "mirror at best quality", not a TV mode.
- iPadOS 26 brought a new windowing system (free-form windows on all iPads). Our layouts must handle arbitrary sizes (`APL-023` mentions Stage Manager sizes; extend to iPadOS 26 windows).

### 2.4 Input
- Touch, Apple Pencil (hover), keyboard + trackpad (pointer effects), game controllers. Full keyboard shortcuts via `UIKeyCommand` / SwiftUI `.keyboardShortcut`, shown in the iPadOS 26 menu bar.

### 2.5–2.6 Accessibility, networking
- Same as iPhone. Shared iPad shares one Local Network state for all users.

### 2.7 Store
- Same as iPhone (one App Store record).

### 2.8 Risks
- External display behaviour varies by model: Medium. Free-form windows: Low (layout testing).

### 2.9 Plan implications
- Add device-lab entry: one M-series iPad with an external HDR monitor. Add a test for 1/3-width windows.

## 3. Apple TV (tvOS)

### 3.1 Reach and hardware
| Model | Year | Chip | Key playback facts | tvOS 27 |
|---|---|---|---|---|
| Apple TV HD | 2015 | A8 | 1080p, no HDR | **Dropped** |
| Apple TV 4K 1st gen | 2017 | A10X | HDR10, DV; HDMI 2.0 | **Dropped** |
| Apple TV 4K 2nd gen | 2021 | A12 | HDR10, DV, HLG; HDMI 2.1 (4K60) | Supported |
| Apple TV 4K 3rd gen | 2022 | A15, 4 GB RAM (reported) | adds **HDR10+**; Wi-Fi model 64 GB, Ethernet model 128 GB | Supported |
| **Apple TV 4K 4th gen** | ships 13 Nov 2026 | **A19** | **AV1 hardware decode; DV profiles 8.1 and 5 listed**; HDR10+, HLG; HDMI 2.1 with QMS; Wi-Fi 7; 128 GB; $299 | Supported |

Sources: [MacRumors on tvOS 27](https://www.macrumors.com/2026/09/14/tvos-27-drops-support-for-two-apple-tv-models/), [Apple TV 4K specs](https://www.apple.com/apple-tv-4k/specs/), [TidBITS](https://tidbits.com/2026/10/15/fourth-gen-apple-tv-4k-brings-hands-free-siri-ai-at-a-whopping-299/), [iThinkDiff on AV1/DV 8.1](https://www.ithinkdiff.com/apple-tv-4k-dedicated-av1-decoder-dolby-vision/).

- Apple's spec page now lists only the 4th gen. Earlier models listed "Dolby Vision" without profiles; in practice they play profile 5 and 8.1 through `AVPlayer` and Infuse's pipeline (verify on lab units).
- Prices rose in June 2026 (3rd gen to $199/$249), then the 4th gen launched at $299. Fewer people may upgrade. Expect the 2nd/3rd gen to dominate our users for years.
- **The `APL-008` decision (support Apple TV HD) is now settled: no.** tvOS 27 dropped it. Install-base share of tvOS versions is not published by Apple (unknown).
- **Recommendation: tvOS 26 minimum** (still covers 2nd-gen 4K and the dropped 1st gen on 26). Or tvOS 27 if we want to drop the A10X. Decide with lab tests in `APL-007`.

### 3.2 App tech
- Swift/SwiftUI/UIKit. No `WKWebView` on tvOS (no web views at all). TVML is legacy.
- React Native works only via the `react-native-tvos` fork (Plex, Streamyfin use it; see teardown). We stay with SwiftUI.
- **Rust:** `aarch64-apple-tvos` and `aarch64-apple-tvos-sim` are listed as **Tier 2 (without host tools)** in current Rust docs ([Rust platform support](https://doc.rust-lang.org/beta/rustc/platform-support/apple-tvos.html)). Earlier they were Tier 3 and needed nightly `build-std`. Confirm the stable Rust version that ships prebuilt std before `APL-014` (verify).
- **Storage limit:** tvOS apps get roughly **500 KB of guaranteed persistent storage** (`UserDefaults`) plus the Keychain. Caches and temp files can be purged when the app isn't running ([Apple forums FAQ](https://developer.apple.com/forums/thread/16967); Infuse users report metadata caches clearing — [Firecore forum](https://community.firecore.com/t/metadata-cache-keeps-clearing/23689/397)). This is old guidance (verify current docs), but every major app still behaves as if it applies.
- App size: 4 GB max; On-Demand Resources for large assets.

### 3.3 Playback capability
- **Video:** H.264, HEVC Main10, Dolby Vision, VP9 (Apple lists it on the 4th gen spec), **AV1 only on the 4th gen**. MPEG-2 and VC-1 have no hardware decode (MPVKit fallback, `APL-056`).
- **HDR:** HDR10, HLG, Dolby Vision 5 and 8.1 (8.4 HLG-based also plays, per Infuse), HDR10+ on 3rd/4th gen.
- **Dolby Vision profile 7 (UHD Blu-ray dual layer):** only the base layer plays. Infuse says Apple exposes no API to pass a DV enhancement layer to HDMI, so FEL is impossible ([Firecore forum](https://community.firecore.com/t/dolby-vision-profile-7-8-support-ts-mkv-files/19713)). **Practical route:** convert P7 to P8.1 (drop the enhancement layer, keep the RPU, the metadata that carries Dolby Vision's per-scene info) on the server, as the plan says (§6.3). MEL (minimal enhancement layer) P7 converts losslessly in visual terms; FEL loses the extra detail.
- **Can a custom pipeline signal Dolby Vision?** **Yes, on tvOS 17+, by sending compressed DV HEVC samples to `AVSampleBufferDisplayLayer`** with a DV format description (`dvh1`/`dvhe` plus the `dvcC` config box). Infuse claims it was the first to do DV profile 8 in MKV this way after tvOS 17 ([Infuse 7.7.2 notes](https://community.firecore.com/t/infuse-7-7-2-now-available/48208)). Nuvio tvOS's "Aether" engine instead remuxes MKV to fragmented MP4 on the fly and feeds `AVPlayer`, which also keeps DV ([Nuvio tvOS release notes](https://newreleases.io/project/github/vatax3/NuvioTVOS/release/v1.0.52)). **Decoding to pixel buffers with VideoToolbox and drawing them yourself loses DV signalling** (verify, but consistent with all reports). So the native pipeline must enqueue compressed samples, not decoded frames.
- **Display capability query:** `AVPlayer.availableHDRModes` (HDR10, DV, HLG bitmask), `AVPlayer.eligibleForHDRPlayback`, `UIScreen` mode. These report what the TV accepts, given the user's tvOS video settings.
- **Frame-rate and dynamic-range matching:** `UIWindow.avDisplayManager` (`AVDisplayManager`, tvOS 11.2+). Set `preferredDisplayCriteria = AVDisplayCriteria(refreshRate:formatDescription:)` before the first frame. Read `isDisplayCriteriaMatchingEnabled` (true only if the user turned on Match Content) and observe `isDisplayModeSwitchInProgress`. Set it to `nil` on exit to restore the menu mode ([Apple docs](https://developer.apple.com/documentation/avfoundation/avdisplaycriteria)). `AVPlayerViewController` does this automatically. Newer SDKs may add a dynamic-range initializer (verify in Xcode 27 headers). Plex's old bug (display not restored after early stop) shows why our output service always resets on stop/error (`APL-058`).
- **Audio (confirmed current behaviour):**
  - Apple TV **never bitstreams** TrueHD, DTS, DTS-HD MA or DTS:X. Its HDMI output is **multichannel LPCM (up to 7.1)** or **Dolby MAT 2.0 carrying Atmos**, plus Dolby Digital for some content.
  - Atmos reaches the receiver as MAT only when the source is **E-AC-3 JOC played by Apple's own stack** (`AVPlayer` / AVFoundation). Nuvio remuxes MKV to fMP4 for `AVPlayer` precisely to get "E-AC-3 JOC → MAT 2.0" ([Nuvio notes](https://newreleases.io/project/github/vatax3/NuvioTVOS/release/v1.0.52)). Whether `AVSampleBufferAudioRenderer` (the audio half of a custom pipeline) can output MAT is **unconfirmed** (verify in `APL-001`). Plan for "audio through `AVPlayer` or an AVFoundation fMP4 path" if it can't.
  - **New, Oct 2026:** TrueHD Atmos can be decoded (open-source TrueHD object decoder, Apache-2.0), rendered to 7.1.4 or 9.1.6, encoded as **APAC** (Apple's lossy spatial format), and played through Apple's stack, which sends **MAT/Atmos** to the receiver. Requires tvOS 26+ and 48 kHz TrueHD per one report ([ecoustics](https://www.ecoustics.com/news/apple-tv-4k-dolby-truehd-atmos-workaround/); Nuvio says tvOS 18+). Experimental, not in any store app yet. **Objects become fixed channels; not true TrueHD passthrough.** Dolby licence implications unknown (verify). The 4th-gen Apple TV did not add passthrough.
  - DTS:X can follow the same APAC route (Nuvio claims it); DTS core/MA decode to PCM otherwise.
- **Subtitles:** WebVTT and 608/708 native in `AVPlayer`. Everything else is our overlay (`APL-072`). tvOS 27 adds larger, customizable subtitles in system settings; read them via `MediaAccessibility`.
- **Max resolution:** 2160p60. No 4K120, no 8K. 21:9 handling on compatible displays (4th gen spec).

### 3.4 Input and context
- **Siri Remote** (clickpad with touch ring, 2021+); older touch-surface remote still in use. The 4th gen remote adds Precision Finding only. Focus engine drives everything (`APL-028`).
- Game controllers (MFi, Xbox, PlayStation), Bluetooth keyboards, iPhone as remote/keyboard (Continuity Keyboard prompts appear automatically on text fields).
- Siri / App Intents. tvOS 27 brings the new AI Siri (beta on 2nd/3rd gen via tvOS 27.2, hands-free on 4th gen) — App Intents is how we'd be callable (verify tvOS App Intents scope).
- **CEC:** the Apple TV handles TV power and volume over HDMI-CEC itself; no app API.
- **Top Shelf:** `TVTopShelfContentProvider` extension, "sectioned" or "carousel" styles, shares data through an App Group (`APL-097`). This is the only home-screen surface we get.
- **Multi-user:** tvOS user profiles. An app can opt into per-user data with the `runs-as-current-user` user-management entitlement (verify current name), mapping tvOS users to our profiles.
- Up Next / TV app: not possible (see iPhone §1.4).

### 3.5 Accessibility
- VoiceOver, Zoom, Bold Text, Reduce Motion, Increase Contrast, Reduce Transparency, captions style, audio descriptions. tvOS 27 adds larger text options ([MacRumors](https://www.macrumors.com/2026/09/14/tvos-27-drops-support-for-two-apple-tv-models/)). No Dynamic Type like iOS (verify how "larger text" in tvOS 27 is exposed to apps).

### 3.6 Networking and background
- **No Local Network privacy on tvOS** ([TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy)). Bonjour discovery just works. Multicast entitlement is an iOS rule (TN3179); tvOS needs (verify).
- No background modes except audio. No background downloads. Downloads to Apple TV are not a feature we should offer (storage purge rule).
- PiP: tvOS 14+, works with `AVPlayerViewController` and with sample-buffer layers (verify on tvOS).
- tvOS 27 makes AirPlay *to* Apple TV faster (system feature).

### 3.7 Store
See §8. tvOS is App Store only; no EU/Japan alternative distribution on tvOS (the DMA designation covers iOS/iPadOS).

### 3.8 Risks
| Risk | Severity |
|---|---|
| `AVSampleBufferAudioRenderer` can't emit MAT → custom pipeline loses Atmos | **High** — test in `APL-001` week 1 |
| Profile 7 FEL users expect "real" DV | Medium — explain in stream panel |
| tvOS storage purge breaks offline DB and image cache | Medium |
| APAC route licence status unknown | Medium |
| Rust tvOS tier/toolchain churn | Low–Medium |
| 4th-gen price slows upgrades → AV1 rare on Apple TV | Low |

### 3.9 Plan implications
- `APL-001` pass criteria: add "Atmos E-AC-3 track reaches receiver as MAT from the custom pipeline". If it fails, the custom pipeline does video and the audio goes through an AVFoundation path, or we use Nuvio's design: **live remux MKV → fMP4 in-process and hand it to `AVPlayer`** (keeps DV, Atmos, AFR, AirPlay, PiP in one engine). Add this as a third Stage 2 option to plan §6.3; it may be the cheapest route to Infuse-level playback.
- `APL-011` / `APL-060`: add the **APAC route** as option C next to "Dolby MAT licence" and "PCM only". Get a legal read.
- `APL-008`: close as "No — tvOS 27 dropped Apple TV HD".
- Core on tvOS: the SQLite database lives in Caches and must be rebuildable from the server; settings and tokens go in `UserDefaults`/Keychain (CORE offline-DB tickets, `APL-017`).
- Server capability profile (CORE-040) must include tvOS user settings: Match Content on/off, preferred format (SDR/HDR10/DV), AV1 availability (4th gen only).

## 4. Mac (macOS)

### 4.1 Reach
- **macOS 27 is Apple silicon only.** macOS 26 Tahoe was the last release for Intel ([9to5Mac](https://9to5mac.com/2026/05/18/macos-27-will-drop-support-for-these-four-mac-models/), [AppleInsider](https://appleinsider.com/articles/26/06/12/how-and-when-macos-will-finally-stop-support-for-intel-apps)). macOS 27 is the last with full Rosetta 2.
- **Recommendation: macOS 26 minimum, Apple silicon only** (arm64 build). Drop Intel. The plan's "macOS 14+" is too old for SwiftUI parity with iOS 26.
- Tiers: M1/M2 (HEVC/DV, no AV1 hw), M3 and later (AV1 hw), XDR displays (1600-nit HDR) and Studio Display (SDR + EDR).

### 4.2 App tech
- Native SwiftUI + AppKit where needed. Rust static library, universal xcframework. Mac Catalyst is possible but we keep a native macOS target (plan §5.6).
- **Mac App Store** requires the App Sandbox (guideline 2.4.5). Network client is fine. File access only to user-picked folders via security-scoped bookmarks. No updates outside the store.
- **Direct download** needs Developer ID signing, hardened runtime and **notarization** (`notarytool`, usually minutes). Every bundled dylib (FFmpeg, MPVKit) must be signed by us. Update with Sparkle (`APL-107`). Since macOS 15, users can't Control-click past Gatekeeper for unnotarized apps (verify), so notarization is mandatory in practice.

### 4.3 Playback
- Same codecs as the chip tier. HDR via **EDR** (Extended Dynamic Range) on `AVPlayerLayer` / `AVSampleBufferDisplayLayer` / Metal layers with PQ. IINA proves mpv with OpenGL + EDR works ([teardown summary](../teardown/decompile/00-summary.md)).
- Dolby Vision through `AVPlayer` on HDR-capable displays. External HDMI TVs from a Mac: DV signalling to the TV is **not** available (Mac outputs HDR10/EDR) (verify).
- **Refresh-rate switching:** no public per-app API to change display mode for playback; ProMotion adapts. `CGDisplaySetDisplayMode` exists but is a system-wide change and poor practice (verify App Store acceptability).
- Audio: same as iOS. HDMI out from Mac sends LPCM; Atmos via spatial audio on built-in speakers/AirPods. Bitstream passthrough via Core Audio "non-mixable" formats is possible for AC-3/E-AC-3 over HDMI/S/PDIF (IINA/mpv do `spdif` passthrough) (verify on Apple silicon HDMI).

### 4.4 Input
- Keyboard, mouse, trackpad, menu bar, Touch ID, game controllers, Siri remote via Continuity (no), Media keys and Now Playing in Control Center.
- **AirPlay receiving on Mac** (macOS 12+): the Mac itself can be an AirPlay target as a system feature. There is no app API to receive AirPlay. Not something our app can use, but users may AirPlay *from* our iPhone app *to* a Mac.

### 4.5 Accessibility
- VoiceOver, Full Keyboard Access, Reduce Motion, Increase Contrast, caption style via `MediaAccessibility`.

### 4.6 Networking
- **Local Network privacy applies on macOS 15+.** Prompt on first LAN access; no multicast entitlement needed on macOS. `launchd` daemons and root processes are exempt; launchd *agents* are not ([TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy)). **This matters for our server on Mac:** run it as a launchd daemon (exempt) or make sure the menu-bar app is the "responsible code".
- No background download limits.

### 4.7 Store
- Ship **both**: Mac App Store (discovery, universal purchase) and notarized DMG (fewer sandbox limits, local-folder library mode). See §8.
- **The server on Mac should be direct download only.** The sandbox blocks the broad file access and background daemon a media server needs.

### 4.8 Risks
- Two Mac builds (sandboxed + direct) diverge: Medium. Local Network prompt for the server: Medium. No refresh switching: Low.

### 4.9 Plan implications
- Update program plan app table: "macOS 14+" → "macOS 26+, Apple silicon".
- `APL-107` stays. Add "server Mac packaging as launchd daemon + notarized pkg" to the server backlog (SRV).

## 5. Apple Vision Pro (visionOS) — later platform

- visionOS 27 is current; WWDC26 focused on immersive media tooling (Apple Immersive Video metadata, wide-aspect portals) ([WWDC26 session 287](https://developer.apple.com/wwdc26/287)). A second model with M5 exists (2025, verify).
- **Tech:** SwiftUI + RealityKit; same Rust xcframework (visionOS Rust targets were Tier 3; a promotion proposal exists, verify). Most of our iPad code runs as an iPad app on visionOS for free; a native target adds an immersive theater.
- **Playback:** `AVPlayerViewController` handles 2D, 3D/MV-HEVC and HDR (Dolby Vision, HDR10, HLG on the headset per retail listings, verify) ([Apple immersive media overview](https://developer.apple.com/documentation/technologyoverviews/immersive-media)). Custom players use RealityKit `VideoPlayerComponent`.
- Local Network privacy applies (as iOS).
- **Plan implication:** keep it at `APL-128` (Phase 7). Make the iPad build "Designed for iPad" compatible on visionOS from day one — zero cost, some reach.

## 6. CarPlay (audio only)

- Requires the **CarPlay audio entitlement**, requested by the account holder (`APL-089`). Apps use Apple's templates (`CPListTemplate`, `CPNowPlayingTemplate`), no custom UI. List depth and item counts are limited by the car (verify current limits).
- Works off the core's media-browse API (`APL-131`) and Now Playing (`APL-088`). Needs downloaded music for tunnels/no signal.
- Video in CarPlay: iOS 26 added AirPlay video in CarPlay while parked in supported cars (verify). Not in scope.
- Risk: entitlement delay (Low–Medium). Request in Phase 0, not Phase 2.

## 7. AirPlay 2

### 7.1 Sending to Apple TV / AirPlay TVs
- `AVPlayer` with `allowsExternalPlayback = true` hands the **URL** to the receiver, which then fetches media from our server directly. The receiver must reach the server (LAN or our remote URL) and must be able to play the format (HLS/MP4 fMP4; HEVC/DV on Apple TV; AirPlay TVs from LG, Samsung, Sony, Vizio vary).
- Custom-pipeline content (`AVSampleBufferDisplayLayer`) **can't hand off as AirPlay video**; it can only be screen-mirrored at lower quality (verify). This is why plan §6.3 routes AirPlay through `AVPlayerEngine` — correct.
- **Authentication:** custom HTTP headers set on `AVURLAsset` are not reliably passed to the AirPlay receiver (verify). **Use short-lived signed URLs (token in the path/query) for HLS**, not header auth. This is a server requirement.
- tvOS 27 speeds up AirPlay to Apple TV.

### 7.2 Receiving on Mac
- System feature only (macOS 12+). No app API. n/a for our app.

## 8. Store and distribution, all Apple platforms

### 8.1 Account and cost
- Apple Developer Program: **$99/year**. An **organization** account needs a D-U-N-S number and legal-entity checks (`APL-006`). Fee waivers exist for nonprofits, schools and governments (verify eligibility if we go nonprofit/open source).
- Account Holder is the only role that can request special entitlements (multicast, CarPlay) and accept new agreements (e.g. EU terms).

### 8.2 Review and beta
- App Review typically takes about 24–48 hours (Apple says most within 24 h; verify current). Every update is reviewed. Expedited review exists for critical fixes.
- **TestFlight:** up to **100 internal** testers (App Store Connect users) and **10,000 external** testers; each build expires after **90 days**; the first external build of each version gets a beta review; public invite links are supported ([TestFlight overview](https://developer.apple.com/help/app-store-connect/test-a-beta-version/overview-of-testflight/)). Works for iOS, iPadOS, tvOS, macOS and visionOS.
- Mac direct builds can be beta-tested outside TestFlight (Sparkle beta channel).

### 8.3 Signing, updates, size
- App Store apps: Apple signs; updates through the store only. Mac direct: Developer ID + notarization + Sparkle.
- Size: 4 GB max app; over-the-air cellular download limit is user-controlled. Keep FFmpeg/MPVKit dynamic frameworks lean (only needed demuxers/decoders).
- SDK deadline: Apple requires builds with a recent Xcode/SDK each spring (e.g. "built with the iOS 26 SDK from April 2026"; next one will require Xcode 27 / OS 27 SDK around April 2027, verify date).

### 8.4 Privacy and age
- Privacy "nutrition labels" in App Store Connect plus a **privacy manifest** (`PrivacyInfo.xcprivacy`) declaring required-reason APIs (e.g. `UserDefaults`, file timestamps) for us and every bundled SDK. Target: "Data Not Collected" except opt-in diagnostics (`APL-120`).
- Guideline 5.1.1: privacy policy link required; if users can create accounts in the app, they must be able to delete them in the app. **Our accounts live on the user's own server.** If the app creates server accounts or cloud accounts (CLD), it needs an in-app delete path.
- Age rating: Apple's newer questionnaire (13+/16+/18+ tiers, 2025) (verify dates). A player that can show any user content likely rates higher; Infuse/VLC ratings are a guide (verify their ratings). Use the Declared Age Range API only if required by state laws (verify Texas/Utah app-store age laws status).
- Kids category: do **not** list in Kids (no third-party links etc.). Kids profiles inside the app are fine.

### 8.5 Rules that matter for a self-hosted media app
- **Precedents:** Infuse, VLC, Swiftfin (Jellyfin), Plex, Emby, Streamyfin, Nuvio are all on the App Store. A client for the user's own server is an accepted category. We found no public rejection of Swiftfin/Jellyfin/Plex on these grounds (searched; none found).
- **2.1 App completeness:** if the app needs a login, reviewers need a **demo account and a live backend**. A built-in "demo mode" only replaces this with Apple's prior approval ([guidelines](https://developer.apple.com/app-store/review/guidelines/)). **We need a permanent public demo server with licensed content** (Blender open movies, public-domain films, Creative Commons music) and credentials in the review notes (`APL-121`). Also consider a no-account "browse demo server" button, which makes first launch useful and helps 4.2.
- **4.2 Minimum functionality:** an app that only shows "enter server address" and nothing else risks a 4.2 rejection. Show onboarding, local discovery and the demo server path.
- **5.2.3 Audio/video downloading:** no feature that saves media from YouTube, SoundCloud, etc.; nothing that "facilitates illegal file sharing". Don't ship or name indexer/torrent integrations (Sonarr/Radarr style) in the app. Keep "Arr" integrations, if any, on the server admin web side only.
- **5.2.1/5.2.2 IP:** store screenshots and the demo server must not show copyrighted posters or studio artwork (common rejection trigger). TMDB data is fine inside the app under licence (program open decision 4).
- **2.5.2 Downloaded code:** server plugins are fine; client-side plugin code that changes app features is not. Server-sent UI must be data (layouts, rows), not code.
- **LGPL in the App Store:** VLC ships under LGPL/MPL; Infuse and others ship FFmpeg LGPL. Dynamic frameworks + published relinking materials is the accepted practice (`APL-021`, `APL-122`). GPL code is not compatible with App Store terms in practice; keep the GPL-free build check.

### 8.6 Payments (only if the business model includes paid features)
- **3.1.1:** unlocking app features (a "Pro" tier) must use in-app purchase, except where a regional rule says otherwise. A **free app with no unlocks avoids all of this.**
- **3.1.3(a) reader apps** (video, music, books) may skip IAP for *previously purchased content* and may get the External Link Account Entitlement. A self-hosted player's feature unlock is **not** a reader-app case. A paid *cloud relay subscription* bought on our website might be argued as account-based service, but 3.1.3(f) only covers free companion apps for web hosting / cloud storage with **no** in-app purchase prompts (verify fit).
- **US storefront:** since the 30 April 2025 contempt order in Epic v. Apple, apps may include buttons and links to outside purchase pages **without an entitlement**, and the guidelines say so ([guidelines 3.1.1(a), 3.1.3](https://developer.apple.com/app-store/review/guidelines/)). On **11 Dec 2025 the Ninth Circuit** upheld contempt but said Apple may charge a commission tied to its real costs; the rate went back to the district court and Apple has pursued Supreme Court review ([Fenwick](https://www.fenwick.com/insights/publications/ninth-circuit-largely-upholds-ruling-in-epic-v-apple), [MacRumors Jun 2026](https://www.macrumors.com/2026/06/11/apple-fights-back-against-epic/)). Today: **links allowed, fee uncertain** (verify at launch).
- **EU (DMA):** from **1 Oct 2026**, one set of EU terms: App Store IAP 26%, alternative payment 20%, link-out 15%, and a **5% Core Technology Commission** on digital sales for apps distributed through alternative marketplaces or the web; the old per-install Core Technology Fee is gone ([PPC Land](https://ppc.land/apple-kills-eu-per-install-fee-for-5-commission-on-non-app-store-sales/), [Phiture](https://phiture.com/blog/apple-new-app-store-terms-2026/)). Reports conflict on the exact store-services rates (verify on Apple's EU pages). EU web distribution needs an established developer record (verify thresholds). Applies to iOS/iPadOS only.
- **Japan (MSCA, from 18 Dec 2025):** authorized alternative marketplaces, alternative payments and web links; 5% CTC for marketplace apps; reported App Store rates around 10–21% depending on programme (sources conflict, verify) ([Apple newsroom](https://www.apple.com/newsroom/2025/12/apple-announces-changes-to-ios-in-japan/)).
- **Universal purchase:** one App Store record with the same bundle ID covers iOS, iPadOS, tvOS, macOS and visionOS. One purchase or subscription unlocks all. Recommended (`APL-010`). It requires the Mac app to be in the Mac App Store under the same record.
- **Small Business Program:** 15% commission under $1M/year (verify still current globally).

### 8.7 Guideline changes in 2026
- Feb 2026: random/anonymous chat clarified under 1.2. June 2026: alternative-distribution wording generalized to "some markets and certain platforms"; stronger kids/age language. Oct 16 2026: rules against nonconsensual intimate imagery and "bait-and-switch" apps ([ConductAtlas change log](https://conductatlas.com/change/2026-10-17-apple-apple-app-store-review-guidelines-5687/), secondary — verify). None targets self-hosted media players directly. The intimate-imagery rule matters only if we host shared user content (watch-together chat, public sharing) — we don't in v1.

## Cross-surface implications

1. **Raise minimum OS versions** to iOS/iPadOS/tvOS/macOS **26** (Apple silicon only on Mac). Update [program plan §2](../../plans/00-program-plan.md) and `APL-007`. Close `APL-008` (Apple TV HD) as "not supported".
2. **Add a third Stage 2 engine design: in-process MKV → fMP4 remux into `AVPlayer`.** Nuvio and others show this keeps Dolby Vision, Atmos-as-MAT, Match Content, PiP and AirPlay in one engine. It may beat the `AVSampleBufferDisplayLayer` pipeline on effort. Test both in `APL-001`; add a pass criterion "Atmos reaches the receiver as MAT".
3. **Atmos decision (`APL-011`) now has three options:** Dolby MAT licence, APAC re-render (lossy, licence unclear), or PCM 7.1. Ask counsel about APAC.
4. **Dolby Vision profile 7 → 8.1 conversion stays on the server.** Profile 7 FEL is impossible on Apple; say so in the stream panel.
5. **The capability profile** sent by Apple clients (CORE-040) must include: `availableHDRModes`, Match Content enabled, AV1 hardware decode (A17 Pro/M3/A19 only), audio route and max channels, and "MAT available".
6. **Server requirements from Apple:** signed short-lived HLS URLs (AirPlay can't carry headers reliably), fMP4/CMAF HLS with DV RPU preserved, a **permanent public demo server** with licensed content, and Mac server packaging as a notarized launchd daemon.
7. **Shared core on tvOS** must treat its database and images as purgeable cache; only tokens and settings persist.
8. **Owner actions in Phase 0 (Account Holder):** org account + D-U-N-S (`APL-006`), multicast entitlement request, CarPlay audio entitlement (`APL-089`, move to Phase 0), App Store "EU terms" decision.
9. **Business model drives payments work.** Free app = no IAP work. If a paid tier exists: IAP everywhere by default, US link-out allowed (fee pending), EU/Japan alternatives optional. Decide before `APL-010`.
10. **Accessibility labels** will become mandatory; plan the VoiceOver release script (`APL-113`) to also produce the nutrition-label answers.

## Could not confirm (verify list)
- Whether `AVSampleBufferAudioRenderer` can output Dolby MAT/Atmos on tvOS.
- Dolby licence position of the TrueHD → APAC → MAT route.
- Exact Dolby Vision profiles on 2nd/3rd-gen Apple TV per Apple (spec page now shows only 4th gen).
- New `AVDisplayCriteria` initializers in the tvOS 26/27 SDKs.
- Current tvOS persistent-storage rules (500 KB guidance is old).
- Multicast entitlement need on tvOS; tvOS user-management entitlement name.
- AirPlay header forwarding behaviour; custom-pipeline AirPlay.
- Ninth Circuit remand outcome (US link-out fee); exact EU and Japan commission rates.
- iPadOS 27 device list; visionOS hardware (M5) and Rust tier for visionOS.
- Mac refresh-rate switching and HDMI passthrough on Apple silicon.
- Age-rating tiers and state age-verification law status.
