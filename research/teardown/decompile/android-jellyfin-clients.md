# Decompile pass — Android / Android TV clients for Jellyfin

Scope: Jellyfin for Android 2.7.3, Jellyfin for Android TV 0.11.5 and 0.19.10, Findroid 1.1.0, Wholphin 1.0.9, Fladder 0.11.1, Finamp 0.6.27, Streamyfin 0.55.2.
Method: static reading only. Decompiled builds are under `decomp/android/<app>/jadx/` (Java + resources) and `decomp/android/<app>/apktool/` (only the `.dex` files; apktool did not produce a manifest, so manifests come from `jadx/resources/AndroidManifest.xml`).
Upstream source under `src/` is newer than most shipped builds. Where they differ, the shipped build wins and I say so.
All paths below are relative to `_teardown-cache/`.

## Short answer

No client in this group gets direct play, HDR and passthrough fully right. The **official Android TV app (0.19.10)** and **Wholphin**, which copied its profile code, come closest. They probe the decoders for HDR10, HDR10+ and Dolby Vision support and send the server a real device profile. But both check only the decoder, never the TV it is plugged into. Passthrough is a manual on/off switch, not a probe of the audio output.
**Findroid and Fladder take a shortcut.** They tell the server "I can direct-play anything". Then they rely on libmpv to cope, so the server never transcodes for them. **Streamyfin** uses fixed codec lists written in TypeScript, plus a few native probes.
Every client rebuilds the same Jellyfin playback logic by hand: device profile, PlaybackInfo call, progress reporting, media segments, trickplay, an mpv wrapper and downloads. At least **three separate "libmpv as a Media3 player" wrappers** and **five device-profile builders** exist across these seven codebases.
Framework cost is visible in the builds. Native Kotlin apps cost 10–45 MB. Flutter adds a fixed ~32 MB (`libflutter.so` + `libapp.so`) before any player. React Native/Expo (Streamyfin) ships 85 MB of unshrunk dex, a 14 MB Hermes bundle and three ABIs in one 208 MB APK.

---

## Jellyfin for Android 2.7.3 (`org.jellyfin.mobile`)

### Architecture map
- Kotlin, GPL-2.0. A thin native shell around **jellyfin-web loaded live from the user's server**. The web client is not bundled. `WebViewFragment` loads the server URL (`src/jellyfin_jellyfin-android/.../webapp/WebViewFragment.kt`).
- DI is Koin (`app/AppModule.kt`, `ApiModule.kt`). Native screens (connect, downloads) are Compose; settings and the player are Fragments. Coroutines throughout.
- Two flavours: `libre` and `proprietary`. Only `proprietary` adds Google Cast (`media3-cast`, Play Services) — `app/build.gradle.kts`. The shipped APK is proprietary (Cast receivers in manifest).
- Shipped build: minSdk 21, target 36, Media3 **1.8.0** (dex string `AndroidXMedia3/1.8.0`), R8-obfuscated (`defpackage/`), 9.4 MB dex, one native lib (`libffmpegJNI.so`, 1.4 MB per ABI, 4 ABIs).

### The bridge, and when it hands off to native
- The app intercepts web requests in `JellyfinWebViewClient.shouldInterceptRequest`. When the page loads jellyfin-web's main bundle, it injects `native/injectionScript.js`. That script pulls in `nativeshell.js`, `ExoPlayerPlugin.js`, `ExternalPlayerPlugin.js` and others from APK assets (`decomp/android/jellyfin-android-2.7.3/jadx/resources/assets/native/`).
- Kotlin objects are exposed to JS with `@JavascriptInterface`: `NativeInterface` (device info, fullscreen, media session, downloads, cast), `NativePlayer` (load/pause/seek), `ExternalPlayer`, `MediaSegments` (`bridge/*.kt`).
- The injected `ExoPlayerPlugin.js` registers a web "player". Its `canPlayItem` is true only when **all three** hold: the native player is enabled in settings, the item plays fullscreen, and SyncPlay is off. Only `Video` media goes there. **Music stays in the WebView's HTML5 audio**, mirrored into a native media session through `updateMediaSession` → `RemotePlayerService`.
- Hand-off trick: the JS plugin returns a stub profile named "ExoPlayer Stub" that claims everything direct-plays. The web side therefore asks the server for nothing useful. Native `QueueManager` then **makes a second PlaybackInfo call** with the real profile from `DeviceProfileBuilder` (`player/queue/QueueManager.kt`, `player/source/MediaSourceResolver.kt`).
- It also intercepts the web client's `sessions/capabilities/full` call. It reads the stored credentials out of the page's `localStorage` and posts its own capabilities (`JellyfinWebViewClient.kt`).

### Playback pipeline
- Engine: Media3 ExoPlayer plus Jellyfin's FFmpeg audio-decoder extension. Extension mode is ON or PREFER by setting, and decoder fallback is on (`player/PlayerViewModel.kt`).
- Device profile (`player/deviceprofile/DeviceProfileBuilder.kt`, 358 lines, plus `CodecHelpers.kt`, 272): it walks `MediaCodecList` and intersects the result with **hand-kept parallel arrays**, container → video codecs → audio codecs. A comment warns the arrays must stay the same length.
- **Audio "forced" list**: AC3, EAC3, DTS, TrueHD and PCM are always claimed, whatever the device reports. They are decoded to PCM by the FFmpeg extension. This is decode, not passthrough. No `AudioCapabilities` probe exists.
- **No HDR or Dolby Vision conditions at all** (no `VideoRangeType` anywhere in the module). An HDR file on an SDR phone direct-plays and is not tone-mapped (inferred from the missing conditions).
- Subtitles: SRT, TTML, VTT, PGS and DVB are embedded or external. ASS is direct-played only if the user enables `exoPlayerDirectPlayAss`; otherwise the server burns it in.
- Transcoding target is H.264 in TS/HLS, with the audio list copied from the profile.
- External-player profile: it can hand off to mpv, VLC, MX Player or mpvKt (`<queries>` in the manifest) with a permissive "external" profile (`bridge/ExternalPlayer.kt`).

