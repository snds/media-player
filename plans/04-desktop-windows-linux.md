# Plan: desktop app for Windows and Linux

_Status: plan for review. Nothing is built. Backlog: [backlog/desktop.md](../backlog/desktop.md) (prefix `DSK`)._
_Inputs: [program plan](00-program-plan.md), [tech-stack evaluation §1, §2, §6](../docs/tech-stack-evaluation.md), [web plan](03-web-and-tv-web.md), [shared core plan](02-shared-core.md)._
_macOS is **not** in this plan. Mac users get the SwiftUI app ([plan 05](05-apple.md))._

## 1. The answer first

The Windows and Linux app is a **Tauri v2 shell** that shows our **shared SolidJS UI in a transparent web view**, layered over a **native libmpv video window** that uses mpv's best renderer (`gpu-next`).
The Rust shared core runs in the same process.

This is how we get what web-wrapped desktop players can't do (D1, D2, D3):
- HDR10 output on Windows HDR displays.
- Automatic refresh-rate switching (for example to 23.976 Hz) for judder-free film.
- Bit-perfect Dolby TrueHD/Atmos and DTS-HD passthrough to an AV receiver (WASAPI exclusive on Windows, ALSA/PipeWire on Linux).
- Styled anime subtitles (libass) and nearly every file format, with no server transcoding.

It also has a **10-foot HTPC mode** for a PC under the TV, driven by a remote, gamepad or keyboard.

**What the teardowns taught us** ([desktop-web-server teardown](../research/teardown/desktop-web-server.md)):
- libmpv's embedding interface (the "render API") offers only OpenGL, D3D11 or software output — no Vulkan or Metal, and no path that keeps full HDR through a host app's own renderer. That is why **Plex Desktop and Jellyfin Media Player have weak HDR**, and why Jellyfin Desktop 2.0 forces OpenGL with sRGB output. So we do **not** embed through the render API. mpv owns its own native child window and swapchain (`gpu-next` on D3D11 or Vulkan), and the UI sits above it.
- **Stremio** is the closest prior art: a Rust core (compiled to WebAssembly for web), thin per-OS shells on the system web view, and libmpv 0.41 for playback. Our design follows the same split, with the core in-process instead of WebAssembly on desktop.
- **Plexamp moved from Electron to Tauri** in September 2026, which supports Tauri as a production shell for a media app.
- **Emby Theater got stuck on Electron 9** because its player depended on the removed PPAPI plugin interface, and had to be rewritten on WinUI 3. Lesson: never let the player depend on a browser-plugin interface; keep the video engine native and the web view replaceable.

**The biggest risk in the whole program** is the overlay: a transparent web view on top of a separate HDR video window. So Phase 0 has a two-week spike with strict pass/fail tests. If it fails, we switch to a **Qt 6/QML shell** that keeps the same Rust core and the same mpv layer (section 7).

## 2. Goals and non-goals

**Goals**
1. Play local-network media with Kodi-class fidelity: ≥ 95% direct play on the reference library (D1).
2. HDR10 output, refresh-rate matching and audio passthrough on Windows 10/11 (D2, D3).
3. Linux on par for SDR and passthrough; HDR "best effort" where the compositor supports it.
4. Same UI and behaviour as the browser app, plus desktop-native features: keyboard shortcuts, media keys, system tray, mini-player, multi-monitor.
5. Low resource use: idle ≤ 150 MB RAM; playing 4K HDR ≤ 400 MB.
6. HTPC mode that rivals Kodi for remote/gamepad use.

**Non-goals**
- macOS (SwiftUI app covers it).
- Dolby Vision output to TVs from a PC (no general PC path exists; we tone-map DV to HDR10 with libplacebo and say so).
- Being a local-files-only player at launch (it is a client of our server; opening local files is a P2 feature).
- Offline downloads in the first desktop release (P1 in Phase 6, reusing the core download manager).

## 3. Journeys and deltas covered

| ID | Coverage |
|---|---|
| J3 Pair | Desktop shows code + QR, or signs in with a passkey via the OS browser |
| J4 Browse and play | Full |
| J5 Enthusiast playback | **Flagship platform** for J5 on PCs |
| J9 Tracks | libass and PGS rendered natively by mpv |
| J12 Diagnose | Stream panel with mpv stats; "Report a problem" bundle |
| J13 Handoff | Send to / receive from other clients |
| D1, D2, D3, D4, D5 (HTPC), D7, D8 | Core of this plan |

## 4. Design plan

### 4.1 Information architecture

