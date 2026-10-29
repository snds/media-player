# Plex decompile pass (static reading only)

Scope: Plex Media Server 1.43.5, Plex Web 4.162.1 / 4.160.0, Plex Desktop 1.115.0 (macOS and Windows), Plex HTPC 1.71.1 (macOS), legacy Plex Media Player 2.58 (binary plus GPL source).
Method: `otool -L`, `nm -C`, `strings` (ASCII and UTF-16), C++ RTTI type names, embedded SQL, the shipped seed database (opened read-only, `immutable=1`), and reading minified JavaScript.
Nothing was run, installed or loaded. Secrets are noted by kind only.

Path shorthand used below (all relative to `_teardown-cache/`):
- `PMS-mac` = `decomp/desktop/plex-media-server-1.43.5.11079/PlexMediaServer-1.43.5.11079-b3b13e506-universal/Plex Media Server.app/Contents`
- `PMS-deb` = `decomp/desktop/plex-media-server-1.43.5.11079/plexmediaserver_1.43.5.11079-b3b13e506_amd64/usr/lib/plexmediaserver`
- `WEB` = `PMS-deb/Resources/Plug-ins-b3b13e506/WebClient.bundle/Contents/Resources`
- `DSK-mac` = `decomp/desktop/plex-desktop-1.115.0.426/Plex-1.115.0.426-4e960a1d-universal/Plex.app/Contents`
- `DSK-win` = `decomp/desktop/plex-desktop-1.115.0.426-win/Plex-1.115.0.426-4e960a1d-x86_64`
- `HTPC` = `decomp/desktop/plex-htpc-1.71.1.346/PlexHTPC-1.71.1.346-f62ce923-universal/Plex HTPC.app/Contents`
- `PMP-src` = `src/plexinc_plex-media-player`

## Short answer

Plex Media Server is a big, mature C++ monolith (Boost.Asio, C++20 coroutines, SOCI over a custom SQLite build) that supervises a family of helper processes (scanner, transcoder, Python 2.7 script host, SSH-based relay, tuner, DLNA, fingerprinter, commercial skipper).
The playback decision lives entirely on the server in a "Media Decision Engine" (MDE), which mixes 79 server-side XML device profiles with per-request profile "directives" that clients send in a header — so clients describe themselves, but the server still owns a legacy profile zoo.
Plex Desktop and Plex HTPC are one closed-source repo (`plex-desktop`) built two ways; the shell is a rewrite of the GPL Plex Media Player idea (Qt + web view + libmpv over OpenGL) with a new attribute-based QWebChannel bridge, an in-process "nano" Plex server, a Widevine CDM host and runtime-downloaded codecs.
The biggest surprise: the two platforms are on different Qt majors (macOS Qt 6.2.4, Windows Qt 5.15.3), and HTPC's UI is not Plex Web at all but a separate LightningJS (WebGL canvas) TV app with Statsig feature flags.
For us the lessons are: keep the decision engine client-reported and reason-coded, never let one shell straddle two UI-toolkit majors, avoid OpenGL-only video paths if we want real HDR, and do not ship a second embedded server inside a client.

---

## Plex Media Server 1.43.5.11079

### 1. Architecture map
- **Language and toolchain.** C++ (libc++), built with Plex's own fork of Clang 11.0.1 and LLD (`Plex clang version 11.0.1`, `plexinc/clang-builder` in `PMS-deb/CrashUploader` strings). Clang 11 is from 2020.
- **Build system.** CMake with the "sugar" helper (a stray `sugar.cmake` ships in `PMS-mac/Resources/Profiles/`), Conan packages (`/home/runner/_work/plex-conan/...` paths in `PMS-deb/lib/libavcodec.so.60`), GitHub Actions self-hosted runners (`/home/runner/_work/plex-media-server/...`, `actions-runner` on macOS), plus one Jenkins path (`/data/jenkins/clang_builder/...`).
- **Linux packaging.** The deb is a self-contained musl bundle: it ships `ld-musl-x86_64.so.1`, `libc.so`, `libgcompat.so.0`, `libc++.so.2` and its own libva/libdrm/Intel gmmlib (`PMS-deb/lib/`). One package runs on any distro.
- **Source layout (from `__FILE__` strings in `PMS-deb/Plex Media Server`).** Top folders: `HTTP/`, `Library/` (with `Library/Scanner/Matcher/`, `Library/Scanner/CreditsDetector/`), `MediaProviders/` (`DVR/`, `EPG/Cloud`, `EPG/XMLTV`, `Grabbers/`), `Network/` (`MyPlexManager`, `ViewSyncManager`), `Playlists/` (`PlayQueue*`), `Statistics/`, `Versions/` (optimized versions), `BackgroundProcessing/`, `AssetProcessingManager/`, `Hubs/`, `Plugins/`.
- **Class shape (from ~1,600 RTTI names).** Heavy "Manager" and "RequestHandler" naming: 70+ `*RequestHandler` classes (e.g. `LibraryRequestHandler`, `TranscodeRequestHandler`, `PlayQueueRequestHandler`, `DvrRequestHandler`, `ButlerRequestHandler`, `PremiumServiceRequestHandler`, `UltraBlurRequestHandler`).
- **Async model.** Boost.Asio `io_context` with strands, custom `GlobalThreadPool`, `ElasticThreadPool`, `TimerElasticThreadPool`, and a home-grown C++20 coroutine promise type (`CoroPromise<T>`, `CoroPromisePartialBase`). The HTTP server logs "Set up a thread pool with %zu threads".
- **HTTP layer.** `HTTP/HttpServer.cpp` on Boost.Asio. `libpion` (an old embedded HTTP library) is still shipped in `PMS-mac/Frameworks/` but no `pion` strings appear in the Linux main binary, so it looks like a leftover (inferred).
- **Multi-process supervisor.** The main server launches separate executables: `Plex Media Scanner`, `Plex Transcoder`, `Plex Script Host`, `Plex Relay`, `Plex Tuner Service`, `Plex DLNA Server`, `Plex Media Fingerprinter`, `Plex Commercial Skipper`, `Plex SQLite`, `CrashUploader`. On Linux several are tiny launchers (Transcoder 361 KB, Script Host 11 KB, SQLite 11 KB) over shared libraries (`PMS-deb/`). Crash-prone work (probing, transcoding, Python) is isolated from the core.
- **Background jobs.** A "Butler" scheduler with ~30 task classes (`ButlerTaskBackupDatabase`, `ButlerTaskOptimizeDatabase`, `ButlerTaskGenerateIntroMarkers`, `ButlerTaskGenerateCreditsMarkers`, `ButlerTaskGenerateAdMarkers`, `ButlerTaskGenerateVoiceActivity`, `ButlerTaskLoudnessAnalysis`, `ButlerTaskMusicAnalysis`, `ButlerTaskGenerateChapterThumbs`, `ButlerTaskGenerateMediaIndexFiles`, `ButlerTaskUpdateServer`, …). Each has a `ButlerSubTaskGenerator*` that splits work per library section or album. A separate `BackgroundProcessingQueue` with a `BackgroundProcessingQueueStateMachine` handles downloads and optimized versions.
- **Real-time events.** WebSocket and Server-Sent Events side by side (`NotificationStreamWebsocket`, `NotificationStreamEventSource`, `/:/eventsource/notifications`), plus a PubSub client to plex.tv (`EventSourceClientPubSub`, `PubsubServerManager`) and a push service (`PushNotificationManager`, `tv.plex.notification.*` event names).