### Server/API, data, sync
- jellyfin-sdk-kotlin 1.8.x. The web client does most API work. Native code calls only PlaybackInfo, playstate reporting and media segments.
- Downloads are native: Room tables `DownloadEntity`/`DownloadFileEntity`, a WorkManager `DownloadWorker` with a foreground data-sync notification, and HTTP `Range` resume in `FileDownloader.kt`. Wi-Fi/mobile/roaming policy lives in `DownloadMethod.kt`. The web UI starts them through `NativeInterface.downloadFiles` (item IDs only).
- Android Auto / media browse runs through `sessionbrowser/LibraryService` (a MediaBrowserService). It browses the library natively, separate from the WebView.

### Monetisation, telemetry
- None. The only Google transport classes come from the Cast SDK.

### Libraries / licences
- Media3 1.8.0 (Apache-2.0), Jellyfin FFmpeg decoder extension (FFmpeg, LGPL or GPL depending on build; not checked), Koin, Coil 3, Room, Cast SDK (proprietary, flavour-gated).

### Quality signals
- Small and clean: ~16.5k lines of first-party Kotlin.
- Two UIs, two profile sources (web's and native's) and two audio paths (HTML5 for music, ExoPlayer for video). The same item can behave differently depending on which path picks it up.
- Injecting a native bridge into JavaScript served by a remote server is a trust risk. Any script on that origin can call `openUrl`, `downloadFiles` and cast actions (inferred; no origin check seen beyond the server URL).

### Flaws to avoid / ideas to borrow
- Avoid: a "stub profile, then a second PlaybackInfo" hand-off. It doubles the round-trips and hides why a file transcodes.
- Avoid: claiming codecs you only *decode* as if you could *pass them through*.
- Borrow (concept): `<queries>` for known external players, with a dedicated external-player profile.
- Borrow (concept): resumable Range downloads under WorkManager with a foreground data-sync service.

---

## Jellyfin for Android TV 0.11.5 vs 0.19.10 (`org.jellyfin.androidtv`)

### Architecture map — two eras
| | 0.11.5 (2021-era) | 0.19.10 (2025–26) |
|---|---|---|
| Language | Java: 203 app classes, only 7 Kotlin | Kotlin-first: upstream 459 `.kt` vs 36 `.java` files |
| UI | Leanback only (`androidx.leanback`, Activities + `BrowseFragment` subclasses) | Hybrid: 64 classes still use Leanback, 171 use Compose; no `androidx.tv` (own TV theme) |
| DI | None. `TvApp` singleton holds API client, prefs and logger | Koin (`di/AppModuleKt`, `PlaybackModuleKt`, …); legacy Java reaches in via `KoinJavaComponent.get` |
| API client | Legacy Java `org.jellyfin.apiclient` | jellyfin-sdk-kotlin (`org.jellyfin.sdk`) |
| Players | **libVLC 3.0.11** (38.5 MB `libvlc.so` per ABI) **+ Amazon's ExoPlayer fork 2.11.3** (`AmznExoPlayerLib/2.11.3` in `ExoPlayerLibraryInfo`) | Media3 **1.8.0** + `libffmpegJNI.so` (1.4 MB); new modular `org.jellyfin.playback.*` engine behind a flag |
| Crash reports | ACRA to a third-party hosted collector (`TvApp` annotation) | ACRA to the user's own Jellyfin server (upstream `telemetry/TelemetryService.kt`) |
| APK | 79 MB (native libs ×4 ABIs ≈ 164 MB uncompressed) | 21 MB; 40 MB dex, **shipped unobfuscated** (full class names; upstream `master` now enables R8 — inferred to be after 0.19.10) |

### Playback pipeline — 0.11.5
- `PlaybackController.java` (1,261 lines) **builds two device profiles and requests PlaybackInfo twice per play**: one profile for VLC (`ProfileHelper.setVlcOptions`), one for ExoPlayer (`setExoOptions` + `addAc3Streaming`).
- It then chooses the engine with **one huge boolean expression**. The inputs are: user setting, prior VLC error, play method (transcode → VLC), AC3/TrueHD bitstream prefs, DTS prefs, Android 6+ checks, and **device-model hacks** (`DeviceUtils.isFireTvStick()` plus width ≥ 1000 → VLC, `isFireTv`, `isShield`, `isNexus`, `isBeyondTv`).
- Subtitles in the base profile: ASS, SSA and PGS are always burned in (`Encode`); the VLC profile embeds them.
- Refresh-rate switching was a pref gated on Android 6.

