# Backlog — Server (`SRV`)

_Plan: [plans/01-server.md](../plans/01-server.md). Format: [program plan §8](../plans/00-program-plan.md#8-backlog-structure)._
_Priority: P0 must for its phase · P1 should · P2 could · P3 later. Size: S ≤ 3 days · M ≤ 2 weeks · L ≤ 4 weeks · XL = placeholder, split before work._

### SRV-E01 — Phase 0 spikes and decisions
Goal: prove the risky server paths and settle the choices that are hard to undo.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-001 | Spike: scan 50k files into SQLite with bounded probe pool | spike | P0 | 0 | M | — | D13 | 50k-file fixture scanned < 30 min on N100; home query p95 < 120 ms; written pass/fail report. |
| SRV-002 | Spike: remux MKV (HEVC, DV 8.1, TrueHD) to fMP4 HLS | spike | P0 | 0 | M | — | D1, J5 | Apple TV and Android TV play the output with correct HDR flag; report lists failures. |
| SRV-003 | Spike: Dolby Vision profile 7 → 8.1 conversion | spike | P0 | 0 | M | SRV-002 | D2 | Five P7 FEL/MEL samples play as DV on a P8-only device; licence of any reused tool recorded. |
| SRV-004 | Decide FFmpeg build (LGPL default, optional GPL on server) | decision | P0 | 0 | S | — | A8 | ADR merged with counsel's view noted or explicitly pending. |
| SRV-005 | Decide DV conversion tool: reuse vs write | decision | P0 | 0 | S | SRV-003 | D2 | ADR merged naming tool, licence and owner. |
| SRV-006 | Write server threat model | docs | P0 | 0 | M | — | D11, D17 | Threat model covers remote access, invites, plugins, tokens; reviewed by two engineers. |
| SRV-007 | Write API style guide (naming, paging, errors, versioning) | docs | P0 | 0 | S | — | A3 | Guide merged; linted in CI against the OpenAPI spec. |
| SRV-008 | Spike: iroh hole punching from server to iOS and Android hello-world | spike | P0 | 0 | M | — | D11, A6 | Connection succeeds across two consumer NATs and one CGNAT; relay fallback observed. |

### SRV-E02 — Foundations
Goal: a Rust workspace, database and CI that every other epic builds on.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-010 | Create Rust workspace with crate layout from plan §5.1 | infra | P0 | 1 | S | — | — | Workspace builds on Linux, macOS, Windows in CI. Met on 2026-11-07: the workspace builds and passes its tests on Linux, macOS and Windows in GitHub CI (`Build and test`, server CI run 42423462168). |
| SRV-011 | Set up CI: build, test, lint, licence scan, SBOM | infra | P0 | 1 | M | SRV-010 | — | PR checks run in < 15 min; licence scanner blocks GPL in app-shared crates. Met on 2026-11-07: CI builds, tests, runs format and clippy, `cargo deny` for licences and advisories, and makes an SBOM. The whole of server CI run 42423462168 took 4 min 42 s, under the 15-minute limit. `core/deny.toml` allows no GPL, AGPL or LGPL, and core CI's `format and licences` job checks it. |
| SRV-012 | Database layer with sqlx; SQLite and Postgres migrations | infra | P0 | 1 | M | SRV-010 | — | Same migration set passes on SQLite and Postgres in CI. Met on 2026-11-07: `crates/db/tests/both_databases.rs` runs the same migrations and queries on SQLite on this Mac and on Postgres 18 in CI (`Migrations and queries on Postgres`, server CI run 42423462168). |
| SRV-013 | Config system (file + env + admin API) with validation | feature | P0 | 1 | S | SRV-010 | — | Invalid config gives a plain-language error naming the setting. Met on 2026-11-07: file, environment and admin API layers in `crates/config`. `invalid_config_changes_name_the_setting_in_plain_language_and_change_nothing` (API) and `invalid_config_stops_startup_with_a_plain_message_naming_the_setting` (real binary) pass on this Mac. |
| SRV-014 | Structured logging with privacy filter | infra | P0 | 1 | S | SRV-010 | D17 | Logs never contain tokens or passwords (tested). Met on 2026-11-07: `crates/diagnostics` filters every log field. `tokens_and_passwords_never_reach_the_output` and the real-binary test `media_paths_and_tokens_never_reach_the_real_logs` pass on this Mac. |
| SRV-015 | Durable background job queue with priorities | feature | P0 | 1 | M | SRV-012 | — | Jobs survive restart; playback-related jobs pre-empt scans. Met on 2026-11-07: `crates/jobs`. `jobs_survive_a_real_process_crash` kills a child process in the middle of a job and recovers it, and `a_job_left_running_by_a_killed_server_finishes_after_restart` does the same with the real binary. `playback_job_pre_empts_a_running_scan_which_resumes_after` and the scanner's `a_queued_scan_gives_way_to_a_playback_job_and_then_completes` show pre-emption. All pass on this Mac. |
| SRV-016 | Service integration: systemd, launchd, Windows service | infra | P0 | 1 | M | SRV-010 | J1 | Server starts on boot on all three OSes. Not started: `mp-server` only runs in the foreground (`crates/server-bin/src/main.rs`). |

### SRV-E03 — API and real-time events
Goal: one documented API that generates every client.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-020 | axum API skeleton with OpenAPI 3.1 generation | infra | P0 | 1 | M | SRV-010, SRV-007 | A3 | Spec published at a stable URL and validated in CI. Met on 2026-11-07: utoipa builds the OpenAPI 3.1 document, served at `/api/v1/openapi.json` with no sign-in (`the_openapi_document_is_served_at_a_stable_public_url`). `tests/spec.rs` checks it against the style guide, and CI's `Validate the OpenAPI document` job passed (server CI run 42423462168). |
| SRV-021 | Generate Rust, TypeScript, Swift, Kotlin clients in CI | infra | P0 | 1 | M | SRV-020 | A3 | Clients build and pass a smoke test against a test server. Not started: no clients are generated in CI yet. The Rust and TypeScript clients are lane C and D work ([CORE-020](core.md), [WEB-010](web.md)). |
| SRV-022 | WebSocket event channel (library, sessions, jobs) | feature | P0 | 1 | M | SRV-020 | J13 | Clients receive library change within 1 s of scan commit. Not started: there is no WebSocket route. Job progress is polled (`routes/jobs.rs`). |
| SRV-023 | Remote-control events (play, pause, seek, handoff) | feature | P1 | 2 | M | SRV-022 | J13 | Phone pauses TV within 300 ms on LAN. Not started. |
| SRV-024 | Server discovery endpoint `/.well-known/server` | feature | P0 | 1 | S | SRV-020 | J3 | Returns identity, version and auth methods without auth. Met on 2026-11-07: `GET /.well-known/server` gives the ID, name, major.minor version, API versions and sign-in methods with no token. `discovery_needs_no_auth_and_gives_identity_version_and_auth_methods` and the real-binary `discovery_and_openapi_respond_without_a_token_and_admin_routes_do_not` pass on this Mac. |
| SRV-025 | API versioning: support current and previous | infra | P1 | 2 | S | SRV-020 | — | Contract tests pass for N and N-1 client versions. Not started: only `v1` exists, so there is no previous version to test. |
| SRV-026 | Rate limiting and request size limits | infra | P0 | 1 | S | SRV-020 | — | Abusive clients get 429; normal use unaffected under load test. Partly met: one 1 MiB body limit covers every route (`oversize_bodies_are_refused`), and password sign-in and device codes answer 429 with lockouts. There's no general per-client rate limit, no per-route size limit, and no load test. |

### SRV-E04 — Auth, users and permissions
Goal: secure sign-in that is easy on TVs, with roles R1–R8.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-030 | Users, profiles and roles R1–R8 data model | feature | P0 | 1 | M | SRV-012 | — | All eight roles creatable; permission matrix unit-tested. Met on 2026-11-07: `all_eight_roles_can_be_created` and the `permission_matrix` unit test in `crates/auth/src/policy.rs` pass on this Mac. |
| SRV-031 | Passkey (WebAuthn) registration and sign-in | feature | P0 | 1 | M | SRV-030 | A7 | Sign-in works in Safari, Chrome, Firefox with platform passkeys. Not started: sign-in is password or device code only. |
| SRV-032 | Password fallback with lockout and rate limits (per account and address, TOK-10) | feature | P0 | 1 | S | SRV-030 | A7 | 10 failed attempts lock for 15 min; owner notified. Partly met: `ten_failures_lock_for_15_minutes_and_the_right_password_is_refused_during_the_lock` and the per-address tests pass on this Mac. The owner isn't notified: the lockout is written to the audit log once (`a_lockout_is_reported_once_in_the_audit_log`), because no push or email exists yet. |
| SRV-033 | Device authorization grant (TV code + QR) | feature | P0 | 1 | M | SRV-030 | J3, A7 | TV paired in < 60 s by approving on phone. Partly met: the RFC 8628 flow works end to end in tests (`the_device_code_flow_follows_rfc_8628`). A QR code is the verification URL with the code filled in, and no client draws one yet. Not run: a real TV and phone, so the 60 seconds isn't measured. |
| SRV-034 | OIDC sign-in (Authelia, Authentik, Keycloak, Google, Microsoft) | feature | P1 | 2 | M | SRV-030 | A7 | Tested against Authentik and Keycloak in CI. Not started. |
| SRV-035 | Tokens: short-lived access, refresh, per-device revoke | feature | P0 | 1 | M | SRV-030 | — | Revoked device fails next request within 60 s. Met on 2026-11-07: short-lived access tokens, one-use refresh tokens and revoking one device. `a_revoked_device_fails_its_very_next_request` passes on this Mac, well inside 60 s. |
| SRV-036 | Policy module: limits enforced in every query | feature | P0 | 1 | L | SRV-030 | J10 | Child profile cannot reach above-ceiling items via any endpoint (test suite). Partly met: library access is filtered in SQL for every route that reads files, and `no_refused_caller_reaches_any_signed_in_route` and `each_role_reaches_only_what_the_matrix_allows` pass on this Mac. Items have no ratings yet, so rating ceilings can't be checked ([SRV-291](server.md)). |
| SRV-037 | Profile PINs and child profiles with time windows | feature | P1 | 2 | M | SRV-036 | J10 | Child profile blocked outside its time window; PIN needed to exit. Not started: no PINs or time windows. |
| SRV-038 | Audit log for admin actions | feature | P1 | 2 | S | SRV-030 | — | Every admin change recorded with who, when, what. Partly met: sign-in, device, user and profile changes are recorded with who, when and what (`routes/audit.rs`). Config changes, new libraries and scan requests aren't recorded yet. |
| SRV-221 | Scoped tokens for automation, plugins and scripts | feature | P0 | 1 | M | SRV-035 | — | Scripts and plugins get least-privilege revocable tokens; user tokens are never exposed to them (test). |
| SRV-039 | LAN device discovery via mDNS and approval queue | feature | P0 | 1 | M | SRV-033 | J3 | TV on LAN appears in admin "approve" queue without typing an address. Not started: `crates/net` is empty. |

### SRV-E05 — Library and scanner
Goal: fast scans that never block the UI and survive moves and network shares.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-040 | Library and folder model with content-type detection | feature | P0 | 1 | M | SRV-012 | J1, D13 | Detects movies/shows/music/photos per folder with ≥ 90% accuracy on fixture set. Met on 2026-11-07: `accuracy_is_at_least_90_percent_overall_and_per_type` passes on the fixture set in `crates/library/tests/fixtures/detection.toml`, on this Mac. |
| SRV-041 | Walker + probe pool with back-pressure | feature | P0 | 1 | M | SRV-040, SRV-015 | D13 | Scan never raises playback start time by more than 10%. Partly met: the walk queue and probe pool are bounded (`back_pressure_bounds_the_walk_and_the_probe_pool`), and a scan drops to one probe at a time while playback runs (`active_playback_narrows_the_scan_to_one_probe_at_a_time_but_it_still_finishes`). Nothing in the server calls `PlaybackGate::session_started` yet, so real playback doesn't slow a scan. Not run: playback start time measured during a scan, so the 10% limit isn't shown. |
| SRV-042 | File watching with `notify` and periodic reconcile | feature | P0 | 1 | M | SRV-041 | — | New file on local disk visible < 10 s; on SMB within one reconcile cycle. Not started: no file watching. Changes show up on the next scan. |
| SRV-043 | Fingerprints to detect moves and renames | feature | P0 | 1 | S | SRV-041 | D14 | Renamed file keeps metadata and watch history. Partly met. Built on 2026-11-07 on this Mac: a scan fingerprints each file, a SHA-256 of its size and its first and last 64 KiB (`crates/scanner/src/fingerprint.rs`, migration `0004_file_fingerprints.sql`). A file at a new path takes over a stored file's row when the fingerprint and size match, the stored file is in the same library, and its old path is gone. It keeps its ID, probe results and streams, with no new probe. A copy, whose old path is still there, gets a row of its own, and so does a changed file. A folder that can't be reached hands nothing over. Files scanned before this get a fingerprint on their next scan. Tests: 7 scans in `crates/scanner/tests/scan.rs`, 5 in `fingerprint.rs`, and the move queries in `both_databases.rs` (SQLite on this Mac, Postgres only in CI). **Left:** items, metadata and watch history don't exist yet, and watch history is keyed by `item_id`. So only the file's own ID and probe are shown to survive. A move to another library counts as a new file. A rename that only changes capitals, on a disk that ignores case (macOS, Windows), still looks like a copy, because the old name still opens. Not run: an SMB or NFS share, or a real film. |
| SRV-044 | Items appear live during first scan | feature | P0 | 1 | S | SRV-041, SRV-022 | J1 | First items visible in web app < 30 s after adding a folder. Not started: there are no items and no event channel yet. |
| SRV-045 | Versions and editions (multiple files per item) | feature | P1 | 2 | M | SRV-040 | J5 | 4K and 1080p versions show as one item with a version picker. Not started: there is one row per file and no items. |
| SRV-046 | Full-text search index (FTS5 / Postgres FTS) | feature | P0 | 1 | M | SRV-040 | J14 | Typo-tolerant search p95 < 150 ms on 50k items. Not started. |
| SRV-047 | Home rails queries (continue, next up, recently added) | feature | P0 | 1 | M | SRV-040 | J4 | Home rails p95 < 120 ms on 50k items. Not started: the sync log stores watch state, but there are no rails queries. |
| SRV-048 | Linux inotify limit check and fix guidance | feature | P1 | 1 | S | SRV-042 | D13 | Overview shows a fix card when the limit is too low. Not started. |

### SRV-E06 — Metadata
Goal: accurate matches, editable fields that survive rescans, and licensing-safe providers.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-050 | Matching pipeline (locks → NFO → tags → IDs → filename → search) | feature | P0 | 1 | L | SRV-040 | D14 | ≥ 97% correct auto-match on the QA fixture library. Not started: `crates/metadata` is empty. |
| SRV-051 | TMDB provider (bring-your-own key) | feature | P0 | 1 | M | SRV-050 | D14 | Movies and shows enriched; attribution shown in clients. Not started. |
| SRV-052 | TheTVDB provider and alternate episode orders | feature | P1 | 2 | M | SRV-050 | D14, J2 | Absolute/DVD/aired orders selectable per show. Not started. |
| SRV-053 | MusicBrainz + Cover Art Archive provider | feature | P1 | 2 | M | SRV-050 | J8 | Albums matched by tags and release ID; rate limit respected. Not started. |
| SRV-054 | Field locks that survive rescans | feature | P0 | 1 | S | SRV-050 | J2 | Locked field unchanged after forced full rescan (test). Not started. |
| SRV-055 | "Fix match" search, preview and apply API | feature | P0 | 1 | M | SRV-050 | J2 | Mismatch fixed in 3 actions in the admin console. Not started. |
| SRV-056 | Bulk metadata edit API | feature | P1 | 2 | M | SRV-054 | J2 | Edit 200 items' genre in one request < 2 s. Not started. |
| SRV-057 | Artwork cache with resizing | feature | P0 | 1 | M | SRV-050 | J4 | Resized variants served with caching headers; cache size capped. Not started. |
| SRV-058 | Low-confidence "needs review" queue | feature | P1 | 1 | S | SRV-050 | J2 | Matches below threshold appear in the queue with suggestions. Not started. |
| SRV-059 | Decide commercial metadata licences (TMDB, TVDB) | decision | P0 | 0 | S | — | D14 | ADR records terms, costs and launch gating. |
| SRV-216 | Compute artwork colour palettes at ingest; serve with metadata | feature | P0 | 1 | M | SRV-057, DS-052 | A11 | Every artwork has a stored palette (Material Color Utilities port) returned in item metadata; same values on all clients. |

### SRV-E07 — Playback decision and sessions
Goal: pick the best path for every device and record why.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-218 | Capability-report contract: clients report, server keeps no device profiles | feature | P0 | 1 | M | SRV-020 | D1, J5 | Decision uses only the client's report; no per-device profile files exist in the codebase (CI check). Built on 2026-11-07, committed in `6ab4b7d`: `POST /api/v1/playback/sessions` takes the report as `core_capabilities::DeviceCaps`, and refuses a malformed one with a problem document that echoes nothing. The route, the role's limits and the abilities are the server's, and a client sending them changes nothing. A test gives two reports that differ only in make, model and surface, and gets the same plan. The CI check is `server/scripts/check-capability-contract.py`, in the `lint` job: no file named like a device profile, and no `server/` code outside tests reading a report's model or surface. Left: it only runs on changes under `server/`, and core's own `Provenance::ModelTable` and model tables (CORE-108) are on the device and aren't checked. |
| SRV-060 | Playback session API using shared `core-decision` | feature | P0 | 1 | M | SRV-020, SRV-218 | D1, J5, A2 | Returns mode, URLs and reasons for each capability profile in golden tests. From SRV-273: start the session through `Playback::manager` and give it its owner with `Playback::register_session`, because until then nobody can reach it. The URLs to return are `/media/sessions/{id}/master.m3u8` or `stream.mkv`, and they take the bearer token. A running session only rechecks that the device is signed in and the account enabled, so library access and rating ceilings have to be checked when it starts. A session with no requests for 10 minutes stops (`SESSION_IDLE_LIMIT`, a working number), including a paused film, and its URLs then answer 404. So a player back from a long pause needs a new session at its position, and this API has to make that easy. Built on 2026-11-07 on this Mac, committed in `6ab4b7d`, GitHub CI passed on all platforms (run 42409632994): `server/crates/api/src/routes/playback.rs`, with 60 answers in `server/crates/api/tests/golden/playback_sessions.json` checked through the HTTP route. A plan the server can't run is ruled out and decided again, in a bound of 16 (`plan_search.rs`). Since 2026-11-07 a plain remux into HLS is built ([SRV-074](server.md), [SRV-079](server.md)). It covers H.264 and HEVC with no Dolby Vision, so a film that only needs a new container keeps its own picture. That moved 12 golden answers from a conversion to a remux, and 5 of those went from SDR back to HDR10 on the OpenH264-only server. Since 2026-11-07 plain Matroska is built too ([SRV-283](server.md)), so TrueHD in a file the device can't read stays untouched, and no golden answer moved for it. Other codecs, MPEG-TS, and Dolby Vision copied into HLS without a rewrite still aren't built. Core's `FailedRoute::Repackage` also rules out re-encoding into that container. So those films are still re-encoded, with `ROUTE.NOT_BUILT` and `ROUTE.CONVERTED_INSTEAD` in their reasons, and so is a plain remux that fails at start. Subtitles only reach a device when the original file plays, until [SRV-100](server.md). Starting again on a device stops its old session. Limits: `Limits.max_streams` per profile, and `MAX_FFMPEG_SESSIONS` (4, a working number) across the server. `role_max_height` is always empty, because `Limits` has no height ([SRV-063](server.md)). Not run: any real player or a real network. `201` means the session was set up: a FFmpeg that dies later shows up on the media routes, and the client POSTs again with the route in `excluded_routes`. Rating ceilings aren't checked, because items have no ratings yet: a child profile reaches only libraries granted by name, and everything in them ([SRV-291](server.md)). |
| SRV-061 | Reasons log per session (machine + plain-language) | feature | P0 | 1 | S | SRV-060 | D4, J12 | Every downgrade has a stored reason code and message. From SRV-060: reasons go to the client in each answer, with a code and fallback words, and aren't stored yet. The server adds `ROUTE.NOT_BUILT` and `ROUTE.CONVERTED_INSTEAD` of its own, which core's list doesn't have and this ticket should store too. |
| SRV-062 | Progress reporting and resume points | feature | P0 | 1 | S | SRV-060, SRV-090 | J4, D8 | Resume within 2 s of the stop position on another device. |
| SRV-063 | Quality limits per role/remote (bandwidth caps) | feature | P0 | 1 | M | SRV-036, SRV-060 | J6 | Guest capped at set bitrate; reason shown when capped. From SRV-060: the route is `Lan` for everyone, because the server only binds to this computer, and `role_cap_kbps` comes from the caller's limits. `role_max_height` is always empty, because `Limits` has no height. Both are in `routes/playback.rs`. |
| SRV-064 | Per-show, per-profile audio/subtitle language memory | feature | P0 | 2 | S | SRV-060 | J9, D7 | Next episode starts with last chosen tracks. |
| SRV-065 | Up next and skip markers in session data | feature | P0 | 2 | S | SRV-060, SRV-111 | J4 | Clients receive intro/credits markers and next item. |

### SRV-E08 — Transcode, remux and packaging
Goal: reliable hardware paths with HLS fMP4/CMAF output.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-217 | Typed transcode pipeline model + per-back-end argument generators | feature | P0 | 1 | L | SRV-004 | D1 | Pipelines are typed data; each back-end generator has golden tests; no hand-built FFmpeg command strings (lint). |
| SRV-070 | FFmpeg process supervisor (start, watch, kill, restart) | feature | P0 | 1 | M | SRV-004 | — | Crashed FFmpeg restarts and the session resumes within 3 s. |
| SRV-071 | Hardware detection and per-encoder self-test | feature | P0 | 1 | M | SRV-070 | D13 | Overview shows working encoders; broken driver flagged with fix. |
| SRV-072 | Intel QSV/VAAPI and NVIDIA NVENC paths | feature | P0 | 1 | L | SRV-071, SRV-217 | D1 | 3 concurrent 4K→1080p transcodes on N100 without buffering. |
| SRV-073 | AMD (AMF, VAAPI), Apple VideoToolbox, Rockchip paths | feature | P1 | 4 | L | SRV-071, SRV-217 | D1 | Each path passes the transcode test suite on reference hardware. |
| SRV-074 | HLS fMP4/CMAF packager with on-demand segments | feature | P0 | 1 | L | SRV-070 | D1 | Apple, Android, browsers play output; seek < 1 s on LAN. Remuxes must avoid FFmpeg 9.0.2's HLS writer, which shifts the first frame of each segment when a stream has B-frames (found in SRV-249): cut segments ourselves, as `fmp4.rs` does. Built on 2026-11-07 on this Mac, committed with SRV-079: a plain remux into HLS, with segments made on demand. It's the Dolby Vision session with no rewriter (`RemuxSession` in `server/crates/transcode/src/dv_session.rs`, and `plain_remux.rs`). One FFmpeg writes fragmented MP4, our own cutter makes the segments, the whole playlist is listed up front from a keyframe index, and a seek is a new run that starts a little early. It takes H.264 and HEVC, from Matroska and MP4. The index comes from the Matroska reader for HEVC in Matroska, and from FFprobe's packet list for everything else (`load_remux_index` in `dv_index.rs`). Either way it's cached. Some MP4s have keyframes with different decode offsets, and FFmpeg's own MP4 from Matroska is one. For those, each run's decode times are moved onto one clock, so a segment is the same bytes whichever run made it. The self-test runs a remux from Matroska and from MP4 before the server reports `remux: true`. Tested on synthetic clips in `tests/plain_remux.rs` and `tests/playback_ffmpeg.rs`. Every picture packet comes out with the source's bytes and show time, for B-frame H.264 and HEVC. A seek gives the same bytes with AC-3 or E-AC-3 copied, and AAC within 1 ms. HDR10 and HLG tags survive, and so does HDR10 metadata. A file that opens on RASL frames keeps them, but FFmpeg guesses their times. Still not built, so these are still converted with `ROUTE.NOT_BUILT`: Dolby Vision copied into HLS without a rewrite, codecs other than H.264 and HEVC, and MPEG-TS output. A plain copy into streamed Matroska is [SRV-283](server.md), which does copy Dolby Vision as it is. Not run: any real player or device, a real film, a real network, DASH, or the changed CI job on GitHub. Seek time on a LAN isn't measured. The FFprobe index reads the whole file once, which can take minutes on a slow disk. |
| SRV-075 | DASH manifest from the same segments | feature | P2 | 5 | S | SRV-074 | — | DASH clients play the same segment set. |
| SRV-076 | Direct play with HTTP range requests | feature | P0 | 1 | S | SRV-020 | D1 | Seek anywhere in a 60 GB file < 500 ms on LAN. Route built on 2026-11-07, committed in `6ab4b7d`: `GET /media/files/{file_id}`, with one range at a time, 206, 416, `HEAD`, `If-Range` and `no-store`, read as it goes with nothing held in memory. Several ranges get 416, because a whole film nobody wanted is the other correct answer. A file that isn't what the last scan found is 409, and one that changes partway is cut. Signing out cuts it, as `stream.mkv` does. Since 2026-11-07 direct play reads it at `/media/sessions/{session_id}/file`, and `/media/files/{file_id}` is the download ([SRV-290](server.md)). Measured: 1 MiB at ten offsets of a sparse (mostly empty) 60 GiB file over loopback on this Mac, slowest 2 ms. **The acceptance stays open:** that was no real film, disk or network. See also [SRV-290](server.md). |
| SRV-077 | GPU HDR → SDR tone mapping | feature | P0 | 2 | M | SRV-072 | D2 | SDR output matches the reference named in SRV-266 within a stated tolerance. |
| SRV-078 | Segment cache with size cap and cleanup | feature | P0 | 1 | S | SRV-074 | — | Cache never exceeds configured size. SRV-081 added a limit for one Dolby Vision session only (8 GiB); this ticket covers all sessions together. |
| SRV-079 | Audio-only transcode path (to AAC/E-AC-3) | feature | P0 | 1 | S | SRV-070 | D3 | Video stays direct while audio is converted; reason logged. Built on 2026-11-07 on this Mac, committed with SRV-074, inside SRV-074's plain remux. The sound is converted to AAC or E-AC-3, as the plan's `AudioAction` says, and the picture is copied. Tested on synthetic clips, from `POST /api/v1/playback/sessions` through to the segments: the picture packets match the source's bytes, and the sound comes out in the new codec. Reasons are the engine's own. They go to the client in each answer and aren't stored yet ([SRV-061](server.md)). Converted sound depends on where its run began. So where a player crosses from one run's segment to another's, the sound can overlap or gap by less than one sound frame, as on the Dolby Vision route. Not run: any real player or device, or a real film. |

### SRV-E09 — Dolby Vision
Goal: DV plays as DV on every DV-capable device we support.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-080 | DV RPU parsing and profile detection at scan | feature | P0 | 1 | M | SRV-041 | D2 | Profiles 5/7/8 detected correctly on fixture set. |
| SRV-081 | On-the-fly P7 → 8.1 during remux | feature | P0 | 2 | L | SRV-005, SRV-074, SRV-249 | D2 | P7 files play as DV on Fire TV, Shield and Apple TV. Needs a keyframe index so a whole-film playlist can be listed up front, a master playlist with DV codecs, and wiring into sessions and routes. Test jumping into segments that open on a keyframe followed by RASL frames: 13,231 of 18,543 keyframes on one real film. Built and checked on macOS on 2026-11-05: [measurements](../spikes/server-media/results/srv-003-private-real-file.txt). `EXT-X-INDEPENDENT-SEGMENTS` stays off unless strictly true, and listed lengths run keyframe to keyframe. Still open: the three real devices, and other players' handling of those jumps. `ServerAbilities::today()` still says `dv_rewrite: false`, so no live plan picks this route yet. |
| SRV-082 | Optional library pre-conversion job (originals untouched) | feature | P2 | 6 | M | SRV-081 | D2 | Admin can pre-convert a library; originals byte-identical after. |

### SRV-E10 — Sync log
Goal: watch state that merges correctly across devices and offline use.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-090 | HLC event log storage and per-field merge (shared `core-sync`) | feature | P0 | 1 | M | SRV-012 | A5, D8 | Property tests: random event orders converge to the same state. |
| SRV-091 | Push/pull by cursor API | feature | P0 | 1 | S | SRV-090 | D8 | Offline client replays 500 events in < 2 s. |
| SRV-092 | Materialized playstate view per profile | feature | P0 | 1 | S | SRV-090 | J4 | Continue Watching correct after offline replay (test). |

### SRV-E11 — Subtitles, audio tracks and extras
Goal: tracks that render natively, plus trickplay and skip markers.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-100 | Subtitle extraction and serving (SRT, ASS, PGS, VobSub) | feature | P0 | 1 | M | SRV-041 | D7, J9 | Clients get original subtitle formats without burn-in. |
| SRV-101 | ASS font collection from attachments | feature | P0 | 2 | S | SRV-100 | D7 | Styled ASS renders with embedded fonts on clients. |
| SRV-102 | Burn-in fallback with reason logged | feature | P0 | 1 | S | SRV-100, SRV-072 | D4 | Burn-in only when client lacks support; reason in timeline. |
| SRV-103 | Subtitle provider plugin interface (OpenSubtitles first) | feature | P1 | 5 | M | SRV-130 | J9 | Admin-enabled search returns and saves subtitles. |
| SRV-104 | Clear track labels (forced, SDH, commentary, codec) | feature | P0 | 1 | S | SRV-041 | J9 | Track names follow the label spec on fixture files. |
| SRV-110 | Trickplay sprite generation job | feature | P0 | 2 | M | SRV-015 | J4 | Sprites exist for new items within 24 h; low priority. |
| SRV-111 | Intro and credits detection (audio fingerprint) | feature | P0 | 2 | L | SRV-015 | J4 | ≥ 90% correct intro markers on fixture shows. |
| SRV-112 | Chapter images | feature | P2 | 5 | S | SRV-110 | — | Chapter thumbnails served for chaptered files. |

### SRV-E12 — Remote access
Goal: remote access that works behind CGNAT with no router setup.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-120 | Port mapping (UPnP, NAT-PMP, PCP) | feature | P0 | 1 | M | SRV-010 | D11 | Port mapped on 5 common routers in the lab. |
| SRV-121 | DNS name + Let's Encrypt via cloud DNS-01 helper | feature | P0 | 1 | M | CLD-020 | D11 | Valid HTTPS at `<server-id>.<domain>` without user setup. |
| SRV-122 | iroh endpoint with relay fallback | feature | P0 | 2 | L | SRV-008 | D11, A6 | Native apps connect behind CGNAT; relay used only when P2P fails. |
| SRV-123 | Reachability tests and status for admin console | feature | P0 | 1 | M | SRV-120 | J1, J12 | Status names method or one specific fix within 20 s. |
| SRV-124 | Expert mode: reverse proxy and custom domain | feature | P1 | 2 | S | SRV-120 | D11 | Documented setups for Caddy, nginx, Traefik pass tests. |
| SRV-125 | Self-hosted relay option | feature | P1 | 5 | S | SRV-122 | D11 | Owner points server at own relay; apps use it. |
| SRV-126 | Bandwidth caps per guest and total | feature | P0 | 2 | S | SRV-063 | J6 | Total remote bandwidth never exceeds owner cap. |

### SRV-E13 — Plugins
Goal: sandboxed plugins that cannot crash or leak the server.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-130 | Extism host with permission manifest and limits | feature | P1 | 5 | L | SRV-010, SRV-221 | — | Plugins never load into the server process; a plugin exceeding memory/time is stopped; server unaffected. |
| SRV-131 | Plugin types: metadata, parser, subtitles, notifications, auth | feature | P1 | 5 | L | SRV-130 | — | One reference plugin per type passes tests. |
| SRV-132 | Plugin signing and unsigned opt-in | feature | P1 | 5 | M | SRV-130 | — | Unsigned plugin requires explicit admin confirmation. |
| SRV-133 | Out-of-process plugin bridge over public API | feature | P2 | 6 | M | SRV-130 | — | Example heavy plugin runs in its own process. |
| SRV-134 | Plugin developer docs and SDK templates | docs | P1 | 5 | M | SRV-131 | — | Template plugin builds in Rust and one other language. |

### SRV-E14 — Admin console (design specs; built by web team)
Goal: the "manage" surface that makes P2 a confident admin.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-140 | Admin console information architecture | design | P0 | 0 | M | — | J1, J12 | IA from plan §4.1 validated by card sort with 6 admins. |
| SRV-141 | Setup wizard design, all states | design | P0 | 1 | M | SRV-140 | J1, D13 | Prototype test: 5 of 6 P2 users reach step 6 unaided. |
| SRV-142 | Sessions + timeline + fix cards design | design | P0 | 1 | M | SRV-140 | J12, D4 | Users identify cause of a buffering scenario in < 1 min. |
| SRV-143 | Invites and devices design | design | P0 | 1 | M | SRV-140 | J3, J6, D12 | Invite created and shared in < 30 s in test. |
| SRV-144 | Remote access screen design with failure states | design | P0 | 1 | S | SRV-140 | D11 | Each failure state has one named fix in copy. |
| SRV-145 | Libraries, fix-match and bulk edit design | design | P1 | 1 | M | SRV-140 | J2 | Mismatch fixed in 3 actions in prototype test. |
| SRV-146 | Backup, restore and migration design | design | P1 | 4 | M | SRV-140 | J16, D18 | Restore wizard prototype tested with path remap. |
| SRV-147 | Admin console copy deck (plain language) | design | P0 | 1 | M | SRV-141 | D4 | Every error has "what happened" and "what to do" lines. |

### SRV-E15 — Diagnostics
Goal: explain every playback problem and offer the fix.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-150 | Session timeline event model | feature | P0 | 1 | M | SRV-061 | J12 | Timeline shows request, decision, encoder, throughput, buffering events. |
| SRV-151 | Cause detectors for top 10 failure causes | feature | P0 | 2 | L | SRV-150 | J12, D4 | Each detector fires correctly on a scripted reproduction. |
| SRV-152 | One-tap fix actions API | feature | P0 | 2 | M | SRV-151 | J12 | Each detector maps to a fix that the API can apply. |
| SRV-153 | Support bundle (user-chosen, redacted) | feature | P1 | 2 | S | SRV-014 | D17 | Bundle contains no tokens, emails or file paths unless opted in. |
| SRV-154 | "Report a problem" from clients linked to session | feature | P1 | 2 | S | SRV-150 | J12 | Admin sees viewer's report on the right session. |
| SRV-155 | Viewing stats dashboard data (Tautulli-style) | feature | P2 | 6 | M | SRV-150 | — | Per-user and per-library stats API with date ranges. |

### SRV-E16 — Downloads for offline
Goal: downloads that finish or explain why.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-160 | Download job API with rules ("next 3 unwatched") | feature | P0 | 3 | M | SRV-015, SRV-060 | J7, D15 | Rule keeps 3 episodes ready as episodes are watched. |
| SRV-161 | Storage-aware download transcodes (queue, priority) | feature | P0 | 3 | M | SRV-160, SRV-072 | D15 | Download transcodes never starve live playback. |
| SRV-162 | Resumable downloads (range + checksums) | feature | P0 | 3 | S | SRV-160 | D15 | Interrupted download resumes without restarting. |
| SRV-163 | Download failure reasons in plain language | feature | P0 | 3 | S | SRV-160 | D4, D15 | Every failed download has a reason shown on the device. |

### SRV-E17 — Backup, restore and migration
Goal: move, recover or switch from competitors without losing history.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-170 | Scheduled backup (DB, config, keys, optional artwork) | feature | P0 | 4 | M | SRV-012 | J16 | Backup runs on schedule; integrity verified. |
| SRV-171 | Restore with path remapping and identity kept | feature | P0 | 4 | M | SRV-170 | J16 | Clients reconnect to restored server without re-pairing. |
| SRV-172 | Recovery kit (server ID + recovery key) | feature | P0 | 4 | S | SRV-170 | J16, D10 | Owner regains access with kit alone, no cloud. |
| SRV-173 | Plex importer | feature | P0 | 5 | L | SRV-050, SRV-090 | D18 | Imports users, history, ratings, collections from fixture DB; report lists gaps. |
| SRV-174 | Jellyfin importer | feature | P0 | 5 | M | SRV-050, SRV-090 | D18 | Same as Plex importer, Jellyfin fixtures. |
| SRV-175 | Emby importer | feature | P1 | 5 | M | SRV-050, SRV-090 | D18 | Same as Plex importer, Emby fixtures. |
| SRV-176 | Importer dry-run preview | feature | P0 | 5 | S | SRV-173 | D18 | Preview shows counts before any write. |

### SRV-E18 — Security and privacy
Goal: safe by default; audited before 1.0.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-180 | TLS everywhere off-LAN; local certificates on LAN | feature | P0 | 1 | M | SRV-121 | D11 | No plain HTTP off-LAN (tested). |
| SRV-181 | Dependency and vulnerability scanning in CI | infra | P0 | 1 | S | SRV-011 | — | High-severity advisories fail the build. |
| SRV-182 | Opt-in telemetry framework (off by default) | feature | P1 | 5 | M | SRV-014 | D17, A12 | No outbound telemetry without opt-in (network test). |
| SRV-183 | Third-party penetration test | test | P0 | 5 | M | SRV-180 | — | No open high/critical findings at 1.0. |
| SRV-184 | Fuzzing for filename, NFO, subtitle and manifest parsers | test | P1 | 2 | M | SRV-050, SRV-100 | — | Fuzzers run nightly; no crashes for 7 days before 1.0. |

### SRV-E19 — Distribution
Goal: install in under 10 minutes on every common host.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-190 | Docker image (amd64, arm64) with HW-accel docs | infra | P0 | 1 | M | SRV-016 | J1 | Intel/NVIDIA acceleration works following docs only. |
| SRV-191 | Windows installer with tray app | infra | P0 | 1 | M | SRV-016 | J1 | Install to first play < 10 min in test. |
| SRV-192 | macOS package with menu-bar app | infra | P0 | 1 | M | SRV-016 | J1 | Same as Windows. |
| SRV-193 | Linux deb, rpm and tarball | infra | P0 | 1 | M | SRV-016 | J1 | Installs on Ubuntu LTS, Debian, Fedora. |
| SRV-194 | Synology and Unraid packages | infra | P0 | 5 | M | SRV-190 | J1 | Installs from each platform's app catalogue format. |
| SRV-195 | QNAP and TrueNAS packages | infra | P2 | 6 | M | SRV-190 | — | Installs on each platform. |
| SRV-196 | Auto-update channels (stable, beta) owner-controlled | feature | P1 | 4 | M | SRV-191 | — | Owner can pin, defer or roll back an update. |
| SRV-220 | Single static binary; FFmpeg as separate swappable file with version check | infra | P0 | 1 | M | SRV-010, SRV-070 | D13 | One Linux binary (musl) runs on all target distros/NAS; server refuses unsupported FFmpeg with a fix message. |
| SRV-222 | Routine toolchain and dependency upgrades every release | infra | P1 | 1 | S | SRV-011 | — | Release checklist includes Rust toolchain and dependency bumps; no runtime past vendor support. |
| SRV-197 | Signing pipeline stubs (Authenticode, notarization, GPG) | infra | P1 | 1 | S | SRV-011 | — | Pipeline has signing steps that no-op until keys exist. |

### SRV-E20 — Performance and test infrastructure
Goal: budgets enforced in CI on reference hardware.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-200 | Fixture library generator (50k items, synthetic) | test | P0 | 1 | M | — | — | Generator creates repeatable library in < 10 min. |
| SRV-201 | Performance budget tests in CI (plan §5.15) | test | P0 | 1 | M | SRV-200 | — | Budget regressions fail the build. |
| SRV-202 | Self-hosted GPU runners (Intel, NVIDIA, AMD) | infra | P0 | 1 | M | SRV-011 | — | Transcode suite runs per PR on each vendor. |
| SRV-203 | Golden tests: decisions vs QA reference media | test | P0 | 1 | M | SRV-060 | D1 | Every reference file × device profile has an expected decision. |
| SRV-219 | DB scale tests at 100k+ items and migration rehearsals | test | P0 | 1 | M | SRV-012, SRV-200 | — | CI runs queries and every migration against a 100k+ item library; migrations are resumable and back up first. |
| SRV-204 | Server docs site (install, hardware, remote access, API) | docs | P0 | 5 | M | — | J1 | Docs cover every install path and fix card. |

### SRV-E21 — Later phases (placeholders)
Goal: track big future work; split before starting.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-210 | Federation: server-to-server shares and unified library | feature | P1 | 6 | XL | SRV-090, CLD-060 | — | Two-server household test passes (split before work). |
| SRV-211 | Watch-together coordinator | feature | P2 | 6 | L | SRV-022 | J11 | 4 mixed clients stay within 0.5 s for 30 min. |
| SRV-212 | Collection rules (smart collections) | feature | P2 | 6 | M | SRV-050 | — | Rule-based collection updates on scan. |
| SRV-213 | Library "TV channels" (scheduled playback) | feature | P3 | 7 | L | SRV-074 | — | A channel plays scheduled items continuously. |
| SRV-214 | Live TV and DVR back end | feature | P3 | 7 | XL | SRV-133 | J15 | HDHomeRun tuner records to library (split before work). |
| SRV-215 | Music power features (sonic analysis for radio) | feature | P2 | 6 | L | SRV-053 | J8, D16 | Radio from a track yields similar-sounding tracks in blind test. |

### SRV-E22 — Planning set v2 (2026-10-29): receivers and media delivery
Goal: let Cast and AirPlay receivers play, subtitle and report progress without our app's headers.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-223 | Signed short-lived media URLs for HLS, direct play and receivers | feature | P0 | 1 | M | SRV-035, SRV-074 | J13, A7, engineering/core/02-playback-core.md | AirPlay and Cast receivers play from URLs with no headers; URLs expire and are bound to session and device. From SRV-273: the routes are already under `/media/sessions/{id}/` and take only a bearer token. `server/crates/api/tests/spec.rs` and `no_refused_caller_reaches_any_signed_in_route` refuse a token in any URL today, so those change here, for `/media/` alone. A signed URL needs the same answers as `Playback::reachable_by` for who owns the session, and the same cut as `watch_stream` when its device is signed out. From SRV-060: `/media/files/{file_id}` is the direct-play route to sign. It's reached by library access, with no session, so a signed URL for it has to carry that check itself. `POST /api/v1/playback/sessions` returns relative URLs that take the bearer token today. Built on 2026-11-07 on this Mac: `server/crates/auth/src/media_links.rs`, read by `MediaCaller` in `server/crates/api/src/authn.rs`. A link goes in `?sig=` on `GET` and `HEAD` under `/media/` and nowhere else. It's an HMAC-SHA256, checked in constant time, over one session (all its routes) or one original file, the device that started it, and when it runs out: 4 hours (`MEDIA_LINK_LIFE_MS`, a working number). Each link names its key. Keys are made in memory, the signing key is replaced after 4 hours, old keys are kept only while their links can still work, and a restart ends every link, as it ends every session. Each request looks the device up again, so the answers are the same as that device's token gets: `Playback::reachable_by` for a session, the library check for a file, and a refusal on the very next request once the device is signed out or its account disabled. A running stream or file read is cut by the same 30-second watch as with a token. The run-out time is only checked when a request starts, as with a token. A playlist fetched with a link lists every URI with the same link, never a longer one. The start's answer keeps its bearer URLs and adds `signed_play`, `signed_stream_status` and `signed_until_ms` beside them, because the app's own player is better off with a token it can refresh. No golden answer changed, because the golden rows hold only `play`. Stopping takes only the bearer token. Tests: 8 unit tests in `media_links.rs` (every field changed, run out, rotation, key count), 6 in `server/crates/api/tests/media_links.rs` (direct play with no header, wrong session, wrong device, run out, changed, signed out, disabled account, rotation, and a cut mid-file over a real socket), the refused-caller walk in `tests/security.rs` (a bearer token in `sig` is refused everywhere, and a link opens nothing outside what it names), `tests/media_logs.rs` (no link or part of one in the log), and `tests/playback_ffmpeg.rs`, where a receiver given only the signed master playlist fetched 4 URIs with no header, real FFmpeg and OpenH264, then got 401 after the device signed out. Not run: any real AirPlay or Cast receiver, a real network, CORS for a receiver's web page ([SRV-227](server.md)). Not built: rating ceilings, because items have no ratings yet ([SRV-291](server.md)). Since 2026-11-07 direct play's file is a route of its session and takes the session's link, so there's no file link any more ([SRV-290](server.md)). |
| SRV-224 | Web-safe variant profile (fMP4/HLS, WebVTT, non-TrueHD audio) as a first-class output | feature | P0 | 1 | M | SRV-074, SRV-079, SRV-100 | D1, D7, engineering/core/02-playback-core.md | Cast, Vega WebView and Safari receive a variant chosen by the decision with reasons; golden tests cover each. |
| SRV-225 | Burn in image subtitles (PGS, VobSub) for AirPlay and Cast receivers on request | feature | P1 | 3 | M | SRV-224, SRV-100 | D7, engineering/surfaces/airplay.md | Selecting a PGS track while casting or AirPlaying produces a burned-in variant within the play-start budget; reason logged. |
| SRV-226 | Scoped short-lived playback-session token for receivers | feature | P1 | 3 | S | SRV-035, SRV-221 | A7, engineering/surfaces/cast-receiver.md | Token allows progress and segment access for one session only and expires with it. |
| SRV-227 | CORS headers on manifests, segments and subtitles | feature | P1 | 3 | S | SRV-074 | engineering/surfaces/cast-receiver.md | Cast receiver loads media and WebVTT cross-origin; only the registered receiver origin is allowed. |

### SRV-E23 — Planning set v2 (2026-10-29): setup checks and secure address
Goal: every install reaches a trusted HTTPS address and names its own misconfiguration in plain words.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-228 | Serve the web app over HTTPS on the server's DNS name (LAN and remote), offered in setup | feature | P0 | 1 | M | SRV-121, SRV-141, SRV-180, CLD-020 | E9, J1, A6, D11, engineering/core/04-identity-pairing-networking.md, engineering/surfaces/web.md | Setup wizard offers option A and explains B/C trade-offs, recording the choice; a browser on the LAN and one off-LAN both load the app with a trusted certificate and no mixed-content errors. |
| SRV-229 | Container and host detectors in the wizard: Docker-on-Mac, bridge networking, GPU visibility | feature | P0 | 1 | M | SRV-071, WEB-071, SRV-190 | D13, J1, engineering/surfaces/server-targets.md, experience/05-roles-and-server-journeys.md | Wizard names the problem and the fix in one sentence for Docker-on-Mac and bridge networking; each misconfigured compose fixture (bridge, no `/dev/dri`, wrong group gid) yields the exact compose line to add. |
| SRV-230 | Per-box capability messages from the self-test | design | P0 | 1 | S | SRV-071, SRV-147 | D13, engineering/surfaces/server-targets.md | Each §6 box shows the agreed plain-language message in usability tests. |
| SRV-231 | Folder-permission and empty-mount detectors with uid/gid in the message | feature | P0 | 1 | S | SRV-040 | J1, D13, experience/05-roles-and-server-journeys.md | Docker, Synology, TrueNAS, SELinux fixtures each produce the right message. |
| SRV-232 | CGNAT / double-NAT detector feeding the remote-access verdict | feature | P0 | 1 | S | SRV-120, CLD-032 | D11, experience/05-roles-and-server-journeys.md | Lab CGNAT and double-NAT setups named correctly in ≤ 20 s. |
| SRV-233 | Spike: IPv6 direct reachability as a remote-access rung | spike | P1 | 2 | S | SRV-123 | D11, experience/05-roles-and-server-journeys.md | Report on share of lab/beta homes reachable over IPv6 behind CGNAT. |
| SRV-234 | "Which files need conversion?" report for no-GPU hardware | feature | P1 | 2 | S | SRV-060, SRV-071 | D13, S3, experience/05-roles-and-server-journeys.md | Report lists files per household device that would need a transcode. |
| SRV-235 | Server/client version-compatibility responses and copy | feature | P0 | 1 | S | SRV-024, SRV-025 | S12, experience/05-roles-and-server-journeys.md | Old client and old server each get the specific state from §S12 in contract tests. |

### SRV-E24 — Planning set v2 (2026-10-29): install targets and store review
Goal: ship the server on every target box with signed packages, and give store reviewers a working demo server.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-236 | Public demo server for store reviewers (licensed media, per-store accounts) | infra | P0 | 1 | M | PGM-021, SRV-180, CLD-010 | APL-121, TVW-043, TVW-044, TVW-045, DSK-065, engineering/surfaces/server-targets.md, engineering/00-engineering-plan.md | Always-on instance reachable worldwide over HTTPS; only licensed media; one read-only reviewer account per store; on the status page; used in every store submission checklist. |
| SRV-237 | Mac server as notarized pkg installing a launchd daemon | infra | P1 | 4 | M | SRV-016 | A4, engineering/surfaces/macos.md | Server installs, survives reboot, and reaches the LAN without a Local Network prompt. |
| SRV-238 | Synology Container Manager supported compose path (pre-package) | infra | P0 | 1 | S | SRV-190 | J1, experience/05-roles-and-server-journeys.md | Moderated test on a DS-class box reaches first play ≤ 15 min. |
| SRV-239 | Synology developer application and DSM 7 unprivileged SPK | infra | P1 | 3 | M | SRV-220 | SRV-194, engineering/surfaces/server-targets.md | Application filed in Phase 3; SPK installs, starts and stops on DSM 7 without root on two models. |
| SRV-240 | winget manifest and apt/dnf repositories for the server | infra | P1 | 1 | S | SRV-191, SRV-193 | engineering/surfaces/server-targets.md | `winget install`, `apt install` and `dnf install` install and upgrade signed builds. |
| SRV-241 | cosign signing of container images | infra | P1 | 1 | S | SRV-190 | SRV-197, engineering/surfaces/server-targets.md | Images verify with `cosign verify` against our public key. |
| SRV-242 | Raspberry Pi 5 / arm64 package with "direct play tier" setup copy | infra | P2 | 5 | S | SRV-193, SRV-071 | J1, experience/05-roles-and-server-journeys.md | Installs on Pi OS 64-bit; setup states the no-conversion limit before folders are added. |

### SRV-E25 — Planning set v2 (2026-10-29): households and operations
Goal: invites, restarts, sleep and wake behave the way a household expects.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-243 | Invite backend: create, limits, expiry, redeem, revoke, convert | feature | P0 | 1 | M | SRV-030, SRV-036 | J6, D12, experience/05-roles-and-server-journeys.md | Guest redeems a link and plays in < 3 min; works with cloud blocked via server `/i/<code>`. |
| SRV-244 | Planned-restart notice to active sessions; update waits for idle | feature | P1 | 4 | S | SRV-022, SRV-196 | S8, experience/05-roles-and-server-journeys.md | Players show the notice ≥ 60 s before restart and resume after. |
| SRV-245 | Wake-on-LAN registration and client "Wake" action | feature | P2 | 3 | S | SRV-039 | S12, experience/05-roles-and-server-journeys.md | Sleeping server woken from a TV in lab test. |
| SRV-246 | Quiet hours / let disks sleep for background jobs | feature | P2 | 5 | S | SRV-015 | engineering/surfaces/server-targets.md | With quiet hours on, no background job wakes the disks in the window. |

### SRV-E26 — Spike findings (2026-11-03): media pipeline
Goal: carry the SRV-001, SRV-002, SRV-003 and SRV-008 findings into the real server.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-247 | HLS playlist generator always writes RESOLUTION, FRAME-RATE, VIDEO-RANGE and CODECS | feature | P0 | 1 | S | SRV-002 | spikes/server-media/RESULT.md | Generated playlists play on Apple TV and Android TV; a test fails if an attribute is missing. |
| SRV-248 | Long-lived probe helper in place of one ffprobe process per file | feature | P1 | 1 | M | SRV-001 | spikes/server-media/RESULT.md | Measured faster than one process per file on the same fixture; a crash on a bad file restarts the helper and loses no other work. |
| SRV-249 | Live P7 conversion inside the remux: rewrite the RPU per frame and the DV config, keeping timestamps | feature | P0 | 2 | M | SRV-005 | spikes/server-media/RESULT.md | A P7 MKV plays as HLS with correct timestamps and a dvvC box, with no temp file; a test fails if either is missing. |
| SRV-250 | Compare FEL conversion with mapping removed and mapping kept, on real samples | feature | P1 | 2 | S | SRV-003, PGM-021 | spikes/server-media/RESULT.md | Each sample compared on a real display; the chosen mode and why are recorded in the SRV-005 decision. |
| SRV-251 | Label DV 8.1 streams as hvc1 with dvvC and SUPPLEMENTAL-CODECS by default | feature | P0 | 2 | S | SRV-247 | spikes/server-media/RESULT.md | Apple TV and Android TV play the stream as DV; a device without DV plays the same stream as HDR10. The label is built, from the written init segment, in SRV-081. It has played only in macOS AVPlayer. |
| SRV-252 | Compaction keeps the newest reset and tombstone per item | feature | P0 | 1 | S | SRV-090, CORE-148 | spikes/core-sync/RESULT.md | Replay of a compacted log equals replay of all events; every reset still holding a cleared mark is kept. |
| SRV-253 | Slim iroh client inside the size budget | feature | P0 | 1 | M | SRV-008 | spikes/remote-iroh/RESULT.md | iroh adds no more than the plans/02 per-architecture budget, or the budget is changed by decision; private Apple APIs are off. |
| SRV-254 | Tune iroh path-loss timeout for playback | feature | P0 | 1 | S | SRV-008 | spikes/remote-iroh/RESULT.md | Playback data resumes within the chosen limit when a direct path silently dies; measured on real networks. |
| SRV-255 | Get tvOS support into iroh's dependencies | feature | P1 | 1 | S | SRV-008 | spikes/remote-iroh/RESULT.md | The tvOS build needs no local patch, or the patch has a named owner and upgrade plan. |
| SRV-256 | Choose how the server runs palette extraction | decision | P1 | 1 | S | DS-050 | spikes/palette/RESULT.md | material-colors crate tested against the DS-050 set, or a port of the needed part chosen. |
| SRV-257 | Test emitted codec strings against real browser answers | test | P1 | 1 | S | WEB-112 | spikes/browser-reach/RESULT.md | Every codec string the server emits gets the expected answer per browser, including letter case. |
| SRV-258 | TLS for Postgres connections | feature | P1 | 1 | S | SRV-012 | server/ | `sslmode=require` connects to a test Postgres. |
| SRV-259 | Clean up finished job rows | feature | P1 | 1 | S | SRV-015 | server/ | The jobs table stays bounded over a long simulated run. |
| SRV-260 | Support non-UTF-8 file names | feature | P1 | 1 | S | SRV-041 | server/ | A library with such names scans and plays; today they're counted and skipped. |
| SRV-261 | Put test clips and ffprobe in CI | infra | P1 | 1 | S | SRV-011, PGM-021 | server/ | The real-probe test runs in CI instead of skipping. |
| SRV-262 | Group IPv6 addresses by /64 in sign-in and rate limits | feature | P0 | 1 | S | SRV-032, SRV-026 | engineering/server-threat-model.md | One /64 shares one limit, in a test. |
| SRV-263 | Move the scanner onto `core-mediainfo` and reuse the golden table | feature | P0 | 1 | M | CORE-041, SRV-041 | core/crates/mediainfo | Scanner uses the shared types; HDR10+ gets its second probe; server and client agree on every golden row. |
| SRV-264 | Streamed Matroska output for Dolby Vision with TrueHD | feature | P0 | 1 | M | SRV-074, SRV-249 | DR-56, core/crates/decision | Rewritten 8.1 and TrueHD packets arrive identical over a live stream; seek restarts the mux at a timestamp in under 1 s on LAN. Built and checked on macOS over loopback on 2026-11-06, on synthetic clips and one real film: `GET {id}/stream.mkv?start_ms=N`, `matroska_stream` from a real self-test, 328,230 frames and 16,427,713 TrueHD packets identical, 24 seeks at worst 38 ms ([measurements](../spikes/server-media/results/srv-003-private-real-file.txt)). Still open: a real network, and any real device, including Dolby Vision on a screen, Atmos through a receiver, and film-time timestamps after a seek ([AND-156](android.md)). Routes have had sign-in since SRV-273. A plain copy with TrueHD is the same stream with the rewrite left out, built in [SRV-283](server.md). |
| SRV-265 | Dolby Vision profile 5 converter using RPU curves | feature | P0 | 2 | L | SRV-070, SRV-005 | spikes/colour-scenarios/RESULT.md | Non-identity test curves convert within tolerance of a reference; no raw base layer reaches an output; switches on `p5_reshape`. |
| SRV-266 | Choose the SDR tone-map reference and operator | decision | P0 | 2 | S | SRV-077 | spikes/colour-scenarios/RESULT.md | Named reference; avoids the swscale default clip, `flags=unstable` and `tonemap` default `desat`. |
| SRV-267 | Colour tags and HDR metadata survive every path | test | P0 | 1 | S | SRV-074 | spikes/colour-scenarios/RESULT.md | Every delivery path keeps tags and metadata in a test on synthetic clips. |
| SRV-268 | Route HLG to PQ when the screen takes HDR10 and not HLG | feature | P1 | 2 | S | SRV-070, CORE-042 | spikes/colour-scenarios/RESULT.md | HLG plays as PQ on such a screen instead of SDR; switches on `hlg_to_pq`. |
| SRV-269 | Connect subtitle libraries from settings (OpenSubtitles first) | feature | P1 | 3 | M | SRV-103, CORE-167 | DR-58, J9 | An owner connects a service with their own account or key; search and download work from the subtitle error state and the picker. |
| SRV-270 | Connect an AI subtitle service: generate now or add to a queue | feature | P1 | 3 | L | SRV-015, CORE-167 | DR-58, J9 | A viewer can force a new set while watching or queue it; results save beside the file; nothing leaves the server until the user has connected and chosen a service. |
| SRV-271 | GPU tone-map, or a proven CPU alternative, on N100 | feature | P0 | 2 | M | SRV-077, PGM-049 | spikes/server-transcode/RESULT.md | 3 streams at once above real time on an N100, within the same colour tolerance. Route named. |
| SRV-272 | Run the transcode suite on an N100 with Quick Sync | test | P0 | 2 | S | SRV-072, PGM-049 | spikes/server-transcode/RESULT.md | Self-test passes, colours within tolerance, speed recorded. |
| SRV-273 | Mount HLS routes in the API with sign-in and OpenAPI | feature | P0 | 1 | S | SRV-074, SRV-035 | spikes/server-transcode/RESULT.md | Spec test passes. No route reachable without auth. Built and checked on macOS over loopback on 2026-11-07, on synthetic clips: routes at `/media/sessions/{id}/...`, stopping at `DELETE /api/v1/playback/sessions/{id}`, all of them behind a token and the session's own account and profile (`server/crates/api/src/routes/media.rs`). Someone else's session answers like a missing one. A running `stream.mkv` is cut within 30 s of its device being signed out or its account disabled, and an access token running out doesn't cut it. `transcode-linux` runs the real-FFmpeg tests in `server/crates/api/tests/media.rs`. Not built then: starting a session through the API, which is now [SRV-060](server.md). Not built then: signed URLs, which are built since 2026-11-07 ([SRV-223](server.md)). Not run: any real player, a real network, an encoded session through the API, a server stopping with a real client attached. The CI job ran on GitHub with SRV-060 (run 42409632994) and passed. Open from this: [SRV-286](server.md), [SRV-287](server.md), [SRV-288](server.md), [SRV-289](server.md). |
| SRV-274 | Harder encoder self-test using the real tone-map and a real size | feature | P1 | 2 | S | SRV-071 | spikes/server-transcode/RESULT.md | Reports the largest size that stays above real time. |
| SRV-275 | Stop FFmpeg if the server is killed outright | feature | P1 | 1 | S | SRV-070 | spikes/server-transcode/RESULT.md | No FFmpeg left running after `kill -9` of the server. |
| SRV-276 | Build and CI job for the LGPL FFmpeg on Linux | infra | P0 | 1 | M | SRV-011 | spikes/server-transcode/RESULT.md | The integration test runs in CI with `MP_REQUIRE_TRANSCODE=1` instead of skipping. Passed on GitHub on 2026-11-07 at `41cff18`: `ffmpeg-linux` built and cached the LGPL FFmpeg in about 11 min, and `transcode-linux` ran 144 tests on OpenH264, the product's software fallback, with 0 failed, in about 3 min. Two tests named in `server/scripts/check-transcode-log.py` can't run there, and any other skip fails the job. Keeping HDR isn't tested on CI, because it needs a 10-bit encoder ([SRV-285](server.md)). On a cached build, at `879b610`, the FFmpeg step took about 6 s and the test job about 6 minutes. |
| SRV-277 | Research which clients tone-map on the device | docs | P1 | 2 | S | — | spikes/server-transcode/RESULT.md | Each surface has a sourced answer, then a device check. |
| SRV-278 | Read zlib-compressed subtitle tracks: add zlib to our FFmpeg builds | infra | P0 | 1 | S | SRV-004 | spikes/server-media/RESULT.md | A real remux's 19 PGS tracks read on every build; a synthetic zlib PGS clip guards it in tests; the licence list names zlib. |
| SRV-279 | Convert real TrueHD Atmos audio in the transcode path | test | P1 | 2 | S | SRV-070 | spikes/server-media/results/srv-003-private-real-file.txt | Audio from a real TrueHD Atmos track converts to E-AC-3 and AAC in sync over a real film's 90 s; only measurements enter the repo. |
| SRV-280 | Notice subtitle tracks that can't be read, and feed the subtitle error | feature | P1 | 2 | M | SRV-278, CORE-162 | spikes/server-media/RESULT.md | A track a build can't read is marked at scan or plan time, instead of showing as healthy and rendering blank; the DR-58 error then appears for it. Picture sizes that need a longer probe are handled. |
| SRV-281 | Review what zlib added to the FFmpeg build | infra | P1 | 1 | S | SRV-278 | server/scripts/build-ffmpeg-lgpl.sh | The 22 extra decoders it switched on (png, exr and others) are each kept for a reason or turned off, since they parse untrusted files. |
| SRV-282 | Build the keyframe index at library scan, and time it on a slow disk | feature | P1 | 2 | S | SRV-081, SRV-041 | spikes/server-media/results/srv-003-private-real-file.txt | A film's first play doesn't wait on its index, including on a slow disk or network drive. Timing recorded there. The index took 2 to 15 s on this Mac's fast disk, or 75 s when it has to scan the file. |
| SRV-283 | Streamed Matroska for a plain copy with TrueHD | feature | P1 | 1 | M | SRV-264 | engineering/core/02-playback-core.md | An HDR10 or profile 8 film with TrueHD streams as Matroska with no rewrite, as the engine already plans once `matroska_stream` is on, with the same checks as SRV-264. Until then the plan is refused with `Repackage { Matroska }`, so the engine converts the sound and Atmos is lost. Built on 2026-11-07 on this Mac, not committed: it's SRV-264's stream with the rewrite left out (`MatroskaSession::new_plain` in `server/crates/transcode/src/dv_matroska.rs`, the new `plain_matroska.rs`, and `StreamRewriter::copying` in `server/crates/dovi/src/matroska.rs`). Every frame and the track's header go out as they came, so colour tags, HDR10 metadata and a `dvvC` record stay. It takes H.264 and HEVC, SDR, HDR10, HLG and Dolby Vision the engine copies, which is profile 8 as a rule, with TrueHD copied, from Matroska and MP4. The gate, the run-up, the RASL rule, the sound trimmed to the first picture, `Range` and `HEAD`, and the failures are the same code as SRV-264's. H.264 has no RASL marking, so at a run's start every frame showing before the opening keyframe goes. `matroska_stream` is claimed once either Matroska route's self-test passed, and each route refuses a plan its own test didn't pass, with `Repackage { Matroska }`. The new self-test sends an HDR10 clip with a profile 8 record and TrueHD through, from the start and from a keyframe, and reads it back. Still refused with `ROUTE.NOT_BUILT`: AV1, VP9, a file with no picture, and Dolby Vision with its second layer in a track of its own. Tested on synthetic clips: 17 tests in `server/crates/transcode/tests/plain_matroska.rs` and one in `server/crates/api/tests/playback_ffmpeg.rs`, from `POST /api/v1/playback/sessions` to the stream's bytes. Every picture and TrueHD packet arrives byte for byte at its source time, whole and after every seek. The title doesn't get out. No golden answer moved, because no device in the table reads Matroska streams but not the file. Not run: any real player or device, a real film, a real network, an MPEG-TS source, an open-GOP H.264 file through FFmpeg (that rule is only checked on a relabelled clip), Dolby Vision on a screen, Atmos through a receiver, or the CI job on GitHub. Legal assumptions are row 33 of [the check list](../docs/legal-check-list.md), not passed. |
| SRV-284 | Keep Dolby Vision session restarts bounded on a slow machine | test | P1 | 2 | S | SRV-081 | server/crates/transcode/tests/dv_session.rs | `two_waiting_requests_dont_fight_over_the_run` passes on 4 slow cores. It started 5 to 6 runs against its limit of 4 on this Mac's efficiency cores at background priority. Say whether that's the test's limit or the session restarting too eagerly, and fix that one. Fixed on 2026-11-07: it was the session. The watcher measured "far enough ahead" from the last request to arrive, not the one still waiting. So once the newer request was served, the older one's new run was stopped every 100 ms as soon as it started, until a run happened to reach its segment in time. Now the request in charge of the run sets where the player is (`server/crates/transcode/src/dv_session.rs`). On this Mac at background priority (`taskpolicy -b`) it failed 9 of 10 runs before, and 8 of 10 with only that line taken out again. After: 30 of 30 at background priority and 30 of 30 at normal priority, one thread. Not run: a real 4-core machine. |
| SRV-285 | Run the FFmpeg tests in CI on macOS and Windows | infra | P1 | 2 | M | SRV-276 | .github/workflows/server.yml | The same build, cache, licence check and skip list on both. Find out whether GitHub's macOS machines can open VideoToolbox: if they can, HDR kept and `hevc_videotoolbox` get coverage that today runs only by hand on one Mac. Windows also needs the build script's MinGW route, which has never run. |
| SRV-286 | Let admins stop other people's playback | feature | P1 | 2 | S | SRV-273, SRV-060 | plans/01-server.md | A permission in the role matrix covers stopping someone else's session, and the Overview's active sessions can use it. Today no permission does, so only the session's own account and profile can stop it, and to everyone else it doesn't exist. |
| SRV-287 | Close the connection when a cut stream's client isn't reading | feature | P1 | 2 | S | SRV-273 | server/crates/api/src/routes/media.rs | A client that has stopped reading is cut off within 60 s of a sign-out with its socket closed. Today its FFmpeg stops within 30 s and it gets no more than what the socket held, but the socket stays open until it reads or goes, because hyper doesn't look at a response body while the socket is full. A server stopping waits 10 s for such a client (`SHUTDOWN_GRACE`), and that wait goes too. |
| SRV-288 | Keep media route names readable in the request log | infra | P1 | 2 | S | SRV-273, SRV-014 | server/crates/diagnostics/src/redact.rs | The privacy filter takes every route pattern under `/media/` for a file path, so the request log says `[path]` and can't tell a failing segment from a failing stream. Route patterns stay readable, and real paths, session IDs and queries still never appear (test). |
| SRV-289 | Fix two tests that fail by timing on a fast machine | test | P1 | 2 | S | SRV-081, SRV-020 | server/crates/transcode/tests/dv_session.rs, server/crates/api/tests/http.rs | `runs_nobody_needs_stop_and_idle_sessions_go` and `lists_page_with_cursors` pass 20 runs in a row, alone, on this Mac. On 2026-11-07 they failed 7 of 8 and 6 of 12 runs that way on an untouched `458c31b`. The first expects a stopped run, and the run had already finished the clip. The second expects libraries in creation order, and IDs made in the same millisecond sort at random. Both pass when the machine is busy. Fixed on 2026-11-07. The first failed on GitHub's Linux CI too (run 42447068115). It was the session: the watcher looked every 100 ms, and a run that could make the rest of a short clip in that time finished it, so "stop once enough is waiting" didn't hold. Now a run's cutter stops reading once the player has enough waiting, and the watcher stops it there, so exactly that many get made on any machine. The test now asks for exactly 4. FFmpeg stopping while its last output is still unread no longer delays a stop by 30 s either (`server/crates/transcode/src/supervisor.rs`, with a test). The second was the test: the list pages in ID order and never promised creation order, so it now checks every library comes once, in ID order, over three pages. Before, alone on this Mac: 4 of 10 and 6 of 12 runs failed. After: 30 of 30 each, one thread, and the first also 30 of 30 at background priority. Not changed: IDs still aren't in creation order within a millisecond (`new_id` in `server/crates/db/src/lib.rs`). |
| SRV-290 | Count direct reads against a profile's streams and its download right | feature | P1 | 2 | S | SRV-076, SRV-060 | server/crates/api/src/routes/media.rs | `GET /media/files/{file_id}` checks library access and doesn't ask for a session, so a client that skips the POST reads a file with nothing counted, and a role with `can_download` false can save it whole. A read is tied to a session, or the gap is decided on purpose. A new session on a device doesn't cut that device's older read of a file either, because nothing links the two. From SRV-223: a signed link to a file has the same gap, since it names the file and the device and not a session. | Built on 2026-11-07 on this Mac: direct play reads the file through its session, at `GET /media/sessions/{session_id}/file`, which is the start's `play` URL now. Only the session's own account and profile reach it, and the library is checked again on every request. So no read happens outside a session, and a session only starts inside `max_streams`. A seek is another range request on the same session. Each read hangs off its session (`Playback::direct_read` in `server/crates/api/src/playback.rs`), so a new start on that device, stopping it, or the server stopping cuts a read still going. The signed link is the session's, so a file link no longer exists (`MediaTarget::File` is gone). `GET /media/files/{file_id}` is now the download: only for a profile whose `can_download` allows it, by the role's default or the profile's own setting, and 403 `AUTH.FORBIDDEN` otherwise, after the library check, so a file someone can't reach still looks missing. It takes only the bearer token. It isn't counted against streams, decided on purpose: someone allowed to save the film can play the saved copy uncounted anyway. Its own limits belong to [SRV-160](server.md). **Decided on purpose too:** a profile without `can_download` can still direct-play, so a client built to keep what it reads could keep the film. The server can't tell keeping from playing, and taking direct play away would mean converting every film for those profiles. Tests: 6 in `server/crates/api/tests/direct_reads.rs` (seeks on one session, no session or someone else's or a stopped one is 404, a Matroska session has no file, the stream limit, the download right by role and by profile, the old read cut mid-file by a new start and by a stop over a real socket, another device's start leaving a read alone), plus the signed-link, security walk, spec and golden tests moved to the new URL. 28 golden rows changed only their `play` URL. Not run: a real player or network.
| SRV-291 | Check rating ceilings when playback starts | feature | P0 | 2 | S | SRV-060 | server/crates/api/src/media_files.rs, engineering/server-threat-model.md | A profile with `rating_ceiling_age` gets 404 for a file above its ceiling, from `POST /api/v1/playback/sessions` and `GET /media/files/{file_id}`, with a test for each. Needs items to have ratings, which they don't yet. Until then a child profile reaches only libraries granted by name, and everything in them, so an admin must not grant a child a library holding films it shouldn't see. |
