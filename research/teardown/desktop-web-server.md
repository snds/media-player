# Teardown: desktop, web and server media apps

_Status: research. Written 2026-10-28. Insight only — no code, assets or text copied into our product._
_Method and limits: see [`docs/00-scope-and-method.md`](../../docs/00-scope-and-method.md)._

## The short answer

Almost every desktop media client today is **a web page inside a native wrapper, with mpv bolted on for video**.
Plex Desktop, Plex HTPC, Jellyfin Desktop, Emby Theater (old), and Stremio all follow that pattern.
The pattern is cheap to build, but it causes the flaws users complain about most.
The biggest one: the wrapper hands mpv an **OpenGL** surface, so HDR, colour accuracy and refresh-rate switching are weak or missing.
The apps that play video best (mpv itself, MPC-HC with its own renderer, Infuse, Kodi on TVs) own the whole video path natively.

On the server side, the three big servers are old codebases with visible layers of history.
Plex Media Server is C++ and still ships Python 2.7 for legacy plug-ins.
Jellyfin is a fork of 2018 Emby, now on .NET 10, with one 8,000-line class that builds every FFmpeg command.
Emby Server still runs on .NET 6, which Microsoft stopped supporting in November 2024.
The newest server we looked at, Channels DVR, is a single Go binary with remote access (Tailscale) built in, and it is the leanest design here.

---

## 1. Summary table

Glossary for the table:
- **Wrapper** = a native app that shows a web page (Qt WebEngine, Electron, WebView2, WKWebView, Tauri).
- **libmpv** = mpv used as a library inside another app.
- **Size** = the download we fetched, then the unpacked app size, where measured.

| App | Platforms | UI framework | Playback engine | Server / API tech | Size (download / installed) | License | Architecture era / changes |
|---|---|---|---|---|---|---|---|
| Plex Media Server 1.43.5 | Win, macOS, Linux, FreeBSD, ~12 NAS families | Bundled Plex Web (React) | Plex fork of FFmpeg 6.1 ("Plex Transcoder") | C++ (Boost, pion HTTP, SOCI + SQLite), Python 2.7 plug-in host | 160 MB / 317 MB (mac); 80 MB deb | Proprietary | One long-lived C++ core since ~2010; ML add-ons (TF Lite, ONNX, OpenCV) bolted on |
| Plex Web 4.160 | Any browser | React 18.2 (webpack chunks) | Browser `<video>` + server transcode | Talks to PMS REST/XML+JSON | ~21 MB bundle | Proprietary | Same bundle ships inside Desktop and HTPC |
| Plex Desktop 1.115 | Win, macOS | Qt 6.2.4 + Qt WebEngine showing Plex Web | libmpv 0.38 + Plex FFmpeg | Embeds `PlexMediaServer.framework` in-process | 256 MB / 621 MB (universal) | Proprietary (uses LGPL/GPL libs) | 2019 replacement for PMP; same shell as HTPC |
| Plex HTPC 1.71 | Win, macOS (Linux via Snap) | Same Qt 6.2.4 shell, TV-layout web client | libmpv 0.38, libcec | Same | 257 MB / 624 MB | Proprietary | 2021 re-launch of "TV mode" |
| Plex Media Player 2.58 (legacy) | Win, macOS (x86-64 only), Linux, RPi | Qt 5.9.5 + QtWebEngine | mpv (git build), downloadable codecs | — | 97 MB / 205 MB | GPLv2 (source archived) | 2016–2020; codename "Konvergo"; ended Jan 2020 |
| Plexamp desktop 4.50.6 | Win (x64, ARM64), macOS, Linux | Was Electron (2017–2026), now **Tauri** (OS web view) | Not public | Plex APIs | Not obtained | Proprietary | Electron → Tauri in Sept 2026 |
| Jellyfin Server 12.4 | Win, macOS, Linux, Docker | Bundled jellyfin-web | jellyfin-ffmpeg (separate process) | C# / ASP.NET Core on .NET 10, EF Core + SQLite, OpenAPI via Swashbuckle | 96 MB / 244 MB (mac tarball) | GPLv2 | Forked from Emby 3.5.2 (Dec 2018); EF Core in 10.11; renumbered to 12.0 (Sept 2026) |
| jellyfin-web 13.0-dev | Any browser; also loaded inside every Jellyfin wrapper | React 18.3 + MUI 6 **and** legacy jQuery-era code side by side | hls.js + browser `<video>`, libass-wasm for subtitles | Generated TypeScript SDK (`@jellyfin/sdk`) | — | GPLv2 | Long migration from legacy JS to React, still in progress |
| Jellyfin Media Player 1.12.0 | Win, macOS, Linux | Qt 5.15.16 + QtWebEngine; loads jellyfin-web **from the server** | libmpv 0.39 + FFmpeg 7 (Homebrew build) | — | 193 MB / 453 MB (arm64) | GPLv2 | 2020 fork of Plex Media Player source |
| Jellyfin Desktop 2.0 (pre-release) | Win, macOS, Linux | Qt 6 + QtWebEngine + MpvQt | libmpv, forced to OpenGL | — | Source only | GPLv2 | Renamed from JMP; Qt 6 port; settings not migrated |
| Jellyfin Vue 0.3.1 | Browser; Tauri desktop package | Vue 3 + Vuetify + Vite, pnpm monorepo | hls.js | `@jellyfin/sdk` 1.0.2 | — | GPLv3 | Alternative client, still 0.x after ~6 years |
| Emby Server 4.10.2 | Win, macOS, Linux, FreeBSD, NAS, Android | Vanilla JS web app (still has `bower_components`) | Emby-built ffmpeg/ffprobe + "ffdetect" | C# on **.NET 6.0.36** (out of support), ServiceStack.Text, SimpleInjector, raw SQLitePCL | 144 MB / 311 MB (mac arm64) | Proprietary since 2018 | Open source until 3.5; closed after |
| Emby Theater (old desktop) | Win, Linux | Electron 9 + Emby web app | libmpv via a **PPAPI (Pepper) plug-in** | — | Source read | GPLv2 | Stuck on Electron 9 because Chromium removed PPAPI |
| Emby for Windows (new, Dec 2024) | Windows, Xbox | WinUI 3 (Windows), UWP (Xbox) | mpv on Windows; FFmpeg-based path on Xbox | — | Store only, not obtained | Proprietary | Replaced both Theater apps |
| Kodi 21.3 / 22 RC1 / master 23-alpha | Win, macOS, Linux, Android, iOS/tvOS, webOS, RPi | Own C++ GUI engine, XML skins | Own "VideoPlayer" on FFmpeg, per-platform hardware renderers | Local SQLite or MySQL; JSON-RPC API; Python 3 add-ons | Binary not obtained (mirror redirect) | GPLv2+ | XBMC (2002) → Kodi (2014); Python 3 switch in v19 broke add-ons |
| VLC 3.0.24 / 4.0-dev | Everything | Cocoa (macOS), Qt (Win/Linux); VLC 4 = Qt 6 Quick (QML) | libvlc, 337 plug-in modules | — | 55 MB / 157 MB (mac arm64) | GPLv2 app, LGPL libvlc | 3.0 since 2018; 4.0 still unreleased |
| mpv 0.41.0 | Win, macOS, Linux, BSD, Android | Minimal on-screen controller (Lua) | Itself: FFmpeg + libplacebo ("gpu-next"), Vulkan/Metal/D3D11/OpenGL | JSON IPC, Lua/JS scripts, libmpv C API | 43 MB mac zip; 80 MB Win zip (57 MB static exe) | GPLv2+ (LGPL build possible) | Fork of mplayer2 (2012); gpu-next since 0.35 |
| IINA 1.5.0 | macOS only | Swift + AppKit | libmpv 0.41 + FFmpeg 8 (libavcodec 63), OpenGL layer | JS plug-in API (JavaScriptCore) | 112 MB / 201 MB (universal) | GPLv3 | Native Mac front-end to mpv |
| MPC-HC 2.8.4 (clsid2) | Windows | Win32/MFC | DirectShow + LAV Filters + MPC Video Renderer | — | 29 MB zip / ~76 MB | GPLv3 | Original ended 2017; community fork continues |
| MPC-BE 1.9.2 | Windows | Win32/MFC | DirectShow, filters built into one 34 MB exe | — | 14 MB 7z | GPLv3 | Forked from MPC-HC in 2012 |
| PotPlayer | Windows | Proprietary Win32 | DirectShow/Media Foundation, built-in codecs (public info) | — | Not downloaded | Freeware, closed | Kakao-owned; public info only |
| Infuse 8 (Mac) | Apple platforms | Swift, native | Own FFmpeg-based engine + AVFoundation path for Dolby Vision (inferred from user reports) | Reads Plex/Jellyfin/Emby/SMB | Mac App Store only | Proprietary | No free direct download to fingerprint |
| Stremio 4.4.106 | Win, macOS, Linux | Qt 5 + QtWebEngine | libmpv + local Node.js streaming server | Add-on protocol over HTTP | 113 MB dmg | GPLv3 shell | Old shell |
| Stremio 5.1.26 (mac) / 5.0.24 (Win) | macOS, Windows, web | macOS: AppKit + WKWebView; Windows: Rust + WebView2; web: React 18 + **Rust core compiled to WebAssembly** | libmpv 0.41 + bundled `node` + `ffmpeg` | Same add-on protocol | 113 MB dmg / 259 MB; 80 MB exe | GPLv2/3 apps, MIT core | Per-platform thin native shells around one shared core |
| Channels DVR 2026.10.24 | Win, macOS, Linux, NAS | Web admin UI | Separate `ffmpeg`, `ffprobe`, `comskip` binaries | **Go 1.26**, single 97 MB binary, bbolt key-value store, embedded Tailscale | 97 MB binary (+6 MB installer) | Proprietary | Lean modern server |