### Playback pipeline — 0.19.10
- Video still runs through the **legacy Java `ui/playback/PlaybackController.java` + `VideoManager.java` + `CustomPlaybackOverlayFragment.java`** (≈1,366 / 677 / 1,347 lines upstream).
- The new pluggable `playback/` module (core, jellyfin, media3 plugins; `PlaybackManager`, `MediaStreamResolver`, `PlaySupportReport`) is **off for video by default**: pref `playback_new` = false in `preference/UserPreferences.java`. It is a half-finished migration shipping beside the old stack.
- Device profile: `util/profile/DeviceProfileKt.java` (876 decompiled lines) uses the SDK's `buildDeviceProfile` DSL. Inputs are `MediaCodecCapabilitiesTest` (AVC/HEVC/AV1 levels, Main10, VC-1, max resolution, and HDR10 / HDR10+ / DV / DV-EL **decoder** support), max bitrate, an AC3 toggle, downmix, and ASS/PGS direct-play toggles.
- HDR is excluded per codec through `VideoRangeType` conditions (DOVI, DOVI_WITH_HDR10, HDR10_PLUS …), plus a model blocklist `KnownDefects.hevcDoviHdr10PlusBug`.
- **Gap:** `MediaCodecCapabilitiesTest` holds a `Display`, but the HDR checks only ask the decoder. Whether the **TV** can show HDR is never checked (no `HdrCapabilities` call found).
- Passthrough: `ac3Enabled` (default **on**) simply adds or removes AC3/EAC3 from the list. DTS and TrueHD are always listed. No audio-output probe feeds the profile; `AudioCapabilities` appears only in `DeviceProfileReportKt`, a diagnostics report.
- Refresh-rate switching: `RefreshRateSwitchingBehavior`, default **DISABLED**, implemented inside legacy `PlaybackController` and `preferredDisplayModeId` writes in the overlay fragment.
- No libass in 0.19.10 (no `libass.so`). Upstream master later adds `ass-media`.
- Upstream master is ahead of 0.19.10 (split `profile/codec/*CodecCapabilities.kt`, `audioPassthrough.kt` with an AUTO bitstream mode, HDR override prefs). The official app is moving toward probe-based passthrough, but the 0.19.10 build does not have it.

### Server/API, data
- jellyfin-sdk-kotlin; websocket via `PlaySessionSocketService`; TV provider channels (`WRITE_EPG_DATA`); Live TV guide.
- No downloads (TV).

### Quality signals
- 0.11.5 → 0.19.10 is a slow strangler migration (new code grows around the old until the old can be removed). The engine swap (VLC → Media3) cut the APK 74%.
- The UI and playback rewrites are still not finished: Leanback and Compose live side by side, and two playback stacks ship.
- `KoinJavaComponent.get` calls from Java show a service locator (code that fetches its own dependencies from a global registry instead of receiving them), not real injection, in the oldest code.

### Flaws to avoid / ideas to borrow
- Avoid: choosing the engine by device model name (0.11.5 `DeviceUtils`). Probe capability instead.
- Avoid: HDR decisions from decoder support alone. On Android TV the display/HDMI sink decides.
- Avoid: two playback stacks living in parallel for years.
- Borrow: `DeviceProfileReportKt`, a dump of the capability probe that can go into bug reports. This maps directly to `AND-073` "Report a problem".
- Borrow: crash reports sent **to the user's own server** (ClientLog API), not a vendor.

---

## Findroid 1.1.0 (`dev.jdtech.jellyfin`)

### Architecture map
- Kotlin, GPL-3.0, Jetpack Compose with type-safe navigation routes (`MovieRoute`, `ShowRoute`, …), **Hilt** DI (`DaggerBaseApplication_HiltComponents_SingletonC`), Room (`database/ServerDatabase`, auto-migrations 2→8), WorkManager.
- Gradle modules upstream: `core`, `data`, `player/core`, `player/local`, `settings`, `setup`, `modes/film`, `app/phone`, `app/tv`. The F-Droid 1.1.0 APK is the **phone** app only (no Leanback feature; minSdk 28, arm64 only).
- R8-obfuscated; 9.8 MB dex.

### Playback pipeline
- **Device profile is a deliberate lie.** `JellyfinRepositoryImpl.getMediaSources` posts PlaybackInfo with a profile literally named "Direct play all". It has no direct-play, codec or transcoding profiles, a 1 Gbit/s cap and SRT/ASS external subtitles (confirmed in dex strings).
- Streams always use `getVideoStreamUrl(static = true)`. **The server is never asked to transcode.** Anything the active engine cannot decode simply fails.
- Engines: Media3 **1.10.1** with the FFmpeg extension (extension mode ON, tunneling enabled upstream), or **libmpv** chosen by a user pref (`pref_player_mpv`, default off). Defaults are `vo=gpu-next`, `hwdec=mediacodec`, `hwdec-codecs` limited to the common codecs.
- `MPVPlayer` implements Media3's `Player` interface (it extends `BasePlayer`; 1,659 lines upstream). The UI, MediaSession and trickplay code can then treat both engines the same.
- Native: libmpv **v0.41.0** + FFmpeg **n8.1** built with `--enable-gpl --enable-libdav1d --enable-mediacodec --enable-mbedtls`, from the author's Maven artifact `dev.jdtech.mpv:libmpv:1.0.0`. Media libs ≈ 24 MB on arm64.
- HDR/DV: shown only as UI badges (`VideoMetadataParser`). There is no HDR logic in the decision.
- Refresh rate: mpv path calls `setFrameRate` (upstream `MPVPlayer.kt`).

