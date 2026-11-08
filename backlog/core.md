# Backlog: shared core (`CORE`)

Plan: [plans/02-shared-core.md](../plans/02-shared-core.md). Format: [program plan §8](../plans/00-program-plan.md).
Priority: `P0` must for its phase · `P1` should · `P2` could · `P3` later. Size: `S` ≤ 3 days · `M` ≤ 2 weeks · `L` ≤ 4 weeks · `XL` split first.

### Epic CORE-E01 — Foundations and spikes
Prove the core can be shared cleanly before building on it.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-001 | Set up core Rust workspace, CI, lint and test runners | infra | P0 | 0 | S | — | A2 | `cargo test` and clippy run in CI on Linux, macOS and Windows for every PR. Met on 2026-11-07: `.github/workflows/core.yml` job "test and clippy" runs clippy and `cargo test --workspace` on Linux, macOS and Windows for every pull request; the run for `main` at 37bc942 passed. |
| CORE-002 | Spike: UniFFI async + callback streams to SwiftUI and Compose | spike | P0 | 0 | M | CORE-001 | A2 | Async call, stream and error mapping work on iOS, tvOS, Android phone and Android TV; result recorded. Partly met: `spikes/core-bindings/RESULT.md` records 14 of 14 passes on the iOS and tvOS simulators and the Android phone and TV emulators; missing a run on real devices. |
| CORE-003 | Spike: HLC event-log sync convergence property tests | spike | P0 | 0 | M | CORE-001 | A5, D8 | 10,000 random runs across 3 simulated devices converge with no lost progress. Met on 2026-11-07: `core/sim/results/matrix-10000.txt` shows rows p1–p15 with the shipped rules, 3 devices, 0 diverged and 0 lost in 10,000 runs; test `shipped_rules_converge_and_lose_nothing_in_every_scenario` in `core/sim/tests/convergence.rs`. |
| CORE-004 | Spike: decision + mediainfo WASM on 2020–2021 webOS/Tizen | spike | P1 | 0 | S | CORE-001 | A2 | Module loads and runs in ≤ 100 ms on lab TVs, or a TS-port decision is recorded. Partly met: `spikes/core-wasm/RESULT.md` measured on Mac Chromium builds only; missing a run on 2020–2021 lab TVs, or a recorded TS-port decision. |
| CORE-005 | Decision: binding strategy and UniFFI version pin | decision | P0 | 0 | S | CORE-002 | A2 | Decision record merged with pinned version and upgrade policy. Partly met: `docs/adr/CORE-005-bindings.md` proposes the `=0.32.2` pin and an upgrade policy, and the pin is in `core/Cargo.toml`; missing Sean's approval (the record is a draft). |
| CORE-006 | Design public facade (Library, Playback, Downloads, Sync, Account, Diagnostics) | docs | P0 | 0 | M | CORE-005 | A2 | Facade interface reviewed by Apple, Android and desktop leads; fakes published. Partly met: draft facade in `engineering/core/07-public-facade.md` and a small real facade in `core/bindings/api`; missing review by the Apple, Android and desktop leads, and published fakes. |
| CORE-007 | Build fake implementations of every facade for UI teams | feature | P0 | 1 | M | CORE-006 | A2 | Apps can build screens against fakes with no server. Not started. |

### Epic CORE-E02 — Build and distribution
Ship the core to every platform automatically.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-010 | Build Apple XCFramework + Swift package in CI | infra | P0 | 1 | M | CORE-002 | A2 | iOS, tvOS, macOS slices build and a sample app links them in CI. Partly met: CI compiles and runs the generated Swift on macOS (`core/scripts/smoke/smoke-swift.sh`); missing the XCFramework, iOS and tvOS slices, a Swift package and a sample app. |
| CORE-011 | Build Android AAR (arm64, armv7, x86_64) in CI | infra | P0 | 1 | M | CORE-002 | A2 | AAR publishes to internal Maven; sample app on Android TV links it. Partly met: CI compiles and runs the generated Kotlin on a JVM (`core/scripts/smoke/smoke-kotlin.sh`); missing the AAR for arm64, armv7 and x86_64, internal Maven and an Android TV sample app. |
| CORE-012 | Build WASM package for decision and mediainfo | infra | P1 | 1 | S | CORE-004 | A2 | Package ≤ 300 KB gzipped, published to internal npm. Partly met: CI builds `core-wasm` and runs it in Node (`core/scripts/generate-bindings.sh`, `smoke-ts.sh`); missing a check against 300 KB gzipped and internal npm publishing. |
| CORE-013 | Expose core to Tauri as in-process commands | infra | P0 | 4 | M | CORE-006 | A2 | Desktop shell calls every facade through typed commands. |
| CORE-014 | Track binary size per target in CI | test | P1 | 1 | S | CORE-010, CORE-011 | — | CI fails if any target grows > 6 MB per architecture. Not started. |
| CORE-015 | Semver release process and changelog for the core | docs | P0 | 1 | S | CORE-006 | — | Each release has a version, changelog and migration notes. Not started. |