Two modes, one app:

| Mode | When | Navigation | Input |
|---|---|---|---|
| **Windowed (desktop)** | Default on PCs | Same as the browser watch surface: top bar with pinned libraries, search, profile. Resizable window, min 960×600. | Mouse, keyboard, touch (Windows tablets) |
| **10-foot (HTPC)** | User choice, or auto when launched fullscreen on a TV-sized display with no mouse movement | Same as the TV web app: left rail, rails, big focus states, overscan-safe margins | Remote (CEC/IR via keyboard events), gamepad (XInput/SDL), keyboard arrows |

The manage surface (admin console) is available in windowed mode only, for admins.

### 4.2 Desktop-native features

- **Title bar**: custom draggable title bar with native window controls (Windows caption buttons; GNOME/KDE conventions on Linux via `decorations` per platform).
- **Media keys and OS media overlay**: Windows System Media Transport Controls; Linux MPRIS (D-Bus).
- **Mini-player**: always-on-top small window with artwork and transport; video PiP for windowed playback.
- **System tray / notification area**: now playing, quit, open.
- **Multi-monitor**: remember window position per monitor; fullscreen on the monitor the window is on; HDR state follows that monitor.
- **Deep links**: `<scheme>://` links from invites open the app.
- **Drag a file onto the window** → offer "add to library" (admins) or "play locally" (P2).

### 4.3 Player chrome

- Shares the web player components. Differences:
  - Controls auto-hide after 2 s; appear only when the cursor is near the bottom/top edges (idea from mpv skins like uosc).
  - Precise scrubbing: trickplay thumbnails + frame step (`,` `.`) + chapter markers.
  - Stream panel shows mpv's live stats: decoder (hardware/software), render API, display refresh, dropped/delayed frames, audio output mode (exclusive/passthrough/shared), HDR metadata in vs out.
  - Audio device picker with "Passthrough: TrueHD, DTS-HD MA, E-AC-3, AC-3, DTS" checkboxes and a test tone.
- **Keyboard shortcuts**: same set as browser (space, ←/→, ↑/↓, F, C, A, I, J/L, M mute, `[`/`]` speed, Ctrl+, settings), all remappable; a shortcut sheet on `?`.

### 4.4 HTPC mode design

- Built from the TV web components (same focus engine, 10-foot tokens).
- Gamepad map: A = OK, B = Back, X = play/pause, Y = tracks, shoulders = ±30 s, triggers = rail page jump, Start = menu.
- Power options: sleep/shutdown/restart from the app (Windows and Linux), optional "start with the PC" and "launch in HTPC mode".
- On-screen keyboard and voice search where the OS offers dictation.

### 4.5 Accessibility

- The web view exposes the DOM accessibility tree to the OS (UI Automation on Windows via WebView2; AT-SPI on Linux via WebKitGTK). Test with NVDA, Narrator and Orca.
- Player state announced via live regions; all shortcuts discoverable; high contrast follows the OS setting on Windows.

### 4.6 Motion

Same tokens as web. On Linux WebKitGTK, cap effects to transform/opacity and test frame pacing (WebKitGTK is slower than Chromium).

### 4.7 Performance budgets

| Metric | Budget (mid-range PC, 2022) |
|---|---|
| Cold start to home (warm cache) | ≤ 1.2 s |
| Idle memory | ≤ 150 MB |
| Memory while playing 4K HDR | ≤ 400 MB |
| Play start, direct play on LAN | ≤ 1.0 s |
| Refresh-rate switch + play | ≤ 3.0 s (display-dependent; measured, not promised) |
| UI frame rate over playing video | 60 fps; zero dropped video frames attributable to UI |
| Installer size | ≤ 60 MB (Windows), ≤ 80 MB (Flatpak excluding runtime) |

## 5. Engineering plan

### 5.1 Architecture

```
desktop/
  src-tauri/
    main.rs               app setup, windows, single-instance, deep links
    commands/             Tauri commands → shared core facades (in-process)
    video/
      mpv.rs              libmpv client: load, properties, events, observe stats
      surface_win.rs      Windows: native child HWND for mpv (gpu-next, d3d11), z-order under WebView2
      surface_linux.rs    Linux: X11 child window / Wayland subsurface for mpv (vulkan or opengl)
      display_win.rs      refresh-rate switching (ChangeDisplaySettingsEx), HDR state (DisplayConfig / DXGI)
      display_linux.rs    xrandr (X11); KDE/wlroots output management where available
      audio.rs            device list; WASAPI exclusive + spdif passthrough; PipeWire/ALSA passthrough
    platform/
      smtc.rs             Windows System Media Transport Controls
      mpris.rs            Linux MPRIS over D-Bus
      tray.rs, power.rs, input.rs (gamepad via SDL/XInput, CEC keyboard mapping)
    updater/              Tauri updater config + channel selection
  ui/                     → web/apps/desktop (the shared SolidJS app with the tauri-mpv player adapter)
```