### Data & sync
- Downloads use the **Android system `DownloadManager`** (`utils/DownloaderImpl.java`), not an in-app downloader. Metadata, sources, segments and trickplay go into Room. Offline mode has its own `JellyfinRepositoryOfflineImpl`.
- Watch-state sync: offline edits set `toBeSynced = 1` on `userdata` rows. A WorkManager `SyncWorker` pushes them when online.
- `MpvCleanupWorker` and `ImagesDownloaderWorker` are background helpers.

### Monetisation / telemetry
- None found.

### Flaws to avoid / ideas to borrow
- Avoid: "direct play all". It moves every compatibility problem onto the device and wastes the server's transcoder.
- Avoid: GPL FFmpeg inside an app you may want under a different licence.
- Borrow (concept): wrap libmpv behind the **same player interface as the primary engine**, so the rest of the app is engine-blind. This maps to `AND-053` PlaybackEngine interface.
- Borrow (concept): a dirty-flag offline queue (`toBeSynced`) plus a sync worker. That is the simple ancestor of our HLC log (`CORE-033`).

---

## Wholphin 1.0.9 (`com.github.damontecres.wholphin`)

### Architecture map
- Kotlin, GPL-2.0, **Compose for TV** (`androidx.tv` foundation 1.0.0, material 1.1.0-alpha01), Navigation 3, Hilt, Room, Proto DataStore for preferences, WorkManager. 413 Kotlin files upstream; ~93k lines including UI.
- Large **service layer** (`services/`): `DeviceProfileService`, `PlayerFactory`, `RefreshRateService`, `StreamChoiceService` (738 lines), `TrailerService`, `ThemeSongPlayer`, `ScreensaverService` + `WholphinDreamService`, `SeerrService` (request integration), `UpdateChecker`.
- Shipped: target 37, minSdk 23, arm64, Media3 **1.11.1**, R8-obfuscated (most code in `defpackage/`), 12.7 MB dex.

### Playback pipeline
- Engines: ExoPlayer + FFmpeg (`libffmpegJNI`) + dav1d (`libdav1dJNI`) + libass (`libass.so`, `libasskt.so`), **or** libmpv v0.41.0 (GPL FFmpeg, same build flags as Findroid). mpv code lives in a separate repo (`wholphin-extensions`); the open repo ships a compile-only stub (`wholphin-mpv-stub/`).
- **Automatic engine choice**: backend `PREFER_MPV` picks ExoPlayer when the file is HDR, or 4K with mpv software decode; otherwise it picks mpv (`ui/playback/PlaybackViewModel.kt`). Present in 1.0.9 (`PREFER_MPV` in dex strings). It is the only client here that picks the engine per file.
- Device profile: `util/profile/` is **copied from jellyfin-androidtv** (its README says so). `DeviceProfileUtils.kt` shares **~63% of its normalised lines** with jellyfin-androidtv's current `deviceProfile.kt` (my line-diff, `scratchpad/android-jellyfin/sim.py`). A separate fixed `mpvDeviceProfile` is used for mpv and still carries a TODO for bitrate caps (`util/mpv/MpvDeviceProfile.kt`).
- The profile is cached and rebuilt only when its config changes (bitrate, overrides, server ≥ 10.11) in `DeviceProfileService`. It is built on a background dispatcher because codec probing is slow.
- HDR: decoder probe, as in the official app, plus user HDR override modes. Prefs seen in 1.0.9 strings: DV-EL direct play, "prefer DV over HDR10+", tonemapping. Upstream after 1.0.9 adds **Dolby Vision profile 7 → 8.1 RPU rewrite on the device** (`exoplayerhdrutils`, a libdovi JNI wrapper) and a `BitstreamFilteringCodecAdapterFactory`. Neither is in 1.0.9 (no `libdovi`).
- Passthrough: AC3 on/off override plus an experimental "prefer AC3 for surround". It does not probe the audio sink.
- Refresh rate: `RefreshRateService` (239 lines). It picks a `Display.Mode` matching the stream's resolution and real frame rate, listens for display changes, and resets on exit.

### Data
- No downloads.
- Recommendations go to the Android TV home through `tvprovider` (EPG permissions), plus Next Up/Suggestions workers.

### Monetisation / telemetry
- ACRA crash reports go **to the user's Jellyfin server** via `clientLogApi` (`util/CrashReportSenderFactory.kt`).
- Self-update from GitHub: `UpdateChecker` plus the `REQUEST_INSTALL_PACKAGES` permission.

### Flaws to avoid / ideas to borrow
- Avoid: copying another client's profile code. Two GPL forks now drift independently.
- Avoid: a second hand-written profile for the fallback engine with TODOs in it.
- Borrow: **per-file engine selection** (rule-based, logged). This maps to `AND-053`/`AND-058`.
- Borrow: a cached, config-keyed profile service.
- Borrow: one `RefreshRateService` owned by the playback layer (`AND-059`).
- Borrow: on-device DV P7→8.1 conversion as a fallback to the server path (`CORE-044`, `SRV-003`).

---

## Fladder 0.11.1 (`nl.jknaapen.fladder`)

