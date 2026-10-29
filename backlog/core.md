# Backlog: shared core (`CORE`)

Plan: [plans/02-shared-core.md](../plans/02-shared-core.md). Format: [program plan §8](../plans/00-program-plan.md).
Priority: `P0` must for its phase · `P1` should · `P2` could · `P3` later. Size: `S` ≤ 3 days · `M` ≤ 2 weeks · `L` ≤ 4 weeks · `XL` split first.

### Epic CORE-E01 — Foundations and spikes
Prove the core can be shared cleanly before building on it.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-001 | Set up core Rust workspace, CI, lint and test runners | infra | P0 | 0 | S | — | A2 | `cargo test` and clippy run in CI on Linux, macOS and Windows for every PR. |
| CORE-002 | Spike: UniFFI async + callback streams to SwiftUI and Compose | spike | P0 | 0 | M | CORE-001 | A2 | Async call, stream and error mapping work on iOS, tvOS, Android phone and Android TV; result recorded. |
| CORE-003 | Spike: HLC event-log sync convergence property tests | spike | P0 | 0 | M | CORE-001 | A5, D8 | 10,000 random runs across 3 simulated devices converge with no lost progress. |
| CORE-004 | Spike: decision + mediainfo WASM on 2020–2021 webOS/Tizen | spike | P1 | 0 | S | CORE-001 | A2 | Module loads and runs in ≤ 100 ms on lab TVs, or a TS-port decision is recorded. |
| CORE-005 | Decision: binding strategy and UniFFI version pin | decision | P0 | 0 | S | CORE-002 | A2 | Decision record merged with pinned version and upgrade policy. |
| CORE-006 | Design public facade (Library, Playback, Downloads, Sync, Account, Diagnostics) | docs | P0 | 0 | M | CORE-005 | A2 | Facade interface reviewed by Apple, Android and desktop leads; fakes published. |
| CORE-007 | Build fake implementations of every facade for UI teams | feature | P0 | 1 | M | CORE-006 | A2 | Apps can build screens against fakes with no server. |

### Epic CORE-E02 — Build and distribution
Ship the core to every platform automatically.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-010 | Build Apple XCFramework + Swift package in CI | infra | P0 | 1 | M | CORE-002 | A2 | iOS, tvOS, macOS slices build and a sample app links them in CI. |
| CORE-011 | Build Android AAR (arm64, armv7, x86_64) in CI | infra | P0 | 1 | M | CORE-002 | A2 | AAR publishes to internal Maven; sample app on Android TV links it. |
| CORE-012 | Build WASM package for decision and mediainfo | infra | P1 | 1 | S | CORE-004 | A2 | Package ≤ 300 KB gzipped, published to internal npm. |
| CORE-013 | Expose core to Tauri as in-process commands | infra | P0 | 4 | M | CORE-006 | A2 | Desktop shell calls every facade through typed commands. |
| CORE-014 | Track binary size per target in CI | test | P1 | 1 | S | CORE-010, CORE-011 | — | CI fails if any target grows > 6 MB per architecture. |
| CORE-015 | Semver release process and changelog for the core | docs | P0 | 1 | S | CORE-006 | — | Each release has a version, changelog and migration notes. |

### Epic CORE-E03 — API client, auth and discovery
Talk to any server, anywhere, securely.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-020 | Generate typed Rust API client from the server OpenAPI spec | feature | P0 | 1 | M | CORE-001 | A3 | Client regenerates in CI when the spec changes; contract tests pass. |
| CORE-021 | Retries, backoff and timeouts policy | feature | P0 | 1 | S | CORE-020 | D4 | Requests retry idempotently with jittered backoff; policy documented. |
| CORE-022 | WebSocket event subscription | feature | P0 | 1 | M | CORE-020 | A3, J13 | Apps receive live progress and library events with auto-reconnect. |
| CORE-023 | Device-code login flow | feature | P0 | 1 | M | CORE-020 | A7, J3 | A TV can sign in by code; token stored via platform secure storage callback. |
| CORE-024 | Token refresh and secure storage callback interface | feature | P0 | 1 | S | CORE-023 | A7 | Expired tokens refresh silently; tokens never written to plain files. |
| CORE-025 | LAN discovery (mDNS/SSDP) | feature | P0 | 2 | M | CORE-020 | J3, D10 | Apps find servers on the LAN with no internet in ≤ 3 s. |
| CORE-026 | Cloud directory lookup (optional) | feature | P1 | 2 | S | CORE-025 | D10 | Signed-in users see their servers; lookup failure never blocks LAN use. |
| CORE-027 | Connection strategy: direct → iroh QUIC → relay | feature | P0 | 2 | L | CORE-020 | A6, D11 | Core connects behind CGNAT via hole punching or relay and reports the route used. |
| CORE-028 | Reachability and route diagnostics record | feature | P1 | 2 | S | CORE-027 | J12, D4 | Each connection attempt logs route results for the diagnostics bundle. |

