# Plan 01 — Server

_Status: plan for review. Nothing is built yet._
_Inputs: [program plan](00-program-plan.md), [tech-stack evaluation §4 and §7](../docs/tech-stack-evaluation.md), [teardown: desktop, web, server](../research/teardown/desktop-web-server.md) (Plex Media Server, Jellyfin, Emby, Channels DVR sections), [journeys](../docs/02-user-journeys.md), [experience deltas](../docs/03-experience-deltas.md)._
_Backlog: [backlog/server.md](../backlog/server.md) (prefix `SRV`)._

## 1. The answer first

The server is **one Rust program** that a household runs on a PC, Mac, NAS or in Docker.
It owns the library, the users, the watch history and the remote-access setup.
It works fully **without our cloud and without the internet** at home.

Five things make it better than Plex, Jellyfin and Emby:

1. **It prefers the original file.** Order of preference: direct play → remux only → audio-only conversion → full transcode. Every downgrade is logged with a reason.
2. **It explains itself.** Each playback session has a plain-language timeline and a one-tap fix for common problems (J12, D4).
3. **Remote access sets itself up.** Port mapping, then peer-to-peer, then relay, with a live health check (D11).
4. **It never blocks on scans.** Items appear as they are found; filtering and paging happen in SQL, not memory (Jellyfin 10.11 lesson).
5. **Plugins can't crash it.** Plugins run sandboxed in WebAssembly or in a separate process, never loaded into the server itself (idea borrowed from Navidrome; the opposite of Jellyfin and Emby, where in-process .NET plugins crash the server and break on every release).

### 1.1 Lessons from the teardown that shape this plan

| What we saw | Lesson we apply |
|---|---|
| Jellyfin's `EncodingHelper.cs` is ~8,000 lines that hand-build FFmpeg command strings for every GPU vendor. | Transcode jobs are **typed data** (source → decode → filters → encode → package). FFmpeg arguments are generated from that data per hardware back-end, with tests per back-end. Never hand-built strings (§5.5). |
| Plex keeps ~60 XML device profiles on the server, many for dead devices. | **Clients report their own capabilities.** The server keeps no per-device profile list (§5.5). |
| Jellyfin and Emby load .NET plugins into the server process. | Plugins run **outside the server's process**: WASM sandbox or separate process (§5.11). |
| Jellyfin 10.11's EF Core move loaded whole tables into memory; migrations were long and sometimes failed. | Schema and queries designed for **100k+ items**; every migration rehearsed on large real libraries before release (§5.2, §5.16). |
| Channels DVR ships one static Go binary with FFmpeg as a separate, swappable file. Plex ships its own musl libc so one Linux build runs everywhere. | **One static binary** per platform; FFmpeg as a **separate, swappable file** with a version check (§5.17). |
| Plex and Jellyfin depend on private FFmpeg forks that lag upstream. | Track **upstream FFmpeg** with a minimal, documented patch set (§5.5). |
| Channels DVR embeds Tailscale for remote access without port forwarding. | Prior art for zero-config remote access; we use iroh because TVs can't run a VPN client (§5.9). |
| Plex Desktop exposes the user's token to Lua scripts. | **Never expose user tokens** to scripts or plugins; they get scoped, revocable tokens (§5.8). |
| Emby Server runs on .NET 6, out of support since November 2024. | Toolchain and dependency upgrades are **routine every release**, not projects. |

The server's user interface is the **admin console** inside the web app (plan 03). This plan specifies its screens and states. The web team builds them.

## 2. Goals and non-goals

### Goals (v1.0)
- Scan, identify and serve movies, TV shows, music, home videos and photos.
- Direct play to every client we build; remux and transcode with hardware acceleration when needed.
- Dolby Vision profile 7 → 8.1 conversion so DV files play on every DV-capable device.
- Multi-user with roles R1–R8 and per-role limits.
- Passkeys, OIDC and TV device-code sign-in.
- Remote access that works behind CGNAT without the owner touching their router.
- Watch-state sync across devices and offline clients.
- Backup, restore and migration to new hardware without losing identity or history.
- Import from Plex, Jellyfin and Emby.
- Install in under 10 minutes on Windows, macOS, Linux, Docker and the two biggest NAS platforms.

