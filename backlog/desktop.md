# Backlog: desktop app for Windows and Linux (`DSK`)

Plan: [plans/04-desktop-windows-linux.md](../plans/04-desktop-windows-linux.md). Format: [program plan §8](../plans/00-program-plan.md).
Priority: `P0` must for its phase · `P1` should · `P2` could · `P3` later. Size: `S` ≤ 3 days · `M` ≤ 2 weeks · `L` ≤ 4 weeks · `XL` split first.

### Epic DSK-E01 — The overlay gate (Phase 0)
Prove a transparent web view can sit over native HDR video, or switch to Qt.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DSK-001 | Spike: transparent WebView2 over mpv child window, Windows 11 HDR | spike | P0 | 0 | L | — | A1, D2 | All Windows tests in plan §6 pass: HDR10, frame pacing, z-order, refresh switch, passthrough, memory. |
| DSK-002 | Decision: Tauri overlay or Qt 6/QML fallback | decision | P0 | 0 | S | DSK-001, DSK-003, DSK-004 | A1 | Decision record with spike evidence merged. |
| DSK-003 | Spike: overlay on Linux X11 and KDE Plasma 6 Wayland | spike | P0 | 0 | M | DSK-001 | D2 | X11 overlay works; Wayland works or degrades to SDR with a note. |
| DSK-004 | Spike: shared UI performance in WebKitGTK | spike | P0 | 0 | M | — | D5 | TV-web budgets met on mid-range Linux laptop, or CEF/Qt option recorded. |
| DSK-005 | Baseline: compare HDR against Jellyfin Desktop 2.0 on same monitor | test | P1 | 0 | S | DSK-001 | D2 | Side-by-side notes show our HDR is correct where the OpenGL + sRGB path is not. |

### Epic DSK-E02 — Shell and windowing
A light, native-feeling desktop shell around the shared UI.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DSK-010 | Tauri v2 shell skeleton loading the shared web app | infra | P0 | 1 | M | DSK-002 | A10 | Shell boots the shared UI on Windows and Linux in CI builds. |
| DSK-011 | Link shared core in-process via Tauri commands | feature | P0 | 4 | M | CORE-013 | A2 | Every core facade reachable from the UI. |
| DSK-012 | Custom title bar with native window controls per OS | feature | P0 | 4 | S | DSK-010 | — | Drag, snap, maximise and close behave natively on Windows, GNOME and KDE. |
| DSK-013 | Single instance and deep-link handling | feature | P0 | 4 | S | DSK-010 | J6 | Invite links open the running app at the right screen. |
| DSK-014 | Multi-monitor window memory and fullscreen per monitor | feature | P1 | 4 | S | DSK-010 | — | Window reopens on its last monitor; fullscreen stays on that monitor. |
| DSK-015 | System tray / notification-area menu | feature | P1 | 4 | S | DSK-010 | — | Tray shows now playing with play/pause and quit. |
| DSK-016 | Mini-player window (always on top) | feature | P1 | 4 | M | DSK-020 | — | Mini-player controls playback and returns to full window. |
| DSK-017 | Design: desktop windowed layouts and title bar | design | P0 | 3 | M | — | J4 | Approved layouts from 960×600 up to 4K. |

