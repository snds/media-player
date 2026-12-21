# Surface plan: Linux desktop, Steam Deck and Steam Machine (`linux`)

_Status: engineering plan, documents only. Nothing is built. Written 2026-10-29._
_Contract: [core/05-surface-adapter-contract.md](../core/05-surface-adapter-contract.md). Playback rules: [core/02-playback-core.md](../core/02-playback-core.md). Tests: [core/06-conformance-and-quality.md](../core/06-conformance-and-quality.md)._
_Deep-dive plan: [plans/04-desktop-windows-linux.md](../../plans/04-desktop-windows-linux.md). Backlog: [backlog/desktop.md](../../backlog/desktop.md) (`DSK`). Research: [desktop-console-web-server.md §2](../../research/surfaces/desktop-console-web-server.md), [decompile/standalone-players.md](../../research/teardown/decompile/standalone-players.md). Shares most of [windows.md](windows.md)._

## 1. Intent

**Linux gets the same app as Windows, with the same UI and the same core, and honest limits where the desktop stack differs.**
It must be a first-class Flatpak that also runs well on a Steam Deck and the new Steam Machine under the TV.

- **Tier:** **Tier 2** (launch with documented deviations). Main deviations: HDR only on some compositors, and a renderer constraint from our LGPL rule (decision D-1).
- **Who uses it:** P1 Enthusiasts and P5 Curators on Linux desktops; living-room users on **Steam Machine** (shipped 29 June 2026) and Steam Deck ([desktop-console-web-server.md §2.1](../../research/surfaces/desktop-console-web-server.md)).
- **Feel:** windowed and 10-foot modes as on Windows ([windows.md §1](windows.md)).

## 2. Targets

- **Distros:** Ubuntu 24.04 LTS (and 26.04 LTS), Fedora current, Debian 13, Arch/SteamOS. x64 and ARM64.
- **Desktops:** GNOME and KDE Plasma on Wayland (both default); X11 as a fallback session. Plasma 6.8 (October 2026) moved further toward Wayland-only.
- **Share:** ~4–5% of desktops; ~3% of Steam users with SteamOS the largest distro (verify).
- **Lab** ([DSK-072](../../backlog/desktop.md)): Ubuntu LTS GNOME Wayland laptop; Fedora KDE Plasma 6.6+ with an HDR monitor; an X11 session; Steam Deck OLED; **Steam Machine** on an HDR TV with an AV receiver.

## 3. Store & distribution

- **Flathub (primary)** ([desktop-console-web-server.md §2.7](../../research/surfaces/desktop-console-web-server.md)):
  - PR to `flathub/flathub` on the `new-pr` branch; human review.
  - **No network during build**; **everything built from source** (no prebuilt binaries); all sources listed with public URLs; **stable releases only** (no new app straight to beta); full English UI; valid AppStream metainfo; legally redistributable content.
  - Rust crates vendored with `flatpak-cargo-generator`; JS deps with `flatpak-node-generator`. Building Tauri + libmpv + FFmpeg from source on Flathub's builders is heavy but doable.
  - **App ID on a domain we control** (new `com.github.*` IDs not accepted). Verify the domain on day one for the "verified" badge.
  - Runtime: **Freedesktop 25.08+**. The old `ffmpeg-full`/`openh264` extensions are replaced by **`codecs-extra`**; `intel-vaapi-driver` removed (use `intel-media-driver`); an NVIDIA VA-API extension exists. Because we bundle our own **LGPL FFmpeg inside libmpv**, we need the **VA driver extensions**, not `codecs-extra` (use it only if a gap appears).
  - Permissions, minimal: `--device=dri`, PipeWire/PulseAudio sockets, Wayland with X11 fallback, D-Bus names for MPRIS and portals, `--share=network`. `--device=all` **only** if HDMI passthrough needs raw ALSA devices (verify whether PipeWire IEC958 avoids it); justify it to reviewers if so.
  - Reviewers must test full function → **demo server** ([server-targets.md §3](server-targets.md)).
  - If we are open source ([PGM-001](../../backlog/program.md)), no `extra-data` rules apply.