### Non-goals (v1.0)
- Live TV and DVR (Phase 7).
- Fetching content from the internet (no Stremio-style add-ons).
- Storing media in our cloud.
- A server UI separate from the web app.
- Clustering one library across many servers (federation between whole servers is Phase 6).

## 3. Journeys and deltas covered

| Journey | Server's role |
|---|---|
| J1 Set up a server | Installer, first-run wizard, folder detection, background scan, remote-access test |
| J2 Fix metadata | Match search, field locks, bulk edit, rescans that respect locks |
| J3 Pair a device | Device-code grant, LAN discovery (mDNS), approval queue |
| J4 Browse and play | Fast home queries, artwork, resume points |
| J5 Enthusiast playback | Capability negotiation, DV conversion, stream-details data |
| J6 Invite a guest | Invite links, guest profiles, limits |
| J7 Offline downloads | Download jobs, storage-aware transcodes, sync replay |
| J9 Audio and subtitles | Track metadata, per-show language memory, subtitle extraction |
| J10 Child profiles | Rating ceilings enforced in every query |
| J12 Why did it buffer | Session timeline, cause detection, fixes |
| J13 Handoff | Remote-control events over WebSocket |
| J16 Move or recover | Backup, restore, recovery kit |

Deltas: D1, D2, D3 (data side), D4, D8, D9, D10, D11, D12, D13, D14, D15, D17, D18.

## 4. Design plan — the admin console

The admin console is the "manage" surface (program plan §6.1, principle 3). It lives in the web app under `/manage` and is also reachable from the desktop and mobile apps as a web view for admins.
It never appears in the "watch" surface for members and guests.

### 4.1 Information architecture

```
Manage
├── Overview            health, active sessions, alerts, quick fixes
├── Libraries           list · add · scan status · per-library settings · metadata locks
├── People
│   ├── Users & profiles   roles, limits, child profiles, PINs
│   ├── Invites            create, pending, accepted, revoke
│   └── Devices            paired devices, approve queue, revoke
├── Playback
│   ├── Sessions (live)    who is watching what, how, and why
│   ├── History            per user / per device, filters
│   └── Transcoding        hardware, quality caps, cache, test
├── Remote access       status, method, speed test, advanced
├── Plugins             installed, catalogue, permissions, logs
├── Server
│   ├── General            name, identity, language, updates
│   ├── Backup & restore   schedule, export, restore, recovery kit
│   ├── Migration          import from Plex / Jellyfin / Emby
│   ├── Security           sign-in methods, OIDC, sessions, audit log
│   └── Diagnostics        logs, support bundle, privacy settings
```

### 4.2 Key screens and states

**First-run setup wizard (J1)** — six steps, each one screen, each skippable except step 2.

| Step | Screen | States to design |
|---|---|---|
| 1 | Welcome | Opened on the server machine; opened from a phone via QR; opened from another PC on the LAN |
| 2 | Name server + create owner | Passkey available; password fallback; optional "link cloud account" (off by default) |
| 3 | Add folders | Folder picker (local browser, NAS path, network share); detected type per folder with confidence; mixed-content warning |
| 4 | Scanning starts | Live counter; first items appear; "you can continue while this runs" |
| 5 | Remote access | Testing… → Works (method shown) → Works via relay (speed note) → Didn't work (one named fix) → Skipped |
| 6 | Next steps | QR/codes to pair a TV, invite links, install links |

Also: **hardware transcoding check** runs silently in step 4 and reports in Overview ("GPU encoding is on — Intel Quick Sync").

**Overview** — health cards with one action each: storage, scan, remote access, hardware encoding, updates, backups, plugin errors. Empty state for new servers points to the wizard's step 6.