### Epic DSK-E03 — Video engine and display
Kodi-class picture: HDR, refresh matching, nearly any file.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DSK-020 | LGPL libmpv build pipeline (Windows, Linux; x64, ARM64) | infra | P0 | 1 | M | — | A8 | CI produces LGPL-only libmpv + FFmpeg; licence check passes. |
| DSK-021 | Windows video surface: mpv `gpu-next` in child HWND under WebView2 | feature | P0 | 4 | L | DSK-001, DSK-020 | A1, D1 | Production version of the spike passes the spike tests. |
| DSK-022 | Linux video surface: X11 child window and Wayland subsurface | feature | P0 | 4 | L | DSK-003, DSK-020 | A1, D1 | Plays on GNOME Wayland, KDE Wayland and X11 sessions. |
| DSK-023 | `tauri-mpv` PlayerAdapter for the shared UI | feature | P0 | 4 | M | WEB-013, DSK-021 | A1 | Shared player UI controls mpv with no desktop-only UI code. |
| DSK-024 | Hardware decoding defaults and fallbacks | feature | P0 | 4 | S | DSK-021 | D1 | D3D11VA/VAAPI/NVDEC used when available; software fallback logged. |
| DSK-025 | Windows HDR on/off switching per monitor | feature | P0 | 4 | M | DSK-021 | D2, J5 | HDR content turns Windows HDR on and restores it after, if the user allows. |
| DSK-026 | Dolby Vision tone-mapping to HDR10/SDR with visible note | feature | P0 | 4 | S | DSK-021 | D2 | DV files play with correct colours and the stream panel says "tone-mapped". |
| DSK-027 | Refresh-rate matching on Windows | feature | P0 | 4 | M | DSK-021 | D3, J5 | 23.976 content switches the display and restores on exit. |
| DSK-028 | Refresh-rate matching on Linux (xrandr; KDE/wlroots where available) | feature | P1 | 4 | M | DSK-022 | D3 | Works on X11 and KDE; other compositors show "not available here". |
| DSK-029 | Linux HDR enablement per compositor | feature | P2 | 6 | M | DSK-022 | D2 | HDR10 output on KDE Plasma 6 verified; others stay SDR. |
| DSK-030 | Subtitle style settings mapped to mpv/libass | feature | P0 | 4 | S | DSK-023 | D7, J9 | User subtitle styles apply; ASS files keep authored styling. |
| DSK-031 | mpv live stats in stream-details panel | feature | P0 | 4 | S | DSK-023, WEB-056 | D4, J5 | Panel shows decoder, refresh, dropped frames, audio mode, HDR in/out. |

### Epic DSK-E04 — Audio
Bit-perfect sound to the receiver.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DSK-040 | Design: audio device picker and passthrough settings | design | P0 | 3 | S | — | D3 | Approved picker with format checkboxes and test tone. |
| DSK-041 | WASAPI exclusive mode with passthrough formats | feature | P0 | 4 | M | DSK-021 | D3, J5 | TrueHD Atmos and DTS-HD MA reach an AV receiver untouched. |
| DSK-042 | PipeWire/ALSA HDMI passthrough on Linux | feature | P0 | 4 | M | DSK-022 | D3 | TrueHD and DTS-HD passthrough work on lab Linux machines. |
| DSK-043 | Passthrough test tone and fallback explanation | feature | P0 | 4 | S | DSK-041 | D3, D4 | Failed passthrough falls back to PCM with a plain-language note. |
| DSK-044 | Device quirk table for receivers and drivers | feature | P1 | 5 | S | DSK-043 | D3 | Known quirks auto-apply; table updatable without app release. |
| DSK-045 | Bit-perfect music output (exclusive mode) for music mode | feature | P1 | 6 | S | DSK-041 | J8, D16 | FLAC plays bit-perfect at source sample rate. |

### Epic DSK-E05 — Desktop integrations and HTPC mode
Feel at home on the PC and on the TV.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DSK-050 | Windows System Media Transport Controls | feature | P0 | 4 | S | DSK-023 | — | Media keys and Windows media overlay control playback. |
| DSK-051 | Linux MPRIS over D-Bus | feature | P0 | 4 | S | DSK-023 | — | GNOME and KDE media widgets control playback. |
| DSK-052 | Remappable keyboard shortcuts and `?` sheet | feature | P0 | 4 | S | DSK-023 | — | Every shortcut remappable and listed. |
| DSK-053 | Design: HTPC 10-foot mode on the desktop | design | P0 | 3 | S | TVW-010 | D5 | Approved specs reusing TV components plus gamepad map. |
| DSK-054 | HTPC mode using TV-web components | feature | P0 | 4 | M | DSK-053, TVW-013 | D5 | Full browse and play with remote or gamepad only. |
| DSK-055 | Gamepad input (XInput, SDL) and CEC-as-keyboard mapping | feature | P0 | 4 | M | DSK-054 | D5 | Gamepad map works per spec on Windows and Linux. |
| DSK-056 | Power actions and launch-in-HTPC option | feature | P1 | 4 | S | DSK-054 | — | Sleep/shutdown from app; app can start at login in HTPC mode. |
| DSK-057 | Play local files dropped onto the window | feature | P2 | 6 | M | DSK-023 | D1 | Local file plays without a server; admins can add to library. |
| DSK-058 | Offline downloads on desktop via core download manager | feature | P1 | 6 | M | CORE-071 | J7, D15 | Downloads finish or explain why; play offline. |