### Architecture map
- **Flutter** (Dart), GPL-3.0. One codebase for Android, Android TV (`leanback` feature declared), iOS, desktop and web.
- Dart packages seen in `libapp.so` strings: riverpod (state), auto_route (navigation), drift + sqlite3 (DB), chopper (HTTP), dart_mappable/freezed (models), media_kit + media_kit_video, fvp, chewie, background_downloader, flutter_cache_manager, extended_image, webview_flutter, local_auth, markdown, and highlight (a syntax highlighter, 197 references).
- The API client is **generated from Jellyfin's OpenAPI**. `lib/jellyfin/jellyfin_open_api.swagger*.dart` totals 97k lines and 3.3 MB of Dart. It is compiled into the 21.6 MB `libapp.so`.
- The Android native side is real Kotlin/Compose: `VideoPlayerActivity`, `player/ExoPlayer.kt`, `RefreshRateHelper.kt`, `LeanBackCheck.kt`, talking to Dart through **Pigeon** (a code generator for typed Flutter↔native messages; `api/VideoPlayerHelper.g.kt`, `PlayerSettingsHelper.g.kt`).
- Shipped: minSdk 24, target 37, Media3 1.8.0, R8 on the Java side.

### Playback pipeline
- **Three engines ship in one APK**: `PlayerOptions.libMPV` (media_kit), `libMDK` (fvp), `nativePlayer` (Media3 in a separate Compose activity). On Android TV (`leanBackMode`) only the native player is offered. On phones the default is libmpv (`lib/models/settings/video_player_settings.dart`).
- **Three FFmpeg copies** on arm64. `libmpv.so` (15.4 MB) statically contains FFmpeg 6.0 (Lavc60, mpv `v0.36.0-…-dirty`). `libffmpeg.so` (7.9 MB, Lavc63, "avbuild") serves libmdk. `libffmpegJNI.so` (1.4 MB) serves Media3. Media libs total ≈ 29 MB.
- **libmdk is a commercially licensed SDK.** `libmdk.so` contains licence-key checks ("mdk license key…"). Free use has terms. This is a licensing flag for anyone copying the stack.
- Device profile: on native platforms `defaultProfile` sends **direct-play everything** (video and audio type only, no codec lists) plus an H.264/AAC TS transcode fallback and external subs (`lib/profiles/default_profile.dart`, 44 lines). Web gets a real 269-line profile.
- HDR/passthrough: no profile logic. The native player checks `AudioCapabilities`/HDR only in `RefreshRateHelper.kt`, at play time. Tunneling is a user pref (default off). ASS uses `ass-media` in the Media3 activity.

### Data & sync
- Offline "sync" uses background_downloader + drift tables (`lib/providers/sync_provider.dart`, `models/syncing/*`).
- It can **download transcoded copies** using a separate download profile (`transcode_download_model.dart`, `transcode_music_download_model.dart`).

### Size drivers (arm64 APK 78 MB)
- Native libs 65 MB: Flutter engine 10.5 MB + Dart AOT 21.6 MB + media ≈ 29 MB + sqlite 1.4 MB.
- Assets 12.7 MB: a 6.2 MB subtitle font (`mp-font.ttf`), plus **3.4 MB of Affinity design source files** (`fladder_icon.afphoto`, `.afdesign`) shipped by mistake in `flutter_assets/assets/`.

### Flaws to avoid / ideas to borrow
- Avoid: three engines and three FFmpeg builds. Every engine multiplies test surface and size.
- Avoid: a direct-play-everything profile.
- Avoid: shipping design source files in release assets (needs an asset allowlist in CI).
- Borrow: a **generated API client** from the server's OpenAPI. Our own server should publish one spec so clients never hand-write DTOs.
- Borrow: Pigeon-style typed native bridges. A UniFFI-shaped (Rust bindings generator) boundary gives the same discipline (`AND-003`).

---

## Finamp 0.6.27 (`com.unicornsonlsd.finamp`)

### Architecture map
- **Flutter**, MPL-2.0, music only. Packages: hive (key-value DB), riverpod/provider, get_it (service locator), chopper (hand-written Jellyfin API in `jellyfin_api.dart`, not generated), flutter_downloader (hunghd), just_audio, audio_service, infinite_scroll_pagination.
- Shipped 0.6.27 is old: target 34, minSdk 21, **ExoPlayer 2.18.7** (pre-Media3) under just_audio. Three ABIs. The APK is 37 MB, but only 2.6 MB of dex; it is almost all Flutter (`libapp.so` 13.7 MB + `libflutter.so` 10.3 MB per ABI).
- Upstream `main` (1.0.1) has moved to background_downloader, a just_audio fork, `just_audio_media_kit` on desktop, CarPlay and Android Auto helpers, and Discord RPC (`src/finamp-app_finamp/lib/services/`).

### Playback pipeline
- Audio only. The server transcodes only if the user enables "Enable Transcoding" and picks a bitrate (strings in `libapp.so`). There is no codec probe.
- Playstate is reported to `/Sessions/Playing`, `/Progress` and `/Stopped`.
- Background playback: `com.ryanheise.audioservice.AudioService` (foreground media service).

### Data & sync
- Offline-first. Downloads are tracked in hive. A download is not playable until all of its files are complete. The app keeps a per-location download list and has a deleted-by-user check (strings `DownloadsHelper`, "Download is not complete…").
- Upstream adds `offline_listen_helper.dart` (listens logged offline, sent later) and **transcoded downloads per profile** (`DownloadProfile(transcodeCodec: …)` in `downloads_service.dart`).

### Flaws to avoid / ideas to borrow
- Avoid: a forked core audio library pinned to a git URL (upstream `pubspec.yaml`). It shows the stock engine lacked gapless/queue features the app needed.
- Borrow: offline listen logging with later scrobble.
- Borrow: per-download transcode profiles for music (`CORE-074`).

