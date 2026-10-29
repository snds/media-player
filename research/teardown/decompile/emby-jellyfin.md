# Decompile pass — Emby family and Jellyfin server/desktop

Evidence paths are relative to `_teardown-cache/`.
Emby decompiles are in `decomp/dotnet/emby-server/` (ILSpy, 21 assemblies, about 395,000 lines).
Nothing was run. No code was copied. Secrets are named, never quoted.

## Short answer

Seven years after the 2018 fork, Emby and Jellyfin still share the same skeleton: 593 class names are identical, including `BaseItem`, `LibraryManager`, `SessionManager`, `DtoService`, `ProviderManager`, `StreamBuilder` and `DeviceProfile`.
They diverged in opposite places: Jellyfin rewrote the **outer shell** (ASP.NET Core controllers, Microsoft DI, EF Core, .NET 10), while Emby kept its 2015 shell (own ServiceStack-style router, SimpleInjector, .NET 6) but rewrote the **inner engines** (a fully column-based SQLite schema with FTS5 search, and a staged, per-GPU-vendor FFmpeg pipeline built on a typed model of every FFmpeg option).
Both still carry the same inherited flaws: a god-object item model, a DLNA-shaped device profile as the only way to describe a client, opaque tokens that never expire and are accepted in URLs, plug-ins loaded into the server process, DVR timers saved as whole JSON files, and app-level locks to work around SQLite write contention.
Emby's clients are a mixed bag: the phone app is a custom WebView shell around the web app with a forked Media3 1.8 player; the Android TV app is a separate native Java app still on ExoPlayer 2.18.7; Emby Theater for Linux is Electron 9 with `--no-sandbox` and web security off, loading its UI from a hosted website.
Jellyfin Media Player is a Qt WebEngine shell that loads jellyfin-web from the user's server and drives libmpv over Qt WebChannel; it tells the server "I can direct-play everything" and leaves only HDR gating in the profile.

---

## Emby Server 4.10.2.0

### 1. Architecture map
- **Runtime.** C# on .NET 6.0.36 (out of support since Nov 2024). Self-contained macOS arm64 build at `decomp/desktop/emby-server-4.10.2.0/.../EmbyServer.app/Contents/MacOS/`.
- **Not obfuscated.** ILSpy output reads like source, with real names. XML doc files ship for `MediaBrowser.*` and `Emby.Naming`.
- **Startup.** `EmbyServer/EmbyServer/Program.cs` → `CoreAppHost` → `ApplicationHost` (2,604 lines) in `Emby.Server.Implementations/Emby.Server.Implementations/ApplicationHost.cs`.
- **DI.** One SimpleInjector `Container` owned by `ApplicationHost`. It turns on "resolve unregistered concrete types" and **automatic property injection** (`Services/AutoPropertyInjectionBehavior.cs`). That means dependencies are often hidden in settable properties, not constructor arguments.
- **Discovery by reflection.** `GetExportTypes<T>()` scans every concrete type in every loaded assembly for an interface (`IService`, `IServerEntryPoint`, `IPlugin`, providers, resolvers). This is the 2013 MediaBrowser pattern, still in place.
- **HTTP layer.** Kestrel is only the socket. `EmbyServer/Emby.Server.Implementations.HttpServer.KestrelHost/` adapts Kestrel requests into Emby's own `IRequest`/`IResponse`. Routing is Emby's own ServiceStack-style engine (`Emby.Server.Implementations.Services/ServiceController.cs`, `RestPath.cs`). Endpoints are request-DTO classes with `[Route]` attributes; 563 routes in total. Top groups: `/Items` 72, `/Users` 71, `/LiveTv` 71, `/Videos` 29, `/Dlna` 26, `/Sync` 25. Newer groups: `/Parties` (watch parties), `/Webhooks`.
- **OpenAPI.** Generated at runtime by Emby's own builder (`Services.OpenApi/GetOpenApi3Spec.cs`, `ApiDocumentBuilder.cs`), not Swashbuckle.
- **Assemblies of note.** `Emby.Server.Implementations` (75k lines; it also bundles vendored libraries: UtfUnknown charset detection, NLangDetect, EzSmb), `Emby.Server.MediaEncoding` (34k), `Emby.LiveTV` (65k), `Emby.ProcessRun` (52k; it embeds a full copy of SSH.NET + BouncyCastle — inferred to be for running FFmpeg on remote hosts or NAS helpers), `Emby.Ffmpeg.Lib` (1,815 generated types).
- **Async model.** Task-based async throughout; `ConfigureAwait(false)` everywhere; long work goes through a scheduled-task manager.