### Epic CORE-E03 — API client, auth and discovery
Talk to any server, anywhere, securely.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-020 | Generate typed Rust API client from the server OpenAPI spec | feature | P0 | 1 | M | CORE-001 | A3 | Client regenerates in CI when the spec changes; contract tests pass. Partly met: `core/crates/api-client` has types and operations generated from `server/openapi/openapi.json` by `core-client-gen`, and the `spec_drift` test fails on every pull request when they differ; 26 tests pass, against a loopback fake server on this Mac; missing the other 34 of the spec's 44 operations, and a TLS transport. |
| CORE-021 | Retries, backoff and timeouts policy | feature | P0 | 1 | S | CORE-020 | D4 | Requests retry idempotently with jittered backoff; policy documented. Met on 2026-11-07: `core/crates/api-client/src/retry.rs` retries only when a request can't run twice, with full-jitter backoff and `Retry-After`; policy in `core/docs/api-client.md`; tests `a_post_is_retried_only_when_the_server_refused_before_starting` and `a_timeout_retries_a_get_but_never_a_post` pass on this Mac. |
| CORE-022 | WebSocket event subscription | feature | P0 | 1 | M | CORE-020 | A3, J13 | Apps receive live progress and library events with auto-reconnect. Not started. |
| CORE-023 | Device-code login flow | feature | P0 | 1 | M | CORE-020 | A7, J3 | A TV can sign in by code; token stored via platform secure storage callback. Not started. |
| CORE-024 | Token refresh and secure storage callback interface | feature | P0 | 1 | S | CORE-023 | A7 | Expired tokens refresh silently; tokens never written to plain files. Not started. |
| CORE-025 | LAN discovery (mDNS/SSDP) | feature | P0 | 2 | M | CORE-020 | J3, D10 | Apps find servers on the LAN with no internet in ≤ 3 s. |
| CORE-026 | Cloud directory lookup (optional) | feature | P1 | 2 | S | CORE-025 | D10 | Signed-in users see their servers; lookup failure never blocks LAN use. |
| CORE-027 | Connection strategy: direct → iroh QUIC → relay | feature | P0 | 2 | L | CORE-020 | A6, D11 | Core connects behind CGNAT via hole punching or relay and reports the route used. |
| CORE-028 | Reachability and route diagnostics record | feature | P1 | 2 | S | CORE-027 | J12, D4 | Each connection attempt logs route results for the diagnostics bundle. |

### Epic CORE-E04 — Offline store and sync
Work offline, merge safely, keep "continue watching" right.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-030 | Local SQLite store with migrations | feature | P0 | 1 | M | CORE-001 | D8 | Store opens in ≤ 50 ms on reference laptop; migrations tested up and down. Partly met: `core/crates/store` is SQLite with migrations; tests `every_shipped_migration_goes_up_and_down_cleanly` and `opens_within_50_ms_when_full` in `core/crates/store/tests/sqlite.rs`; missing a named reference laptop to time it on. |
| CORE-031 | Metadata cache with cache-first reads | feature | P0 | 1 | M | CORE-030, CORE-020 | J4, D5 | Home and details render from cache before network returns. Not started. |
| CORE-032 | Image cache index and eviction policy | feature | P1 | 2 | S | CORE-030 | D5 | Image cache stays under the configured cap with LRU eviction. |
| CORE-033 | HLC event log and offline queue | feature | P0 | 1 | L | CORE-003, CORE-030 | A5, D8 | Offline progress edits persist and push on reconnect. Met on 2026-11-07: `core/crates/sync` has the HLC, event log and queue; test `offline_edits_survive_a_restart_and_push_on_reconnect` in `core/crates/sync/tests/engine.rs`, plus SQLite runs in `core/sim/results/matrix-sqlite-10000.txt`. |
| CORE-034 | Per-field merge rules (progress, watched, ratings, playlists) | feature | P0 | 1 | M | CORE-033 | A5, D8 | Rules documented; property tests prove convergence per field. Met on 2026-11-07: rules in `core/docs/sync-rules.md` section 4; per-field property tests in `core/sim/tests/properties.rs` (progress, watched, rating, track, Continue Watching removal, play count, playlists). |
| CORE-035 | Sync conflict surfacing for user-visible conflicts | feature | P2 | 3 | S | CORE-034 | D8 | Rare visible conflicts emit an event with designed copy. |
| CORE-036 | Clock-skew and long-offline test scenarios | test | P0 | 1 | S | CORE-033 | D8 | ±10 min skew and 30-day offline scenarios pass in `sim/`. Met on 2026-11-07: test `ten_minute_skew_and_thirty_days_offline_pass` in `core/sim/tests/convergence.rs`, and row p1 in `core/sim/results/matrix-10000.txt`. |