### Epic CORE-E04 — Offline store and sync
Work offline, merge safely, keep "continue watching" right.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-030 | Local SQLite store with migrations | feature | P0 | 1 | M | CORE-001 | D8 | Store opens in ≤ 50 ms on reference laptop; migrations tested up and down. |
| CORE-031 | Metadata cache with cache-first reads | feature | P0 | 1 | M | CORE-030, CORE-020 | J4, D5 | Home and details render from cache before network returns. |
| CORE-032 | Image cache index and eviction policy | feature | P1 | 2 | S | CORE-030 | D5 | Image cache stays under the configured cap with LRU eviction. |
| CORE-033 | HLC event log and offline queue | feature | P0 | 1 | L | CORE-003, CORE-030 | A5, D8 | Offline progress edits persist and push on reconnect. |
| CORE-034 | Per-field merge rules (progress, watched, ratings, playlists) | feature | P0 | 1 | M | CORE-033 | A5, D8 | Rules documented; property tests prove convergence per field. |
| CORE-035 | Sync conflict surfacing for user-visible conflicts | feature | P2 | 3 | S | CORE-034 | D8 | Rare visible conflicts emit an event with designed copy. |
| CORE-036 | Clock-skew and long-offline test scenarios | test | P0 | 1 | S | CORE-033 | D8 | ±10 min skew and 30-day offline scenarios pass in `sim/`. |

### Epic CORE-E05 — Playback decision and media info
One brain that decides how every file plays and explains why.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-040 | Device capability profile schema | feature | P0 | 1 | M | CORE-006 | D1, D2, D3 | Schema covers codecs, profiles, HDR/DV, audio passthrough, subtitles, containers, bitrate. |
| CORE-041 | Mediainfo crate: codec strings, HDR and DV profile detection | feature | P0 | 1 | M | CORE-001 | D2 | Detects DV 5/7/8.x/10, HDR10+, HLG on the reference library with 100% accuracy. |
| CORE-042 | Decision engine: direct play / direct stream / transcode per stream | feature | P0 | 1 | L | CORE-040, CORE-041 | A1, D1 | Never transcodes video when only audio or container is the issue. |
| CORE-043 | Decision reason codes and alternatives | feature | P0 | 1 | M | CORE-042 | D4, J5 | Every plan returns reason codes and user-pickable alternatives. |
| CORE-044 | Dolby Vision profile 7 → 8.1 rewrite path in decisions | feature | P0 | 2 | S | CORE-042 | D2 | Decision selects server rewrite when device supports 8.1 but not 7. |
| CORE-045 | Owner and user policy inputs (bitrate caps, never-transcode) | feature | P0 | 1 | S | CORE-042 | J6, R5 | Remote caps and "ask me before transcoding" change the plan as specified. |
| CORE-046 | Decision golden-test table from reference library × device matrix | test | P0 | 1 | M | CORE-042 | D1 | Golden table reviewed by playback specialists; runs in CI. |
| CORE-047 | Design: plain-language strings for every reason code | design | P0 | 1 | M | CORE-043 | D4 | Each code has user and admin text approved by design in English. |
| CORE-048 | TypeScript port of decision for TV web (if WASM fails) | feature | P2 | 5 | M | CORE-004, CORE-046 | D1 | TS port passes the same golden tests. |

### Epic CORE-E06 — Tracks and subtitles
Pick the right audio and subtitles every time, and remember.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-050 | Track selection rules (language, forced, SDH, commentary) | feature | P0 | 2 | M | CORE-042 | J9, D7 | Rules pick correct default tracks across the reference library. |
| CORE-051 | Per-show and per-profile track memory | feature | P0 | 2 | S | CORE-050, CORE-034 | J9, D7 | Choice made on one episode applies to the rest of the show on every device. |
| CORE-052 | Clear track labels from stream metadata | feature | P0 | 2 | S | CORE-041 | J9 | Labels show language, type and codec in plain words. |
| CORE-053 | Online subtitle search client | feature | P1 | 3 | M | CORE-020 | J9 | Search returns ranked results via the server's subtitle provider. |
| CORE-054 | Subtitle timing offset model | feature | P1 | 3 | S | CORE-050 | J9 | Offsets save per item and sync. |

