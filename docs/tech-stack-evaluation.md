# Tech-stack evaluation

_Status: research and recommendation. Nothing is built yet._
_Date of research: 2026-10-28. Owner: Sean Sands._
_Related: [Scope and method](00-scope-and-method.md)._

---

## 0. The answer in one page

**Recommendation: one shared Rust core, three native UI families, one web UI, and a Rust server.**

1. **Playback is native on every platform. The UI is never in charge of video.**
   The UI draws controls on top of a video layer that the platform or our engine owns.
   This is how we get HDR (high dynamic range), Dolby Vision, refresh-rate switching and bit-perfect audio.
2. **Engines per platform ("shared core + native engine where it wins"):**
   - Apple (iOS, iPadOS, tvOS, macOS): our own pipeline on Apple's video layer (FFmpeg demuxing → VideoToolbox decode → `AVSampleBufferDisplayLayer`), plus `AVPlayer` for HLS. libmpv (LGPL build) is the fallback for odd formats.
   - Android, Android TV, Google TV, Fire OS: Media3/ExoPlayer first (tunneling, Dolby Vision, passthrough, frame-rate matching). libmpv (LGPL build) is the fallback.
   - Windows and Linux desktop: libmpv with the `gpu-next` renderer, owning its own native video surface.
   - Web, webOS, Tizen: the browser or TV's own `<video>` pipeline, fed by the server.
3. **UI families:**
   - **SwiftUI** for every Apple device, including macOS and Apple TV.
   - **Jetpack Compose** (with Compose for TV) for every Android device.
   - **SolidJS + TypeScript** for the web app, LG webOS, Samsung Tizen, and the Windows/Linux desktop shell (via Tauri v2), with a native libmpv layer under a transparent web view on desktop.
   - **Roku and Xbox** are later, optional ports.
4. **Shared Rust core** (bound to Swift and Kotlin with UniFFI, to the desktop shell natively, to the web via WebAssembly where it helps): API client, sync engine, offline database, downloads, playback-decision logic, subtitle handling.
5. **Server in Rust** (axum + tokio), **SQLite by default with optional Postgres**, **FFmpeg run as a separate process** for transcoding, **HLS with fMP4/CMAF segments**, **WASM plugins** (Extism), **OIDC + passkeys** for sign-in, **iroh-style QUIC hole punching with a relay fallback** for remote access.
6. **Licensing posture:** ship only LGPL builds of mpv and FFmpeg inside apps. Prefer the operating system's hardware decoders, which carry their own patent licenses. Pass Dolby and DTS audio through to the receiver rather than decoding it ourselves. Get a TMDB commercial licence before any paid launch.

**Biggest risk:** the Windows/Linux desktop shell (Tauri web UI over a native mpv layer). It needs a two-week spike with clear pass/fail tests before we commit. The fallback is a native Qt 6/QML shell.