### 2. Playback pipeline (server side)
- **Where the decision lives.** On the server. Clients POST a `DeviceProfile` to `/Items/{Id}/PlaybackInfo`. `MediaBrowser.Model/MediaBrowser.Model.Dlna/StreamBuilder.cs` (1,715 lines) picks direct play, direct stream or transcode. It walks `DirectPlayProfile`, `CodecProfile` and `ProfileCondition` lists and records `TranscodeReason` values. This is the same class name, namespace and algorithm shape as Jellyfin.
- **Command building — the big divergence.** Emby threw away the old single helper class. The new path is:
  1. `Encoder.Demands/DemandsBuilder.cs`, `VideoProcessingDemandsBuilder.cs` turn the job into a list of "demands" (scaling, deinterlace, rotation, colour conversion, 3D crop, subtitle burn-in, subtitle overlay, closed-caption source).
  2. `Encoder.Pipelines.ProcessingSteps/ProcessingPlan.cs` orders those demands into steps (decode → process → encode) and decides which steps can stay on the GPU.
  3. `Encoder.Pipelines.Video/PipelineBuilderFactory.cs` picks one builder per hardware family: Software, QuickSync, Nvidia, VA-API, MediaCodec, or Legacy. Each builder implements the same abstract methods (`SetupVideoCodecs`, `SupportsProcessingInHardware`, `EnsureHardwareContext`).
  4. The result is a typed `FfmpegCommand` built from `Emby.Ffmpeg.Lib` — one generated class per FFmpeg demuxer, muxer, decoder, encoder and filter (340 demuxers, 320 video filters, 296 video decoders, 175 muxers, 130 video encoders). `TranscodingCommandBuilder.cs` (942 lines) only assembles the top level.
- **Largest encoder files** are now about 1,200 lines (`EncodingHelpers.cs` 1,223, `ProbeResultNormalizer.cs` 1,256). Compare Jellyfin's single 8,093-line class.
- **Codec discovery.** `Codecs/CodecManager.cs` with per-backend detectors (`Codecs.Implementations.VideoToolbox`, `.Mmal`, `.OpenMax`, `.Software`) and `Codecs.Devices`. Emby ships its own `ffmpeg`, `ffprobe` and an extra `ffdetect` binary used to probe GPU capability (inferred from name and `Unified.Ffmpeg.Capabilities`).
- **Tone mapping.** Separate option groups per backend: `Configuration.ToneMapping.Nvidia`, `.OpenCl`, `.QuickSync`, `.Software`, `.Vaapi`.
- **Diagnostics.** `Codecs.Common.Diagnostics/TranscodingDiagnosticsCollectorBase.cs`, `Unified.Diagnostics/EncodingDiagnostics.cs` and a built-in `Tests/ServerTranscodingTestManager.cs` that self-tests encoders.
- **Subtitles.** `Subtitles/SubtitleEncoder.cs`, OCR for image subtitles (`Subtitles.Ocr/SubtitleOcrDataManager.cs`), and an embedded fallback font for burn-in.
- **Trick-play.** Roku-style BIF files (`RokuMetadata.Api/BifService.cs`, `GetThumbnails.cs`), not tile sheets.
- **Build size driver.** `Emby.Server.MediaEncoding.dll` is 16 MB because it embeds a 15.5 MB Noto font (`Encoder.GoNotoKurrent.ttf`). The Android app ships a second copy (`assets/GoNotoEmby.ttc`).

### 3. Server/API surface
- **Auth.** `HttpServer.Security/AuthorizationContext.cs` reads `X-Emby-Authorization` or `Authorization` (a custom `Emby key="value"` scheme), then `X-Emby-Token`, then the legacy `X-MediaBrowser-Token` header, then the `api_key` **query string**. Tokens are `Guid.NewGuid().ToString("N")` (`Session/SessionManager.cs`) stored in table `Tokens_2` with device, app name, version, user and `IsActive` — **no expiry column**. Emby Connect users can also log in with an exchange token (`IConnectManager.GetUserFromExchangeToken`).
- **Sessions.** `Session/SessionManager.cs` (1,894 lines) plus per-transport controllers: WebSocket, Firebase (FCM), Windows push (WNS), Roku, and `PartyEventNotifier` for watch parties. The server sends mobile push messages itself.
- **DB engine.** Raw SQLite via `SQLitePCL.pretty` and a custom native shim (`EmbyServer/SQLitePCLEx`). Base class `Emby.Sqlite/Emby.Sqlite/BaseSqliteRepository.cs` sets WAL, can switch to `locking_mode=EXCLUSIVE`, and tunes `mmap_size`, `cache_size`, `page_size`.
- **Schema shape** (from SQL strings in `Data/SqliteItemRepository.cs`, 12,383 lines — the biggest file in the product):
  - `MediaItems`: integer primary key, `guid BLOB`, **integer** `type` (a hard-coded map from .NET type to int), about 65 typed columns, foreign keys for `ParentId`, `AlbumId`, `SeriesId`, `UserDataKeyId`. Tables are `STRICT`.
  - Some columns are still serialised text: `ProviderIds`, `Images`, `ProductionLocations`, `RemoteTrailers`, `LockedFields`.
  - **No JSON blob of the whole item.** The old `TypedBaseItems.data` column is gone (only drop/migrate references remain).
  - Normalised side tables: `MediaStreams2` (with colour primaries, transfer, extradata), `AncestorIds2` (closure table with a `Distance` column), `ItemLinks`, `ItemPeople`, `ListItems`, `Chapters`, `UserDatas` + `UserDataKeys2`, `UserItemShares`, `ImportedCollections`, `ItemExtradata`.
  - Search: SQLite **FTS5** virtual table (`fts_search9`, `unicode61 remove_diacritics 2`, prefix indexes). The drop list shows nine earlier FTS versions were thrown away.
  - Others: `Devices2`, `Tokens_2`, `SyncJobs`, `SyncJobItems`, `SyncTargets`, `UserSettings`, `NamedValues`. 51 `create index` statements in total.