### Epic DSK-E06 — Packaging, updates and signing prep
Install cleanly, update safely, sign later.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DSK-060 | MSI installer (x64, ARM64) | infra | P0 | 4 | M | DSK-010 | — | Clean install and uninstall on Windows 10 and 11. |
| DSK-061 | Flatpak manifest with permissions for GPU, audio, D-Bus | infra | P0 | 4 | M | DSK-010 | — | Flatpak plays with passthrough and MPRIS on lab machines. |
| DSK-062 | AppImage, deb and rpm builds | infra | P1 | 4 | M | DSK-010 | — | Packages install on Ubuntu LTS and Fedora. |
| DSK-063 | Tauri updater with stable and beta channels | infra | P0 | 4 | M | DSK-060 | — | App updates itself from a signed manifest; rollback tested. |
| DSK-064 | Signing preparation: CI slots, updater keys, repo GPG keys | infra | P0 | 4 | S | DSK-063 | — | Keys stored as CI secrets; signing steps present but disabled. |
| DSK-065 | Flathub submission | infra | P1 | 5 | S | DSK-061 | — | App listed on Flathub. |
| DSK-066 | MSIX package and Microsoft Store submission | infra | P2 | 6 | M | DSK-060 | — | MSIX passes Store certification. |
| DSK-067 | Open-source notices and LGPL relinking instructions | docs | P0 | 4 | S | DSK-020 | A8 | Notices screen and relinking guide ship with every build. |

### Epic DSK-E07 — Quality and accessibility
Prove it on real hardware, every release.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DSK-070 | Automated mpv playback tests over reference library on CI | test | P0 | 4 | M | DSK-020 | D1 | ≥ 95% of reference files direct-play in CI runs. |
| DSK-071 | HDR, refresh and passthrough lab checklist per release | test | P0 | 4 | S | DSK-027, DSK-041 | D2, D3 | Checklist signed off on Windows HDR monitor, LG OLED and receiver. |
| DSK-072 | Linux distro matrix runs (Ubuntu, Fedora KDE, X11, Steam Deck) | test | P1 | 4 | M | DSK-061 | — | Matrix results recorded each release. |
| DSK-073 | Playwright suite against desktop build via Tauri WebDriver | test | P0 | 4 | S | DSK-010, WEB-091 | — | Shared UI end-to-end tests pass in the desktop shell. |
| DSK-074 | Screen-reader pass (NVDA, Narrator, Orca) | test | P0 | 4 | S | DSK-010 | P10 | Checklist signed off each release. |
| DSK-075 | Memory and start-time budgets in CI | test | P0 | 4 | S | DSK-021 | D5 | Idle ≤ 150 MB, 4K playback ≤ 400 MB, cold start ≤ 1.2 s. |

### Epic DSK-E08 — Qt 6/QML fallback (only if DSK-002 chooses it)
Same core and mpv layer, different UI shell.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DSK-080 | Qt 6 shell with mpv in its own native window and QML overlay | feature | P3 | 4 | L | DSK-002 | A1 | Passes the same overlay tests as DSK-001. |
| DSK-081 | Rust core bridge for Qt (C ABI / cxx) | feature | P3 | 4 | M | DSK-080 | A2 | QML calls every core facade. |
| DSK-082 | Token export to QML-friendly format | infra | P3 | 4 | S | DSK-080 | A9 | Tokens generate for QML with no hand edits. |
| DSK-083 | Rebuild v1 screens in QML | feature | P3 | 4 | XL | DSK-081 | J4 | Split into per-screen tickets before work starts. |
| DSK-084 | LGPL Qt compliance review | test | P3 | 4 | S | DSK-080 | A8 | Legal sign-off on Qt modules used and linking. |

