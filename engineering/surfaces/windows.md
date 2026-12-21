# Surface plan: Windows desktop (`windows`)

_Status: engineering plan, documents only. Nothing is built. Written 2026-10-29._
_Contract: [core/05-surface-adapter-contract.md](../core/05-surface-adapter-contract.md). Playback rules: [core/02-playback-core.md](../core/02-playback-core.md). Tests: [core/06-conformance-and-quality.md](../core/06-conformance-and-quality.md)._
_Deep-dive plan: [plans/04-desktop-windows-linux.md](../../plans/04-desktop-windows-linux.md). Backlog: [backlog/desktop.md](../../backlog/desktop.md) (`DSK`). Research: [desktop-console-web-server.md §1](../../research/surfaces/desktop-console-web-server.md), [decompile/standalone-players.md](../../research/teardown/decompile/standalone-players.md), [decompile/plex.md](../../research/teardown/decompile/plex.md), [decompile/stremio-channels.md](../../research/teardown/decompile/stremio-channels.md)._

## 1. Intent

**On Windows we deliver Kodi-class picture and sound inside our own UI.**
That means HDR10 output, refresh-rate matching and bit-perfect TrueHD/DTS-HD passthrough, which no server-ecosystem desktop client does well today (D1–D3).

- **Tier:** Tier 1. Golden-path parity required in both modes.
- **Who uses it:** P1 Enthusiasts with an HTPC under the TV (10-foot mode), P2/P5 admins and curators at a desk (windowed mode with the manage surface), P4 music collectors wanting exclusive-mode output.
- **Two modes, one app** ([plans/04 §4.1](../../plans/04-desktop-windows-linux.md)): **windowed** (desktop density, hover, shortcuts) and **10-foot HTPC** (the TV design, driven by remote, gamepad or keyboard). HTPC mode follows the TV golden path exactly.

## 2. Targets