**Runner-up architecture:** React Native everywhere (with react-native-tvos, React Native for Windows/macOS, and Amazon's React Native for Vega). It shares more UI code. It loses on native feel, Linux, and low-end TV performance. Section 2 scores it.

---

## How to read this document

- "Verified" facts link to a source.
- Items marked **(verify)** come from experience or a single weak source. Check them before relying on them.
- Jargon is expanded the first time it appears. A glossary is at the end.

---

## 1. Playback engine per platform

### 1.1 Why the engine choice matters more than the UI choice

Today's players fail for one main reason.
They play video inside a web view (a browser component embedded in an app).
A web view decodes video as part of a web page.
That path cannot reliably:

- switch the TV or monitor to the video's frame rate (for example 23.976 Hz),
- switch the display into HDR or Dolby Vision mode,
- send Dolby TrueHD/Atmos or DTS-HD audio untouched ("bitstream" or "passthrough") to an AV receiver.

Chromium (the engine in Chrome, Edge, Electron and WebView2) does play HDR10 and HLG on Windows and macOS when the OS is in HDR mode ([Chromium HEVC/HDR notes](https://fr.github.com/StaZhu/enable-chromium-hevc-hardware-decoding)).
It does not do Dolby Vision profile 5 or multi-layer Dolby Vision ([Streaming Learning Center](https://streaminglearningcenter.com/?p=17448)).
It does not do refresh-rate switching or audio bitstreaming.
So the rule for this product is simple: **video always goes through a native engine, and the UI is a layer on top.**

### 1.2 Engine options

| Engine | What it is | Strengths | Weaknesses | Licence |
|---|---|---|---|---|
| **libmpv** (mpv as a library) | The mpv player packaged for embedding. | Plays almost anything. Best-in-class rendering via `gpu-next`. libass subtitles (styled anime subs). WASAPI exclusive and S/PDIF/HDMI passthrough on Windows. | Its embedding API ("render API") officially exposes only OpenGL and software output ([render.h](https://gemfury.com/marcdupain/deb:libmpv-dev/-/content/usr/include/mpv/render.h)). OpenGL embedding loses HDR output. Full HDR needs mpv to own a native window. Cannot output true Dolby Vision to a TV. | LGPL 2.1+ when built with `-Dgpl=false`; GPL otherwise. |
| **FFmpeg** (libavformat/libavcodec) | The toolkit underneath mpv, VLC and most servers. | Demuxing (reading containers like MKV), software decode, filters. Current line is 8.x; 8.1 "Hoare" (2026) widens Vulkan compute codecs and adds D3D12 encoders and Rockchip encode ([Linuxiac](https://linuxiac.com/?p=209090), [AlternativeTo](https://alternativeto.net/news/2026/3/ffmpeg-8-1-adds-new-codec-support-vulkan-improvements-exif-metadata-parsing-and-more)). | Not a player. You still need rendering, audio output, A/V sync. | LGPL by default; GPL if built with `--enable-gpl` (for example x264/x265). |
| **VLC / libVLC / VLCKit** | VideoLAN's player library. | Very wide format support. Mature on iOS/tvOS/Android. | HDR and Dolby Vision handling trails mpv and platform players. Jellyfin's Swiftfin notes VLCKit lacks TLS 1.3 ([Swiftfin v74](https://newreleases.io/project/github/jellyfin/Swiftfin/release/v74)). Heavier. | LGPL 2.1+ (core libs). |
| **AVPlayer / AVFoundation** (Apple) | Apple's built-in player. | Native Dolby Vision 5 and 8.x, Atmos via Dolby MAT, frame-rate and dynamic-range matching on Apple TV. Lowest power use. | Only MP4/MOV/HLS. No MKV. Limited subtitle formats (WebVTT, TTML, CEA-608). | Proprietary OS API (free to use). |
| **AVSampleBufferDisplayLayer + VideoToolbox** (Apple) | Apple's lower-level "feed me decoded or compressed frames" layer. | Keeps native HDR/Dolby Vision display while we control demuxing. So MKV can play with native DV. This is the approach Infuse-class apps use **(verify exact Infuse internals)**. | We must build A/V sync, seeking and subtitle timing ourselves. | Proprietary OS API. |
| **Media3 / ExoPlayer** (Android) | Google's media library. | Native decoders through MediaCodec. Tunneled playback (video goes straight from decoder to display hardware, best A/V sync on TVs). Audio passthrough. Dolby Vision on capable devices with fallback to HEVC base layer. 1.10 (Mar 2026) added Dolby Vision profile 10 (AV1-based) and VVC extraction in MP4 ([Android Developers Blog](https://android-developers.googleblog.com/2026/03/media3-110-is-out.html?hl=zh_TW)). Amazon maintains a Fire OS port ([media3-external-port](https://github.com/amzn/media3-external-port)). | Styled ASS subtitles are basic. Some exotic codecs need the FFmpeg extension. | Apache 2.0. |
| **Platform players on webOS / Tizen** | HTML5 `<video>` backed by the TV's own pipeline; Tizen also has AVPlay ([Dolby OptiView](https://optiview.dolby.com/resources/blog/playback/how-to-build-a-tizen-tv-streaming-app-choosing-the-right-video-player)). | The TV decodes, so HDR10, HLG, Dolby Vision (LG) and HDR10+ (Samsung) work as the panel allows. | Behaviour varies by model year. Debugging is slow. | Platform SDK terms. |
| **Roku Video node** | SceneGraph component in BrightScript. | Native decode on Roku hardware. | Whole separate codebase and language. Local-file Dolby Vision has been unreliable in past tests ([AnandTech](https://at-web1.www.anandtech.com/show/12171/a-budget-home-theater-pc-setup-4k-hdr-uhd-bluray-and-more/8)). | Roku SDK terms. |
| **Browser MSE/EME** | Media Source Extensions (JavaScript feeds video segments to `<video>`) and Encrypted Media Extensions (DRM). | Works everywhere for H.264/AAC, VP9, AV1. HEVC works in Chrome 107+ where the OS has a decoder ([technode](https://technode.com/2022/10/26/new-chrome-version-features-hevc-video-codec-partly-developed-by-bytedance/)). | No MKV, no TrueHD/DTS, no refresh switching, patchy Dolby Vision, Firefox HEVC support uncertain **(verify)**. | n/a |
| **dav1d** | Fast software AV1 decoder from VideoLAN. | Best AV1 software decode. Already inside FFmpeg, mpv, VLC, Chrome. | Software decode costs battery on mobile. | BSD-2 (permissive). |

### 1.3 mpv in 2026: what changed and what did not

- mpv 0.41 (Dec 2025) made `gpu-next` (the libplacebo renderer) the default ([AlternativeTo](https://alternativeto.net/news/2025/12/mpv-0-41-switches-to-gpu-next-by-default-improves-wayland-support-and-vulkan-decoding), [Linuxiac](https://linuxiac.com/mpv-0-41-media-player-switches-to-gpu-next-renderer/)).
- `gpu-next` now has finer control of output colour-space metadata and `--hdr-reference-white` ([release notes](https://sources.debian.org/src/mpv/0.41.0-2/RELEASE_NOTES)).
- Vulkan works on macOS through MoltenVK ([release notes](https://sources.debian.org/src/mpv/0.41.0-2/RELEASE_NOTES)).
- Dolby Vision: libplacebo reads Dolby Vision metadata (the "RPU") and tone-maps it to HDR10 or SDR. That is a **player-led conversion**, not a Dolby Vision signal to the TV. The TV never shows its Dolby Vision badge.
- Profile 7 FEL (the dual-layer format on UHD Blu-ray) is the hardest case. Community Kodi/LibreELEC builds reach it on Intel PCs with real GPU cost ([LibreELEC forum](https://forum.libreelec.tv/thread/30362-x86-64-dolby-vision-w-fel-full-3d-for-pc-intel-amd-nvidia/?pageNo=2)).
- The embedding API is still the weak spot. Upstream offers OpenGL and software render types only. A Vulkan render API exists only as downstream patches, for example in the `mpv_kit` Flutter package ([pub.dev](https://pub.dev/packages/mpv_kit_video)).

**What that means for us:** on Windows and Linux, mpv must render into **its own native child window or surface** (the `wid` option) to keep HDR. The UI must sit above it in a separate transparent layer. That is exactly the risk we spike in Phase 0.

### 1.4 Dolby Vision support matrix (what each device can really do)

| Profile | What it is | Apple TV / iPhone (AVFoundation) | Android TV / Google TV / Fire TV (Media3) | LG webOS | Samsung Tizen | Windows/Linux PC (mpv) |
|---|---|---|---|---|---|---|
| 5 | Single layer, streaming-style, no HDR10 fallback | Native DV | Native DV on DV-certified devices | Native DV | No DV (Samsung does not license DV ([TechRadar](https://www.techradar.com/tech-events/we-now-know-the-first-tv-brands-that-will-support-dolby-vision-2-and-one-has-been-very-prolific-at-ces-2026))) → needs server tone-map | Tone-mapped by libplacebo |
| 8.1 | Single layer with HDR10 base | Native DV via fMP4 HLS (user reports some fall back to HDR10 ([Firecore](https://community.firecore.com/t/dolby-vision-8-1-file-only-playing-in-hdr10/50841.md))) | Native DV or HDR10 base | Native DV | HDR10 base | HDR10 + DV reshaping |
| 8.4 | HLG base (phone recordings) | Native | Native on DV devices | Native **(verify)** | HLG base | Tone-mapped |
| 7 MEL/FEL | Dual layer (UHD Blu-ray) | HDR10 base, or server converts to 8.1 | HDR10 base, or convert to 8.1 (some devices like CoreELEC S928X do FEL ([CoreELEC](https://discourse.coreelec.org/t/soc-s5-s928x/26408/909))) | HDR10 base | HDR10 base | FEL possible with GPU cost |
| 10 | AV1 based | Device dependent | Media3 1.10 extracts it | Device dependent | No | Tone-mapped |
| **Dolby Vision 2** | New 2026 format, CES 2026 | Unknown | Unknown | LG 2026 TVs will **not** support it | No | Unknown |

Dolby Vision 2 launched at CES 2026 on Hisense, TCL and Philips TVs, with Peacock the only committed streamer ([Engadget](https://www.engadget.com/home/home-theater/dolby-vision-2-is-coming-this-year-heres-what-you-need-to-know-140000034.html), [What Hi-Fi](https://www.whathifi.com/tv-home-cinema/televisions/dolby-vision-2-is-finally-getting-some-traction-with-tv-makers-but-wheres-the-content)).
We should not design for it yet. We should keep the capability model open so it can be added.

**Design consequence:** the server must be able to convert profile 7 to 8.1 by rewriting metadata without re-encoding (the technique `dovi_tool` uses) **(verify licence of any tool we adopt)**. This turns the hardest files into ones every DV device can play.

### 1.5 Refresh-rate and dynamic-range switching

| Platform | How | Notes |
|---|---|---|
| tvOS | `AVDisplayManager` / `AVDisplayCriteria`, honours the user's "Match Content" settings. | Apple's documentation is thin ([VLCKit issue](https://code.videolan.org/videolan/VLCKit/issues/119)). AVPlayer does it automatically; a custom pipeline must set criteria itself. |
| Android TV / Google TV | `Surface.setFrameRate(..., CHANGE_FRAME_RATE_ALWAYS)` for seamless or user-approved switches; `preferredDisplayModeId` for resolution or heavier changes. | Google recommends `CHANGE_FRAME_RATE_ALWAYS` for movies ([Android frame rate guide](https://developer.android.com/media/optimize/performance/frame-rate)). |
| Windows | `ChangeDisplaySettingsEx` for refresh rate; HDR via the DXGI swapchain colour space; Windows HDR toggle via `DisplayConfig` APIs. | mpv does not switch refresh rate on Windows by itself; our shell must. **(verify current mpv option set)** |
| Linux | X11 `xrandr`; Wayland depends on compositor (KDE and wlroots have mode-setting and colour-management protocols in progress). | Weakest platform. Treat HDR on Linux as "best effort" until compositor support is broad. |
| macOS | EDR (extended dynamic range) is automatic on XDR displays; external TV mode switching is limited. | `AVSampleBufferDisplayLayer` handles EDR natively. |
| webOS / Tizen | The TV switches automatically for its own pipeline. | Nothing to build. |

### 1.6 Bit-perfect audio passthrough

"Passthrough" means sending the compressed Dolby or DTS stream unchanged to an AV receiver.
The receiver decodes it.
We do not need a decoder licence for that path. We may need trademark licences to say "Dolby" in the UI.

| Platform | TrueHD / Atmos | DTS-HD MA / DTS:X | How |
|---|---|---|---|
| Windows | Yes | Yes | mpv `--audio-spdif=…` with WASAPI exclusive mode. |
| Linux | Yes | Yes | mpv with ALSA/PipeWire passthrough to HDMI. |
| Android TV / Fire TV | Device-dependent (Shield, some Fire TV, many TVs) | Device-dependent | Media3 `AudioTrack` encoded formats. |
| Apple TV / iOS | No raw bitstream. Atmos only via Dolby MAT from Dolby Digital Plus, or a licensed decoder that re-wraps TrueHD as MAT **(verify which apps ship this in 2026)** | Decoded to multichannel PCM; DTS:X objects lost | AVFoundation. |
| macOS | Generally no HDMI TrueHD bitstream **(verify)** | DTS core over S/PDIF only | CoreAudio. |
| webOS / Tizen | TV forwards to soundbar/receiver if it supports it | Varies; many 2020+ TVs dropped DTS | Platform pipeline. |
| Browser | No | No | Server must transcode to AAC/AC-3/E-AC-3. |

### 1.7 Recommended engine strategy

**Principle: one shared "playback brain", several "playback muscles".**

- The **brain** lives in the shared Rust core and on the server.
  It holds the device capability profile, chooses direct play vs remux vs transcode, picks tracks, and handles subtitle selection and resume points.
- The **muscles** are native per platform, listed below.

| Platform | Primary engine | Fallback engine | Why |
|---|---|---|---|
| tvOS, iOS, iPadOS, macOS | Custom pipeline: FFmpeg (LGPL, demux only) → VideoToolbox → `AVSampleBufferDisplayLayer` + `AVSampleBufferAudioRenderer`; `AVPlayer` for server HLS | libmpv via MPVKit (LGPL build) ([MPVKit](https://github.com/mpvkit/MPVKit)) for formats VideoToolbox cannot decode (e.g. VC-1, MPEG-2 on some devices) | Native DV and EDR with MKV support. Phase 1 can start with `AVPlayer` + server remux to fMP4 HLS and add the custom pipeline in Phase 2. |
| Android phone/tablet/TV, Fire OS | Media3 | libmpv (mpv-android style, LGPL build) | Media3 gives tunneling, DV, passthrough, frame-rate matching. mpv covers ASS subs and odd files. |
| Windows, Linux | libmpv `gpu-next`, own native surface | none needed | Best rendering, HDR10 output, passthrough. |
| Web | `<video>` + hls.js-style MSE player | Server transcode | Browser limits are hard limits. |
| webOS, Tizen | Platform `<video>` / AVPlay | Server transcode | TV hardware does the work. |
| Roku | Roku Video node | Server transcode | Only option. |

---

## 2. UI / app framework options, scored

### 2.1 What we score

- **Video overlay:** can the UI sit on top of a native HDR video layer without breaking HDR, frame rate or audio?
- **TV focus:** D-pad navigation (remote control arrows), focus memory, focus restoration.
- **Accessibility:** screen readers (VoiceOver, TalkBack, Narrator, Orca), captions, contrast, text size.
- **Performance and memory.**
- **Code sharing:** share of UI code reused across our targets.
- **Hiring pool.**
- **Licensing.**
- **Risk.**

Scores are 1 (poor) to 5 (excellent).

### 2.2 Score table

| Option | Overlay on native HDR video | TV focus | Accessibility | Perf / memory | UI code sharing | Hiring | Licensing | Risk (5 = low) | **Total /40** |
|---|---|---|---|---|---|---|---|---|---|
| (a) Rust core + Tauri (web UI) desktop | 3 | 3 | 3 | 3 | 5 | 4 | 5 | 2 | **28** |
| (b) Rust core + native UIs (SwiftUI, Compose, WinUI/GTK) | 5 | 5 | 5 | 5 | 2 | 3 | 5 | 4 | **34** |
| (c) Kotlin / Compose Multiplatform | 3 | 3 | 3 | 3 | 4 | 3 | 5 | 3 | **27** |
| (d) Flutter (+ media_kit) | 2 | 3 | 4 | 4 | 4 | 4 | 5 | 2 | **28** |
| (e) React Native (+ tvos, windows, macos, web, Vega) | 4 | 4 | 4 | 3 | 4 | 5 | 5 | 3 | **32** |
| (f) Qt / QML | 3 | 3 | 3 | 4 | 4 | 2 | 3 | 3 | **25** |
| (g) Slint | 2 | 2 | 2 | 5 | 3 | 1 | 3 | 2 | **20** |
| (h) Lightning.js / Solid (low-end TVs) | 2 | 5 | 2 | 5 | 2 | 2 | 5 | 3 | **26** |
| (i) Electron | 2 | 2 | 4 | 1 | 5 | 5 | 5 | 2 | **26** |
| **Recommended hybrid**: (b) for Apple + Android, Solid web UI for web/TV-web, Tauri shell for Win/Linux | 4–5 | 5 | 4–5 | 4 | 3 | 4 | 5 | 3 | **~34** |

### 2.3 Notes per option

**(a) Rust core + Tauri v2 (web UI) on desktop.**
- Tauri v2 is mature and active. Core is at 2.11.x in mid-2026 ([Tauri releases](https://v2.tauri.app/release/tauri/)).
- It uses the OS web view: WebView2 on Windows, WKWebView on macOS, WebKitGTK on Linux. That is much lighter than Electron.
- Video overlay: possible only by putting mpv in a native child window under a transparent web view. A community plugin does this and says it needs a transparent window ([tauri-plugin-libmpv](https://classic.yarnpkg.com/en/package/tauri-plugin-libmpv-api)). Its health score is low ([depscope](https://depscope.dev/pkg/npm/tauri-plugin-libmpv-api)). Others reposition a separate mpv window to match an HTML box ([Tauri discussion](https://github.com/orgs/tauri-apps/discussions/6343)). So we would write our own integration.
- Linux WebKitGTK is slower than Chromium and transparency on Wayland needs testing.
- Big upside: the same Solid UI code runs in the browser, on webOS and Tizen, and on desktop.

**(b) Rust core + native UIs.**
- SwiftUI covers iOS, iPadOS, tvOS, macOS and visionOS from one codebase. Focus engine on tvOS is first-class.
- Jetpack Compose plus Compose for TV covers phone, tablet, Android TV, Google TV and Fire OS. Compose for TV's `tv-material` reached 1.1.0 stable and `tv-foundation` 1.0.0 stable in May 2026 ([Compose for TV releases](https://developer.android.com/jetpack/androidx/releases/tv?hl=de)).
- Video overlay: native video layers (`AVSampleBufferDisplayLayer`, `SurfaceView`) composite with native UI correctly. This is the gold standard.
- WinUI 3 (Windows) and GTK4 (Linux) would add two more UI codebases. That is the main cost.

**(c) Compose Multiplatform (CMP).**
- Android, iOS and Desktop (JVM) are stable. Web (Kotlin/Wasm) is Beta ([Kotlin docs](https://kotlinlang.org/docs/multiplatform/supported-platforms.html), [JetBrains 1.9 post](https://blog.jetbrains.com/kotlin/2025/09/compose-multiplatform-1-9-0-compose-for-web-beta/)). 1.11 is current **(verify)** ([JetBrains What's new 1.11](https://kotlinlang.org/docs/multiplatform/whats-new-compose-111.html)).
- **No tvOS UI target.** We would still need SwiftUI for Apple TV.
- Desktop runs on the JVM, so memory is higher. Placing UI above a heavyweight native video window is awkward.
- Web output is a canvas, which hurts accessibility and is unsuited to old TV browsers.

**(d) Flutter + media_kit.**
- Flutter draws everything itself, so it is consistent across platforms.
- Video is shown as a texture inside Flutter's own renderer. That path is SDR-composited, so HDR passthrough and true DV are not available **(verify for Impeller in 2026)**.
- media_kit wraps libmpv. It has one main maintainer; the TV add-on is low-health ([depscope media_kit](https://depscope.dev/pkg/pub/media_kit), [media_kit_tv](https://mcp.depscope.dev/pkg/pub/media_kit_tv)).
- New in 2026: LG ships Flutter for webOS TV (webOS 26 "Re:New" and later) ([LG](https://webostv.developer.lge.com/news/flutter-for-webos-tv-is-now-available-for-developers)). Samsung supports Flutter on Tizen and moved its 2026 toolchain to GCC 14 ([Samsung](https://developer.samsung.com/smarttv/develop/native/flutter.html)).
- No official tvOS support.

**(e) React Native.**
- The New Architecture (Fabric) is the only architecture since 0.82 **(verify)** ([dev.to summary](https://dev.to/astraedus/5-new-react-native-2026-features-and-2-im-still-waiting-for-2j0o)).
- react-native-tvos supports Apple TV and Android TV with Fabric and Hermes ([react-native-tvos](https://github.com/react-native-tvos/react-native-tvos/)).
- React Native for Windows is Fabric-only from 0.82 and builds on the Windows App SDK; 0.83 shipped in June 2026 ([Microsoft devblog](https://devblogs.microsoft.com/react-native/2026/)).
- Amazon's new Fire TV OS, **Vega OS**, is Linux-based and uses React Native as a first-class app model ([Amazon developer](https://developer.amazon.com/docs/vega/0.24/vega-rn-overview), [It's FOSS](https://itsfoss.com/news/amazon-vega-os/)). This is a real argument for RN.
- Video: native views (AVPlayer / Media3 / mpv) can be wrapped as native components, so HDR is preserved.
- Weak spots: no Linux desktop; JavaScript thread pressure on low-end TVs; native modules still needed for every engine.

**(f) Qt 6 / QML.**
- Qt 6.11 shipped March 2026 ([Qt mailing list](https://lists.qt-project.org/pipermail/development/2026-May/047122.html)).
- Proven for media: Jellyfin Desktop (formerly Jellyfin Media Player) moved to Qt 6 with libmpv via MpvQt ([Linuxiac](https://linuxiac.com/jellyfin-marks-7-years-with-major-desktop-app-changes/), [Flathub](https://flathub.org/de/apps/org.jellyfin.JellyfinDesktop)).
- Typical integration uses mpv's OpenGL render API, which loses HDR output.
- LGPL obligations on mobile are awkward; commercial licence is costly. Small hiring pool for QML.

**(g) Slint.**
- Rust-native, light, royalty-free licence if you show attribution ([Slint licence](https://components.espressif.com/components/slint/slint/versions/1.17.0/license?language=en)).
- iOS support was still in development at last report **(verify)**. No TV focus model. Tiny hiring pool.
- Good for embedded control panels. Not for this product.

**(h) Lightning.js 3 with Blits or Solid.**
- A WebGL renderer for TV boxes and cheap smart TVs. Very fast on weak hardware.
- Built-in focus model suited to remote controls.
- Renderer and Blits are active in 2026 ([Lightning renderer](https://github.com/lightning-js/renderer), [Blits](https://github.com/lightning-js/blits), [Solid for Lightning](https://github.com/lightning-js/solid/releases)).
- Canvas rendering means accessibility must be built by hand.
- Keep as a **plan B for old/low-end TV models** if our Solid DOM app is too slow there. The Solid mental model carries over.

**(i) Electron.**
- Bundles a full Chromium per app: 150–400 MB of memory is common.
- Same video limits as any web view.
- Rejected.

### 2.4 Why the hybrid wins

- Apple TV forces SwiftUI (or React Native). Nothing else has first-class tvOS.
- Android TV and Fire OS strongly favour Compose plus Media3 for playback quality.
- webOS and Tizen force a web app (or Flutter on newest LG/Samsung only).
- The web app is required anyway.
- So the web UI already exists. Reusing it for the Windows/Linux desktop shell costs the least.
- The native layers carry playback quality. The shared core and design system carry consistency.

**How we avoid "inconsistent UX per platform":**
1. One design system with shared tokens (colour, type, spacing, motion) exported to Swift, Kotlin and CSS.
2. One feature-parity matrix, tracked per release.
3. View-model logic (what is on a screen, in what order, and why) lives in the Rust core where practical, so screens behave the same.
4. Platform conventions are respected for navigation, gestures and accessibility. Brand and layout stay identical.

---

## 3. Shared core

### 3.1 What goes in the Rust core

| Module | Purpose | Shared by |
|---|---|---|
| API client | Typed client for the server API, generated from the OpenAPI spec. Auth refresh, retries, server discovery. | All native apps; server tests |
| Sync engine | Watch state, ratings, playlists. Event log with offline queue. | All |
| Offline database | SQLite (via `rusqlite`/`sqlx`) cache of library metadata. | All native apps |
| Download manager | Background downloads, resume, storage quotas, transcode-for-download requests. | Mobile, desktop |
| Playback decision | Device capability profile → direct play / remux / transcode; track and subtitle selection. | Apps and server (same crate) |
| Subtitle handling | Parsing SRT/WebVTT/ASS/PGS metadata, search, timing offsets, OpenSubtitles-style lookup. Rendering stays native (libass via mpv, or platform). | All |
| Media-info parsing | HDR/DV profile detection, codec strings for capability checks. | Apps, server |
| Telemetry and logs | Local diagnostics, opt-in crash reports. | All |
| View-model helpers | Home-row ordering, "continue watching" rules, search ranking. | All |

**What stays native:** rendering, focus, gestures, accessibility, video engines, OS integrations (Now Playing, Picture-in-Picture, background audio, notifications, CarPlay/Android Auto later).

### 3.2 Binding tools

| Tool | Target | Status |
|---|---|---|
| **UniFFI** (Mozilla) | Swift, Kotlin, Python | Active; 0.32 in 2026 adds recursive enums and mutable records, with a breaking change for Kotlin byte buffers ([Renovate PR quoting notes](https://github.com/SnapXL/SnapXRust/pull/13), [changelog](https://github.com/mozilla/uniffi-rs/blob/main/CHANGELOG.md)). Pre-1.0, so expect breaking changes. |
| **Gobley** | UniFFI for Kotlin Multiplatform | Useful if we ever adopt KMP. |
| **flutter_rust_bridge** | Dart | Only if we choose Flutter. |
| **wasm-bindgen** | Web / WebAssembly | For web reuse of pure logic (decision engine, parsers). |
| **cbindgen / C ABI** | C, C++, C# | For WinUI fallback or other hosts. |
| Tauri commands | Desktop shell | Rust core is called in-process. |

### 3.3 Rust core vs duplicating per platform

| | Rust core | Duplicate in Swift + Kotlin + TS |
|---|---|---|
| Behaviour consistency | One implementation | Drifts over time |
| Effort to start | Higher (bindings, build tooling) | Lower |
| Effort over 3+ years | Lower | Triples every fix |
| Debugging | Cross-language stack traces are harder | Easier |
| Binary size | +2–6 MB per app **(estimate)** | None |
| Hiring | Rust developers are scarcer but growing | Easy |

**Decision:** Rust core for logic that must behave identically (sync, decisions, parsing, downloads).
Keep the web app's API client in TypeScript, generated from the same OpenAPI spec, because older TV browsers handle WebAssembly unevenly **(verify on webOS 4–5 / Tizen 5)**.

---

## 4. Server

### 4.1 Language and runtime

| Option | For | Against | Score /5 |
|---|---|---|---|
| **Rust** (axum, tokio) | Same language as the shared core: one capability model, one decision engine. Low memory on NAS boxes. No garbage-collector pauses. Single static binary. | Slower to build features. Smaller talent pool. Few mature Rust media servers exist as references (e.g. Dim is early-stage ([selfhosting.sh](https://selfhosting.sh/compare/dim-vs-jellyfin/))). | **4.5** |
| Go | Simple, fast to build, great concurrency. `tsnet` embeds Tailscale natively. | Second language next to Rust core. | 4 |
| .NET (C#) | Jellyfin and Emby precedent. Rich ecosystem. | Jellyfin's EF Core migration showed ORM-driven performance problems on big libraries ([jellywatch](https://jellywatch.app/blog/jellyfin-10-11-ef-core-migration-chaos-lessons-learned-2026), [State of the Fin](https://jellyfin.org/posts/state-of-the-fin-2026-01-06)). Higher memory. | 3.5 |
| Kotlin / JVM | Shares with Android if we used KMP. | JVM memory on small NAS devices. | 3 |
| Node.js | Shares with the web app. | Weak for CPU-heavy scanning; memory. | 2.5 |

**Choice: Rust.**

### 4.2 Database

- **SQLite by default.** One file, no admin, WAL mode (write-ahead logging, which allows readers during writes), FTS5 full-text search. Fits 95%+ of home installs.
- **Postgres as an option** for very large libraries or many concurrent users.
- Use `sqlx` with hand-written SQL, not a heavy ORM.
- **Lesson from Jellyfin 10.11:** never load whole datasets and filter in memory. Push filtering, sorting and paging into SQL ([jellywatch](https://jellywatch.app/blog/jellyfin-version-12-0-versioning-change-roadmap-2026)).
- Keep the schema portable between SQLite and Postgres from day one, with CI running both.

### 4.3 Transcoding

- Run FFmpeg as a **separate process**, not linked into the server. Benefits: crash isolation, easy upgrades, and a cleaner licence boundary.
- Ship our own FFmpeg build (like `jellyfin-ffmpeg`) with patches for tone mapping and hardware paths.
- Hardware paths:

| Vendor / OS | Decode | Encode | Tone-map |
|---|---|---|---|
| Intel (Linux/Windows) | VAAPI / QSV | QSV / VAAPI | OpenCL / VPP / Vulkan |
| NVIDIA | NVDEC | NVENC | CUDA / Vulkan |
| AMD (Windows) | D3D11VA / D3D12 | AMF | OpenCL |
| AMD (Linux) | VAAPI | VAAPI | OpenCL / Vulkan |
| Apple | VideoToolbox | VideoToolbox | Metal / VideoToolbox |
| Rockchip ARM | RKMPP | RKMPP (H.264/HEVC encode new in FFmpeg 8.1 ([Linuxiac](https://linuxiac.com/?p=209090))) | RGA |
| Generic Vulkan | Vulkan video | Vulkan (AV1/H.264/HEVC encode growing in FFmpeg 8.x) | libplacebo |

- Prefer, in order: **direct play → direct stream (remux only) → audio-only transcode → full video transcode.**
- Add GPU tone-mapping (HDR → SDR) and Dolby Vision profile 7 → 8.1 metadata conversion.
- Extras: trickplay thumbnails (preview images on the seek bar), chapter images, intro/credits detection (audio fingerprinting), PGS subtitle burn-in only when the client cannot render it.

### 4.4 Packaging and streaming

- **HLS with fMP4 (CMAF) segments** as the main adaptive format. CMAF is the common MP4 segment format usable by both HLS and DASH.
- Apple requires fMP4 for HEVC in HLS ([Apple HLS spec](https://developer.apple.com/documentation/http-live-streaming/hls-authoring-specification-for-apple-devices.md)).
- DASH manifest generated from the same segments for clients that prefer it.
- Direct file serving with HTTP range requests for direct play.
- Segment on demand; cache short-term on disk with a size cap.

### 4.5 Scanning and file watching at scale

- Use OS file events (`notify` crate: inotify, FSEvents, ReadDirectoryChangesW).
- **Network shares (SMB/NFS) often send no events.** Always pair events with periodic reconciliation scans.
- Detect moves and renames by a cheap fingerprint (size + hash of first and last few MB).
- `ffprobe` (or libavformat in-process for speed) for media info, in a bounded worker pool with back-pressure so scans never starve playback.
- Raise inotify watch limits on Linux and document it in the installer.

### 4.6 Metadata providers and their terms

| Provider | Content | Commercial terms |
|---|---|---|
| **TMDB** | Movies, TV, people, images | Free for non-commercial use with attribution. Commercial use needs a licence by contacting TMDB ([TMDB FAQ](https://developer.themoviedb.org/docs/faq)). A $149/month figure for <$1M revenue is reported by third parties only **(verify)** ([api.market](https://api.market/blog/sleeyax/entertainment/best-movie-apis)). Terms updated June 2026 ([ToS tracker](https://tostracker.app/document/themoviedb)). |
| **TheTVDB** | TV episode ordering, artwork | Paid licence/subscription for commercial projects **(verify current v4 terms)** ([TheTVDB v4 API](https://github.com/thetvdb/v4-api)). |
| **MusicBrainz** | Music metadata | Core data is CC0 (public domain). API rate limit about 1 request/second; commercial users are asked to support MetaBrainz **(verify)**. |
| Cover Art Archive, fanart.tv, OpenSubtitles | Art and subtitles | Each needs its own API key and terms check. |
| Local NFO files and embedded tags | User-owned | No restrictions. |

**Design:** every provider is a plugin. Users can bring their own API keys. That keeps us inside non-commercial terms for self-hosters while we negotiate commercial licences.

### 4.7 Plugin model

- **WASM plugins via Extism** (a plugin framework on top of the Wasmtime runtime). Rust host SDK at 1.30; guest kit 1.4 ([docs.rs extism](https://docs.rs/crate/extism), [extism-pdk](https://docs.rs/crate/extism-pdk/latest)).
- Plugins run sandboxed with memory limits, timeouts and host-controlled HTTP.
- Plugin types: metadata provider, scanner/parser, notification, auth provider, subtitle provider.
- Heavy plugins (for example a DVR) run out-of-process and talk over the public API.
- Compare: Jellyfin loads .NET assemblies in-process, so a bad plugin can crash the server.

### 4.8 API design

| Option | Use |
|---|---|
| **REST + JSON with OpenAPI 3.1** | Main public API. Generates Rust, TypeScript, Swift and Kotlin clients. Easy for third parties. |
| **WebSocket or Server-Sent Events** | Real-time events: playback progress, library changes, remote control ("cast" to another device). |
| gRPC | Rejected for clients: browsers and TV web runtimes need gRPC-Web proxies. Fine for internal server-to-transcoder links if ever split. |
| GraphQL | Optional later for the web home screen. Not needed at launch. |

### 4.9 Authentication

- Local accounts with **passkeys** (WebAuthn: phishing-resistant sign-in with device biometrics) plus password fallback.
- **OIDC** (OpenID Connect) to plug into Authelia, Authentik, Keycloak, Google, Microsoft and others.
- **Device authorization grant** (RFC 8628): the TV shows a code or QR, the user approves on a phone. Essential for TVs.
- Profiles with PINs and parental ratings.
- Short-lived access tokens plus refresh tokens; per-device revocation.

### 4.10 Remote access

| Approach | Pros | Cons |
|---|---|---|
| UPnP / NAT-PMP / PCP port mapping | Zero cost, direct speed. | Fails behind CGNAT (carrier-grade NAT, common on mobile and fibre ISPs) and many routers disable UPnP. |
| Direct TLS with vendor-issued DNS name (Plex's `*.plex.direct` model) | Valid HTTPS without user setup. | Needs a small vendor DNS/ACME service. |
| **Hole punching + relay (iroh)** | Works behind most NATs. iroh 1.0 (June 2026) does QUIC hole punching with relay fallback, using the IETF QUIC NAT traversal draft ([iroh 1.0 blog](https://iroh.computer/blog/v1), [docs.rs](https://docs.rs/crate/iroh/1.0.0)). Rust-native, so it fits server and core. Relays are self-hostable. | Relays cost bandwidth if we host them. Web browsers cannot use raw QUIC hole punching. |
| WireGuard / Tailscale-style mesh | Strong security. | Every viewing device needs a VPN app, which is impractical on TVs ([Zima guide](https://shop.zimaspace.com/blogs/zima-campaign-hub/jellyfin-remote-streaming-guide)). |
| Reverse proxy / Cloudflare tunnel | Power users already do it. | Cloudflare's terms restrict video over its standard tunnel **(verify)**. |

**Recommendation, layered:**
1. LAN direct with mDNS (local network discovery).
2. Automatic port mapping + vendor DNS name + Let's Encrypt certificate.
3. iroh hole punching from native apps, with relay fallback (bandwidth-capped on our relays; self-hostable).
4. Documented reverse-proxy mode for experts.
5. The web app reaches remote servers through 2 or a relay-backed HTTPS endpoint.

### 4.11 Multi-server federation

- A user may own several servers and receive shares from friends.
- An **optional cloud account directory** handles discovery and sharing invitations only. Media and libraries never leave the user's servers.
- Servers trust each other with signed tokens scoped to a library and a user.
- Apps merge libraries from several servers in the UI ("unified library") with source labels.
- Fully decentralised discovery (no vendor cloud) is supported via manual server addresses and invite codes.

### 4.12 Sync protocol for watch state

- Each change is an **event**: `{user, item, field, value, hybrid-logical-clock time, device}`.
  A hybrid logical clock mixes wall-clock time with a counter so events order correctly even when device clocks drift.
- Merge rules per field:
  - Resume position: furthest point wins unless reset. This replaces "last writer wins", which lost progress in 8,362 of 10,000 simulated runs. The rules live in [core/docs/sync-rules.md](../core/docs/sync-rules.md).
  - "Played" flag: last writer wins, but "played" beats a stale "in progress".
  - Play count: a grow-only counter (a simple CRDT, a data type that always merges without conflicts).
  - Ratings and favourites: last writer wins.
- Offline devices queue events and replay them.
- A full CRDT library such as Automerge is overkill for this data. The per-field rules above are enough and are easy to test.
- The same log syncs between federated servers and the optional cloud.

---

## 5. Web app

### 5.1 Framework choice

| Framework | For | Against | Score /5 |
|---|---|---|---|
| **SolidJS** | Fine-grained reactivity: no virtual DOM, small runtime, fast on weak TV CPUs. JSX looks like React. Same model as Solid for Lightning if we need the low-end TV fallback. | Smaller ecosystem and hiring pool than React. | **4.5** |
| React | Largest hiring pool and ecosystem. Would share with React Native if we went that way. | Heavier on old TVs; re-render tuning needed. | 4 |
| Svelte 5 | Small output, good DX (developer experience). | No path to Lightning or React Native. | 3.5 |
| Vue / Angular / Lit | Viable. | No particular advantage here. | 3 |

**Choice: SolidJS + TypeScript + Vite.**
Revisit only if we pick React Native as the cross-platform UI (then use React).

### 5.2 How the web app is shared

One web codebase, four "shells":

| Shell | Runtime | Video | Input |
|---|---|---|---|
| Browser | Chrome, Edge, Safari, Firefox | `<video>` + MSE player | Mouse, keyboard, touch |
| Windows/Linux desktop | Tauri v2 web view over native libmpv layer | libmpv | Mouse, keyboard, gamepad, remote (HTPC "10-foot" mode) |
| LG webOS | webOS web runtime | Platform `<video>` | Magic Remote (pointer) + D-pad |
| Samsung Tizen | Tizen web runtime | AVPlay or `<video>` | D-pad |
| (Later) Fire TV Vega OS | Vega WebView | Platform | D-pad |
| (Later) Xbox | WebView2 in UWP **(verify store policy: a single report says UWP is no longer accepted in 2026 ([Generación Xbox](https://en.generacionxbox.com/microsoft-confirms-an-important-change-in-xbox-uwp-apps-are-no-longer-accepted-in-the-store/)))** | Platform | Gamepad |

Shared pieces:
- Components and design tokens.
- A **focus engine** (spatial navigation) that works with D-pad, keyboard and pointer. Built once, tested on every TV.
- A **player adapter** interface: `play / pause / seek / tracks / events`. Implementations: MSE, webOS, AVPlay, Tauri-mpv bridge.
- A **capability probe** per shell that reports codecs, HDR, audio passthrough and display modes to the server.

Build-time targets strip unused adapters so TV bundles stay small.

---

## 6. Recommended architecture

### 6.1 Diagram

```mermaid
flowchart TB
  subgraph Server["Self-hosted server (Rust)"]
    API["REST + OpenAPI · WebSocket events"]
    AUTH["Auth: passkeys · OIDC · device code"]
    LIB["Library: scanner · watcher · metadata plugins (WASM)"]
    DEC["Playback decision (shared Rust crate)"]
    TX["Transcode orchestrator"]
    FF["FFmpeg process (LGPL/GPL build)\nVAAPI · QSV · NVENC · AMF · VideoToolbox · Vulkan"]
    PKG["HLS/DASH packager (fMP4/CMAF)"]
    DB[("SQLite (default) / Postgres")]
    SYNC["Sync log (HLC events)"]
    NET["Remote access: port mapping · iroh QUIC + relay"]
    API --- AUTH
    API --- LIB
    API --- DEC --> TX --> FF --> PKG
    LIB --- DB
    SYNC --- DB
    API --- SYNC
    API --- NET
  end

  subgraph Core["Shared Rust core"]
    C1["API client · sync engine · offline DB"]
    C2["Download manager"]
    C3["Playback decision · capability model · subtitles"]
  end

  subgraph Apple["Apple: SwiftUI (iOS · iPadOS · tvOS · macOS)"]
    AUI["SwiftUI UI + tvOS focus"]
    AENG["FFmpeg demux → VideoToolbox → AVSampleBufferDisplayLayer\nAVPlayer (HLS) · MPVKit fallback"]
  end

  subgraph Android["Android: Kotlin + Compose / Compose for TV"]
    DUI["Compose UI + TV focus"]
    DENG["Media3 (tunneling · DV · passthrough · AFR)\nlibmpv fallback"]
  end

  subgraph Web["SolidJS web UI (one codebase)"]
    W1["Browser: MSE player"]
    W2["webOS / Tizen: platform video"]
    W3["Windows / Linux: Tauri v2 shell\ntransparent WebView over libmpv gpu-next"]
  end

  subgraph Later["Later / optional"]
    R["Roku: BrightScript + SceneGraph"]
    X["Xbox / Vega OS: web shell"]
  end

  Core -- UniFFI --> Apple
  Core -- UniFFI --> Android
  Core -- in-process --> W3
  Core -. WASM (selected modules) .-> W1
  Apple <--> API
  Android <--> API
  Web <--> API
  Later <--> API
  Apple <-. iroh/relay .-> NET
  Android <-. iroh/relay .-> NET
  W3 <-. iroh/relay .-> NET
```

### 6.2 Decision table (ADR style)

ADR means "architecture decision record": a short note of what we chose, why, and how hard it is to undo.

| # | Decision | Options considered | Choice | Why | Main risks | Reversibility |
|---|---|---|---|---|---|---|
| 1 | Video ownership | Web video everywhere; native engine with UI overlay | **Native engine + UI overlay** | Only path to HDR/DV, refresh switching, passthrough | More engine code per platform | Low (foundational) |
| 2 | Apple engine | AVPlayer only; VLCKit; libmpv; custom AVSampleBufferDisplayLayer pipeline | **Custom pipeline + AVPlayer, MPVKit fallback** | Native DV/EDR with MKV support | A/V sync and seeking are hard to get right; staged via AVPlayer first | Medium |
| 3 | Android engine | Media3; libVLC; libmpv | **Media3 + libmpv fallback** | Tunneling, DV, passthrough, AFR | Device fragmentation; DV certification varies | Medium |
| 4 | Desktop engine (Win/Linux) | libmpv; libVLC; own FFmpeg+D3D/Vulkan | **libmpv gpu-next** | Best renderer; HDR; passthrough | Embedding API limits (needs own surface) | Medium |
| 5 | Apple UI | SwiftUI; RN; CMP; Flutter | **SwiftUI** | Only first-class tvOS option; best a11y | Separate codebase from Android | Low–medium |
| 6 | Android UI | Compose; RN; Flutter | **Compose + Compose for TV** | Native TV focus; stable TV libraries | Separate codebase from Apple | Low–medium |
| 7 | Web + TV-web UI | React; Solid; Svelte; Lightning | **SolidJS** | Speed on weak TVs; Lightning fallback path | Smaller hiring pool | Medium (JSX ports to React) |
| 8 | Win/Linux desktop shell | Tauri; Electron; Qt/QML; WinUI+GTK; CMP desktop | **Tauri v2 + native mpv layer** (gated by spike) | Reuses web UI; light memory | Transparency/z-order and Wayland issues; WebKitGTK perf | High (fallback: Qt 6/QML shell, same Rust core) |
| 9 | Shared logic | Duplicate per platform; KMP; Rust core | **Rust core via UniFFI** | One behaviour everywhere; shared with server | Binding churn (UniFFI pre-1.0); build complexity | Medium |
| 10 | Server language | Rust; Go; .NET; JVM; Node | **Rust** | Shares core; low memory | Slower feature velocity | Low |
| 11 | Database | SQLite; Postgres; both | **SQLite default, Postgres option** | Zero-admin for homes; scale option | Two dialects to test | Medium |
| 12 | Transcoder integration | Link libav*; spawn FFmpeg | **Spawn FFmpeg process** | Isolation; licence boundary; upgrades | Process management overhead | High |
| 13 | Streaming format | HLS-TS; HLS-fMP4; DASH | **HLS fMP4/CMAF (+ DASH manifest)** | Apple needs fMP4 for HEVC; one segment set | Older TVs prefer TS | High |
| 14 | API | REST/OpenAPI; gRPC; GraphQL | **REST/OpenAPI + WebSocket** | Works on every runtime; generates clients | Chattier than GraphQL for home screens | Medium |
| 15 | Plugins | In-process native; WASM; out-of-process | **WASM (Extism) + out-of-process for heavy** | Sandboxed; language-neutral | WASM host API design effort | Medium |
| 16 | Remote access | UPnP; relay; VPN mesh | **Layered: UPnP+DNS → iroh hole punch → relay** | Works behind CGNAT; no VPN app on TVs | Relay bandwidth cost | High |
| 17 | Sync | Full CRDT; server-wins; event log | **HLC event log with per-field rules** | Simple, testable, offline-friendly | Edge cases on clock skew | High |
| 18 | Auth | Passwords; OIDC; passkeys | **Passkeys + OIDC + device code** | Secure; TV-friendly | Passkey UX on TVs needs phone hand-off | High |

### 6.3 Phased rollout

The order follows two rules.
First, prove the hardest playback paths early.
Second, ship where the most users watch: TV first among clients, then mobile.

| Phase | Scope | Exit test |
|---|---|---|
| **0. Spikes (6–8 weeks)** | (a) Tauri transparent web view over libmpv on Windows 11 HDR and on Linux (KDE Wayland + X11). (b) tvOS custom pipeline: MKV with DV 8.1 + TrueHD → MAT/PCM. (c) Media3 on Shield + Chromecast with Google TV + Fire TV 4K Max: DV, tunneling, passthrough, AFR. (d) Rust core via UniFFI in a hello-world Swift + Kotlin app. (e) Server: scan 50k items in SQLite; remux to fMP4 HLS. | Pass/fail list per spike. Desktop spike fails → switch row 8 to Qt 6/QML. |
| **1. Server + web** | Rust server MVP (scan, metadata, direct play, remux, hardware transcode on Intel/NVIDIA). Solid web app (browser). Auth with passkeys and device code. | A household can watch everything in a browser, locally and remotely. |
| **2. Apple TV + Android TV / Google TV / Fire OS** | SwiftUI tvOS app and Compose TV app, both on the Rust core. | DV, HDR10, AFR and passthrough pass the device test matrix. |
| **3. iOS/iPadOS + Android mobile** | Reuse tvOS/Android code. Add downloads, Picture-in-Picture, casting. | Offline downloads and sync survive airplane-mode tests. |
| **4. Windows + Linux desktop (Tauri) and macOS (SwiftUI)** | Desktop and "10-foot" HTPC mode. | HDR10 output, refresh switching, WASAPI passthrough on Windows. |
| **5. LG webOS + Samsung Tizen** | Package the Solid app for TVs. Capability probes per model year. | Runs smoothly on 2021+ models; fallback list for older. |
| **6. Federation, cloud directory, plugins marketplace** | Sharing between servers; unified library. | Two-server household test. |
| **7. Optional ports** | Fire TV Vega OS (web shell or RN for Vega), Roku (BrightScript), Xbox (if store path is clear). Lightning/Solid for very low-end TVs. | Business case per platform. |

---

## 7. Licensing implications

_This is engineering guidance, not legal advice. Get a lawyer's review before any commercial release._

### 7.1 Open-source licences

| Component | Licence | What it means for us |
|---|---|---|
| mpv / libmpv | GPL 2+ by default; **LGPL 2.1+ with `-Dgpl=false`** | Use only the LGPL build in apps. LGPL lets proprietary apps link it dynamically if users can swap the library. MPVKit ships both builds ([MPVKit](https://github.com/mpvkit/MPVKit)). |
| FFmpeg | LGPL 2.1+ default; GPL if `--enable-gpl` (x264, x265, some filters) | Apps: LGPL build only. Server: a GPL build is fine when run as a separate program we distribute alongside, with source offered **(confirm with counsel)**. |
| libplacebo | LGPL 2.1+ | Same as mpv LGPL. |
| dav1d | BSD-2 | Permissive. |
| libass | ISC | Permissive. |
| VLC / libVLC | LGPL 2.1+ (core) | Fine if used. |
| Media3 | Apache 2.0 | Permissive. |
| Qt | LGPL 3 / GPL / commercial | LGPL 3 on iOS is awkward (relinking requirement); commercial licence otherwise. Avoided by our choice. |
| Slint | GPL 3, royalty-free with attribution, or commercial ([licence](https://components.espressif.com/components/slint/slint/versions/1.17.0/license?language=en)) | Not used. |
| Tauri, Solid, Extism, iroh, UniFFI, axum, sqlx | MIT / Apache 2.0 | Permissive. |

### 7.2 App stores

- **GPL code cannot safely ship in the Apple App Store.** Apple's terms add restrictions that conflict with GPL; VLC was pulled for this reason in 2011. So iOS/tvOS/macOS-store builds use LGPL builds only.
- **LGPL in the App Store:** ship libraries as dynamic frameworks and publish our object files or relinking instructions where the licence requires it **(confirm approach with counsel)**. VLC for iOS ships today under LGPL/MPL.
- Google Play, Microsoft Store, LG and Samsung stores do not block LGPL. They have their own content and review rules.
- Our own code can stay proprietary, or be open source under a permissive or copyleft licence. That is a separate business decision.

### 7.3 Codec patents

- **HEVC (H.265):** patent pools charge per decoder or encoder copy. Access Advance now also runs the former Via LA HEVC/VVC pool as "VCL Advance" ([Access Advance](https://www.businesswire.com/news/home/20260126799824/en/Access-Advance-Extends-HEVC-Advance-Rate-Increase-Deadline)). The HEVC Advance programme explicitly targets software decoders and encoders shipped in consumer software ([programme overview](https://accessadvance.com/wp-content/uploads/2025/07/HEVC-Advance-Program-Overview-July-2026.pdf)). A 25% rate increase deferral ended 30 June 2026.
  - **Mitigation:** use OS and hardware decoders (VideoToolbox, MediaCodec, Media Foundation/D3D11VA, VAAPI). The device or OS maker usually holds the licence.
  - Software HEVC decode in FFmpeg inside a commercial app, and software HEVC encode on the server, are the exposure points. Make them hardware-first and get counsel's view on the remainder.
- **AV1:** royalty-free from the Alliance for Open Media. Note Access Advance began exploring an AV1/AV2 device and software pool in August 2026 ([Business Wire](https://secure.businesswire.com/news/home/20260825292774/en/Access-Advance-Launches-Exploration-Phase-for-an-AV1AV2-Device-and-Software-Patent-Pool-Invites-Participation-of-Potential-Licensors)). Watch it.
- **H.264:** pool licence covers most uses; free-to-end-user software has historically had caps that small vendors fall under **(verify)**.
- **VVC (H.266):** not needed at launch.

### 7.4 Dolby, DTS and Dolby Vision

| Item | Passthrough (we send bits unchanged) | Software decode (we decode) |
|---|---|---|
| AC-3 (Dolby Digital) | No licence needed for the bits; trademark use needs licence | Core patents expired; FFmpeg decoder widely used |
| E-AC-3 (Dolby Digital Plus) | Same | FFmpeg decodes the core; Atmos objects (JOC) are not decoded; commercial decode normally needs a Dolby licence **(verify)** |
| TrueHD / Atmos | Same | FFmpeg decodes TrueHD channels, not Atmos objects. A Dolby licence is required for Atmos rendering and for MAT re-wrapping |
| DTS / DTS-HD MA / DTS:X | Same | FFmpeg decodes DTS core and lossless; DTS:X objects need a licence from Xperi |
| Dolby Vision | Signal to a DV device via platform decoder: covered by the device maker | Player-side DV processing (libplacebo-style) is reverse-engineered; shipping it commercially and using the "Dolby Vision" name needs a Dolby agreement **(counsel)** |

**Posture:**
1. Passthrough by default wherever hardware allows.
2. Platform decoders next (Apple, Android and TVs are licensed).
3. Server transcodes to AAC or E-AC-3 for devices that cannot handle the source.
4. Seek Dolby and DTS licences before marketing "Atmos" or "Dolby Vision" support on platforms where we decode in software.

Plex users have long reported DTS-HD and TrueHD limitations tied to licensing, though Plex has not published an official statement ([Plex forum](https://forums.plex.tv/t/can-t-direct-play-truehd-audio/723695)).

### 7.5 Metadata licences

- TMDB: commercial licence required for a paid product ([TMDB FAQ](https://developer.themoviedb.org/docs/faq)). Show TMDB attribution and the non-endorsement notice.
- TheTVDB: commercial licence required **(verify terms)**.
- Bring-your-own-key for self-hosters keeps open-source or free distributions compliant.

---

## 8. Open questions to resolve in Phase 0

1. Can a transparent WebView2 sit over an mpv HDR10 child window on Windows 11 without losing HDR or frame pacing? Same question for WebKitGTK on KDE Wayland.
2. Which Dolby licence route (if any) lets an Apple TV app send TrueHD Atmos as Dolby MAT, and what does it cost?
3. What is TMDB's 2026 commercial price and TheTVDB's current licence?
4. Can our profile 7 → 8.1 conversion use an existing open-source tool under a compatible licence, or do we write our own?
5. Is UWP still accepted in the Xbox Store in 2026, and is WebView2 available to Win32/GDK apps?
6. What WebAssembly support do 2019–2021 webOS and Tizen models have?
7. Business model: open source, open core, or proprietary? This changes the GPL/LGPL and metadata choices.

---

## Glossary

- **AFR (auto frame rate):** switching the display's refresh rate to match the video.
- **ASS/SSA:** styled subtitle format common in anime; needs libass to render well.
- **Bitstream / passthrough:** sending compressed audio unchanged to a receiver.
- **CGNAT:** carrier-grade NAT; your ISP shares one public IP among many homes, which blocks incoming connections.
- **CMAF / fMP4:** fragmented MP4 segments usable by both HLS and DASH.
- **CRDT:** a data type that merges changes from many devices without conflicts.
- **Dolby MAT:** a container Apple TV and others use to carry Atmos over HDMI as PCM-like data.
- **Dolby Vision profiles:** 5 (single layer, no fallback), 7 (dual layer, Blu-ray), 8.x (single layer with HDR10/HLG/SDR base), 10 (AV1).
- **EDR:** Apple's extended dynamic range pipeline on Macs and iPads.
- **FEL / MEL:** full / minimal enhancement layer in Dolby Vision profile 7.
- **HDR10 / HLG / HDR10+:** HDR formats; HDR10+ adds scene metadata (Samsung-led).
- **HLC:** hybrid logical clock; ordering events across devices with drifting clocks.
- **libplacebo:** the GPU rendering library behind mpv's `gpu-next`.
- **LGPL vs GPL:** both are copyleft; LGPL allows proprietary apps to use the library if it can be replaced; GPL extends to the whole linked program.
- **MSE / EME:** browser APIs to feed video segments / handle DRM.
- **OIDC:** OpenID Connect; sign-in via an identity provider.
- **Passkey:** phishing-resistant sign-in using device biometrics (WebAuthn).
- **Tunneling (Android):** decoded video goes straight to display hardware, giving tight A/V sync.
- **UniFFI:** Mozilla tool that generates Swift/Kotlin/Python bindings for Rust code.
- **WASM:** WebAssembly; portable sandboxed code for plugins and web reuse.

---

## Sources

Engines and formats
- mpv 0.41 / gpu-next default: [AlternativeTo](https://alternativeto.net/news/2025/12/mpv-0-41-switches-to-gpu-next-by-default-improves-wayland-support-and-vulkan-decoding), [Linuxiac](https://linuxiac.com/mpv-0-41-media-player-switches-to-gpu-next-renderer/), [Debian RELEASE_NOTES](https://sources.debian.org/src/mpv/0.41.0-2/RELEASE_NOTES)
- libmpv render API header: [render.h](https://gemfury.com/marcdupain/deb:libmpv-dev/-/content/usr/include/mpv/render.h); Vulkan render API patch in fork: [mpv_kit_video](https://pub.dev/packages/mpv_kit_video)
- FFmpeg 8.0/8.1: [Linuxiac 8.1](https://linuxiac.com/?p=209090), [AlternativeTo 8.1](https://alternativeto.net/news/2026/3/ffmpeg-8-1-adds-new-codec-support-vulkan-improvements-exif-metadata-parsing-and-more), [Linuxiac 8.0](https://linuxiac.com/ffmpeg-8-0-arrives-with-whisper-filter-vulkan-encoders)
- Media3 1.10: [Android Developers Blog](https://android-developers.googleblog.com/2026/03/media3-110-is-out.html?hl=zh_TW); Fire OS port: [amzn/media3-external-port](https://github.com/amzn/media3-external-port)
- Android frame rate: [developer.android.com](https://developer.android.com/media/optimize/performance/frame-rate)
- Apple HLS spec: [developer.apple.com](https://developer.apple.com/documentation/http-live-streaming/hls-authoring-specification-for-apple-devices.md); AVDisplayCriteria gap: [VLCKit issue](https://code.videolan.org/videolan/VLCKit/issues/119); DV 8.1 fallback reports: [Firecore](https://community.firecore.com/t/dolby-vision-8-1-file-only-playing-in-hdr10/50841.md); tvOS client DV notes: [NuvioTVOS](https://newreleases.io/project/github/bobsupra/NuvioTVOS/release/tvos-beta-3.1)
- MPVKit: [github.com/mpvkit/MPVKit](https://github.com/mpvkit/MPVKit)
- Swiftfin players: [Swiftfin v74](https://newreleases.io/project/github/jellyfin/Swiftfin/release/v74)
- DV profile 7 FEL on PC: [LibreELEC forum](https://forum.libreelec.tv/thread/30362-x86-64-dolby-vision-w-fel-full-3d-for-pc-intel-amd-nvidia/?pageNo=2); CoreELEC: [discourse](https://discourse.coreelec.org/t/soc-s5-s928x/26408/909)
- Dolby Vision 2: [Engadget](https://www.engadget.com/home/home-theater/dolby-vision-2-is-coming-this-year-heres-what-you-need-to-know-140000034.html), [What Hi-Fi](https://www.whathifi.com/tv-home-cinema/televisions/dolby-vision-2-is-finally-getting-some-traction-with-tv-makers-but-wheres-the-content), [TechRadar](https://www.techradar.com/tech-events/we-now-know-the-first-tv-brands-that-will-support-dolby-vision-2-and-one-has-been-very-prolific-at-ces-2026)
- Browser HEVC/HDR: [technode](https://technode.com/2022/10/26/new-chrome-version-features-hevc-video-codec-partly-developed-by-bytedance/), [Streaming Learning Center](https://streaminglearningcenter.com/?p=17448), [Chromium HEVC notes](https://fr.github.com/StaZhu/enable-chromium-hevc-hardware-decoding), [Vimeo HDR help](https://help.vimeo.com/hc/en-us/articles/12425790453521-Watching-HDR-and-Dolby-Vision-Videos)
- Tizen player options: [Dolby OptiView](https://optiview.dolby.com/resources/blog/playback/how-to-build-a-tizen-tv-streaming-app-choosing-the-right-video-player), [video_player_avplay](https://pub.dev/documentation/video_player_avplay/latest/)
- Roku local DV test: [AnandTech](https://at-web1.www.anandtech.com/show/12171/a-budget-home-theater-pc-setup-4k-hdr-uhd-bluray-and-more/8)

UI frameworks
- Tauri releases: [v2.tauri.app/release/tauri](https://v2.tauri.app/release/tauri/); mpv plugin: [tauri-plugin-libmpv](https://classic.yarnpkg.com/en/package/tauri-plugin-libmpv-api), [depscope](https://depscope.dev/pkg/npm/tauri-plugin-libmpv-api); discussion: [tauri-apps #6343](https://github.com/orgs/tauri-apps/discussions/6343)
- Compose Multiplatform: [Kotlin platform stability](https://kotlinlang.org/docs/multiplatform/supported-platforms.html), [JetBrains 1.9](https://blog.jetbrains.com/kotlin/2025/09/compose-multiplatform-1-9-0-compose-for-web-beta/), [What's new 1.11](https://kotlinlang.org/docs/multiplatform/whats-new-compose-111.html)
- Compose for TV: [androidx tv releases](https://developer.android.com/jetpack/androidx/releases/tv?hl=de)
- Flutter on TVs: [LG webOS](https://webostv.developer.lge.com/news/flutter-for-webos-tv-is-now-available-for-developers), [Samsung Tizen](https://developer.samsung.com/smarttv/develop/native/flutter.html); media_kit health: [depscope](https://depscope.dev/pkg/pub/media_kit), [media_kit_tv](https://mcp.depscope.dev/pkg/pub/media_kit_tv)
- React Native: [react-native-tvos](https://github.com/react-native-tvos/react-native-tvos/), [Microsoft RN devblog 2026](https://devblogs.microsoft.com/react-native/2026/), [dev.to RN 2026](https://dev.to/astraedus/5-new-react-native-2026-features-and-2-im-still-waiting-for-2j0o)
- Amazon Vega OS: [Amazon RN for Vega](https://developer.amazon.com/docs/vega/0.24/vega-rn-overview), [Amazon 2025 review](https://developer.amazon.com/apps-and-games/blogs/2025/12/2025-year-in-review), [It's FOSS](https://itsfoss.com/news/amazon-vega-os/)
- Qt 6.11: [Qt mailing list](https://lists.qt-project.org/pipermail/development/2026-May/047122.html); Jellyfin Desktop: [Linuxiac](https://linuxiac.com/jellyfin-marks-7-years-with-major-desktop-app-changes/), [Flathub](https://flathub.org/de/apps/org.jellyfin.JellyfinDesktop)
- Slint licence: [Espressif component registry](https://components.espressif.com/components/slint/slint/versions/1.17.0/license?language=en)
- Lightning: [renderer](https://github.com/lightning-js/renderer), [Blits](https://github.com/lightning-js/blits), [Solid](https://github.com/lightning-js/solid/releases)
- Xbox WebView2: [Edge blog](https://blogs.windows.com/msedgedev/2023/11/01/webview2-for-xbox-announcement/), [WebView2Feedback #4149](https://github.com/MicrosoftEdge/WebView2Feedback/discussions/4149), [Generación Xbox](https://en.generacionxbox.com/microsoft-confirms-an-important-change-in-xbox-uwp-apps-are-no-longer-accepted-in-the-store/)
- Plex desktop history: [Plex forum](https://forums.plex.tv/t/are-the-desktop-apps-dead/935518/25)

Core, server and networking
- UniFFI: [changelog](https://github.com/mozilla/uniffi-rs/blob/main/CHANGELOG.md), [0.32 notes via PR](https://github.com/SnapXL/SnapXRust/pull/13)
- Jellyfin 10.11 EF Core: [State of the Fin](https://jellyfin.org/posts/state-of-the-fin-2026-01-06), [jellywatch lessons](https://jellywatch.app/blog/jellyfin-10-11-ef-core-migration-chaos-lessons-learned-2026), [jellywatch roadmap](https://jellywatch.app/blog/jellyfin-version-12-0-versioning-change-roadmap-2026)
- Rust media servers: [Dim vs Jellyfin](https://selfhosting.sh/compare/dim-vs-jellyfin/)
- Extism: [docs.rs extism](https://docs.rs/crate/extism), [extism-pdk](https://docs.rs/crate/extism-pdk/latest)
- iroh 1.0: [iroh blog](https://iroh.computer/blog/v1), [docs.rs](https://docs.rs/crate/iroh/1.0.0)
- Remote access patterns: [Zima Jellyfin guide](https://shop.zimaspace.com/blogs/zima-campaign-hub/jellyfin-remote-streaming-guide)

Licensing and metadata
- TMDB: [FAQ](https://developer.themoviedb.org/docs/faq), [ToS tracker](https://tostracker.app/document/themoviedb), [api.market pricing (unverified)](https://api.market/blog/sleeyax/entertainment/best-movie-apis)
- TheTVDB: [v4 API](https://github.com/thetvdb/v4-api)
- HEVC pools: [Access Advance rate deferral](https://www.businesswire.com/news/home/20260126799824/en/Access-Advance-Extends-HEVC-Advance-Rate-Increase-Deadline), [HEVC Advance overview PDF](https://accessadvance.com/wp-content/uploads/2025/07/HEVC-Advance-Program-Overview-July-2026.pdf), [AV1/AV2 pool exploration](https://secure.businesswire.com/news/home/20260825292774/en/Access-Advance-Launches-Exploration-Phase-for-an-AV1AV2-Device-and-Software-Patent-Pool-Invites-Participation-of-Potential-Licensors)
- Plex audio reports: [Plex forum TrueHD](https://forums.plex.tv/t/can-t-direct-play-truehd-audio/723695)