### Epic CORE-E07 — Sessions, view models and handoff
Make screens behave the same on every platform.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-060 | Playback session tracking and progress reporting | feature | P0 | 1 | M | CORE-033 | J4, D8 | Progress saves at least every 10 s and on pause/stop. |
| CORE-061 | Structured playback-session log | feature | P0 | 1 | M | CORE-060 | J12, D4 | Log captures decision, route, buffering and errors with timestamps. |
| CORE-062 | Home rails view model (continue watching, next up, pinned libraries) | feature | P0 | 2 | M | CORE-031 | J4, D6 | Same rail order on all platforms; golden tests match the product spec. |
| CORE-063 | Product spec: rail and ranking rules | design | P0 | 1 | S | — | J4, D6 | Rules for each rail written and approved before CORE-062. |
| CORE-064 | Search ranking helper over local index | feature | P1 | 2 | M | CORE-031 | J14 | Typo-tolerant results from cache in ≤ 150 ms on reference laptop. |
| CORE-065 | Session handoff messages (play on another device) | feature | P1 | 3 | M | CORE-022, CORE-060 | J13 | Handoff resumes on target within 3 s on LAN. |

### Epic CORE-E08 — Downloads
Downloads finish or explain why.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-070 | Design: download rule types and states | design | P0 | 2 | S | — | J7, D15 | Rule types and every state have approved designs and copy. |
| CORE-071 | Download queue with resume and checksum verify | feature | P0 | 3 | L | CORE-030 | J7, D15 | Interrupted downloads resume; corrupt files are re-fetched. |
| CORE-072 | Rules engine (next N unwatched, season, playlist, auto-delete) | feature | P0 | 3 | M | CORE-071, CORE-070 | J7, D15 | Rules add and remove items as episodes are watched. |
| CORE-073 | Storage quotas and Wi-Fi-only policy | feature | P0 | 3 | S | CORE-071 | J7 | Downloads stop at quota and respect network policy. |
| CORE-074 | Download rendition requests to server | feature | P0 | 3 | M | CORE-042, CORE-071 | J7, D15 | Core requests a smaller or compatible rendition when needed. |
| CORE-075 | Platform background-transfer callback interface | feature | P0 | 3 | M | CORE-071 | J7 | iOS URLSession and Android WorkManager drive transfers under core control. |
| CORE-076 | Airplane-mode test suite | test | P0 | 3 | M | CORE-072 | J7, D8 | Offline watch, progress, and reconnect scenarios pass on iOS and Android. |

### Epic CORE-E09 — Errors, diagnostics and privacy
Explain every problem; send nothing without consent.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-080 | Shared error catalogue (codes, severity, fix actions) | feature | P0 | 1 | M | CORE-006 | D4 | Every surfaced error maps to a catalogue entry. |
| CORE-081 | Design: error messages for the catalogue | design | P0 | 1 | M | CORE-080 | D4 | User and admin copy approved for all P0 errors. |
| CORE-082 | Local log ring buffer | feature | P0 | 1 | S | CORE-001 | J12, D17 | Last 24 h of logs kept locally within 10 MB. |
| CORE-083 | Opt-in diagnostics bundle builder | feature | P0 | 2 | M | CORE-082, CORE-061 | J12, D17 | User previews and chooses to send a bundle; nothing sent otherwise. |
| CORE-084 | Opt-in crash reporting with symbol upload | infra | P1 | 2 | M | CORE-010, CORE-011 | D17 | Crashes symbolicate across Rust/Swift/Kotlin only when opted in. |
| CORE-085 | Privacy review of all data the core stores and sends | test | P0 | 4 | S | CORE-083 | D17, A12 | Review signed off; data inventory published. |

### Epic CORE-E10 — Quality, simulator and docs
Keep the core trustworthy as it grows.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-090 | `sim/` fake server and network-condition harness | test | P0 | 1 | M | CORE-020 | — | Scenarios run in CI without a real server. |
| CORE-091 | 50k-item library performance scenario | test | P1 | 1 | S | CORE-090, CORE-031 | D5 | Home view model ≤ 30 ms from cache with 50k items. |
| CORE-092 | Binding smoke-test apps (Swift, Kotlin) per release | test | P0 | 1 | S | CORE-010, CORE-011 | A2 | Every core release runs smoke suites on both bindings. |
| CORE-093 | Developer guide for UI teams consuming the core | docs | P0 | 1 | S | CORE-006 | — | A new app developer can call the core in under a day. |
| CORE-094 | Interface freeze for 1.0 and migration guide | docs | P0 | 5 | S | CORE-015 | — | 1.0 interface tagged; breaking-change policy published. |