### Epic CORE-E05 — Playback decision and media info
One brain that decides how every file plays and explains why.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-040 | Device capability profile schema | feature | P0 | 1 | M | CORE-006 | D1, D2, D3 | Schema covers codecs, profiles, HDR/DV, audio passthrough, subtitles, containers, bitrate. Met on 2026-11-07: `core/crates/capabilities/src/lib.rs` covers codecs and profiles (bit depth, level), HDR and DV profiles, passthrough, subtitle formats, containers and max bitrate. |
| CORE-041 | Mediainfo crate: codec strings, HDR and DV profile detection | feature | P0 | 1 | M | CORE-001 | D2 | Detects DV 5/7/8.x/10, HDR10+, HLG on the reference library with 100% accuracy. Partly met: `core/crates/mediainfo` detects DV 5, 7, 8.1 and 8.4, HDR10+ and HLG on every file in `core/crates/mediainfo/tests/reference_library.rs`; codec strings match ffprobe's own on all 65 library streams that have one (`codec_strings_match_ffprobe_on_every_library_stream`), and DV gets its HLS supplemental string (`dolby_vision_codec_strings_on_the_library`); a DV profile on the wrong codec is not believed (`a_dolby_vision_profile_on_the_wrong_codec_is_not_believed`, and the wrong rule `BelieveDvProfileOnWrongCodec` is caught); missing a DV profile 10 file and a real profile 7 file. |
| CORE-042 | Decision engine: direct play / direct stream / transcode per stream | feature | P0 | 1 | L | CORE-040, CORE-041 | A1, D1 | Never transcodes video when only audio or container is the issue. Met on 2026-11-07: `core/crates/decision`; tests `never_transcodes_video_when_only_audio_or_container_is_the_issue` (`tests/hand_worked.rs`) and `awkward_containers_and_audio_never_touch_the_picture` (`tests/properties.rs`). |
| CORE-043 | Decision reason codes and alternatives | feature | P0 | 1 | M | CORE-042 | D4, J5 | Every plan returns reason codes and user-pickable alternatives. Met on 2026-11-07: `core/crates/decision/src/reason.rs`; test `every_plan_has_reasons_and_online_plans_have_alternatives` in `tests/properties.rs`; each alternative carries a `UserChoice`. |
| CORE-044 | Dolby Vision profile 7 → 8.1 rewrite path in decisions | feature | P0 | 2 | S | CORE-042 | D2 | Decision selects server rewrite when device supports 8.1 but not 7. Met on 2026-11-07: `picture_for_dv` in `core/crates/decision/src/engine.rs`; tests `profile_7_rewrite_depends_on_what_the_device_claims` and `dolby_vision_table_section_6` (`tests/hand_worked.rs`); the wrong rules `PassThroughP7` and `RewriteP7Always` are caught. |
| CORE-045 | Owner and user policy inputs (bitrate caps, transcoding setting) | feature | P0 | 1 | S | CORE-042 | J6, R5 | Remote caps and the transcoding setting change the plan as specified; nothing prompts the viewer. Met on 2026-11-07: `Policy` and `TranscodeSetting` in `core/crates/decision/src/plan.rs`; tests `owner_and_user_policy` and `transcoding_is_a_silent_setting` (`tests/hand_worked.rs`) and `only_a_stop_presents_anything` (`tests/properties.rs`). |
| CORE-046 | Decision golden-test table from reference library × device matrix | test | P0 | 1 | M | CORE-042 | D1 | Golden table reviewed by playback specialists; runs in CI. Partly met: golden tables in `core/crates/decision/tests/golden/` run in CI through `tests/golden.rs`; missing a recorded review by playback specialists. |
| CORE-047 | Design: plain-language strings for every reason code | design | P0 | 1 | M | CORE-043 | D4 | Each code has user and admin text approved by design in English. Not started. |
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
| CORE-060 | Playback session tracking and progress reporting | feature | P0 | 1 | M | CORE-033 | J4, D8 | Progress saves at least every 10 s and on pause/stop. Partly met: `PlaybackSession` in `core/crates/sync/src/session.rs` saves at least every 10 s while playing and on pause and stop, through the sync engine; tests in `core/crates/sync/tests/session.rs`, including 5,000 random players. Met in the core on 2026-11-07: apps drive it across the boundary with `Action::Player` (started, tick, seeked, paused, resumed, stopped, stalled, stall ended) and `Action::PlayerFailed`, and each save goes through the sync engine. One session runs at a time, reports for another item are ignored, and screens hear about a change only when progress saved. Tests in `core/bindings/api/src/facade.rs`, such as `player_ticks_save_progress_every_ten_seconds_through_the_sync_engine` and `starting_another_item_stops_the_first_and_saves_where_it_was`. `core-abi` is 1.5. Swift and TypeScript on WebAssembly print the same on this Mac; Kotlin is left to CI. No app calls it yet. |
| CORE-061 | Structured playback-session log | feature | P0 | 1 | M | CORE-060 | J12, D4 | Log captures decision, route, buffering and errors with timestamps. Partly met on 2026-11-07: each playback session writes timed lines to the local log ring (`core/crates/diagnostics/src/session.rs`), all under one session id: start, the plan chosen with its reason codes, each switch to a new plan, seeks, pauses, stalls with how long they took, errors with their catalogue code, and the stop. Ticks write nothing. No line names the item, so no title, path or address can reach it, and the ring blanks tokens. Tests: `the_session_log_tells_the_whole_story_under_one_id` and `a_failure_saves_the_position_and_logs_only_a_catalogue_code` in `core/bindings/api/src/facade.rs`. Missing: the route (direct, relay and so on), which waits for the connect code, and the 2-second samples from core/02 section 9.1. |
| CORE-062 | Home rails view model (continue watching, next up, pinned libraries) | feature | P0 | 2 | M | CORE-031 | J4, D6 | Same rail order on all platforms; golden tests match the product spec. |
| CORE-063 | Product spec: rail and ranking rules | design | P0 | 1 | S | — | J4, D6 | Rules for each rail written and approved before CORE-062. Not started. |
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
| CORE-080 | Shared error catalogue (codes, severity, fix actions) | feature | P0 | 1 | M | CORE-006 | D4 | Every surfaced error maps to a catalogue entry. Met on 2026-11-07: `core/crates/errors` lists 87 codes, each with severity, retry flag, fix action and audience; it covers the core's own 3, one for each kind of the API client's `ApiError`, and every problem, field, job and advice code the server sends. The `server_drift` test reads `server/openapi/openapi.json` and the server's source, and fails when the server gains a code the catalogue doesn't have. The bindings' `ErrorCode` and `FixAction` are expanded from the same list, and `describeError` looks a code up; Swift and TypeScript print the same on this Mac, and Kotlin is left to CI. |
| CORE-081 | Design: error messages for the catalogue | design | P0 | 1 | M | CORE-080 | D4 | User and admin copy approved for all P0 errors. Not started. |
| CORE-082 | Local log ring buffer | feature | P0 | 1 | S | CORE-001 | J12, D17 | Last 24 h of logs kept locally within 10 MB. Partly met: `core/crates/diagnostics` has `LogRing`, which keeps the last 24 h within 10 MB, cuts long lines and blanks tokens; tests pass on this Mac. The facade now writes every `CoreError` it returns into a `LogRing`, with its catalogue code (tests `errors_from_calls_are_written_to_the_log_ring` and `the_log_blanks_tokens_and_survives_a_restart` in `core/bindings/api/src/facade.rs`). `logs_json_lines` and `restore_logs` let a host keep it across restarts, and since 2026-11-07 they are facade calls in Swift, Kotlin and TypeScript (`core-abi` 1.5; Swift and TypeScript checked on this Mac, Kotlin left to CI). Missing: a host that actually saves it. |
| CORE-083 | Opt-in diagnostics bundle builder | feature | P0 | 2 | M | CORE-082, CORE-061 | J12, D17 | User previews and chooses to send a bundle; nothing sent otherwise. |
| CORE-084 | Opt-in crash reporting with symbol upload | infra | P1 | 2 | M | CORE-010, CORE-011 | D17 | Crashes symbolicate across Rust/Swift/Kotlin only when opted in. |
| CORE-085 | Privacy review of all data the core stores and sends | test | P0 | 4 | S | CORE-083 | D17, A12 | Review signed off; data inventory published. |