**Sessions and the playback timeline (J12)**
- Live list: user, device, title, **mode badge** (Direct play / Direct stream / Converting audio / Transcoding), bandwidth, server load.
- Session detail: a plain-language timeline. Example: "Phone on cellular asked for 4K. → Server transcoded with CPU because GPU encoding is off. → CPU reached 100%. → Buffering."
- **Fix card** with one primary action ("Turn on GPU encoding", "Limit remote quality to 8 Mbps", "Pre-convert this file", "Install this subtitle font").
- States: healthy, degraded, failed, ended. Enthusiast detail panel: container, codecs, DV profile in/out, HDR format, audio path, subtitle path, segment timings.

**Invites (J6)**
- Create: choose libraries → choose limits (quality, streams, downloads, remote/local) → choose expiry → get link + QR + short code.
- Pending / accepted / expired / revoked lists. Re-send. Convert guest to member.

**Devices (J3)**
- Approve queue: "Living Room TV wants to connect · code 4F7K". Approve chooses the profile it lands on.
- Device list with last seen, app version, capabilities summary, revoke.

**Remote access**
- One status line: "Friends can reach this server" with method: Direct (port mapped) · Peer-to-peer · Relay · Off.
- Speed test (upload is what matters). Advanced: manual port, custom domain, reverse-proxy mode, relay opt-out.
- Failure states each have one named fix ("Your internet provider uses CGNAT — peer-to-peer is in use; this is normal").

**Libraries and metadata (J2)**
- Library list with scan progress, item counts, last scan, problems ("12 unmatched").
- Unmatched / low-confidence queue with "Fix match" (search by title, year, TMDB/TVDB/IMDb ID; preview; apply).
- Field locks shown as a lock icon per field. Bulk edit for selections.
- Alternate episode orders (aired, DVD, absolute) per show.

**Backup and restore (J16)**
- Schedule, destination, last result. "Download recovery kit" (printable PDF with server ID and recovery key). Restore wizard with path remapping.

**Migration (D18)**
- Source picker (Plex, Jellyfin, Emby) → connect → preview (users, libraries, history, ratings, collections) → path mapping → import → report.

### 4.3 Design deliverables
Wireframes → high-fidelity per screen above, in desktop web and tablet widths. Phone width for Overview, Sessions, Devices approve, Invites (admins act from phones). Copy deck in plain language; every error has a "what happened" and "what to do" line. Usability test the wizard and the fix cards with 6–8 non-technical admins (P2) per round.

## 5. Engineering plan

### 5.1 Module map (Rust workspace)

| Crate | Responsibility |
|---|---|
| `server-bin` | Process entry, config, service integration (systemd, launchd, Windows service) |
| `api` | axum HTTP routes, OpenAPI 3.1 generation, WebSocket/SSE events, rate limits |
| `auth` | Accounts, profiles, roles, passkeys (WebAuthn), OIDC, device-code grant, tokens, audit log |
| `library` | Folders, items, versions, files, collections, field locks, search index (FTS5) |
| `scanner` | Walk, watch (`notify`), reconcile, fingerprint, probe pool with back-pressure |
| `metadata` | Provider orchestration, matching (filename + hash + NFO + embedded tags), artwork cache, palette extraction (A11) |
| `playback` | Session manager; uses `core-decision` (shared crate) to choose direct/remux/transcode; reasons log |
| `transcode` | FFmpeg process supervisor, hardware detection and self-test, job queue, segment cache with size cap |
| `packager` | HLS fMP4/CMAF playlists, DASH manifest, range-request direct serving |
| `dovi` | Dolby Vision RPU handling, profile 7 → 8.1 conversion |
| `subtitles` | Extract, convert, font collection for ASS, PGS passthrough, burn-in fallback, provider plugins |
| `sync` | Hybrid-logical-clock event log, per-field merge, replay, federation feed |
| `net` | mDNS, UPnP/NAT-PMP/PCP, ACME certificates, iroh endpoint, relay client, reachability tests |
| `plugins` | Extism host, permission manifest, HTTP allow-list, resource limits, out-of-process bridge |
| `jobs` | Durable background job queue (scan, trickplay, intro detection, downloads, backups) with priorities |
| `diagnostics` | Session timelines, cause detectors, support bundle, structured logs |
| `backup` | Snapshot DB + config + keys; restore with path remap |
| `migrate` | Importers for Plex, Jellyfin, Emby |
| `db` | sqlx queries, migrations for SQLite and Postgres, both tested in CI |