- **AppImage:** self-updating via the Tauri updater; FUSE 2 or the type-2 runtime (verify on Ubuntu 24.04).
- **deb/rpm:** our own apt and dnf repositories with GPG-signed metadata ([DSK-062](../../backlog/desktop.md), [DSK-064](../../backlog/desktop.md)). **Not** Debian/Fedora proper: they forbid bundled libraries and Fedora strips HEVC/H.264 from its FFmpeg.
- **Snap:** optional, low priority. Strict confinement gets automatic review; Plex HTPC ships as a Snap.
- **Steam store: no.** Steam Direct is for games; a media player is unlikely to be accepted (verify by asking Valve). Kodi and Jellyfin are not on Steam. **Steam Deck and Steam Machine users install our Flatpak from Discover** in desktop mode and use "Add a non-Steam game" for game mode.

## 4. Tech stack & how the core links

- **Shell:** Tauri v2 over **WebKitGTK**; Rust core in-process; shared Solid UI; LGPL libmpv + FFmpeg ([DSK-020](../../backlog/desktop.md)).
- **WebKitGTK is slower than Chromium** and behind in accessibility. [DSK-004](../../backlog/desktop.md) (S-DSK-2) measures it; fail → CEF inside the same shell, or the Qt fallback.

### 4.1 Decision D-1: Linux renderer under the LGPL rule

The decompile found that **plan 04's Linux design cannot work as written** ([decompile/standalone-players.md](../../research/teardown/decompile/standalone-players.md), findings 1 and 6 of [00-summary](../../research/teardown/decompile/00-summary.md)):
- An LGPL mpv build (`-Dgpl=false`) **drops all X11 code**, including `x11_common` and window embedding.
- mpv **never attaches to a foreign window on Wayland** (`WinID` is read only in `w32_common.c`, `x11_common.c`, `android_common.c`).
- So [DSK-022](../../backlog/desktop.md) ("X11 child window and Wayland subsurface") is blocked by A8.

| Option | What it means | HDR | Cost / risk |
|---|---|---|---|
| **(a) OpenGL render API into the Tauri window** | mpv renders through libmpv's render API into a GL surface we own under/inside the WebKitGTK window | **No** (SDR; older `gpu` renderer, not `gpu-next`) | Works under LGPL; GL-under-WebKitGTK compositing still needs proof (verify) |
| **(b) mpv-owned top-level window** | mpv opens its own Wayland window (with `gpu-next`, HDR via `wp-color-management-v1`); our controls are drawn by mpv's OSD or by a second window | **Yes** on KDE 6.4+ / GNOME 48+ | Wayland gives no reliable cross-window stacking or positioning (inferred); UI split across two windows |
| **(c) GPL build for Linux only** | An exception to A8 for Linux | Same as Windows design on X11 only (`--wid`); Wayland still can't embed | Licence decision ([PGM-001](../../backlog/program.md), [PGM-010](../../backlog/program.md)); doesn't solve Wayland |

**Recommendation (matches the decompile summary):** **(a) for v1** — SDR, one window, full UI parity. **Spike (b)** for HDR as a "cinema mode" in Phase 4–6. **(c) is not recommended**: it breaks A8 and still fails on Wayland, which is now the default session.
This changes the Linux promise: **Linux v1 is SDR**; HDR arrives via (b) when it passes. The decision is recorded in `DSK-091`.

## 5. Adapter contract implementation

Generated interfaces to implement (contract v0, CORE-127): the Rust traits in [`adapters.rs`](../../core/bindings/api/src/adapters.rs) for the Tauri host, TypeScript [`adapters.ts`](../../core/bindings/adapters/ts/adapters.ts) for the web view, in [`core/bindings/adapters/`](../../core/bindings/adapters/).

Rows identical to [windows.md §5](windows.md) are marked "as Windows".