### Epic CORE-E10 — Quality, simulator and docs
Keep the core trustworthy as it grows.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-090 | `sim/` fake server and network-condition harness | test | P0 | 1 | M | CORE-020 | — | Scenarios run in CI without a real server. Met on 2026-11-07, on this Mac: `core/sim` fakes the sync server; `core/sim/server` (`core-sim-server`) fakes the API server for the 10 calls the client covers, with answers built from the examples in `server/openapi/openapi.json` and checked against it as they're sent. It has 7 scenarios (signed in, token expired, token revoked, empty server, empty library, server busy with `Retry-After`, and a `200` unplayable answer) and seeded network conditions (latency, jitter, drops, stalls, cut-off bodies, a hanging server). The API client's tests now use it instead of their own fake; test `the_fake_covers_exactly_what_the_client_covers` fails when the two drift. 16 tests in the crate and 16 in `core/crates/api-client/tests/scenarios.rs` pass; CI runs them with `cargo test --workspace`, not yet seen there. Write-up in `core/docs/sim-server.md`. Not covered yet: the other calls in the spec, server restart and clock skew. |
| CORE-091 | 50k-item library performance scenario | test | P1 | 1 | S | CORE-090, CORE-031 | D5 | Home view model ≤ 30 ms from cache with 50k items. Not started. |
| CORE-092 | Binding smoke-test apps (Swift, Kotlin) per release | test | P0 | 1 | S | CORE-010, CORE-011 | A2 | Every core release runs smoke suites on both bindings. Partly met: Swift, Kotlin and TS smoke scripts run on every pull request in the `bindings` CI job (`core/scripts/smoke/`); missing smoke apps and a release step that runs them. |
| CORE-093 | Developer guide for UI teams consuming the core | docs | P0 | 1 | S | CORE-006 | — | A new app developer can call the core in under a day. Not started. |
| CORE-094 | Interface freeze for 1.0 and migration guide | docs | P0 | 5 | S | CORE-015 | — | 1.0 interface tagged; breaking-change policy published. |

### CORE-E11 — Planning set v2 (2026-10-29): runtime, bindings and shared crates
Goal: one headless core drives every screen through one generated binding surface.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-095 | Spike: headless runtime loop drives one screen on SwiftUI, Compose and Solid | spike | P0 | 0 | M | CORE-002 | A2, E1, engineering/core/01-app-core.md | Home view-state from a fake server renders on tvOS, Android TV and browser from one `update` implementation; result recorded. Partly met: `spikes/core-runtime/RESULT.md` shows one `update` drew the same home screen on the tvOS simulator, the Android TV emulator and Chromium, from a fake server; missing a run on real devices. |
| CORE-096 | Define `bindings/api` single interface crate with generators for UniFFI, WASM and Tauri | infra | P0 | 0 | M | CORE-005 | A2, E2, engineering/core/01-app-core.md | Swift, Kotlin and TS types generate from one crate in CI; no hand-written binding files exist. Met on 2026-11-07: one crate, `core/bindings/api`, and `core/scripts/generate-bindings.sh`; the CI `bindings` job generates and compiles Swift, Kotlin and TS, and nothing generated is committed. |
| CORE-097 | Spike: full and `tv-lite` WASM core on webOS 6, Tizen 6 and Vega stick | spike | P0 | 0 | M | CORE-004, CORE-095 | A2, D5, engineering/core/01-app-core.md | `tv-lite` loads in ≤ 400 ms cold and stays ≤ 24 MB on lab sets, or the TS-port fallback is recorded. Partly met: `spikes/core-wasm/RESULT.md` measured `tv-lite` on Mac Chromium builds; missing webOS 6, Tizen 6 and Vega stick runs, or a recorded TS-port fallback. |
| CORE-098 | `screens` crate: view-state models for GP-1…GP-10 screens | feature | P0 | 1 | L | CORE-095, CORE-063 | J4, D6, engineering/core/01-app-core.md | Every golden-path screen has a view-state, fake and golden snapshot reviewed by design. Not started. |
| CORE-099 | Measure core size and heap per surface build | test | P0 | 1 | S | CORE-096 | engineering/core/01-app-core.md | Table in core/01 §9 filled with measured values; CI tracks them per target. Not started. |
| CORE-100 | Binding conformance suite across Swift, Kotlin, WASM and Tauri | test | P0 | 1 | M | CORE-096, CORE-092 | A2, engineering/core/01-app-core.md | One scripted scenario yields identical view-state snapshots on every binding in CI. Partly met: CI runs one script on Swift, Kotlin and TS on WASM and compares the output (step "All three must print the same"); missing Tauri in that comparison. |
| CORE-101 | CI ABI-diff gate on `bindings/api` | infra | P0 | 1 | S | CORE-096 | E14, engineering/core/01-app-core.md | A breaking change without a MAJOR `core-abi` bump fails the build. Partly met: a `CORE_ABI` version is in `core/bindings/api/src/lib.rs`; missing the CI ABI-diff gate. |
| CORE-102 | `nav` crate: routes, back semantics and deep-link parser | feature | P0 | 1 | M | CORE-098 | J4, J13, engineering/core/01-app-core.md | Every deep link from Top Shelf, Engage, App Links and webOS launch params resolves to the same route in tests. Not started. |
| CORE-103 | `flags` crate with surface declarations and server-feature negotiation | feature | P0 | 1 | S | SRV-024 | A12, engineering/core/01-app-core.md | A feature disabled by surface, server or owner disappears from view-state on every surface; no cloud call made. Not started. |
| CORE-104 | `i18n` crate: Fluent source → core formatting + generated platform string files | infra | P0 | 1 | M | — | D4, engineering/core/01-app-core.md | One `.ftl` change updates Swift, Kotlin and TS strings in CI; reason strings format identically on all bindings. Not started. |
| CORE-105 | `media-browse` feed for launchers, widgets and car | feature | P1 | 2 | M | CORE-062 | J4, J8, engineering/core/01-app-core.md | Top Shelf, Engage/Watch Next, Fire TV rows and CarPlay read one feed; golden test covers order and limits (Engage max 5). |
| CORE-106 | Car browse profile on the media-browse feed (depth, paging, short titles) | feature | P1 | 3 | S | CORE-105, APL-131, AND-090 | J8, D16, engineering/surfaces/car-audio.md | CarPlay and Android Auto trees are ≤ 2 levels, first page served from local DB in ≤ 1 s. |