---

## Streamyfin 0.55.2 (`com.fredrikburmester.streamyfin`)

### Architecture map
- **React Native via `react-native-tvos` 0.86 + Expo SDK 57**, TypeScript, MPL-2.0. One codebase for phone, tablet, Android TV and tvOS.
- JS bundle: `assets/index.android.bundle`, **Hermes bytecode v98, 14 MB**.
- State: jotai atoms + TanStack Query (persisted through MMKV). Routing: expo-router. Styling: nativewind/Tailwind. API: `@jellyfin/sdk` (TS) + axios.
- Native Expo modules written in-house (`src/streamyfin_streamyfin/modules/`): `mpv-player`, `exoplayer-player`, `background-downloader`, `wifi-ssid`, `tv-recommendations`, `tv-search`, `tv-user-profile`, `top-shelf-cache`, `glass-poster`, `hero-carousel`, `system-volume`.
- First-party code ≈ 187k lines (TS/TSX + 20k Kotlin + 17k Swift), with ≈ 58k lines in player/profile/subtitle files.
- **Expo OTA updates are enabled**. `app.config` has an `updates.url` on `u.expo.dev` with `runtimeVersion` policy `appVersion`. JS can change after install without a store review.

### Playback pipeline
- Engines: **libmpv** (default everywhere), ExoPlayer (opt-in, Android TV only: `isExoPlayerSupported` in `utils/atoms/settings.ts`), and a "Native" fully native chrome mode.
- The Android libmpv is **byte-identical to Findroid's** (`cmp` of `lib/arm64-v8a/libmpv.so`). It is pulled from Findroid's Maven artifact (`modules/mpv-player/android/build.gradle`: `dev.jdtech.mpv:libmpv:1.0.0`). iOS uses a forked MPVKit.
- Device profile: `utils/profiles/native.ts` (403 lines) + `codecSupport.ts` + `subtitles.ts` + `download.ts`. These are **fixed codec strings in TypeScript**, with a few native probes (AV1 hardware decode, DV hardware decode via `requireOptionalNativeModule`). DV profile 5 is blocked with a `VideoRangeType NotEquals DOVI` condition. DV with an HDR10 base layer is allowed.
- Passthrough: a user audio mode (`auto | stereo | 5.1 | passthrough`) shapes the profile. At play time the Kotlin ExoPlayer wrappers query `AudioCapabilities` (E-AC-3 JOC / EAC3 / AC3) and **reorder renderers** so Atmos reaches the sink untouched. That is the right idea, but the result never reaches the server profile.
- **Internal duplication**: `exoplayer-player/.../ExoPlayerView.kt` (1,341 lines) and `mpv-player/.../nativeplayer/engine/ExoPlayerEngine.kt` (1,416 lines) share ~48% of normalised lines. Two ExoPlayer wrappers live in one app.

### Data & sync
- In-house `background-downloader` module, MMKV metadata, offline mode provider, downloads of transcoded renditions with a "1. MPV Download" profile (`utils/profiles/download.ts`), and download Live Activities on iOS.
- Wi-Fi-SSID-based local/remote server switching. This needs location permission.

### Monetisation / telemetry
- **Sentry** (`@sentry/react-native` 8.x, `libsentry*.so`, ~224 references in the bundle) goes to sentry.io.
- `expo-notifications` with FCM (`c2dm` permission).
- A `google-services.json` is in the repo (not inspected for values).
- `expo-dev-client` / `devlauncher` / `devmenu` classes ship in the release dex (inferred inert in release, but dead weight).

### Size drivers (208 MB universal APK)
- Three ABIs in one APK with `useLegacyPackaging: true`. Native libs are compressed in the APK and **extracted on install**, so the libs exist twice on disk. Native libs per ABI: arm64 54 MB, x86_64 61 MB, armv7 42 MB.
- **84.7 MB of dex across 7 files, not shrunk by R8.** Full package names are intact, and `junit` is packaged.
- mpv + FFmpeg ≈ 25 MB per ABI. React Native core (`libreactnative`, `libhermesvm`, `libjsi`, reanimated, worklets, screens, svg) ≈ 15 MB. ML Kit barcode (`libbarhopper_v3.so` 4.7 MB + 0.9 MB models) exists only to scan a QR code for TV login. Fresco image pipeline libs. Sentry ≈ 1 MB.
- Permissions bloat: camera, fine location, `SYSTEM_ALERT_WINDOW`, `WRITE_SETTINGS`, install referrer, and ~15 launcher-badge permissions from a badge library.

### Flaws to avoid / ideas to borrow
- Avoid: universal APKs with legacy packaging. Avoid release builds without R8. Avoid a camera ML model for QR login when a short code works.
- Avoid: OTA JS updates for a player whose behaviour users and admins must be able to pin.
- Avoid: two wrappers for one engine.
- Borrow: runtime `AudioCapabilities`-driven renderer ordering for Atmos (`AND-061`). Feed it back into the capability report.
- Borrow: Wi-Fi-aware server address switching. Do it without location permission where the OS allows (`CORE` discovery).

---

## Cross-client comparison

