# Core 06 — Conformance and quality

_Status: plan for review. Nothing is built. Written 2026-10-29._
_Extends [plans/00 §7](../../plans/00-program-plan.md) and [plans/02 §5.8](../../plans/02-shared-core.md). Backlog: CORE-046, CORE-090–092, PGM-020–022, SRV-201/203, AND-112, DSK-071._

## 1. The answer first

Parity is only real if it is **tested the same way on every surface**.
We test in four layers, from fastest to slowest:
1. **Core tests** on a laptop: pure state updates, decision golden tables, sync properties, binding conformance.
2. **Adapter contract tests** on each surface build: does this surface's `PlayerEngine`, `DisplayCaps` and the rest behave as the contract says?
3. **Golden-path acceptance tests** per surface (GP-1…GP-10), scripted, on lab devices, against the same reference server and media.
4. **Human checks** for what scripts can't judge: does the TV show the Dolby Vision badge, does the receiver light Atmos, does it *feel* right from the sofa.

All performance is measured **in the lab**, not from users' devices, because we collect no telemetry by default (A12).

## 2. Parity test suite

### 2.1 Core layer (CI, every PR)

| Suite | What it checks | Ticket |
|---|---|---|
| `update` unit tests | Every screen's state rules | CORE-098 |
| View-state golden snapshots | Rail order, labels, badges for a fixed library | CORE-098 |
| Decision golden table | (device caps × reference file) → expected plan, engine and reasons; same table runs on server | CORE-046, SRV-203, CORE-109 |
| Sync properties | Convergence, skew, long offline, cross-backend | CORE-003, CORE-036, CORE-119 |
| Player FSM invariants | Display restore, progress cadence, fallback | CORE-110, CORE-112 |
| Binding conformance | Same script → identical snapshots on Swift, Kotlin, WASM, Tauri | CORE-100 |
| ABI diff | No unapproved breaking change | CORE-101 |

### 2.2 Adapter layer (per surface build)

The 16 contract suites from [core/05 §5](05-surface-adapter-contract.md) (CORE-128). Run on simulators/emulators in CI where possible (iOS simulator, Android emulator, headless Chromium for web) and on lab devices nightly.

### 2.3 Golden-path acceptance tests (per surface)

One scripted scenario per GP step, written once in a **surface-neutral script** (verbs: `press(ok)`, `tap(item)`, `say("Dune")`, `expect(screen=Details)`, `expect(output.hdr=DV)`), with a driver per surface: XCUITest (Apple), UI Automator / Compose test (Android), Playwright (browser, Tauri via WebDriver), remote-key injection on TVs (webOS/Tizen dev mode, Vega dev mode) (CORE-131).

| Step | Acceptance (shared) | Measured |
|---|---|---|
| GP-1 Server ready | Fresh install finds the demo/lab server or shows the right "missing / unreachable / waiting" state | Time to "found" ≤ 3 s on LAN |
| GP-2 Pair/sign in | Local approval and QR + code both succeed with no TV typing | Steps on the TV ≤ 2 presses after approval |
| GP-3 Who's watching | Last profile's home opens; child profile cannot be left without PIN | — |
| GP-4 Home | Cached home renders, then refreshes; Continue Watching first | Home from cache (budget table §5) |
| GP-5 Find | "lotr" finds *The Lord of the Rings*; voice where available | First results ≤ 150 ms from local index |
| GP-6 Detail | Primary action is Resume with time left; badges match the decision | — |
| GP-7 Start playback | Reference file plays with expected engine, display mode and audio route; reasons match the golden table | Time to first frame (§5) |
| GP-8 Watching | Audio/subs one press away; skip intro focus hint; track memory applies to next episode | Focus latency in OSD |
| GP-9 Finish | Up-next countdown, Back cancels, marked watched | — |
| GP-10 Continue elsewhere | Progress appears on a second device; handoff/take-over resumes | ≤ 3 s on LAN |

The expected results per surface come from the [parity matrix](../parity-matrix.md): a `Reduced` cell has an expected degraded result and reason code, so the test checks *that we degrade exactly as documented*.

### 2.4 Human checks (per release, per Tier 1 surface)

A short checklist signed in the lab: TV shows the right HDR badge; receiver shows the right format (Atmos/TrueHD/DTS-HD MA/PCM); display returned to the menu mode after stop; subtitles legible from 3 m; screen reader reads position. Extends DSK-071 to every surface (CORE-132).

## 3. Reference media

Owned by QA (PGM-021). Legal sources only (Blender open films, public-domain films, our own encodes of licensed material, CC music). Each file has a manifest of its true facts so `mediainfo` accuracy is testable (CORE-041 requires 100%).