### CORE-E12 — Planning set v2 (2026-10-29): player, capabilities and session timeline
Goal: pick the right engine and output for each file, recover from failures, and explain every stall.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-107 | Extend capability schema with display, audio output, engines and provenance | feature | P0 | 1 | M | CORE-040 | D1, D2, D3, engineering/core/02-playback-core.md | Schema carries tri-state facts with source and the `CastReceiver` / `AirPlayReceiver` device classes with their fixed limits; Apple, Android, browser, TV-web and receiver probes fill it in the golden fixtures. Partly met: tri-state facts with source, and `CastReceiver` and `AirPlayReceiver` with fixed limits, in `core/crates/capabilities/src/lib.rs`; missing real Apple, Android, browser, TV-web and receiver probes (the golden devices come from documents). |
| CORE-108 | Model tables and precedence rules (user > table > probe; table wins on TV web) | feature | P0 | 2 | M | CORE-107, TVW-034, AND-064 | D1, engineering/core/02-playback-core.md | Table rows for every lab device; precedence unit-tested; conflicting override warns once. |
| CORE-109 | Engine rules table and per-file engine choice | feature | P0 | 2 | M | CORE-042, CORE-107 | D1, J5, engineering/core/02-playback-core.md | Golden tests pick the expected engine for each reference file on each surface family. |
| CORE-110 | `player` crate: engine-agnostic state machine and OSD view-state | feature | P0 | 2 | L | CORE-060, CORE-098 | J4, J9, engineering/core/02-playback-core.md | All invariants in core/02 §8.1 pass in `sim/` with fake engine and display. |
| CORE-111 | Engine fallback in the player state machine | feature | P0 | 2 | S | CORE-109, CORE-110 | D4, engineering/core/02-playback-core.md | Forced engine failure resumes on the next engine within 3 s at the same position with `ENGINE.FALLBACK`. |
| CORE-112 | Display request and restore invariant with fake `DisplayCaps` | test | P0 | 2 | S | CORE-110 | D3, engineering/core/02-playback-core.md | Every exit path (stop, error, background, crash recovery) restores the menu mode in tests. |
| CORE-113 | Apple audio route rules (MAT via AVFoundation; TrueHD options A/B/C) | feature | P0 | 2 | S | APL-001, APL-011 | D3, engineering/core/02-playback-core.md | Decision picks the AVFoundation-capable engine for E-AC-3 Atmos; option B/C hidden unless enabled by flag. |
| CORE-114 | Shared session timeline schema (client + server) | feature | P0 | 1 | M | CORE-061, SRV-150 | J12, E15, engineering/core/02-playback-core.md | Client and server events merge by correlation ID in the admin view for a scripted session. Not started. |
| CORE-115 | Stall cause classifier with evidence | feature | P1 | 2 | M | CORE-114, SRV-151 | J12, D4, engineering/core/02-playback-core.md | Scripted stalls in `sim/` (network, transcode, relay, disk, decoder) are labelled correctly ≥ 90% of runs. |
| CORE-116 | Reason-code catalogue v1 with draft copy keys | docs | P0 | 1 | S | CORE-043 | D4, engineering/core/02-playback-core.md | Every code in core/02 §3.3 has a key, severity and owner; CORE-047 picks up copy. Partly met: every code has a key and severity in `core/crates/decision/src/reason.rs`, checked by `every_code_in_the_plan_exists_and_every_code_is_reached`; missing an owner per code. |

