# Backlog index

_Answer first:_ **811 tickets in 118 epics, across 9 backlog files.** Start with the **Phase 0 critical path** below: 5 program decisions and 29 spikes. Their results decide whether the plans hold.
Everything is also in [tickets.csv](tickets.csv) for import into GitHub Issues, Linear or Jira. Regenerate it with `python3 -I tools/backlog_to_csv.py` (add `--check` to validate only).

Ticket format, priorities and sizes: [program plan §8](../plans/00-program-plan.md#8-backlog-structure). Phases: [program plan §4](../plans/00-program-plan.md#4-phases).
**Priority is relative to the ticket's phase.** P0 means "this phase is not done without it", so later phases also contain P0 tickets.

## Totals

| Backlog | Plan | Tickets | P0 | P1 | P2 | P3 |
|---|---|---|---|---|---|---|
| [program.md](program.md) (`PGM`) | [00-program-plan](../plans/00-program-plan.md) | 19 | 15 | 4 | 0 | 0 |
| [server.md](server.md) (`SRV`) | [01-server](../plans/01-server.md) | 149 | 108 | 30 | 9 | 2 |
| [core.md](core.md) (`CORE`) | [02-shared-core](../plans/02-shared-core.md) | 67 | 53 | 12 | 2 | 0 |
| [web.md](web.md) (`WEB`, `TVW`) | [03-web-and-tv-web](../plans/03-web-and-tv-web.md) | 96 | 82 | 10 | 2 | 2 |
| [desktop.md](desktop.md) (`DSK`) | [04-desktop-windows-linux](../plans/04-desktop-windows-linux.md) | 59 | 39 | 12 | 3 | 5 |
| [apple.md](apple.md) (`APL`) | [05-apple](../plans/05-apple.md) | 131 | 84 | 34 | 12 | 1 |
| [android.md](android.md) (`AND`) | [06-android](../plans/06-android.md) | 132 | 90 | 33 | 9 | 0 |
| [design-system.md](design-system.md) (`DS`) | [07-design-system](../plans/07-design-system.md) | 117 | 91 | 19 | 5 | 2 |
| [cloud.md](cloud.md) (`CLD`) | [08-cloud-services](../plans/08-cloud-services.md) | 41 | 25 | 11 | 4 | 1 |
| **Total** | | **811** | **587** | **165** | **46** | **13** |

By type: 450 feature · 94 infra · 81 design · 75 test · 44 docs · 36 spike · 31 decision. By size: 316 S · 407 M · 82 L · 6 XL (the XL ones must be split before work starts).

## Phase 0 critical path (do these first)

### 1. Decisions for Sean
These block the most downstream work. Order matters: the business model shapes licensing, cloud scope and brand.

| Order | Ticket | Decision | Unblocks |
|---|---|---|---|
| 1 | [PGM-001](program.md#pgm-e01--decisions-that-shape-scope) | Business model: open source, open core, or proprietary | Licensing, cloud scope, funding, charter |
| 2 | [PGM-005](program.md#pgm-e01--decisions-that-shape-scope) | Funding model (six options in [major-players §4](../research/competitive/major-players.md#4-pricing-and-business-model-comparison)) | CLD-003, AND-013 |
| 3 | [PGM-003](program.md#pgm-e01--decisions-that-shape-scope) | Music mode in v1 (recommended: yes, as a mode) | App backlogs' music epics |
| 4 | [PGM-002](program.md#pgm-e01--decisions-that-shape-scope) | Product name | Store listings, brand layer |
| 5 | [DS-005](design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name) | Visual direction | All design work |
| 6 | [SRV-059](server.md) | Commercial metadata licences (TMDB, TVDB) | Any paid launch |
| 7 | [APL-011](apple.md) / [PGM-012](program.md#pgm-e02--legal-and-licensing) | Dolby route for Atmos on Apple TV | Apple TV audio marketing |

### 2. Technical spikes (pass/fail gates)
Each spike has pass/fail rules in its plan. A failed gate changes the plan, not just the date.

| Gate | Spikes | If it fails |
|---|---|---|
| **Desktop overlay** (highest risk) | DSK-001, DSK-003, DSK-004 → decision DSK-002 | Switch Windows/Linux shell to Qt 6/QML (epic DSK-E08) |
| **Apple playback** | APL-001, APL-002, APL-004, APL-005 | Ship v1 on AVPlayer + server remux only; native pipeline moves to Phase 6 |
| **Android playback** | AND-001, AND-002, AND-005 | Narrow the supported-device list; lean on libmpv fallback |
| **Shared core bindings** | CORE-002, APL-003, AND-003 | Keep Rust on the server; duplicate client logic in Swift/Kotlin |
| **Sync model** | CORE-003 | Move to a CRDT library |
| **Server media pipeline** | SRV-001, SRV-002, SRV-003 | Adjust DB/scanner design; DV 7→8.1 becomes Phase 6 |
| **Remote access** | SRV-008 | Relay-first remote access (higher cloud cost) |
| **TV web** | WEB-002, WEB-003, WEB-004, TVW-001, TVW-002, TVW-003, CORE-004 | Raise the TV floor; Vega falls back to React Native; Lightning renderer evaluation moves up |
| **Design on real TVs** | DS-004, DS-011, DS-050 | Adjust type scale, token tooling, palette rules |

### 3. Foundations that start at the same time
Device lab and reference media ([PGM-E03](program.md#pgm-e03--device-lab-and-reference-media)), clean-room note (PGM-013), counsel review of LGPL in stores (PGM-010), developer accounts (APL-006, AND-006, AND-007), token pipeline ([DS-E02](design-system.md)).

## Known overlaps to merge on import
- DS-154 and TVW-090 both evaluate the Lightning renderer for low-end TVs. Keep TVW-090; link DS-154 to it.
- AND-132 and APL-129 both explore a standalone music app. Merge into one cross-platform epic when PGM-003 is decided.

## All epics, by the phase they start in

### Starts in Phase 0

| Epic | Area | Tickets | P0 | P1 | P2 | P3 |
|---|---|---|---|---|---|---|
| [SRV-E01 Phase 0 spikes and decisions](server.md#srv-e01--phase-0-spikes-and-decisions) | Server | 8 | 8 | 0 | 0 | 0 |
| [SRV-E06 Metadata](server.md#srv-e06--metadata) | Server | 11 | 7 | 4 | 0 | 0 |
| [SRV-E14 Admin console (design specs; built by web team)](server.md#srv-e14--admin-console-design-specs-built-by-web-team) | Server | 8 | 6 | 2 | 0 | 0 |
| [CLD-E01 Charter, privacy and decisions](cloud.md#cld-e01--charter-privacy-and-decisions) | Cloud | 5 | 5 | 0 | 0 | 0 |
| [CORE-E01 Foundations and spikes](core.md#epic-core-e01--foundations-and-spikes) | Shared core | 7 | 6 | 1 | 0 | 0 |
| [TVW-E01 TV web foundations and spikes](web.md#epic-tvw-e01--tv-web-foundations-and-spikes) | Web + TV web | 6 | 6 | 0 | 0 | 0 |
| [WEB-E01 Foundations and spikes](web.md#epic-web-e01--foundations-and-spikes) | Web + TV web | 7 | 6 | 1 | 0 | 0 |
| [WEB-E05 Admin console](web.md#epic-web-e05--admin-console) | Web + TV web | 13 | 10 | 2 | 1 | 0 |
| [WEB-E06 Quality, accessibility and release](web.md#epic-web-e06--quality-accessibility-and-release) | Web + TV web | 8 | 7 | 1 | 0 | 0 |
| [DSK-E01 The overlay gate (Phase 0)](desktop.md#epic-dsk-e01--the-overlay-gate-phase-0) | Desktop | 5 | 4 | 1 | 0 | 0 |
| [APL-E01 Phase 0 spikes and decisions](apple.md#epic-apl-e01--phase-0-spikes-and-decisions) | Apple | 12 | 7 | 5 | 0 | 0 |
| [APL-E03 Design system on Apple](apple.md#epic-apl-e03--design-system-on-apple) | Apple | 10 | 8 | 2 | 0 | 0 |
| [AND-E01 Phase 0 spikes and decisions](android.md#epic-and-e01--phase-0-spikes-and-decisions) | Android | 13 | 11 | 1 | 1 | 0 |
| [AND-E03 Design system on Android](android.md#epic-and-e03--design-system-on-android) | Android | 9 | 8 | 1 | 0 | 0 |
| [AND-E15 Quality, performance and device lab](android.md#epic-and-e15--quality-performance-and-device-lab) | Android | 7 | 6 | 1 | 0 | 0 |
| [AND-E20 Device lab prerequisites](android.md#epic-and-e20--device-lab-prerequisites) | Android | 2 | 1 | 0 | 1 | 0 |
| [DS-E01 Brand and visual direction](design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name) | Design system | 8 | 6 | 2 | 0 | 0 |
| [DS-E02 Token pipeline](design-system.md#ds-e02--token-pipeline-one-token-source-builds-swift-kotlin-css-and-figma) | Design system | 9 | 8 | 1 | 0 | 0 |
| [DS-E06 Artwork-derived colour](design-system.md#ds-e06--artwork-derived-colour-every-title-gets-a-safe-matching-palette) | Design system | 7 | 6 | 0 | 1 | 0 |
| [PGM-E01 Decisions that shape scope](program.md#pgm-e01--decisions-that-shape-scope) | Program | 5 | 5 | 0 | 0 | 0 |
| [PGM-E02 Legal and licensing](program.md#pgm-e02--legal-and-licensing) | Program | 6 | 4 | 2 | 0 | 0 |
| [PGM-E03 Device lab and reference media](program.md#pgm-e03--device-lab-and-reference-media) | Program | 3 | 3 | 0 | 0 | 0 |

### Starts in Phase 1

| Epic | Area | Tickets | P0 | P1 | P2 | P3 |
|---|---|---|---|---|---|---|
| [SRV-E02 Foundations](server.md#srv-e02--foundations) | Server | 7 | 7 | 0 | 0 | 0 |
| [SRV-E03 API and real-time events](server.md#srv-e03--api-and-real-time-events) | Server | 7 | 5 | 2 | 0 | 0 |
| [SRV-E04 Auth, users and permissions](server.md#srv-e04--auth-users-and-permissions) | Server | 11 | 8 | 3 | 0 | 0 |
| [SRV-E05 Library and scanner](server.md#srv-e05--library-and-scanner) | Server | 9 | 7 | 2 | 0 | 0 |
| [SRV-E07 Playback decision and sessions](server.md#srv-e07--playback-decision-and-sessions) | Server | 7 | 7 | 0 | 0 | 0 |
| [SRV-E08 Transcode, remux and packaging](server.md#srv-e08--transcode-remux-and-packaging) | Server | 11 | 9 | 1 | 1 | 0 |
| [SRV-E09 Dolby Vision](server.md#srv-e09--dolby-vision) | Server | 3 | 2 | 0 | 1 | 0 |
| [SRV-E10 Sync log](server.md#srv-e10--sync-log) | Server | 3 | 3 | 0 | 0 | 0 |
| [SRV-E11 Subtitles, audio tracks and extras](server.md#srv-e11--subtitles-audio-tracks-and-extras) | Server | 8 | 6 | 1 | 1 | 0 |
| [SRV-E12 Remote access](server.md#srv-e12--remote-access) | Server | 7 | 5 | 2 | 0 | 0 |
| [SRV-E15 Diagnostics](server.md#srv-e15--diagnostics) | Server | 6 | 3 | 2 | 1 | 0 |
| [SRV-E18 Security and privacy](server.md#srv-e18--security-and-privacy) | Server | 5 | 3 | 2 | 0 | 0 |
| [SRV-E19 Distribution](server.md#srv-e19--distribution) | Server | 10 | 6 | 3 | 1 | 0 |
| [SRV-E20 Performance and test infrastructure](server.md#srv-e20--performance-and-test-infrastructure) | Server | 6 | 6 | 0 | 0 | 0 |
| [CLD-E02 Platform and operations](cloud.md#cld-e02--platform-and-operations) | Cloud | 4 | 4 | 0 | 0 | 0 |
| [CLD-E03 Accounts and directory](cloud.md#cld-e03--accounts-and-directory) | Cloud | 5 | 2 | 3 | 0 | 0 |
| [CLD-E04 DNS and certificates](cloud.md#cld-e04--dns-and-certificates) | Cloud | 3 | 2 | 1 | 0 | 0 |
| [CLD-E08 Never-required guarantee](cloud.md#cld-e08--never-required-guarantee) | Cloud | 3 | 3 | 0 | 0 | 0 |
| [CORE-E02 Build and distribution](core.md#epic-core-e02--build-and-distribution) | Shared core | 6 | 4 | 2 | 0 | 0 |
| [CORE-E03 API client, auth and discovery](core.md#epic-core-e03--api-client-auth-and-discovery) | Shared core | 9 | 7 | 2 | 0 | 0 |
| [CORE-E04 Offline store and sync](core.md#epic-core-e04--offline-store-and-sync) | Shared core | 7 | 5 | 1 | 1 | 0 |
| [CORE-E05 Playback decision and media info](core.md#epic-core-e05--playback-decision-and-media-info) | Shared core | 9 | 8 | 0 | 1 | 0 |
| [CORE-E07 Sessions, view models and handoff](core.md#epic-core-e07--sessions-view-models-and-handoff) | Shared core | 6 | 4 | 2 | 0 | 0 |
| [CORE-E09 Errors, diagnostics and privacy](core.md#epic-core-e09--errors-diagnostics-and-privacy) | Shared core | 6 | 5 | 1 | 0 | 0 |
| [CORE-E10 Quality, simulator and docs](core.md#epic-core-e10--quality-simulator-and-docs) | Shared core | 5 | 4 | 1 | 0 | 0 |
| [WEB-E02 Shared packages](web.md#epic-web-e02--shared-packages) | Web + TV web | 11 | 10 | 1 | 0 | 0 |
| [WEB-E03 Browser watch experience](web.md#epic-web-e03--browser-watch-experience) | Web + TV web | 13 | 11 | 1 | 1 | 0 |
| [WEB-E04 Browser player](web.md#epic-web-e04--browser-player) | Web + TV web | 11 | 10 | 1 | 0 | 0 |
| [DSK-E02 Shell and windowing](desktop.md#epic-dsk-e02--shell-and-windowing) | Desktop | 8 | 5 | 3 | 0 | 0 |
| [DSK-E03 Video engine and display](desktop.md#epic-dsk-e03--video-engine-and-display) | Desktop | 12 | 10 | 1 | 1 | 0 |
| [APL-E02 Project foundation](apple.md#epic-apl-e02--project-foundation) | Apple | 9 | 8 | 1 | 0 | 0 |
| [APL-E04 Pairing, sign-in and profiles](apple.md#epic-apl-e04--pairing-sign-in-and-profiles) | Apple | 9 | 7 | 2 | 0 | 0 |
| [APL-E05 Home, library and details](apple.md#epic-apl-e05--home-library-and-details) | Apple | 9 | 7 | 1 | 1 | 0 |
| [APL-E08 Player experience](apple.md#epic-apl-e08--player-experience) | Apple | 8 | 7 | 1 | 0 | 0 |
| [APL-E09 Subtitles and audio tracks](apple.md#epic-apl-e09--subtitles-and-audio-tracks) | Apple | 7 | 5 | 2 | 0 | 0 |
| [APL-E16 Quality, performance and device lab](apple.md#epic-apl-e16--quality-performance-and-device-lab) | Apple | 5 | 4 | 1 | 0 | 0 |
| [AND-E02 Project foundation](android.md#epic-and-e02--project-foundation) | Android | 9 | 8 | 1 | 0 | 0 |
| [AND-E04 Pairing, sign-in and profiles](android.md#epic-and-e04--pairing-sign-in-and-profiles) | Android | 9 | 7 | 2 | 0 | 0 |
| [AND-E05 Home, library and details](android.md#epic-and-e05--home-library-and-details) | Android | 9 | 7 | 1 | 1 | 0 |
| [AND-E08 Player experience](android.md#epic-and-e08--player-experience) | Android | 8 | 7 | 1 | 0 | 0 |
| [AND-E09 Subtitles and audio tracks](android.md#epic-and-e09--subtitles-and-audio-tracks) | Android | 7 | 5 | 2 | 0 | 0 |
| [DS-E03 Foundations](design-system.md#ds-e03--foundations-colour-type-spacing-shape-elevation-imagery-and-accessibility-rules) | Design system | 9 | 8 | 0 | 1 | 0 |
| [DS-E04 Icons and fonts](design-system.md#ds-e04--icons-and-fonts-a-licensed-consistent-icon-and-type-kit-for-every-platform) | Design system | 6 | 5 | 1 | 0 | 0 |
| [DS-E05 Motion system](design-system.md#ds-e05--motion-system-motion-tokens-springs-and-choreography-that-explain-changes) | Design system | 5 | 4 | 1 | 0 | 0 |
| [DS-E07 Figma library](design-system.md#ds-e07--figma-library-real-variable-bound-components-designers-build-every-screen-from) | Design system | 9 | 7 | 2 | 0 | 0 |
| [DS-E08 Core components](design-system.md#ds-e08--core-components-the-22-generic-building-blocks-in-all-three-stacks) | Design system | 16 | 14 | 2 | 0 | 0 |
| [DS-E09 Media components](design-system.md#ds-e09--media-components-the-18-patterns-that-make-it-feel-like-a-media-product) | Design system | 13 | 11 | 2 | 0 | 0 |
| [DS-E10 TV focus system](design-system.md#ds-e10--tv-focus-system-focus-is-always-visible-predictable-and-never-lost) | Design system | 6 | 6 | 0 | 0 | 0 |
| [DS-E11 Documentation site](design-system.md#ds-e11--documentation-site-one-place-to-learn-and-use-the-system) | Design system | 7 | 4 | 3 | 0 | 0 |
| [DS-E12 Governance](design-system.md#ds-e12--governance-a-clear-way-to-change-version-and-grow-the-system) | Design system | 6 | 3 | 2 | 1 | 0 |
| [DS-E13 Quality](design-system.md#ds-e13--quality-automated-and-real-device-checks-that-keep-the-system-honest) | Design system | 10 | 9 | 1 | 0 | 0 |
| [PGM-E04 Security and launch](program.md#pgm-e04--security-and-launch) | Program | 5 | 4 | 1 | 0 | 0 |

### Starts in Phase 2

| Epic | Area | Tickets | P0 | P1 | P2 | P3 |
|---|---|---|---|---|---|---|
| [CLD-E05 Relay](cloud.md#cld-e05--relay) | Cloud | 6 | 5 | 1 | 0 | 0 |
| [CLD-E07 Invites and smart links](cloud.md#cld-e07--invites-and-smart-links) | Cloud | 4 | 2 | 2 | 0 | 0 |
| [CORE-E06 Tracks and subtitles](core.md#epic-core-e06--tracks-and-subtitles) | Shared core | 5 | 3 | 2 | 0 | 0 |
| [CORE-E08 Downloads](core.md#epic-core-e08--downloads) | Shared core | 7 | 7 | 0 | 0 | 0 |
| [TVW-E02 10-foot experience](web.md#epic-tvw-e02--10-foot-experience) | Web + TV web | 10 | 8 | 2 | 0 | 0 |
| [APL-E06 Search](apple.md#epic-apl-e06--search) | Apple | 3 | 0 | 3 | 0 | 0 |
| [APL-E07 Playback engines](apple.md#epic-apl-e07--playback-engines) | Apple | 11 | 9 | 1 | 1 | 0 |
| [APL-E10 Downloads and offline (iPhone, iPad, Mac)](apple.md#epic-apl-e10--downloads-and-offline-iphone-ipad-mac) | Apple | 7 | 6 | 0 | 1 | 0 |
| [APL-E11 Music mode and CarPlay](apple.md#epic-apl-e11--music-mode-and-carplay) | Apple | 7 | 0 | 7 | 0 | 0 |
| [APL-E13 OS integrations](apple.md#epic-apl-e13--os-integrations) | Apple | 6 | 3 | 0 | 3 | 0 |
| [APL-E15 Accessibility](apple.md#epic-apl-e15--accessibility) | Apple | 5 | 4 | 1 | 0 | 0 |
| [APL-E17 Distribution and store readiness](apple.md#epic-apl-e17--distribution-and-store-readiness) | Apple | 5 | 4 | 1 | 0 | 0 |
| [APL-E18 Diagnostics and privacy](apple.md#epic-apl-e18--diagnostics-and-privacy) | Apple | 2 | 1 | 1 | 0 | 0 |
| [AND-E06 Search](android.md#epic-and-e06--search) | Android | 3 | 0 | 3 | 0 | 0 |
| [AND-E07 Playback engines and output](android.md#epic-and-e07--playback-engines-and-output) | Android | 13 | 9 | 4 | 0 | 0 |
| [AND-E10 Downloads and offline (phone, tablet)](android.md#epic-and-e10--downloads-and-offline-phone-tablet) | Android | 8 | 7 | 0 | 1 | 0 |
| [AND-E11 Music mode, session and Android Auto](android.md#epic-and-e11--music-mode-session-and-android-auto) | Android | 7 | 1 | 6 | 0 | 0 |
| [AND-E13 OS integrations](android.md#epic-and-e13--os-integrations) | Android | 6 | 2 | 2 | 2 | 0 |
| [AND-E14 Accessibility](android.md#epic-and-e14--accessibility) | Android | 5 | 4 | 1 | 0 | 0 |
| [AND-E16 Distribution and store readiness](android.md#epic-and-e16--distribution-and-store-readiness) | Android | 8 | 6 | 2 | 0 | 0 |
| [AND-E17 Diagnostics and privacy](android.md#epic-and-e17--diagnostics-and-privacy) | Android | 2 | 1 | 1 | 0 | 0 |

### Starts in Phase 3

| Epic | Area | Tickets | P0 | P1 | P2 | P3 |
|---|---|---|---|---|---|---|
| [SRV-E16 Downloads for offline](server.md#srv-e16--downloads-for-offline) | Server | 4 | 4 | 0 | 0 | 0 |
| [CLD-E06 Push notifications](cloud.md#cld-e06--push-notifications) | Cloud | 3 | 0 | 3 | 0 | 0 |
| [DSK-E04 Audio](desktop.md#epic-dsk-e04--audio) | Desktop | 6 | 4 | 2 | 0 | 0 |
| [DSK-E05 Desktop integrations and HTPC mode](desktop.md#epic-dsk-e05--desktop-integrations-and-htpc-mode) | Desktop | 9 | 6 | 2 | 1 | 0 |
| [APL-E12 Casting, AirPlay and hand-off](apple.md#epic-apl-e12--casting-airplay-and-hand-off) | Apple | 5 | 1 | 3 | 1 | 0 |
| [AND-E12 Casting and hand-off](android.md#epic-and-e12--casting-and-hand-off) | Android | 4 | 0 | 3 | 1 | 0 |
| [AND-E18 Large screens](android.md#epic-and-e18--large-screens) | Android | 2 | 0 | 1 | 1 | 0 |

### Starts in Phase 4

| Epic | Area | Tickets | P0 | P1 | P2 | P3 |
|---|---|---|---|---|---|---|
| [SRV-E17 Backup, restore and migration](server.md#srv-e17--backup-restore-and-migration) | Server | 7 | 6 | 1 | 0 | 0 |
| [TVW-E04 Packaging and stores](web.md#epic-tvw-e04--packaging-and-stores) | Web + TV web | 7 | 7 | 0 | 0 | 0 |
| [DSK-E06 Packaging, updates and signing prep](desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep) | Desktop | 8 | 5 | 2 | 1 | 0 |
| [DSK-E07 Quality and accessibility](desktop.md#epic-dsk-e07--quality-and-accessibility) | Desktop | 6 | 5 | 1 | 0 | 0 |
| [DSK-E08 Qt 6/QML fallback (only if DSK-002 chooses it)](desktop.md#epic-dsk-e08--qt-6qml-fallback-only-if-dsk-002-chooses-it) | Desktop | 5 | 0 | 0 | 0 | 5 |
| [APL-E14 Mac app](apple.md#epic-apl-e14--mac-app) | Apple | 7 | 3 | 2 | 2 | 0 |

### Starts in Phase 5

| Epic | Area | Tickets | P0 | P1 | P2 | P3 |
|---|---|---|---|---|---|---|
| [SRV-E13 Plugins](server.md#srv-e13--plugins) | Server | 5 | 0 | 4 | 1 | 0 |
| [CLD-E09 Entitlements (only if the business model needs them)](cloud.md#cld-e09--entitlements-only-if-the-business-model-needs-them) | Cloud | 3 | 0 | 0 | 3 | 0 |
| [CLD-E10 Security and later phases](cloud.md#cld-e10--security-and-later-phases) | Cloud | 5 | 2 | 1 | 1 | 1 |
| [TVW-E03 TV playback and capability probes](web.md#epic-tvw-e03--tv-playback-and-capability-probes) | Web + TV web | 8 | 7 | 1 | 0 | 0 |
| [DS-E14 Should-have and later](design-system.md#ds-e14--should-have-and-later-extend-the-system-after-v1) | Design system | 6 | 0 | 2 | 2 | 2 |

### Starts in Phase 6

| Epic | Area | Tickets | P0 | P1 | P2 | P3 |
|---|---|---|---|---|---|---|
| [SRV-E21 Later phases (placeholders)](server.md#srv-e21--later-phases-placeholders) | Server | 6 | 0 | 1 | 3 | 2 |
| [APL-E19 Watch together (Phase 6)](apple.md#epic-apl-e19--watch-together-phase-6) | Apple | 2 | 0 | 0 | 2 | 0 |
| [APL-E20 Later platforms](apple.md#epic-apl-e20--later-platforms) | Apple | 2 | 0 | 0 | 1 | 1 |
| [AND-E19 Watch together (Phase 6)](android.md#epic-and-e19--watch-together-phase-6) | Android | 1 | 0 | 0 | 1 | 0 |

### Starts in Phase 7

| Epic | Area | Tickets | P0 | P1 | P2 | P3 |
|---|---|---|---|---|---|---|
| [TVW-E10 Later](web.md#epic-tvw-e10--later-low-end-tv-renderer) | Web + TV web | 2 | 0 | 0 | 0 | 2 |