- **OS:** Windows 10 22H2 and Windows 11 23H2+, on **x64 and ARM64** (Snapdragon X).
- **Windows 10 end date.** Consumer ESU runs **to 12 October 2027** (Microsoft's own page; many sources still say 2026). Windows 10 was ~29.8% of Windows in July 2026, too large to drop at launch. We drop it when ESU ends, which lines up with the 1.0 window ([desktop-console-web-server.md §1.1](../../research/surfaces/desktop-console-web-server.md)).
- **WebView2 Evergreen** runtime (present on Windows 11; installed by our MSI on Windows 10 if missing).
- **GPU tiers:** low = Intel N100/N150 mini-PCs (HEVC 10-bit + AV1 decode, HDMI 2.0 verify); mid = Intel 11th gen+, Ryzen 6000+, GTX 16+; high = RTX 40/50, Arc, RX 7000+ with HDMI 2.1; ARM64 = Snapdragon X (D3D11 video decode works; LGPL ARM64 build verify in CI).
- **Lab:** N100 mini-PC on an LG OLED via HDMI; mid laptop with HDR panel; RTX desktop with an HDR monitor and an AV receiver (Atmos/DTS:X); Snapdragon X laptop; one Windows 10 22H2 machine ([DSK-071](../../backlog/desktop.md)).

## 3. Store & distribution

- **Direct download (primary):** MSI via Tauri/WiX, x64 + ARM64 ([DSK-060](../../backlog/desktop.md)). Self-update via the Tauri updater with **signed update manifests**, stable and beta channels ([DSK-063](../../backlog/desktop.md)). Decompile finding 9: sign every update; Stremio v5 checks only a hash ([00-summary](../../research/teardown/decompile/00-summary.md)).
- **Code signing from the first public beta** ([PGM-033](../../backlog/program.md)), not deferred. **No signing method buys instant SmartScreen trust any more**; reputation builds over days to weeks of downloads, and only once we sign. Every unsigned beta trains users to click through warnings ([desktop-console-web-server.md §1.7](../../research/surfaces/desktop-console-web-server.md)).
  - **Azure Artifact Signing** (formerly Trusted Signing): ~$9.99/month; individuals only in the **US and Canada**; companies need some history (verify).
  - **OV certificate**: ~$150–300/year; key on a hardware token or cloud HSM.
  - EV no longer gives instant trust.
  - Choice depends on the legal entity's country (open question).
- **Microsoft Store: list the Win32 MSI first.** Registration is **free for individuals** since September 2025 (companies pay ~$99 once, verify). A Win32 listing means we host the MSI, it must be signed by a trusted CA and install silently, and **our updater keeps working**. MSIX (Microsoft hosts, signs and updates) comes later only if we want Store-managed updates. Review is automated + manual, ~1–3 business days (verify). IARC age rating. Reviewers must see the app work → **demo server** ([server-targets.md §3](server-targets.md)). Plex, Jellyfin and Kodi are listed; no policy against media-server clients found.
- **winget:** manifest PR to `microsoft/winget-pkgs` (automated validation, moderator merge, usually days). Needs a stable versioned URL and a silent-install switch. Same for the server ([server-targets.md](server-targets.md)).
- **Commerce:** non-game apps may use their own payment system and keep 100% (verify). We plan none in-app.

## 4. Tech stack & how the core links

- **Shell:** Tauri v2 + **WebView2** showing the shared Solid UI (`web/apps/desktop`), with the `tauri-mpv` player adapter ([DSK-023](../../backlog/desktop.md)).
- **Video:** **LGPL libmpv** (`-Dgpl=false`) + LGPL decode-only FFmpeg, built by us ([DSK-020](../../backlog/desktop.md); A8). Every official mpv/Kodi/VLC build is GPL, so none can be reused ([decompile/standalone-players.md](../../research/teardown/decompile/standalone-players.md)). mpv owns its swapchain with **`gpu-next`**; we never use the render API, which forces the older `gpu` renderer and is why Plex Desktop and Jellyfin Media Player have weak HDR (decompile finding 5).
- **Core:** the Rust app core runs **in-process**, called through Tauri commands ([DSK-011](../../backlog/desktop.md); A2). No WASM on desktop.
- **UI bundled**, never loaded from the internet (Stremio's shells load `web.stremio.com`; we don't). A versioned shell ↔ UI message contract (decompile finding 9; Plex's attribute/command "connector" model is a good concept to borrow, [decompile/plex.md](../../research/teardown/decompile/plex.md)).

### 4.1 DSK-001: the overlay spike, three paths — start now

The program's #1 risk: a transparent WebView2 over a separate HDR video surface. **Nobody has published a working recipe** ([desktop-console-web-server.md §1.2](../../research/surfaces/desktop-console-web-server.md)). Constraints: WebView2 supports only **fully opaque or fully transparent** background colour; it renders in a separate process via DirectComposition; DirectComposition composites premultiplied alpha only.

[DSK-001](../../backlog/desktop.md) tests **three paths** (decision D-2 adds the third):

| Path | How | Why try it | Unknowns |
|---|---|---|---|
| **P1. Child HWND + windowed WebView2** | mpv `--wid` child window (`gpu-next`, D3D11) behind a transparent WebView2 in a sibling HWND | Plan 04's original design; `w32_common` is LGPL-safe | Airspace/z-order flicker on resize, fullscreen, monitor change |
| **P2. Child HWND + WebView2 composition hosting** | WebView2 in **visual hosting / composition controller** mode in a DirectComposition tree, mpv child HWND below | Most promising WebView2 mode per research (verify) | Input routing becomes our job; DComp + HWND mixing |
| **P3. mpv composition swapchain** | mpv 0.41 **`--d3d11-output-mode=composition`**: mpv creates a swapchain with no window (`CreateSwapChainForComposition`); host reads `display-swapchain` and places it in the DirectComposition visual tree **under** WebView2's composition-hosted visual | Built for WinUI hosts; one compositor tree, no airspace | Whether WebView2 composition hosting and mpv's swapchain share a tree cleanly; HDR metadata on a composition swapchain (verify) |

Pass criteria are plan 04 §6 (HDR10 with UI visible; 4K24 HDR 10 min with 0 dropped and ≤ 2 delayed frames while controls animate; z-order and input with no flicker; refresh switch; TrueHD Atmos via WASAPI exclusive; memory). **Rule:** at least one path passes every Windows test, or after two weeks plus one-week extension we take the Qt 6/QML fallback ([DSK-002](../../backlog/desktop.md), [DSK-080](../../backlog/desktop.md)). "Now" means the first sprint of Phase 0; it is the critical path for Phase 4.

## 5. Adapter contract implementation

Generated interfaces to implement (contract v0, CORE-127): the Rust traits in [`adapters.rs`](../../core/bindings/api/src/adapters.rs) for the Tauri host, TypeScript [`adapters.ts`](../../core/bindings/adapters/ts/adapters.ts) for the web view, in [`core/bindings/adapters/`](../../core/bindings/adapters/).

| Interface | Windows implementation | Notes / limits |
|---|---|---|
| `PlayerEngine` | libmpv `gpu-next` on D3D11 (Vulkan as option), surface per the DSK-001 winner ([DSK-021](../../backlog/desktop.md)); `hwdec=auto-safe` with D3D11VA ([DSK-024](../../backlog/desktop.md)). | mpv plays nearly everything; decision usually returns direct play ([plans/04 §5.2](../../plans/04-desktop-windows-linux.md)). |
| `DisplayCaps` | Per monitor: DXGI `IDXGIOutput6::GetDesc1` (HDR state, primaries, luminance); `QueryDisplayConfig` for exact rational modes (24000/1001). Also read the 24H2 "video HDR" setting so we don't fight the OS (verify API name). Decode probe tests HEVC rather than assuming (some Dell/HP laptops disable HEVC hardware in firmware, verify). | Re-probe on `WM_DISPLAYCHANGE` and monitor move. |
| `AudioOutputCaps` | WASAPI device list; exclusive-mode format tests; EDID audio blocks where readable; user checkboxes for passthrough formats + test tone ([DSK-040](../../backlog/desktop.md)–[DSK-043](../../backlog/desktop.md)). | Windows is the one surface where **we** control passthrough. |
| `MediaSession` | System Media Transport Controls ([DSK-050](../../backlog/desktop.md)); media keys. | Lock-screen and volume-flyout controls. |
| `SecureStore` | Windows Credential Manager / DPAPI for device refresh tokens (via the `windows` crate). | — |
| `FileStore` | `%LOCALAPPDATA%\<app>` for cache and metadata; downloads in Phase 6 ([DSK-058](../../backlog/desktop.md)). | — |
| `NetworkAccess` | Core networking in-process: mDNS via the OS (Windows 10 1803+) or our own responder ([CORE-025](../../backlog/core.md)); direct → iroh → relay ([CORE-027](../../backlog/core.md)). No local-network permission prompt. Firewall prompt only if the app listens (not in v1). | — |
| `BackgroundWork` | No limits for Win32. Downloads and sync continue while the window is open or tray-resident. Battery saver may throttle; "HDR video streaming on battery" may be off. | — |
| `LauncherIntegration` | Protocol handler `<scheme>://` and single instance ([DSK-013](../../backlog/desktop.md)); jump list "Continue watching" (proposal); tray menu ([DSK-015](../../backlog/desktop.md)). | Start-menu tiles are gone in Windows 11. |
| `InputModel` | Mouse, keyboard, touch, pen; XInput/GameInput gamepads; CEC only via an adapter or vendor tools, so HTPC mode accepts remotes that act as keyboards ([DSK-055](../../backlog/desktop.md)). | Remappable shortcuts with `?` sheet ([DSK-052](../../backlog/desktop.md)). |
| `A11yBridge` | WebView2 exposes the DOM to UI Automation; Narrator and NVDA ([DSK-074](../../backlog/desktop.md)). High contrast → `forced-colors`. Read Windows caption styles (`ClosedCaptionProperties`) and apply to mpv (verify reach from Rust). | — |
| `Notifications` | Toasts for finished downloads (Phase 6) and "new version ready". | — |
| `CastHandoff` | Send to / receive from other clients via server sessions (J13). Not a Cast sender in v1 (proposal). | — |
| `Entitlements` | None in-app; server-verified tokens ([CLD-080](../../backlog/cloud.md)). | — |
| `TelemetrySink` | No-op default (A12); "Report a problem" bundle with mpv stats. | — |
| `Lifecycle` | Single instance, sleep/resume (pause on suspend, reconnect on resume), monitor and HDR changes, power actions in HTPC mode ([DSK-056](../../backlog/desktop.md)), signed self-update with restart. Restore display mode and HDR state on exit **and on crash** (watchdog, proposal). | — |

## 6. Playback specifics

- **HDR10.** Detect HDR per monitor. Offer "switch Windows HDR on for HDR videos" via `DisplayConfigSetDeviceInfo` (`DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE`) and switch back after ([DSK-025](../../backlog/desktop.md)). mpv signals metadata with `target-colorspace-hint=auto`. Plex's Windows app flips HDR the same way and plays a black SDR clip to kick drivers back to SDR ([decompile/plex.md](../../research/teardown/decompile/plex.md)); we test whether that workaround is needed.
- **Dolby Vision.** No general PC path outputs DV to a TV. We tone-map DV to HDR10 (or SDR) with libplacebo and say "tone-mapped" in the stream panel ([DSK-026](../../backlog/desktop.md)). Windows 11 24H2's DV toggle on some laptops covers internal panels only (verify).
- **Refresh rate.** Map content rate to the closest exact mode (23.976 → 23.976/47.952/119.88 Hz) via `SetDisplayConfig`/`ChangeDisplaySettingsEx`, before first frame; restore on exit; setting Off / On start / Always ([DSK-027](../../backlog/desktop.md)). Some TVs blank 2–5 s.
- **Audio.** WASAPI exclusive + IEC 61937 via mpv `audio-spdif=ac3,eac3,dts,dts-hd,truehd` ([DSK-041](../../backlog/desktop.md)). Passthrough order borrowed from Kodi as a concept: IEC61937 first, AC-3 sent as E-AC-3 where useful, PCM last ([00-summary](../../research/teardown/decompile/00-summary.md)). Fallback to shared mode with an on-screen reason. Exclusive bit-perfect music output in Phase 6 ([DSK-045](../../backlog/desktop.md)).
- **Subtitles.** libass, PGS, SRT, VobSub inside mpv; style settings mapped to mpv ([DSK-030](../../backlog/desktop.md)). No server burn-in needed.
- **Licence pitfall.** No librubberband (GPL); use mpv's `scaletempo2` ([decompile/standalone-players.md](../../research/teardown/decompile/standalone-players.md)). CI checks FFmpeg's embedded licence string (PGM-010).

## 7. Parity vs golden path

| GP | Level | Why |
|---|---|---|
| GP-1 Server ready | Full | Finds the server by mDNS; windowed mode also hosts the admin console. |
| GP-2 Pair/sign in | Adapted | Code + QR, or passkey via the OS browser ([plans/04 §3](../../plans/04-desktop-windows-linux.md)). |
| GP-3 Who's watching | Adapted | Shown in HTPC mode; windowed mode remembers the profile (personal PC). |
| GP-4 Home | Full (HTPC) / Adapted (windowed density) | Same content order. |
| GP-5 Find | Full | Typing is easy. |
| GP-6 Detail | Full | — |
| GP-7 Start playback | **Full** | Flagship: HDR10, refresh match, passthrough. DV is tone-mapped (documented, same as every PC). |
| GP-8 Watching | Full | All subtitle formats native; mpv stats in the stream panel ([DSK-031](../../backlog/desktop.md)). |
| GP-9 Finish | Full | — |
| GP-10 Continue elsewhere | Full | Sync + handoff; jump list entry. |

## 8. Surface-specific features

- **HTPC mode** with TV components and gamepad map ([DSK-054](../../backlog/desktop.md), [DSK-055](../../backlog/desktop.md)); auto when launched fullscreen on a TV-sized display with no mouse movement.
- **Mini-player**, multi-monitor memory, fullscreen on the current monitor, HDR state follows that monitor ([DSK-014](../../backlog/desktop.md), [DSK-016](../../backlog/desktop.md)).
- **Audio device picker** with passthrough checkboxes and test tone.
- **Device quirk table** for receivers and drivers ([DSK-044](../../backlog/desktop.md)).

## 9. Performance & resource budgets

From [plans/04 §4.7](../../plans/04-desktop-windows-linux.md) (mid-range 2022 PC): cold start ≤ 1.2 s; idle ≤ 150 MB; 4K HDR playing ≤ 400 MB; play start LAN ≤ 1.0 s; refresh switch + play ≤ 3.0 s (measured, not promised); UI 60 fps with zero dropped video frames caused by UI; installer ≤ 60 MB. Also measured on the N100 mini-PC (proposal: same budgets except cold start ≤ 2.0 s). CI enforces memory and start time ([DSK-075](../../backlog/desktop.md)).

## 10. Risks & spikes

| Risk | Severity | Response |
|---|---|---|
| No overlay path holds HDR + frame pacing | **High** | DSK-001 with three paths now; Qt fallback |
| SmartScreen warnings; reputation takes weeks | Medium | Sign from first public beta (`DSK-086`) |
| Artifact Signing unavailable outside US/Canada | Low–Medium | OV certificate route |
| HEVC hardware disabled in some laptop firmware | Low | Probe; mpv software decode |
| Exiting HDR leaves driver in wrong state | Low | Black-clip workaround if needed; restore on crash |
| Windows 10 support cost to Oct 2027 | Low | Fixed drop date |

## 11. Changes to existing plans

| Plan / ticket | Change | Reason |
|---|---|---|
| [plans/04 §6](../../plans/04-desktop-windows-linux.md), [DSK-001](../../backlog/desktop.md) | Spike **three** paths (P1 child HWND + windowed WebView2; P2 child HWND + composition-hosted WebView2; P3 mpv `--d3d11-output-mode=composition`). Start in the first Phase 0 sprint. | Decision D-2; WebView2 composition hosting is the most promising mode. |
| [plans/04 §5.3](../../plans/04-desktop-windows-linux.md), [DSK-064](../../backlog/desktop.md) | Signing **at first public beta**, not deferred. Budget ~$120/yr (Artifact Signing) or $150–300/yr (OV). | SmartScreen reputation only builds after signing. |
| [DSK-066](../../backlog/desktop.md) | Split: **Win32 MSI Store listing in Phase 5** (new `DSK-088`); MSIX stays P2 Phase 6. | Store is free for individuals and accepts Win32; our updater keeps working. |
| [DSK-060](../../backlog/desktop.md) | Acceptance adds "Windows 10 support ends 12 Oct 2027". | ESU end date. |
| [DSK-025](../../backlog/desktop.md) | Also read the 24H2 video-HDR setting. | Don't fight the OS. |
| New: winget | `DSK-087`. | Free, common channel for enthusiasts. |

## 12. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DSK-085 | DSK-001 path P3: mpv composition swapchain under composition-hosted WebView2 | spike | P0 | 0 | M | DSK-020 | DSK-001, D-2 | P3 measured against every plan 04 §6 Windows test; result recorded next to P1 and P2. |
| DSK-086 | Code signing for desktop builds from first public beta | infra | P0 | 3 | S | DSK-064, PGM-033 | SRV-197 | Every public build and update manifest is Authenticode-signed; signing route (Artifact Signing or OV) recorded. |
| DSK-088 | Microsoft Store listing with the Win32 MSI | infra | P1 | 5 | S | DSK-060, DSK-086, SRV-236 | DSK-066 | Listing live; silent install passes Store checks; reviewer notes include demo server. |
| DSK-087 | winget manifest for the desktop app | infra | P1 | 4 | S | DSK-060 | — | `winget install` installs and upgrades the signed MSI. |
| DSK-089 | Restore display mode and HDR state after a crash | feature | P1 | 4 | S | DSK-025, DSK-027 | D3 | Killing the app mid-playback leaves the display at its original mode and HDR state. |
| DSK-090 | Read Windows caption style settings and apply to mpv | feature | P2 | 4 | S | DSK-030 | WEB-037 | Changing Windows caption settings changes subtitle style unless the user overrides in-app. |

## 13. Phase/milestone placement

| Phase | Windows work | Exit check |
|---|---|---|
| 0 | **DSK-001 (three paths)**, [DSK-002](../../backlog/desktop.md), [DSK-005](../../backlog/desktop.md) | Overlay path chosen or Qt fallback triggered |
| 1–3 | Shell skeleton on the web app ([DSK-010](../../backlog/desktop.md)); LGPL libmpv pipeline ([DSK-020](../../backlog/desktop.md)); signing set up for public beta (`DSK-086`) | Boots shared UI, plays SDR |
| 4 | **Desktop beta**: HDR10, refresh, passthrough, HTPC; winget | Program Phase 4 exit: HDR10 output, refresh switching, WASAPI passthrough |
| 5 | **Desktop 1.0**; Store Win32 listing | Golden-path acceptance in windowed and HTPC modes ([core/06](../core/06-conformance-and-quality.md)) |
| 6 | MSIX (optional), downloads, local files | Per-epic tests |