Must cover, at minimum:
- Video: H.264 (8-bit, 10-bit), HEVC Main/Main10, AV1 (8/10-bit), VP9 P2, MPEG-2, VC-1.
- HDR: HDR10, HDR10+, HLG, DV P5, P7 MEL, P7 FEL, P8.1, P8.4, P10 (if obtainable legally, verify).
- Audio: AAC, AC-3, E-AC-3, E-AC-3 JOC (Atmos), TrueHD, TrueHD Atmos (48 kHz), DTS, DTS-HD MA, DTS:X, FLAC multichannel, Opus.
- Subtitles: SRT, WebVTT, ASS with attached fonts, PGS, VobSub, DVB, CEA-608, forced-only tracks.
- Containers and edge cases: MKV, MP4, TS, multi-version items, 23.976/24/25/29.97/50/59.94 frame rates, variable frame rate, broken index, very high bitrate (≥ 100 Mbps), multi-part.

## 4. Device lab (replaces plans/00 §7 list)

| Group | Devices | Why |
|---|---|---|
| Apple | Apple TV 4K 2nd gen (A12), 3rd gen (A15), **4th gen (A19)**; iPhone 11-class (oldest on iOS 27) and current; iPad (M-series); Mac (M1 and M3+) with an HDR display | Floors and AV1/DV 8.1 on 4th gen ([apple.md §3.1](../../research/surfaces/apple.md)) |
| Google / Android | **Nvidia Shield Pro**, **Google TV Streamer**, Chromecast with Google TV (HD, 32-bit userland), one Sony or TCL Google TV, Pixel, low-end Android phone, ChromeOS device | DV/passthrough spread; 32-bit + 16 KB checks ([google-amazon.md §3.1](../../research/surfaces/google-amazon.md)) |
| Amazon | Fire TV Stick 4K Max (2nd gen, Fire OS 8), Stick 3rd gen (Fire OS 7, 1 GB), **a Fire OS 14 TV set**, **Fire TV Stick 4K (3rd gen, Vega OS)** | Three Fire OS branches + Vega reference ([google-amazon.md §6.9, §7.9](../../research/surfaces/google-amazon.md)) |
| Smart TVs | LG 2021 (webOS 6), **LG 2023 OLED** (DTS probe), LG 2024+; Samsung 2021 (Tizen 6), Samsung 2024+ (one BASIC tier, one PREMIUM) | Engine floors and per-model tables ([smart-tv.md §A.3](../../research/surfaces/smart-tv.md)) |
| Audio | AV receiver with Dolby Vision passthrough, Atmos, TrueHD, DTS:X; one eARC soundbar | Passthrough truth |
| Desktop | Windows 11 PC with HDR monitor + HDMI 2.1 to a TV; Intel N100 mini-PC; Snapdragon X laptop; Linux KDE Plasma 6.4+ Wayland, GNOME 48+, X11 session; **Steam Machine** | HDR, refresh, passthrough, ARM64 ([desktop-console-web-server.md §1.1, §2.1](../../research/surfaces/desktop-console-web-server.md)) |
| Server tiers | Intel N100 (reference), Synology x25 (no Quick Sync), **Raspberry Pi 5 and an RK3588 board** ("direct play / remux tier") | Hardware lottery ([desktop-console-web-server.md §9.9](../../research/surfaces/desktop-console-web-server.md)) |
| Cast / AirPlay | Google TV Streamer as Cast target; an AirPlay-enabled TV (LG or Samsung) | Receiver behaviour |

Lab automation: webOS dev-mode session auto-extend (sessions expire) ([smart-tv.md §2.7](../../research/surfaces/smart-tv.md)); Samsung distributor certificate listing each TV's DUID ([smart-tv.md §1.7](../../research/surfaces/smart-tv.md)); Vega developer mode.

## 5. Performance budgets (proposed, per surface)

Measured on the **lowest lab device of each surface**. Each surface plan may tighten, never loosen, these numbers. TV numbers follow the TV golden rules (home from cache < 1.5 s, focus < 100 ms) ([context-of-use.md §4.1](../../research/surfaces/context-of-use.md)) and Amazon's Vega KPIs ([google-amazon.md §7.3](../../research/surfaces/google-amazon.md)).

