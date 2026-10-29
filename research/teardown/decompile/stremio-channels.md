# Decompile pass: Stremio and Channels DVR

Static reading only. Nothing was run. Evidence paths are relative to `_teardown-cache/`.
Anything inferred rather than seen is marked "(inferred)".

## Short answer

Stremio really does run one Rust core everywhere, but it reaches the platforms in two very different ways. On Android the core is a native library called over JNI (Java Native Interface) with protobuf messages. On web and desktop the same core is compiled to WebAssembly and runs inside the web UI, so the desktop "shells" never link the core at all.
The shells stay thin because the web UI owns almost everything, and the shells only own the window, mpv, a Node.js streaming server, the updater and the tray.
The weak spots are what sits *around* the core: a closed Node.js streaming server shipped on every platform (Node 8, 16 and 18 — all out of support), three video engines on Android, two different serialisation bridges, and a paid "premium" layer that forced the Android core binding into a private fork.
Channels DVR 2026.10.24 is one Go 1.26 binary with 216 Go modules: a key-value store (bbolt) with its own object/search layer, a durable job queue, embedded Tailscale (`tsnet`), an HLS (HTTP Live Streaming) transcoder that drives external FFmpeg, and a machine-learning commercial detector. Its paid tier is a signed-claims check behind one HTTP middleware.
The lessons for us: keep the core API small and message-based, generate bindings rather than hand-write two, never ship a second language runtime, and copy Channels' "one binary, external FFmpeg, versioned install folders, idle-time job queue" layout.

---

## Stremio Android 2.3.2 (mobile) and 1.10.4 (TV)

Sources: `decomp/android/stremio-2.3.2-mobile/jadx/`, `decomp/android/stremio-1.10.4-tv/jadx/`. apktool did not decode resources (it crashed in `apktool.log`), so the `.so` files and assets were read from `jadx/resources/`.

### 1. Architecture map
- **Native Kotlin, not web or React Native.** The mobile app uses Jetpack Compose screens (`com/stremio/android/ui/screens/*`). The TV app uses Fragments with the AndroidX Navigation component (`com/stremio/tv/views/player/PlayerFragmentArgs.java`) hosting Compose pages, plus Leanback and data binding (`com/stremio/tv/databinding`).
- **Shared Kotlin module** `com/stremio/common/*` (view models, players, DI, API, storage) is the same in both apps. Each app has about 750 Stremio-owned classes.
- **DI (dependency injection):** Koin (`com/stremio/common/di/StremioModuleKt.java`, `ViewModelModuleKt.java`).
- **State:** Kotlin `StateFlow` per view model. `StremioApi` exposes one flow per core "field" (`StremioApi$player$$inlined$fieldStateFlow...`).
- **Navigation:** a small custom `Navigator` on mobile (`com/stremio/android/navigation/Navigator.java`); Navigation safe-args on TV.
- **How the Rust core is shipped:** `lib/arm64-v8a/libstremio_core_kotlin.so` (27.5 MB, identical in both APKs). Kotlin loads it in `com/stremio/core/Core.java`.
  - The JNI surface is five functions: initialise with a storage callback, dispatch an action, get the state of one field, decode stream data, and send the next analytics batch.
  - Every call crosses the boundary as **protobuf bytes**, decoded in Kotlin with `pbandk` (`com/stremio/core/runtime/msg/*`, `RuntimeAction`, `RuntimeEvent`).
  - The core calls back into Kotlin with a protobuf `RuntimeEvent`, fanned out to listeners. The UI then pulls the changed field with `getState(Field)`.
  - The `Field` enum lists the models: `CTX`, `PLAYER`, `META_DETAILS`, `DISCOVER`, `LIBRARY`, `CONTINUE_WATCHING`, `STREAMING_SERVER`, `PROFILES_MANAGER`, `DATA_EXPORT`, `LOCAL_SEARCH` and others (`com/stremio/core/Field.java`).
  - Platform "Env" split: **HTTP runs inside Rust** (the `.so` contains `reqwest 0.12`, `hyper 1.9`, `tokio 1.52`, `http-cache-reqwest`), while **storage is a Kotlin callback** backed by `SharedPreferences` (`com/stremio/common/storage/CoreStorage.java`).
- **The Android core is a private fork.** Build paths inside the `.so` name `stremio-core-native/stremio-core-kotlin`, `stremio-core-protobuf`, and a git dependency `stremio-core-premium`. The public README calls `stremio-core-kotlin` "archived" (`src/Stremio_stremio-core/README.md`). So the open core is MIT, but the Android build links extra closed code.
- **Threading:** Rust owns its own tokio runtime. Kotlin coroutines collect flows. The streaming server runs on a plain Java `Thread` (`StremioServer.java`).