### 2. Playback pipeline (server side)
- **Where the decision lives: on the server.** The class is the Media Decision Engine; every log line is prefixed `MDE:`. Endpoint: `/video/:/transcode/universal/decision`, then `/start` (with `.m3u8` or `.mpd` suffix) for the stream (`PMS-deb/Plex Media Server` strings).
- **Inputs it uses:**
  - A named server-side XML profile chosen from the client's product/platform (`X-Plex-Client-Profile-Name`, `X-Plex-Product`, `X-Plex-Platform`). 79 files live in `PMS-mac/Resources/Profiles/` (Roku, Sony Bravia 2010–2013, Xbox 360, Wii U, PS3, iOS-iPod-1,1, `Konvergo.xml` for PMP, `Plex Desktop.xml`, `Web.xml`, …). Elements: `TranscodeTargets`, `DirectPlayProfiles`, `CodecProfiles` with `Limitations/UpperBound|LowerBound|Match` on keys like `video.bitDepth`, `audio.channels`, `video.level`, `video.frameRate`. Some profiles just `redirect` (e.g. `Chrome.xml` → `Web`).
  - Per-request profile edits in the `X-Plex-Client-Profile-Extra` header. The server has a directive class per verb (`AddTranscodeTargetDirective`, `AppendTranscodeTargetCodecDirective`, `AddLimitationDirective`, `AddDirectPlayProfileDirective`, `RestrictTranscodeTargetCodecDirective`, `ClientProfileExtraDirective`). Plex Web builds these strings itself (see Plex Web below).
  - Query parameters: `directPlay`, `directStream`, `directStreamAudio`, `maxVideoBitrate`, `videoResolution`, `videoQuality`, `protocol`, `location` (lan/wan), `subtitles`, `subtitleSize`, `audioBoost`, `fastSeek`, `mediaIndex`, `partIndex`, `hasMDE`, `autoAdjustQuality`, `peakBitrate`.
  - Server settings and account entitlements (hardware transcoding, remote-stream caps `WanPerStreamMaxUploadRate`, `LanNetworksBandwidth`, `TreatWanIpAsLocal`).