### CORE-E13 — Planning set v2 (2026-10-29): storage, identity and networking
Goal: the core survives purgeable storage and WASM hosts, and handles permissions, TLS modes and server states the same way everywhere.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-117 | tvOS purgeable-cache mode with persisted event journal | feature | P0 | 2 | M | CORE-030, CORE-033 | D8, E12, engineering/core/03-data-sync-offline.md | After a forced Caches purge, pending events push and home rebuilds within the tvOS home budget. |
| CORE-118 | KV store backend over IndexedDB for WASM builds | feature | P0 | 1 | M | CORE-030 | D8, engineering/core/03-data-sync-offline.md | All store repositories pass the same test suite on SQLite and KV backends. Not started. |
| CORE-119 | Cross-backend sync convergence scenario | test | P0 | 1 | S | CORE-118, CORE-003 | A5, engineering/core/03-data-sync-offline.md | Identical event scripts give identical playstate on SQLite and KV backends. Partly met: SQLite matches the memory store seed for seed (`sqlite_gives_the_same_outcome_as_memory_seed_for_seed` in `core/sim/tests/convergence.rs`); missing the KV backend. |
| CORE-120 | Idempotent, compacted offline queue with size warning | feature | P0 | 1 | S | CORE-033 | D8, engineering/core/03-data-sync-offline.md | Retried pushes never double-apply; redundant updates on one item push as one; warning at 80% cap. Met on 2026-11-07: tests `a_retried_push_counts_a_play_once`, `ten_rising_reports_push_as_one_and_a_rewind_keeps_both_points` and `the_queue_warns_at_80_percent_after_compaction` in `core/crates/sync/tests/engine.rs`. |
| CORE-121 | Machine-readable data inventory feeding store privacy forms | docs | P0 | 3 | S | CORE-085 | A12, D17, engineering/core/03-data-sync-offline.md | Inventory generates Apple privacy manifest entries and Play data-safety answers. |
| CORE-122 | Local-network permission hooks in `NetworkAccess` (iOS, macOS, Android API 37) | feature | P0 | 2 | S | CORE-025 | J3, D10, engineering/core/04-identity-pairing-networking.md | Discovery explains and requests permission on each platform; denial falls back to QR/directory with a plain message. |
| CORE-123 | TLS mode detection and "what won't work" messages | feature | P0 | 1 | S | SRV-121 | E9, D11, engineering/core/04-identity-pairing-networking.md | Core reports TLS mode per server; admin and member copy lists affected surfaces when option A is off. Not started. |
| CORE-124 | Remote-control and take-over protocol in `remote` crate | feature | P0 | 3 | M | SRV-023, CORE-110 | J13, engineering/core/04-identity-pairing-networking.md | Phone drives TV focus in < 100 ms on LAN; take-over resumes in ≤ 3 s with one Continue Watching position. |
| CORE-125 | OS-user → profile mapping via `Lifecycle` (tvOS, Google TV) | feature | P1 | 2 | S | SRV-030, CORE-062 | J4, J10, engineering/core/04-identity-pairing-networking.md, experience/01-golden-path-tv.md | Switching the OS user (tvOS, Google TV) switches profile silently; when the signal is missing, the last profile and the avatar flow still work. |
| CORE-126 | Server-state model for clients (the §S12 states) | feature | P0 | 2 | M | CORE-025, CORE-027 | S12, D10, experience/05-roles-and-server-journeys.md | Every client renders each §S12 state from one core enum with shared strings. |

### CORE-E14 — Planning set v2 (2026-10-29): adapter contract and conformance
Goal: surface adapters and golden paths are tested the same way on every surface.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-127 | Publish adapter contract v0 for surface teams | docs | P0 | 0 | S | CORE-006 | A2, engineering/core/05-surface-adapter-contract.md | Generated Swift/Kotlin/TS interfaces published with this document; surface plans reference them. Partly met: adapter contract v0 described in `engineering/core/05-surface-adapter-contract.md` and `07-public-facade.md`, and facade bindings generate in CI; missing generated adapter interfaces published with the document, and surface plans that point to them. |
| CORE-128 | Adapter contract test suites for all 16 interfaces | test | P0 | 1 | L | CORE-096 | A2, engineering/core/05-surface-adapter-contract.md | Each interface has a suite and a fake; a reference implementation passes on one Apple, one Android and one web build. Not started. |
| CORE-129 | `TelemetrySink` local-only default with opt-in routing to user's server | feature | P0 | 2 | S | CORE-082 | A12, D17, engineering/core/05-surface-adapter-contract.md | With no opt-in, no network request carries telemetry (verified by proxy test); opt-in routes to the user's server. |
| CORE-130 | Adapter `capabilities()` dump in support bundle | feature | P1 | 2 | S | CORE-083 | J12, engineering/core/05-surface-adapter-contract.md | Support bundle lists every adapter's capabilities and the caps report for the session. |
| CORE-131 | Surface-neutral golden-path script runner with per-surface drivers | test | P0 | 1 | L | CORE-098 | J3, J4, J13, engineering/core/06-conformance-and-quality.md | GP-1…GP-10 scripts run on web in Phase 1 and on tvOS and Android TV in Phase 2 from one script set. Not started. |
| CORE-132 | Per-release human check sheet for picture, sound and accessibility | test | P0 | 2 | S | PGM-020 | D2, D3, engineering/core/06-conformance-and-quality.md | Signed checklist exists for each Tier 1 surface release candidate. |
| CORE-133 | Lab performance budget runner with 10% regression gate | test | P0 | 2 | M | PGM-020 | D5, engineering/core/06-conformance-and-quality.md | Budgets in core/06 §5 measured nightly on lowest lab device; regression > 10% fails the release job. |
| CORE-134 | Reference media manifests with ground-truth facts | test | P0 | 1 | M | PGM-021 | D2, engineering/core/06-conformance-and-quality.md | Every reference file has a manifest; `mediainfo` accuracy test reads them. Met on 2026-11-07: `research/reference-media/manifest.csv` has a row of expected facts per file, read by `facts_match_the_manifests_expected_column` (`core/crates/mediainfo/tests/reference_library.rs`) and `every_manifest_row_is_accounted_for` (`core/crates/decision/tests/golden.rs`). |
| CORE-135 | Experience invariants EX-1 … EX-8 as golden tests in the core | test | P0 | 1 | M | CORE-062, CORE-136 | D6, D8, experience/00-experience-plan.md | Golden tests fail if any surface build changes row order, destinations, strings or notice levels. Not started. |