### Who gets direct play / HDR / passthrough right, and why
| Client | How the profile is built | HDR / DV | Passthrough | Refresh rate | Verdict |
|---|---|---|---|---|---|
| Jellyfin Android 2.7.3 | MediaCodec probe × fixed container tables | none | claims AC3/EAC3/DTS/TrueHD; decodes to PCM | n/a (phone) | Correct for SDR stereo phones only |
| Jellyfin ATV 0.11.5 | two fixed profiles (VLC, Exo) + model hacks | none | prefs + device-model guesses | pref, Android 6+ | Fragile |
| Jellyfin ATV 0.19.10 | MediaCodec probe via SDK DSL | decoder-only HDR10/HDR10+/DV/DV-EL + model blocklist | AC3 toggle (default on), DTS/TrueHD always listed | opt-in, legacy controller | **Best shipped**, but ignores the display and sink |
| Wholphin 1.0.9 | copy of ATV probe + overrides; fixed mpv profile | same as ATV + user overrides; DV P7→8.1 coming | AC3 toggle | `RefreshRateService` | **Best design**; same blind spots |
| Findroid 1.1.0 | "Direct play all" | none | none | mpv `setFrameRate` | Never transcodes |
| Fladder 0.11.1 | direct-play-everything on native | none in profile | none in profile | `RefreshRateHelper` (native) | Never asks server properly |
| Streamyfin 0.55.2 | fixed TS lists + AV1/DV probes | blocks DV P5 only | user mode; runtime renderer reorder | not found | Reasonable, but not probe-driven |

The common failure: **no client puts the output device (HDMI sink HDR modes, audio sink encodings, display modes) into the capability report**. That device is the part that decides what the user actually sees and hears on a TV.

### How much logic is duplicated (measured where possible)
- **Device-profile builders: 5 independent implementations.** jellyfin-android `DeviceProfileBuilder.kt` + `CodecHelpers.kt` (630 lines). jellyfin-androidtv `deviceProfile.kt` + capability test + report (~975 lines upstream). Wholphin `util/profile/*` (~1,160 lines, ~63% shared with ATV). Streamyfin `utils/profiles/*` (~740 lines excluding tests). Fladder `profiles/*` (313 lines). Two more "profiles" are deliberate lies (Findroid, Fladder native).
- **libmpv-as-player wrappers: 3+ independent ones.** Findroid `MPVPlayer` (1,659 lines, Media3 `BasePlayer`). Wholphin `MpvPlayer` in a separate repo (Media3 `SimpleBasePlayer`). Streamyfin `MpvPlayerView`/`MPVLayerRenderer` (≈2,150 lines). Fladder uses media_kit instead. Wholphin's mpv code is closed off in another repo, so its line count is not measured.
- **Two FFmpeg/mpv binary builds are shared by accident.** Streamyfin and Findroid ship the identical `libmpv.so` (Findroid's Maven artifact). Findroid and Wholphin use matching FFmpeg configure flags.
- **Every client** re-implements: PlaybackInfo request, playstate reporting (start/progress/stop), media-segment skip, trickplay thumbnails, track pickers and download storage. Files touching media segments per repo: 7–30. Trickplay: 2–35. Playback/profile/subtitle code is **5k–22k lines per Kotlin/Dart client and ~58k in Streamyfin**. Roughly 30–55% of each client is the same Jellyfin playback plumbing (rough share, from path-based line counts).
- **Three different Jellyfin API client strategies**: the official Kotlin SDK (official apps, Findroid, Wholphin), generated OpenAPI Dart (Fladder, 97k lines), and a hand-written chopper client (Finamp), plus the TS SDK (Streamyfin).

### Framework cost visible in the builds (arm64 slice)
| App | Stack | Native libs | Media libs | Dex | APK |
|---|---|---|---|---|---|
| Jellyfin Android | WebView + Kotlin | 1.4 MB | 1.4 MB | 9 MB | 9.4 MB (4 ABIs) |
| Jellyfin ATV 0.19.10 | Kotlin Leanback+Compose | 1.4 MB | 1.4 MB | 40 MB (unobfuscated) | 21 MB (4 ABIs) |
| Jellyfin ATV 0.11.5 | Java Leanback + libVLC | 40 MB | 39.5 MB | 10 MB | 79 MB (4 ABIs) |
| Findroid | Kotlin Compose + mpv | 25 MB | 24 MB | 10 MB | 37 MB |
| Wholphin | Kotlin Compose-TV + mpv | 33 MB | 32 MB | 13 MB | 44 MB |
| Fladder | Flutter + 3 engines | 65 MB | 29 MB | 10 MB | 78 MB |
| Finamp | Flutter (audio) | 24 MB | 0 | 2.6 MB | 37 MB (3 ABIs) |
| Streamyfin | RN/Expo + mpv + Exo | 55 MB | 25 MB | 85 MB (no R8) | 208 MB (3 ABIs) |

- Flutter's fixed tax is ≈ 24 MB per ABI (engine + AOT snapshot) before any media code (Finamp shows the floor).
- React Native's tax here is ≈ 15 MB of native runtime + 14 MB bytecode + very large dex. The 208 MB is mostly packaging choices (universal APK, no R8, legacy packaging), not React Native itself.
- The media engine dominates native apps. libmpv + GPL FFmpeg ≈ 24 MB. Media3's FFmpeg audio extension is only 1.4 MB.
- Focus/TV: Flutter has no TV focus engine. Fladder uses 176 `Focus`/`FocusNode` references by hand. Streamyfin needs the tvOS fork and has 110 TSX files with focus props.

---

## Cross-app lessons for our plans

1. **The capability report must include the output device, not just decoders.** Add the HDMI/display HDR types (`Display.getHdrCapabilities` / `getSupportedHdrTypes`), the display modes, and the audio sink encodings (`AudioCapabilities`) to the report. Every client here leaves out at least one of the three.
   Affects `plans/02-shared-core.md` and `plans/06-android.md` §6.3; tickets `CORE-040` (`backlog/core.md#L64`), `AND-058` (`backlog/android.md#L106`), `AND-060` (`#L108`), `AND-061` (`#L109`).
2. **One decision engine, one profile, owned by core.** Five hand-built profiles plus two "direct play all" lies prove the cost of not having one.
   The client sends facts. The server decides with the shared crate and returns **reason codes**. Never stub-then-requery as Jellyfin Android does.
   Affects `plans/01-server.md`, `plans/02-shared-core.md`; `SRV-218` (`backlog/server.md#L100`), `CORE-042` (`backlog/core.md#L66`), `CORE-043` (`#L67`), `CORE-046` golden table (`#L70`).
3. **Never claim "can direct-play everything".** Findroid and Fladder push all compatibility failures onto the device and never use the server's transcoder.
   Add a CI check that the client report comes from probes only. Affects `SRV-218`, `CORE-046`.
4. **Two engines, picked per file by rule, behind one player interface.** Wholphin's `PREFER_MPV` rule and Findroid's mpv-as-Media3-`Player` are the right shapes. Fladder's three engines and Streamyfin's two Exo wrappers are the wrong ones.
   Log the selected engine and the rule that fired. Affects `plans/06-android.md` §6.3; `AND-053` (`backlog/android.md#L101`), `AND-057`, `AND-062` (`#L110`).
5. **One FFmpeg build shared by both engines, and LGPL by default.** Fladder ships three FFmpeg copies. Findroid, Wholphin and Streamyfin all ship `--enable-gpl` FFmpeg, which collides with Streamyfin's MPL licence. Fladder's libmdk is a commercially licensed SDK.
   Affects `AND-002` (`backlog/android.md#L14`), `AND-056` (`#L104`), `SRV-004`, `plans/00-program-plan.md` licensing.
6. **Refresh-rate switching is one service in the playback layer, default on for TV.** The official app keeps it in a legacy Java controller, default off. Wholphin's `RefreshRateService` is the model.
   Affects `AND-059` (`backlog/android.md#L107`).
7. **Ship a capability dump in "Report a problem".** jellyfin-androidtv's `DeviceProfileReportKt` is the concept. Send crashes to a **self-hostable endpoint** (both ATV and Wholphin post to the user's own server).
   Affects `AND-073` (`backlog/android.md#L127`), `AND-126` (`#L234`).
