# Surface plan: the server's install targets (`server-targets`)

_Status: engineering plan, documents only. Nothing is built. Written 2026-10-29._
_The server is not a client, but it is installed on many "surfaces", each with its own store, service manager, sandbox and hardware lottery. This file treats those install targets as one surface and uses the same template, with interface rows mapped loosely where they apply._
_Contract: [core/05-surface-adapter-contract.md](../core/05-surface-adapter-contract.md). Networking: [core/04-identity-pairing-networking.md](../core/04-identity-pairing-networking.md). Deep-dive plan: [plans/01-server.md](../../plans/01-server.md). Backlog: [backlog/server.md](../../backlog/server.md) (`SRV`). Research: [desktop-console-web-server.md §3, §9](../../research/surfaces/desktop-console-web-server.md), [context-of-use.md Part 3](../../research/surfaces/context-of-use.md), [decompile/stremio-channels.md](../../research/teardown/decompile/stremio-channels.md)._

## 1. Intent

**An owner (R1) installs the server in under 10 minutes on whatever box they have, and the server tells them in plain words what that box can and can't do** ([plans/01 §2](../../plans/01-server.md)).
GP-1 "Server ready" is the start of every golden path, so every client surface depends on this one.

- **Tier:** not tiered like clients. Phase 1 targets: Docker, Windows, macOS, Linux. Phase 5: Synology and Unraid. Phase 6: QNAP and TrueNAS ([SRV-194](../../backlog/server.md), [SRV-195](../../backlog/server.md)).
- **Who uses it:** P1 Enthusiasts and P2 Family Admins (R1/R2). Top setup failures are networks and permissions, not screens: carrier-grade NAT, hardware-transcode driver permissions in Docker, NAS folder permissions ([context-of-use.md §3.2](../../research/surfaces/context-of-use.md)).
- **Feel:** like Home Assistant or Channels: it **detects** problems and names the fix. Setup continues in the browser wizard ([web.md](web.md), [WEB-071](../../backlog/web.md)).

## 2. Targets

| Target | Install form | Service manager | Hardware transcode | Notes |
|---|---|---|---|---|
| **Windows** 10/11 | Signed MSI + tray app; winget | Windows service (session 0) | NVENC, QSV (D3D11), AMF all work from a service | Firewall rule at install; SMB shares need a service account with share rights |
| **macOS** 14+ | **Developer ID + notarized `.pkg`** + menu-bar app (outside the Mac App Store, which requires the sandbox) | launchd: LaunchDaemon (before login) or LaunchAgent; `SMAppService` | **VideoToolbox** only (Apple Silicon H.264/HEVC encode) | Menu-bar app triggers the Local Network prompt (daemon exempt, verify) |
| **Linux** | Static **musl** binary; deb/rpm repos; tarball | systemd unit; `render`/`video` group for `/dev/dri` | VA-API/QSV (`intel-media-driver`), NVENC (proprietary driver), AMD VA-API | One build for every distro and NAS ([SRV-220](../../backlog/server.md)) |
| **Docker / Podman** | amd64 + arm64 images, **GHCR primary** | Container runtime | Intel/AMD: map `/dev/dri/renderD128` + group GID; NVIDIA: NVIDIA Container Toolkit | Rootless Podman needs `--group-add keep-groups` (verify). **Docker Desktop on macOS: no GPU.** WSL2: NVENC works, QSV limited (verify) |
| **Synology DSM 7** | SPK (Package Center) or Container Manager | DSM | Model lottery (see §6) | Biggest NAS brand |
| **QNAP** | QPKG (App Center) or Container Station | QTS / QuTS hero | Intel models with `/dev/dri` | Signed packages expected (verify) |
| **Unraid** | Community Apps Docker template | Docker | Intel GPU TOP / NVIDIA Driver plugins | Easiest store to enter |
| **TrueNAS SCALE 25.10** | App in the community catalogue (Docker Compose) | Docker (since 24.10) | GPU passthrough to apps: Intel, NVIDIA | Community-maintained train |
| **Raspberry Pi 5** | arm64 binary / image | systemd | **No H.264 hardware decode or encode; HEVC decode only** (verify) | Direct play + remux tier |
| **Rockchip RK3588** | arm64 | systemd / Docker | RKMPP + RGA via Rockchip MPP (vendor kernel, verify) | Weaker upstream FFmpeg support |