| Interface | Linux implementation | Notes |
|---|---|---|
| `PlayerEngine` | libmpv via **render API (option a)**; hardware decode VA-API (Intel/AMD), NVDEC/Vulkan Video (NVIDIA); mpv 0.41 prefers Vulkan decode. | Option (b) adds an mpv-owned HDR window later. |
| `DisplayCaps` | Wayland: `wp-color-management-v1` support from the compositor; X11: xrandr. HDR reported only when option (b) is active. | — |
| `AudioOutputCaps` | ALSA `hdmi:`/`iec958:` or PipeWire IEC958 per node; passthrough checkboxes + test tone ([DSK-042](../../backlog/desktop.md)). | PipeWire passthrough defaults on Ubuntu/Fedora (verify). |
| `MediaSession` | **MPRIS** over D-Bus ([DSK-051](../../backlog/desktop.md)). | GNOME/KDE show it. |
| `SecureStore` | Secret Service via D-Bus (GNOME Keyring/KWallet); in Flatpak through the Secret portal. SteamOS game mode may have no keyring unlocked (verify) → encrypted file fallback. | — |
| `FileStore` | XDG dirs (`$XDG_DATA_HOME`, `$XDG_CACHE_HOME`); Flatpak sandbox paths; document portal for user files. | — |
| `NetworkAccess` | As Windows. mDNS via Avahi over D-Bus or our own responder; Flatpak `--share=network`. No permission prompt. | — |
| `BackgroundWork` | As Windows (no limits). | — |
| `LauncherIntegration` | `.desktop` file; `x-scheme-handler/<scheme>` for deep links via D-Bus activation. Game mode: "Add a non-Steam game", no continue-watching integration. | — |
| `InputModel` | Keyboard/mouse, touch, gamepads via SDL; CEC via libcec + USB adapter (licence check: libcec is GPL, so **only if dynamically optional**, verify). **Steam Input** maps the controller to keyboard/mouse in game mode unless we read the gamepad directly. | — |
| `A11yBridge` | WebKitGTK → AT-SPI → **Orca** ([DSK-074](../../backlog/desktop.md)); read high contrast, large text and reduced motion from the Settings portal (`org.freedesktop.appearance`). | Quality behind Chromium (verify). |
| `Notifications` | Notification portal. | — |
| `CastHandoff` | As Windows. | — |
| `Entitlements` | As Windows. | — |
| `TelemetrySink` | As Windows. | — |
| `Lifecycle` | As Windows, plus logind sleep/resume signals; Flatpak updates are system-managed. | — |

## 6. Playback specifics

- **HDR (late 2026).** Real **only on Wayland, KDE Plasma 6.4+ and GNOME 48+**, with **mpv 0.40+** (0.41 makes `gpu-next` default and adds protocol v2). X11 has no HDR. **Our v1 support statement: SDR on all Linux desktops; HDR via the mpv-owned window (option b) on KDE 6.4+ / GNOME 48+ with mpv ≥ 0.41 once that spike passes** ([DSK-029](../../backlog/desktop.md)).
- **Dolby Vision:** tone-mapped, as Windows.
- **Refresh switching:** X11 xrandr; Wayland has no standard client protocol (KDE `kde-output-management`, wlroots `wlr-output-management` for privileged clients; GNOME none). Realistic scope: X11 and KDE ([DSK-028](../../backlog/desktop.md)).
- **Audio passthrough:** AC-3, E-AC-3, DTS, TrueHD, DTS-HD over ALSA HDMI/IEC958 or PipeWire; mpv `audio-spdif`.
- **Subtitles:** all formats inside mpv (libass, PGS).
- **Steam Deck / Steam Machine game mode** runs apps inside **gamescope**. gamescope supports HDR for games; whether mpv reaches HDR through it, and whether CEC works on the Steam Machine, need lab tests (verify).

## 7. Parity vs golden path

| GP | Level | Why |
|---|---|---|
| GP-1 Server ready | Full | mDNS discovery; admin console in windowed mode. |
| GP-2 Pair/sign in | Adapted | As Windows. |
| GP-3 Who's watching | Adapted | As Windows; HTPC/game mode shows the picker. |
| GP-4 Home | Full / Adapted | As Windows. |
| GP-5 Find | Full | — |
| GP-6 Detail | Full | — |
| GP-7 Start playback | **Reduced** | v1 is SDR (D-1); passthrough Full; refresh switching on X11/KDE only. |
| GP-8 Watching | Full | All subtitle formats; mpv stats. |
| GP-9 Finish | Full | — |
| GP-10 Continue elsewhere | Full | — |

## 8. Surface-specific features

- **Game-mode profile** for Steam Deck/Steam Machine: auto HTPC mode when launched under gamescope; gamepad map as Windows; a Steam Input template published (proposal).
- **Flatpak-first updates**; AppImage self-update only for AppImage installs.

## 9. Performance & resource budgets