**How the layers stack (Windows)**
1. A top-level Tauri window, transparent.
2. A native child window behind the web view where **mpv renders with `gpu-next` on D3D11 (or Vulkan)** (`--wid` embedding), so mpv owns the swapchain and can output HDR10. We deliberately avoid mpv's render API (OpenGL/D3D11/software into a host surface), which is the path that cost Plex Desktop and Jellyfin Media Player their HDR.
3. **WebView2** on top with a transparent background draws the UI. When controls hide, the web view draws nothing over the video.
4. Input: the web view receives mouse/keyboard; a thin Rust layer forwards relevant events to mpv (for example, when the UI is hidden).

**Linux**: X11 uses a child window (`--wid`). Wayland uses a subsurface; mpv's Wayland backend and the compositor determine HDR (KDE Plasma 6 has HDR; GNOME is improving). We ship SDR-first on Linux and enable HDR per compositor after testing.

**The player adapter** (`tauri-mpv` in `web/packages/player`) maps the shared `PlayerAdapter` interface onto Tauri commands and events: `load`, `play`, `pause`, `seek`, `setTrack`, `setSubtitleStyle`, `stats`, events for time, buffering, end, error.

### 5.2 Playback specifics

- **mpv build**: LGPL (`-Dgpl=false`) libmpv + LGPL FFmpeg, bundled as shared libraries (decision A8). Hardware decoding: D3D11VA on Windows, VAAPI/NVDEC/Vulkan on Linux, with `hwdec=auto-safe`.
- **HDR (Windows)**: detect HDR state per monitor; offer "switch Windows HDR on for HDR videos" (DisplayConfig API) and switch back after; pass HDR metadata via `target-colorspace-hint`; tone-map Dolby Vision to HDR10/SDR via libplacebo with a visible note (D2).
- **Refresh-rate matching**: map content frame rate to the closest exact display mode (23.976 → 23.976/47.952/119.88 Hz); switch before first frame; restore on exit; user setting "Off / On start / Always".
- **Audio**: WASAPI exclusive mode with `audio-spdif=ac3,eac3,dts,dts-hd,truehd`; detect receiver capabilities from EDID where possible; fallback to shared mode with an on-screen explanation.
- **Subtitles**: libass inside mpv for ASS; PGS native; styling settings from the shared UI written to mpv properties.
- **Decision**: the desktop's capability profile is generous (mpv plays nearly everything), so the core `decision` usually returns direct play; transcodes happen only for remote bandwidth limits.

### 5.3 Packaging, updates and signing

| OS | Formats | Update path |
|---|---|---|
| Windows 10/11 (x64, ARM64) | MSI (WiX via Tauri bundler) and MSIX (Microsoft Store, later) | Tauri updater with signed update manifests (stable/beta channels); Store handles MSIX |
| Linux (x64, ARM64) | Flatpak (Flathub, primary), AppImage, `.deb` and `.rpm` | Flatpak/Flathub updates; AppImage via Tauri updater; deb/rpm via our package repository |

- **Flatpak** needs the right permissions: network, PipeWire/PulseAudio, DRI (GPU), `--device=all` for some audio passthrough cases, Wayland + X11 fallback, D-Bus for MPRIS. libmpv bundled inside the Flatpak.
- **Signing is deferred** (program decision). We still prepare: a code-signing slot in CI, the Tauri updater key pair (stored as a CI secret), Authenticode/MSIX placeholders, and GPG keys for the deb/rpm repository. Unsigned builds go only to internal testers.
- **Licence compliance**: an "Open-source notices" screen; LGPL relinking instructions shipped alongside the libraries.

### 5.4 Testing

- Rust unit tests for display mode selection (frame-rate → mode mapping), audio format negotiation, mpv property mapping.
- Automated playback tests: headless-capable mpv runs over the reference library on Windows and Linux CI runners (decode + A/V sync checks).
- **HDR and passthrough lab tests** (manual + scripted): Windows HDR monitor, LG OLED over HDMI, AV receiver with Atmos/DTS:X; checklist per release.
- Linux matrix: Ubuntu LTS (GNOME Wayland), Fedora KDE (Wayland), an X11 session, Steam Deck desktop mode (Arch-based).
- UI tests reuse the web Playwright suite against the desktop build (Tauri WebDriver).