Shared with apps through the shared core (plan 02): `core-model` (types), `core-decision` (playback decision and capability model), `core-sync` (merge rules), `core-api` (generated client).

### 5.2 Data model outline

- **Server**: id (stable, survives restore), name, keys, settings.
- **User** → **Profile** (one user may have several, child profiles under a member) → **Role** grants and **Limits** (quality, streams, downloads, remote, rating ceiling, time windows).
- **Device**: id, owner profile, platform, app version, capability snapshot, tokens.
- **Library** → **Folder** paths → **Item** (movie, show, season, episode, album, track, photo, video) → **Version** (an edition or quality) → **MediaFile** (path, fingerprint, size, container) → **Stream** (video/audio/subtitle tracks with codec, HDR/DV profile, language, flags).
- **Metadata**: per field value + source + lock flag; **Artwork** with palette; **Person**, **Credit**, **Collection**, **Tag**.
- **Playstate events** (sync log) and a materialized **Playstate** view per profile/item.
- **Session** (playback) with a **SessionEvent** timeline.
- **Invite**, **Job**, **PluginInstall**, **AuditEvent**.

Rule: every list endpoint filters, sorts and pages in SQL. No endpoint loads a whole library into memory.
The schema is designed and benchmarked for **100k+ items**. Every migration is rehearsed on large real-world library copies before release, is resumable, and backs up the database first.

### 5.3 API surface outline (REST + OpenAPI 3.1; events over WebSocket)

| Area | Examples |
|---|---|
| Discovery | `GET /.well-known/server` (identity, version, auth methods) |
| Auth | passkey register/login, OIDC callback, device-code start/poll/approve, token refresh, sessions list/revoke |
| Profiles | list, switch (PIN), create child, limits |
| Browse | home rails, library listing with filters, item detail, seasons/episodes, people, collections, search |
| Playback | `POST /playback/sessions` with device capabilities → decision + URLs; progress; stop; session timeline |
| Streams | direct file (range), HLS/DASH manifests and segments, subtitles, trickplay sprites |
| Sync | push events, pull since cursor |
| Downloads | create job with rules, status, cancel |
| Admin | libraries, scans, users, invites, devices, transcoding, remote access, plugins, backup, migration, diagnostics |
| Events (WS) | library changes, session updates, remote control (play/pause/seek/handoff), job progress |

Clients in Rust, TypeScript, Swift and Kotlin are generated from the spec in CI. Breaking changes need a version bump; the server supports the current and previous API versions.

### 5.4 Scanning and metadata
- File events plus scheduled reconciliation (network shares often send no events).
- Fingerprint = size + hash of first and last 4 MB, to detect moves and renames without rescanning metadata.
- Probe workers are bounded; scans yield to active playback.
- Matching order: locked fields → NFO → embedded tags → hash/ID lookup → filename parsing → provider search. Each match stores a confidence; low confidence goes to the "needs review" queue.
- Providers are plugins (TMDB, TheTVDB, MusicBrainz, Cover Art Archive, fanart.tv, OpenSubtitles). Users can bring their own API keys (licensing posture, tech-stack §7.5).
- Artwork palette (Material Color Utilities port) computed once per image at ingest, stored, and served with item metadata so every client (including Roku later) gets the same colours (A11; spec from design-system ticket DS-052).