Source: [desktop-console-web-server.md §9.2](../../research/surfaces/desktop-console-web-server.md).

**Reference hardware** stays the Intel N100 mini-PC ([plans/01 §5.15](../../plans/01-server.md)). **Lab additions** ([PGM-020](../../backlog/program.md)): a Synology x25 model (DS225+ or DS425+), a DS925+ (no GPU), Raspberry Pi 5 and an RK3588 board, labelled "direct play / remux tier".

## 3. Store & distribution

### 3.1 Channels and certification

| Channel | Certification | Our work |
|---|---|---|
| **GHCR / Docker Hub** | None | GHCR primary (Docker Hub anonymous pull limits, verify); images **signed with cosign/Sigstore** |
| **winget** | Automated validation + moderator merge | Stable versioned URL, silent switch |
| **Our apt/dnf repos** | None | GPG-signed metadata |
| **macOS** | Notarization (`notarytool`, minutes) | Developer ID ($99/yr); Gatekeeper blocks un-notarized downloads, and macOS 15 removed the Control-click bypass (verify wording) |
| **Synology Package Center** | **Synology review and Synology signing**; Developer Distribution Agreement; reviewers check install/start/stop across DSM versions and models; `os_min_ver` ≥ 7.0-40000; **packages run without root** in DSM 7 | Apply early; review time unknown (verify) |
| **QNAP App Center** | QNAP reviews and tests each version; listed only on platforms we tested; QDK code signing; unsigned apps warned (verify default) | Extra scrutiny for network-exposed apps (QNAP's ransomware history) |
| **Unraid Community Apps** | No vendor certification; **OSI-approved licence on the template repo**, valid XML template, `ca_profile.xml`, validate-and-scan | Needs OSI licence **regardless of [PGM-001](../../backlog/program.md)** for the template repo |
| **TrueNAS apps** | PR to `truenas/apps` community train; community support only | Compose definition |

Source: [desktop-console-web-server.md §9.3–9.7](../../research/surfaces/desktop-console-web-server.md).

- **Signing (all, from the first public beta):** Authenticode (Windows), Developer ID + **notarization** (macOS — [SRV-197](../../backlog/server.md) must include notarization, not only signing), GPG (apt/dnf), cosign (containers). Plan 01 §5.17 said "deferred but prepared"; Windows SmartScreen and macOS Gatekeeper make that too late ([windows.md §3](windows.md)).
- **Updates:** owner-controlled stable/beta channels ([SRV-196](../../backlog/server.md)); signed update descriptors (decompile finding 9). Versioned install folders with a `latest` pointer and a swappable FFmpeg, the Channels DVR layout ([decompile/stremio-channels.md](../../research/teardown/decompile/stremio-channels.md), [SRV-220](../../backlog/server.md)).
- **Licence fit:** a GPL FFmpeg build on the server is optional (plan 01). Synology's HEVC licence stance suggests they may question bundled HEVC **encoders** (verify) — ship the LGPL FFmpeg in the SPK and document the swap.

### 3.2 The public demo server — needed by every store

Every store reviewer needs to see real playback, and none of them has a home server. **One always-on, public, read-only demo server** serves them all ([smart-tv.md §B.2](../../research/surfaces/smart-tv.md), [desktop-console-web-server.md cross-surface §1](../../research/surfaces/desktop-console-web-server.md), [google-amazon.md §8.3](../../research/surfaces/google-amazon.md)).

| Needed by | First needed |
|---|---|
| Apple App Review / TestFlight external beta ([APL-121](../../backlog/apple.md)) | **Phase 2** (TV betas) |
| Google Play, Amazon Appstore (Fire OS + Vega) | Phase 2 |
| Microsoft Store, Flathub | Phase 4–5 |
| LG Content Store, Samsung Seller Office | Phase 5 (earlier if a TV-web beta ships) |
| Synology, QNAP (the server package itself) | Phase 5–6 |
| Later: Titan OS, Meta Horizon, Roku, Xbox ([tier-3-platforms.md](tier-3-platforms.md)) | Phase 6–7 |

**Spec** (`SRV-236`):
- Runs our real server build, latest stable, on a cloud host behind its own DNS name and TLS.
- **Legally shareable media only**: Blender open films and our reference library subset ([PGM-021](../../backlog/program.md)). It should cover HDR10, a DV sample if a licensed one exists (verify), multichannel audio, ASS/PGS subtitles, so reviewers see the stream panel work.
- **One reviewer account per store**, rotated after each review; read-only role; no admin access; remote quality limits off.
- Monitored on the public status page ([CLD-012](../../backlog/cloud.md)); reviewers in any region can reach it.
- Never contains personal or customer data.
- The same instance can power a "try it" link on the website (optional).

## 4. Tech stack & how the core links

- **One Rust program** per platform; **static musl build** on Linux; **FFmpeg as a separate, swappable file** with a version check at start ([plans/01 §5.17](../../plans/01-server.md), [SRV-220](../../backlog/server.md)).
- The server links the shared core's **decision** and **mediainfo** crates directly (`core-decision`, [SRV-060](../../backlog/server.md)), so the server and every client agree on reason codes.
- Service integration (`server-bin`): systemd, launchd, Windows service.
- Tray (Windows) and menu-bar (macOS) apps are thin: status, open console, start/stop, update. They talk to the local server over localhost.

## 5. Adapter contract implementation (loose mapping)

Generated interfaces to implement (contract v0, CORE-127): the Rust traits in [`adapters.rs`](../../core/bindings/api/src/adapters.rs), in [`core/bindings/adapters/`](../../core/bindings/adapters/).

| Interface | Server install-target implementation |
|---|---|
| `PlayerEngine` | N/A as a player. The equivalent is the **FFmpeg process supervisor** ([SRV-070](../../backlog/server.md)) and typed transcode pipeline ([SRV-217](../../backlog/server.md)). |
| `DisplayCaps` | N/A. |
| `AudioOutputCaps` | N/A. |
| `MediaSession` | N/A. |
| `SecureStore` | Server identity key pair, recovery key, certificates: Windows DPAPI/service-account protected files; macOS System keychain (daemon); Linux/Docker/NAS file with 0600 perms in the data dir. Backed up by [SRV-170](../../backlog/server.md)/[SRV-172](../../backlog/server.md). |
| `FileStore` | Data dir per OS (ProgramData, `/Library/Application Support`, `/var/lib`, container volume, NAS package dir). **NAS:** DSM 7 unprivileged package needs explicit shared-folder permissions granted in the wizard. |
| `NetworkAccess` | mDNS advertise (**Docker needs host networking** or an mDNS reflector; bridge mode breaks discovery and UPnP); UPnP/NAT-PMP/PCP; ACME via the DNS-01 helper ([CLD-020](../../backlog/cloud.md)); iroh endpoint; firewall rule at install (Windows). |
| `BackgroundWork` | Service manager keeps it alive; durable idle-time job queue; **"quiet hours / let disks sleep"** for NAS spin-down ([desktop-console-web-server.md §9.6](../../research/surfaces/desktop-console-web-server.md)). |
| `LauncherIntegration` | Tray / menu-bar "Open console"; Package Center / App Center "Open" link; Start-menu shortcut. |
| `InputModel` | N/A (browser console). |
| `A11yBridge` | Installers must be screen-reader usable (WiX standard UI is); console is the web app ([web.md §5](web.md)). |
| `Notifications` | Tray/menu-bar notifications; optional cloud push to admins ([CLD-050](../../backlog/cloud.md)). |
| `CastHandoff` | Session coordinator for J13 hand-off (server API, not install-specific). |
| `Entitlements` | Signed entitlement tokens verified offline ([CLD-080](../../backlog/cloud.md)) with grace period ([CLD-081](../../backlog/cloud.md)). |
| `TelemetrySink` | Opt-in framework, off by default ([SRV-182](../../backlog/server.md)). |
| `Lifecycle` | Install, first run (wizard on localhost), service start/stop/restart, signed updates per channel, FFmpeg swap and version check, hardware self-test at start and on driver change ([SRV-071](../../backlog/server.md)), uninstall that keeps data unless asked. |

## 6. Playback specifics: hardware transcode availability

**Hardware transcoding is a lottery on NAS boxes**, so the self-test ([SRV-071](../../backlog/server.md)) and the Overview screen must explain it before users discover it.

| Box | What works | What the console says (copy draft for [SRV-147](../../backlog/server.md)) |
|---|---|---|
| Intel N100 / 11th gen+ (bare metal, Docker with `/dev/dri`) | QSV/VA-API H.264, HEVC, AV1 encode (per gen) | "Video hardware ready." |
| NVIDIA consumer GPU | NVENC; concurrent session cap (raised to 8 in 2024 drivers, verify) | "Video hardware ready (up to N transcodes at once)." |
| AMD | AMF on Windows; VA-API on Linux | — |
| Apple Silicon Mac (native) | VideoToolbox | — |
| **Mac + Docker Desktop** | **No GPU** | "Docker on Mac can't use video hardware. Install the Mac app instead." |
| **Synology x25 (DS225+, DS425+, J4125)** | **No Intel GPU driver shipped → no Quick Sync** (Synology cited HEVC licence costs; unofficial script unsupported) | "This NAS has no video hardware our server can use. Most devices will still direct play. Here's what will need the CPU." |
| **Synology DS925+ / DS1525+ (Ryzen V1500B)** | **No GPU at all**; software only | Same message |
| **Raspberry Pi 5** | No H.264 hardware; HEVC decode only | "This is a direct-play server. Files your devices can't play directly won't convert smoothly." |
| RK3588 | RKMPP with vendor kernel | "Works with the vendor kernel only." |
| Any Intel/NVIDIA/AMD | **None decodes H.264 10-bit** (only Apple Silicon and Rockchip do) | Listed per file in the stream panel reasons |

Source: [desktop-console-web-server.md §9.2–9.3](../../research/surfaces/desktop-console-web-server.md).

**HTTPS for the LAN web app.** Browsers block an HTTPS page from calling `http://192.168.x.x`, and Vega blocks cleartext entirely ([web.md §5](web.md), [vega-os.md §5](vega-os.md)). So every server gets **`<server-id>.<domain>` with a publicly trusted certificate** from the DNS-01 helper, **on the LAN as well as remotely**, and serves the web app itself ([SRV-180](../../backlog/server.md), [CLD-020](../../backlog/cloud.md), `SRV-228`). Self-signed "local certificates" (plan 01 §5.9 step 1) don't work in browsers. `localhost` stays usable for first-run setup on the server machine. Expert mode keeps the owner's own domain and reverse proxy.

## 7. Parity vs golden path

The server owns GP-1 and **enables** every other step. "Parity" here means: does this install target deliver what the clients need?

| GP | Server role | Install-target variance |
|---|---|---|
| GP-1 Server ready | Install, wizard, libraries, remote access | **Reduced** on Synology x25/DS925+/Pi 5 (no hardware transcode, explained). **Reduced** on Docker bridge networking (no discovery) — default compose uses host networking. |
| GP-2 Pair/sign in | Device-code grant, approval prompts | Needs reachable HTTPS name for browsers/Vega |
| GP-3 Who's watching | Profiles, PINs, child ceilings | Same everywhere |
| GP-4–6 Home/Find/Detail | API, search index, artwork colours ([SRV-216](../../backlog/server.md)) | NAS CPU affects scan time, not features |
| GP-7 Start playback | Decision, remux, transcode | Hardware lottery (§6) |
| GP-8 Watching | Subtitle conversion/burn-in, audio conversion | Burn-in needs CPU or GPU; Pi 5 limited |
| GP-9 Finish | Progress, up next | Same |
| GP-10 Continue elsewhere | Sync log, sessions | Same |

## 8. Surface-specific features

- **Default compose file** with `network_mode: host`, `/dev/dri` mapping and an NVIDIA variant ([SRV-190](../../backlog/server.md)).
- **"What this box can do" card** on Overview from the self-test (§6 copy).
- **Quiet hours** for NAS disks.
- **Docker-on-Mac detector** that recommends the native app.

## 9. Performance & resource budgets

Plan 01 §5.15 on the N100: 3 × 4K→1080p hardware transcodes without buffering ([SRV-072](../../backlog/server.md)). Per target (proposal): idle RAM ≤ 300 MB on NAS packages; install-to-wizard ≤ 2 min on every Phase 1 target; self-test ≤ 30 s.

## 10. Risks & spikes

| Risk | Severity | Response |
|---|---|---|
| NAS hardware with no usable GPU → "it can't transcode" complaints | **High** (expectation) | §6 copy; self-test; docs |
| Docker bridge networking breaks discovery and port mapping | Medium | Host networking default; detector in the wizard |
| Synology/QNAP review timelines and privilege rules | Medium | Apply in Phase 3 (`SRV-239`) |
| Driver drift after OS/NAS updates breaks transcoding | Medium | Self-test on driver change |
| No demo server when a store asks | **High** (blocks every store) | `SRV-236` in Phase 2 |
| LAN TLS depends on our cloud DNS helper | Medium | Expert mode; localhost first run; CLD-022 fallback provider |

## 11. Changes to existing plans

| Plan / ticket | Change | Reason |
|---|---|---|
| [plans/01 §5.9](../../plans/01-server.md) step 1, [SRV-180](../../backlog/server.md) | LAN HTTPS uses the **publicly trusted `<server-id>.<domain>` certificate**, not a self-signed local one. | Browsers and Vega. |
| [plans/01 §5.17](../../plans/01-server.md), [SRV-197](../../backlog/server.md) | Signing (incl. **notarization** and cosign) live at first public beta, not deferred. | Gatekeeper, SmartScreen. |
| [SRV-190](../../backlog/server.md) | Compose default `network_mode: host`; GHCR primary; cosign. | Discovery; pull limits. |
| [SRV-191](../../backlog/server.md), [SRV-193](../../backlog/server.md) | Add winget and our apt/dnf repos. | Common channels. |
| [SRV-192](../../backlog/server.md) | Developer ID + notarized pkg, outside the Mac App Store; VideoToolbox the only GPU path. | Sandbox; research §3. |
| [SRV-194](../../backlog/server.md) | Synology package runs unprivileged; start developer application in Phase 3; Unraid template repo under an OSI licence. | DSM 7 rules; CA rules. |
| [SRV-071](../../backlog/server.md), [SRV-147](../../backlog/server.md) | Add the §6 per-box messages. | Hardware lottery. |
| [PGM-020](../../backlog/program.md) | Add Synology x25, DS925+, Pi 5, RK3588. | Same. |
| New | Public demo server `SRV-236` (shared by every store; Apple's [APL-121](../../backlog/apple.md) depends on it). | Every store needs it. |

## 12. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-236 | Public demo server for store reviewers (licensed media, per-store accounts) | infra | P0 | 2 | M | PGM-021, SRV-180, CLD-010 | APL-121, TVW-043, TVW-044, TVW-045, DSK-065 | Always-on instance reachable worldwide over HTTPS; one read-only account per store; only licensed media; on the status page. |
| SRV-229 | Docker-on-Mac and bridge-networking detectors in the wizard | feature | P1 | 1 | S | SRV-071, WEB-071 | D13 | Wizard names the problem and the fix in one sentence for both cases. |
| SRV-239 | Synology developer application and DSM 7 unprivileged SPK | infra | P1 | 3 | M | SRV-220 | SRV-194 | Application filed in Phase 3; SPK installs, starts and stops on DSM 7 without root on two models. |
| SRV-240 | winget manifest and apt/dnf repositories for the server | infra | P1 | 1 | S | SRV-191, SRV-193 | — | `winget install`, `apt install` and `dnf install` install and upgrade signed builds. |
| SRV-241 | cosign signing of container images | infra | P1 | 1 | S | SRV-190 | SRV-197 | Images verify with `cosign verify` against our public key. |
| SRV-230 | Per-box capability messages from the self-test | design | P0 | 1 | S | SRV-071, SRV-147 | D13 | Each §6 box shows the agreed plain-language message in usability tests. |
| SRV-246 | Quiet hours / let disks sleep for background jobs | feature | P2 | 5 | S | SRV-015 | — | With quiet hours on, no background job wakes the disks in the window. |

## 13. Phase/milestone placement

| Phase | Work | Exit check |
|---|---|---|
| 1 | Docker (host networking, cosign), Windows, macOS (notarized), Linux packages, winget/apt/dnf; LAN HTTPS with public cert; self-test messages | Install in < 10 min on all four; browser works on LAN over HTTPS |
| 2 | **Demo server live** (`SRV-236`) | First TV betas pass store review |
| 3 | Synology developer application | Filed |
| 5 | Synology + Unraid packages | Listed in Package Center and Community Apps |
| 6 | QNAP + TrueNAS | Listed |