### CORE-E15 — Planning set v2 (2026-10-29): experience behaviours
Goal: the core owns the shared behaviours the experience set asks for, so every surface gets them for free.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-136 | Return a level (Recorded, Subtitle error or Stop) and reason with every playback decision | feature | P0 | 1 | M | CORE-040 | J5, D4, experience/01-golden-path-tv.md | Every decision in the reference-library test carries a level and a plain-language reason key. Met on 2026-11-07: every reason has a code and a severity (Admin or Diagnostic, SubtitleError, Blocking) in `core/crates/decision/src/reason.rs`; tests `every_plan_has_reasons_and_online_plans_have_alternatives` and `only_codes_that_stop_playback_are_presented` run over the golden library. |
| CORE-137 | "Ask who's watching on launch" rule per device | feature | P1 | 2 | S | CORE-125 | J4, experience/01-golden-path-tv.md | Default on for 3+ profiles, off otherwise; overridable per device. |
| CORE-138 | Device "shared" flag that turns on the profile picker on phones, tablets and computers | feature | P1 | 3 | S | CORE-137 | J4, J10, experience/03-surface-variances.md | Picker and child locks behave as on TV when the flag is on; off by default on phones. |
| CORE-139 | "Hide mature artwork on this TV" device setting | feature | P2 | 2 | S | SRV-036 | J10, R6, experience/01-golden-path-tv.md | Items above the chosen rating show a title card on Home and rows. |
| CORE-140 | Move the current session to another profile | feature | P2 | 2 | S | CORE-125 | J4, experience/01-golden-path-tv.md | Progress after the switch saves to the new profile; earlier progress stays. |
| CORE-141 | "Play on" target resolver: take-over, AirPlay or Cast | feature | P1 | 3 | M | CORE-065, APL-092, AND-096 | J13, X4, experience/04-journeys-by-surface.md | Lab matrix picks the right mechanism in 100% of combinations; label shown. |
| CORE-142 | Shared limitation strings for the stream panel | feature | P0 | 2 | S | WEB-056 | J5, D4, experience/04-journeys-by-surface.md | Every per-surface limitation in §4 J5 has one core string used on all surfaces. |
| CORE-143 | Download rules per device + profile with "copy rule" offer | feature | P0 | 3 | S | CORE-070 | J7, X5, experience/04-journeys-by-surface.md | Tablet offers, never auto-applies, a rule set on the phone. |
| CORE-144 | "Progress not yet synced from [device]" indicator | feature | P2 | 3 | S | CORE-033, SRV-160 | D8, X5, experience/04-journeys-by-surface.md | Indicator appears when a device holds a download but has sent no events for 24 h. |
| CORE-145 | Profile switch from phone to TV ("Put the TV on…") | feature | P2 | 3 | S | SRV-023 | X6, J10, experience/04-journeys-by-surface.md | Parent switches the TV to a child profile from the phone in ≤ 2 s on LAN. |

### CORE-E16 — Spike findings (2026-11-03): UniFFI bindings
Goal: carry the CORE-002 findings into the real core.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-146 | Generate a Swift cancel wrapper for every cancellable core call | feature | P0 | 1 | S | CORE-096 | spikes/core-bindings/RESULT.md | Cancelling a Swift task stops the Rust work on every cancellable call; a test fails if UniFFI behaviour changes. Not started. |
| CORE-147 | Panic hook that sends Rust panics to the core's logs | feature | P1 | 1 | S | CORE-001 | spikes/core-bindings/RESULT.md | A deliberate panic appears in the diagnostics log with its location on every surface. Not started. |

### CORE-E17 — Spike findings (2026-11-04): sync, runtime and WASM