### 2. Playback pipeline
- **Three engines plus YouTube:** Media3/ExoPlayer, libmpv and libVLC, all bundled (`com/stremio/common/players/ExoPlayer.java`, `MpvPlayer.java`, `VlcPlayer.java`, `YouTubePlayer.java`). Each is 700–800 lines behind one `Player` interface.
- **Engine choice is a user setting, not a capability decision.** `PlaybackManager.createPlayer` switches on `PlayerType` (`EXO_PLAYER`, `LIBVLC`, `MPV`, `EXTERNAL`). The value comes from the synced profile setting `player_type`, overridden by a per-stream remembered value (`PlayerViewModel.java` around line 1056). There is no automatic fallback to another engine on error; errors go to Crashlytics tagged with the engine name.
- **Direct play vs transcode on Android:** the app never asks for a transcode. It plays the URL the core builds (`stream.deepLinks.externalPlayer.streaming`), which points at the local streaming server for torrents and proxied URLs. Format support is left to whichever engine the user picked.
- **ExoPlayer setup:** hardware vs software decoder preference from a setting, decoder fallback on, async MediaCodec queueing forced, longer timeouts for torrent sources, optional libass rendering (`ExoPlayer.java` around lines 185–215).
- **Flaw:** tunnelled playback is switched on by the *audio passthrough* setting (`setTunnelingEnabled(settings.getAudioPassthrough())`). Two unrelated features share one switch.
- **mpv setup:** `hwdec` is `mediacodec,mediacodec-copy,no` with an explicit codec list; the video output (`vo`) is a user preference (`MpvPlayer.java` lines 103–171). mpv build comes from the public `libmpv-android` CI (path inside `libavcodec.so`), FFmpeg n8.1 with `--enable-gpl --enable-version3`, MediaCodec, dav1d, mbedTLS.
- **Refresh-rate switching:** `FrameRateMatcher.java` sets `preferredDisplayModeId`; ExoPlayer also gets `setVideoChangeFrameRateStrategy` unless the strategy is disabled.
- **HDR/Dolby Vision:** no app-level handling found; left to the engine.
- **Subtitles:** custom Media3 text renderer (`players/subtitles/CustomTextRenderer.java`), libass via `libasskt.so`/`libass.so`, many styling settings stored in the synced profile (`subtitles_*` in `com/stremio/core/types/profile/Profile.java`).

### 3. Server / API surface (client side)
- **The add-on protocol client lives in Rust** (`src/Stremio_stremio-core/src/addon_transport/`: HTTP JSON plus a legacy JSON-RPC adapter). Kotlin never calls add-ons directly.
- **A full Node.js streaming server runs inside the app process.** `libnode.so` (49 MB, Node **v18.20.9-pre**) is started by JNI `startNodeWithArguments` with `node -e <server.js>`, where `server.js` (4.8 MB webpack bundle, `stremio-server` 4.21.0) is read from assets (`com/stremio/common/platform/StremioServer.java`, `assets/server.js`).
  - A tiny native addon, `libstremio-server.so`, bridges Node (N-API) and Java (JNI) message channels.
  - Routes seen in `server.js`: torrent engine (`/:infoHash/:idx`, `/stats.json`, `bittorrent-dht`, `enginefs`), HLS transcoding (`/hlsv2/...`, `/hwaccel-profiler`, `/probe`), subtitles (`/subtitles.:ext`, `/opensubHash`), archives and other sources (`/rar`, `/7zip`, `/nzb` Usenet, `/ftp`), casting/DLNA (`/casting/`, `/:first/:second/dlna`), a local add-on (`/local-addon`), a proxy (`/proxy`).
  - The same bundle branches on `TV_ENV`, `IOS_APP`, `WEBOS_ENV`, `TIZEN_ENV` env vars, so one JS server is reused on every platform.
- **Torrents are renamed "Tramvai" in the Android protobuf API** (`CreateTramvaiArgs`, `Stream.Source.Tramvai`, `LoadableTramvai`), while the open core calls the same thing `CreateTorrent` (`src/models/streaming_server.rs`). Why is not stated (inferred: wording for store review).

### 4. Data and sync
- Library, add-on collection and settings sync through Stremio's API from inside the core (`StremioApi$syncLibrary$1`, `syncAddons`).
- Watched state per episode uses a compact bitfield crate (`stremio-watched-bitfield`).
- Local storage is key → string in `SharedPreferences` (`CoreStorage.java`). The core has 13 storage-schema migrations written by hand (`src/runtime/env.rs`, `migrate_storage_schema_to_v1..v13`). Big blobs in preferences do not scale (inferred).
- A Downloads screen exists on mobile (`com/stremio/android/ui/screens/downloads/`).