| Surface (lowest lab device) | Cold start → interactive home (cache) | Warm start | Focus/tap response | Time to first frame (direct play, LAN) | App memory (browsing) |
|---|---|---|---|---|---|
| `tvos` (Apple TV 4K 2nd gen) | ≤ 1.5 s | ≤ 0.5 s | ≤ 100 ms | ≤ 2.0 s (+ display switch) | ≤ 250 MB |
| `android-tv` (CCwGTV HD) | ≤ 1.5 s | ≤ 0.5 s | ≤ 100 ms | ≤ 2.5 s | ≤ 250 MB (TV-ME cap, verify) |
| `fire-os` (Stick 3rd gen, 1 GB) | ≤ 2.0 s | ≤ 0.5 s | ≤ 100 ms | ≤ 2.5 s | ≤ 220 MB |
| `vega-os` (Stick 4K 3rd gen) | ≤ 1.5 s (Amazon TTFF guideline) | ≤ 0.5 s | ≤ 100 ms | ≤ 2.5 s (Amazon guideline) | < 400 MiB total (guideline) |
| `webos`, `tizen` (2021 sets) | ≤ 2.5 s (plans/03) | ≤ 1.0 s | ≤ 100 ms | ≤ 3.0 s | ≤ 200 MB (verify per set) |
| `ios`, `ipados` (iPhone 11-class) | ≤ 1.0 s | ≤ 0.3 s | ≤ 50 ms | ≤ 1.5 s | ≤ 200 MB |
| `android-mobile` (low-end phone) | ≤ 1.5 s | ≤ 0.5 s | ≤ 50 ms | ≤ 2.0 s | ≤ 200 MB |
| `macos`, `windows`, `linux` (N100 / M1) | ≤ 1.5 s | ≤ 0.5 s | ≤ 50 ms | ≤ 1.5 s (+ display switch) | ≤ 350 MB |
| `web` (mid laptop, Chrome) | ≤ 2.0 s to interactive (cache) | ≤ 1.0 s | ≤ 50 ms | ≤ 2.5 s (remux) | — |
| `cast-receiver` (Streamer) | ≤ 2.0 s receiver ready | — | — | ≤ 3.0 s | Receiver limits (verify) |

Plus core budgets: DB open ≤ 50 ms, home view-state ≤ 30 ms from cache on the reference laptop with 50k items (CORE-091); search ≤ 150 ms (CORE-064). Server budgets stay in plans/01 §5.15 (SRV-201).

CI fails when a measured budget regresses by more than 10% against the last release on the same lab device (CORE-133).

## 6. CI gates

| Gate | Fails when | Applies to |
|---|---|---|
| Licence | Any GPL code in an app build; FFmpeg's embedded licence string not "LGPL" ([decompile summary, finding 4](../../research/teardown/decompile/00-summary.md)) | All app builds (A8, PGM-010) |
| ABI diff | Breaking `core-abi` change without MAJOR bump | Core (CORE-101) |
| Size | Core or app exceeds the per-surface budget (core/01 §9) | All (CORE-014 revised, AND-112) |
| Android native | Missing `armeabi-v7a` or `arm64-v8a`; any `.so` not 16 KB aligned | `android-tv`, `fire-os` ([google-amazon.md §3.2](../../research/surfaces/google-amazon.md)) |
| Decision golden | Any plan, engine or reason differs from the reviewed table | Core + server |
| Binding conformance | Snapshots differ across bindings | Core |
| Accessibility smoke | Missing labels on golden-path screens; focus lost; TV-web element focused without real DOM focus | All surfaces |
| Privacy | Network request carrying telemetry without opt-in (proxy test) | All surfaces (CORE-129) |
| Signing | Unsigned release artefact | Desktop, server, Android (DSK-064, SRV-197) |
| Shell/UI version | WASM/UI or Tauri shell/UI `core-abi` mismatch | JS hosts |

## 7. Store-review readiness

Every store reviewer needs a **working server and login**: Apple guideline 2.1, Google TV-G5, Amazon test criteria, Samsung and LG test info, Microsoft Store, Flathub, Synology ([apple.md §8.5](../../research/surfaces/apple.md), [google-amazon.md cross-surface 8](../../research/surfaces/google-amazon.md), [smart-tv.md §B.2](../../research/surfaces/smart-tv.md), [desktop-console-web-server.md cross-surface 1](../../research/surfaces/desktop-console-web-server.md)). One public demo server (SRV-236, E13) serves all of them. It holds only licensed media, so store screenshots never show copyrighted posters (an Apple rejection trigger).

## 8. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-131 | Surface-neutral golden-path script runner with per-surface drivers | test | P0 | 1 | L | CORE-098 | J3, J4, J13 | GP-1…GP-10 scripts run on web in Phase 1 and on tvOS and Android TV in Phase 2 from one script set. |
| CORE-132 | Per-release human check sheet for picture, sound and accessibility | test | P0 | 2 | S | PGM-020 | D2, D3 | Signed checklist exists for each Tier 1 surface release candidate. |
| CORE-133 | Lab performance budget runner with 10% regression gate | test | P0 | 2 | M | PGM-020 | D5 | Budgets in core/06 §5 measured nightly on lowest lab device; regression > 10% fails the release job. |
| CORE-134 | Reference media manifests with ground-truth facts | test | P0 | 1 | M | PGM-021 | D2 | Every reference file has a manifest; `mediainfo` accuracy test reads them. |
| PGM-040 | Expand device lab per core/06 §4 | infra | P0 | 0 | M | PGM-020 | D1–D3 | Every listed device is on hand and enrolled in nightly runs by end of the phase it is first needed. |
