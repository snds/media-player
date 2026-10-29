# Standalone players: decompile pass (VLC, mpv, IINA, MPC-HC/BE, Just Player, Kodi Android)

Static reading only. Nothing was run. Evidence paths are relative to `_teardown-cache/`.
"Shipped build" = what is inside the downloaded app. "Source" = upstream repo under `src/`.
The mpv source tree is master from October 2026, a little newer than the 0.41.0 release; where that matters it is called out.

## Short answer

These players beat the server-ecosystem clients for one reason: each one **owns the whole video path, from decoder to the swapchain or layer that reaches the display**, and tells the OS the colour space of what it shows (HDR metadata on the swapchain, a PQ colour space on the macOS layer, a display-mode change on Android before the first frame).
The wrappers we studied earlier lose this because they embed mpv through its "render API" (mpv drawing into a texture the host app owns). We found that this API **always uses mpv's older `gpu` renderer, never the newer libplacebo-based `gpu-next`**, even on current master.
Every official build in this group is **GPL**. That covers the mpv macOS and Windows builds, IINA, VLC, Kodi and LAV Filters inside MPC-HC. Just Player is the one exception: its build recipe has no GPL flag, so we infer it is LGPL. So there is nothing we can lift and ship under decision A8. We must build our own LGPL libmpv and FFmpeg.
The biggest plan risk: an LGPL mpv build **removes all X11 support**, and mpv cannot attach to someone else's window on Wayland. So the Linux plan of "mpv in a child window under the web view" (`DSK-022`) cannot work as written.
On the good side, mpv 0.41 added a D3D11 "composition" output for WinUI-style hosts. That gives Windows a second way to put HDR video under a web UI. IINA also proves that HDR (EDR, Apple's extended dynamic range) works on macOS through mpv's OpenGL embedding path.

---

## mpv 0.41.0 (macOS arm64, Windows x64)

### 1. Architecture map
- C core (demux, decode, filters, audio out, video out) with a Swift layer for macOS windowing (`src/mpv-player_mpv/video/out/mac/*.swift`, `mac_common.swift`, `cocoa_cb_common.swift`).
- Video outputs live in `video/out/`. 0.41 makes **`gpu-next` the default video output (VO)** and prefers Vulkan hardware decoding (`RELEASE_NOTES` top lines).
- GPU contexts are tried in a fixed order (`video/out/gpu/context.c`, `contexts[]`): D3D11 first on Windows, then Vulkan (Windows, Wayland, Xlib, mac), then Android, then the OpenGL ones.
- The shipped macOS app is a launcher, not libmpv: `decomp/desktop/mpv-0.41.0/mpv-v0.41.0-macos-15-arm/mpv.tar.gz` holds `mpv.app` with one executable and **96 dylibs** in `Contents/MacOS/lib/`, plus `libMoltenVK.dylib` (Vulkan on Metal) and its ICD file (the loader manifest). Bundle is 99 MB unpacked.
- The Windows build is one **57 MB static `mpv.exe`** + `vulkan-1.dll` + a 229 MB `mpv.pdb` debug file (`decomp/desktop/mpv-0.41.0/mpv-v0.41.0-x86_64-pc-windows-msvc/`).

### 2. Playback pipeline (what each OS build actually enables)
- **macOS build** (embedded meson line): `-Dvulkan=enabled -Dmacos-cocoa-cb=enabled -Dgl-cocoa=enabled -Dvideotoolbox-gl/-pl=enabled -Dswift-build`. Its enabled-feature list includes `gpl`, `libplacebo`, `vulkan`, `videotoolbox-pl`, `rubberband`, `javascript`, `luajit`, `macos-cocoa-cb`. There is no native Metal renderer: `gpu-next` on macOS runs **Vulkan through MoltenVK** on a `CAMetalLayer` (`video/out/vulkan/context_mac.m`, description "mac/Vulkan (via Metal)").
- macOS HDR/EDR on the standalone app comes two ways. The OpenGL `cocoa-cb` path sets the layer to `itur_2100_PQ`/`HLG` and turns EDR on (`cocoa_cb_common.swift`). The Vulkan path relies on MoltenVK mapping the swapchain colour space to the layer (inferred); `mac/metal_layer.swift` watches `edrMetadata` and `wantsExtendedDynamicRangeContent` for this.
- **Windows build**: `-Dgpl=true -Dffmpeg:gpl=enabled -Dd3d11=enabled -Dvulkan=enabled -Dlibplacebo:d3d11=enabled -Dwin32-smtc=enabled -Drubberband=disabled`. Hardware decoders present: `d3d11va`, `d3d11va-copy`, `dxva2`, `nvdec`, Vulkan. Output contexts: `d3d11`, `winvk`, `angle`.
- HDR passthrough on Windows is `--target-colorspace-hint`, now `auto` by default. It sets HDR metadata on the swapchain for Wayland, D3D11 and `winvk` only (`DOCS/man/options.rst` ~7406). There is also `--target-colorspace-hint-mode=source` for classic passthrough.
- **New in 0.41: `--d3d11-output-mode=composition`** (`video/out/d3d11/context.c`; `gpu/d3d11_helpers.c` calls `CreateSwapChainForComposition`). mpv makes a swapchain with no window. The host reads its address from the `display-swapchain` property. The docs name WinUI hosts as the target user.
- **Embedding (`--wid`) is implemented only in `w32_common.c`, `x11_common.c`, `android_common.c` and `vo_mediacodec_embed.c`.** No macOS or Wayland VO reads `WinID`, so on those two you cannot hand mpv a foreign window.
- **libmpv render API**: `include/mpv/render.h` lists OpenGL, Direct3D 11 and software. The D3D11 header (`render_d3d11.h`, `video/out/d3d11/libmpv_d3d11.c`) is in master but **not in the 0.41.0 exe** (no `libmpv_d3d11` paths in its strings), so it is post-0.41.
- **The render API runs the old renderer.** `video/out/vo_libmpv.c` registers only `render_backend_gpu` and `render_backend_sw`. `gpu/libmpv_gpu.c` builds a `gl_video` renderer (the classic `vo_gpu` code), not libplacebo's `gpu-next`. So **every libmpv embedder (IINA, Plex Desktop, Jellyfin Media Player) gets `vo_gpu`-class scaling and tone mapping**, whatever the host does.

### 3. Server/API surface
- Not applicable (standalone). Control surfaces: JSON IPC, Lua/JS scripts, libmpv client API.

### 4. Data & sync
- None beyond `watch_later` resume files (not examined further).

### 5. Monetisation & gating
- None. No telemetry. macOS bundled `mpv.conf` only sets pseudo-GUI mode and a log file path.

### 6. Third-party libraries and licences (shipped)
- **macOS: FFmpeg 8.0.1 from Homebrew** (`--prefix=/opt/homebrew/Cellar/ffmpeg/8.0.1 ... --enable-version3 --enable-gpl`). `libavutil` reports **"GPL version 3 or later"**. libplacebo 351, libass 9, dav1d 7, lcms2, zimg, luajit, mujs, rubberband 3 (GPL), Tesseract, x264, x265, SVT-AV1, rav1e, aom, X11/xcb libraries, gnutls, zmq and more. Most of these come from the Homebrew FFmpeg formula, not from mpv's needs.
- **Windows: static GPL build**; `libavcodec/avformat/avfilter/swresample license: GPL version 2 or later`.
- What an LGPL mpv build drops (`src/mpv-player_mpv/Copyright`, `meson.build` `require(get_option('gpl'))`): **all X11 video output and X11 window handling (`x11_common.*`)**, VDPAU, `vo_vaapi`, OSS, JACK, DVD nav, CD audio, DVB, caca and the legacy `vo_direct3d`. Win32 (`w32_common`), D3D11, Vulkan, Wayland, Android and macOS code stays. The Copyright file says LGPL mode is meant for libmpv, and that linked libraries (for example a GPL FFmpeg) still decide the final licence.
- Also GPL (by library licence, not by mpv's flag): librubberband (GPLv2 or commercial). An LGPL build must use mpv's built-in `scaletempo2` instead (inferred from the library's licence).

### 7. Quality signals
- Clean module boundaries; options doc is the spec. The macOS binary still links `OpenGL.framework`, `Carbon` and `AGL`-era APIs for `cocoa-cb`.
- The release mac bundle is Homebrew-shaped: encoders, OCR and X11 libraries a player never needs.

### 8. Flaws to avoid / ideas to borrow
- Avoid: shipping a distro-style FFmpeg (96 dylibs, GPLv3) inside an app (`mpv.app/Contents/MacOS/lib/`).
- Borrow: `target-colorspace-hint=auto` + `hint-mode` as the model for "say what you output". Borrow the D3D11 composition swapchain as a way to layer video under UI.
- Borrow: fixed context priority with clean fallback (`gpu/context.c`).

---

## IINA 1.5.0 (macOS)

### 1. Architecture map
- Swift + AppKit, about 63,000 lines (`src/iina_iina/iina/*.swift`). Biggest files: `PlayerCore.swift` 3,248 lines, `MainWindowController.swift` 3,228, `MPVController.swift` 1,853.
- One `PlayerCore` per window. `MPVController` wraps the libmpv client API on its own serial dispatch queue (`com.colliderli.iina.controller`), using `mpv_set_wakeup_callback` and `mpv_observe_property` for events.
- Helpers: `iina-cli`, `iina-plugin` (plugin packager), a bundled `youtube-dl`, `OpenInIINA.appex` (browser extension), `Sparkle.framework` for updates.
- Uses Apple's **private `PIP.framework`** (`VideoPIPViewController: PIPViewController`) and a private CoreDisplay call for display brightness. Both are App Store blockers if copied.

### 2. Playback pipeline
- Bundled `libmpv.2.dylib` = **mpv v0.41.0**, built with **`-Dvulkan=disabled -Dmacos-cocoa-cb=disabled -Dgl=enabled`**, features include `gpl`, `videotoolbox-gl`, `libplacebo` (`decomp/desktop/iina-1.5.0/.../IINA.app/Contents/Frameworks/libmpv.2.dylib` strings). So IINA is OpenGL-only by build choice.
- Render path: `ViewLayer: CAOpenGLLayer` (`ViewLayer.swift`) calls `mpv_render_context_render` into an OpenGL framebuffer. It renders on a dedicated `mpvgl` queue, uses a 64-bit float pixel format (`kCGLPFAColorFloat`, `RGBA16Float` contents) and toggles `isAsynchronous` to avoid judder. A `CVDisplayLink` drives frame timing (`VideoView.swift`).
- **HDR works through OpenGL.** For PQ/HLG video on an EDR-capable screen, `VideoView.requestEdrMode()` does four things. It sets the layer's colour space to `itur_2100_PQ` (or `displayP3_PQ`) and turns on `wantsExtendedDynamicRangeContent`. It clears the ICC profile. It sets mpv `target-prim` to the source primaries and `target-trc=pq`, so HLG is converted to PQ. Tone mapping options (`target-peak`, `tone-mapping`) are user settings. The display's peak nits come from the private `CoreDisplay_DisplayCreateInfoDictionary` (`NonReferencePeakHDRLuminance` key).
- This corrects our earlier teardown (`research/teardown/desktop-web-server.md` §2.13), which said OpenGL limits IINA's HDR. The real limit is the **older renderer** (see the mpv section), not the absence of EDR.
- No refresh-rate switching on macOS (none found; macOS has no general API apps can use for this besides private ones).

### 3–4. API, data & sync
- Local history (`HistoryController`, `PlaybackHistory`), thumbnail cache, online subtitle clients (`OpenSubClient`, `AssrtSubtitle`, `ShooterSubtitle`).

### 5. Monetisation
- None. No analytics SDKs found (grep for Sentry/Firebase/AppCenter is empty). Updates via Sparkle with a bundled DSA public key (`dsa_pub.pem`, a public key, not a secret).

### 6. Libraries and licences
- IINA is GPLv3. Its FFmpeg (libavcodec 63, i.e. FFmpeg 8.x) is built `--enable-gpl --enable-shared --disable-programs`, with `libavutil` reporting GPLv2+. Ships librubberband (GPL), libbs2b, SVT-AV1 encoder, libarchive, libbluray, dav1d, libplacebo 360. 201 MB universal bundle.

### 7. Quality signals
- Two very large controller classes; good inline docs on threading subtleties (e.g. the long comment on property observation in `MPVController.swift`).

### 8. Flaws to avoid / ideas to borrow
- Avoid: private frameworks (`PIP.framework`, CoreDisplay) for features users notice. They break across OS releases and block the App Store.
- Borrow: **the EDR switch-on-demand pattern**. Detect PQ/HLG from mpv `video-params`. Switch the layer colour space and EDR only for HDR content. Fall back to the screen's ICC profile for SDR (`VideoView.refreshEdrMode`).
- Borrow: **plugin system with a permission manifest**. JavaScriptCore plugins declare `network-request`, `file-system`, `video-overlay`, `show-osd`, `show-alert`; the first two are flagged dangerous and need user consent (`JavascriptPlugin.swift`). Overlays are `WKWebView`s (`PluginOverlayView.swift`).

---

## VLC 3.0.24 (macOS arm64)

### 1. Architecture map
- `libvlccore` + `libvlc` + **335 plug-in dylibs** in `decomp/desktop/vlc-3.0.24/.../VLC.app/Contents/MacOS/plugins/`. Cocoa UI (`libmacosx_plugin`).
- Frameworks: `Sparkle`, `Breakpad` (crash upload to a VideoLAN crash server, per the configure line), and **`Growl`**, a notification framework that has been dead for years.
- Configure line (in `libvlccore`): `--enable-merge-ffmpeg` (FFmpeg statically merged into `libavcodec_plugin`), `--with-macosx-version-min=10.7`, `--enable-growl`, `--enable-breakpad`.

### 2. Playback pipeline
- Decoders: `libavcodec_plugin` (FFmpeg **Lavc 62.28 / Lavf 62.12**, i.e. FFmpeg 8-class, even on the 3.0 branch), `libvideotoolbox_plugin` (hardware H.264/HEVC), `libdav1d_plugin`, `libaom_plugin`.
- Video out: OpenGL only (`libvout_macosx_plugin`, `libcaopengllayer_plugin`, `libglconv_cvpx_plugin` for zero-copy VideoToolbox frames). `libvout_macosx` calls `setWantsExtendedDynamicRangeOpenGLSurface:` and carries libplacebo-style tone-mapping options (`tone-mapping`, `tone-mapping-desat`, `tone-mapping-warn`).
- Audio: `libauhal_plugin` (Core Audio), `libspdif_plugin`/`libtospdif_plugin` for passthrough.
- VLC 4 (source, `src/videolan_vlc/modules/video_output/apple/VLCSampleBufferDisplay.m`) switches Apple output to **`AVSampleBufferDisplayLayer`**. It tags each pixel buffer with colour primaries and transfer function, adds Picture-in-Picture (`VLCPictureInPictureController.m`), and adds a **libplacebo VO** (`video_output/libplacebo/`) with OpenGL and Vulkan instances. That is the same shape as our planned Apple `NativePipelineEngine`.
- Windows (source): D3D11 output with HDR10 metadata set through `IDXGISwapChain4` (`video_output/win32/dxgi_swapchain.cpp`) and its own tone mapper (`d3d11_tonemap.cpp`). NEWS mentions an NVIDIA TrueHDR option and per-source HDR switching.

### 5. Monetisation / telemetry
- None paid. Breakpad crash reports go to VideoLAN.

### 6. Libraries and licences
- The app is GPLv2. `libvlc`/`libvlccore` are LGPL, but this build includes GPL modules (`libx264_plugin`, `libx26410b_plugin`, `libx265_plugin`, `libpostproc_plugin`, `libdvdnav_plugin`, `libfaad_plugin`). An LGPL libvlc needs a hand-picked module set (inferred from module licences).
- Master contrib FFmpeg rules (`src/videolan_vlc/contrib/src/ffmpeg/rules.mak`) pin FFmpeg 9.0 with no `--enable-gpl` flag. The FFmpeg part can be LGPL; GPL comes from the other modules.

### 7. Quality signals / debt
- Release gap: 3.0 since 2018, 4.0 still `4.0.0-dev` in `NEWS`. Dead Growl framework still shipped. macOS 10.7 deployment target.

### 8. Flaws / ideas
- Avoid: a decade-long "rewrite UI and core together" cycle (VLC 4).
- Borrow: per-OS output modules behind one interface, and a VLC 4-style Apple output that tags `CVPixelBuffer` colour attachments so Apple's compositor does HDR for you.

---

## VLC for Android 3.7.2

Note: apktool failed on resources (`decomp/android/vlc-android-3.7.2/apktool.log`), so the native libraries were listed straight from the APK (`vlc-android/3.7.2/org.videolan.vlc_13070208.apk`). The APK we have is the **x86_64 split only**, so ARM sizes were not measured.

### 1. Architecture map
- Kotlin, Android Views + data binding, Leanback for TV, no Jetpack Compose (jadx `androidx/` list has `leanback`, `databinding`, `car`, `room`, `paging`; no `compose`). Not obfuscated.
- Gradle modules (`src/videolan_vlc-android/settings.gradle`): `libvlcjni:libvlc`, `medialibrary`, `application:{app, vlc-android, television, mediadb, moviepedia, remote-access-server, remote-access-client, donations, live-plot-graph, resources, tools}`.
- `build.gradle` switches between VLC 3 (`libvlcVersion 3.7.7`, NDK 21) and VLC 4 (`4.0.0-eap29`, NDK 28) with a `forceVlc4` property.
- Biggest classes: `VideoPlayerActivity.kt` 2,686 lines, `PlaybackService.kt` 2,131, `PlaylistManager.kt` 1,359.
- Native: `libvlc.so` 54 MB (all modules static), `libmla.so` 5 MB (C++ media library), `libvlcjni.so`. minSdk **17**, targetSdk 36.
- Remote access server uses Ktor + Netty (jadx `io/ktor`, `io/netty`) and serves a bundled Vue web app (`assets/dist/`).

### 2. Playback pipeline
- `libvlc.so` reports `3.0.24-35-gfb1b3c819b` and **FFmpeg Lavc 62.28**. Configure line: `--enable-avcodec --enable-opensles --enable-lua --disable-vlm ...`.
- Hardware decode: `modules/codec/omxil/mediacodec.c` with both JNI and NDK back-ends (`mediacodec_jni.c`, `mediacodec_ndk.c`).
- Video out: `android_display` (MediaCodec renders straight to the `SurfaceView`, which lets HDR reach the display; inferred) or `gles2` (OpenGL ES with libplacebo tone mapping: `pl_shader_tone_map` strings). The user preference maps to `--vout=gles2,none` or `--vout=android_display,none` (`resources/.../VLCOptions.kt`). "Decoding only" acceleration adds `:no-mediacodec-dr` (no direct rendering).
- Dolby Vision: RPU/config parsing strings present ("Dolby Vision RPU Data", `dvhe`); actual DV output depends on the device's MediaCodec (inferred).
- Audio: AAudio default, AudioTrack or OpenSL ES options. "Digital audio output" (passthrough) toggle `KEY_AUDIO_DIGITAL_OUTPUT`. `ENCODING_IEC61937` strings in `audiotrack.c`.
- **Refresh rate** (`vlc-android/.../util/FrameRateManager.kt`): Android 12+ uses `Surface.setFrameRate` with "only if seamless" for videos under 5 minutes, and a full switch otherwise. Android 11 uses `setFrameRate`. Android 6–10 picks a `preferredDisplayModeId`.

### 3–4. API, data & sync
- Local media library (`libmla.so` + `mediadb` Room DB), Moviepedia metadata module, Chromecast renderer with an audio-passthrough option.

### 5. Monetisation
- Optional `donations` module (in-app purchase for tips). No ads/analytics found in package list.

### 6. Libraries and licences
- `libvlc.so` includes `modules/codec/x264.c` (GPL encoder for stream output), so this shipped engine is GPL as built.

### 8. Flaws / ideas
- Avoid: two video outputs with different HDR behaviour picked by a user setting the user doesn't understand.
- Borrow: **seamless-only switching for short clips** (`FrameRateManager.setFrameRateS`). It stops a 2-second HDMI blackout for a 30-second trailer.

---

## MPC-HC 2.8.4 and MPC-BE 1.9.2 (Windows)

### 1. Architecture map
- Win32/MFC, DirectShow (Microsoft's filter-graph media framework). The graph builder `FGManager.cpp` picks a source splitter, decoders and a video renderer.
- God classes: **MPC-HC `src/mpc-hc/MainFrm.cpp` 25,654 lines**; MPC-BE `src/apps/mplayerc/MainFrm.cpp` 21,240 lines.
- **MPC-HC ships separate filters** (`decomp/desktop/mpc-hc-2.8.4/MPC-HC.2.8.4.x64/`): `LAVFilters64/` (LAV Video/Audio/Splitter **0.83.0.5-git**, FFmpeg as `avcodec-lav-63.dll` etc., `IntelQuickSyncDecoder.dll`, `libbluray.dll`), `MPCVR/MpcVideoRenderer64.ax` (**MPC Video Renderer 0.10.10.2618**), `MediaInfo.dll` 26.10, `CrashReporter/` (CrashRpt).
- **MPC-BE builds its decoders in**: `src/filters/transform/MPCVideoDec`, `MpaDecFilter`, with `ExtLib/` holding ffmpeg, dav1d, **vvdec** (H.266/VVC), uavs3d, **fdk-aac**, lcms2, soxr, mfx_dispatch, nv-codec-headers. One 33.7 MB `mpc-be64.exe`; MPC VR is not bundled.

### 2. Playback pipeline
- Renderer choice is a user setting (`AppSettings.h` `VIDRNDT_DS_*`): VMR7/9, EVR, EVR-CP, Sync, madVR, MPC VR, null. This is the "pluggable renderer" idea.
- **MPC VR** (strings in `MpcVideoRenderer64.ax`): D3D11 with a DXVA2/D3D11 video processor; options `HdrPassthrough`, `HdrToggleDisplay` (turn Windows HDR on for HDR video), `HdrPreferDoVi` ("prefer Dolby Vision over PQ and HLG"), per-frame peak measurement, local tone mapping, `RTX Video HDR`. Its embedded HLSL includes Dolby Vision trim handling (`DolbyVisionTrims`, an `L2Enabled` flag). So it **processes the DV metadata layer on a PC itself**, which mpv/libplacebo also do.
- MPC-BE reads Windows advanced-colour (HDR) state via `DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO` (`filters/renderer/VideoRenderers/Utils.cpp`).
- **Refresh-rate switching** (MPC-HC `CMainFrame::SetDispMode`): a table of frame-rate ranges, each mapped to a display mode **and an audio delay**, applied with the legacy `ChangeDisplaySettingsExW`.
- Hardware decode: LAV/MPC-BE support D3D11 (native and copy-back), DXVA2, NVDEC, QuickSync (MPC-BE `Changelog.txt`).

### 5. Monetisation
- None. CrashRpt sends crash dumps (MPC-HC).

### 6. Libraries and licences
- Both apps GPLv3. LAV's `libavcodec` reports "GPL version 3 or later". MPC-BE links **fdk-aac** into a GPL exe; fdk-aac's licence is generally considered GPL-incompatible (a licensing hazard, not ours to copy).

### 8. Flaws / ideas
- Avoid: DirectShow (legacy), MFC god classes, and `ChangeDisplaySettingsEx` for mode switches (it does not know about HDR state; `SetDisplayConfig` is the modern API, inferred).
- Borrow: **per-refresh-rate audio delay** (some TVs/receivers add different latency per mode); **"switch Windows HDR on for HDR, restore after"** (`HdrToggleDisplay`), which matches `DSK-025`; renderer stats overlay ("HDR measured: frame peak ... nits").

---

## Just Player 0.219 (Android)

### 1. Architecture map
- Plain Java, Android Views + Material, ~5,000 lines in `src/moneytoo_Player/app/src/main/java/com/brouken/player/` (`PlayerActivity.java` 2,322 lines does almost everything). R8-obfuscated release (`decomp/android/just-player-0.219/jadx/sources/defpackage/`).
- minSdk 24, targetSdk 36, plus a "legacy" flavour targeting SDK 29 for file access.

### 2. Playback pipeline
- **Media3 1.12.0-alpha01** (`AndroidXMedia3/1.12.0-alpha01` in jadx). Gradle **excludes the stock `media3-exoplayer`** and uses AARs in `app/libs/`: a custom `lib-exoplayer-release.aar`, `lib-ui`, and decoders `lib-decoder-ffmpeg`, `-av1` (dav1d), `-iamf`, `-mpegh`.
- Why custom: the app calls `MediaCodecUtil.setMapDV7ToHevc(...)` (`PlayerActivity.java`), which is not in public Media3 (inferred). That plays **Dolby Vision profile 7 (UHD Blu-ray) as its HDR10 HEVC base layer**.
- FFmpeg extension: **audio only** (`app/libs/README.md`: vorbis, opus, flac, alac, mp3, aac, ac3, eac3, dca, mlp, truehd). FFmpeg is Lavc 60.3 (6.0). Native libs are tiny: `libffmpegJNI.so` 1.7 MB, `libdav1dJNI.so` 1.2 MB, `libiamfJNI.so` 6.3 MB, `libmpeghJNI.so` 1.0 MB per ABI.
- "Decoder priority" = `DefaultRenderersFactory.setExtensionRendererMode` (device decoders first or app decoders first).
- **Tunneling** opt-in via `DefaultTrackSelector...setTunnelingEnabled(true)`. Passthrough is Media3's built-in audio capability check (no custom code).
- TS extractor tweaks: HDMV DTS streams on, a larger timestamp search window.
- **Frame-rate matching** (`Utils.switchFrameRate/handleFrameRate/getFrameRate`). It measures frame rate with `MediaExtractor` by averaging sample timestamps, then snaps to 23.976/24/25/29.97/30/50/59.94. On Android 6–10 it picks a `preferredDisplayModeId` whose refresh rate is an exact multiple. On Android 11+ it leaves the job to Media3's `Surface.setFrameRate`.

### 5. Monetisation
- None; no analytics (no Firebase/Crashlytics/Sentry in jadx).

### 6. Licences
- App: MIT-style per repo `LICENSE`. FFmpeg build recipe (Media3 standard) has no `--enable-gpl`, so it is LGPL (inferred; the licence string is stripped from the `.so`).

### 8. Flaws / ideas
- Avoid: a one-activity god class; a patched Media3 fork you must rebase on every release.
- Borrow: **the whole configuration** (tunneling, extension renderer priority, DV7→HEVC mapping, measured frame rate snapped to standard rates). It is the clearest proof that a thin, well-tuned Media3 setup is enough on Android TV.

---

## Kodi 21.3 Android (arm64)

(The Kodi desktop dmg could not be downloaded; skipped.)

### 1. Architecture map
- **Java shim plus one native library.** Java is ~3,100 lines (`decomp/android/kodi-android-21.3/jadx/sources/org/xbmc/kodi/`). `Main extends NativeActivity` and implements `Choreographer.FrameCallback`. It loads `libkodi` and forwards frames, intents and activity results to native code. `XBMCVideoView extends SurfaceView` forwards surface events to native. `Splash` runs a state machine that **unpacks APK assets from the zip on first launch**.
- Native: `libkodi.so` **79 MB**, `libdvdnav`, `libshairplay` (AirPlay receiver), `peripheral.joystick`, and ~40 PyCryptodome/Pillow `.so` files for Python add-ons. minSdk 21, targetSdk 34.
- The whole UI is Kodi's own GLES GUI engine; no Android UI toolkit.

### 2. Playback pipeline
- Decoder: `DVDVideoCodecAndroidMediaCodec.cpp`. Renderer: `RendererMediaCodecSurface.cpp` releases MediaCodec buffers to the video `SurfaceView` with a target render time from `CXBMCApp::GetNextFrameTime()`. The GUI draws on a separate GLES surface above it.
- **Dolby Vision** (`DVDVideoCodecAndroidMediaCodec.cpp` ~508–620). It detects DV from `dvhe`/`dvh1` tags or side data. It asks the device for DV decoder support (`GetDolbyVisionCapabilities`). Profiles 4 and 5 (no HDR10 base) always use the DV decoder. With the "convert" setting, **profile 7 is re-signalled as profile 8** using **libdovi** (Rust, MIT; `cmake/modules/FindLibDovi.cmake`, `utils/DolbyVisionRpu.cpp`, `BitstreamConverter.cpp`).
- HDR display capability from `Display.getHdrCapabilities()` mapped to HDR10/HLG/HDR10+/DV (`windowing/android/AndroidUtils.cpp`).
- **Passthrough** (`cores/AudioEngine/Sinks/AESinkAUDIOTRACK.cpp`): maps to `ENCODING_E_AC3`, `ENCODING_DTS_HD`, `ENCODING_DOLBY_TRUEHD`, or wraps everything in **`ENCODING_IEC61937`** when the device supports it. It sends AC-3 as E-AC-3 when only E-AC-3 passthrough is reported, and has a last-resort "PCM passthrough" fallback.
- **Refresh rate**: `CXBMCApp::SetDisplayMode` sets `preferredDisplayModeId` on the window (`platform/android/activity/XBMCApp.cpp`). `VideoSyncAndroid` uses Choreographer vsync.

### 6. Licences
- FFmpeg **6.0.1** (`--extra-version=kodi-6.0.1`, Lavc 60.3), built **`--enable-gpl`** (`tools/depends/target/ffmpeg/CMakeLists.txt`); `libavutil` reports GPLv2+. Master pins FFmpeg 9.0.2 (`FFMPEG-VERSION`). Kodi is GPLv2+.

### 8. Flaws / ideas
- Avoid: `NativeActivity` + own GUI (no accessibility, no Android input methods, odd touch behaviour); first-run asset unpacking; bundling a Python runtime.
- Borrow: **the DV decision tree** (tags → device capability → profile choice → optional P7→P8 conversion via libdovi). Borrow the **IEC61937-first passthrough** with AC-3-as-E-AC-3 and graceful fallbacks. Borrow a separate video surface under the UI surface with an explicit render timestamp.

---

## What exactly makes these play video better

1. **They signal output colour correctly.** mpv sets swapchain HDR metadata (`target-colorspace-hint`). IINA and mpv `cocoa-cb` switch the macOS layer to `itur_2100_PQ` + EDR. VLC 4 tags pixel buffers. Kodi, VLC and Just Player hand MediaCodec frames straight to a `SurfaceView`. The wrappers instead force sRGB or OpenGL composition (prior teardown §2 on Jellyfin Desktop 2.0).
2. **They switch the display before the first frame.** Kodi, VLC Android and Just Player set `preferredDisplayModeId` or `Surface.setFrameRate`. MPC-HC switches with a per-mode audio delay.
3. **They pass audio through bit-exact** (Kodi IEC61937, MPC/LAV via WASAPI, Media3 audio capabilities).
4. **They handle Dolby Vision explicitly**: convert (Kodi/libdovi), map to base layer (Just Player), or process the RPU in the renderer (MPC VR, libplacebo).
5. **They own the renderer.** mpv standalone gets `gpu-next`. Embedders get the older `gpu` renderer.

## What we can legally link vs must build ourselves

| Piece | Licence | Use under A8? |
|---|---|---|
| libmpv built `-Dgpl=false` | LGPL-2.1+ | Yes, but **no X11**, no VDPAU/`vo_vaapi`; we build it |
| FFmpeg without `--enable-gpl`/`--enable-nonfree` | LGPL-2.1+ | Yes; we build it (no official binary here qualifies) |
| libplacebo, libass, dav1d, lcms2, zimg, harfbuzz/freetype/fribidi, libbluray, uchardet | LGPL / ISC / BSD / MIT / MPL | Yes |
| librubberband | GPL (or commercial) | No; use `scaletempo2` |
| libdovi (DV RPU conversion) | MIT | Yes; good for Android P7→P8 and desktop |
| Media3 + its FFmpeg audio extension | Apache-2.0 + LGPL FFmpeg | Yes (Just Player model) |
| libvlc | LGPL core; many modules GPL | Only with a hand-picked module set; not needed |
| x264/x265, libpostproc, fdk-aac, LAV Filters, MPC VR, Kodi | GPL / non-free | No; reimplement ideas only |
| IINA's private `PIP.framework` / CoreDisplay calls | Apple private API | No |

## Cross-app lessons for our plans

1. **Linux embedding plan is blocked by A8.** LGPL libmpv has no X11 (`Copyright`, `x11_common.*` GPL-only), and mpv cannot attach to a foreign window on Wayland (`WinID` only read in `w32_common.c`, `x11_common.c`, `android_common.c`). That leaves three options. (a) Use the OpenGL render API into the Tauri window: older renderer, SDR only. (b) Let mpv own a separate top-level window with the UI as another window: Wayland gives no reliable stacking or positioning (inferred). (c) Ship a GPL build for Linux only, which is an A8 exception. Affects `plans/04-desktop-windows-linux.md` (§ on surfaces and mpv build), `DSK-022`, `DSK-028`, `DSK-029`, `DSK-020`. Needs a decision before `DSK-022` is scheduled.
2. **Windows: spike two surfaces, not one.** Keep `--wid` child HWND (LGPL-safe; `w32_common` is not GPL-only). Also try 0.41's `--d3d11-output-mode=composition`: put mpv's swapchain into a DirectComposition/WinUI visual tree under WebView2's composition hosting (feasibility inferred). Keep `target-colorspace-hint=auto`. Affects `DSK-001`, `DSK-021`, `plans/04` §6 tests.
3. **Never embed through the render API where we need HDR or best scaling.** It always uses the `gl_video` renderer (`vo_libmpv.c`, `libmpv_gpu.c`). The new D3D11 render API does too. Write this into `plans/04` "why we avoid the render API" with this exact evidence, and into `DSK-005`.
4. **macOS MPVEngine: plan for OpenGL render API + IINA-style EDR, not Metal.** Upstream mpv has no macOS or iOS embedding through Vulkan/Metal; only `gl-cocoa`/`ios-gl` (`meson.build`). MPVKit's Metal path would be a third-party patch (inferred; MPVKit not in our cache). IINA proves EDR via `CAOpenGLLayer` colour-space switching (`VideoView.requestEdrMode`). Affects `plans/05-apple.md` (MPVEngine row says "Metal/MoltenVK rendering"), `APL-005`, `APL-056`, `APL-104`.
5. **Apple native pipeline is validated by VLC 4.** VLC 4 moved Apple output to `AVSampleBufferDisplayLayer` with colour attachments and PiP (`VLCSampleBufferDisplay.m`). Use public `AVPictureInPictureController`, never IINA's private `PIP.framework`. Affects `APL-055`, `APL-104`.
6. **Android: copy Just Player's Media3 setup, avoid its fork.** Tunneling opt-in, extension-renderer priority, HDMV DTS in TS, audio-only FFmpeg extension (LGPL). For DV profile 7, prefer Kodi's approach: **libdovi P7→P8 conversion** in our own extractor/renderer step, over patching Media3 (`MediaCodecUtil.setMapDV7ToHevc` is a fork-only API). Affects `plans/06-android.md`, `AND-001`, `AND-055`, `AND-056`, `AND-060`.
7. **Android output service rules** (`AND-059`): Android 12+ `Surface.setFrameRate` with seamless-only for clips under ~5 minutes (VLC). Android 11 `setFrameRate`. Android ≤10 `preferredDisplayModeId` picked as an exact multiple of a measured, snapped frame rate (Just Player, Kodi). Switch before the first frame.
8. **Android passthrough** (`AND-061`): IEC61937 wrapping first, AC-3 sent as E-AC-3 when only E-AC-3 is reported, then PCM, with the path named in the stream panel (`AESinkAUDIOTRACK.cpp`). Add a per-format override (`AND-063`).
9. **Per-display-mode audio delay** (MPC-HC `SetDispMode`) belongs in our output services and settings: `DSK-027`, `AND-059`, `APL-130`.
10. **Windows HDR toggle and DV**: follow MPC VR's model of "turn Windows HDR on for HDR content, restore after" (`DSK-025`). On PCs, process DV with libplacebo and say "tone-mapped" (`DSK-026`). MPC VR shows the RPU can be applied in shaders.
11. **Licence CI must check FFmpeg's own licence string, not just package names.** Every bundle here carries `libavutil license: GPL...` or a meson `gpl` feature string that a scanner can read. Fail the build on `--enable-gpl`, `--enable-nonfree`, `gpl` in mpv's feature list, librubberband or fdk-aac. Affects `APL-021`, `AND-021`, `DSK-020`, `plans/00-program-plan.md` §Licensing.
12. **Trim the dependency set.** Homebrew-style FFmpeg drags in encoders, OCR and X11 (mpv mac: 96 dylibs; prior teardown found the same in Jellyfin Media Player). Build a decode-only FFmpeg shared by all engines: `AND-056`, `DSK-020`, `APL-005`.
13. **Architecture anti-patterns seen everywhere**: 20,000+ line `MainFrm.cpp` (MPC-HC/BE), 2,000–3,000 line player activities and controllers (VLC Android, IINA, Just Player). Keep the player state machine in the shared core (`plans/02-shared-core.md`), with thin per-OS output services.

## Could not analyse
- Kodi desktop (dmg mirror redirect); Kodi Android was static-strings only for native code.
- VLC Android resources/manifest via apktool (failed); used jadx resources and the APK file list. Only the x86_64 APK split was available.
- MPC Video Renderer and LAV Filters source are not in the cache; their behaviour is from binary strings (inferred where noted).
- MPVKit (the Apple mpv package our plan names) is not in the cache, so its Metal/MoltenVK claim is unverified.