### 5. Monetisation and gating
- **Premium is a client-side date check.** `ProfileExtKt.isPremium` returns true when the user's `premiumExpire` timestamp is in the future. `PlayerViewModel.updateSkipSegments` returns nothing for non-premium users, so skip-intro/outro is the gated feature seen.
- Settings show "manage subscription" and add-on subscription labels (`com/stremio/translations`).
- **Telemetry:** Firebase Analytics, Crashlytics (native too), Facebook Login SDK, Play Install Referrer, and Ad ID / AdServices permissions (`AndroidManifest.xml`). The core also has its own analytics batch (`Core.sendNextAnalyticsBatch`, `client_analytics.proto`).
- No ad SDK UI found, but Ad ID permissions are declared.

### 6. Third-party libraries that matter
- libVLC 3.0.23 (LGPL-2.1+, 45 MB), libmpv (GPL build, because FFmpeg is `--enable-gpl`), FFmpeg n8.1, libass, libgav1, Node 18.20.9, OpenSSL *and* rustls *and* mbedTLS (three TLS stacks).
- Rust core crates: `jni 0.19`, `prost 0.13`, `reqwest 0.12`, `openssl 0.10.57`, `rustls 0.23`, `stremio-official-addons 2.1.2`, `magnet-url`, `serde_bencode`.

### 7. Quality signals / tech debt
- **Size drivers per ABI (uncompressed):** Node 49 MB + VLC 45 MB + core 27 MB + FFmpeg ~17 MB + mpv 6.5 MB + Crashlytics 1.3 MB + a 6 MB fallback font. About 150 MB of native code for a ~90 MB APK.
- **Duplicated stacks:** three video engines, three TLS libraries, two HTTP clients (Rust reqwest, OkHttp), two FFmpeg consumers (mpv's and VLC's own).
- **Trust-all TLS for images:** `com/stremio/common/platform/UnsafeOkHttp3Client.java` accepts every certificate and hostname; Koin wires it into the Coil image loader (`KoinKt.java`).
- **Obfuscation:** light. Stremio packages keep their names; only third-party code is shrunk.
- **Outdated runtime:** Node 18 left support in April 2025.

### 8. Flaws to avoid / ideas to borrow
- Avoid: engine choice by user setting with no automatic fallback (`PlaybackManager.java`).
- Avoid: one setting driving tunnelling and passthrough (`ExoPlayer.java`).
- Avoid: a full JS runtime inside a mobile app (`StremioServer.java`, `libnode.so`).
- Avoid: trust-all TLS anywhere (`UnsafeOkHttp3Client.java`).
- Avoid: paid features gated only by a client-side timestamp (`ProfileExtKt.isPremium`).
- Borrow: a **tiny, message-based core boundary** — dispatch, get-state, event callback, init with storage (`Core.java`). Five calls cover the whole app.
- Borrow: **per-field state pull after an event**, so the UI only re-reads what changed.
- Borrow: player settings (subtitle style, frame-rate strategy, passthrough) stored in the **synced profile**, so a new device inherits them.

---

## Stremio desktop 4.4.106 (Qt 5 shell)

Sources: `decomp/desktop/stremio-4.4.106/.../Stremio.app/Contents/`, `src/Stremio_stremio-shell/`.

### 1. Architecture map
- C++ Qt **5.9.5** (2017) with QML and QtWebEngine (bundled Chromium). mpv embedded as a QML item (`MpvObject` in `main.cpp`, `mpv.cpp`).
- The v4 UI is shipped **locally** inside `MacOS/stremio.asar` (6 MB: `blob.js`, `blob.css`, fonts). This is the older pre-core UI (inferred from bundle shape).
- The web page talks to the shell through Qt WebChannel (`QtWebChannel.framework`).
- Bundled: `node` **v8.17.0** (out of support since end of 2019), `server.js` (`stremio-server` 4.9.0), `ffmpeg`, FFmpeg 3.x libraries (`libavcodec.57`), `libmpv.1`, x264, OpenSSL 1.1, Lua 5.2, glib.

### 2. Playback pipeline
- mpv renders through libmpv's render API into Qt's scene graph. The newer shell's README says this path (ANGLE plus several compositing steps) blocked full hardware acceleration and was 2–5× less efficient (`src/Stremio_stremio-shell-ng/README.md`).
- No transcoding decision in the shell; the web UI decides (see stremio-video below).

### 3. Updates
- The best updater in the Stremio set: the version descriptor is **signature-checked** with an embedded public key, then each file is SHA-256 checked (`src/Stremio_stremio-shell/autoupdater.cpp` lines 150–330, `verifysig.c`, `publickey.h`).
- The server bundle is fetched at build time from a fixed URL (`server-url.txt`).

### 7–8. Debt, flaws, ideas
- Avoid: bundling Chromium plus a Qt version that was never updated (Qt 5.9.5 in a 2026 download).
- Avoid: a GPU path that composites video through the UI toolkit.
- Borrow: **signed update descriptors** (`autoupdater.cpp`).

---

## Stremio desktop 5.1.26 (macOS) and 5.0.24 (Windows)