### 5.5 Playback decision, remux and transcode
- Client posts its capability report (generated by the shared core on the device from real platform probes). The shared `core-decision` crate picks the mode and records reasons. **The server keeps no per-device profile list** (contrast: Plex's ~60 XML profiles).
- Order: direct play → direct stream (remux to fMP4 HLS) → audio-only transcode → video transcode.
- **Transcode jobs are typed data**: a pipeline description (source, decode, filters, encode, package) built by the decision crate. A per-back-end generator (VAAPI, QSV, NVENC, AMF, VideoToolbox, RKMPP, software) turns it into FFmpeg arguments. Each generator has its own golden tests. No code concatenates FFmpeg command strings by hand.
- FFmpeg runs as a supervised child process. We track **upstream FFmpeg** with a minimal, documented patch set (LGPL by default; a GPL build is optional on the server only, subject to counsel).
- Hardware detection and a 5-second self-test per encoder at startup and on driver change. Results feed Overview and fixes.
- HDR → SDR tone mapping on GPU when the client can't show HDR.
- Trickplay sprites, chapter images and intro/credits detection run as low-priority jobs.
- PGS and ASS are sent to clients that can render them; burn-in is the last resort and is always logged as a reason.

### 5.6 Dolby Vision profile 7 → 8.1
- During remux, rewrite the RPU (DV metadata) from profile 7 to 8.1 and drop the enhancement layer, so P8-only devices (most Android TV, Fire TV, LG, Apple TV) play it in DV.
- Phase 0 decision: reuse an existing open-source tool under a compatible licence, or write our own (tech-stack open question 4).
- Optional pre-conversion job for whole libraries, with original files untouched.

### 5.7 Packaging
HLS with fMP4/CMAF segments as the main format; DASH manifest from the same segments; direct range serving for direct play. Segments are produced on demand with a capped disk cache.

### 5.8 Auth and permissions
Passkeys with password fallback; OIDC; device-code grant for TVs; short-lived access tokens plus refresh tokens; per-device revocation; profile PINs.
**Scoped tokens** for automation (R8), plugins and any client-side scripting: least privilege, revocable, never the user's own token (Plex Desktop's Lua-script token exposure is the counter-example). Role and limit checks live in one policy module that every query passes through (child ratings enforced in SQL, J10).

### 5.9 Remote access (layered, A6)
1. LAN: mDNS advertisement and direct HTTPS with a local certificate.
2. Port mapping (UPnP / NAT-PMP / PCP) + our DNS name (`<server-id>.<ourdomain>`) + Let's Encrypt certificate via our DNS-01 helper (cloud plan).
3. iroh QUIC hole punching for native apps; relay fallback (our at-cost relays or self-hosted relay).
4. Expert mode: reverse proxy, custom domain.
Prior art: Channels DVR embeds Tailscale so remote viewing needs no port forwarding. We follow the same "no router setup" goal with iroh, because a VPN-mesh client can't run on most TVs.
Continuous reachability checks feed the Remote access screen. Bandwidth caps per guest.

### 5.10 Sync log
HLC events with per-field rules (tech-stack §4.12). Clients push and pull by cursor. The same feed powers federation and optional cloud backup of watch state (encrypted, opt-in).

### 5.11 Plugins
Plugins never load into the server's own process: they run in a WASM sandbox or as a separate process.
Extism/Wasmtime host with a permission manifest (network hosts, storage quota, API scopes), memory and time limits. Types: metadata, scanner/parser, subtitles, notifications, auth. Heavy plugins run out-of-process against the public API. Signed plugins in the catalogue; unsigned need an explicit admin opt-in.

### 5.12 Backup, restore, recovery (J16)
Scheduled snapshot (DB, config, keys, optional artwork cache) to a local path or network share. Restore keeps the server ID so clients reconnect automatically. Path remapping on restore. Recovery kit: printable server ID + recovery key; losing a cloud account never locks out the owner.

### 5.13 Migration importers (D18)
Read-only importers for Plex (database file + API), Jellyfin (API + DB), Emby (API). Import users, libraries (path mapping), watch history, ratings, collections, playlists. Dry-run preview and a report of what could not be mapped.

### 5.14 Security
Threat model in Phase 0 (remote access, invites, plugins, tokens). TLS everywhere off-LAN. Rate limiting and lockout on auth. Audit log for admin actions. Dependency and licence scanning in CI. Third-party penetration test before 1.0. No telemetry unless opted in (A12).