8. **Size budget and packaging rules in CI.** Require R8 on (Streamyfin and ATV 0.19.10 ship unshrunk). Require ABI splits / AAB, not universal APKs. No legacy JNI packaging. An asset allowlist would have caught Fladder's `.afphoto` files. Avoid heavy SDKs for small features (ML Kit for QR login).
   Affects `CORE-014` (`backlog/core.md#L28`), `plans/06-android.md` §5.8 performance budgets.
9. **Finish migrations; don't run two stacks.** ATV 0.19.10 still ships Leanback + Compose and old + new playback with the new one off by default.
   Start Compose-for-TV-only with one focus contract. Affects `AND-028` (`backlog/android.md#L52`), `AND-004` (`#L16`).
10. **Downloads: full packages, transcoded renditions, resumable, and offline edits queued.** Borrow Jellyfin Android's Range-resume WorkManager worker, Findroid's `toBeSynced` queue (ancestor of our HLC log), Fladder's, Finamp's and Streamyfin's transcoded downloads, and Finamp's offline listen log.
    Affects `CORE-071` (`backlog/core.md#L103`), `CORE-074` (`#L106`), `CORE-033` (`#L54`), `AND-082`–`AND-086` (`backlog/android.md#L148`), `SRV-160` (`backlog/server.md#L212`).
11. **Publish one OpenAPI spec and generate every client from it.** Clients here split across four API strategies and hand-written DTOs. Our UniFFI core removes most of this for native apps. The TV web build still needs generated types.
    Affects `plans/02-shared-core.md`, `CORE-048`.
12. **No OTA code push for the player, and no remote web code with native powers.** Streamyfin's Expo OTA and Jellyfin Android's bridge into server-served JS both make behaviour hard to pin and audit.
    Affects `plans/06-android.md` §6.8 security and privacy, `SRV-006` threat model.

## What I could not analyse
- apktool produced only `.dex` files (no decoded manifest or `res/`). Manifests came from jadx, which was enough.
- jadx failed on 23–412 methods per app (see each `jadx.log`). Key Findroid repository methods did not decompile. I confirmed those against upstream source line numbers and dex strings.
- Upstream `src/` trees are newer than most shipped builds (ATV master > 0.19.10, Wholphin > 1.0.9, Finamp main 1.0.1 vs 0.6.27). Statements about shipped behaviour use the decompile; upstream-only features are labelled.
- Wholphin's real mpv wrapper lives in a separate repo not in the cache, so its size and overlap are not measured.
- Dart AOT (`libapp.so`) and Hermes bytecode were read through `strings` only. Dart and JS logic beyond names and literals was not recovered.
- Licence of the Jellyfin FFmpeg decoder extension build (LGPL vs GPL) was not checked.