Sources: `decomp/desktop/stremio-5.1.26/.../Stremio.app/Contents/`, `src/Stremio_stremio-shell-ng/` (Windows shell, version 5.0.27 in `Cargo.toml`), `src/Stremio_stremio-web/`, `src/Stremio_stremio-video/`, `src/Stremio_stremio-core/stremio-core-web/`.
The Windows installer (`decomp/desktop/stremio-5.0.24-win/`) is Inno Setup 6.4.3; our `innoextract 1.9` cannot read that version, so the Windows payload was analysed from the shell-ng source and its `bin/` folder only.

### 1. Architecture map
- **Correction to the earlier fingerprint:** the macOS 5.1.26 shell is **Rust**, not hand-written AppKit. The 8 MB `Stremio` binary carries `winit 0.30`, `wry 0.51` (Tauri's WebView wrapper over WKWebView), `glutin 0.32` with CGL (Apple's OpenGL), `libmpv2 6.0`, `objc2-*`, `tray-icon`, `muda` menus, `discord-rich-presence`, `reqwest`, `tokio`.
- **Windows shell-ng** is Rust with `native-windows-gui` (Stremio's own fork), `webview2 0.1.4`, `libmpv2`, `winapi` Job Objects (`src/stremio_app/stremio_server/job.rs`) so the Node child dies with the app.
- **Both shells load the UI from the internet:** `WEB_ENDPOINT = https://web.stremio.com/` (`src/stremio_app/constants.rs`; same string in the mac binary). A host allow-list decides which links open inside the window.
- **The web UI** is React 18.3.1 + react-aria (`stremio-web` 5.0.0-beta.43). It runs the core as WebAssembly in a **Web Worker** (`@stremio/stremio-core-web` 0.66.0; `stremio-core-web/src/worker.js`, `bridge.js`). Messages are JSON (`gloo_utils` `JsValueSerdeExt` in `stremio_core_web.rs`), not protobuf.
- **What each shell owns:** the window and full-screen, the mpv instance, starting and watching the Node streaming server (`stremio_server/process.rs`), the updater, tray, deep links (`stremio://`), external-player launch, Discord presence, splash. Nothing else.
- **How the web UI talks to the shell:** both new shells **pretend to be Qt WebChannel**. shell-ng injects a `window.qt.webChannelTransport` object that forwards to WebView2's `postMessage` (`stremio_wevbiew/wevbiew.rs` lines 257–258). The mac binary carries the same `webChannelTransport` string. So the v4-era Qt message contract still defines the desktop API.
- **How the web UI talks to mpv:** JSON messages `mpv-command`, `mpv-set-prop`, `mpv-observe-prop`, events `mpv-prop-change`, `mpv-event-ended`, `mpv-event-video-ready` (`stremio-video/src/ShellVideo/ShellVideo.js`). The mac shell also sets `target-peak`, `target-prim`, `target-trc`, `tone-mapping` properties (HDR tone mapping inside mpv).
- **mpv rendering:** on Windows mpv draws straight into a child window with its own d3d11 output and WebView2 sits on top (README). On mac it renders through OpenGL via glutin/CGL (inferred from crates), an API Apple has deprecated.

### 2. Playback pipeline — where the decision lives
- **The decision lives in the web client, in JavaScript** (`stremio-video`), not in the Rust core.
  - `selectVideoImplementation.js` picks an implementation by environment: Chromecast, YouTube, `ShellVideo` (mpv) when a shell transport exists, then per-TV-OS wrappers (Tizen, webOS, Titan, Vidaa), then plain `HTMLVideo`.
  - For browsers, `withStreamingServer.js` asks the local streaming server to probe the file (`/hlsv2/probe`) and compares formats, codecs and audio channel count with `mediaCapabilities.js`. If unsupported, it requests HLS from the server's `/hlsv2/` transcoder.
  - `supportsTranscoding.js` hard-codes "no transcoding" for Tizen, webOS, Titan, NetTV and the Qt shell.
  - Inside a desktop shell mpv plays everything directly, so no transcode is ever needed.
- **Subtitles:** canvas ASS renderer and libass-wasm in the browser; embedded ASS tracks and fonts are pulled out by the streaming server (`/hlsv2/<id>/source/subtitle/...`). shell-ng now advertises `nativeAssSubtitles` so mpv renders ASS itself (README).

### 3. Streaming server on desktop
- macOS ships `node` **v16.20.2** (out of support since September 2023, 79 MB), `server.js` (stremio-server 4.21.0), `ffmpeg` (54 MB, `--enable-gpl --enable-libx264 --enable-libx265 --enable-videotoolbox`), `ffprobe`.
- Windows ships Node renamed `stremio-runtime.exe` plus FFmpeg 4.x DLLs (`avcodec-58.dll`) in `src/Stremio_stremio-shell-ng/bin/`.
- The shell waits up to 30 seconds for the server to answer on `127.0.0.1:11470` (string in the mac binary). App Transport Security allows arbitrary HTTP loads (`Info.plist`).

### 5. Updates and gating
- shell-ng checks an update endpoint every 12 hours, fetches a version descriptor, and checks the installer's **SHA-256 from that same descriptor** (`src/stremio_app/updater.rs` lines 60–125). No signature check was seen, unlike v4 (inferred: it relies on HTTPS and Windows code signing).
- Release descriptors are produced by `generate_descriptor.js` and uploaded to S3.

### 6. Libraries and licences
- libmpv 0.41 GPL build, FFmpeg GPL with x264/x265 (codec patents), WebView2/WKWebView (OS-provided), Node 16/18.

### 7. Quality signals / tech debt
- The mac bundle is 255 MB in `MacOS/`, with 70 Homebrew-style dylibs (X11, xcb, glib, gnutls, libjxl, luajit). This is an mpv build pulled in with every option.
- Four different Node versions across our Stremio samples (8, 16, 18), all out of support.
- The desktop app stops working if `web.stremio.com` is down or changes in a breaking way (inferred from the hard-coded endpoint).

### 8. How well does "one Rust core + thin shells" actually work?
- **It works for logic.** The same `Ctx`, `Player`, `MetaDetails` models run on Android (JNI) and web/desktop (WASM). The Elm-style loop (Action → Msg → Effects through an `Env` trait → NewState/Event) is clean and testable (`src/Stremio_stremio-core/src/runtime/`).
- **It does not cover media.** The playback decision, probing, transcoding and torrents live outside the core: in JavaScript (`stremio-video`) and in the closed Node server. Android re-implements engine selection in Kotlin. So "one core" is one *state* core, not one *media* core.
- **Two bindings drifted.** Android uses protobuf through a private fork; web uses JSON through `wasm-bindgen`. The public Kotlin binding is archived. Paid features (`stremio-core-premium`) made the split worse.
- **The thin shells are thin because the UI is remote.** That gives instant UI updates without a shell release, at the cost of an online dependency and an old Qt-shaped message contract that every new shell must imitate.

---

## Channels DVR 2026.10.24

Sources: `channels-dvr/2026.10.24.0621/channels-dvr-darwin-arm64` (97 MB), `channels-dvr/installer/setup.sh`, `decomp/desktop/channels-dvr-installer/`.
Go was not installed, so the Go build-info block was read with a Python script over the raw bytes (scratch output only) plus `strings`. No binary was run.

### 1. Architecture map
- **Language and build:** Go **1.26.10**, module `github.com/fancybits/channels-server`, `CGO_ENABLED=1`, `-trimpath`, build tag `ts_omit_aws`, built from a git tree marked `vcs.modified=true` (uncommitted changes in the release build).
- **216 Go modules; 25 replaced by the company's own forks** (gin, bbolt, bleve, golang.org/x/net, m3u8, astits, gots, chromedp, onnx-go, gorgonia, parquet-go and more). Forking is their way of patching upstream.
- **Package layout** (from symbol paths):
  - `main` (about 380 functions): HTTP wiring split by area (`http_api_*.go`, `http_dvr_*.go`, `http_hls.go`, `http_auth.go`, `http_oauth.go`, `http_pwa.go`, `http_static.go`), `admin.go` and `admin_v2.go`, `tailscale.go`, `tls.go`, `nat.go`, `bonjour.go`, `updater.go`, `distro_updater.go`, `menu_darwin.go` (menu-bar app inside the same binary), `sentry.go`, `troubleshoot.go`.
  - `dvr` (the domain): scheduler, recorder, rules and smart rules, collections, virtual channels and stations, guide search, scanner for local media, "on later" curated lists, and one file per background queue (`queue_comskip.go`, `queue_frames.go`, `queue_storyboard.go`, `queue_audiofingerprint.go`, `queue_contentdb.go`...).
  - Sources: `tuner` (`hdhr`, `tablo`, `m3u`, `airable`, "any"), `tve` (about 50 TV-Everywhere network clients: Adobe Pass, ESPN, NBCU, Fox, CBS, PBS...), `online` (Pluto, YouTube, Plex, Reelgood, Stalker IPTV middleware), `playon`, `philo`, `roku`.
  - Guide/metadata: `tms` (Gracenote-style guide data via the company's own proxy `tmsdata.fancybits.co`), `xmltv`, `tmdb`, `fanarttv`, `nfo`, `contentdb/client` (the company's cloud metadata service merging TMS, TMDB, IMDB, Rotten Tomatoes and Trakt IDs; msgpack with "not modified" caching).
  - Media: `streaming`, `transcoder`, `hls`, `mpegts`, `storyboard`, `buffer`, `diskio`.
  - Commercial detection: `comskipper` (+ `extract`, `inference`, `graphrun`, `boundary`, `framestable`, `modelinstall`), `chromaprint`, `mel`.
  - Infra: `objstore`, `jobq`, `settings`, `installer`, `flightrec`, `troubleshoot`, `remote_health`, `httpc`, `httpcache`, `upnp`, `nat`, `net/netmon`.
- **HTTP frameworks:** gin (forked) is the main router (inferred from `util/ginbind`, `gin-contrib/*`). gorilla/mux and labstack/echo are also linked, mostly pulled in by dependencies (inferred).
- **Concurrency:** goroutines plus a durable worker pool (`jobq`), see section 3.

### 2. Playback pipeline
- **The decision is on the server, driven by what the client says it can do.** `streaming.ClientCapabilities` exposes yes/no checks such as `CanHandleHEVC`, `CanHandleInterlaced`, `CanHandleLiveABR`, `CanHandleMpegSubtitles`, `CanHandleSegmentsWithoutIDRStart`, `HasEncoderAwareABR`. A `UserAgentParser` reads app bundle, build number and OS from Channels' own apps to gate behaviour by version (`IsReleaseAfter`, `IsBetaAfter`).
- **Remux first:** `transcoder.ShouldRemuxForProbeData` and `ShouldRemuxVideo` decide when copying streams into a new container is enough; sessions report `IsRemux`.
- **HLS for live and files:** `streaming/abr_live_*` and `abr_file_*` build adaptive-bitrate variants, cache segments (`abr_segment_cache.go`), pause and resume encoders when clients stop pulling (`abrTranscoderSession.Pause/Resume`), and offer an "original quality" variant (`original_quality_segment.go`).
- **FFmpeg is an external, versioned file.** `transcoder.SetFfmpegRoot`, `checkFFMpegVersion`, `FfmpegVariant`; the installer downloads `ffmpeg`, `ffprobe`, `comskip` and an optional `ffmpeg-dl` next to the server (`setup.sh`).
- **Hardware:** `ProbeHWAccel`, `CheckHWAccel`, `HasHardwareEncoder`, `HasHardwareDeinterlacer`, an `EncoderRegistry`; strings for VideoToolbox and VAAPI filters (`transpose_videotoolbox`, `deinterlace_vaapi`, `tonemap_vaapi`). libx264 is the software fallback.
- **FFmpeg processes are chained with the NUT container over pipes:** `transcoder/nut_process.go`, `nut_fanout.go`, `nut_anchors.go`. One decode feeds several consumers such as encoder, audio fingerprint and frame strips (inferred from names).
- **Subtitles:** `go-astisub` (forked) and caption data (`comskipper/ccdata.go`, `captions_file.go`); MPEG subtitles only when the client says it can handle them.

### 3. Server / API surface
- **Routes** (strings): `/admin/...` (two web UIs, see below), `/api/v1/...` (shows, movies, episodes, videos, playlists, collections, jobs, channels), `/dvr/...` (rules, jobs, files, groups, guide, scanner, crawler, collections, activity, `/dvr/events/subscribe`), `/devices/:id/channels/:channel/hls/...`, `/devices/ANY/channels.m3u` and `/devices/ANY/guide/xmltv` (export for other apps), `/auth/login|logout|refresh`, `/dvr/hacks/...` (named feature toggles).
- **Auth:** `authMiddleware`, `isLocalhost`, `isPrivateNetworkAddr`, gorilla `csrf`, gin `sessions`, JWT libraries. LAN clients appear trusted and off-LAN access needs a login (inferred from helper names).
- **DB:** **bbolt** key-value file `dvr.db` (forked bbolt 1.3.7), plus `settings.db`, `uploadrecorder.db`. No SQLite library is linked.
  - On top of bbolt they built `objstore`: typed buckets, batches, mutations, filters, a query parser (`objstore/query`), migrations, and full-text **search** with autocomplete (`SearchDocument`, `store.Autocomplete`), using bleve and bluge (two search engines linked; inferred that one is legacy).
  - Analysis data goes to **Parquet** files (`frames.parquet`, `mfcc.parquet`, `captions.parquet`).
- **Job queue:** `jobq.BoltDBStore` (`Enqueue`, `Pop`, `Requeue`, `QueueDepth`) with a `Manager` of workers. Queues can be marked busy-time or **idle-only** (`ScheduledQueueBusyWork`, `ScheduledQueueIdleWork.QueueIdleOnly`), so heavy work waits until nobody is watching. Workers publish activity for the UI (`publishActivity`).
- **Events:** `/dvr/events/subscribe` live stream to clients.
- **Commercial detection:** classic `comskip` binary (`comskip.ini`, `.edl`, `.vprj`), plus their own `comskipper` using ONNX models (`onnxruntime_go` and pure-Go `onnx-go`/gorgonia), audio MFCC features, frame blocks, logo and black-frame features, and Chromaprint audio fingerprints to find repeated adverts across recordings. Models are downloaded and version-checked from a CDN (`comskipper/modelinstall`).
- **Plugin model:** none in the classic sense. Sources are compiled in. A JS engine (`goja`) and headless Chrome (`chromedp`, `tve/chrome_arm64`, `tve/cdp`) are linked, used for TV-Everywhere sign-in pages (inferred).

### 4. Data and sync
- Watch state and recordings live in `dvr.db` on the server; clients read them over the API (inferred).
- Backups: `main.httpMiscBackups`, `main.backupDir`.
- Images cached locally (`http_imgcache.go`).

### 5. Monetisation and gating (structure only)
- `main.checkSubscription`, `main.SubscriptionClaims` and `main.subscriptionMiddleware`: the account service issues **signed claims** (JWT libraries are linked) that the server checks, and one gin middleware gates the paid routes (inferred from names). Account management links to `getchannels.com/account/`.
- Telemetry: Sentry (`sentry-go 0.31.1`), Prometheus metrics, a flight recorder (`flightrec`) and a diagnostics uploader (`troubleshoot/diagnostic_submitter.go`).
- `contentdb/apikey` is a package name; a hard-coded API key for their metadata service probably exists there (inferred, not checked).

### 6. Remote access and networking
- **Embedded Tailscale** `tailscale.com v1.82.5` with `tsnet` (Tailscale as a library inside the process), userspace `wgengine/netstack` on gVisor, DERP relays, `ipn/localapi` (`main.TailscaleStatus`, `getTailscaleLogin`).
- **Also:** UPnP and NAT-PMP port mapping (`main.StartNAT`, forked `goupnp`), Bonjour/mDNS (`bonjour_darwin.go`), Let's Encrypt via `go-acme/lego` with a DNS challenge (`generateLECertificate`, `/dvr/api/dns-challenge`) for per-server names under `channelsdvr.net`, a self-signed fallback, a cloud reachability check (`remote_health.Check`), QUIC (`quic-go`).

### 7. Updates and install layout
- `setup.sh` downloads into `channels-dvr/<version>/` and points a `latest` symlink at it. Old versions stay for rollback; `cleanupOldUpdates` prunes them.
- In-app updater (`main.checkForUpdate`, `downloadUpdate`) uses `installer.VerifyChecksums` against a published `.sha256` file. No signature check was seen (inferred).
- A separate "distro" updater installs whole-OS RAUC bundles for their Raspberry Pi image (`ChannelsDVRServer_PI4.raucb`).
- The macOS installer app is also Go and reuses the `installer`, `httpc` and `settings` packages. It was built **without** `-trimpath`, so it leaks the developer's local file paths.

### 8. Quality signals / tech debt
- **Two admin UIs** ship together: an older React + Bootstrap 4.6.2 + video.js/jQuery UI and a newer Vite build (`build/assets/index-*.js`) (`admin.go`, `admin_v2.go`).
- **Size drivers:** Tailscale + gVisor, two ML runtimes, two search engines, headless-Chrome control, two web UIs, about 50 TVE clients.
- 25 private forks is a lot of upstream drift to carry.
- Very clear package boundaries and one file per queue/handler. The code base looks disciplined despite the breadth.

### 9. Flaws to avoid / ideas to borrow
- Avoid: two search engines and two UIs shipped at once (`objstore/search`, `admin*.go`).
- Avoid: checksum-only updates with no signature (`installer.VerifyChecksums`).
- Avoid: release builds from a modified tree (`vcs.modified=true`).
- Borrow: **versioned install folders plus a `latest` symlink** (`setup.sh`).
- Borrow: **FFmpeg as a separate file with a version check** (`transcoder.checkFFMpegVersion`).
- Borrow: **a durable queue with idle-only scheduling** (`jobq`).
- Borrow: **capability flags sent by the client**, not device profiles (`streaming.ClientCapabilities`).
- Borrow: **encoder pause when nobody is pulling segments** (`abrTranscoderSession.Pause`).
- Borrow: **one decode fanned out to several consumers** (`transcoder/nut_fanout.go`).
- Borrow: **M3U and XMLTV export** so other apps can use the server's channels (`/devices/ANY/channels.m3u`).
- Borrow: a built-in **flight recorder and diagnostics bundle** (`flightrec`, `troubleshoot`).

---

## Cross-app lessons for our plans

1. **Keep the core boundary tiny and message-shaped.** Stremio's whole Android app runs through five JNI calls: init, dispatch, get-state, event callback, analytics (`Core.java`). Our facades should stay just as small, and events should name *what changed* so apps re-read only that. Affects `plans/02-shared-core.md` §5.2, CORE-006, CORE-002.
2. **Generate one binding per platform from one definition.** Stremio hand-maintains protobuf for Android and JSON for web, and the Android one went private and drifted. This supports our UniFFI plan with a pinned version. Affects `plans/02-shared-core.md` §5.2, CORE-005, AND-003, AND-015.
3. **Put the playback decision in the core, not in each UI.** Stremio's decision lives in JavaScript (`stremio-video`) and Android re-does engine choice in Kotlin, so platforms disagree. Our `core-decision` crate, shared with the server, avoids that. Affects `plans/02-shared-core.md` §5.3, CORE-042, CORE-012, WEB-015.
4. **Never ship a second language runtime.** Stremio ships Node 8/16/18 (all out of support) on every platform, 49–79 MB each. Our server and core must stay Rust-only. Affects `plans/01-server.md` §1.1, `plans/06-android.md`, SRV-220.
5. **Choose the engine automatically, with fallback.** Stremio makes the user pick ExoPlayer, VLC or mpv and never falls back. Our engine selector should pick from capabilities and switch on failure. Affects `backlog/android.md` AND-053, AND-062.
6. **Keep tunnelling and passthrough as separate switches.** Stremio ties them together (`ExoPlayer.java`). Affects `backlog/android.md` AND-001, AND-054.
7. **Two engines at most on Android, one FFmpeg.** Stremio's three engines bring three FFmpeg copies and about 150 MB of native code per ABI. Affects AND-002, AND-056.
8. **Do not load the desktop UI from a live website.** Stremio's v5 shells break when `web.stremio.com` is unavailable. Bundle the web app in the Tauri shell and update it with the app. Affects `plans/04-desktop-windows-linux.md`, DSK-010, DSK-063.
9. **Let mpv draw to its own surface under the web view.** Stremio measured 2–5× better efficiency than compositing through Qt. This supports our transparent WebView2-over-mpv spike. Affects DSK-001, DSK-002.
10. **Freeze a versioned shell↔UI message contract early.** Stremio's new shells must fake Qt WebChannel because the old contract was never versioned. Affects `plans/04-desktop-windows-linux.md`, WEB-013.
11. **Sign update descriptors.** Stremio v4 signed them; v5 and Channels only check a hash from the same server. Affects DSK-063, DSK-064, SRV-196.
12. **Gate paid features on the server with signed claims, never a client timestamp.** Channels has one middleware; Stremio checks `premiumExpire` in the app. Affects `plans/08-cloud-services.md`, CLD-080, CLD-081.
13. **Copy Channels' install layout.** Versioned folders, a `latest` pointer, rollback by switching the pointer, external FFmpeg with a version check. Affects `plans/01-server.md` §5.17, SRV-220, SRV-196, SRV-004.
14. **Durable job queue with idle-only work.** Channels runs heavy analysis only when idle and shows worker activity in the UI. Affects `plans/01-server.md` §5.1 `jobs`, SRV-015, SRV-110, SRV-111.
15. **Client-reported capability flags plus app-version gating.** Channels has no device-profile table; its apps declare what they handle. This confirms our contract. Affects SRV-218, CORE-040.
16. **Pause idle encoders and fan out one decode.** Channels pauses transcodes when clients stop pulling and pipes one source into several consumers. Affects `plans/01-server.md` §5.5, the transcode and packaging tickets (SRV-070 to SRV-079).
17. **Intro and commercial detection by audio fingerprinting across episodes.** Channels uses Chromaprint and MFCC across recordings to find repeated segments, which is the same idea as intro detection. Affects SRV-111, SRV-065.
18. **A key-value store worked for Channels, but they had to build a query and search layer on top.** We keep SQL (SQLite/Postgres + FTS5) and avoid writing our own object store. Affects `plans/01-server.md` §5.2, SRV-012, SRV-046.
19. **Ship one admin UI.** Channels carries two. Affects `plans/03-web-and-tv-web.md`, WEB-007.
20. **Built-in diagnostics.** Channels' flight recorder and diagnostics uploader match our session timeline and support bundle. Affects SRV-150, SRV-182.
21. **Remote access: prior art stays prior art.** Channels layers Tailscale `tsnet`, UPnP/NAT-PMP, Let's Encrypt with a DNS challenge under its own domain, and a cloud reachability probe. This is the same layered shape as our iroh plan. Affects `plans/01-server.md` §5.9, SRV-008, CLD-020, CLD-021.
22. **Never trust all TLS certificates.** Stremio does this for images. Use trust-on-first-use pinning for self-signed local servers instead. Affects AND-127, SRV-180.

## Not analysed, and why
- **Stremio Windows 5.0.24 payload:** Inno Setup 6.4.3 is newer than our `innoextract 1.9`. Windows findings come from the `stremio-shell-ng` source and its `bin/` folder.
- **The Stremio WebAssembly core binary size:** the npm package is not in the cache; only its source was read.
- **The Stremio streaming server source:** closed. Only the minified `server.js` bundle was scanned for routes and env vars.
- **Channels' exact subscription claims and auth rules:** only function names were read, so the gate structure is inferred. No values were extracted.
- **Channels' client apps** (tvOS, Android TV): not in the cache.