Goal: carry the CORE-003, CORE-095 and CORE-097 findings into the real core.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-148 | Decide and write the Start over reset rule | decision | P0 | 0 | S | CORE-003 | spikes/core-sync/RESULT.md, DR-52 | Rule chosen by Sean; the property test shows no truly later progress lost at any clock skew. Partly met: reset rule DR-52 is written in `core/docs/sync-rules.md` section 3 as Claude's working call, and sim rows p1–p15 lose no progress at any tested skew. Both rules are built; rule B ships, and `START_OVER_RULE` in `core/crates/sync/src/rules.rs` is the one line that swaps them. Tests in `core/crates/sync/tests/start_over_rules.rs` show rule B loses no truly later progress at any of 511 skews up to a year, and rule A loses it when a clock runs slow; sim rows r1–r3 show rule A converges with every other shipped rule. Missing Sean's choice. |
| CORE-149 | Sync rules spec: one source for every merge rule | docs | P0 | 1 | S | CORE-148 | spikes/core-sync/RESULT.md | Tech-stack §4.12 conflict resolved; covers tie-break, unique event IDs, arrival cursor and HLC layout. Met on 2026-11-07: `core/docs/sync-rules.md` covers tie-break, unique event IDs, the arrival cursor and the HLC layout; tech-stack section 4.12 points to it. |
| CORE-150 | Table of user actions to sync events | docs | P0 | 1 | S | CORE-148 | spikes/core-sync/RESULT.md | Start over, Play again, rewind and Mark unwatched each have a defined effect on position and watched. Met on 2026-11-07: action table in `core/docs/sync-rules.md` section 6, with tests in `core/crates/sync/tests/engine.rs` for Start over, Play again, Mark unwatched and rewind. The table is still a working call. |
| CORE-151 | Clock sanity limit and recovery | feature | P0 | 1 | S | CORE-149 | spikes/core-sync/RESULT.md | A device a year ahead cannot move healthy devices' clocks; recovery path documented. Met on 2026-11-07: test `a_year_ahead_device_cannot_move_a_healthy_clock` in `core/crates/sync/tests/engine.rs` and `core/sim/tests/convergence.rs`; recovery in `core/docs/sync-rules.md` section 7. |
| CORE-152 | Keep the HLC through cache purges | feature | P1 | 1 | S | CORE-149 | spikes/core-sync/RESULT.md | Clock order holds after a tvOS purge while offline; extends CORE-117. Partly met: simulated purges keep clock order (`clock_order_holds_through_purges`, `a_purge_keeps_the_clock_and_the_queue`); missing a real tvOS purge and CORE-117's journal. |
| CORE-153 | Rule for default focus when a list changes | feature | P1 | 1 | S | CORE-095 | spikes/core-runtime/RESULT.md | Default focus is in view-state and tested on tvOS, Android TV and web; surfaces no longer differ. Not started. |
| CORE-154 | Per-binding snapshot budget with a CI check | test | P1 | 1 | S | CORE-095 | spikes/core-runtime/RESULT.md | A 100-card screen has a budget per binding, checked in CI; docs say when to read off the main thread. Not started. |
| CORE-155 | CI check of WASM features against the TV engine floor | test | P0 | 1 | S | CORE-097 | spikes/core-wasm/RESULT.md | Build uses target-cpu=mvp and bans --all-features; CI fails if a binary needs a feature Chromium 76 lacks. Not started. |
| CORE-156 | Bounded search index for tv-lite | feature | P1 | 1 | M | CORE-097 | spikes/core-wasm/RESULT.md | A 50,000-item library stays inside the tv-lite 24 MB limit on a lab TV, or a limit is documented. Not started. |
| CORE-157 | Decide whether Start over and Mark unwatched leave Continue Watching | decision | P1 | 1 | S | CORE-150 | core/docs/sync-rules.md | Rule recorded in the sync rules; today the item stays, at position 0. Partly met: today's behaviour (the item stays, at position 0) is written in `core/docs/sync-rules.md` section 6; missing the decision. |
| CORE-158 | Agree the sync push and pull wire format with the server | docs | P0 | 1 | S | CORE-149, SRV-090 | core/docs/sync-rules.md | One written format; client and server tests share its examples. Not started. |
| CORE-159 | Add a SyncNow action and real network push and pull to the facade | feature | P0 | 1 | M | CORE-158, CORE-020 | core/docs/sync-rules.md | A device syncs with a running server through the facade, in a test. Not started. |
| CORE-160 | Detect FEL and MEL by reading Dolby Vision frame metadata | feature | P1 | 1 | M | CORE-041 | core/crates/mediainfo | A profile 7 file reports FEL or MEL; ffprobe alone reports Unknown today. Not started. |
| CORE-161 | Wire the SQLite store into the app facade | feature | P0 | 1 | S | CORE-030, CORE-096 | core/crates/store | An app using the facade keeps offline edits through a reopen; the WASM build stays free of SQLite. Not started. |
| CORE-162 | Error state for subtitles that can't be shown | feature | P0 | 1 | S | CORE-136 | DR-58 | A subtitle track that can't be shown is marked with an error and the reason in the plan; the film keeps playing; the UI can offer other tracks and connected services, and can always offer turning subtitles off, so the error is never a dead end. Met on 2026-11-07: tests `a_wanted_subtitle_is_shown_or_has_an_error_and_never_stops_the_film`, `every_subtitle_error_offers_turning_subtitles_off` and `connecting_a_service_changes_only_the_offers` (`core/crates/decision/tests/properties.rs`), golden table `tests/golden/subtitle_errors.csv`, and facade test `a_subtitle_error_crosses_the_boundary_and_the_film_still_plays`. |
| CORE-163 | Unknown-screen rule for HDR | feature | P0 | 1 | S | CORE-042, CORE-164 | spikes/colour-scenarios/RESULT.md | HDR10 isn't sent blind unless no converter exists; profile 5 never sends its raw base layer; property test across the golden table. Met on 2026-11-07: test `hdr10_is_never_sent_blind_and_profile_5_is_never_raw` in `core/crates/decision/tests/properties.rs`; the wrong rules `SendHdr10Blind` and `P5RawWhenNoConverter` are caught. |
| CORE-164 | Capability fact: the chain converts HDR for SDR screens | feature | P0 | 1 | S | CORE-040 | spikes/colour-scenarios/RESULT.md | Per-platform fact stays Unknown until the device check passes. Met on 2026-11-07: fact `converts_hdr_for_sdr`, Unknown by default, in `core/crates/capabilities/src/lib.rs`; test `no_device_claims_the_chain_converts`. |
| CORE-165 | Mediainfo records primaries, matrix and range | feature | P0 | 1 | S | CORE-041 | spikes/colour-scenarios/RESULT.md | Colour fields reach the decision; profile 5 is decided from the Dolby Vision profile, never frame tags. Met on 2026-11-07: primaries, matrix and range are recorded in `core/crates/mediainfo/src/ffprobe.rs` (test `primaries_matrix_and_range_are_recorded_and_never_guessed`) and used in `core/crates/decision/src/engine.rs`; profile 5 is decided from the DV profile (`tests/hand_worked.rs`). |
| CORE-166 | Run the colour checks in CI | test | P1 | 1 | S | CORE-001 | spikes/colour-scenarios/RESULT.md | Published-value maths, controls and verdicts run in CI with no real media. Partly met: the core's colour property tests run in CI through `cargo test`; missing the spike's published-value maths and controls (`spikes/colour-scenarios/check_maths.py`) in CI. |
| CORE-167 | Subtitle settings model with connected services | feature | P1 | 3 | M | CORE-053, CORE-162 | DR-58 | Settings list connected subtitle services and their abilities; every surface reads one model. |
| CORE-168 | Teach the engine what encoders really do | feature | P0 | 1 | S | CORE-042, SRV-071 | spikes/server-transcode/RESULT.md | Per-encoder bit depth, a tone-map field and a real-time size limit; `today()` is a test floor; HLG tone-maps on SDR screens. Partly met: `ServerAbilities::today()` exists as a test floor, used by `tests/golden/today.csv`; missing per-encoder bit depth, a tone-map field, a real-time size limit and an HLG-on-SDR tone-map check. |