### DSK-E09 — Planning set v2 (2026-10-29): Windows
Goal: a signed, store-listed Windows app that always restores the display and respects system captions.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DSK-085 | DSK-001 path P3: mpv composition swapchain under composition-hosted WebView2 | spike | P0 | 0 | M | DSK-020 | DSK-001, D-2, engineering/surfaces/windows.md | P3 measured against every plan 04 §6 Windows test; result recorded next to P1 and P2. |
| DSK-086 | Code signing for desktop builds from first public beta | infra | P0 | 3 | S | DSK-064, PGM-033 | SRV-197, engineering/surfaces/windows.md | Every public build and update manifest is Authenticode-signed; signing route (Artifact Signing or OV) recorded. |
| DSK-087 | winget manifest for the desktop app | infra | P1 | 4 | S | DSK-060 | engineering/surfaces/windows.md | `winget install` installs and upgrades the signed MSI. |
| DSK-088 | Microsoft Store listing with the Win32 MSI | infra | P1 | 5 | S | DSK-060, DSK-086, SRV-236 | DSK-066, engineering/surfaces/windows.md | Listing live; silent install passes Store checks; reviewer notes include demo server. |
| DSK-089 | Restore display mode and HDR state after a crash | feature | P1 | 4 | S | DSK-025, DSK-027 | D3, engineering/surfaces/windows.md | Killing the app mid-playback leaves the display at its original mode and HDR state. |
| DSK-090 | Read Windows caption style settings and apply to mpv | feature | P2 | 4 | S | DSK-030 | WEB-037, engineering/surfaces/windows.md | Changing Windows caption settings changes subtitle style unless the user overrides in-app. |

### DSK-E10 — Planning set v2 (2026-10-29): Linux
Goal: settle the LGPL Linux renderer and get a from-source Flathub build.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DSK-091 | Decision D-1: Linux renderer under LGPL | decision | P0 | 0 | S | DSK-003 | A8, PGM-010, engineering/surfaces/linux.md | Option recorded with reasons; plan 04 and DSK-022 updated. |
| DSK-092 | Spike: mpv-owned Wayland window for HDR with our controls | spike | P1 | 4 | M | DSK-091, DSK-003 | DSK-029, D2, A8, engineering/surfaces/linux.md, engineering/core/02-playback-core.md | HDR10 clip shows HDR on KDE 6.4+ and GNOME 48+; controls usable; window stacking behaviour recorded. |
| DSK-093 | Flathub from-source build dry run (Tauri, libmpv, FFmpeg, vendored crates and npm) | infra | P0 | 2 | M | DSK-020 | DSK-061, engineering/surfaces/linux.md | Offline `flatpak-builder` build succeeds in CI from the generated sources. |
| DSK-094 | Reserve and verify Flathub app ID on our domain | infra | P1 | 2 | S | PGM-002 | DSK-065, engineering/surfaces/linux.md | App ID reserved; domain verification passes. |
| DSK-095 | Steam Deck / Steam Machine game-mode profile and Steam Input template | feature | P2 | 5 | S | DSK-054, DSK-055 | DSK-072, engineering/surfaces/linux.md | Launched as a non-Steam game, the app opens in HTPC mode and every action works with the controller. |

### DSK-E11 — Planning set v2 (2026-10-29): consoles and Steam (Tier 3)
Goal: answer the Xbox and Steam questions before committing to them.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DSK-096 | Spike: Solid TV UI + 4K HDR10 playback under 1 GB on Xbox Series S | spike | P3 | 7 | M | WEB-016, DSK-002 | desktop-console-web-server.md §4, engineering/surfaces/tier-3-platforms.md | Memory, HDR10 mode switch, passthrough and DV behaviour measured on a Dev Mode Series S; go/no-go recorded. |
| DSK-097 | Ask Valve about a Steam listing route for a media player | decision | P3 | 6 | S | PGM-002 | linux.md §3, engineering/surfaces/tier-3-platforms.md | Written answer recorded. |

### DSK-E12 — Planning set v2 (2026-10-29): desktop OS floor
Goal: settle the Windows floor for the desktop app before its beta.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DSK-098 | Decide Windows 11-only floor for the desktop app | decision | P1 | 3 | S | — | product/00-product-plan.md DR-44 | Floor recorded; DSK installer and docs match. |
| DSK-099 | Map overlays correctly over HDR on desktop | test | P1 | 4 | S | DSK-001 | spikes/colour-scenarios/RESULT.md | UI and subtitles show at SDR reference white over PQ on Windows. |