- **Library scan + metadata.** `Library/LibraryManager.cs` (3,605 lines), resolver chain under `Library.Resolvers.*`, file naming rules in `Emby.Naming` (shared ancestry with Jellyfin's `Emby.Naming`). `Emby.Providers/Emby.Providers.Manager/ProviderManager.cs` (2,114 lines) runs providers. Remote providers ship as separate plug-in DLLs: `MovieDb`, `Tvdb`, `OMDb`, `Fanart`, `AudioDb`, `MusicBrainz`, `NfoMetadata`, `OpenSubtitles`, `StudioImages`.
- **Live TV / DVR** (`Emby.LiveTV`, 65k lines). `LiveTvManager.cs` 2,626 lines, `EmbyTV.cs` 2,873 lines. Tuner hosts: HDHomeRun (UDP and HTTP), Hauppauge (Windows IPC), M3U (plug-in), plus an in-house HLS parser and shared-stream fan-out (`TunerHosts/SharedHttpPipelineSource.cs`). Emby wrote its **own MPEG-TS and DVB table parser** (`Emby.TV.Dtv`, `Emby.TV.TsProcessor`, plus a `TsProcessorLegacy` copy kept beside it). Timers persist as JSON files through `ItemDataProvider` (`TimerManager.cs`), same as Jellyfin.
- **Server-side "Sync".** `Emby.Server.Sync` converts items for offline download on the server (`SyncJobProcessor.cs`). Jellyfin dropped this.
- **Plug-in model.** `ApplicationHost.LoadAssembly` reads each DLL into a byte array and calls `Assembly.Load` into the **default load context** — no isolation, no unloading, no dependency resolver. Pre-installed plug-ins are copied from `Resources/plugins` into the data folder on start, with a rollback rule when the server version goes backwards. Plug-ins can add pages through `IPluginUIPagesRegistrar` and `Emby.Web.GenericEdit` (server-described forms rendered by the web app — a nice idea).
- **Networking extras.** `Emby.PortMapper` (UPnP), `Emby.Dlna` (31k lines, with a 5,083-line `PlayTo/Device.cs`), `SMBLibrary` for network shares, public-IP lookup against ipify and an Emby endpoint (`Networking/RemoteAddressEntryPoint.cs`).

### 4. Data & sync
- Watch state lives in `UserDatas`, keyed by a "user data key" so state survives re-adding a file.
- Offline: server-side transcode-and-sync jobs (`SyncJobs`) feed the mobile apps' download managers.

### 5. Monetisation & gating (structure only)
- `Security/PluginSecurityManager.cs` holds the gate. Callers ask `IsFeatureAllowed("<feature>")`. The manager posts the feature name and the supporter key to a validation endpoint on `mb3admin.com`, then caches a signed-looking record on disk for about a day (`GetCachedRegRecord`, `RegRecord`, `MBLicenseFile`).
- Feature strings found at call sites: `hwa` (hardware acceleration, `Codecs/CodecManager.cs`), `StreamLimits` (`Api/EncodingManager.cs`), `sync` (`Emby.Server.Sync/SyncJobProcessor.cs`), `dvr` (`Emby.LiveTV/LiveTvManager.cs`). App-store purchases are forwarded by the server to an "appstore/register" endpoint (`RegisterAppStoreSale`).
- Gating is **string-keyed checks scattered across subsystems**, repeated again in the web client (`dashboard-ui/modules/registrationservices/`, `embypremiere/`) and in each app.
- **Telemetry.** No analytics SDK. Outbound calls seen: registration validation, Emby Connect, IP lookup, FCM and WNS push.
- **Secrets.** A hard-coded, obfuscated Firebase service-account credential is read in `Session/FirebaseSessionController.cs` (via a `CharExtensions` decoder). A hard-coded TMDb API key exists in `MovieDb/MovieDbProviderBase.cs` and `MovieDbSearch.cs`.

### 6. Third-party libraries
SimpleInjector, ServiceStack.Text (old JSON/serialiser), SQLitePCL.pretty, SkiaSharp + NetVips/libvips (images), SharpDX (Windows DXVA/D3D11/Media Foundation), SMBLibrary, SharpCompress, RSSDP, embedded SSH.NET + BouncyCastle, UtfUnknown, NLangDetect. Emby-built FFmpeg (licence not shown in the bundle; GPL vs LGPL build not verified).

### 7. Quality signals / tech debt
- .NET 6 runtime, out of support. `Program.cs` still turns on TLS 1.0 and 1.1 for outgoing calls.
- Two TS processors (`TsProcessor` and `TsProcessorLegacy`), `PipelineBuilderLegacy`, `GetThumbnailLegacys`, `Emby.Api.Obsolete`, `/GameGenres` routes for a feature long gone.
- God classes remain outside encoding: `SqliteItemRepository` 12,383 lines, `BaseItem` 4,217, `LibraryManager` 3,605, `ApplicationHost` 2,604.
- Property injection plus "resolve anything" DI hides dependencies and makes startup order fragile.

### 8. Flaws to avoid / ideas to borrow
- Avoid: in-process plug-ins loaded with `Assembly.Load(bytes)` (`ApplicationHost.cs`). Avoid: entitlement checks spread as magic strings across modules (`IsFeatureAllowed` call sites above). Avoid: secrets compiled into the server (`FirebaseSessionController`).
- Borrow: **demands → plan → per-vendor builder → typed command** (`Encoder.Demands`, `Pipelines.ProcessingSteps`, `Pipelines.Video`). Borrow: a **generated, typed model of FFmpeg options** so invalid flags fail at build time (`Emby.Ffmpeg.Lib`). Borrow: integer type IDs, `STRICT` tables, closure table with distance, FTS5 with diacritic folding (`SqliteItemRepository`). Borrow: built-in encoder self-test (`ServerTranscodingTestManager`). Borrow: server-described settings forms (`Emby.Web.GenericEdit`).

### Bundled web client (`Resources/dashboard-ui`, 35 MB, 460 JS files)
- Vanilla JavaScript, no framework. AMD modules loaded by **alameda** (a RequireJS clone), Babel-transpiled helpers, custom elements (`modules/emby-elements`), `pagejs` router, `morphdom` for DOM diffing.
- Player: `modules/htmlvideoplayer` on `<video>` plus **hls.js 1.6.0**; ASS subtitles via `libjass` and `bower_components/javascriptsubtitlesoctopus`; `howlerjs` for audio; Chromecast, PDF and e-book players.
- Capability reporting: `modules/browserdeviceprofile.js` probes the browser and builds the `DeviceProfile` the server's `StreamBuilder` consumes.
- The same web app is shipped inside the Android phone app (`assets/www`).

---

## Emby for Android 3.5.72 (`com.mb.android`)

### 1. Architecture map
- **A WebView around the Emby web app.** Not Cordova and not Capacitor: Emby wrote its own shell (`com/mb/android/webviews/NativeWebView.java`, `MySystemWebView*.java`). The web app is in `jadx/resources/assets/www` (878 files, same tree as the server's `dashboard-ui`).
- `MainActivity.java` (1,832 lines) registers about 16 JavaScript bridges with `addJavascriptInterface`: `NativeIapManager`, `AndroidVlcPlayer` (now backed by ExoPlayer — the name is a leftover from a libVLC era), `AndroidSync`, `AndroidCredentialManager`, `AndroidFileRepository`, `AndroidLocalDatabase`, `AndroidChromecast`, `CodecCapabilities`, `AndroidWakeOnLan`, `AndroidCameraRoll` and more.
- Kotlin coroutines are present; most app code is Java. Room is used for the offline database (`sync/data/database/LocalItemDao_Impl.java`).
- 184 app classes; the rest is libraries.

### 2. Playback pipeline
- **Engine.** AndroidX **Media3 1.8.0** (`androidx/media3/.../ExoPlayerLibraryInfo`), driven from `media/LocalPlaybackExoPlayer.java` (3,105 lines) and `PlaybackManager.java`.
- **Media3 is forked (inferred).** The bundled `decoder/ffmpeg` package contains `FfmpegExtractor`, `FfmpegExtractorJni` and `FfmpegVideoDecoder`, which are not in stock Media3. Native libs: `libffmpegJNI.so`, `libffmpegSubJNI.so`, full FFmpeg `.so` set, `libdav1d.so`, `libflacJNI.so`, GnuTLS/nettle/gmp.
- **Subtitles.** libass renderer (`libass_renderer.so`, `com/google/android/exoplayer2/ext/libass/LibassRenderer.java` — an ExoPlayer 2 package name kept inside a Media3 app) and an FFmpeg subtitle renderer (`ext/ffmpegsubtitles`).
- **Capability reporting.** `media/MediaCodecCapabilities.java` answers the web app's questions (AV1, HEVC, HEVC Main10, max H.264 level). The web app then builds the profile and the **server decides**.
- **HDR/DV.** `media/Display/DisplayHelper.java` and `UhdHelper.java` read the display's HDR types. Dolby Vision extraction is switched on with a dual-layer workaround (`Util.needsDualLayerDolbyVisionWorkaround`).
- **Refresh rate.** `UhdHelper` (Amazon's Fire TV sample helper) sets `preferredDisplayModeId` through reflection.

### 4. Data & sync
- Downloads use ExoPlayer's `DownloadService` (`download/exo/ExoDownloadService.java`, `CustomCacheEvictor`) plus a system-download path (`webviews/SystemDownloadHandler.java`). `AppSyncWorker` and `CameraUploadWorker` run in WorkManager.

### 5. Monetisation & gating
- `iap/IapManager.java` exposes store prices and "is purchased" checks to JavaScript; products are a one-time unlock plus Premiere weekly/monthly subscriptions (`tv/emby/iap`). The paywall logic itself sits in the web app (`registrationservices`).
- Firebase Messaging for push; the Firebase analytics connector stub is present, but no full analytics SDK was found.

### 7–8. Flaws / ideas
- Avoid: a wide JS-to-native surface, including a credential manager, exposed to a page that can also load server-supplied plug-in pages. Avoid: legacy names (`AndroidVlcPlayer`, `exoplayer2.ext.libass`) that hide what really runs.
- Borrow (concept): native player + native capability probe behind a thin, typed bridge, with the decision still made by one shared engine.

---

## Emby for Android TV 2.5.03g (`tv.emby.embyatv`)

### 1. Architecture map
- **Native Java Leanback app**, separate codebase from the phone app. 635 app classes in `tv/emby/embyatv` and the old `mediabrowser/apiinteraction` client (`ApiClient.java`, 1,540 lines). This is the codebase Jellyfin's Android TV app forked in 2018.
- Big UI classes: `presentation/CardPresenter.java` 3,840 lines, `util/Utils.java` 3,511, `itemhandling/ItemRowAdapter.java` 3,186, `playback/CustomPlaybackOverlayFragment.java` 2,841.

### 2. Playback pipeline
- **ExoPlayer 2.18.7** (the pre-Media3 library, end-of-life), plus a fallback to Android's own `VideoView` ("native mode") and an external-player activity.
- Only `libass` and an FFmpeg **subtitle** JNI ship; no FFmpeg audio/video decoders.
- `util/ProfileHelper.java` builds the device profile in Java. `PlaybackController.java` changes the profile on retries: after two failures it forces AAC stereo; variable-speed playback also forces AAC stereo.
- A `setMpvOptions` profile path exists, but `useMpv` is hard-wired to `false` (`PlaybackController.java`, `MediaManager.java`) — dead code.
- Refresh-rate switching via the same `UhdHelper`; `playback/HdrOverlayDimming.java` dims the UI over HDR video.

### 5. Gating
- `validation/AppValidator.java` calls the same `mb3admin.com` registration and device-validation endpoints as the server, and checks store purchases; `UnlockActivity` shows the paywall. A hard-coded key string exists in `AppValidator`.

### 8. Lesson
- Two Android codebases (WebView phone, native TV) on two player generations is exactly the drift we want to avoid.

---

## Emby Theater 3.0.21 (Linux deb)

### 1. Architecture map
- **Electron 9.4.4** (`opt/emby-theater/electron/version`). The app is **not packed in an asar**; it is a plain folder at `electron/resources/app/` and is identical to `src/MediaBrowser_emby-theater-electron/` except for the platform `libmpv` folders and lock file.
- **UI is remote.** `main.js` `getAppBaseUrl()` loads a hosted web app from an Emby-owned `tv.` domain, not a bundled copy.
- **Bridge.** No IPC or preload script. Native features are exposed as custom URL schemes registered with `protocol.registerStringProtocol`: `electronapphost`, `electronfs`, `electronserverdiscovery`, `electronwakeonlan`, `electronrefreshrate`, `electroncec`, plus `electronfile`. The page calls these URLs to run native code.
- **Security posture.** The launcher script runs Electron with `--no-sandbox`; `main.js` also appends `no-sandbox`, sets `webSecurity: false`, `sandbox: false` and `plugins: true`. A remote page with web security off is a serious risk.

### 2. Playback
- mpv is loaded as a **PPAPI (Pepper) plug-in** (`register-pepper-plugins`, MIME `application/x-mpvjs`, `resources/app/libmpv/x64/mpv-linux-x64.node`). The web player (`plugins/mpvplayer/video.js`, `plugins/libmpv.js`) inserts an `<embed>` and talks to mpv with `postMessage` property/command messages.
- The deb ships **libmpv 0.38.0** (newer than the 0.35.1 users reported on Windows) with FFmpeg linked in (VA-API encoders visible), plus a standalone `bin/mpv`.
- Refresh-rate switching and HDMI-CEC are native modules behind the custom schemes.
- **Size.** 660 MB installed: 348 MB of bundled Intel/AMD GPU drivers and OpenCL (`extra/`), 161 MB Electron, 94 MB libs.

### 7–8. Flaws / ideas
- PPAPI removal in Chromium froze the app on Electron 9; this is the clearest "framework trap" in the group.
- Avoid: remote UI + web security off + no sandbox. Avoid: bundling GPU drivers.

---

## Jellyfin Server 12.4 (source `src/jellyfin_jellyfin/`)

### 1. Architecture map
- C# on .NET 10. ASP.NET Core MVC controllers (`Jellyfin.Api/Controllers`, 60 files) and Microsoft's built-in DI (`ApplicationHost.RegisterServices` uses `IServiceCollection.AddSingleton`). `ApplicationHost.cs` shrank to 1,076 lines.
- **Inherited vs rewritten — measured.** Comparing file names in my Emby decompile with Jellyfin source:
  - `MediaBrowser.Controller`: 183 of Jellyfin's 387 names also exist in Emby.
  - `MediaBrowser.Model`: 183 of 307.
  - `Emby.Server.Implementations`: 53 of 156 (Jellyfin moved much of it to `Jellyfin.Server.Implementations` and `src/*`).
  - `Emby.Naming`: 25 of 48.
  - Overall 593 identical class names, including every core manager interface (`ILibraryManager`, `ISessionManager`, `IMediaSourceManager`, `IProviderManager`, `IUserDataManager`, `ILiveTvManager`) and core types (`BaseItem`, `Folder`, `EncodingJobInfo`, `StreamBuilder`, `DeviceProfile`, `HdHomerunManager`, `TimerManager`, `ItemDataProvider`).
- **Rewritten by Jellyfin:** HTTP layer (controllers + Swashbuckle OpenAPI), DI, database (EF Core), plug-in loader, auth policies (`Jellyfin.Api/Auth/*Policy`), trickplay, media segments, SyncPlay, QuickConnect, backups, lyrics.
- **Still inherited:** item model and managers, metadata provider framework (`*MetadataService` per type), naming/resolvers, live TV, session model, `StreamBuilder`, encoding job model.

### 2. Playback pipeline
- Decision: `MediaBrowser.Model/Dlna/StreamBuilder.cs`, now **2,493 lines** (it grew; Emby's is 1,715). Clients send a profile; server decides.
- `DeviceProfile.cs` was slimmed to 71 lines (Emby: 202) after Jellyfin moved DLNA to a plug-in; the DLNA-era structure (`DirectPlayProfile`, `CodecProfile`, `ProfileCondition`, `TranscodingProfile`, `SubtitleProfile`) remains the only capability language.
- Command building: `MediaBrowser.Controller/MediaEncoding/EncodingHelper.cs`, **8,093 lines**, 103 public methods, 287 mentions of hardware back-ends (VA-API, QSV, NVENC, VideoToolbox, AMF, RKMPP, Vulkan, OpenCL). It builds FFmpeg strings by hand.
- HLS controllers: `DynamicHlsController.cs` 2,097 lines; segmenting helpers in `src/Jellyfin.MediaEncoding.Hls`, keyframe extraction in `src/Jellyfin.MediaEncoding.Keyframes`.
- **Trickplay.** `Jellyfin.Server.Implementations/Trickplay/TrickplayManager.cs` generates JPEG **tile sheets** at several widths, stored beside media or in data, tracked in a `TrickplayInfos` table. Cleaner and more web-friendly than Emby's BIF files.

### 3. Server/API surface
- **Auth.** `Jellyfin.Server.Implementations/Security/AuthorizationContext.cs` still accepts `X-Emby-Authorization`, `X-Emby-Token`, `ApiKey` and `api_key` query strings, and the `MediaBrowser` scheme name (behind `EnableLegacyAuthorization`). Device tokens are `Guid.NewGuid().ToString("N")` (`Entities/Security/Device.cs`), with no expiry.
- **EF Core schema** (`src/Jellyfin.Database/Jellyfin.Database.Implementations/JellyfinDbContext.cs`, 114 migration files):
  - Live tables: `BaseItems`, `AncestorIds`, `ItemValues` + `ItemValuesMap`, `MediaStreamInfos`, `AttachmentStreamInfos`, `Peoples` + `PeopleBaseItemMap`, `LinkedChildren`, `BaseItemProviders`, `BaseItemImageInfos`, `Chapters`, `UserData`, `TrickplayInfos`, `MediaSegments`, `KeyframeData`, users/permissions/preferences, devices, API keys, activity log.
  - `BaseItemEntity` has 97 properties, a **string `Type`** and a **`Data` text column holding the whole item as JSON** (`Item/BaseItemMapper.cs` serialises the DTO into it). This is the old Emby `TypedBaseItems` design carried into EF Core.
  - A fully normalised "library" model (`Movie`, `Episode`, `Series`, `MediaFile`, `Release`, `Metadata` tables) exists in the source but is **commented out** in the context — a redesign that never shipped.
  - Locking: `DbConfiguration/DatabaseLockingBehaviorTypes` (NoLock, Optimistic, Pessimistic) — app-level locks to cope with SQLite write contention.
- **Plug-ins.** `Emby.Server.Implementations/Plugins/PluginLoadContext.cs`: one **collectible `AssemblyLoadContext` per plug-in** with an `AssemblyDependencyResolver`; `meta.json` with `targetAbi` checked in `PluginManager.cs`; plug-ins can register services through `IPluginServiceRegistrator`. Better than Emby, still in-process.
- **Metadata providers** are compiled into `MediaBrowser.Providers/Plugins/` (TMDb, OMDb, MusicBrainz, AudioDb, StudioImages). A hard-coded TMDb API key exists in `Tmdb/TmdbUtils.cs` and an AudioDb key in `AudioDbArtistProvider.cs` (both public in source).
- **Live TV** moved to `src/Jellyfin.LiveTv` but keeps Emby's structure: `Timers/ItemDataProvider.cs` reads and rewrites the whole JSON array on each change; HDHomeRun + M3U tuners; `SharedHttpStream`.

### 5. Gating / telemetry
None. No licence checks, no telemetry endpoints found.

### 7. Tech debt
- God classes: `EncodingHelper` 8,093, `LibraryManager` 4,234 (bigger than Emby's), `BaseItem` 3,124, `SessionManager` 2,285, `Folder` 2,125, `ImageController` 2,090.
- Emby-era names in public headers and assembly names keep old clients working but freeze the protocol.

---

## Jellyfin Media Player 1.12.0 (binary) and jellyfin-desktop 2.0.0-dev (source)

Note: both `src/jellyfin_jellyfin-media-player` and `src/jellyfin_jellyfin-desktop` in the cache hold the same 2.0.0-dev tree, so 1.12 details come from the macOS binary and 2.0 details from source.

### 1. Architecture map
- C++ Qt app, a fork of Plex Media Player (`src/KonvergoPCH.h`, `src/core/ComponentManager.cpp`). Components register with `ComponentManager` and are exposed to the page as Qt WebChannel objects.
- The window is QtWebEngine (`src/ui/webview.qml`). It loads **jellyfin-web from the user's server**; only a small helper folder ships (`Resources/web-client/extension/`: `nativeshell.js`, `mpvVideoPlayer.js`, `mpvAudioPlayer.js`, input and update plug-ins, a server-picker page).
- **Web bridge.** `native/nativeshell.js` opens `new QWebChannel(qt.webChannelTransport)`, then defines `window.NativeShell` and `NativeShell.AppHost` — the hook jellyfin-web looks for. jellyfin-web then swaps its HTML player for `mpvVideoPlayer.js`, which calls `window.api.player.*` on the C++ side.

### 2. Playback
- `src/player/PlayerComponent.cpp` (1,660 lines) owns libmpv. 2.0 renders through MpvQt (`MpvVideoItem.cpp` sets `vo=libmpv` and forces `gpu-api=opengl`; `OpenGLDetect.cpp` sets `gpu-hwdec-interop=auto`). A Raspberry Pi `vo=rpi` path remains.
- **Device profile.** `nativeshell.js getDeviceProfile()` direct-plays all audio, photo and video with **no container or codec limits**; the only conditions are on `VideoRangeType` (DOVI, HDR) and a resolution/bit-depth cap when HDR is not allowed. Transcode fallback is HLS/TS.
- **Refresh rate.** The 1.12 binary has a `DisplayManager` with `RefreshMatch` logic and `refreshrate.auto_switch` / `avoid_25hz_30hz` settings; switching only happens in fullscreen with a known frame rate.

### 7–8. Flaws / ideas
- Avoid: server-hosted UI makes the client's behaviour change on server upgrade, and the shim must track jellyfin-web internals.
- Borrow: when the player is mpv-class, send a near-empty "play anything" profile and let the server only gate HDR and bandwidth.

---

## Emby vs Jellyfin: how far they diverged

| Area | Emby 4.10 | Jellyfin 12.4 | Verdict |
|---|---|---|---|
| Runtime | .NET 6 (EOL) | .NET 10 | Jellyfin modernised |
| HTTP/routing | Own ServiceStack-style router over Kestrel, DTO routes, own OpenAPI | ASP.NET Core controllers, Swashbuckle | Jellyfin rewrote |
| DI | SimpleInjector, property injection | Microsoft DI, constructor injection | Jellyfin rewrote |
| Database | Raw SQLite, columnised `MediaItems`, int types, STRICT, FTS5, no item JSON blob | EF Core, `BaseItems` with string type + full JSON `Data` | **Emby further ahead** on schema; Jellyfin ahead on migrations tooling |
| FFmpeg command | Demands → plan → per-vendor builder → typed command | One 8,093-line string builder | **Emby rewrote; Jellyfin inherited and grew** |
| Decision engine | `StreamBuilder` 1,715 lines | `StreamBuilder` 2,493 lines | Same design, both |
| Plug-ins | `Assembly.Load(bytes)`, default context | Per-plug-in collectible load context, ABI check | Jellyfin safer; both in-process |
| Auth | Custom header scheme, GUID tokens, `api_key` in URL, no expiry | Same, behind a legacy flag for the scheme name | Inherited by both |
| Live TV | Own TS/DVB parser, many tuner types | Emby-era structure, fewer tuners | Emby invested more |
| Trick-play | BIF files | Tile sheets | Jellyfin cleaner |
| Licensing gate | String feature keys checked against a remote service | None | — |

### Inherited design flaws both still carry
1. **God-object item model.** `BaseItem` (4,217 / 3,124 lines) plus a deep class hierarchy decides storage, DTOs, permissions and playback. `LibraryManager` is 3,600–4,200 lines in both.
2. **DLNA-shaped capability model.** `MediaBrowser.Model.Dlna.DeviceProfile` + `StreamBuilder` is the only way any client (browser, Android, mpv) describes itself. Conditions are string property names and string values. Both apps patch around it on the client (Emby TV forcing AAC stereo on retry; JMP sending "play anything").
3. **Weak tokens.** Opaque GUIDs, no expiry or refresh, accepted in query strings (leak into logs, proxies and history).
4. **In-process plug-ins** discovered by reflection (`GetExportTypes`), sharing the server's runtime and crashing it when they misbehave.
5. **Whole-file JSON persistence** for DVR timers (`ItemDataProvider`).
6. **SQLite write contention handled by app locks** (Emby exclusive locking mode; Jellyfin `PessimisticLockBehavior`).
7. **Legacy protocol names frozen into the API** (`X-Emby-*`, `MediaBrowser` scheme).
8. **Hard-coded third-party API keys** in shipped providers.

---

## Cross-app lessons for our plans

1. **Split the transcode builder the Emby way, from day one.** Model "what must happen" (demands), plan the steps, then pick a per-vendor builder that emits a typed command. Never a single helper class. Affects `plans/01-server.md` §5.5 and tickets SRV-070, SRV-071, SRV-072, SRV-079, SRV-102.
2. **Generate a typed FFmpeg option model from our pinned FFmpeg build.** Invalid flags then fail in CI, and the swappable FFmpeg file (SRV-220) can be checked against the model at start. Affects SRV-220, SRV-004.
3. **Columnised schema, no item JSON blob.** Emby proves the blob can be removed; Jellyfin shows the cost of keeping it. Use integer type IDs, a closure table with distance for ancestry, STRICT tables, FTS5 with diacritic folding. Affects `plans/01-server.md` §5.2, SRV-012, SRV-040, SRV-046, SRV-219.
4. **Design write concurrency up front** (one writer task or queue, short transactions) instead of bolting locks on later. Affects SRV-012, SRV-015, SRV-001.
5. **Replace the DLNA-shaped profile with a structured capability report.** Codecs, profiles, levels, HDR/DV, passthrough and subtitle formats as typed fields, with a shared decision crate and logged reasons. Affects CORE-040, CORE-042, SRV-218, SRV-060, SRV-061.
6. **Let mpv-class clients say "anything" and gate only HDR and bandwidth** (JMP's profile). Affects CORE-040, DSK-020, AND-002.
7. **Short-lived access tokens, refresh tokens, never in URLs.** Use signed, scoped URLs for media segments instead. Affects SRV-035, SRV-006, CORE-024.
8. **Plug-ins out of process** — both servers show in-process loading never gets safe, even with Jellyfin's load contexts. Affects SRV-130, SRV-131, SRV-132, SRV-133 and `plans/01-server.md` §5.11.
9. **One entitlement module, signed tokens verified offline, checked at one policy layer** — not magic strings in every subsystem and every client. Affects CLD-080, CLD-081, SRV-036, PGM-001.
10. **No secrets in shipped binaries.** Push and metadata credentials go through our cloud relay or bring-your-own-key. Affects SRV-051, SRV-059, SRV-006.
11. **Store DVR timers and jobs in the database**, not whole JSON files. Affects SRV-015 and any live-TV epic.
12. **Built-in encoder self-test and diagnostics** (Emby's `ServerTranscodingTestManager`) feed the admin console fix cards. Affects SRV-071, SRV-142, SRV-150.
13. **Trick-play as tile sheets with a table of resolutions** (Jellyfin), not BIF. Affects the server images/trickplay work and WEB player tickets (no exact ticket found; nearest SRV-057).
14. **Desktop shell: bundle and version the UI with the app; keep the sandbox on; use a typed IPC bridge.** Emby Theater (remote UI, web security off, `--no-sandbox`, PPAPI) and JMP (server-hosted UI) show the failure modes. Affects `plans/04-desktop-windows-linux.md`, DSK-001, DSK-002.
15. **One Android codebase on Media3**, with FFmpeg extension shared with libmpv. Emby's WebView phone app on forked Media3 1.8 plus a native TV app on ExoPlayer 2.18 is the drift to avoid. Affects `plans/06-android.md`, AND-001, AND-002, AND-056.
16. **Keep the bridge surface small.** Emby's phone app exposes a credential manager and file repository to page JavaScript. Affects AND-018, APL-017, `plans/02-shared-core.md`.
17. **Do not embed big fonts in core binaries**; fetch or ship fonts as separate assets (Emby's 15.5 MB font in the encoder DLL). Affects SRV-100, SRV-220.
18. **Freeze nothing legacy into the protocol.** Version the API (SRV-007) so we never carry `X-Emby-*`-style names for compatibility.

## Not analysed, and why
- `Emby.Notifications`, `Emby.Drawing*`, `Emby.Photos`, `Emby.LocalMetadata`, `Emby.Server.Connect` internals, and plug-ins other than `MovieDb`, `Emby.Dlna`, `Emby.Webhooks` were listed but not read in depth (time budget).
- Emby's FFmpeg licence (GPL or LGPL build) was not confirmed; the bundle has no licence file for it.
- JMP 1.12 C++ source is not in the cache (both source folders are 2.0.0-dev), so 1.12 internals are inferred from the binary and its JS shim.
- Emby for Windows (WinUI 3) was not available to analyse.
