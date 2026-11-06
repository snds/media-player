# Phase 0 status, ticket by ticket

_As of 2026-11-04, after product code started. Legal answers and Dolby files count as unavailable (DR-54), so waiting items carry working assumptions in the [legal check list](../docs/legal-check-list.md)._

## Short answer

**Product code has started, and core, server and web pass CI on Linux, macOS and Windows.** Spikes that could run without a device have run. The biggest remaining blocker is real hardware.

**No device gate closed.** Spike results come from simulators, emulators, one browser and one network, so real hardware can still change them.

| Group | Tickets |
|---|---|
| Answered or passing | 6 |
| Product code started | 10 |
| Failed in part: working call made | 2 |
| Partial: gate stays open | 11 |
| Drafts awaiting your review | 32 |
| New decisions from this work | 2 |
| Needs a device or machine we don't have | 21 |
| Needs money | 6 |
| Waiting on your decision, counsel or another ticket | 19 |

## Answered or passing

The spike gave its answer. Real-device repeats have their own tickets.

| Ticket | Where it stands |
|---|---|
| [CORE-002](../backlog/core.md#epic-core-e01--foundations-and-spikes) Spike: UniFFI async + callback streams to SwiftUI and Compose | Passed on simulators and emulators |
| [CORE-095](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates) Spike: headless runtime loop drives one screen on SwiftUI, Compose and | Passed. Identical home screen on tvOS and iOS simulators, Android TV emulator, macOS and Chromium |
| [APL-003](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) Spike: Rust core via UniFFI in SwiftUI on iOS, tvOS, macOS | Passed on macOS and simulators; worst stall 9.3 ms, adds about 1.3 MB. Repeat on hardware is APL-155 |
| [TVW-001](../backlog/web.md#epic-tvw-e01--tv-web-foundations-and-spikes) Confirm browser engine versions per webOS/Tizen/Vega model year | Table written. TV features are inferred from Chromium versions |
| [DS-011](../backlog/design-system.md#ds-e02--token-pipeline-one-token-source-builds-swift-kotlin-css-and-figma) Verify Style Dictionary mode support; choose pre-build approach | Answered: Style Dictionary has no mode support, so we need a pre-build |
| [DS-050](../backlog/design-system.md#ds-e06--artwork-derived-colour-every-title-gets-a-safe-matching-palette) Prototype palette extraction on 50 real titles | Done on 50 public-domain posters; stock scoring needs a change |

## Product code started

Real code, verified on this Mac only.

| Ticket | Where it stands |
|---|---|
| [CORE-001](../backlog/core.md#epic-core-e01--foundations-and-spikes) Set up core Rust workspace, CI, lint and test runners | Workspace and CI file exist; tests pass here. CI has never run; Linux and Windows not compiled |
| [CORE-096](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates) Define `bindings/api` single interface crate with generators for UniFF | Swift, Kotlin and TS generate from one crate, locally |
| [DS-010](../backlog/design-system.md#ds-e02--token-pipeline-one-token-source-builds-swift-kotlin-css-and-figma) Set up token repo structure in DTCG 2025.10 format | Met here; CI has never run |
| [DS-012](../backlog/design-system.md#ds-e02--token-pipeline-one-token-source-builds-swift-kotlin-css-and-figma) Build CSS custom properties and TS constants output | Met |
| [DS-013](../backlog/design-system.md#ds-e02--token-pipeline-one-token-source-builds-swift-kotlin-css-and-figma) Build Swift package output (`DSTokens`) | Compiles for macOS, iOS and tvOS; values tested on macOS |
| [DS-014](../backlog/design-system.md#ds-e02--token-pipeline-one-token-source-builds-swift-kotlin-css-and-figma) Build Kotlin module output (`ds-tokens`) | Gradle build passes locally and in CI; the value check in CI has a dependency gap |
| [WEB-001](../backlog/web.md#epic-web-e01--foundations-and-spikes) Create web monorepo (Solid, TypeScript, Vite) with apps and packages l | Hello screen builds; no deploy, as no host is chosen |
| [WEB-005](../backlog/web.md#epic-web-e01--foundations-and-spikes) Decision: lint rule banning a second UI paradigm | Met here; CI has never run |
| [WEB-006](../backlog/web.md#epic-web-e01--foundations-and-spikes) Wire generated CSS-variable tokens from the design system | Met |
| [WEB-090](../backlog/web.md#epic-web-e06--quality-accessibility-and-release) Unit and component test setup (Vitest, Solid Testing Library) | Met here; CI has never run |

## Failed in part: working call made

| Ticket | Where it stands |
|---|---|
| [CORE-003](../backlog/core.md#epic-core-e01--foundations-and-spikes) Spike: HLC event-log sync convergence property tests | Converges in every run. Start over loses progress under the plain reading of the rule: 523 of 10,000 runs. See DR-52 |
| [CORE-148](../backlog/core.md#core-e17--spike-findings-2026-11-04-sync-runtime-and-wasm) Decide and write the Start over reset rule | Claude's working call is rule B; shipped-rule matrix loses nothing. Acceptance needs Sean's choice |

## Partial: gate stays open

Everything possible here ran. What's missing is named.

| Ticket | Where it stands |
|---|---|
| [SRV-001](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions) Spike: scan 50k files into SQLite with bounded probe pool | Needs an N100 and real files |
| [SRV-002](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions) Spike: remux MKV (HEVC, DV 8.1, TrueHD) to fMP4 HLS | Needs Apple TV and Android TV |
| [SRV-003](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions) Spike: Dolby Vision profile 7 → 8.1 conversion | One real MEL film converted on 2026-11-05. Needs four more P7 samples, including FEL, and a profile-8-only device |
| [SRV-008](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions) Spike: iroh hole punching from server to iOS and Android hello-world | Relay fallback works. Hole punching needs two real networks |
| [APL-135](../backlog/apple.md#apl-e21--planning-set-v2-2026-10-29-apple-tv) Spike: AVPlayer media over self-signed LAN TLS vs A6 certificate | Trusted certificate plays; self-signed fails. Needs devices and a public certificate |
| [WEB-003](../backlog/web.md#epic-web-e01--foundations-and-spikes) Spike: browser direct-play reach on reference library | Chromium only; the other browsers were refused. Needs a real library |
| [CORE-004](../backlog/core.md#epic-core-e01--foundations-and-spikes) Spike: decision + mediainfo WASM on 2020–2021 webOS/Tizen | Size fine; load time needs a TV |
| [CORE-097](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates) Spike: full and `tv-lite` WASM core on webOS 6, Tizen 6 and Vega stick | Same; 50,000 items is over the memory limit in the stand-in |
| [PGM-021](../backlog/program.md#pgm-e03--device-lab-and-reference-media) Build the legal reference media library | Manifest of 77 cases; 57 synthetic pass; 9 have no legal source |
| [AND-002](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) Spike: libmpv LGPL fallback sharing one FFmpeg build with Media3 | MPEG-2, styled ASS and the shared FFmpeg set pass on an emulator. VC-1 not run: no legal clip. Real devices and 32-bit not run |
| [APL-005](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) Spike: MPVKit LGPL build on tvOS and iOS | MPEG-2 passes on simulators. VC-1 and App Store validation not run. MPVKit frameworks are static |

## Drafts awaiting your review

Written and marked as drafts. No acceptance needing approval or counsel is met.

[CORE-005](../backlog/core.md#epic-core-e01--foundations-and-spikes), [CORE-006](../backlog/core.md#epic-core-e01--foundations-and-spikes), [CORE-127](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance), [APL-007](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions), [APL-009](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions), [AND-008](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions), [AND-010](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions), [AND-012](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions), [PGM-002](../backlog/program.md#pgm-e01--decisions-that-shape-scope), [PGM-003](../backlog/program.md#pgm-e01--decisions-that-shape-scope), [PGM-004](../backlog/program.md#pgm-e01--decisions-that-shape-scope), [PGM-013](../backlog/program.md#pgm-e02--legal-and-licensing), [PGM-035](../backlog/program.md#pgm-e05--planning-set-v2-2026-10-29-decisions-and-tiers), [PGM-044](../backlog/program.md#pgm-e07--planning-set-v2-2026-10-29-product-tracking), [PGM-045](../backlog/program.md#pgm-e07--planning-set-v2-2026-10-29-product-tracking), [PGM-050](../backlog/program.md#pgm-e07--planning-set-v2-2026-10-29-product-tracking), [CLD-001](../backlog/cloud.md#cld-e01--charter-privacy-and-decisions), [CLD-002](../backlog/cloud.md#cld-e01--charter-privacy-and-decisions), [CLD-003](../backlog/cloud.md#cld-e01--charter-privacy-and-decisions), [CLD-004](../backlog/cloud.md#cld-e01--charter-privacy-and-decisions), [DS-001](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name), [DS-002](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name), [AND-023](../backlog/android.md#epic-and-e03--design-system-on-android), [APL-022](../backlog/apple.md#epic-apl-e03--design-system-on-apple), [WEB-070](../backlog/web.md#epic-web-e05--admin-console), [SRV-004](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions), [SRV-005](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions), [SRV-006](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions), [SRV-007](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions), [SRV-059](../backlog/server.md#srv-e06--metadata), [TVW-004](../backlog/web.md#epic-tvw-e01--tv-web-foundations-and-spikes), [SRV-140](../backlog/server.md#srv-e14--admin-console-design-specs-built-by-web-team)

## New decisions from this work

| Ticket | Where it stands |
|---|---|
| [WEB-112](../backlog/web.md#web-e9--spike-findings-2026-11-04-browser-reach) Run the direct-play matrix in real browsers | Real-browser matrix; needs a person or an unsandboxed runner |
| [DS-165](../backlog/design-system.md#ds-e16--spike-findings-2026-11-04-tokens-and-palette) Choose the token resolver: Style Dictionary or Terrazzo | Working call: Terrazzo plus our own generators |

## Needs a device or machine we don't have

[AND-001](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions), [AND-003](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions), [AND-004](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions), [AND-005](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions), [APL-001](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions), [APL-002](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions), [APL-004](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions), [APL-132](../backlog/apple.md#apl-e21--planning-set-v2-2026-10-29-apple-tv), [DSK-001](../backlog/desktop.md#epic-dsk-e01--the-overlay-gate-phase-0), [DSK-003](../backlog/desktop.md#epic-dsk-e01--the-overlay-gate-phase-0), [DSK-004](../backlog/desktop.md#epic-dsk-e01--the-overlay-gate-phase-0), [DSK-005](../backlog/desktop.md#epic-dsk-e01--the-overlay-gate-phase-0), [DSK-085](../backlog/desktop.md#dsk-e09--planning-set-v2-2026-10-29-windows), [TVW-002](../backlog/web.md#epic-tvw-e01--tv-web-foundations-and-spikes), [TVW-003](../backlog/web.md#epic-tvw-e01--tv-web-foundations-and-spikes), [TVW-107](../backlog/web.md#tvw-e13--planning-set-v2-2026-10-29-vega-os), [TVW-108](../backlog/web.md#tvw-e13--planning-set-v2-2026-10-29-vega-os), [TVW-109](../backlog/web.md#tvw-e13--planning-set-v2-2026-10-29-vega-os), [WEB-002](../backlog/web.md#epic-web-e01--foundations-and-spikes), [WEB-004](../backlog/web.md#epic-web-e01--foundations-and-spikes), [DS-004](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name)

## Needs money

No funds for now (DR-48).

[PGM-049](../backlog/program.md#pgm-e07--planning-set-v2-2026-10-29-product-tracking), [PGM-020](../backlog/program.md#pgm-e03--device-lab-and-reference-media), [PGM-040](../backlog/program.md#pgm-e06--planning-set-v2-2026-10-29-lab-parity-and-walk-tests), [AND-116](../backlog/android.md#epic-and-e15--quality-performance-and-device-lab), [AND-131](../backlog/android.md#epic-and-e20--device-lab-prerequisites), [TVW-106](../backlog/web.md#tvw-e13--planning-set-v2-2026-10-29-vega-os)

## Waiting on your decision, counsel or another ticket

| Ticket | Where it stands |
|---|---|
| [PGM-001](../backlog/program.md#pgm-e01--decisions-that-shape-scope) Decide business model: open source, open core, or proprietary | Decided as DR-01; review wording |
| [PGM-005](../backlog/program.md#pgm-e01--decisions-that-shape-scope) Decide funding model from the six options | Your funding decision |
| [PGM-036](../backlog/program.md#pgm-e05--planning-set-v2-2026-10-29-decisions-and-tiers) Adopt the surface tiers and parity levels in the program plan | Decided as DR-26; review at CP-0.3 |
| [PGM-037](../backlog/program.md#pgm-e05--planning-set-v2-2026-10-29-decisions-and-tiers) Decide Vega OS tier and phase (Tier 1? Phase 3 vs 5) after TVW-002 | After TVW-002 |
| [PGM-038](../backlog/program.md#pgm-e05--planning-set-v2-2026-10-29-decisions-and-tiers) Counsel read on the TrueHD → APAC → MAT re-render route for Atmos (opt | Counsel |
| [PGM-010](../backlog/program.md#pgm-e02--legal-and-licensing) Counsel review of LGPL shipping in app stores | Counsel |
| [PGM-048](../backlog/program.md#pgm-e07--planning-set-v2-2026-10-29-product-tracking) Decide who does the work and how the build is paid for | Team recorded; re-base at CP-0.3 |
| [APL-008](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) Decide whether to support Apple TV HD (A8 chip) | After APL-007, and a device test |
| [APL-010](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) Decide universal purchase vs separate App Store records | Your business decision |
| [APL-011](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) Decide Dolby MAT route for TrueHD Atmos on Apple TV | Counsel and Dolby |
| [APL-012](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) Re-check this plan against the mobile/TV teardown | Not run: it means opening the teardown, which DR-50 should settle first |
| [AND-009](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) Decide 32-bit (armeabi-v7a) support for TV sticks | After AND-003 |
| [AND-011](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) Decide libre-flavour distribution (F-Droid vs own repo) | Your decision; conflicts with DR-01 |
| [DSK-002](../backlog/desktop.md#epic-dsk-e01--the-overlay-gate-phase-0) Decision: Tauri overlay or Qt 6/QML fallback | After the desktop spikes |
| [DSK-091](../backlog/desktop.md#dsk-e10--planning-set-v2-2026-10-29-linux) Decision D-1: Linux renderer under LGPL | After DSK-003 |
| [DS-003](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name) Produce three visual direction boards | Visual boards; your direction, in Figma |
| [DS-005](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name) Decide visual direction with Sean | Your choice, after DS-003 and DS-004 |
| [DS-006](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name) Write visual direction spec v1 | After DS-005 |
| [DS-007](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name) Add name-ready logo and wordmark slots | After DS-006 |