## 6. Phase-0 spike (the gate)

**S-DSK-1 — transparent web view over native mpv (two weeks)**

| Test | Pass criterion |
|---|---|
| HDR10 on Windows 11 | mpv child window (own `gpu-next` D3D11 or Vulkan swapchain, not the render API) under transparent WebView2 outputs HDR10 (verified by monitor HDR indicator and mpv stats) with UI visible on top |
| Baseline comparison | Same HDR clip looks correct where Jellyfin Desktop 2.0 (OpenGL + sRGB) does not, on the same monitor |
| Frame pacing | 4K24 HDR clip plays 10 min with 0 dropped and ≤ 2 delayed frames while UI controls animate on top |
| Z-order and input | Controls render above video, receive input; no flicker on show/hide, resize, fullscreen toggle, monitor change |
| Refresh-rate switch | 23.976 content switches the display and restores on exit |
| Passthrough | TrueHD Atmos reaches an AV receiver via WASAPI exclusive |
| Linux X11 | Same overlay works on an X11 session (SDR) |
| Linux Wayland (KDE Plasma 6) | Overlay works; HDR either works or degrades cleanly to SDR with a note |
| Memory | Idle ≤ 150 MB, 4K playback ≤ 400 MB |

**Rule:** if any Windows test fails after the two weeks and a one-week extension, we switch to the Qt 6/QML fallback (section 7). Linux Wayland HDR failing alone is *not* a fail (best effort).

**S-DSK-2 — WebKitGTK performance (one week, parallel)**: the shared UI meets the TV-web budgets in WebKitGTK on a mid-range Linux laptop. Fail → evaluate shipping a Chromium-based web view on Linux (CEF) inside the same shell, or move Linux to the Qt fallback.

## 7. Qt 6/QML fallback plan

If S-DSK-1 fails:
- **Shell**: Qt 6 (LGPL, dynamically linked) with QML UI; mpv rendered into its own native child window (not the OpenGL render API, which loses HDR) with QML overlays in a separate transparent top-level window, or via Qt's native window embedding.
- **Kept**: the Rust core (via a C ABI / cxx bridge), the mpv layer, display/audio modules, packaging plan, design tokens (generated to QML-friendly JSON/JS).
- **Lost**: UI code sharing with web; we rebuild screens in QML (estimate +12–16 person-weeks for v1 screens, +2 Qt developers).
- **Licensing**: LGPL Qt with dynamic linking; no Qt modules under GPL-only terms; legal check before commit.
- **Decision ticket**: DSK-002 records the outcome.

## 8. Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Overlay doesn't hold HDR or frame pacing | Core value lost on desktop | S-DSK-1 gate; Qt fallback ready |
| Wayland fragmentation | Linux HDR/overlay bugs | SDR-first; per-compositor enablement; X11 fallback session note |
| WebKitGTK slower than Chromium | Janky UI on Linux | S-DSK-2; transform-only motion; CEF option |
| Audio passthrough device quirks | "No sound" reports | Test tone + format checkboxes; fallback to PCM with a message; device quirk table |
| Refresh-rate switching annoys users (blank screen) | Complaints | Setting with three choices; skip switching for short clips |
| Unsigned builds trigger SmartScreen warnings | Tester friction | Internal-only distribution until signing phase |
| Shell lock-in (the Emby Theater/Electron 9 trap) | Forced rewrite | Player never depends on web-view internals; `PlayerAdapter` boundary; Qt fallback keeps the native layer |
| Two UI paradigms creep in (jellyfin-web's jQuery + React) | Inconsistent UI, slow changes | One paradigm (Solid) for every web shell; lint rule bans other UI libraries |

## 9. Milestones

| Phase | Milestone | Exit test |
|---|---|---|
| 0 | S-DSK-1, S-DSK-2 results; DSK-002 decision recorded | Pass/fail list |
| 1–3 | Shell skeleton kept alive against the web app (low effort) | Boots shared UI, plays SDR |
| 4 | **Desktop beta**: Windows + Linux, HDR10, refresh switching, passthrough, HTPC mode | Exit test from program plan: HDR10 output, refresh switching, WASAPI passthrough on Windows |
| 5 | **Desktop 1.0** with installers and update channels | Install/update tests on clean machines pass |
| 6 | Downloads, local-file playback, Microsoft Store MSIX | Per-epic tests |