Same as Windows ([windows.md §9](windows.md)) except installer: ≤ 80 MB Flatpak excluding runtime. WebKitGTK must meet the TV-web budgets on a mid-range laptop ([DSK-004](../../backlog/desktop.md)). Steam Deck: home ≤ 2.5 s warm, 1080p H.264/HEVC direct play with no dropped frames (proposal).

## 10. Risks & spikes

| Risk | Severity | Response |
|---|---|---|
| D-1 leaves Linux SDR-only at v1 | Medium | Option (b) spike `DSK-092` |
| GL render API under WebKitGTK doesn't composite cleanly | Medium | Rewritten [DSK-003](../../backlog/desktop.md) |
| WebKitGTK performance/accessibility | Medium | [DSK-004](../../backlog/desktop.md); CEF option |
| Flathub from-source build of Rust + Node + FFmpeg + libmpv is long and fragile | Medium | `DSK-093` early |
| Passthrough needs `--device=all` | Low–Medium | PipeWire IEC958 test |
| gamescope HDR / Steam Machine CEC unknown | Low | Lab tests |

## 11. Changes to existing plans

| Plan / ticket | Change | Reason |
|---|---|---|
| [plans/04 §5.1](../../plans/04-desktop-windows-linux.md), [DSK-022](../../backlog/desktop.md) | Replace "X11 child window and Wayland subsurface" with **option (a) render API (SDR)** for v1. | LGPL mpv has no X11 and can't embed on Wayland (D-1). |
| [DSK-003](../../backlog/desktop.md) | Re-scope to test option (a) on X11 and KDE/GNOME Wayland, and option (b) for HDR. | Same. |
| [DSK-029](../../backlog/desktop.md) | Support statement: "HDR on KDE Plasma 6.4+ and GNOME 48+ with mpv ≥ 0.41, via the mpv-owned window". | Research. |
| [DSK-061](../../backlog/desktop.md), [DSK-065](../../backlog/desktop.md) | Freedesktop 25.08+; VA driver extensions incl. NVIDIA; domain app ID verified on day one; demo server for review. | Flathub rules. |
| [DSK-072](../../backlog/desktop.md) | Add Steam Machine; test HDR and CEC in game mode. | New living-room Linux box. |
| Plans | Drop any "Steam store listing"; document "Add as non-Steam game". | Steam Direct is for games. |

## 12. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DSK-091 | Decision D-1: Linux renderer under LGPL | decision | P0 | 0 | S | DSK-003 | A8, PGM-010 | Option recorded with reasons; plan 04 and DSK-022 updated. |
| DSK-092 | Spike: mpv-owned Wayland window for HDR with our controls | spike | P1 | 4 | M | DSK-091 | DSK-029 | HDR10 clip shows HDR on KDE 6.4+ and GNOME 48+; controls usable; window stacking behaviour recorded. |
| DSK-093 | Flathub from-source build dry run (Tauri, libmpv, FFmpeg, vendored crates and npm) | infra | P0 | 2 | M | DSK-020 | DSK-061 | Offline `flatpak-builder` build succeeds in CI from the generated sources. |
| DSK-094 | Reserve and verify Flathub app ID on our domain | infra | P1 | 2 | S | PGM-002 | DSK-065 | App ID reserved; domain verification passes. |
| DSK-095 | Steam Deck / Steam Machine game-mode profile and Steam Input template | feature | P2 | 5 | S | DSK-054, DSK-055 | DSK-072 | Launched as a non-Steam game, the app opens in HTPC mode and every action works with the controller. |

## 13. Phase/milestone placement

| Phase | Linux work | Exit check |
|---|---|---|
| 0 | D-1 (`DSK-091`), [DSK-003](../../backlog/desktop.md) re-scoped, [DSK-004](../../backlog/desktop.md) | Renderer chosen |
| 2 | Flathub build dry run, app ID | Offline build green |
| 4 | Desktop beta on Linux (SDR, passthrough, HTPC); HDR window spike | Golden-path acceptance minus HDR |
| 5 | Flathub submission ([DSK-065](../../backlog/desktop.md)); AppImage/deb/rpm | Listed on Flathub |
| 6 | HDR via option (b) if it passed ([DSK-029](../../backlog/desktop.md)) | HDR lab tests pass |