- **Decision order (from the reason strings).** Direct play if a profile matches; otherwise try remux ("direct stream") per stream; otherwise transcode. Remux is avoided for burned subtitles, live streams, multi-part concatenation, "potentially unsafe container/codec combination" and video orientation. Audio is transcoded when an audio enhancement (boost) is on, when parts are concatenated, or when the selected audio track is not the first and the profile lacks `DirectPlayStreamSelection`.
- **Subtitles.** Explicit outcomes: extract embedded to sidecar, embed sidecar, segment sidecar (for HLS), transcode, or burn in when "cannot be converted to a compatible format". Image subtitles (PGS, VobSub) on clients without support are the usual burn trigger (inferred from profiles listing `pgs,vobsub` only for capable clients).
- **Outputs.** Decision codes (`MediaDecisionCode::Enum`), per-level info objects (`MetadataItemDecisionInfo`, `MediaItemDecisionInfo`, `MediaPartDecisionInfo`, `MediaStreamDecisionInfo`). Downloads persist `decision_params` and `decision_result` in the `download_queue_items` table so a download can be re-decided later.
- **Session classes.** `TranscodeSessionUniversalSegmented` (HLS), `TranscodeSessionUniversalDash`, `TranscodeSessionUniversalStreaming` (progressive MKV), `TranscodeSessionUniversalStatic` (offline/download files). The server refuses segment requests for a key it has no decision for ("Denying access due to session lacking decision"), so the decision doubles as an authorisation step.
- **Transcoder.** `Plex Transcoder` is a Plex FFmpeg 6.1 fork (`libavcodec.60`). The build disables all decoders and encoders then re-enables a list, adds `--enable-eae` (Plex's licensed E-AC-3/TrueHD path), `--external-decoder=h264`, CUDA-LLVM, OpenCL, libdrm (configure line in `PMS-deb/lib/libavcodec.so.60`). It reports progress back over HTTP (`-progressurl`, `plex_report_stream`, `/progress/stream`, `/progress/streamDetail`).
- **The server writes the FFmpeg filter graph.** Strings such as `overlay_vaapi,scale_vaapi=format=%s`, `overlay_qsv,vpp_qsv`, `overlay_videotoolbox,scale_vt`, `format=p010,tonemap=%s`, `dovi_rpu=strip=1` sit in the main server binary. The C++ core knows every hardware backend (VAAPI, QSV, NVENC, VideoToolbox, D3D11VA, MediaCodec) and builds the command line.
- **HDR / Dolby Vision.** Probe fields `DOVIProfile`, `DOVILevel`, `DOVIBLCompatID`, `DOVIELPresent`, `DOVIRPUPresent`, `HDR10PlusPresent`. Tone mapping is a server setting (`TranscoderToneMapping`, algorithm, Intel-Windows brightness/contrast/saturation). DV profile 5 is rejected as unplayable when it must be transcoded ("DoVi (Profile 5) color space is not supported"). DV RPU is stripped on transcode.
- **Buffering.** `TranscoderThrottleBuffer` setting, `X-Plex-Incomplete-Segments` header, `TranscodeStatisticsABRStateInformation` and `StreamingPerformanceMetrics` (the server records per-segment ABR state).

### 3. Server/API surface
- **Route families** (506 route-like strings): `/library/sections`, `/library/metadata/:id`, `/library/parts`, `/hubs/*` (home, continueWatching, onDeck, promoted, search), `/playQueues`, `/playlists`, `/:/timeline`, `/:/scrobble`, `/:/prefs`, `/status/sessions`, `/transcode/sessions`, `/video/:/transcode/universal/*`, `/photo/:/transcode`, `/livetv/*` and `/media/grabbers`, `/media/providers`, `/butler`, `/activities`, `/statistics/bandwidth`, `/updater`, `/security/*`, `/diagnostics`, `/log`.
- **Responses.** XML by default, JSON on request, paged by `X-Plex-Container-Start` / `X-Plex-Container-Size` headers. ~50 `X-Plex-*` headers carry identity (`Client-Identifier`, `Product`, `Platform`, `Device`, `Features`, `Provides`, `Session-Identifier`, `Playback-Id`).
- **Auth.** `X-Plex-Token`, issued by plex.tv, validated through `MyPlexManager`. `allowedNetworks` lets LAN clients skip auth. Server claim flow via `/api/claim/exchange`. Shared users and Plex Home come from plex.tv (`/api/v2/server/users`, `/api/v2/server/access_tokens`). The account system is not local; the server is a satellite of plex.tv.
- **Database engine.** SQLite through SOCI. The bundled `Plex SQLite` and `libsqlite3` are a custom build: FTS4 with an ICU "collating" tokenizer, `spellfix`, `rtree` (`locations` table), and a natural-sort collation (`DatabaseMigrationsAddNaturalSortCollationIndex`). Stock `sqlite3` cannot use those tokenizers (inferred from the custom tokenizer names), which is why Plex ships its own SQLite CLI.
- **Schema shape** (seed DB `PMS-mac/Resources/com.plexapp.plugins.library.db`, 71 tables, 177 indexes, 8 FTS triggers):
  - Core chain `library_sections` → `metadata_items` (one wide table for every type; `metadata_type` int; `parent_id` self-reference; denormalised `tags_genre`, `tags_director`, … text columns next to a proper `tags`/`taggings` pair) → `media_items` → `media_parts` → `media_streams`.
  - Watch state in `metadata_item_settings` keyed by `account_id` + `guid` (not by item id), with `view_offset`, `view_count`, `last_viewed_at`, `skip_count`.
  - Many tables carry a generic `extra_data varchar(255)` blob.
- **Migrations.** Two eras. The seed file was last written by SQLite 3.23 and holds 122 Rails-style `schema_migrations` rows from 2009-09-09 to 2018-12-10. On top of that the binary carries ~466 C++ migration classes (`DatabaseMigrations*`, e.g. `SwitchPlayQueuesToUNIXTime`, `Switch*ExtraDataToJSON`, `FixSyncv2`, `DropSyncV2Tables`, `RemoveCloudEpgProviderOnDowngrade`). The names show slow clean-ups (datetime → UNIX time, form-encoded blobs → JSON) and downgrade handling.
- **Job / transcode queue.** `TranscodeJobManager`, `TranscodeSessionManager`, `LongRunningJobManager`, `LoudnessJobManager`, `DownloadQueueManager` with generator, processor and garbage collector.
- **Plug-in model, three generations side by side:**
  1. Legacy Python 2.7 "bundles" run by `Plex Script Host` with `Framework.bundle` (5.5 MB) and agents such as `PlexMovie.bundle`, `TheTVDB.bundle`, `LastFM.bundle` (`PMS-deb/Resources/Plug-ins-b3b13e506/`, `Resources/Python/python27.zip`).
  2. Native agents `tv.plex.agents.movie|series|music|audiobook`, NFO agents `tv.plex.agents.nfo.*`, backed by Plex cloud metadata (`metadata.provider.plex.tv`).
  3. Custom HTTP metadata providers: ids must start with `tv.plex.agents.custom.`, grouped by `MetadataAgentProviderGroup` tables. This is a remote-provider protocol, not in-process code.
- **Metadata providers seen.** Plex cloud metadata, TMDB, TheTVDB v4, MusicBrainz (`mbz.plex.tv`), Last.fm proxy, LyricFind, Gracenote (`Resources/Gracenote.bin`), Internet Video Archive (trailers), Songkick, plus `*-combiner-*.xml` files that define field-merge rules per source.
- **ML add-ons in-process.** ONNX Runtime 1.16.3, TensorFlow Lite with XNNPack, OpenCV 4.5.5 `dnn`, Essentia (audio features), an Annoy index (`AnnoyIndex...Angular...Kiss32Random`) for sonic similarity, `Music.tflite`. Used for sonic analysis, intro/credits/ad markers and voice activity.
- **Remote access.** UPnP/NAT-PMP via `miniupnpc`, a per-server TLS certificate under `<hash>.plex.direct` fetched from plex.tv (`/api/v2/devices/%s/certificate/download`), SNI fallback to that cert, and `Plex Relay` — an OpenSSH-derived client that tunnels to Plex relays using a host key fetched from plex.tv (`RelayController`, "Relay: Failed to retrieve relay host key from plex.tv").

### 4. Data & sync
- Downloads (offline) are server-driven: `download_queues` / `download_queue_items` with stored decision, plus older Sync v2 tables still being migrated away (`synced_*`, `DropSyncV2Tables`).
- Cross-server watch-state sync: `ViewSyncManager` talks to plex.tv; watch state is keyed by GUID so it follows the title across servers.
- Hub results are cached (`HubCacheManager`); media index files (BIF thumbnails) are pre-generated by Butler.

### 5. Monetisation & gating
- **Structure.** `FeatureManager` fetches the account's feature list from plex.tv (`/api/v2/features`, `/api/v2/server/users/features` with a filter list of feature UUIDs), caches it ("Using cached data for features list") and retries. Code checks named features such as `hardware_transcoding`, `sync`, `webhooks`, `session_kick`, `session_bandwidth_restrictions`, `camera_upload`, `lyrics`, `premium_music_metadata`, `tuner-sharing`.
- **Remote playback is gated.** Strings say remote playback and downloading need "a Remote Watch Pass or Plex Pass". EPG refresh needs Plex Pass. The gate is in the server, fed by plex.tv.
- **Telemetry.** First-party: `/collect/event`, `/collect/playback`, `/collect/server`, `/collect/streamingquality`, `metrics.plex.tv`. An `Analytics` class reads the account's privacy preferences from plex.tv (`/api/v2/user/privacy`, cached in `Privacy.dat`) and skips "unrecognized" metrics — an allow-list.
- **Crash reporting.** Minidumps uploaded to Sentry by `CrashUploader`. A hard-coded Sentry ingest URL and project key exist in the main server binary.

### 6. Third-party libraries (licence notes)
- Boost 1.81 (13 libs), OpenSSL 3, curl 8, nghttp2, ICU 69 renamed `icu*plex`, TagLib 1.17, FreeImage, fmt 8, libxslt/libexslt, libusb, HDHomeRun lib, Python 2.7.
- FFmpeg 6.1 fork (LGPL build; GPL parts disabled, e.g. `--disable-libx264`).
- Essentia is AGPLv3 unless commercially licensed; shipping it in proprietary PMS implies a commercial licence (inferred).
- `libgtest` and `libgmock` (test frameworks) ship in `PMS-mac/Frameworks/` — test code in production.

### 7. Quality signals / tech debt
- Three plug-in eras live at once; Python 2.7 (end of life 2020) still ships.
- Two migration eras; downgrade migrations exist (`RemoveCloudEpgProviderOnDowngrade`, `DowngradePlexPersonalMediaAgent`), which shows how costly reversibility became.
- 79 device profiles, many for dead hardware (Wii U, Xbox 360, PS3, iPod 1st gen, Sony Bravia 2010, "Mystery 3/4/5").
- Wide `metadata_items` table with denormalised tag strings next to normalised taggings.
- Build leftovers in the product: `sugar.cmake`, gtest/gmock, `libpion`.
- Not obfuscated; Linux binary is not stripped, which made this map possible.
- Size drivers (macOS): main binary 41 MB, ICU data 21 MB, ONNX Runtime 28 MB, Plex Web 22 MB, FFmpeg ~40 MB.

### 8. Flaws to avoid / ideas to borrow
- Avoid: a server-side device-profile zoo (`Resources/Profiles/*.xml`). Every new device needs a server release.
- Avoid: a custom SQLite build that stock tools cannot open (custom FTS tokenizer and collation).
- Avoid: accounts and entitlements that only exist in the vendor cloud (`MyPlexManager`, `FeatureManager`).
- Borrow: process isolation for scanner, transcoder and scripting (`MacOS/` helper executables).
- Borrow: decision reason strings for every branch (`MDE:` lines) and refusing segments without a decision.
- Borrow: per-server wildcard certificate under a vendor domain (`*.plex.direct`) — matches our `CLD-020`.
- Borrow: watch state keyed by account + stable GUID (`metadata_item_settings`).
- Borrow: telemetry allow-list gated by user privacy settings (`Analytics`, `Privacy.dat`).
- Borrow: self-contained musl Linux bundle (`PMS-deb/lib/ld-musl-x86_64.so.1`).

---

## Plex Web 4.162.1 (bundled in PMS; 4.160.0 in Desktop)

### 1. Architecture map
- webpack build, 208 JS chunks (`WEB/js/`); `main-*.js` 3.5 MB, vendor chunk `6673-*.js` 2 MB.
- **Two UI generations in one bundle.** React 18 (`react` 18.3.1 and `react-dom` 18.2.0 versions both present), react-redux, redux-saga, immer, reselect, emotion — *and* Backbone with `Backbone.history` hash-bang routing (`#!/`), Backbone.Obscura, Underscore 1.8.3, jQuery (`$.Deferred` and `$.ajax` used in the player timeline code). Models are still Backbone-style (`e.get("features")`).
- Other libs: URI.js 1.19.11, core-js 3.9.0, moment, lodash.
- Routing: hash-bang URLs (`#!/settings/web/general` is also what Desktop opens).

### 2. Playback pipeline (client side)
- Engines: HTML5 `<video>` with MSE, hls.js **1.1.3** (2021) for HLS and Shaka Player **3.3.1** (2022) for DASH (`WEB/js/chunk-9473-*`, `chunk-5540-*`). EME/Widevine for Plex's licensed content.
- **How it negotiates.** It builds a request with defaults `hasMDE=1`, `protocol=hls` (DASH preferred in newer paths, with an experiment flag `forceTranscodeProtocolHLS`), `directPlay=0`, `directStream=1`, `fastSeek=1`, `subtitleSize=100`, `location=lan|wan` from the active connection, plus all `X-Plex-*` headers (`main-*.js`, function building `/video/:/transcode/universal/`).
- **Capability report.** A probe produces a `finalProfile` (direct-stream video/audio codec maps with `maxBitDepth`, `canDisplayHDR`, `canDisplayDolbyVision`). It is turned into `X-Plex-Client-Profile-Extra` directives joined by `+`: `add-limitation(...)` with lower/upper bounds per codec, `append-transcode-target-codec(...)`, and for HEVC a `match` limitation on `video.colorTrc` listing allowed transfer curves (adds `bt2020-10`, `bt2020-12`, `smpte2084` only when bit depth and HDR allow). AC-3/E-AC-3 are dropped for DASH.
- Timeline reporting: `/:/timeline` with state, time, duration, `X-Plex-Session-Identifier`, plus `utm_*` campaign parameters copied from the metrics context.

### 5. Monetisation & telemetry
- First-party analytics (`analytics.plex.tv`), feature flags (`features.plex.tv`), Sentry, campaign (`utm_*`) tagging on playback timelines, Watch Together (`together.plex.tv`).

### 7. Quality signals
- Backbone + React + jQuery + redux-saga in one app is a decade of layers that never got removed.
- Old streaming libs (hls.js 1.1.3, Shaka 3.3.1) are pinned years behind.
- Desktop ships 4.160.0 while PMS ships 4.162.1: the same web app is versioned per host (`DSK-mac/Resources/web-client/`, `WEB/`).

### 8. Flaws / ideas
- Avoid: string-encoded mini-language for profile edits (`add-limitation(scope=...&scopeName=...)`) — hard to validate and version.
- Borrow (concept): the client describes *what it can do* (codecs, bit depth, HDR/DV, transfer curves) per request, and the server only applies policy. Our `SRV-218` already says this.

---

## Plex Desktop 1.115.0.426 (macOS universal and Windows x64)

### 1. Architecture map
- **Repo and variants.** Built from a repo named `plex-desktop` with variant folders `desktop-universal-apple-darwin-macos` and `htpc-universal-apple-darwin-macos` (build paths in `DSK-mac/MacOS/Plex` and `HTPC/MacOS/Plex HTPC`). One codebase, two products.
- **UI toolkit split by OS.**
  - macOS: Qt **6.2.4** (2022, out of support), Qt WebEngine, QML (`DSK-mac/Frameworks/QtCore.framework`). `LSMinimumSystemVersion` still says 10.12.
  - Windows: Qt **5.15.3** built with MSVC 2019 (`DSK-win/Qt5Core.dll`), with QtWebEngine 5.15, ANGLE (`libEGL.dll`, `libGLESv2.dll`, `d3dcompiler_47.dll`), QtWinExtras.
  - The QML inside the macOS binary even references Qt 5 docs and `QtWinExtras`/`QtQuick.Controls 1.6` blocks, so one QML source is shared across both majors.
- **QML is template-generated.** The embedded QML for `PlayerCover.qml`, `PlayerCoverWindow.qml` and `WebWindow.qml` uses a brace-less, indentation format with identical "See: doc.qt.io" comments on every import (`DSK-mac/MacOS/Plex` strings). Our reading: a generator emits QML at build time (inferred).
- **Native modules ("Connectors").** `DisplayConnector`, `InputConnector`, `ServerConnector`, `SettingsConnector`, `StorageConnector`, `SystemConnector`, `UpdateConnector`, `UserConnector`, plus player objects (`MPVEngine`, `MPVPlayer`, `MPVRenderer`), `DisplayComponent`/`DisplayManager` (`OSXDisplayManager`, `FakeDisplayManager`), `PowerComponent`, `InputManager` (`AppleMediaKeysInput`, `AppleRemoteInput`, keyboard), `UpdateManager`, `CodecFetcher`/`CodecManager`, `CdmHost`, `NanoServerManager`.
- **Async model.** Same `CoroPromise` coroutine library as PMS, Qt event loop, a dedicated "MPV Interaction Thread", `QtConcurrent` for mpv event processing.
- **Settings.** Qt settings keys such as `ui/windowX`, `ui/keepOnTop`, `debug/updateChannel`, `debug/webInspectorPort`, `debug/disableSystemDecoders`; command-line flags `--web-inspector`, `--disable-updater`, `--update-channel`, `--disable-gpu`, `--no-sandbox`.

### Web view ↔ native bridge
- QWebChannel, with the page loading `qrc:///qtwebchannel/qwebchannel.js` and Plex Web from local files (`web-client/index.html`, overridable with `debug/url`).
- **Protocol.** Each connector registers named *attributes* (read-only or write-only, `Connector::registerReadOnlyAttribute`) and *commands*. Every call returns `{errorCode, result}`. Slow calls return error code `DeferredReturnValue` with an index, and the real answer arrives later on the `system.onDeferredReturnValueAvailable` signal. Error codes are a fixed enum (`AttributeNotRegistered=51` … `AttributeWriteOnly=56`, `PlayerNotAvailable=1001` … `PlayerFailedToDownloadCodec=1008`) — readable in `HTPC/Resources/web-client/initializers_qtChannelInitializer_ts.js`.
- **JS-callable API seen** (from Desktop's Plex Web and HTPC's app):
  - `player.*`: `queue`, `play`, `pause`, `stop`, `seekTo`, `teardown`, `shrinkTo` (mini-player), `zoom`, `command`, attributes `hardwareDecodingEnabled`, `audioDevice`, `audioPassthroughCodecs`, `exclusiveAudioEnabled`, `audioChannelLayout`, `videoProfile`, `refreshRateSwitchingEnabled`, `resolutionSwitchingEnabled`, `hdrSwitchingEnabled`, `hdrMetadataPassthroughEnabled`, `refreshRateSwitchingDelayMilliseconds`, `forwardCacheSize`; events `onPlaying`, `onBuffering`, `onPositionUpdate`, `onDurationUpdate`, `onSeekableRangesUpdate`, `onFinish`, `onError`, `onAudioDeviceListUpdate`, `onVideoCoverClicked`.
  - `system.*`: `ready`, `describe`, `visibility`, `toggleFullscreen`, `exit`, `suspend`, `reboot`, `powerOff`, `onDeepLinkChanged`.
  - `storage.*`: `getItem`, `setItem`, `removeItem`, `clear`, `itemKeys` (native key-value store replacing web storage).
  - `settings.*`, `update.statechange`, `input.onKeyReceived`, `server.*` (nano-server port, address, `accessToken`, `clientID`), `display.currentDisplayMode`.
- `player.queue` takes the server's **decision** object, the selected video/audio/subtitle streams, `colorTrc`, start position and an optional `mediaLicenseUrl` (DRM) — the web app asks PMS for a decision, then hands the result to native mpv (strings "Queue called with …" in `DSK-mac/MacOS/Plex`).

### 2. Playback pipeline
- **Engine.** libmpv 0.38.0 on Plex's FFmpeg 5.x-era libs (`libavcodec.59`), not the FFmpeg 6.1 used by the server (`DSK-mac/Frameworks/libmpv.2.dylib`).
- **Render backend.** mpv render API with `opengl` only.
  - macOS: a native `MPVOpenGLView` (an `NSOpenGLView`, deprecated since macOS 10.14) owns the mpv GL context; the web UI and a "player cover" (mini-player hover) live in separate frameless Qt windows (`PlayerCoverWindow.qml`, `WebWindow.qml`) stacked with the video view ("Shrinking video to position … stackedAbove"). Multi-window layering (inferred from strings).
  - Windows: mpv renders into a `QQuickFramebufferObject` through ANGLE (OpenGL ES over Direct3D), the same idea as PMP (`DSK-win/Plex.exe` imports `QOpenGLFramebufferObject`, `-angle` option). Strings `gpu-context`, `d3d11`, `winvk` and "Target colorspace hint is %d and gpu context is %s" suggest a second path where mpv drives a D3D11 or Vulkan context for HDR (inferred; not confirmed).
- **Server profile.** `PMS-mac/Resources/Profiles/Plex Desktop.xml` asks for MKV over HTTP with `h264,hevc,*` video, `opus,vorbis,flac,*` audio and `ass,pgs,vobsub,*` subtitles, copying Matroska attachments (fonts) and enabling stream selection. In practice: direct play nearly everything, and when it must change something, remux to MKV rather than transcode.
- **mpv options set by the app.** Quality presets `plex-low|normal|high|maximum-quality` mapping to `bilinear`, `spline36`, `mitchell`, `ewa_lanczossharp` plus `deband`, `dither-depth`, `sigmoid-upscaling`, `hdr-compute-peak`, `glsl-shaders`. Also `hwdec` (VideoToolbox / D3D11VA / DXVA2 with `nv12`), `audio-spdif` from `audioPassthroughCodecs`, `audio-exclusive`, AC-3 re-encode (`@ac3:lavcac3enc` when `transcodeToAC3Enabled`), `audio-channels`, `demuxer-max-bytes`/`demuxer-max-back-bytes`, `sub-*` styling, `tls-ca-file` with a bundled `cacert.pem`, `stream-lavf-o=resolve_hosts=…` (pins the host to an IP), `target-colorspace-hint`. The full list of overridden vs. user-overridable keys is in `DSK-mac/Resources/mpv.conf.md`.
- **HDR.** On Windows the app flips the monitor's HDR mode (`DisplayConfigSetDeviceInfo`, "Switching HDR to %d") and, to get back to SDR, **plays a black SDR clip** (`sdrBlack.mkv`, "Playing SDR video to kick drivers out of HDR"). On macOS the OpenGL path cannot output EDR, so HDR is tone-mapped by mpv to SDR (inferred from the OpenGL-only render path).
- **Refresh-rate switching.** `DisplayComponent` picks the "best video matching mode" with weights, can be limited to refresh only / resolution / HDR, has a delay setting, and restores the old mode on exit. macOS uses `CGDisplaySetDisplayMode`; Windows uses `ChangeDisplaySettingsExW` and `QueryDisplayConfig`.
- **Codecs downloaded at runtime.** `CodecFetcher` downloads codec libraries (`lib%1_%2.dylib`) listed in a codec manifest; licensed "EAE" codecs are always downloaded; system decoders are allow-listed (`eac3_at` AudioToolbox, `*_mf` Media Foundation). Same idea as PMP's `CodecsComponent`.
- **DRM.** A built-in Widevine CDM host (`CdmHost`, `CdmBuffer`, `CdmDecryptedBlock`, "Initializing CDM host for key system", "Failed to update CDM") decrypts packets for mpv, with a licence URL passed from the web app. We describe structure only.
- **Lua scripting.** User scripts get `user-data/plex/user-access-token` and `client-id` (`DSK-mac/Resources/scripts/scripting.md`): any script can read the plex.tv account token.

### Why an in-process server ("nano server")
- `PlexMediaServer.framework` (macOS, 89 MB) and `PlexMediaServer.dll` (Windows, 39 MB) are the PMS codebase built in a "nano" configuration (`nano-arm64-apple-darwin-macos` build paths, product `tv.plex.nanoserver`, "Plex Nano Server", `DatabaseMigrationsNanoTransientData`). It ships its own seed library DB and device profiles.
- `NanoServerManager` starts it on `127.0.0.1` with a free port and tells the web app the port through `ServerConnector` (`[ServerConnector] Nano server port is now %d`).
- It lacks Butler, DVR, relay and plex.tv account managers compared with full PMS (RTTI diff), but keeps download queues, play queues, transcode decision (`/universal/decision`), timeline, and extra routes like `/:source/connection`, `/providers/universal/library/matches`, `/identity`.
- Our reading: it is the local engine for **downloads/offline playback** (desktop strings `downloadsTotal`) and a local media-provider aggregator, so the web app can treat "this computer" like another Plex server (inferred). The cost is a second copy of the server in every client install.

### Windows-specific findings
- **Qt 5.15.3, not Qt 6.** The Windows build ships ~50 Qt 5 DLLs including ones the app cannot need at runtime (`Qt5Designer.dll`, `Qt5DesignerComponents.dll`, `Qt5Help.dll`, `Qt5Quick3D*.dll`, `Qt5Bluetooth.dll`, `Qt5Nfc.dll`, `Qt5SerialBus.dll`, `Qt5Pdf.dll`). Unpacked size is 393 MB.
- **Windows App SDK use is tiny.** `AppSDKWrapper.dll` (57 KB, C++/WinRT 2.0.210629) wraps only `Microsoft.Windows.AppLifecycle.AppInstance` and `ActivationRegistrationManager` (exports `Initialize`, `RedirectToOtherInstance`, `RegisterActivationCallback`). It is used for single-instance redirection and protocol/file activation. For that, the installer carries `windowsappruntimeinstall-1.2P1-x64.exe` (58 MB, a **1.2 Preview 1** runtime) and `Microsoft.WindowsAppRuntime.Bootstrap.dll`.
- **`Plex Media Server.dll` is not the server.** It is a 32-bit, resource-only DLL holding the full PMS tray menu ("Start Plex Media Server at Login", "Update Libraries", …). It looks like a build artefact copied from the PMS Windows tray app (inferred dead weight). The real embedded server is `PlexMediaServer.dll`.
- Also bundled: `vc_redist.x64.exe` (25 MB), `vulkan-1.dll`, NSIS installer plug-ins (`$PLUGINSDIR/UAC.dll`, `StartMenu.dll`), `legacy.dll` (OpenSSL 3 legacy provider).

### Update mechanism and crash reporting
- `UpdateManager` polls `plex.tv/updater/products/{id}/check.xml` (same endpoint family as PMP's `UpdaterComponent.cpp`), downloads a package with a `manifest.xml.bz2`, caches it, and hands off to a separate `Plex Updater.app` (macOS) or NSIS installer (Windows). Channels via `update-channel`.
- **No native crash reporter** in Desktop or HTPC binaries (no Breakpad, Crashpad or Sentry strings). PMP had Breakpad (`PMP-src/src/breakpad/`). Only the HTPC JavaScript reports to Sentry.

### 5. Monetisation & telemetry
- Gating is delegated to Plex Web and plex.tv features; the shell exposes `user.*` and `server.accessToken`. No ad SDKs in native code.

### 7. Quality signals
- Two Qt majors in one product line; Qt 6.2.4 is unsupported; QWebEngine is 340 MB of the macOS bundle (`QtWebEngineCore.framework`).
- OpenGL-only video on macOS through a deprecated `NSOpenGLView`.
- FFmpeg version skew: client libav 59 vs server libav 60.
- A whole second server inside the client; a stray PMS tray-resource DLL.

---

## Plex HTPC 1.71.1.346 (macOS)

- **Same native shell.** Same Qt 6.2.4, same libmpv 0.38.0, same connectors, same `DisplayComponent` (refresh/resolution/HDR switching), same nano server and transcoder (`HTPC/Frameworks/`). RTTI difference is only `CECInput`, `CECInputWorker`, `SDLInput`, `SDLInputWorker`.
- **What HTPC adds natively.** `libcec.4.dylib` for HDMI-CEC (power/standby requests, remote buttons) and statically linked SDL2 with the full game-controller database for gamepads; input maps `cec.json`, `dualshock4.json`, `xbox-one.json`, `xbox-series.json`, `apple-remote.json`, `keyboard.json` (`HTPC/Resources/inputmaps/`).
- **The UI is a different app.** `HTPC/Resources/web-client/` is not Plex Web. It is a pnpm monorepo bundle (`webpackChunk_plex_client_qt`, `packages/app`, `packages/localization`, `packages/visualizer`, `packages/imaging`) built on **LightningJS core 2.6.0** (a WebGL-canvas TV UI framework), MobX, Lottie, date-fns, Statsig (feature flags/experiments, `api.statsig.com`), Sentry (hard-coded DSN in `main.js`) and Plex's own `@plex/core-vmap-client` (VMAP ad-break client). It has music visualizer GLSL shaders and WebGL photo player components. This is the TV/console "lean-back" app codebase (inferred) loaded into Qt WebEngine.
- **libcec licence.** libcec is GPLv2+ unless licensed commercially from Pulse-Eight; Plex ships it in a closed app, so a commercial licence is implied (inferred).
- **mpv config.** Same `mpv.conf.md`, `input.conf.md`, Lua `scripting.md` as Desktop (the docs say "Plex and Plex HTPC").
- **Difference summary.** Desktop = Plex Web (React/Backbone, DOM) + mouse-first windowing + mini-player. HTPC = Lightning canvas app + CEC + gamepads + power commands (`system.suspend/reboot/powerOff`) + fullscreen-first. Both share the bridge and player.

---

## Plex Media Player 2.58.0.1076 (legacy) and what changed

- **PMP (2016–2020).** Qt 5.9.5 with Plex patches (`PMP-src/qt-patches/qt5-5.9.5.patch`), CMake, a `ComponentManager` that registers each `*Component` QObject on the QWebChannel by name (`PMP-src/src/core/ComponentManager.cpp`). mpv rendered through `mpv_render_context_create` with `MPV_RENDER_API_TYPE_OPENGL` into `PlayerQuickItem` under a transparent web view in one window (`PMP-src/src/player/PlayerQuickItem.cpp`). Components: Player, Codecs (runtime codec download), Display (refresh switching for OSX/Win/X11/RPi), Input (CEC, LIRC, SDL, Roku, socket), Power, Remote (GDM discovery + Plex Companion receiver via an embedded HTTP server), Settings, System, Updater (incl. OpenELEC appliance updates), Breakpad crash dumps. Licence GPLv2 (source published).
- **What Desktop/HTPC changed:**
  - Components became *Connectors* with an attribute registry and numeric error codes, plus deferred return values (async), instead of plain Qt slots.
  - Shared C++ infrastructure with PMS (Boost, `CoroPromise`, fmt) and the **nano server** linked in-process — PMP had no server.
  - Widevine CDM host added; codec downloading kept.
  - Mac rendering moved to a native `NSOpenGLView` with separate Qt windows; Windows kept the FBO-under-web-view model.
  - Dropped: Breakpad, GDM/Companion receiver (no `gdm`/`companion` strings), LIRC, Roku input, Raspberry Pi/OpenELEC appliance mode.
  - HTPC replaced the web UI with a Lightning app; Desktop kept Plex Web.
  - Closed source (no GPL obligation now that Qt is LGPL-linked and mpv is LGPL-built; inferred).

---

## Cross-app lessons for our plans

1. **Decision engine: client reports, server applies policy, every branch has a reason code.** Plex's `MDE:` strings are a model reason-code catalogue, but its 79 server-side XML profiles plus a string mini-language header (`X-Plex-Client-Profile-Extra`) are what we should not repeat. Use a typed capability schema (codecs, bit depth, `colorTrc` list, HDR/DV flags, subtitle formats) sent by the client. Affects `plans/02-shared-core.md` (`CORE-040`, `CORE-042`, `CORE-043`, `CORE-047`) and `plans/01-server.md` (`SRV-218`).
2. **Make the decision an authorisation for the stream.** Plex refuses segment requests without a matching decision. Cheap protection against URL guessing. `plans/01-server.md` (`SRV-035` tokens, `CORE-042`).
3. **Persist decision inputs with downloads.** `download_queue_items.decision_params/decision_result` lets Plex re-decide offline items. `plans/02-shared-core.md` (`CORE-030`, `CORE-033`), `backlog/android.md` and `backlog/apple.md` download rules (`AND-083`, `APL-080`).
4. **Isolate crash-prone work in child processes.** Scanner, transcoder, script host and relay are separate executables in PMS. Our job queue (`SRV-015`) and scan spike (`SRV-001`) should keep FFprobe/FFmpeg and plug-ins out of the core process. `plans/01-server.md`.
5. **One migration system from day one, with stock-tool-readable storage.** Plex has two migration eras, downgrade migrations, datetime→UNIX and blob→JSON rewrites, and a custom SQLite that standard tools cannot fully use. Use standard FTS5, typed JSON columns and forward-only migrations with rehearsal. `plans/01-server.md` (`SRV-012`, `SRV-046`, `SRV-219`), `plans/02-shared-core.md` (`CORE-030`).
6. **Key watch state by account/profile + stable content ID, not row ID.** Plex's `metadata_item_settings(account_id, guid)` survives library rebuilds. `plans/01-server.md` (`SRV-092`, `SRV-064`).
7. **Plug-ins as remote providers, not in-process interpreters.** Plex still ships Python 2.7 for legacy agents while its newest model (`tv.plex.agents.custom.*`) is an HTTP provider. Start with the HTTP model and scoped tokens. `plans/01-server.md` (`SRV-050`, `SRV-221`).
8. **Remote access without vendor lock-in.** Plex's `*.plex.direct` certificates and SSH relay work but every piece depends on plex.tv. Our DNS-01 certs and iroh relay keep the same user experience with a "never required" cloud. `plans/08-cloud-services.md` (`CLD-020`, `CLD-040`, `CLD-070`), `plans/02-shared-core.md` (`CORE-027`).
9. **Do not let a desktop shell straddle two UI-toolkit majors.** Plex Desktop is Qt 6.2.4 on macOS and Qt 5.15.3 on Windows, with QML shared across both. Whatever `DSK-002` picks (Tauri or Qt 6), one version on every OS. `plans/04-desktop-windows-linux.md` (`DSK-002`).
10. **HDR needs a native swap chain, not OpenGL render-API composition.** Plex uses OpenGL only (NSOpenGLView on macOS, ANGLE FBO on Windows) and resets HDR by playing a black SDR clip. Our `DSK-001` spike (WebView2 over an mpv child window) and `APL-104` (EDR) should prove real HDR output and clean HDR-off switching without that hack. `plans/04-desktop-windows-linux.md` (`DSK-001`, `DSK-025`, `DSK-027`, `DSK-071`), `plans/05-apple.md` (`APL-104`).
11. **A bridge with typed errors and async results is worth copying; stringly-typed paths are not.** Plex's connector protocol (attributes, numeric error codes, deferred returns) is a good shape. Generate both sides from one schema so names like `player.refreshRateSwitchingEnabled` are checked at build time. `plans/04-desktop-windows-linux.md` (`DSK-002`), `plans/03-web-and-tv-web.md` (`WEB-010`).
12. **Never hand the account token to user scripts.** Plex exposes `user-data/plex/user-access-token` to every Lua script. Give scripts a scoped, revocable token. `plans/01-server.md` (`SRV-221`), `backlog/desktop.md`.
13. **No second server inside the client.** Plex's nano server doubles install size (89 MB macOS, 39 MB Windows) and duplicates the decision logic in another version. Our offline store belongs in the shared core (`CORE-030`–`CORE-036`), not an embedded server. `plans/02-shared-core.md`.
14. **One UI codebase per form factor, versioned once.** Plex runs Plex Web 4.160 in Desktop, 4.162 in PMS, and a separate Lightning app in HTPC, plus Backbone and React inside Plex Web. Our Solid web and TV-web plan should share packages and ship one version per release. `plans/03-web-and-tv-web.md` (`WEB-001`, `TVW-002`). LightningJS is a real-world proof that a canvas renderer works for 10-foot UIs; worth a look in `TVW-002`.
15. **Licence hygiene in the bundle.** Plex ships Essentia (AGPL unless licensed), libcec (GPL unless licensed), test libraries, unused Qt modules and a preview Windows App SDK runtime. Run SBOM and licence scans on the *installer*, not just the source. `plans/00-program-plan.md` (`PGM-010`, `PGM-011`), `plans/01-server.md` (`SRV-011`), `plans/04-desktop-windows-linux.md` (`DSK-020`).
16. **Crash reporting must exist on every client, opt-in and self-hostable.** Plex's server uses Sentry; Desktop/HTPC native code has none. `backlog/android.md` (`AND-126`), `backlog/apple.md` (`APL-124`), plus an equivalent desktop ticket (none found in `backlog/desktop.md`).
17. **Telemetry allow-list tied to user privacy settings.** Plex's server drops unrecognised metrics and reads privacy preferences before sending. Good pattern for our privacy filter. `plans/01-server.md` (`SRV-014`), `plans/08-cloud-services.md` (`CLD-072`).

## What we could not analyse
- Compressed Qt resources (`qrc`) in the Desktop/HTPC binaries: only uncompressed QML fragments were readable; full `WebWindow.qml` and controller logic were not.
- Exact Windows HDR video path (whether mpv owns a D3D11/Vulkan child window) — strings suggest it, but confirming needs disassembly.
- The macOS PMS main binary is stripped; we relied on the unstripped Linux build for symbols.
- Plex Transcoder's private patches beyond the configure line and option names.