---

## 2. Per-app teardowns

### 2.1 Plex Media Server (PMS)

**How it is built.**
PMS is a native C++ program.
It is not a single process; it is a family of helper executables.
We found these in `Contents/MacOS/`: `Plex Media Server`, `Plex Media Scanner`, `Plex Transcoder`, `Plex Script Host`, `Plex DLNA Server`, `Plex Tuner Service`, `Plex Relay`, `Plex Media Fingerprinter`, `Plex Commercial Skipper`, `Plex SQLite`, `CrashUploader`.
Splitting work into processes means a crashing scanner or transcoder does not take the server down.

**What we observed (evidence).**
- C++ libraries: 13 Boost libraries, `libpion` (an embedded HTTP server), `libsoci_core` + `libsoci_sqlite3` (a C++ database layer over SQLite), `libcurl`, `libnghttp2`, ICU 69 renamed `icu*plex`.
- Media and analysis: `libavcodec.60` (FFmpeg 6.1, version string `a336ba9-…`), `libtag` (audio tags), `libessentia` (music analysis), `Music.tflite`, `libtensorflow-lite`, `libonnxruntime.1.16.3`, five OpenCV 4.5 libraries, `Gracenote.bin`, `libhdhomerun`, `comskip.ini`.
- Legacy: `libpython27.dylib`, `Resources/Python/python2.7`, and `Plug-ins-*/Framework.bundle` plus old agent bundles (`PlexMovie.bundle`, `TheTVDB.bundle`, `LastFM.bundle`, …).
- Client knowledge lives in XML **profiles** (`Resources/Profiles/`): one per client type, including `Roku-3.1.xml`, `Wii U.xml`, `Windows Phone.xml`, `Konvergo.xml`. These tell the server what each client can play directly.
- The FFmpeg build string shows the Plex build farm uses **Conan** (a C++ package manager). It disables all decoders and then re-enables a hand-picked list. It adds Plex-only codecs marked `eae` (Plex's licensed E-AC-3/TrueHD audio path) and an external H.264 decoder.
- On Linux the `.deb` ships its own **musl libc** (`ld-musl-x86_64.so.1`) and `libva`. That lets one build run on any distro.

**Version / architecture timeline (public info).**
- ~2008: Plex starts as a macOS fork of XBMC (now Kodi). The server was split out later.
- 2010s: C++ server with a Python 2 plug-in framework for "channels" and metadata agents.
- 2018: Plex announced the end of plug-in channels. The Python 2.7 runtime is still shipped in 2026 for legacy agents.
- 2020–2022: new server-side metadata agents replace the old Python agents.
- Recent: ML features (sonic analysis, intro/credit detection, commercial skipping) arrive as extra libraries and helper processes.

**Framework-driven flaws.**
- **Legacy weight.** Python 2.7 has been end-of-life since 2020, yet it is still bundled. This is technical debt that a clean design would never carry.
- **Client profiles as a hand-kept list.** About 60 XML files encode device abilities, many for dead devices. New devices need server updates. A capability report sent by the client is a cleaner model.
- **Closed FFmpeg fork.** Plex's fork lags upstream (FFmpeg 6.1 in PMS, 5.x-era `libavcodec.59` in Desktop). Users wait for Plex to port new codec and hardware support.
- **Monolithic SQLite.** One database file (`com.plexapp.plugins.library.db`) holds the library. Large libraries report slow scans and lock contention (public forum reports).

**Done well — worth learning from.**
- Helper processes isolate risky work (scanning, transcoding, tuner).
- Static, self-contained Linux build with its own libc runs on ~12 NAS families.
- Hardware transcoding, tone mapping and commercial detection are productised and mostly "just work".

### 2.2 Plex Web

**How it is built.**
Plex Web 4.160 is a React 18.2 single-page app, split into many webpack chunks (`chunk-*-plex-4.160.0-75ddd7b.js`).
The same bundle is shipped inside Plex Desktop and Plex HTPC (`Resources/web-client/`).

**Framework-driven flaws.**
- In a browser it can only play what the browser decodes. Everything else forces a server transcode.
- One web UI serves desktop, TV and browser layouts. Users often describe it as not feeling native on any of them.

### 2.3 Plex Desktop, Plex HTPC and legacy Plex Media Player

**How it is built.**
Plex Desktop and Plex HTPC are the **same native shell** with different web layouts.
- Shell: Qt 6.2.4 (`QtCore` says "Qt 6.2.4 … Clang 12"), Qt Quick, Qt WebEngine (Chromium, 329 MB on its own).
- UI: Plex Web loaded into Qt WebEngine; Qt WebChannel bridges JavaScript and C++.
- Video: `libmpv.2.dylib` (mpv 0.38.0) on Plex's FFmpeg (`libavcodec.59`).
- HTPC adds `libcec` (TV remote over HDMI) and `inputmaps` for remotes.
- Both bundle `Plex Transcoder` and link `PlexMediaServer.framework` (89 MB, with its own library database file). Our inference: the client reuses server code in-process, likely for downloads/offline playback.
- macOS links `OpenGL.framework` and `AGL.framework`. mpv is embedded through its OpenGL render path.
- Users can drop in `mpv.conf` and **Lua scripts**. The bundled `scripting.md` says scripts can read the Plex user access token from mpv `user-data`.

Plex Media Player 2.58 (last release) is the ancestor.
It used Qt 5.9.5 (with Plex's own Qt patches in `qt-patches/`), was x86-64 only on Mac, and used an mpv git build on FFmpeg 3.x.
Its open-source code (`plexinc/plex-media-player`, GPLv2) shows a `CodecsComponent` that **downloaded licensed codecs at runtime**, including "eae".

**Version / architecture timeline.**
- Plex Home Theater (XBMC/Kodi fork) → **Plex Media Player** (2016, Qt 5 + web + mpv, codename "Konvergo").
- 2019: new **Plex for Windows/Mac** desktop app replaces PMP; Plex says TV mode/HTPC is no longer supported. PMP updates end January 2020.
- 2021: **Plex HTPC** brings TV mode back, on the same shell.
- 2024–2025: the "new Plex experience" rewrite reached mobile first. Users asked when HTPC would follow; no staff timeline in the thread we read.
- The desktop shell is still on **Qt 6.2.4 (2022)** and **mpv 0.38 (2024)** in October 2026.

**Framework-driven flaws.**
- **OpenGL video path.** Embedding mpv through OpenGL inside Qt rules out mpv's modern Vulkan/Metal output. On macOS OpenGL is deprecated and has no proper HDR (EDR) output. This is the likely root of long-running HDR and colour complaints.
- **Two engines in one app.** A full Chromium (Qt WebEngine) plus mpv plus a server framework make a 621 MB app. Memory and start-up time suffer.
- **Old pinned dependencies.** Qt 6.2.4 and mpv 0.38 lag years behind. The shell is expensive to update, so it is not updated.
- **Web UI in a TV app.** HTPC is a web page for a 10-foot screen. Focus handling and smoothness depend on the web layer.
- **Security trade-off.** Exposing the user token to user scripts is convenient but broad.

**Done well.**
- One shell, two products. Desktop and HTPC share almost all code.
- mpv gives near-universal direct play; less server transcoding.
- Power users can tune mpv and script it.

### 2.4 Plexamp (desktop)

Public info only; we could not reach a download (the site did not load through our network filter, and guessed CDN paths returned 403).
Plexamp started in 2017 as an Electron app from Plex Labs.
In September 2026 Plex moved it to **Tauri**, which uses the operating system's own web engine.
Plex said the move brings a smaller download, lower memory use and better native window handling.
Lesson: even Plex is walking away from bundling Chromium for a mostly-UI app.

### 2.5 Jellyfin Server

**How it is built.**
- C# on **.NET 10** (`Jellyfin.Server.csproj` targets `net10.0`; the shipped runtime is 10.0.14, self-contained).
- Web API: ASP.NET Core, 60 controller files in `Jellyfin.Api/Controllers`.
- **OpenAPI** spec generated by Swashbuckle. Client SDKs (TypeScript `@jellyfin/sdk`, Kotlin, Swift) are generated from it.
- Database: **EF Core + SQLite** (`src/Jellyfin.Database`, with a provider interface that leaves room for other databases).
- Transcoding: one `ffmpeg` process per stream, using Jellyfin's own fork, **jellyfin-ffmpeg**. HLS segmenting in `src/Jellyfin.MediaEncoding.Hls`, keyframe extraction in `Jellyfin.MediaEncoding.Keyframes`.
- Plug-ins: .NET assemblies loaded into the server process (`MediaBrowser.Common/Plugins`).
- Images: SkiaSharp. Logging: Serilog. Resilience: Polly.

**What we observed.**
- Project names still say `MediaBrowser.*` and `Emby.*` (`Emby.Naming`, `Emby.Server.Implementations`). That is the 2018 Emby fork showing.
- `MediaBrowser.Controller/MediaEncoding/EncodingHelper.cs` is **8,093 lines**. It builds every FFmpeg command line for every hardware backend (VA-API, QSV, NVENC, VideoToolbox, AMF, RKMPP) in one class.
- The macOS server tarball includes `jellyfin-web` but not FFmpeg.

**Version / architecture timeline.**
- Dec 2018: forked from Emby 3.5.2 when Emby went closed source. Versions 10.x.
- 2019–2024: moves through .NET Core 3 → .NET 5/6/8; steady clean-up of Emby-era code.
- Oct 2025, **10.11**: library database moved to EF Core; drops 32-bit ARM. Community reports long migrations, failed migrations and slow library loads on large libraries, blamed on queries that loaded whole tables into memory. Several point releases followed.
- Sept 2026, **12.0**: drops the "10." prefix. Third-party plug-ins built for 10.11 need updates. Old clients using deprecated `/emby/` and `/mediabrowser/` routes stop working.
- 12.4 is current stable; `main` reports 13.0.0.

**Framework-driven flaws.**
- **Inherited structure.** The Emby-era layering (Controller / Implementations / Model) and giant helper classes make change risky.
- **In-process plug-ins.** Plug-ins share the server's process and .NET version. Every major release breaks them, and a bad plug-in can crash the server.
- **ORM migration pain.** Moving to EF Core was right long-term, but naive queries hurt big libraries. Lesson: design the data model and queries for 100k+ items from day one, and benchmark migrations.
- **Command-line transcoding.** Building FFmpeg strings by hand for each GPU vendor is fragile. Each driver change becomes a bug.

**Done well.**
- OpenAPI first, with generated SDKs. Every client shares one typed contract.
- Fully open; anyone can add hardware backends.
- Database provider abstraction leaves the door open to PostgreSQL.

### 2.6 jellyfin-web

**How it is built.**
- `package.json` lists React 18.3, MUI 6, TanStack Query 5, React Router 6 — **and** jQuery 3.7.
- `src/apps/` holds four apps: `legacy`, `modern`, `dashboard`, `wizard`. About 609 TypeScript files sit next to about 245 JavaScript files.
- Playback: hls.js for HLS streams; `@jellyfin/libass-wasm` renders ASS subtitles in the browser; `pdfjs-dist` for books.
- Built with webpack 5; tests with Vitest.

**Framework-driven flaws.**
- **Two UIs in one bundle.** Users can see old and new layouts side by side; behaviour differs between them.
- **Browser codec limits.** HEVC, Dolby Vision, TrueHD/DTS passthrough and many subtitle formats depend on the browser, so the server transcodes or burns in subtitles.
- **It is also the UI of every desktop wrapper and several TV apps.** Any web limitation becomes a limitation everywhere.

### 2.7 Jellyfin Media Player / Jellyfin Desktop

**How it is built.**
JMP is a fork of the open-source Plex Media Player.
The source still has PMP names: `KonvergoPCH.h`, `ComponentManager`, CMake modules that reference `plexmediaplayer-dependencies-codecs`.
- JMP 1.12.0 (macOS arm64): Qt 5.15.16 + QtWebEngine, `libmpv.2.dylib` (mpv 0.39.0), FFmpeg 7 (`libavcodec.61`), libplacebo.
- The bundle has **no web UI**. `Resources/web-client/` holds only a small `extension` folder (252 KB). The app loads jellyfin-web **from the user's server** and injects a native shim (`native/nativeshell.js`, `mpvVideoPlayer.js`) over Qt WebChannel.
- The macOS bundle is 453 MB and carries X11 libraries, Tesseract OCR, VapourSynth, a Python framework, x264/x265/SVT-AV1 encoders and more. These are pulled in by a Homebrew-style FFmpeg/mpv build, not by the app's needs.
- `jellyfin-desktop` 2.0 (pre-release) moves to Qt 6 with MpvQt. Its `MpvVideoItem.cpp` **forces `gpu-api=opengl`** "for compatibility with older GPUs". `OpenGLDetect.cpp` **forces an sRGB colour space** to "fix oversaturated colors on HDR displays".
- `DisplayComponent` can switch refresh rate (e.g. "24hz"), with separate back-ends for macOS, Windows, X11 and Raspberry Pi.

**Timeline.**
- 2020: JMP forked from PMP source.
- 2025: repo renamed `jellyfin-desktop`; 1.12.0 is the latest stable.
- 2.0.0 pre-release: Qt 6, MpvQt, MPRIS media controls, new config paths, **old settings not migrated**.

**Framework-driven flaws.**
- **No real HDR.** The forced OpenGL + sRGB settings show the wrapper cannot pass HDR through. The workaround is to clamp everything to SDR.
- **Bloat from packaging.** Generic codec builds drag in hundreds of megabytes the app never uses.
- **UI version tied to the server.** Because the UI comes from the server, client behaviour changes when the server updates.
- **Inherited design.** The PMP architecture from 2016 (Qt + Chromium + mpv) carries the same costs as Plex Desktop.

**Done well.**
- Loading the web UI from the server keeps one UI codebase and ships fixes without a client update.
- Native refresh-rate switching and audio passthrough beat the browser.

### 2.8 Jellyfin Vue

- A pnpm monorepo (`packages/frontend`, `ui-toolkit`, `i18n`, `shared`, `tauri-runtime`, `vite-plugins`).
- Vue 3 + Vuetify + Vite + UnoCSS; Storybook for components; `@jellyfin/sdk` 1.0.2 for the API.
- A `tauri-runtime` package wraps the web app as a desktop app.
- Still version 0.3.1. It shows how a clean, typed, component-library-first web client looks, but it has not replaced jellyfin-web.

### 2.9 Emby Server, Emby web, Emby Theater

**Emby Server 4.10.2 (macOS arm64).**
- `EmbyServer.runtimeconfig.json` targets `net6.0` with runtime **6.0.36**. Microsoft ended .NET 6 support in November 2024.
- Assemblies: `Emby.Api`, `Emby.Server.Implementations`, `Emby.Server.MediaEncoding`, `Emby.Server.Sync`, `Emby.Ffmpeg.*`, `Emby.Codecs.Dxva`, `MediaBrowser.*`.
- Older libraries: `ServiceStack.Text` (an older web stack), `SimpleInjector` (dependency injection), `SQLitePCL.pretty` (raw SQLite, no ORM), `SharpDX.*` (DirectX for Windows hardware video).
- Images: SkiaSharp and libvips. Network shares: `SMBLibrary`.
- Its own `ffmpeg`, `ffprobe` and `ffdetect` binaries.
- Plug-ins in `plugins/`: `MovieDb.dll`, `Tvdb.dll`, `OpenSubtitles.dll`, `Emby.Webhooks.dll`, `BlurayMounter.dll`, and more.
- The macOS app is signed with entitlements that **disable library validation** and allow JIT — needed so .NET plug-ins can load.

**Emby web.**
`Resources/dashboard-ui/` (35 MB) is a hand-built vanilla JavaScript app.
It still has `bower_components` (Bower was deprecated around 2017).

**Emby Theater (old desktop).**
The open-source `emby-theater-electron` (v3.0.21) pins Electron 9.
It loads mpv through a **PPAPI ("Pepper") plug-in** (`register-pepper-plugins` with MIME type `application/x-mpvjs`).
Chromium removed PPAPI, so the app could never upgrade Electron.
Users noted its embedded mpv was stuck at 0.35.1.

**New Emby for Windows (Dec 2024).**
Staff say the codebase spans UWP (Xbox), WinUI 3 (Windows), Electron and MAUI.
Windows playback uses mpv; Xbox uses a new FFmpeg-based path instead of HTML video.
It is Microsoft Store only, so we could not fingerprint it.

**Timeline.**
- 2008: MediaBrowser (a Windows Media Center plug-in).
- 2015: renamed Emby.
- 2018: server goes closed source after 3.5; Jellyfin forks.
- Electron Theater → Dec 2024 WinUI 3 app.

**Framework-driven flaws.**
- **Unsupported runtime.** Running a network server on an out-of-support .NET release is a security and maintenance risk.
- **Dead-end embedding.** The PPAPI choice locked the Theater app to a 2020 Chromium. This is the clearest example in our set of a framework choice ending a product.
- **Many UI stacks.** Four UI technologies for one vendor's Windows/Xbox apps spreads a small team thin.

**Done well.**
- Very broad platform and NAS packaging (`.deb`, `.rpm`, `.snap`, Flatpak, QNAP, Synology, ASUSTOR, FreeBSD, Android).
- Uses the native Windows hardware video path (DXVA via SharpDX) in the server.

### 2.10 Kodi

**How it is built (source, `xbmc/xbmc` master).**
- One C++ application with its **own GUI engine** (`xbmc/guilib`) drawn by OpenGL / OpenGL ES / DirectX. Skins are XML.
- Its **own player**, `xbmc/cores/VideoPlayer`, on FFmpeg. Hardware renderers per platform in `VideoRenderers/HwDecRender`: VideoToolbox (GL and GLES), VA-API, VDPAU, DXVA-HD, DRM-PRIME, Android MediaCodec, LG webOS "Starfish", and **WebCodecs**.
- Window systems in `xbmc/windowing`: X11, Wayland, GBM, Android, iOS, tvOS, macOS, Windows, Win10 (UWP), and **wasm**.
- Local SQLite or MySQL databases; Python 3 add-ons; JSON-RPC remote API.
- `version.txt` on master says 23.0 ALPHA1.

**Timeline.**
- 2002: XBMC on the original Xbox. 2014: renamed Kodi.
- 2021, v19 Matrix: Python 2 → 3; many add-ons broke.
- 2024: v21 Omega. 21.3 is the newest stable on the mirror.
- 2026: v22 Piers at RC1; official **webOS** builds now exist; master has WebAssembly and WebCodecs work.

**Framework-driven flaws.**
- **Own toolkit.** A custom GUI engine means custom text input, accessibility and window handling on every OS. Desktop users find it un-native.
- **Local-first data.** Each Kodi device has its own database; syncing needs MySQL or add-ons.
- **macOS video path is OpenGL.** The macOS renderer is `RendererVTBGL`; there is no Metal path, so no HDR on Mac.

**Done well.**
- 10-foot UI and remote control are first-class.
- Excellent refresh-rate switching and passthrough on Linux, Android and Windows.
- Proves one C++ codebase can run on TVs, phones, desktops and now the web.

### 2.11 VLC

**How it is built.**
- `libvlc` core with 337 plug-in modules in the macOS build (`libavcodec_plugin`, `libvideotoolbox_plugin`, `libcaopengllayer_plugin`, …).
- VLC 3.0.24 on macOS uses a native Cocoa UI (`modules/gui/macosx`) and still bundles `Growl.framework` and `Breakpad.framework`. Windows/Linux use Qt.
- VLC 4 (master, `4.0.0-dev`) moves the desktop UI to **Qt 6 Quick (QML)** with a media library. Apple video output has a `VLCSampleBufferDisplay` path (AVFoundation) and Picture-in-Picture.

**Timeline.** 3.0 shipped in 2018 and is still the current line in 2026. VLC 4 has been in development for years and is unreleased.

**Flaws.**
- Different UI toolkits per platform → different UX per platform.
- A very long release gap (3.0 → 4.0) shows the cost of rewriting UI and core at the same time.

**Done well.**
- libvlc is the most portable embeddable engine (LGPL), used on every platform including mobile and TV.
- The module system lets each OS use its own decoders and outputs.

### 2.12 mpv

**How it is built (source and release).**
- C core with demux, decode (FFmpeg), filters, audio out, video out.
- Video outputs in `video/out/`: `vo_gpu` (classic), **`vo_gpu_next`** (libplacebo), and back-ends for Vulkan, D3D11, OpenGL, Wayland, DRM, Android, plus macOS Swift layers `gl_layer.swift` and `metal_layer.swift`.
- **libmpv render API** (`include/mpv/render.h`) supports only **OpenGL, Direct3D 11 and a slow software path**. There is no Vulkan or Metal render API for embedding.
- Windows release: one 57 MB statically linked `mpv.exe` plus `vulkan-1.dll`.

**Why this matters.**
mpv's best output (gpu-next with Vulkan/Metal, HDR, tone mapping) works when mpv **owns its window**.
When an app embeds libmpv inside its own UI, it usually gets the OpenGL path.
That one API limit explains why Plex Desktop, Jellyfin Desktop and IINA lag mpv itself on HDR.

**Done well.**
Best-in-class quality, scripting (Lua, JS), JSON IPC control, small and fast.

### 2.13 IINA

- Swift + AppKit, universal binary; `Sparkle.framework` for updates; `iina-cli` and a Safari/Chrome "Open in IINA" extension.
- `libmpv.2.dylib` reports **mpv v0.41.0**, on FFmpeg 8 (`libavcodec.63`).
- Rendering: `ViewLayer` subclasses **`CAOpenGLLayer`** (OpenGL).
- Plug-in system: a JavaScript API (`JavascriptAPI*.swift`, about 20 files) on JavaScriptCore, with sidebar views, overlays, menus and HTTP.
- Flaws: macOS only by design; OpenGL limits HDR/EDR output.
- Done well: proves a fully native UI over libmpv feels better than any web wrapper, at 201 MB.

### 2.14 MPC-HC and MPC-BE (Windows)

- **MPC-HC 2.8.4**: `mpc-hc64.exe` (14 MB) plus **LAV Filters** (`LAVVideo.ax`, `LAVSplitter.ax`, FFmpeg as `avcodec-lav-63.dll`) plus **MPC Video Renderer** (`MpcVideoRenderer64.ax`, Direct3D 11) plus MediaInfo.
- **MPC-BE 1.9.2**: one 34 MB executable with its filters built in.
- Both are DirectShow players. DirectShow lets users swap decoders and renderers (madVR, MPC VR).
- Flaws: Windows only; DirectShow is a legacy Microsoft API; the UI is dated Win32/MFC.
- Done well: tiny, fast, renderer choice gives top-tier HDR and refresh-rate handling on Windows. The **pluggable renderer** idea is worth copying.

### 2.15 PotPlayer (public info only)

Windows-only freeware owned by Kakao (formerly Daum), closed source.
It is a DirectShow/Media Foundation player with built-in codecs and madVR support.
Users like its breadth of settings; the settings maze is also its main UX problem.
We did not download it.

### 2.16 Infuse for Mac (public info only)

Infuse is sold through the Mac App Store, so there is no free direct download to fingerprint.
User reports suggest a **hybrid engine**: Firecore's own FFmpeg-based engine for most files, and Apple's AVFoundation path for Dolby Vision.
Reported weak spots on Mac: Dolby Vision Profile 8.1 stalls, frame-rate matching issues (for example 24p judder on 90 Hz Vision Pro), audio offset with frame-rate matching.
Done well: native Swift UI on every Apple platform; reads Plex, Jellyfin, Emby and file shares directly, so the server matters less.

### 2.17 Stremio

**How it is built.**
- **stremio-core** is a Rust library ("the Rust engine that powers every Stremio app"). For the web it is compiled to WebAssembly (`@stremio/stremio-core-web`).
- **stremio-web** is React 18 + react-aria for accessible focus handling.
- **Shells:**
  - v4 (all desktop): Qt 5 + QtWebEngine + libmpv + a bundled Node.js "streaming server" (`server.js`, `node`, `ffmpeg`).
  - v5 Windows (`stremio-shell-ng`): **Rust** using `native-windows-gui`, **WebView2** (Edge), and `libmpv2`.
  - v5 macOS 5.1.26: native AppKit + **WKWebView** (links `WebKit`) loading `https://web.stremio.com/`, plus `libmpv.2.dylib` (mpv v0.41.0), `node`, `server.js`, `ffmpeg`/`ffprobe`.
- The macOS bundle still carries Homebrew-style extras (X11, libplacebo, glib).

**Flaws.**
- A second runtime (Node.js) runs beside the app for streaming — more memory, more update surface.
- The UI is hosted remotely, so the desktop app depends on a live website.

**Done well.**
- **One Rust core shared across web, desktop and mobile**, with thin native shells per OS. This is the most modern client architecture in our set.
- Using the OS web view (WebView2/WKWebView) instead of bundling Chromium cut the shell size.

### 2.18 Channels DVR (server)

- The installer downloads separate binaries from `cdn.channelsdvr.net`: `channels-dvr`, `ffmpeg`, `ffprobe`, `comskip`, `ffmpeg-dl`.
- `channels-dvr-darwin-arm64` is a **single 97 MB Go 1.26 binary**.
- Packages seen in the binary: `gin` and `echo` (HTTP), `go.etcd.io/bbolt` (embedded key-value database), `bleve`/`bluge` (search), `goja` (a JavaScript engine), `chromedp` (drives Chrome, likely for TV-provider logins), `mp4ff` (MP4 packaging), `quic-go`, **`tailscale.com`** (built-in private remote access), `onnxruntime_go` (ML), `prometheus` (metrics), `sentry-go` (crash reports), `parquet-go`/Arrow (analytics files).
- Flaws: proprietary; a key-value store makes ad-hoc queries harder than SQL.
- Done well: one static binary per platform; FFmpeg kept as a swappable separate binary; **remote access without port forwarding** via embedded Tailscale.

---

## 3. Cross-cutting patterns and lessons

### 3.1 The "web UI + Chromium + mpv" desktop pattern is the root of most desktop complaints

Seen in: Plex Desktop/HTPC, PMP, JMP/Jellyfin Desktop, Stremio v4, Emby Theater.
What it costs:
- **Two engines.** Chromium (150–330 MB) plus mpv plus FFmpeg. Apps land at 450–620 MB.
- **OpenGL bridge.** libmpv's embed API offers OpenGL or D3D11 only. On macOS, OpenGL means no real HDR and no modern colour management. Jellyfin Desktop literally forces sRGB to avoid oversaturation.
- **Pinned, ageing stacks.** Plex is on Qt 6.2.4 (2022); Emby Theater was trapped on Electron 9 by PPAPI.
- **Web focus model on TVs.** The 10-foot HTPC experience inherits web scrolling and focus quirks.

**Lesson for us:** the video surface must be native and own the display (HDR metadata, refresh rate, colour space).
UI can be shared, but it should sit **above** a native video layer, not host it.

### 3.2 Who gets video right

mpv (when it owns the window), MPC-HC + MPC VR/madVR, Kodi on Linux/Android, Infuse on Apple.
All of them talk to the platform's native presentation path (D3D11/DXGI, Vulkan, AVFoundation/Metal, Android SurfaceView).

**Lesson:** pick per-platform native video output from day one: Metal/AVSampleBufferDisplayLayer on Apple, D3D11/DXGI on Windows, Vulkan/VA-API/DRM on Linux, Media3 on Android.
If we use libmpv, plan to contribute or wrap a **Vulkan/Metal render path** rather than accept OpenGL.

### 3.3 Shared core, thin native shells

Stremio's Rust core (compiled to WASM for web) with native shells is the cleanest model we saw.
Plexamp's move from Electron to Tauri and Emby's move to WinUI 3 point the same way.
**Lesson:** put domain logic (library model, API client, sync, playback decisions) in one shared core (Rust is the strongest candidate).
Use the OS web view or a native toolkit for UI per platform; avoid bundling Chromium.

### 3.4 Server language and structure

| Server | Language | Lesson |
|---|---|---|
| Plex | C++ + Python 2.7 leftovers | Fast, but legacy never dies once shipped. |
| Jellyfin | C# .NET 10 | Good tooling, OpenAPI; inherited structure and in-process plug-ins hurt. |
| Emby | C# .NET 6 (out of support) | Runtime upgrades must be routine, not projects. |
| Channels | Go, one binary | Small, easy to deploy, built-in remote access. |

**Lesson:** prefer a single static binary (Go or Rust), keep FFmpeg as a separate, swappable process, and make runtime upgrades part of every release.

### 3.5 Transcoding

- Everyone shells out to an FFmpeg fork (Plex, Jellyfin, Emby, Channels, Stremio).
- Jellyfin's 8,000-line `EncodingHelper` shows the danger of string-building per GPU vendor.
- Plex keeps a big list of per-device XML profiles.

**Lesson:** model the pipeline as typed data (source → decode → filters → encode → package) and generate FFmpeg arguments from it per hardware back-end, with tests per back-end.
Let clients **report their own capabilities** instead of keeping server-side device lists.
Track upstream FFmpeg closely; avoid a private fork if possible.

### 3.6 API design

- Jellyfin's OpenAPI + generated SDKs is the best practice in this set.
- Breaking changes still hurt (12.0 dropped `/emby/` routes; plug-ins broke).

**Lesson:** OpenAPI-first, versioned API, generated SDKs for every client language, and a written deprecation window.

### 3.7 Plug-ins and extensions

| Model | Example | Risk |
|---|---|---|
| In-process .NET assemblies | Jellyfin, Emby | Crashes and breaks on every major version. |
| Embedded Python | Kodi, legacy Plex | Python 2→3 broke Kodi add-ons; Plex still carries 2.7. |
| Scripting in the player | mpv Lua/JS, IINA JS, Plex mpv scripts | Powerful; must scope secrets (Plex exposes the user token). |
| Out-of-process HTTP add-ons | Stremio add-on protocol | Isolated and language-neutral. |
| Swappable filters/renderers | DirectShow (MPC-HC) | Great flexibility; Windows only. |

**Lesson:** run server plug-ins **out of process** behind a versioned API (HTTP or WASM sandbox), with explicit permissions.

### 3.8 Database and metadata

- Plex: one big SQLite file; Jellyfin: EF Core + SQLite with painful migration; Emby: raw SQLite; Kodi: per-device SQLite/MySQL; Channels: bbolt.
- Jellyfin 10.11's migration reports show that ORM queries must be designed for very large libraries.

**Lesson:** plan the schema for 100k+ items, test migrations on big real libraries before release, and keep PostgreSQL as an option for large installs.

### 3.9 Packaging and size

- Homebrew-style FFmpeg/mpv builds drag in X11, OCR, Python and encoders (JMP 453 MB, Stremio 259 MB).
- Plex's selective FFmpeg build (disable all, enable needed) and musl-based Linux package are good counter-examples.

**Lesson:** build our own minimal codec set per platform, list licenses per binary, and track app size as a release metric.

### 3.10 Licensing notes (for the tech-stack evaluation)

- mpv can be built as **LGPL** libmpv; Jellyfin, Kodi, MPC-HC, IINA are GPL — read for ideas only, per the clean-room rule.
- Plex and Emby clients ship LGPL/GPL libraries alongside proprietary code; PMP source was published under GPLv2 because of that.

---

## 4. Evidence log

All downloads came from vendor websites or vendor GitHub releases.
Nothing was executed.
Extracted folders were deleted after recording findings; the original archives remain in `_teardown-cache/` (git-ignored).

### 4.1 Binaries downloaded

| App | Version | URL | SHA-256 | Size |
|---|---|---|---|---|
| Plex Media Server (macOS) | 1.43.5.11079 | https://downloads.plex.tv/plex-media-server-new/1.43.5.11079-b3b13e506/macos/PlexMediaServer-1.43.5.11079-b3b13e506-universal.zip | 8ce69b4ca2ab80f6a04bf93621f61111b4605dc3b66883cd59edacc2458bc476 | 160 MB |
| Plex Media Server (Linux deb) | 1.43.5.11079 | https://downloads.plex.tv/plex-media-server-new/1.43.5.11079-b3b13e506/debian/plexmediaserver_1.43.5.11079-b3b13e506_amd64.deb | 74e9a71c97e06d6e925cc4398279141fd838ee9df446f90e769614fa2c87a206 | 80 MB |
| Plex Desktop (macOS) | 1.115.0.426 | https://downloads.plex.tv/plex-desktop/1.115.0.426-4e960a1d/macos/Plex-1.115.0.426-4e960a1d-universal.zip | 273fbc9b36938772abc5c5579923d758a6c9c158cd1d9c0f0689627d5f1af14f | 256 MB |
| Plex HTPC (macOS) | 1.71.1.346 | https://downloads.plex.tv/htpc/1.71.1.346-f62ce923/macos/PlexHTPC-1.71.1.346-f62ce923-universal.zip | 98d7fe76c010945f261ae5ad0f83253973aad834d743fe9d6135f7ae6db165da | 257 MB |
| Plex Media Player (macOS, legacy) | 2.58.0.1076 | https://downloads.plex.tv/plexmediaplayer/2.58.0.1076-38e019da/PlexMediaPlayer-2.58.0.1076-38e019da-macosx-x86_64.zip | 1f0bd7da73891215d44fd17b16ef20d0e9a40d7128828f1561f406221183eb53 | 97 MB |
| Jellyfin Media Player (macOS arm64) | 1.12.0 | https://github.com/jellyfin/jellyfin-desktop/releases/download/v1.12.0/JellyfinMediaPlayer-1.12.0-AppleSilicon.dmg | 272412af869f5278b93c16cda2657de3cda50e595a68a1c062b8dff5e40980bc | 193 MB |
| Jellyfin Server (macOS arm64) | 12.4 | https://sfo1.mirror.jellyfin.org/files/server/macos/stable/v12.4/arm64/jellyfin_12.4-arm64.tar.xz (redirect from repo.jellyfin.org; Jellyfin-run mirror) | c107d4e0d85e8ba12924c9114d2a8ad43e9d83540a67923dbef788b93311fe2d | 96 MB |
| Emby Server (macOS arm64) | 4.10.2.0 | https://github.com/MediaBrowser/Emby.Releases/releases/download/4.10.2.0/embyserver-osx-arm64-4.10.2.0.zip | 6f4afc702d4f62b5879b543151dd327e41ec994c4b23038b42b583b13ff155c1 | 144 MB |
| IINA | 1.5.0 | https://github.com/iina/iina/releases/download/v1.5.0/IINA.v1.5.0.dmg | 8fad50479b10e09645053457cec46bd53d054ced2242cfe68f74586735a20dc7 | 112 MB |
| mpv (macOS 15 arm) | 0.41.0 | https://github.com/mpv-player/mpv/releases/download/v0.41.0/mpv-v0.41.0-macos-15-arm.zip | 489cf6a54f57c54f86ad8d7cedaf5bb26848770d58dc059021214e2f689ee799 | 43 MB |
| mpv (Windows x64) | 0.41.0 | https://github.com/mpv-player/mpv/releases/download/v0.41.0/mpv-v0.41.0-x86_64-pc-windows-msvc.zip | 4e197f729f5071c6772f35fffd96e0f36e3e8a044bd9479b136bb09b7c6a80ff | 80 MB |
| MPC-HC (x64) | 2.8.4 | https://github.com/clsid2/mpc-hc/releases/download/2.8.4/MPC-HC.2.8.4.x64.zip | 9feb91e27407ec048d7fe3722db0f5f06debf9841d7879bd920ab787f9b098ae | 29 MB |
| MPC-BE (x64) | 1.9.2 | https://github.com/Aleksoid1978/MPC-BE/releases/download/1.9.2/MPC-BE.1.9.2.x64.7z | 780a6ebf5ea5b86eb0668db13c28ce0b5701716b836c80b854ab5a0394a505f9 | 14 MB |
| VLC (macOS arm64) | 3.0.24 | https://download.videolan.org/pub/videolan/vlc/3.0.24/macosx/vlc-3.0.24-arm64.dmg | 64a89d93cdd30b0e97131743e246373db82d6826ea882d265d46d74b136da2b7 | 55 MB |
| Stremio (macOS arm64) | 5.1.26 | https://dl.strem.io/stremio-shell-macos/v5.1.26/Stremio_arm64.dmg | f85286f24856e78d7160eb493e6e86994871979a10bc02aa55470c893346fbb4 | 113 MB |
| Stremio (Windows x64) | 5.0.24 | https://dl.strem.io/stremio-shell-ng/v5.0.24/StremioSetup-v5.0.24_x64.exe | 12dc718e02773d747f85d5aac765cf73915b63c582ea799cc4f9b880f1242842 | 80 MB |
| Stremio (macOS, old shell) | 4.4.106 | https://dl.strem.io/mac/v4.4.106/Stremio+4.4.106.dmg | 94d27d8b06ce96ed26d09ae12545ecb218c704955773e5861fe78519a3ae64e4 | 113 MB |
| Channels DVR installer (macOS) | 2026-09-22 build | https://channels-dvr.s3.amazonaws.com/InstallChannelsDVR.zip | 2e964d8e9830fe63944698557097d6ed0dc901f59d1fcc0f34ea205b26dfd35b | 6.3 MB |
| Channels DVR setup script | current | https://getchannels.com/dvr/setup.sh | d02de3b08df2e41961096cff835b2b0a948bf38d70816a4b6325d8a011c74990 | 4 KB |
| Channels DVR server (darwin-arm64) | 2026.10.24.0621 | https://cdn.channelsdvr.net/dvr/2026.10.24.0621/channels-dvr-darwin-arm64 | 884302f25fc93a7eb9597c16ce6fb65b1cd192d33e3efd03cbd03a0e06b48469 | 97 MB |

### 4.2 Source read (GitHub codeload tarballs of the default branch, fetched 2026-10-28)

Commit hashes could not be recorded: the GitHub API rate-limited us, and git clones were blocked by the sandbox.
Version files at fetch time are noted.

| Repo | Version marker |
|---|---|
| jellyfin/jellyfin | `SharedVersion.cs` 13.0.0 |
| jellyfin/jellyfin-web | `package.json` 13.0.0 |
| jellyfin/jellyfin-desktop (and redirected jellyfin-media-player) | `VERSION` 2.0.0-dev |
| jellyfin/jellyfin-vue | 0.3.1 |
| plexinc/plex-media-player | archived; Qt 5.9.5 era |
| MediaBrowser/emby-theater-electron | 3.0.21 |
| xbmc/xbmc | `version.txt` 23.0 ALPHA1 |
| videolan/vlc | 4.0.0-dev |
| mpv-player/mpv | 0.41.0 |
| iina/iina | master after 1.5.0 |
| clsid2/mpc-hc, Aleksoid1978/MPC-BE | master |
| Stremio/stremio-shell, stremio-shell-ng (5.0.27), stremio-web (5.0.0-beta.43), stremio-core | master |

### 4.3 Not obtained, and why

| Item | Reason |
|---|---|
| Kodi 21.3 macOS dmg | Vendor redirector sent us to a third-party university mirror; outside "vendor sources only". Used source + mirror listing instead. |
| Plexamp desktop 4.50.6 | plexamp.com did not load through the network filter; guessed CDN paths returned 403. Public info only. |
| New Emby for Windows (WinUI 3) | Microsoft Store only. |
| Infuse for Mac | Mac App Store only; no free direct download. |
| PotPlayer | Proprietary; public info only by choice. |
| Plex Desktop / HTPC Windows builds | Skipped to save disk; macOS universal builds cover the architecture. |
| Jellyfin Desktop 2.0 binary | Only available as CI "nightly" artifacts (nightly.link), not a vendor release; source read instead. |
| VLC 4 binary | Unreleased (nightlies only). |

### 4.4 Public sources used

- Plexamp desktop move to Tauri: [The Desk, Sept 2026](https://thedesk.net/2026/09/plexamp-new-app-desktop-windows-mac-linux/)
- Plex 2019 desktop app and end of PMP/HTPC support: [Plex blog "Desktop AF"](https://www.plex.tv/en-ca/blog/desktop-af/), [TechRadar](https://www.techradar.com/news/plex-has-released-a-new-desktop-app-for-home-streaming-and-you-can-get-it-now)
- Plex HTPC and the new experience: [Plex forum thread, Nov 2024](https://forums.plex.tv/t/plex-htpc-new-experience/896867)
- Jellyfin 12.0 versioning change: [Linuxiac](https://linuxiac.com/jellyfin-12-0-media-server-released-with-faster-database-modern-ui/), [JellyWatch](https://jellywatch.app/blog/jellyfin-12-release-everything-you-need-to-know)
- Jellyfin 10.11 EF Core migration: [AlternativeTo](https://alternativeto.net/news/2025/10/jellyfin-10-11-migrates-to-ef-core-boosts-speed-drops-32-bit-arm-support), [JellyWatch retrospective](https://jellywatch.app/blog/jellyfin-10-11-ef-core-migration-chaos-lessons-learned-2026) (third-party; treat numbers as reported, not verified)
- Jellyfin Desktop 2.0.0 pre-release notes: [GitHub release](https://github.com/jellyfin/jellyfin-desktop/releases/tag/v2.0.0)
- New Emby Windows/Xbox app: [Emby blog, Dec 2024](https://emby.media/community/blogs/entry/578-the-new-emby-app-for-windows-xbox)
- Infuse on Mac user reports: [Firecore DV 8.1 thread](https://community.firecore.com/t/dolby-vision-profile-8-1-startup-picture-and-video-stalling-issue-in-infuse-on-mac/60507), [Vision Pro frame-rate thread](https://community.firecore.com/t/24-25p-playback-judder-on-m5-vision-pro-due-to-90-hz-frame-rate-matching-issue/60315)

Facts marked "public info" from memory (for example Kodi and VLC history, PotPlayer ownership) were not re-verified this session.