### 5.15 Performance budgets (reference hardware: Intel N100 mini-PC, 16 GB, SSD for DB)

| Measure | Budget |
|---|---|
| Home rails API (warm) | p95 < 120 ms on 50k items |
| Library page (100 items, sorted, filtered) | p95 < 80 ms |
| Search first results | p95 < 150 ms |
| Play-start decision + first segment (remux) | < 1.0 s |
| Initial scan | 50k files probed < 30 min; first items visible < 30 s |
| Idle memory | < 250 MB |
| Concurrent streams on N100 | 3 × 4K→1080p HW transcodes without buffering |

### 5.16 Testing
Unit tests per crate; SQLite and Postgres in CI; database performance tests at 100k+ items and migration rehearsals on large library copies; golden tests for decision logic against the QA reference media library; FFmpeg pipeline tests per hardware vendor on self-hosted runners; sync property tests (random offline/online orders must converge); load tests for the budgets above; importer tests against fixture databases; fuzzing for parsers (filenames, NFO, subtitles, manifests).

### 5.17 Distribution
**One static server binary per platform** (Linux built against musl so one build runs on every distro and NAS), with **FFmpeg shipped as a separate, swappable file** that the server version-checks at startup (Channels DVR model). Toolchain and dependency upgrades happen every release.
Docker image (amd64, arm64) with hardware-acceleration docs per vendor; Windows installer (service + tray app); macOS package (launchd + menu-bar app); Linux deb/rpm + tarball; Synology and Unraid packages first, then QNAP/TrueNAS. Auto-update channel (stable/beta) the owner controls.
**Signing is deferred but prepared:** build pipeline has signing steps stubbed with placeholders for Windows Authenticode, Apple notarization and package-repo GPG keys.

## 6. Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Rust feature velocity slower than .NET/Go | Late features | Strong shared crates; hire one senior Rust media engineer early |
| Hardware transcoding fragility across drivers | Broken playback after updates (top complaint today) | Self-test at startup and on driver change; pinned FFmpeg build; vendor CI runners |
| DV P7 conversion legal/technical uncertainty | Lost DV on many devices | Phase 0 spike + counsel review; fallback to HDR10 base layer |
| Relay bandwidth cost | Cloud cost growth | Peer-to-peer first; caps; self-hosted relays; at-cost pricing |
| Metadata licence terms (TMDB/TVDB) | Blocks paid launch | Bring-your-own-key; negotiate before paid launch |
| Importers break with competitor updates | Bad first impression | Versioned importers, fixture tests, clear "couldn't import" report |
| SQLite limits for huge libraries | Slow queries | Postgres option; budgets in CI |

## 7. Milestones by phase

| Phase | Server milestones |
|---|---|
| 0 | Spike: scan 50k items into SQLite and remux to fMP4 HLS. Spike: DV P7→8.1. Threat model. API style guide. Decide FFmpeg build and DV tool licensing. |
| 1 | MVP: scan, metadata (TMDB BYO key), direct play, remux, HW transcode (Intel, NVIDIA), auth (passkeys, device code), sessions, admin console core screens, remote access v1 (port map + DNS + TLS), sync log v1, Docker + Windows + macOS + Linux packages. |
| 2 | TV support: capability profiles for Apple TV and Android TV, DV conversion in production, trickplay, intro/credit detection, subtitles pipeline, iroh peer-to-peer, device approve flow. |
| 3 | Mobile: download jobs with rules, storage-aware transcodes, offline sync hardening, push notifications via cloud (optional). |
| 4 | Desktop: nothing server-specific beyond capability profiles; AMD + Apple + Rockchip hardware paths; Postgres option GA. |
| 5 | v1.0: migration importers, backup/restore GA, plugins v1 (metadata, subtitles), security audit, NAS packages, performance sign-off. |
| 6 | Federation between servers, plugin catalogue, music power features, watch-together coordinator, alternate episode orders, collection rules. |
| 7 | Live TV/DVR back end (tuners, guide data, recordings), out-of-process DVR plugin model. |
