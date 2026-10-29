# Experience plan 05 — Roles and server journeys

_Status: plan for review. Nothing is built. Written 2026-10-29._
_Reads with: [docs/01-user-roles-and-personas.md](../docs/01-user-roles-and-personas.md) (R1–R8), [docs/02-user-journeys.md](../docs/02-user-journeys.md) (J1, J2, J6, J10, J12, J16), [plans/01-server.md](../plans/01-server.md), [plans/08-cloud-services.md](../plans/08-cloud-services.md), [research/surfaces/context-of-use.md Part 3](../research/surfaces/context-of-use.md#part-3--server-owner-context), [research/surfaces/desktop-console-web-server.md §9](../research/surfaces/desktop-console-web-server.md#9-server-install-targets). Viewing journeys per surface are in [04-journeys-by-surface.md](04-journeys-by-surface.md). TV golden-path step IDs (GP-1 … GP-10) come from `experience/00`–`03`._

## 1. The answer first

The golden path starts at **GP-1 "Server ready"**, and most real failures happen before the TV is ever switched on.
They fail on **networks and permissions, not on screens**: carrier-grade NAT, Docker GPU permissions, NAS folder permissions, and browsers that refuse insecure local addresses (`context-of-use.md` finding 5; `desktop-console-web-server.md §9.8`).

So the server experience is built on one rule: **detect, then name the fix in one sentence.** Every failure below has the exact detection we run and the exact words we show.

Four commitments:

1. **Server playable within 10 minutes** on every packaged target, with no cloud account (J1, D13). Docker on a NAS gets 15 minutes because the person edits a compose file (assumption).
2. **Admin happens on the admin console (web or desktop) and the phone. Never on the TV.** The TV only shows calm status and points to the phone.
3. **Roles are permissions; the server enforces them in one policy module** (SRV-036). Surfaces only hide what the server would refuse anyway.
4. **Server state is a first-class input to every viewing surface.** A missing, asleep, misconfigured or out-of-date server produces a specific, calm screen on the TV, never "Unable to connect" (§S12).

## 2. Roles across surfaces

### 2.1 Role × surface matrix (which jobs happen where)

`●` = primary place for the job · `○` = possible, secondary · `—` = never.
"Admin console" = the `/manage` area of the web app, also opened inside the desktop and macOS apps ([plans/01-server.md §4](../plans/01-server.md)).

| Role | TV apps (`tvos`, `android-tv`, `fire-os`, `vega-os`, `webos`, `tizen`) | Phone (`ios`, `android-mobile`) | Tablet (`ipados`, Android tablets) | Desktop apps (`macos`, `windows`, `linux`) | Web (watch) | Admin console (web / desktop) | `car-audio` / `cast-receiver` | API |
|---|---|---|---|---|---|---|---|---|
| **R1 Owner** | ● watch · health notice only | ● approve devices, alerts, quick fixes, invites | ○ as phone | ● watch · ○ admin | ● watch | ● setup, remote access, backup, ownership, updates | ○ listen / cast | — |
| **R2 Admin** | ● watch · health notice only | ● approve devices, alerts, session timeline, quick fixes, invites | ○ as phone | ○ admin | ● watch | ● libraries, users, transcoding, plugins, remote access | ○ | — |
| **R3 Curator** | ● watch | ○ single fix-match | ● single fix-match on the sofa | ● bulk metadata | ● watch | ● metadata, collections, artwork | — | ○ via R8 tools |
| **R4 Member** | ● watch, own profile, request | ● watch, downloads, remote, approve own TV (proposal) | ● watch, downloads | ● watch | ● watch | — (own profile settings only, in the watch surface) | ● listen / cast | — |
| **R5 Guest** | ● watch granted libraries | ● watch, accept invite | ● watch | ○ watch | ● accept invite, watch | — | ○ cast | — |
| **R6 Child** | ● locked watch | ○ bound device | ● locked watch ("kids' device") | ○ shared computer | ○ shared computer | — | ○ through a parent's phone | — |
| **R7 Device (unattended)** | ● kiosk / kids' room TV bound to a profile | — | ○ bound kids' tablet | ○ HTPC | — | — (managed *from* here) | — | — |
| **R8 Automation** | — | — | — | — | — | — (tokens created here) | — | ● *arr tools, Home Assistant, dashboards |

**Rule from this matrix.** The TV never shows admin controls, even to R1. The one exception the research suggests — approving a device from the TV when the admin holds the remote (`context-of-use.md §3.4`) — **is not adopted.** Approval needs a phone or the admin console, so a guest holding the remote can never approve themselves.

### 2.2 Permission model expectations

The server enforces nine permission dimensions per role ([docs/01 roles](../docs/01-user-roles-and-personas.md#roles-permission-model)). Defaults we propose:

| Dimension | R1 Owner | R2 Admin | R3 Curator | R4 Member | R5 Guest | R6 Child | R7 Device | R8 Automation |
|---|---|---|---|---|---|---|---|---|
| Library access | All | All | All (read/edit metadata) | Granted (default: all non-adult) | Granted at invite | Granted by parent | Its bound profile's | Scoped |
| Max quality / bitrate | None | None | None | None at home; owner cap remote | Owner cap (default 8 Mbps, assumption) | Inherits | Inherits | n/a |
| Simultaneous streams | ∞ | ∞ | ∞ | 2 (assumption) | 1 (assumption) | 1 | 1 | n/a |
| Downloads | Yes | Yes | Yes | Yes | No unless granted | Parent decides | No | n/a |
| Transcoding allowed | Yes | Yes | Yes | Yes | Yes within cap | Yes | Yes | n/a |
| Requests | Approves | Approves | Yes | Yes | Off by default | Off | Off | Scoped |
| Rating ceiling | None | None | None | Optional | Optional | Required | Inherits | n/a |
| Time windows | — | — | — | Optional | Optional | Optional (bedtime) | Inherits | n/a |
| Remote vs local | Both | Both | Both | Both | Remote (that's the point) | Local by default | Local | Scoped |

**Expectations every surface must meet.**
- **Denied means invisible, not broken.** Content above a ceiling is absent from rails, search, artwork and deep links (SRV-036). A deep link to it opens "This isn't available on this profile."
- **Limits are explained in the viewer's words.** A guest hitting the cap sees "Playing at a lower quality because of [owner name]'s sharing limit," never a bitrate.
- **Role changes apply within 10 s** on every signed-in device, over the event channel (matches WEB-074's revoke target).
- **Approvals are role-gated.** Device approval: R1/R2, and R4 for their own profile (proposal). Invites: R1/R2. Child-profile changes: the parent member and R1/R2.
- **Tokens are scoped.** R7 devices get a revocable device token; R8 tools and plugins get least-privilege scoped tokens, never a user's token (SRV-221).
- **Owner recovery never depends on our cloud.** Recovery kit (SRV-172).
- **Every admin action is audited** (SRV-038) and visible as "Sean changed Mia's bedtime to 8 pm."

### 2.3 Where admin work happens

| Admin surface | What it does | Why there |
|---|---|---|
| **Admin console (web, desk width)** | Setup wizard, libraries, users, transcoding, remote access, plugins, backup, migration, diagnostics. | Admins sit at a desk for long tasks; dense tables are fine (`context-of-use.md §1.5`). |
| **Admin console (phone width)** | Overview, Sessions + timeline, Devices approve, Invites ([plans/01-server.md §4.3](../plans/01-server.md)). | Weekly jobs happen on the phone (`context-of-use.md §3.4`). |
| **Phone companion actions** (native, from push) | Approve a device, see "why did it buffer", apply a one-tap fix, resend an invite. | One tap from a notification. Push is optional (CLD-050); without it, an in-app badge. |
| **Desktop tray / menu-bar app** on the server machine | Status, "Open admin console", restart, update now. | The machine running the server (SRV-191, SRV-192). |
| **TV** | Calm health notice only ("Your server needs attention. [Admin] has been told."). | Shared room; remote can't type; anyone may hold it. |

---

## 3. Server journeys

Each journey lists steps, the surface, failure points (detection → words we show → fix), and a time budget.
Copy below is draft; final copy lives in the admin copy deck (SRV-147).

### S1. First-time setup (J1) — common flow

**Target: server playable within 10 minutes, measured from installer start to first frame on a TV** (J1; SRV-191 acceptance).

| # | Step | Surface | System does | Budget |
|---|---|---|---|---|
| 1 | Install | Target-specific (below) | Starts the service; opens a local setup page; shows a QR to continue on a phone. | ≤ 2 min |
| 2 | Name server, create owner | Admin console (server machine, phone via QR, or another PC) | Passkey if the page is a secure context, else password with "add a passkey later" (§S5). "Link cloud account" off by default. "Restore a backup" offered here as an equal choice (Home Assistant lesson, `context-of-use.md §3.3`). | ≤ 1 min |
| 3 | Add folders | Admin console | Folder picker; content type per folder with confidence; readable-file check (§S1 failures). | ≤ 2 min |
| 4 | Scan starts | Admin console | Items appear live; first items < 30 s (SRV-044). Hardware transcode self-test runs silently (SRV-071). | runs in background |
| 5 | Remote access | Admin console | Reachability test names the route and expected remote quality within 20 s (SRV-123). Skippable. | ≤ 1 min |
| 6 | Next steps | Admin console | "Install on your TV" with store links + pairing QR; invite links. | — |
| 7 | Pair TV (J3) | TV + phone | GP-2 → GP-4 ([file 04 X2](04-journeys-by-surface.md#x2--pair-a-tv-from-the-phone-j3-cross-device-view)). | ≤ 1 min |
| 8 | First play | TV | GP-7 with direct play. | ≤ 10 s |

**Common failures (all targets).**

| Failure | Detection | Words we show | Fix offered |
|---|---|---|---|
| Folder visible but files unreadable | `EACCES` on read of a sampled file; directory listing works | "I can see **Movies** but can't open its files. The server runs as user **media (uid 1000)**, which needs read access." | Target-specific steps (below) |
| Folder empty but user expects files | 0 entries on a path that is a mount point or a container volume | "This folder is empty from the server's point of view. If your files are on another drive or share, it may not be connected." | Check mount / volume line |
| Mixed content in one folder | Type detector confidence < threshold; both episode and film patterns | "This folder looks like it has films and TV shows together. Split it, or choose one type." | Per-subfolder type |
| inotify limit too low (Linux) | `ENOSPC` from watcher | "New files may not appear until the next scheduled scan." | One command (SRV-048) |
| No internet | DNS/HTTP probe fails | "No internet right now. Everything at home still works. Metadata and remote access will start when you're back online." | None needed (D10) |
| Metadata key missing (BYO key) | Provider returns 401 | "Titles will show file names until a TMDB key is added." | Link to add key (SRV-051) |

#### S1.1 Windows (SRV-191)

| Install | Signed MSI (or winget) → Windows service + tray app; firewall rule added at install (`desktop-console-web-server.md §9.2`). Browser opens `http://localhost:<port>`. |
|---|---|
| Failure: network marked "Public" | Detection: Windows network category API reports Public → mDNS/inbound blocked. Words: "Windows treats this network as public, so other devices can't see the server." Fix: one button opens the network setting; or "Allow on this network" (assumption: API access from the service). |
| Failure: mapped drive letters | Detection: folder path starts with a letter that is a per-user network mapping. Words: "The server runs in the background and can't see drive **Z:**. Use the network address instead: `\\NAS\Movies`." Fix: path rewritten if we can resolve it. |
| Failure: SMB share needs credentials | Detection: `ERROR_ACCESS_DENIED` on UNC path from the service account. Words: "The server needs permission to open `\\NAS\Movies`." Fix: "Run the service as your user" or enter share credentials in the console (stored in Windows Credential Manager, assumption). |
| Failure: PC sleeps | Detection: power plan sleep timeout > 0 and on battery/AC. Words: "This PC goes to sleep after 30 minutes, which will stop the server." Fix: "Keep awake while someone is watching" (proposal). |
| Failure: SmartScreen warning at install | Not detectable by us. Mitigation: sign from first public beta (`desktop-console-web-server.md` cross-surface 2). |
| Hardware | NVENC, QSV, AMF all work from a service (§9.2). |
| Budget | ≤ 10 min. |

#### S1.2 macOS (SRV-192)

| Install | Notarized pkg → launchd + menu-bar app. VideoToolbox is the only GPU path (`desktop-console-web-server.md §9.9`). |
|---|---|
| Failure: Local Network prompt | Detection: menu-bar app's discovery blocked (verify daemon exemption, §9.2). Words: "Allow **[App]** to find devices on your network, or TVs won't see the server." Fix: deep link to Privacy & Security. |
| Failure: Files and Folders / external drive access | Detection: `EPERM` on a folder under the user's home or `/Volumes`. Words: "macOS is blocking access to **Movies**." Fix: deep link to Privacy & Security → Files and Folders (or Full Disk Access) (verify which applies to a launchd daemon). |
| Failure: Docker Desktop instead of pkg | Detection: running in a Linux container on macOS (no `/dev/dri`, Docker Desktop VM). Words: "Docker on a Mac can't use the Mac's video hardware. Install the Mac app for faster conversions." |
| Failure: Mac sleeps | As Windows. |
| Budget | ≤ 10 min. |

#### S1.3 Linux distro package (SRV-193)

| Install | apt/dnf repo or `.deb`/`.rpm`/tarball; static musl binary + separate FFmpeg (plan 01 §5.17); systemd unit; setup URL printed and shown as QR in the terminal (proposal). |
|---|---|
| Failure: `/dev/dri` permission | Detection: render node exists, `open()` returns `EACCES`; service user not in `render`/`video` group. Words: "Found Intel graphics, but the server isn't allowed to use it." Fix: exact command, e.g. `sudo usermod -aG render media && sudo systemctl restart <service>`. |
| Failure: VA-API driver missing | Detection: i915/xe kernel driver present, VA-API init fails. Words: "Intel graphics found, but its video driver isn't installed." Fix: distro-specific package name (`intel-media-driver` / `intel-media-va-driver`). |
| Failure: NVIDIA driver missing | Detection: PCI NVIDIA device, no `nvidia-smi`/NVENC. Words: "NVIDIA card found without its driver." Fix: distro guide link. |
| Failure: SELinux denies media folder | Detection: `EACCES` with SELinux enforcing and an AVC denial (verify detection method). Words: "Fedora's security rules are blocking **/srv/media**." Fix: labelling command. |
| Failure: firewall (ufw/firewalld) | Detection: phone via QR can't reach the page while localhost works. Words: "Your firewall is blocking other devices." Fix: one command per firewall. |
| Budget | ≤ 10 min. |

#### S1.4 Docker / Compose (SRV-190)

| Install | Published compose file with `network_mode: host`, `/dev/dri` mapping and an NVIDIA variant; images on GHCR, cosign-signed (`desktop-console-web-server.md §9.9`). |
|---|---|
| Failure: bridge networking | Detection: only container-internal interfaces (e.g. 172.17.0.0/16), no LAN address; mDNS and UPnP fail. Words: "The server is in a closed-off container network, so TVs can't find it and remote access can't open a port." Fix: "Add `network_mode: host`" with the exact line. |
| Failure: GPU not mapped | Detection: host is Intel/AMD (CPU flags/PCI via sysfs, verify) but no `/dev/dri` in container. Words: "Your computer has video hardware, but the container can't see it." Fix: `devices: - /dev/dri:/dev/dri`. |
| Failure: GPU mapped, permission denied | Detection: `/dev/dri/renderD128` present, `EACCES`; read the device's group id. Words: "GPU found, but the container can't use it. Add this line to your compose file:" Fix: `group_add: ["<detected gid>"]` (`context-of-use.md §3.2`). Never suggest `chmod 777`. |
| Failure: NVIDIA toolkit missing | Detection: no `/dev/nvidia*` while compose requests GPU. Words: "Install the NVIDIA Container Toolkit to use your graphics card." |
| Failure: PUID/PGID mismatch | Detection: `EACCES` on media; report container uid/gid vs file owner. Words: "Files belong to user 1026, but the server runs as 1000." Fix: set `PUID=1026` (or the `user:` line). |
| Failure: volume not mounted | Common "folder empty" case above. |
| Failure: rootless Podman | Detection: rootless runtime + `/dev/dri` `EACCES`. Fix: `--group-add keep-groups` (verify, §9.2). |
| No claim token | Owner is created on the local page; nothing time-limited pasted into config (Plex lesson, `context-of-use.md §3.2`). |
| Budget | ≤ 10 min on a Linux host; ≤ 15 min on a NAS via its container app (assumption). |

#### S1.5 Synology (SRV-194, Phase 5; Container Manager before then)

| Install | SPK from Package Center (unprivileged, Synology-signed) (`desktop-console-web-server.md §9.3`). Before Phase 5: Container Manager with our compose file (S1.4). |
|---|---|
| Failure: model has no usable GPU | Detection: CPU model (J4125 on DS225+/DS425+ "x25" without i915; Ryzen V1500B on DS925+/DS1525+) and no `/dev/dri`. Words: "This Synology has no video hardware the server can use. Most of your devices will still play files directly. Converting video for phones away from home will use the processor and may be slow." Fix: "Which of my files will need conversion?" report (proposal). |
| Failure: shared folder permission | Detection: `EACCES` on `/volume1/<share>`. Words: "Give the **[App]** package read access to the **video** shared folder." Fix: step path in DSM: Control Panel → Shared Folder → Edit → Permissions (verify package-user naming). |
| Failure: Container Manager not supported | Detection: none (install fails before us). Mitigation: support page lists models (verify list). |
| Disks sleeping | Quiet-hours setting delays trickplay/intro jobs (`desktop-console-web-server.md §9.6`). |
| Budget | ≤ 10 min (package); ≤ 15 min (container). |

#### S1.6 QNAP (SRV-195, Phase 6)

| Install | Signed QPKG from App Center, or Container Station + compose (`desktop-console-web-server.md §9.4`). |
|---|---|
| Failure: unsigned-app warning | Avoided by signing (verify QNAP default). |
| Failure: GPU on non-Intel models | Detection as Synology. Same words. |
| Remote access posture | Because of QNAP's ransomware history (§9.4), default the remote route to peer-to-peer/relay and **ask before opening a router port** on QNAP (proposal). Words: "We can open a port on your router for the fastest remote access. QNAP boxes are often targeted; peer-to-peer is safer. Open a port anyway?" |
| Budget | ≤ 10 min (package). |

#### S1.7 Unraid (SRV-194)

| Install | Community Apps template (needs OSI-licensed template repo, §9.4). Template exposes host networking, `/dev/dri`, PUID/PGID, appdata path. |
|---|---|
| Failure: GPU driver plugin missing | Detection: NVIDIA card with no device nodes / Intel without `/dev/dri`. Words: "Install the **Intel GPU TOP** or **NVIDIA Driver** plugin from Community Apps, then restart this app." |
| Failure: database on the array | Detection: appdata path on a spinning-disk array share (verify detection). Words: "Your library database is on slow disks. Move appdata to the cache drive for a faster app." |
| Failure: bridge (`br0`/bridge) mode | As Docker. |
| Budget | ≤ 10 min. |

#### S1.8 TrueNAS SCALE (SRV-195)

| Install | Community-train app (Docker Compose based) (`desktop-console-web-server.md §9.4`). |
|---|---|
| Failure: dataset ACL | Detection: `EACCES`; report app uid (verify default apps user). Words: "Give the apps user read access to the **media** dataset." Fix: path in the TrueNAS UI. |
| Failure: GPU not passed to app | Detection: no `/dev/dri` or NVIDIA nodes. Words: "Turn on GPU access for this app in its settings." |
| Budget | ≤ 10 min. |

#### S1.9 Raspberry Pi (Pi 5) and Rockchip boards

| Install | arm64 package or image; systemd (`desktop-console-web-server.md §9.2`). **No ticket covers this yet** (proposed SRV-242). |
|---|---|
| Expectation setting | Pi 5 has no H.264 hardware encode or decode; HEVC decode only (verify). We say it during setup, not after the first failure: "A Raspberry Pi plays files directly and can repackage them, but it can't convert video. Devices that need conversion won't play those files." |
| Failure: power or heat throttling | Detection: throttling flags from firmware (verify interface). Words: "Your Pi is slowing down because of power or heat. Use the official power supply." |
| Failure: database on SD card | Detection: DB path on `mmcblk`. Words: "The library database is on the SD card, which wears out. Move it to the USB SSD." |
| Rockchip (RK3588) | RKMPP path needs vendor kernel (verify); label "direct play / remux tier" unless the self-test passes. |
| Budget | ≤ 10 min. |

### S2. Library import and metadata matching (J2, D14, D18)

**Surfaces:** admin console (bulk, desk), tablet (single fixes), phone (single fix from a notification). **Never TV**: on the TV, a member can only "Report wrong info", which lands in the curator queue (proposal).

| # | Step | System does |
|---|---|---|
| 1 | Scan finishes the first pass | Library cards show counts and "12 need review" (SRV-058). |
| 2 | Open "Needs review" | Low-confidence matches with the reason ("Two films called *Dune*"). |
| 3 | "Fix match" | Search by title, year, or TMDB/TVDB/IMDb ID; preview poster and synopsis; apply (SRV-055). **3 actions.** |
| 4 | Lock fields | Lock icon per field; locks survive every rescan (SRV-054). |
| 5 | Bulk | Select a folder or filter; edit genre, collection, episode order (SRV-056, SRV-052). |
| 6 | Optional rename | Suggested file name shown, never applied without a click (assumption: rename is a Phase 6 tool). |

**Migration import (D18, SRV-173–176, Phase 5).** Source picker → connect → dry-run preview (users, libraries, history, ratings, collections) → path mapping → import → report of what couldn't be mapped. Offered in setup step 2 next to "Restore a backup".

| Failure | Detection | Words we show |
|---|---|---|
| Anime order wrong | Absolute-numbered files vs aired-order provider | "These episodes look numbered 1–500 in one run. Switch this show to absolute order?" |
| Rescan undid an edit | Must not happen; test SRV-054 | — |
| Plex path differs from ours | Import preview finds paths that don't exist here | "Plex stored files under `/data/movies`. Where are they on this server?" |
| Provider rate limit | 429 from provider | "Getting details slowly because TMDB asked us to wait. It will finish on its own." |

**Budget:** fix one mismatch ≤ 30 s; import a 10k-item Plex library preview ≤ 2 min (assumption).

### S3. Hardware transcoding: enable and diagnose

**Surfaces:** silent self-test during setup; result on Overview; detail under Playback → Transcoding (WEB-078). The self-test runs per encoder for ~5 s at startup and on driver change (plan 01 §5.5, SRV-071).

| State | Detection | Words on Overview | Fix |
|---|---|---|---|
| Working | Self-test encode passes | "Video conversion uses **Intel Quick Sync**. It can handle about 3 conversions at once." | — |
| Found but blocked | Device exists, `EACCES` | "Found **Intel graphics**, but the server isn't allowed to use it." | Target-specific (S1.3, S1.4) |
| Found, driver missing | Kernel device present, API init fails | "Graphics found without its video driver." | Package name |
| Not present | No device | "This machine has no video hardware we can use. Most devices will still play files directly." | "Which files need conversion?" report |
| Broke after an update | Previous self-test passed, current fails, driver/OS version changed | "Video conversion stopped working after the last system update." | Roll back FFmpeg file (SRV-220) or driver guide |
| Over capacity | Live sessions exceed the tested concurrency | "Three people are converting video at once. New conversions will be slower." | "Limit remote quality" |
| Codec gap | Source is H.264 10-bit (no Intel/NVIDIA/AMD decode, §9.2) | "Some anime files use a format no graphics card can decode. They will convert on the processor." | Pre-convert option (Phase 6) |
| NVENC session cap | Driver session limit reached (verify cap) | "Your NVIDIA card's driver allows only N conversions at once." | — |

**Rule:** the Overview card always says what the hardware means for the household, not just its name.
**Budget:** self-test complete before the setup wizard reaches step 5 (≤ 2 min after install).

### S4. Remote access

**Surfaces:** admin console (Remote access screen, WEB-075); setup step 5; phone for alerts. Ladder per decision A6 ([plans/00 §3](../plans/00-program-plan.md)) and plan 01 §5.9.

| Rung | What happens | Needs our cloud? |
|---|---|---|
| 1. Direct with port mapping | UPnP / NAT-PMP / PCP opens a port (SRV-120); DNS name + certificate (SRV-121, CLD-020). | DNS name and certificate: yes (keypair, no account). User-managed domain: no. |
| 2. Peer-to-peer (iroh) | Hole punching for native apps (SRV-122, CORE-027). | Coordination via directory/relay: yes. |
| 3. Relay | Encrypted relay at cost, with a free allowance (CLD-040–043). | Yes. |
| 4. Expert | Reverse proxy, custom domain (SRV-124); self-hosted relay (SRV-125). | No. |

**Flow.** Testing… → "Friends can reach this server" + method + expected remote quality from an upload speed test → or one named failure. Verdict within 20 s (SRV-123).

| Failure | Detection | Words we show | Fix |
|---|---|---|---|
| CGNAT | Router's WAN address (from UPnP/NAT-PMP) is in 100.64.0.0/10 or private, or differs from the public address our directory sees | "Your internet provider shares one internet address between many homes, so the router can't accept connections. We're using a peer-to-peer connection instead. This is normal." | None needed; P2P |
| Double NAT | Router WAN address is private (e.g. ISP box + own router) | "There are two routers between this server and the internet." | Bridge-mode guide; P2P meanwhile |
| UPnP off | No UPnP/NAT-PMP/PCP response | "Your router doesn't allow automatic port opening." | Router-specific steps *only after* P2P also fails |
| Mapping succeeded, unreachable from outside | Outside probe (from our directory) fails | "The router opened a port, but something is still blocking it — often a firewall or a second router." | Named check list |
| Only relay works | P2P fails, relay works | "Working through our relay. Remote quality is limited to about **X Mbps**." | "Make it faster" → port or bridge guide |
| Upload too slow | Speed test < guest cap | "Your upload speed is about 6 Mbps. Friends will get up to 1080p at a lower quality." | Set guest cap automatically |
| Relay allowance used | CLD-041 cap | "This month's free relay allowance is used. Direct or peer-to-peer connections still work." | Self-host relay, or at-cost |
| Docker bridge | As S1.4 | — | — |
| Cloud off by choice | Owner unlinked | "Remote access works only with a direct connection, because cloud help is off." | Port mapping or own domain |

**Guest-facing rule.** Before a guest presses play, the app knows the route and shows expected quality ("Playing via relay — up to 720p") (`context-of-use.md §3.2`, relay row).
**Open question.** IPv6 direct reachability is not in plan 01; many CGNAT homes have public IPv6 (assumption). Proposed spike SRV-233.
**Budget:** verdict ≤ 20 s; whole step ≤ 1 min.

### S5. HTTPS for the LAN web app

**Why this is a journey, not a setting.** Browsers block an HTTPS page from calling `http://192.168.x.x` (mixed content) and Chrome is adding Local Network Access prompts (`desktop-console-web-server.md §8.6`). Vega blocks cleartext HTTP (`google-amazon.md §7.6`). Cast receivers likely reject self-signed certificates (`google-amazon.md §4.6`, verify). Passkeys (WebAuthn) need a secure context; `localhost` counts, a LAN IP over HTTP does not.

**Recommended default.**
1. At install, the server creates its key pair and **asks once** (setup step 2): "Get a secure address for this server? This tells our service your server's ID and internet address, nothing else." Default **on**; no account needed (CLD-031, CLD-020).
2. The server gets `<server-id>.<ourdomain>` with a real certificate. LAN clients resolve it to the server's **private** address; remote clients to the public route.
3. The web app is served **by the server itself** on that name, so it is same-origin (§8.9).
4. If the owner says no: plain HTTP on the LAN, same-origin for browsers. We list what stops working, in plain words: "Without a secure address: Fire TV (new models) and Chromecast can't play from this server, and passkeys only work on the server machine." (Self-signed certificates are never the default; they produce browser warnings.)

| Failure | Detection | Words we show | Fix |
|---|---|---|---|
| Router blocks private answers for public names (DNS rebinding protection, e.g. on some routers and Pi-hole; Plex's `plex.direct` hits the same, verify) | Client resolves the name → no answer or blocked, while mDNS finds the server | "Your router is blocking the server's secure address at home." | Router/DNS exception for `<ourdomain>`; meanwhile fall back to LAN IP over HTTP where the platform allows |
| Certificate renewal failing | Expiry < 14 days and renew errors (CLD-022) | "The server's secure address expires in 9 days. It will keep trying; nothing to do yet." → at 3 days: Overview alert | Check internet / DNS helper status |
| Phone setup via QR before certificate exists | Wizard opened over HTTP from another device | Wizard skips passkey: "Use a password for now. You can add a passkey once the secure address is ready." | Auto-prompt to add passkey later |

**Budget:** certificate issued ≤ 2 min after install when online (assumption, CLD-020).

### S6. Inviting users (J6)

**Surfaces:** admin console or phone (create); any device (accept). **Target: guest watching in under 3 minutes without calling the admin.** Invite created and shared in < 30 s (SRV-143).

| # | Who / surface | Step |
|---|---|---|
| 1 | Admin, phone or console | Choose libraries → limits (quality, streams, downloads, local/remote) → expiry → link + QR + short code. |
| 2 | Admin | Share via the system share sheet. |
| 3 | Guest, any device | Opens `go.<ourdomain>/i/<code>` (CLD-055) or, with cloud off, the server's own `/i/<code>`. Landing page detects the device: open app / get app / watch in browser (CLD-056). Never asks for a vendor account. |
| 4 | Guest | Creates a profile on the owner's server (name + passkey or password). |
| 5 | Guest | Plays in the browser immediately, or after install via deferred deep link (CLD-057). |
| 6 | Guest with a TV | Pairs it from the phone that accepted the invite (file 04 X2). |

| Failure | Detection | Words (guest) | Words (admin) |
|---|---|---|---|
| Remote access off at invite time | Route check when creating a remote invite | — | "Remote access is off, so this invite only works in your home. Turn it on?" |
| Server unreachable when guest opens link | Landing page / app can't reach any route | "**[Owner]'s** server isn't reachable right now. Try again later; we've let them know." | Push/badge: "Alex tried to join but couldn't reach the server." |
| Expired / revoked / used | Server state | One sentence + "Ask **[owner]** for a new invite." | Resend button |
| Guest's device can't play directly | Capability report | Normal play with server conversion | Session card shows "Converting for Alex's browser" |
| Relay-only route, slow | Route = relay | "Playing at up to 720p." | — |

**Gap:** no server-side invite ticket exists; APL-040 and AND-040 depend on "SRV invites". Proposed SRV-243.

### S7. Kids' profiles and curation

**Surfaces:** phone first (parents manage from the phone, `context-of-use.md §2.6`), admin console for bulk. Child *uses* the TV or tablet (file 04 J10).

| # | Step | System does |
|---|---|---|
| 1 | Parent: "Add a child" | Name, avatar, age → proposes a rating ceiling per country system (assumption). |
| 2 | Choose libraries | Defaults to a "Kids" library if detected, else all libraries filtered by ceiling. |
| 3 | Time budget and bedtime | Daily minutes; allowed hours (SRV-037). |
| 4 | PIN | Exit PIN and "play above ceiling" PIN. |
| 5 | **Preview as child** | Parent sees the child's home on the phone before handing over (proposal). |
| 6 | Put a device in kids mode | Bind a tablet or bedroom TV to the profile (R7). |

**Curation (R3).** Curators build collections and a hand-picked "For Mia" rail; set household default rail order that members can still change (D6). Requests from members land in one queue.

| Failure | Detection | Words |
|---|---|---|
| Unrated items | No certification metadata | "214 items have no rating. Hide them from children?" (default: hide) |
| Time budget hit mid-episode | Server clock | Child: "Time's up for today. Ask a grown-up for more." Parent push: "Mia reached today's limit. Add 15 minutes?" |
| Wrong PIN attempts | 5 failures | Lock for 5 min; notify parent (assumption) |

**Budget:** create a child profile ≤ 2 min on the phone.

### S8. Health, monitoring and updates

**Surfaces:** Overview (console), push/badge (phone), tray/menu-bar (server machine), TV calm notice.

**Health cards** (plan 01 §4.2): storage, scan, remote access, hardware encoding, updates, backups, plugin errors, certificate. Each card: one sentence + one action.

| Signal | Detection | Alert level | Words |
|---|---|---|---|
| Disk nearly full | < 5% free on DB or cache volume | Warning | "The server's disk is 96% full. Conversions will stop at 100%." |
| Media drive missing | Library root unreachable | Critical | "The drive with **Movies** isn't connected. Those titles are hidden until it's back." (items not deleted) |
| Backup overdue | Last success > 2× schedule | Warning | "No backup for 15 days." |
| Plugin crashing | Out-of-process restarts > N | Warning | "The **OpenSubtitles** plugin keeps stopping. It's been paused." |
| Update available | Channel feed | Info | "Version 1.4 is ready. What's new · Update tonight." |

**Updates (SRV-196, Phase 4).**
1. Owner picks stable or beta, and auto or manual.
2. Before any update: automatic backup of DB + config (plan 01 §5.2 rule).
3. Active viewers get a warning over the event channel: "Server restarting for an update in 2 minutes" (proposed SRV-244); updates wait for idle by default.
4. After restart: migrations with progress on Overview; hardware self-test re-runs.
5. Rollback: "Go back to 1.3" keeps the pre-update backup.

**Client/server version compatibility.** The server supports current and previous API versions (SRV-025). Clients older than N-1 and servers older than a client's minimum get a specific screen (§S12). Budget: update + restart ≤ 2 min for a 50k library without a heavy migration (assumption).

### S9. Backup, move and recover (J16)

**Surfaces:** admin console only (rare, critical; `context-of-use.md §3.4`).

| # | Step | System does |
|---|---|---|
| 1 | Schedule | Destination (local path or share), frequency, keep-N (SRV-170). |
| 2 | Recovery kit | Printable PDF: server ID + recovery key (SRV-172). Prompted in setup step 6 and on first backup. |
| 3 | Move | New machine: install → setup step 2 "Restore a backup" → choose file → path remap ("`D:\Movies` is now `/volume1/video/Movies`") → restore (SRV-171). |
| 4 | Clients reconnect | Server ID kept, so TVs and phones reconnect without re-pairing. New address learned via mDNS / directory. |
| 5 | Re-check | Hardware self-test, remote-access test and certificate re-issue run automatically. |

| Failure | Detection | Words |
|---|---|---|
| Paths don't exist after restore | Library roots missing | "Your old server kept films at `D:\Movies`. Where are they now?" |
| OS path style change | Windows ↔ POSIX | Automatic separator mapping; preview before apply |
| Old server still running with same ID | Directory sees two live endpoints for one ID | "Two servers are using this identity. Turn off the old one." |
| Lost owner passkey and no cloud | Owner sign-in fails | "Use your recovery kit." (no cloud dependency, D10) |
| Backup from a newer version | Schema version > installed | "This backup is from version 1.6. Update this server first." |

**Budget:** restore ≤ 15 min excluding media copy time (assumption); every client reconnects within 1 min of the server returning (assumption).

### S10. Plugin management

**Surfaces:** admin console (WEB-081, Phase 6; plugins v1 in Phase 5 per plan 01 §7).

| # | Step | System does |
|---|---|---|
| 1 | Browse catalogue | Signed plugins (SRV-132); type and what it adds. |
| 2 | Review permissions | Manifest in plain words: "Can contact `api.opensubtitles.com`. Can read subtitle files. Cannot see users." (SRV-130) |
| 3 | Install | Runs sandboxed (WASM) or out-of-process; never in the server process. |
| 4 | Configure | Plugin settings rendered from a schema (assumption). |
| 5 | Monitor | Health card; logs per plugin; auto-pause on repeated crashes. |
| 6 | Update | Compatibility checked against server API version before offering. |

| Failure | Detection | Words |
|---|---|---|
| Unsigned plugin | No valid signature | "This plugin isn't signed. Only install it if you trust the author." + typed confirmation |
| Asks for broad network access | Manifest wildcard host | "This plugin can contact any website." |
| Incompatible after server update | API version mismatch | "Paused: needs an update for server 1.5." |

### S11. "Why did that buffer?" — the admin's half (J12)

**Surfaces:** phone (from an alert or a member's report), console Sessions. The viewer's half is in [file 04 J12](04-journeys-by-surface.md#j12--why-did-that-buffer-the-viewers-half-must).
Steps: alert or report → session timeline in plain language (SRV-150) → cause (SRV-151) → one-tap fix (SRV-152). Example timeline from J12: "Phone on cellular asked for 4K → server converted with the processor because graphics conversion is off → processor at 100% → buffering." Fix: "Turn on graphics conversion" or "Limit remote quality to 8 Mbps". **Budget:** admin identifies the cause in ≤ 60 s (assumption; SRV-142 tests it).

### S12. How server readiness shows up on viewing surfaces

GP-1 is "server ready". When it isn't, every surface (TV most of all) shows a specific state with one next action. Members see calm words; admins additionally get the fix on their phone. Builds on `context-of-use.md §2.8`.

| Server state | Detection (client) | TV shows (member) | Admin gets | Golden step affected |
|---|---|---|---|---|
| No server on the network, first launch | No mDNS answer in 3 s; no saved server | "Let's find your library." QR: "Set up a server on a computer" · "I have one, add it" | — | GP-1/GP-2 |
| Server found, not approved | Device-code pending | "Waiting for **[admin]** to approve." QR fallback | Push: approve | GP-2 |
| Server set up, no libraries yet | Libraries count 0 | "**Home Server** is ready but has no folders yet. **[Admin]** can add them from a computer or phone." | Overview: add folders | GP-4 |
| First scan running | Scan job active | Home with items appearing; "Still adding your library — 1,240 titles so far." | — | GP-4 |
| Known server, asleep or off (at home) | Saved route fails on LAN | Cached home stays, play buttons dimmed: "Can't reach **Home Server**. It may be off or asleep." Retry · Wake (if Wake-on-LAN set up, proposed SRV-245) · Downloaded items | Push: "Home Server is offline" | GP-4/GP-7 |
| Away, remote access off | Not on home LAN; no remote route | "This server is only available at home." | One-step fix card | GP-4 |
| Away, remote failing | All rungs fail | "Can't connect away from home. **[Admin]** has been told." | Named rung failure (S4) | GP-4 |
| Relay only | Route = relay | Normal home; player shows "Playing at up to 720p" | — | GP-7 |
| Misconfigured: conversion broken | Session decision needs transcode; server reports encoder failure | Title plays if direct; otherwise "This title can't play on this TV right now. **[Admin]** has been told." | Fix card (S3) | GP-7 |
| Drive with media missing | Server hides items | Items absent; nothing broken shown | Critical card (S8) | GP-4 |
| Server restarting for update | Event-channel notice | "**Home Server** is updating. Back in about a minute." Playback resumes automatically | — | GP-8 |
| Server too old for this app | `/.well-known/server` version < client minimum (SRV-024) | Works with features hidden; Settings shows "Some features need a server update." If below hard minimum: "This app needs a newer server. **[Admin]** has been told." | Update card | GP-1 |
| App too old for server | Server rejects API version < N-1 (SRV-025) | "Update this app to keep watching." Store deep link | — | GP-1 |
| Certificate expired (secure-only TVs, Vega/Cast) | TLS failure on the server's name | "Can't make a secure connection to **Home Server**. **[Admin]** has been told." | Critical card (S5) | GP-2/GP-7 |
| Our cloud is down | Directory/relay unreachable | Nothing at home; away via relay: as "remote failing" | Status page link | none at home (CLD-070) |

**Rules.** Never discard the cached library because the server is offline. Never show an error code first. Never ask a member to fix server settings. Always one next action.

### S13. Time budgets summary

| Journey | Budget | Source |
|---|---|---|
| Install → first play on TV (packaged targets) | ≤ 10 min | J1, SRV-191/192 |
| Install → first play (Docker on NAS) | ≤ 15 min | assumption |
| First items visible during scan | < 30 s | SRV-044 |
| Hardware self-test done | before setup step 5 | SRV-071 |
| Remote-access verdict | ≤ 20 s | SRV-123 |
| Invite created and shared | < 30 s | SRV-143 |
| Guest watching from invite | < 3 min | J6 |
| Fix a mismatch | 3 actions, ≤ 30 s | J2, SRV-055 |
| Child profile created | ≤ 2 min | assumption |
| Cause of a buffer identified | ≤ 60 s | assumption |
| Restore (excluding media copy) | ≤ 15 min | assumption |
| Revoked device signed out | ≤ 10 s | WEB-074 |

---

## 4. Changes to existing plans

| Plan / ticket | Change | Reason |
|---|---|---|
| [plans/01-server.md §5.9](../plans/01-server.md) step 1 "LAN: direct HTTPS with a local certificate" | Default LAN path is the server's real `<server-id>.<ourdomain>` certificate, opt-in at setup with default on; plain HTTP same-origin as the no-cloud fallback; self-signed never default. | §S5: Vega cleartext block, Cast self-signed rejection, WebAuthn secure context. |
| [plans/08-cloud-services.md §2](../plans/08-cloud-services.md) "never required" list | Add an honest note: without the DNS/certificate helper, LAN still works in browsers and native apps, but `vega-os` and `cast-receiver` cannot play. | Charter must not over-promise (D9). |
| [plans/01-server.md §4.2](../plans/01-server.md) wizard step 2 | Add "Restore a backup / Import from Plex, Jellyfin, Emby" as an equal first choice. | Home Assistant lesson (`context-of-use.md §3.3`). |
| `context-of-use.md §3.4` (research) | TV device approval by the admin holding the remote: not adopted. | A guest holding the remote could approve themselves. |
| SRV-194 (Synology Phase 5) | Ship a supported Container Manager compose path and its self-tests in Phase 1 (with SRV-190). | P2 families often own a Synology; Phases 1–4 would otherwise have no guided path. |
| SRV-195 (QNAP/TrueNAS P2, Phase 6) | Keep timing; add the QNAP "ask before opening a port" posture. | §S1.6. |

## 5. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

Types limited to those accepted by `tools/backlog_to_csv.py`.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-242 | Raspberry Pi 5 / arm64 package with "direct play tier" setup copy | infra | P2 | 5 | S | SRV-193, SRV-071 | J1 | Installs on Pi OS 64-bit; setup states the no-conversion limit before folders are added. |
| SRV-233 | Spike: IPv6 direct reachability as a remote-access rung | spike | P1 | 2 | S | SRV-123 | D11 | Report on share of lab/beta homes reachable over IPv6 behind CGNAT. |
| SRV-243 | Invite backend: create, limits, expiry, redeem, revoke, convert | feature | P0 | 1 | M | SRV-030, SRV-036 | J6, D12 | Guest redeems a link and plays in < 3 min; works with cloud blocked via server `/i/<code>`. |
| SRV-244 | Planned-restart notice to active sessions; update waits for idle | feature | P1 | 4 | S | SRV-022, SRV-196 | S8 | Players show the notice ≥ 60 s before restart and resume after. |
| SRV-245 | Wake-on-LAN registration and client "Wake" action | feature | P2 | 3 | S | SRV-039 | S12 | Sleeping server woken from a TV in lab test. |
| SRV-231 | Folder-permission and empty-mount detectors with uid/gid in the message | feature | P0 | 1 | S | SRV-040 | J1, D13 | Docker, Synology, TrueNAS, SELinux fixtures each produce the right message. |
| SRV-229 | Network-mode and GPU-visibility detectors for containers (bridge, no `/dev/dri`, group gid) | feature | P0 | 1 | S | SRV-071, SRV-190 | J1, D13 | Each misconfigured compose fixture yields the exact compose line to add. |
| SRV-232 | CGNAT / double-NAT detector feeding the remote-access verdict | feature | P0 | 1 | S | SRV-120, CLD-032 | D11 | Lab CGNAT and double-NAT setups named correctly in ≤ 20 s. |
| SRV-234 | "Which files need conversion?" report for no-GPU hardware | feature | P1 | 2 | S | SRV-060, SRV-071 | D13, S3 | Report lists files per household device that would need a transcode. |
| SRV-235 | Server/client version-compatibility responses and copy | feature | P0 | 1 | S | SRV-024, SRV-025 | S12 | Old client and old server each get the specific state from §S12 in contract tests. |
| SRV-238 | Synology Container Manager supported compose path (pre-package) | infra | P0 | 1 | S | SRV-190 | J1 | Moderated test on a DS-class box reaches first play ≤ 15 min. |
| WEB-106 | DNS-rebinding detection and router-exception guidance | feature | P1 | 2 | S | CLD-020 | S5 | Client detects blocked private answers and shows the guidance; LAN falls back where allowed. |
| WEB-107 | Setup wizard: secure-address consent and passkey-later path | design | P0 | 1 | S | WEB-070, CLD-020 | J1, S5 | Prototype test: owners understand what leaves the house; phone setup completes without passkey. |
| APL-154 | Admin quick actions from push (approve device, apply fix) | feature | P1 | 3 | M | CLD-050, SRV-152 | J3, J12 | Approve and one-tap fix complete from the notification without opening the console. |
| AND-149 | Admin quick actions from push (approve device, apply fix) | feature | P1 | 3 | M | CLD-050, SRV-152 | J3, J12 | As APL-154 on Android. |
| CORE-126 | Server-state model for clients (the §S12 states) | feature | P0 | 2 | M | CORE-025, CORE-027 | S12, D10 | Every client renders each §S12 state from one core enum with shared strings. |
| DS-159 | Design: TV server-state screens (§S12) | design | P0 | 2 | M | TVW-010, AND-023, APL-022 | S12 | All states approved with one action each and no error codes. |
| PGM-043 | Moderated setup tests per install target | test | P0 | 1 | M | PGM-032 | J1 | Each packaged target meets its §S13 budget with 5 P2 participants. |

## 6. Open questions for Sean

1. **Secure address default on?** Proposed: yes, with a one-sentence consent at setup. It uses our cloud (no account) but makes Vega, Cast and passkeys work at home.
2. **Can Members approve TVs for their own profile?** Proposed yes; Owner/Admin approve everything else.
3. **Guest defaults:** 1 stream, 8 Mbps cap, no downloads — acceptable starting values?
4. **Synology before Phase 5:** fund a supported Container Manager path in Phase 1 (proposed SRV-238)?
5. **QNAP:** ask before opening a router port, defaulting to peer-to-peer?
6. **Raspberry Pi:** support it officially as a "direct play tier" target, or community only?
