# Teardown: mobile and TV media apps

_Status: research. Written 2026-10-28. Insight only — no code, assets or text from these apps goes into our product._
_Method and limits: [docs/00-scope-and-method.md](../../docs/00-scope-and-method.md)._

## The answer first

Almost every flaw users complain about on phones and TVs comes from one of three choices.

1. **Which playback engine the app uses.** The engine decides codecs, subtitles, HDR, Dolby Vision and audio passthrough. UI work cannot fix a weak engine.
2. **Whether the UI is a web page in a wrapper.** Web-wrapper apps (Jellyfin Android, Jellyfin webOS/Tizen, Emby mobile) ship fast and share code. They pay for it with D-pad focus bugs, laggy grids, and a player that has to "jump out" to native code.
3. **How many separate codebases the team keeps.** Teams with one native app per platform (old Plex, Jellyfin, Emby) drift apart. Feature gaps and bugs differ per platform. Plex and Amazon both moved to React Native in 2025 to fix this. Plex's move caused a user backlash because features were cut during the rewrite.

The best-rated players share one pattern.
They use the platform's own decoder for the "easy" path (HDR, Dolby Vision, frame-rate matching, AirPlay, battery).
They keep a full software engine (mpv, VLC or FFmpeg) as a fallback for everything else.
Swiftfin (MPV + AVPlayer), Wholphin (ExoPlayer + MPV), Stremio (ExoPlayer + MPV + VLC) and Emby for Apple TV (native + MPV) all do this.

## How this was done

- **Android APKs**: 15 APKs from official sources only (vendor GitHub releases, F-Droid, dl.strem.io, Emby's own release repo, mirrors.kodi.tv). Nothing was installed or run.
- **Fingerprinting**: `apktool --only-manifest` for the manifest (package, minSdk, targetSdk, services, TV/PiP/Car flags). A small read-only script listed native libraries (`lib/<abi>/*.so`) and parsed the DEX type tables to list Java/Kotlin package names. This shows _which libraries_ are inside, not the logic. We did not run full `jadx` decompilation. The package list gave the same structural answer with less exposure to proprietary code.
- **Source reading**: tarball snapshots (GitHub `HEAD`, 2026-10-28) of 16 open-source repos, read for architecture only.
- **Sealed apps** (iOS, tvOS, Roku, webOS, Tizen, Xbox, and all Plex/Infuse/Channels/MX/nPlayer): public sources only — release notes, vendor forums, press. Every such claim below has a link. Forum claims are marked as such.

Jargon used below:
- **Direct play**: the client plays the file as-is. **Transcode**: the server re-encodes it so the client can play it. **Remux**: the server changes only the container (for example MKV to MP4/HLS).
- **Passthrough / bitstream**: the app sends compressed Dolby/DTS audio to the receiver untouched, so the receiver decodes it.
- **AFR (auto frame-rate matching)**: switching the TV's refresh rate to the video's frame rate (for example 23.976 Hz) to avoid judder.
- **D-pad / focus**: TVs have no pointer. The remote moves a "focus" highlight between items. A **focus engine** decides where focus goes.
- **10-foot UI**: interface designed to be read from a sofa three metres away.
- **ExoPlayer / Media3**: Google's open-source Android player library. It uses the device's hardware decoders. Media3 is its current name.
- **libmpv / libVLC**: the embeddable cores of the mpv and VLC players. Both carry their own FFmpeg-based software decoders.
- **libass**: the reference renderer for styled ASS/SSA subtitles (anime fansubs and similar).

---

## 1. Summary table

Sizes are the downloaded APK (arm64 build where offered, else universal). "Min OS" is minSdk from the manifest for Android, or the stated deployment target for Apple.

| App | Platform | UI framework | Playback engine | Size | Min OS | License | Notes |
|---|---|---|---|---|---|---|---|
| Jellyfin Android 2.7.3 | Android phone | **WebView** running jellyfin-web, plus small Compose screens | Media3/ExoPlayer + FFmpeg audio ext (native "ExoPlayer plugin") | 9.4 MB (universal) | Android 5 (API 21) | GPL-2.0 | Chromecast, Android Auto, PiP, downloads |
| Jellyfin Android TV 0.19.10 | Android TV / Fire TV | Leanback fragments (legacy Java) **mixed with** Jetpack Compose | Media3/ExoPlayer + FFmpeg ext + libass | 20.9 MB (universal) | API 21 | GPL-2.0 | Was libVLC-based until ~0.13–0.16 |
| Jellyfin Android TV 0.11.5 (2020) | Android TV | Leanback, Java + early Kotlin | **libVLC** (45 MB `libvlc.so`) | 79.2 MB | API 21 | GPL-2.0 | Old architecture snapshot |
| Swiftfin 1.6.x (store) / `main` | iOS, iPadOS, tvOS | SwiftUI | Store: VLCKit + AVKit. `main`: **MPV (MPVUI) + AVPlayer** | n/a (sealed) | iOS 18.6, tvOS 26.1 (main) | MPL-2.0 | Engine switch to MPV is in source, not yet confirmed in a store release |
| jellyfin-roku 3.2.x | Roku | BrightScript + SceneGraph XML | Roku OS `Video` node (no own decoder) | n/a | Roku OS | GPL-2.0 | Text subs only; image/ASS subs burned in by server |
| jellyfin-webos 1.2.2 | LG webOS | **Thin wrapper that loads the server's web UI** | Browser `<video>` (HTML5) | n/a | webOS | MPL-2.0 | All UI work happens in jellyfin-web |
| jellyfin-tizen | Samsung Tizen | **Packaged copy of jellyfin-web** | Browser `<video>` (HTML5) | n/a | Tizen | GPL-2.0 | Built with Tizen Studio from a jellyfin-web build |
| Streamyfin 0.55.2 | Android, iOS, Android TV, tvOS | **React Native (react-native-tvos 0.86) + Expo 57** | Custom native modules: **libmpv** and **Media3** | **208 MB** (universal) | API 26 | MPL-2.0 | Chromecast, PiP, background downloads, tvOS Top Shelf |
| Findroid 1.1.0 | Android phone (+ TV module) | Jetpack Compose | Media3/ExoPlayer + **libmpv** option | 36.9 MB (arm64) | API 28 | GPL-3.0 | Offline downloads with progress sync |
| Finamp 0.6.27 (F-Droid) / 1.0.1 (`main`) | Android, iOS (music only) | **Flutter** | just_audio (Media3 on Android) / media_kit on desktop | 37.4 MB | API 21 | MPL-2.0 | `main` adds CarPlay; offline-first music |
| Fladder 0.11.1 | Android, Android TV, iOS, desktop, web | **Flutter** | **Three engines**: media_kit (libmpv), fvp (libmdk), Media3 | 78.4 MB (arm64) | API 24 | GPL-3.0 | One Flutter codebase for every screen |
| Wholphin 1.0.9 | Android TV | Jetpack Compose for TV (`androidx.tv`) | Media3 + FFmpeg + dav1d **or libmpv**; libass | 43.9 MB (arm64) | API 23 | GPL-2.0 | Plex-like UI for Jellyfin; first release Oct 2025 |
| Emby for Android 3.5.72 | Android phone | **WebView** (875-file `assets/www` web app) | Media3/ExoPlayer + own FFmpeg/dav1d/libass builds | 54.3 MB (arm64) | API 23 | Proprietary | PiP, Chromecast, Android Auto, ExoPlayer downloads |
| Emby for Android TV 2.5.03g | Android TV | Native Leanback (Java) | Android MediaPlayer/ExoPlayer path + libass | 54.4 MB | API 24 | Proprietary | Separate codebase from phone app |
| VLC for Android 3.7.2 | Android, Android TV, Android Auto | Android Views + Leanback (TV module) | **libVLC** (53 MB `libvlc.so`) | 49.1 MB (x86_64 build) | **API 17** | GPL-2.0 / LGPL core | Remote-access web server, Android Auto, PiP |
| VLC for iOS | iOS, tvOS | UIKit, Obj-C + Swift (~215 .m / ~253 .swift files) | VLCKit | n/a | iOS 15 | MPL-2.0 / LGPL core | Cloud drives via vendor SDKs |
| Kodi 21.3 Android | Android, Android TV | **Own C++ GUI engine** (skins), NativeActivity | Kodi VideoPlayer + FFmpeg + MediaCodec | 65.0 MB (arm64) | API 21 | GPL-2.0 | `libkodi.so` 76 MB; bundles Python 3.11 for add-ons |
| Just Player 0.219 | Android, Android TV | Android Views (minimal) | Media3 + FFmpeg + dav1d + IAMF + MPEG-H ext | 43.1 MB (universal) | API 24 | GPL-3.0 | AFR, tunneling, DV profile 7 as HDR |
| Stremio 2.3.2 (mobile) / 1.10.4 (TV) | Android / Android TV | Compose (mobile); Leanback + Compose (TV) | **Media3 + libmpv + libVLC** all bundled | 89.9 / 91.3 MB (arm64) | API 24 | Proprietary shell; core GPL | Ships **Node.js (`libnode.so` 47 MB)** to run its streaming server; Rust core |
| Plex (mobile + TV, 2025+) | iOS, Android, tvOS, then other TVs | **React Native** (new unified codebase) | Not disclosed; platform players on Android (ExoPlayer) per staff | n/a (no official APK) | — | Proprietary | Rewrite shipped 2025 with backlash |
| Plex (legacy TV apps) | Roku, Samsung, LG, Xbox | BrightScript (Roku); web/HTML5 (smart TVs, per forum); UWP (Xbox) | Platform players | n/a | — | Proprietary | Being replaced by the React Native app |
| Plexamp | iOS, Android, desktop | React Native + Expo (mobile); Tauri (desktop, 2026) | "TREBLE" library on a commercial audio engine | n/a | — | Proprietary | Gapless, sweet fades, CarPlay/Auto |
| Infuse | iOS, tvOS, macOS | Native (Apple) | Own engine (FFmpeg-based) wrapping Apple rendering | n/a | — | Proprietary | Best-in-class DV profile 8 on Apple TV |
| Channels | tvOS, iOS, Android TV, Fire TV | Native per platform | "Custom-built" player (forum claim) | n/a | — | Proprietary | DVR-focused |
| MX Player | Android | Native Views | Own native decoders ("HW+", SW) + codec packs | n/a (Play only) | — | Proprietary | Dropped Dolby/DTS for licensing |
| nPlayer | iOS, Android | Native | Own engine with **licensed** Dolby and DTS decoders | n/a | iOS 13 | Proprietary | Shows the cost of codec licensing |

Not obtained: Plex, MX Player, nPlayer and Channels Android APKs (no official direct download). All iOS/tvOS/Roku/webOS/Tizen/Xbox binaries (sealed). See section 6.

---

## 2. Per-app findings

### 2.1 Plex (all mobile and TV apps)

**How it is built.**
Until 2024, Plex kept separate native apps per platform.
In late 2024 and 2025 Plex replaced them with one new codebase written in **React Native** ([Lowpass, Jan 2025](https://www.lowpass.cc/p/plex-apple-tv-app-relaunch-tvos-react-native); [ifun.de](https://www.ifun.de/plex-testet-neue-tv-apps-apple-tv-macht-den-anfang-246438/)).
Plex said the goal was one codebase for mobile and TV, so a bug fixed once is fixed everywhere.
The tvOS app was the first TV target. Other TV platforms follow it.
Plex does not publish Android APKs, so we could not fingerprint it.
On Android, Plex staff say playback uses ExoPlayer, so Dolby Vision works only where the device has a licensed DV decoder ([Plex forum](https://forums.plex.tv/t/feature-request-dolby-vision-support-for-mkv-implemented/576028)).
Legacy TV apps: Roku in BrightScript ([Plex Roku overhaul](https://www.nexttv.com/news/plex-overhauls-roku-app-388296)); Xbox as a UWP app that users describe as neglected ([forum](https://forums.plex.tv/t/xbox-one-uwp-update-and-plex/152067)).

**Timeline.**
- 2015: native tvOS app at Apple TV launch.
- Nov 2024: new mobile app previewed ([TechCrunch](https://techcrunch.com/2024/11/22/plex-redesigns-its-app-to-look-more-like-a-streaming-service/)).
- Jan 2025: new tvOS app preview (React Native).
- Apr 2025: new mobile app rolls out, alongside a Plex Pass price rise ([AlternativeTo](https://alternativeto.net/news/2025/4/plex-rolls-out-redesigned-mobile-app-with-enhanced-features-and-unified-media-integration)).
- 2025–2026: partial rollbacks of navigation changes after complaints ([AFTVnews](https://www.aftvnews.com/plex-is-rolling-back-some-of-the-changes-brought-on-by-its-recent-redesign/)).

**Framework-driven flaws.**
- The rewrite reached users before feature parity. Popular features were cut, and users noticed at once ([Tom's Guide](https://tomsguide.com/entertainment/streaming/plex-is-rolling-out-a-major-app-redesign-heres-what-you-need-to-know)). This is a process flaw, but it came from the "rewrite everything" framework decision.
- Navigation moved to top tabs with deep sub-menus. Users found personal libraries harder to reach. Plex later reverted parts.
- Audio passthrough and Dolby Vision depend on the platform player. TV-built-in apps generally cannot pass TrueHD; Plex transcodes it ([forum](https://forums.plex.tv/t/sony-android-tv-not-passing-through-truehd-audio-but-transcoding/895877)). Shield and Xbox are the usual "it works" devices.
- Frame-rate matching on tvOS had bugs in the old app (display not restored after early stop) ([forum](https://forums.plex.tv/t/problem-with-match-frame-rate/406760)).

**Done well.**
One team and one codebase can now ship features everywhere at once.
Plex's server does the heavy lifting (transcode, remux, burn-in), so thin clients stay usable.

### 2.2 Plexamp (mobile music)

**How it is built.**
Plexamp 3 (2020) was rebuilt in React Native with Expo, with react-native-web for desktop via Electron ([Elan Feingold, Plexamp v3](https://medium.com/@elanf/plexamp-v3-9af3b10063b4)).
Audio goes through Plex's own player library, **TREBLE**, built on a commercial low-level audio engine. It gives sample-accurate gapless playback, crossfades ("sweet fades"), and pre-caching.
In 2026 Plex moved desktop from Electron to **Tauri** and rebuilt the native bridges. CarPlay and Android Auto gained fuller offline access ([The Desk, Sep 2026](https://thedesk.net/2026/09/plexamp-new-app-desktop-windows-mac-linux/)).

**Lesson.**
The UI framework can be cross-platform as long as the **audio engine is native and shared**.
Plexamp's reputation rests on the engine, not on React Native.

### 2.3 Jellyfin for Android (phone) — `org.jellyfin.mobile`

**How it is built (verified).**
- The main UI is a **WebView** that loads jellyfin-web from the user's server. Package list shows `org.chromium.support_lib_boundary` (androidx.webkit).
- JavaScript "plugins" are injected into the page: `ExoPlayerPlugin.js`, `ExternalPlayerPlugin.js`, `NavigationPlugin.js`, `chrome.cast.js`, `nativeshell.js` (in `assets/native/`). They hand video to native code.
- Native video player: Media3/ExoPlayer 1.11 + Jellyfin's FFmpeg audio extension (`libffmpegJNI.so`, 1.5 MB per ABI) + libass-media.
- Native extras: Chromecast (`RemotePlayerService`, Google Cast), Android Auto (`LibraryService` = media browser; `com.google.android.gms.car.application`), PiP, WorkManager downloads, Room database, Koin DI, Jellyfin Kotlin SDK.
- Two flavours: `libre` (no Google Play Services, no Cast) and `proprietary`.
- 9.4 MB universal APK — the smallest app here, because the UI is downloaded from the server.

**Timeline.** 1.x was Cordova. 2.0 (Oct 2020) rewrote the shell in Kotlin with a native player. 2.3 (2021) added downloads; 2.7 (Aug 2026) is current.

**Framework-driven flaws.**
- UI quality is jellyfin-web quality: scroll jank and non-native gestures on phones.
- Every UI fix ships with the _server_ version, not the app. Clients can break when server and web versions mismatch.
- The web/native split means two players: the web player (HTML5 `<video>`) and the native ExoPlayer. Behaviour differs depending on which one a setting selects.
- Offline mode is limited: a WebView UI cannot browse when the server is unreachable, so downloads live in a separate native screen.

**Done well.** Tiny app, instant parity with web features, honest libre/proprietary split.

### 2.4 Jellyfin for Android TV — `org.jellyfin.androidtv`

**How it is built (verified from 0.19.10 APK + source).**
- Gradle modules: `app`, `design`, `playback:core`, `playback:jellyfin`, `playback:media3:exoplayer`, `playback:media3:session`, `preference`.
- UI: **Leanback** fragments (50 files still import `androidx.leanback`) mixed with **Jetpack Compose** (156 files use `@Composable`). 36 Java files remain, including `PlaybackController.java`, `VideoManager.java` and `CustomPlaybackOverlayFragment.java`.
- Player: Media3 1.11 + FFmpeg extension + libass-android. No libVLC any more.
- Device profile: built at runtime from Android `MediaCodec` capability queries (`deviceProfile.kt`, 592 lines). It tests HEVC, AV1, DV, HDR10 support and passthrough availability per format (AC3, EAC3, DTS, TrueHD) and lets the user override.
- Other: Koin DI, Coil 3 images, ACRA crash reports, Android TV home-screen channels (`tvprovider`), screensaver (`LibraryDreamService`), refresh-rate switching setting.

**Timeline (from release notes).**
- 0.9–0.11 (2019–2020): inherited Emby-era Java app, **libVLC** player.
- 0.12 (Sep 2021): "two years between 0.11 and 0.12"; Kotlin migration; VLC passthrough fixes.
- 0.13 (Mar 2022): ExoPlayer + FFmpeg added alongside VLC; Kotlin SDK.
- 0.15 (Dec 2022): **Jetpack Compose support added**; navigation rewritten.
- 0.16 (Dec 2023): **"playback rewrite" backend** and plugin system started; AV1 direct play.
- 0.17–0.18 (2024): screens rewritten in Compose one by one; subtitles rewritten; media segments, trickplay.
- 0.19 (Oct 2025): legacy Java ApiClient removed; stream resolvers made device-profile based; own TV theme replaces `androidx.tv`; VobSub/DVDSub direct play; last line to support Android 5 ([blog](https://jellyfin.org/posts/androidtv-v0.19.0/)).
- 0.20 beta (Oct 2026): in progress.

**Framework-driven flaws.**
- **A five-year incremental migration.** Two UI toolkits and two playback stacks lived side by side for years. Focus behaviour differs between Leanback rows and Compose screens.
- AFR still lives in the legacy Java `PlaybackController`, not the new playback modules. Crashes around refresh-rate switching show up in changelogs.
- ExoPlayer renders ASS subtitles poorly by itself. Jellyfin added libass, but styled subtitles in HDR and some image formats still need server burn-in.
- Dolby Vision and passthrough depend on the device's decoders. Cheap Google TV and Fire TV sticks expose fewer capabilities than Shield, so the same file direct-plays on one box and transcodes on another.

**Done well.** Capability probing per device, not hard-coded lists. A clean modular playback layer at the end of the migration.

### 2.5 Swiftfin (iOS, tvOS)

**How it is built (source).**
- 100% **SwiftUI** (861 Swift files). Shared code in `Shared/`, plus `Swiftfin/` (iOS) and `Swiftfin tvOS/`.
- Libraries: jellyfin-sdk-swift, Nuke (images), CoreStore (database), Factory (DI), Defaults, Pulse (logging), Google Cast SDK, SwiftUI-Introspect, LNPopupUI, TVOSPicker.
- **Two players.** `MPVMediaPlayer` via MPVUI (libmpv) and `AVMediaPlayer` via AVPlayer. MPV is the default on `main`. Store releases up to 1.5 shipped **VLCKit** (1.5 notes list "VLCKit 3.7.0" and "VLCKit 3.7.2").
- Deployment targets on `main`: iOS 18.6, tvOS 26.1. The project policy is "SwiftUI first, drop old OS versions" ([Documentation/version.md](https://github.com/jellyfin/Swiftfin/blob/main/Documentation/version.md)).

**Their own engine comparison** ([Documentation/players.md](https://github.com/jellyfin/Swiftfin/blob/main/Documentation/players.md)) is the clearest statement of the Apple trade-off we found:
- Only **AVPlayer** gets **frame-rate matching on tvOS** and **AirPlay video hand-off**.
- Only **MPV** plays MKV, MPEG-TS, WebM, DTS, TrueHD, Opus, MPEG-2, ASS and image subtitles without server help.
- MPV software-decodes what the chip cannot (VC-1, VP9), which costs **battery**.
- Dolby Vision: both play profiles 5 and 8. **Profile 7 (UHD Blu-ray dual layer)** is not playable by MPV and only base-layer by AVPlayer. HDR10+ plays as HDR10.
- In DV mode under MPV, styled and image subtitles need server burn-in.

**Timeline.** 2021 TestFlight; 2022 App Store; tvOS app paused for a long time (see [tvOS status #1294](https://github.com/jellyfin/Swiftfin/discussions/1294)); 1.4 (2025) iOS only; 1.5 (Jul 2026) iOS and tvOS together; 1.6.x (Aug 2026) Liquid Glass UI; MPV on `main`.

**Framework-driven flaws.**
- SwiftUI on tvOS fought the focus engine for years. That is a large part of why the tvOS app lagged.
- High minimum OS (iOS 18.6 / tvOS 26.1) because SwiftUI keeps changing. Older devices drop off.
- No single engine gives both "plays everything" and "uses Apple's HDR/AFR/AirPlay". Users must pick.

**Done well.** Honest engine documentation. A clean player abstraction with two back-ends. System caption styles and accessibility settings honoured.

### 2.6 jellyfin-roku

- **BrightScript** (Roku's own language) + **SceneGraph** XML components; ~236 `.bs/.brs` files and ~187 XML components. Built with BrighterScript tooling.
- No own decoder. Plays through Roku's `Video` node. The device profile is built from Roku's `CanDecodeVideo`/`CanDecodeAudio` calls and display/HDR queries (`deviceCapabilities.bs`, with DOVI, HDR10, HDR10+, HLG checks).
- Subtitle profile lists only text formats (VTT, SRT, TTML, SUB) as external. Every image-based or styled subtitle forces a **server burn-in transcode**.
- Lesson: on Roku the app is a remote control for Roku's player. Feature depth is capped by Roku OS. All codec intelligence must live on the server.

### 2.7 jellyfin-webos and jellyfin-tizen

- **webOS**: a "small wrapper" that loads the web interface from the server (its README says so). The repo is a few JS files plus LG's `webOSTVjs`. Packaged with `ares-cli`.
- **Tizen**: packages a local build of jellyfin-web with Tizen Studio. Shipped in the Samsung store in 2026 ([SamMobile](https://www.sammobile.com/news/jellyfin-app-samsung-tv-launched-plex-alternative/)).
- Both play through the TV browser's HTML5 `<video>`. Codec support equals what the TV's media pipeline exposes to the browser.
- **Platform audio limits**: Samsung TVs dropped DTS around 2018 and LG around the 2020 models (forum reports, e.g. [Plex forum](https://forums.plex.tv/t/best-smart-tv-for-plex/778876)). jellyfin-web disables DTS on webOS 5+ ([PR #2971](https://github.com/jellyfin/jellyfin-web/pull/2971)). TrueHD passthrough from TV apps is generally unavailable.
- Flaws: D-pad navigation of a web UI built mainly for mouse and touch; slow on low-power TV SoCs; no control over the decoder.

### 2.8 Streamyfin (jellyfin-expo successor)

**How it is built (APK + source).**
- **React Native 0.86 (react-native-tvos fork) + Expo SDK 57**, Hermes JS engine, New Architecture (Nitro Modules, `libreactnative.so` 6.9 MB, `libhermesvm.so`).
- Custom Expo native modules: `mpv-player` (iOS + Android, `libmpv.so` 6.4 MB), `exoplayer-player`, `background-downloader`, `tv-recommendations`, `top-shelf-cache`, `tv-search`, `tv-user-profile`, `hero-carousel`, `glass-poster`.
- State and data: TanStack Query, Jotai, MMKV. Chromecast via `react-native-google-cast`. Sentry crash reporting. Expo Updates (over-the-air JS updates).
- One codebase for phone, tablet, Android TV and tvOS. Separate APKs for phone and TV.

**Framework-driven flaws.**
- **208 MB universal APK.** Bundled extras include ML Kit barcode models (`libbarhopper_v3.so`, for QR login), CameraX, Firebase messaging, location services, and two copies of FFmpeg (one for mpv, one for Media3).
- Two JS-to-native bridges for every player event. Bugs often live in the bridge.
- TV support depends on a community fork of React Native (react-native-tvos).

**Done well.** Real native engines behind a JS UI. Rich offline downloads (video + subtitles + trickplay + intro/credit segments, stored in MMKV). Native TV integrations (Top Shelf, Android TV recommendations).

### 2.9 Findroid

- Kotlin + **Jetpack Compose**; modules `app:phone`, `app:tv`, `core`, `data`, `player:core`, `player:local`, `setup`, `settings`, `modes:film`.
- Player: Media3/ExoPlayer with FFmpeg extension, **or libmpv** (`libmpv.so` 6.3 MB). README warns ExoPlayer's ASS styling is limited ([ExoPlayer #8435](https://github.com/google/ExoPlayer/issues/8435)).
- Offline: Android `DownloadManager` + WorkManager + Room. It stores watch progress locally and syncs `UserData` back to the server later.
- minSdk 28 (Android 9). Small and focused.
- Flaw: refresh-rate switching only exists in the mpv path. Behaviour differs by engine.

### 2.10 Finamp (music)

- **Flutter** (`libflutter.so` 11.6 MB + `libapp.so` 17 MB in F-Droid 0.6.27).
- Audio: `just_audio` (ExoPlayer on Android, AVPlayer on iOS) + `audio_service` for background playback. `media_kit` on desktop.
- Storage: Isar and Hive (two databases). Downloads via `background_downloader`.
- `main` (1.0.1) adds **CarPlay** (`flutter_carplay`) and Linux/Windows.
- Lesson: Flutter is fine for a music app because the audio path is platform-native.

### 2.11 Fladder

- **Flutter** for Android, Android TV, iOS, macOS, Windows, Linux and web, all from one repo.
- Ships **three** video engines in one APK: `media_kit` (libmpv, 15.7 MB), `fvp` (libmdk, 2.2 MB + its own FFmpeg 8 MB), and Media3/ExoPlayer. That is why the arm64 APK is 78 MB.
- Riverpod state, Chopper HTTP, Drift (SQLite) database, `background_downloader`, `audio_service`.
- Declares Leanback launcher and TV banner. TV focus is hand-rolled in Flutter (53 files deal with focus/keys).
- Flaw: Flutter has no native TV focus engine. Every focusable widget needs custom handling.

### 2.12 Wholphin (new in 2025)

- Android TV only. **Jetpack Compose for TV** (`androidx.tv.foundation`, `androidx.tv.material`), Hilt DI, Room, DataStore with protobuf.
- Engines: Media3 + FFmpeg + **dav1d** (AV1 software decode) + libass, **or MPV** (`libmpv.so`). Separate HDR subtitle style settings.
- Own `RefreshRateService` listens to display changes and picks a matching mode.
- 67 releases in 12 months (Oct 2025–Oct 2026). Plex-inspired UI for people leaving Plex.
- Shows what a small team can do on a clean modern TV stack without legacy code.

### 2.13 Emby (Android, Android TV, iOS, Apple TV)

**How it is built (APK fingerprints).**
- **Emby for Android** (`com.mb.android`): a **WebView** shell with the full web app in `assets/www` (875 files). Native ExoPlayer/Media3 player with Emby's own builds of FFmpeg, dav1d, FLAC, libass, FreeType, HarfBuzz, FriBidi, GnuTLS. Chromecast, Android Auto, PiP, ExoPlayer downloads, Play Billing (`tv.emby.iap`).
- **Emby for Android TV** (`tv.emby.embyatv`): a **separate native Leanback app** in Java, using the old `mediabrowser.apiinteraction` client. It is the codebase Jellyfin's Android TV app forked from in 2018.
- **Apple TV**: Emby re-introduced a native tvOS player and offers MPV as an option ([Emby blog](https://emby.tv/emby-for-apple-tv-improved-playback-and-live-tv-guide.html)).
- Playback requires a purchase or Emby Premiere (store listing).

**Flaws.** Two unrelated Android codebases. Web UI on phones. Users must choose players per device to get passthrough or PiP.

### 2.14 Infuse (iOS, tvOS, macOS)

- Closed source. Firecore describes a player that "uses many native components for rendering" wrapped in its own player ([Firecore forum](https://community.firecore.com/t/playback-hud-with-infuse/16053)).
- Firecore claims Infuse was the only Apple TV player to properly support **DV profile 8** in MKV, after tvOS 17 opened the native path ([Infuse 7.7.2 notes](https://community.firecore.com/t/infuse-7-7-2-now-available/48208)).
- Strengths: plays MKV/DTS/TrueHD (decoded to multichannel PCM) while keeping Apple's HDR, DV and AFR.
- Limits: tvOS supports only single-layer DV. Profile 7 FEL is out of reach on Apple hardware.

### 2.15 VLC (Android, iOS)

- **Android**: Kotlin/Java with Gradle modules `libvlcjni`, `medialibrary`, `application:app`, `television`, `remote-access-server` (Ktor + Netty), `mediadb`, `moviepedia`. `libvlc.so` alone is 53 MB. minSdk **17** — the widest device range here. Android Auto via `androidx.car.app`. PiP. A built-in web server for remote file access.
- **iOS**: UIKit, about half Objective-C. VLCKit + VLCMediaLibraryKit. Cloud drives through vendor SDKs (Dropbox, OneDrive, Box, Google Drive).
- Strength: plays nearly anything with no server.
- Flaw: VLC's own video output is not wired into every platform HDR and DV path, so HDR on Android/Apple is less reliable than ExoPlayer/AVPlayer.

### 2.16 Kodi on Android

- One huge native library: `libkodi.so` 76 MB, plus `libdvdnav`, `libshairplay` (AirPlay receiver), peripheral joystick add-on, and **Python 3.11** with PyCryptodome and Pillow for add-ons (1,605 Python files + 2,131 add-on files in `assets/`).
- Own GUI engine and skin system drawn in OpenGL ES. Android UI toolkits are not used at all.
- Decoding through FFmpeg or `DVDVideoCodecAndroidMediaCodec`. Audio through `AESinkAUDIOTRACK` with passthrough. AFR through `WinSystemAndroid`.
- Strengths: best passthrough and AFR control on Android boxes; same UI on every platform.
- Flaws: does not feel like an Android app; touch use is awkward; Python add-on ecosystem raises size and security risk.

### 2.17 Just Player

- Tiny Views UI on Media3. Extensions: FFmpeg (audio), dav1d (AV1), **IAMF** and **MPEG-H** (next-gen immersive audio).
- Features worth copying: AFR, **tunneled playback** for 4K HDR on TV, DV profile 7 played as HDR10, decoder priority (device vs app), Bluetooth A/V sync, auto PiP.
- Lesson: a thin, well-configured Media3 setup beats many large apps on Android TV.

### 2.18 Stremio (mobile and Android TV)

- Native Android shell (Compose on mobile; Leanback + Compose on TV).
- Core logic in **Rust** (`stremio-core`, compiled to `libstremio_core_kotlin.so`, 26 MB).
- Bundles **Node.js** (`libnode.so`, 47 MB) to run its JS streaming server (`server.js`) on the device.
- Bundles **three engines**: Media3, libmpv and libVLC, plus libass and libgav1.
- About 90 MB per ABI. Strength: maximum compatibility. Flaw: size and memory; three engines to keep in sync.

### 2.19 Channels, MX Player, nPlayer

- **Channels**: closed; users report a "custom built backend player" ([Channels forum](https://community.getchannels.com/t/local-media-channels-app-vs-infuse-pro-app-apple-tv/40211)). Asked early for tvOS AFR support ([forum](https://community.getchannels.com/t/support-tvos-11-2-match-frame-rate/4022)).
- **MX Player**: own native decoders ("HW", "HW+", "SW"). It **removed AC3, EAC3, DTS and MLP** for licensing in 2014 and pushes users to sideload "custom codec" packs ([Android Police](https://www.androidpolice.com/2014/11/29/mx-player-removes-native-support-for-ac3-and-mlp-audio-codecs-workaround-available/)).
- **nPlayer**: sells tiers by codec licence. nPlayer Plus lists licensed DTS-HD, DTS Headphone:X, AC3 and E-AC3 ([App Store](https://apps.apple.com/app/apple-store/id539397400)).
- Lesson: shipping a Dolby/DTS **software decoder** is a licensing decision, not just engineering. Passthrough and platform decoders avoid most of it.

### 2.20 Zidoo / Nvidia Shield

Not apps we could inspect. They matter as reference hardware.
Shield (Android TV) is the device most forum users name for working TrueHD/DTS-HD passthrough plus DV ([Plex forum](https://forums.plex.tv/t/sony-android-tv-not-passing-through-truehd-audio-but-transcoding/895877)).
Zidoo boxes are the usual pick for DV profile 7 FEL. We should test on Shield-class hardware and treat cheap sticks as the floor.

---

## 3. TV-specific lessons

### 3.1 Focus engines and 10-foot UI

- **tvOS** has a system focus engine. UIKit apps get good focus for free. SwiftUI focus improved with each release, but Swiftfin's slow tvOS app shows how hard it was.
- **Android TV**: Leanback gave focus handling for free but is in maintenance mode. Compose for TV (`androidx.tv`) is the replacement. Jellyfin even replaced `androidx.tv` with its own theme layer in 0.19. Wholphin proves a pure Compose-TV app works.
- **React Native** needs the `react-native-tvos` fork for focus (Streamyfin, Plex). Amazon's new **Vega OS** for Fire TV runs React Native apps only (plus web), so Android Fire TV apps must be rebuilt ([Amazon](https://developer.amazon.com/apps-and-games/blogs/2025/09/announcing-vega-os.html); [It's FOSS](https://itsfoss.com/news/amazon-vega-os/)).
- **Flutter** has no TV focus engine. Fladder hand-writes focus handling.
- **Web wrappers** (webOS, Tizen, Jellyfin/Emby web) use spatial-navigation code in JS. Focus "jumps" and lost focus are the most common TV complaints.
- **Roku** SceneGraph has its own focus model in BrightScript.
- Rule for us: build focus as a first-class system in the design system, with tests. Do not bolt it on per screen.

### 3.2 Remote input

- Map Back, Play/Pause, Menu, long-press and voice search per platform.
- Roku manifests declare `supports_voice_roinput`, `supports_etc_seek`, `supports_input_launch` (deep links).
- Android TV apps expose home-screen channels (`tvprovider`), screensavers (DreamService), voice search.
- tvOS apps expose Top Shelf (Streamyfin has a module for it).

### 3.3 Platform playback capabilities

| Platform | Decoder control | HDR / Dolby Vision | Audio passthrough | AFR |
|---|---|---|---|---|
| **tvOS (Apple TV 4K)** | AVPlayer only for HDR/DV/AirPlay; third-party engines (mpv, VLC, FFmpeg) can render, with limits | HDR10, HLG, DV profiles 5 and 8 (single layer). No profile 7 FEL. HDR10+ on newer models | **No bitstream passthrough.** Audio leaves as multichannel PCM. Atmos only via DD+ (EAC3-JOC) through Apple's pipeline | Through AVPlayer and display criteria. Users must enable "Match Content" in Settings. Swiftfin: AVPlayer only |
| **Android TV / Google TV** | MediaCodec; app can add FFmpeg/dav1d/mpv software decode | Depends on SoC and licences. Shield best; cheap sticks vary | AudioTrack encoded output (AC3, EAC3, DTS, TrueHD via IEC 61937) when the sink reports support | `preferredDisplayModeId` (API 23+) or `Surface.setFrameRate` (API 30+, seamless) |
| **Fire TV (Fire OS)** | Same as Android TV, Amazon's own Dolby guidance ([docs](https://developer.amazon.com/docs/fire-tv/dolby-integration-guidelines.html)) | DV on 4K models | Varies by model | As Android |
| **Fire TV (Vega OS, 2025+)** | React Native app; platform player | Platform-defined | Platform-defined | Platform-defined |
| **Roku** | None; Roku `Video` node only | DV, HDR10, HDR10+ on capable models (queried at runtime) | DD/DTS passthrough on capable models | Roku OS handles it |
| **LG webOS** | Browser/native media pipeline | DV, HDR10, HLG on most models | **No DTS on 2020+ models**; TrueHD limited | Platform-handled |
| **Samsung Tizen** | Browser/AVPlay pipeline | HDR10, HDR10+ (**no Dolby Vision** on Samsung) | **No DTS since ~2018** | Platform-handled |
| **Xbox** | UWP / Windows media | HDR10, DV | Bitstream including Atmos (forum reports) | Xbox handles it |

Notes: Samsung "no Dolby Vision" and Apple "no bitstream" are well-known platform facts. The DTS removals are user reports, not official statements.

### 3.4 Frame-rate and dynamic-range matching

- AFR is the most requested TV feature. It is fragile: early-stop bugs (Plex tvOS), crashes on stop (Jellyfin 0.15), engine-specific support (Swiftfin, Findroid).
- Put AFR in one service owned by the playback layer. Wholphin's `RefreshRateService` is the right shape. Jellyfin's legacy Java placement is the wrong one.
- Match dynamic range as well as rate. Send HDR metadata only when the panel supports it. Fall back to server tone-mapping ("Force HDR to transcode" in Swiftfin).

---

## 4. Mobile-specific lessons

### 4.1 Offline downloads

- **Native apps do it best**: Findroid (DownloadManager + WorkManager + Room + later sync), Streamyfin (native background downloader + MMKV + extra assets), Emby (ExoPlayer DownloadService), Finamp (offline-first music).
- **Web-wrapper apps struggle**: the web UI cannot run offline, so Jellyfin Android needs a separate native downloads screen.
- Download "packages", not files: video + chosen audio track + subtitles + trickplay + chapter/intro markers + artwork.
- Offer "download transcoded" for phones with little storage. Streamyfin and Plex both do.
- Record progress offline and sync later. Resolve conflicts with "latest timestamp wins", and show the user when it happens.

### 4.2 Background audio

- Android: a foreground `MediaSessionService` (Media3 session). Seen in Jellyfin ATV (`AndroidMediaService`), Finamp/Fladder (`audio_service`), Streamyfin (`expo-audio`, `react-native-track-player`).
- iOS: AVAudioSession + Now Playing info + remote commands.
- Music apps need gapless and crossfade. Plexamp built its own engine for that. Generic video players rarely do it well.

### 4.3 Casting

- Chromecast via Google Cast SDK: Jellyfin Android (proprietary flavour only), Emby, Streamyfin, Swiftfin. The "libre" Jellyfin build has no Cast, because Cast needs Google Play Services.
- AirPlay: AVPlayer gives real AirPlay video hand-off. MPV cannot (screen mirroring only, per Swiftfin docs).
- Lesson: casting is a separate "remote player" with its own device profile, because the receiver decides codec support.

### 4.4 Picture-in-picture

- Declared in manifests by Jellyfin Android, Emby, VLC, Just Player, Findroid, Streamyfin, Fladder and Stremio.
- iOS PiP is native with AVPlayer. With mpv it needs `AVSampleBufferDisplayLayer` tricks. Swiftfin supports both. Emby once planned to switch players on PiP.

### 4.5 CarPlay and Android Auto

- Android Auto: manifest entries (`com.google.android.gms.car.application`, `androidx.car.app`) in Jellyfin Android, Emby and VLC. They use the media-browser pattern: a tree of playable items, no custom UI.
- CarPlay: Finamp `main` (`flutter_carplay`); Plexamp. It needs Apple's audio app entitlement.
- Lesson: a clean media-browse API (tree + search + now playing) serves Auto, CarPlay, Wear, voice assistants and TV launchers at once.

### 4.6 Battery

- Hardware decode saves battery. Software decode (mpv/VLC for VP9, VC-1, AV1 on older chips) drains it. Swiftfin documents this.
- Rule: pick the hardware path when the device reports support. Use software decode only as a fallback, and tell the user.

---

## 5. Cross-cutting lessons for our engineering choices

1. **Two-engine player per platform, behind one interface.** Primary engine = platform-native (AVPlayer/AVFoundation on Apple, Media3 on Android, platform player on Roku/webOS/Tizen/Vega). Fallback = libmpv (LGPL build) for formats the platform cannot play. Swiftfin, Wholphin and Findroid already prove the pattern. Choose per file, automatically, from a capability probe — not with a user setting.
2. **Capability probing, not hard-coded tables.** Build the device profile at runtime from the platform's decoder queries (Jellyfin ATV's `MediaCodec` tests, Roku's `CanDecode*`). Send it to the server, which decides direct play, remux or transcode.
3. **Server owns the hard cases.** Burn-in for image/styled subtitles on weak clients, tone mapping, audio transcode for DTS on Samsung/LG, Dolby Vision profile 7 conversion. Thin clients (Roku, webOS, Tizen) depend on this.
4. **Do not ship a web page as the main UI on TVs or phones.** Web-wrapper apps are the main source of focus bugs and jank. If we share code with the web app, share logic and design tokens. Render native or near-native per platform.
5. **One shared core, not one shared UI.** Stremio (Rust core) and Plexamp (shared audio engine) share logic across platforms but keep UIs native. Plex's full React Native rewrite shows the risk of "rewrite everything at once": features lost, backlash.
6. **Decide the cross-platform UI layer with TV in mind.** Options seen: native per platform (best quality, most code); React Native (one codebase; required on Vega OS; needs the tvOS fork); Flutter (no TV focus engine, large binaries); Compose Multiplatform (not seen in any of these apps). This feeds `docs/tech-stack-evaluation.md`.
7. **Avoid long dual-stack migrations.** Jellyfin ATV ran Leanback + Compose and old + new playback for about five years. Plan a clean cut per screen, with a fixed end date.
8. **Binary size is a feature.** Bundling three engines, Node.js, ML Kit and Firebase yields 90–210 MB APKs. Ship per-ABI splits, one FFmpeg build shared by all engines, and optional modules.
9. **Codec licensing is a product decision.** Dolby and DTS software decoders need licences (MX Player, nPlayer). Prefer passthrough and platform decoders. Budget for licences only where needed.
10. **AFR, HDR and passthrough are one "output" service.** Put display-mode switching, HDR signalling and audio routing in one module with platform back-ends and tests. It is where the most user-visible bugs cluster.
11. **Subtitles need their own renderer.** ExoPlayer's ASS support is weak. Use libass on Android and Apple. Draw text subtitles in our own overlay in DV/HDR modes (Swiftfin does this). Honour system caption styles.
12. **One media-browse API for everything outside the app.** Android Auto, CarPlay, TV launcher rows, Top Shelf, voice search and casting all want "tree + search + now playing".
13. **Offline is a sync system.** Download packages, local progress, later reconciliation with visible conflicts. Not a file copy.
14. **Test on real reference hardware.** Shield Pro, Chromecast/Google TV Streamer, Fire TV (Fire OS and Vega), Apple TV 4K (2022), one LG and one Samsung TV, one Roku Ultra.

---

## 6. Evidence log

### 6.1 Downloaded binaries

All in `_teardown-cache/` (git-ignored). Static inspection only; nothing installed or run.
Hashes are SHA-256 of the file as downloaded.

| App | Version | Source URL | Size | SHA-256 |
|---|---|---|---|---|
| Jellyfin Android (proprietary) | 2.7.3 | https://github.com/jellyfin/jellyfin-android/releases/download/v2.7.3/jellyfin-android-v2.7.3-proprietary-release.apk | 9.4 MB | `a55062734662fa990989b2783d7865954b42f3a555924ad9061b51df879f892b` |
| Jellyfin Android TV | 0.19.10 | https://github.com/jellyfin/jellyfin-androidtv/releases/download/v0.19.10/jellyfin-androidtv-v0.19.10-release.apk | 20.9 MB | `8510a517c99927076082917f41bf306dd7a2546c59d492dd11bde18d6e2e4628` |
| Jellyfin Android TV (libVLC era) | 0.11.5 | https://github.com/jellyfin/jellyfin-androidtv/releases/download/v0.11.5/jellyfin-androidtv_release_v0.11.5.apk | 79.2 MB | `418e36b1bb07b91f3a0fc8b739a2313e60ac66c17a8fb374d0fd08b1b5ffec64` |
| Streamyfin (phone) | 0.55.2 | https://github.com/streamyfin/streamyfin/releases/download/v0.55.2/streamyfin-android-phone-apk.apk | 208.4 MB | `59c60176e5523f96085fdfc0ecaf360f867f2a37bb4dadbc9d7525d8ce26ebde` |
| Findroid | 1.1.0 | https://f-droid.org/repo/dev.jdtech.jellyfin_33.apk | 36.9 MB | `42594a3f84972caf0ff3561b5ad1ea1d2c0dbdcdd1bfba17781c93b046621a54` |
| Finamp | 0.6.27 | https://f-droid.org/repo/com.unicornsonlsd.finamp_52.apk | 37.4 MB | `0da71f5d5531ca7a6d0094eefb27b5cc897c3b2c27de3b75c835481b0cfa41ae` |
| Fladder (arm64) | 0.11.1 | https://github.com/DonutWare/Fladder/releases/download/v0.11.1/Fladder-Android-0.11.1-arm64-v8a.apk | 78.4 MB | `b8287e420641f740fe433d2d5476d6bfceedb58e0dd84a98ba575252c1014b4b` |
| Wholphin (arm64) | 1.0.9 | https://github.com/damontecres/Wholphin/releases/download/v1.0.9/Wholphin-arm64-v8a.apk | 43.9 MB | `fc414629b202e82356c192829f6ea784f53426812cdaef9a0ee9fe33f307ca5f` |
| Just Player | 0.219 | https://github.com/moneytoo/Player/releases/download/v0.219/Just.Player.v0.219.apk | 43.1 MB | `1a0e034fb18b1e886eca32660a9e9fa37224ffed4adf729832814f295824b72d` |
| VLC for Android (x86_64 build) | 3.7.2 | https://f-droid.org/repo/org.videolan.vlc_13070208.apk | 49.1 MB | `727693d59c4d678c046386812a103209a25423460c9d22e38e12460f12402ab6` |
| Kodi (arm64) | 21.3 Omega | https://mirrors.kodi.tv/releases/android/arm64-v8a/kodi-21.3-Omega-arm64-v8a.apk (served by mirror; hash matches mirrors.kodi.tv `.sha256`) | 65.0 MB | `34e7526705a038fa12f70161d0c1cc38f10deb0fee305b46fbd46ff015d05b44` |
| Emby for Android (arm64) | 3.5.72 | https://github.com/MediaBrowser/Emby.Releases/raw/master/android/emby-android-google-arm64-v8a-release.apk (linked from emby.media/emby-for-android.html) | 54.3 MB | `247cf9e61ced8a8702579ad913ec1a88572dd4bd5d85c53fcb240545669dd963` |
| Emby for Android TV | 2.5.03g | https://github.com/MediaBrowser/Emby.Releases/raw/master/androidtv/app-google-release.apk (linked from emby.media/emby-for-android-tv.html) | 54.4 MB | `0246821852b9a7b6e1448f751601c0040c1f3a9de80c4ea778fb2ba67a16d147` |
| Stremio mobile (arm64) | 2.3.2 | https://dl.strem.io/android/v2.3.2-android/com.stremio.one-2.3.2-7145730-arm64-v8a.apk (linked from stremio.com/downloads) | 89.9 MB | `b5ad3fef7f47a37c30e578252368a8c16f886186bf4157f095dcd32358e6c91d` |
| Stremio Android TV (arm64) | 1.10.4 | https://dl.strem.io/android/v1.10.4-androidTV/com.stremio.one-1.10.4-33145732-arm64-v8a.apk | 91.3 MB | `caaf4faba423a47c3174eda08b94057956ce32af616c6377b3485f4f5dec993c` |

Note: VLC's F-Droid version code `…08` turned out to be the x86_64 build. Library names and package structure match the arm64 build; per-ABI size differs slightly.

### 6.2 Source snapshots (read for architecture only)

GitHub `HEAD` tarballs, fetched 2026-10-28, into `_teardown-cache/src/`:
jellyfin/jellyfin-android, jellyfin/jellyfin-androidtv, jellyfin/Swiftfin, jellyfin/jellyfin-roku, jellyfin/jellyfin-webos, jellyfin/jellyfin-tizen, streamyfin/streamyfin, jarnedemeulemeester/findroid, finamp-app/finamp, DonutWare/Fladder, damontecres/Wholphin, moneytoo/Player, videolan/vlc-android (GitHub mirror), videolan/vlc-ios (GitHub mirror), Stremio/stremio-core, Stremio/stremio-video.
xbmc/xbmc was already present from the desktop teardown and was reused for Kodi Android notes.
Dotfiles (`.vscode`, `.idea`, `.claude`, `.gitmodules`) were blocked by the sandbox and skipped; no source files were affected.

### 6.3 Release timelines consulted

- Jellyfin Android: 61 releases, v2.0.0-rc1 (Aug 2020) → v2.7.3 (Sep 2026).
- Jellyfin Android TV: 134 releases, v0.9.0 (Jul 2019) → v0.20.0-beta.4 (Oct 2026); notes read for 0.12, 0.13, 0.15, 0.16, 0.17, 0.18, 0.19.
- Swiftfin: v70/v71 (Jan 2022) → 1.6.1 (Aug 2026); notes read for 1.4, 1.5, 1.6.
- jellyfin-roku: 3.0.15 (Dec 2025) → 3.2.4 (Sep 2026) on the current major.
- Streamyfin: 34 releases, v0.2.1 (Aug 2024) → v0.55.2 (Oct 2026).
- Fladder: 28 releases, v0.2.2 (Sep 2024) → v0.11.1 (Sep 2026).
- Wholphin: 67 releases, v0.0.2 (Oct 2025) → v1.0.9 (Oct 2026).
- Just Player: 200+ releases, v0.14 (Jan 2021) → v0.219 (Oct 2026).

### 6.4 Public sources for sealed and proprietary apps

Linked inline above. Main ones:
[Lowpass on Plex React Native](https://www.lowpass.cc/p/plex-apple-tv-app-relaunch-tvos-react-native) ·
[TechCrunch Plex redesign](https://techcrunch.com/2024/11/22/plex-redesigns-its-app-to-look-more-like-a-streaming-service/) ·
[AFTVnews Plex rollback](https://www.aftvnews.com/plex-is-rolling-back-some-of-the-changes-brought-on-by-its-recent-redesign/) ·
[Plexamp v3 post](https://medium.com/@elanf/plexamp-v3-9af3b10063b4) ·
[The Desk on Plexamp 2026](https://thedesk.net/2026/09/plexamp-new-app-desktop-windows-mac-linux/) ·
[Swiftfin players.md](https://github.com/jellyfin/Swiftfin/blob/main/Documentation/players.md) ·
[Jellyfin ATV 0.19 blog](https://jellyfin.org/posts/androidtv-v0.19.0/) ·
[Emby Apple TV player](https://emby.tv/emby-for-apple-tv-improved-playback-and-live-tv-guide.html) ·
[Infuse 7.7.2 notes](https://community.firecore.com/t/infuse-7-7-2-now-available/48208) ·
[Amazon Vega OS](https://developer.amazon.com/apps-and-games/blogs/2025/09/announcing-vega-os.html) ·
[Fire TV Dolby guidelines](https://developer.amazon.com/docs/fire-tv/dolby-integration-guidelines.html) ·
[MX Player codec removal](https://www.androidpolice.com/2014/11/29/mx-player-removes-native-support-for-ac3-and-mlp-audio-codecs-workaround-available/) ·
[nPlayer Plus listing](https://apps.apple.com/app/apple-store/id539397400).

### 6.5 What could not be obtained, and why

- **Plex Android / Android TV APK**: no official direct download (Play Store only). Mirror sites are off-limits.
- **MX Player, nPlayer, Channels Android APKs**: same reason.
- **All iOS, tvOS, Roku, webOS, Tizen and Xbox store binaries**: sealed or encrypted.
- **Old Emby APKs**: Emby's release repo keeps only the current build.
- **Plex's player engine inside the React Native app**: not disclosed publicly.
- **Exact Swiftfin release that ships MPV**: MPV is on `main`; store releases up to 1.6.x name only VLCKit/AVKit in notes we read.
- **Plex Xbox and smart-TV internals**: only forum speculation (marked as such).
- **The Expo blog copy of the Plexamp v3 post** returned 403; the author's Medium copy was used via search summary.
- **GitHub API** hit the unauthenticated rate limit partway; remaining release data came from public release pages.
