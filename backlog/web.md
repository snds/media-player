# Backlog: web app and TV web (`WEB`, `TVW`)

Plan: [plans/03-web-and-tv-web.md](../plans/03-web-and-tv-web.md). Format: [program plan §8](../plans/00-program-plan.md).
`WEB` = browser app, admin console and shared web packages. `TVW` = LG webOS, Samsung Tizen and Fire TV Vega OS shells.
Priority: `P0` must for its phase · `P1` should · `P2` could · `P3` later. Size: `S` ≤ 3 days · `M` ≤ 2 weeks · `L` ≤ 4 weeks · `XL` split first.

### Epic WEB-E01 — Foundations and spikes
Stand up one web codebase that every shell can use.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| WEB-001 | Create web monorepo (Solid, TypeScript, Vite) with apps and packages layout | infra | P0 | 0 | S | — | A10 | Browser app builds and deploys a hello screen from CI. |
| WEB-002 | Spike: Solid rail screen performance on 2021 LG and Samsung | spike | P0 | 0 | M | WEB-001 | D5 | Focus ≤ 100 ms p95 and scroll ≥ 50 fps with 6 rails × 30 posters, or fallback recorded. |
| WEB-003 | Spike: browser direct-play reach on reference library | spike | P0 | 0 | S | WEB-001 | D1 | Share of files needing no video transcode measured per browser. |
| WEB-004 | Spike: JASSUB ASS rendering on 2021 TVs | spike | P1 | 0 | S | WEB-001 | D7 | Typical anime tracks render with no dropped subtitle frames, or burn-in rule recorded. |
| WEB-005 | Decision: lint rule banning a second UI paradigm | decision | P0 | 0 | S | WEB-001 | — | CI blocks imports of React, jQuery or other UI frameworks. |
| WEB-006 | Wire generated CSS-variable tokens from the design system | infra | P0 | 0 | S | WEB-001 | A9 | Token changes flow to the web build with no hand edits. |
| WEB-007 | Bundle-size and performance budgets in CI | test | P0 | 1 | S | WEB-001 | D5 | CI fails when initial JS > 180 KB (browser) or > 220 KB (TV). |

### Epic WEB-E02 — Shared packages
Build the pieces every shell shares.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| WEB-010 | Generate TypeScript API client and WebSocket events from OpenAPI | feature | P0 | 1 | M | WEB-001 | A3 | Client regenerates in CI; contract tests pass against the server. |
| WEB-011 | Cache-first data layer on IndexedDB | feature | P0 | 1 | M | WEB-010 | J4, D5 | Home renders from cache before the network returns. |
| WEB-012 | Live store updates from WebSocket events | feature | P0 | 1 | S | WEB-010 | D8, J13 | Progress from another device appears within 2 s. |
| WEB-013 | PlayerAdapter interface and event model | feature | P0 | 1 | S | WEB-001 | A1 | One interface used by every adapter; documented. |
| WEB-014 | Capability probe package (browser) | feature | P0 | 1 | M | WEB-013 | D1 | Probe reports codecs, HDR and audio to the server at start. |
| WEB-015 | Load core decision WASM with TypeScript fallback | feature | P1 | 1 | S | WEB-014 | A2 | Decision runs via WASM where available, TS otherwise, same results. |
| WEB-016 | Focus package: Solid wrappers over Norigin spatial navigation | feature | P0 | 1 | L | WEB-001 | D5, A10 | FocusRow, FocusGrid and FocusTrap work with D-pad, keyboard and pointer. |
| WEB-017 | Focus "never lost" recovery and walk tests | test | P0 | 1 | M | WEB-016 | D5 | Automated walk tests on every screen never leave focus on nothing. |
| WEB-018 | Component library on Ark UI with our tokens | feature | P0 | 1 | L | WEB-006 | A9, A10 | Core components pass axe and keyboard tests. |
| WEB-019 | Media components: poster card, rail, hero, details header | feature | P0 | 1 | L | WEB-018 | J4 | Components match design specs in all states and both form factors. |
| WEB-020 | i18n package with plural rules and right-to-left support | feature | P0 | 1 | M | WEB-001 | — | All strings externalised; RTL layout snapshot tests pass. |

### Epic WEB-E03 — Browser watch experience
Daily watching in a browser, at home and away.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| WEB-030 | Design: browser IA, top bar with pinnable libraries | design | P0 | 1 | M | — | D6, J4 | Approved IA with pin/reorder/hide flows. |
| WEB-031 | Design: five states for every watch screen | design | P0 | 1 | M | WEB-030 | D4, D5 | Loading, loaded, empty, error, offline designed for each screen. |
| WEB-032 | Home screen with continue watching, next up and library rails | feature | P0 | 1 | M | WEB-011, WEB-019 | J4, D6 | Rail order matches the core rail spec. |
| WEB-033 | Library grid with sort, filter and A–Z jump | feature | P0 | 1 | M | WEB-019 | J4 | 10k-item library scrolls at 60 fps (virtualised). |
| WEB-034 | Details pages for movie, show, season and episode | feature | P0 | 1 | M | WEB-019 | J4, J9 | Versions and languages are visible before pressing play. |
| WEB-035 | Search with grouped results | feature | P0 | 1 | M | WEB-010 | J14 | First results in ≤ 150 ms on LAN. |
| WEB-036 | Profile picker, kids profiles and PIN entry | feature | P0 | 1 | M | WEB-018 | J10, R6 | Child profiles cannot reach content above their ceiling. |
| WEB-037 | Personal settings: subtitles style, quality, language | feature | P0 | 1 | S | WEB-018 | J9 | Settings sync to other devices. |
| WEB-038 | Pin, reorder and hide libraries and rails | feature | P0 | 1 | S | WEB-032 | D6 | User order persists and syncs. |
| WEB-039 | Pairing approval page for TV device codes | feature | P0 | 1 | S | WEB-010 | J3 | Entering a code pairs the TV in under 60 s end to end. |
| WEB-040 | Guest invite landing page with smart app links | feature | P0 | 1 | M | WEB-010 | J6, D12 | Guest is watching in < 3 min in moderated tests. |
| WEB-041 | Music mode in browser: home, album, artist, queue, now playing | feature | P1 | 2 | L | WEB-019 | J8, D16 | Gapless album playback in Chrome and Safari. |
| WEB-042 | Shared-element transitions with View Transitions API | feature | P2 | 2 | S | WEB-034 | — | Poster → details transition; reduced-motion fallback. |

### Epic WEB-E04 — Browser player
Honest, capable playback within browser limits.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| WEB-050 | Design: player chrome, track panel and stream-details panel | design | P0 | 1 | M | — | J5, J9, D4 | Approved designs for pointer, keyboard and touch. |
| WEB-051 | MSE player adapter with hls.js; native HLS in Safari | feature | P0 | 1 | L | WEB-013 | D1 | Reference library plays per S-WEB-2 results in all four browsers. |
| WEB-052 | Player chrome with auto-hide and keyboard shortcuts | feature | P0 | 1 | M | WEB-050, WEB-051 | J4 | All shortcuts work; controls hide after 3 s. |
| WEB-053 | Trickplay scrubber with chapter marks | feature | P0 | 1 | M | WEB-052 | J4 | Thumbnails appear within 100 ms of hover. |
| WEB-054 | Audio and subtitle track panel with clear labels | feature | P0 | 1 | M | WEB-052 | J9, D7 | Track choice remembered per show and profile. |
| WEB-055 | ASS via JASSUB; PGS canvas renderer; WebVTT native | feature | P0 | 1 | L | WEB-051 | D7 | No server burn-in for ASS/PGS in Chrome, Edge, Safari, Firefox. |
| WEB-056 | Stream-details panel with decision reasons | feature | P0 | 1 | M | WEB-051 | D4, J5 | Shows direct play/stream/transcode and plain-language reasons. |
| WEB-057 | Skip intro, skip credits and up-next overlays | feature | P0 | 1 | M | WEB-052 | J4 | Overlays appear at server markers and can be dismissed. |
| WEB-058 | Picture-in-Picture and media session controls | feature | P1 | 2 | S | WEB-051 | — | OS media keys and PiP work in Chrome and Safari. |
| WEB-059 | "Report a problem" from the player | feature | P0 | 1 | S | WEB-056 | J12 | Report attaches the session log only with user consent. |
| WEB-060 | Playback matrix tests across browsers | test | P0 | 1 | M | WEB-051 | D1 | Play-start, seek and track switch automated in CI for 4 browsers. |

### Epic WEB-E05 — Admin console
Set up, run and fix the server from one place.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| WEB-070 | Design: manage-surface IA and setup wizard | design | P0 | 0 | M | — | J1, D13 | Approved flows for wizard, libraries, users, remote access, health. |
| WEB-071 | Setup wizard (owner, folders, type detection, remote access) | feature | P0 | 1 | L | WEB-070, WEB-010 | J1, D13 | First play on a TV in < 10 min in moderated tests. |
| WEB-072 | Libraries management with live scan progress | feature | P0 | 1 | M | WEB-071 | J1 | Items appear during scan; scan never blocks the UI. |
| WEB-073 | Users, roles and invites | feature | P0 | 1 | M | WEB-071 | J6, R1–R8 | Admin creates invite links with library and quality limits. |
| WEB-074 | Devices list with revoke | feature | P0 | 1 | S | WEB-073 | R7 | Revoking a device signs it out within 10 s. |
| WEB-075 | Remote access status and guided fixes | feature | P0 | 1 | M | WEB-071 | J1, D11 | Shows route in use and a named fix when unreachable. |
| WEB-076 | Overview dashboard: sessions, transcodes, CPU/GPU | feature | P0 | 1 | M | WEB-012 | J12 | Live session list updates every 2 s. |
| WEB-077 | Session timeline diagnostics with one-tap fixes | feature | P0 | 1 | L | WEB-076 | J12, D4 | Top 10 failure causes show a plain explanation and a fix button. |
| WEB-078 | Playback and transcoding settings with hardware test | feature | P0 | 1 | M | WEB-071 | D13 | Hardware encoder auto-detected and tested from the UI. |
| WEB-079 | Backup, restore and migration screens | feature | P1 | 5 | M | WEB-071 | J16, D18 | Import from Plex/Jellyfin/Emby runs from the console. |
| WEB-080 | Metadata fix-match and bulk edit | feature | P1 | 6 | L | WEB-072 | J2, D14 | Mismatch fixed in 3 actions; locks survive rescans. |
| WEB-081 | Plugin management screens | feature | P2 | 6 | M | WEB-071 | — | Install, configure and remove sandboxed plugins. |
| WEB-082 | Code-split manage surface by role | infra | P0 | 1 | S | WEB-070 | — | Watch-only users never download admin code. |

### Epic WEB-E06 — Quality, accessibility and release
Ship a browser app people can rely on.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| WEB-090 | Unit and component test setup (Vitest, Solid Testing Library) | test | P0 | 0 | S | WEB-001 | — | Tests run on every PR. |
| WEB-091 | Playwright end-to-end suite for watch and admin flows | test | P0 | 1 | M | WEB-032, WEB-071 | J1, J4, J6 | J1, J4, J6 automated and green. |
| WEB-092 | axe accessibility checks in CI | test | P0 | 1 | S | WEB-018 | P10 | No serious axe violations on key screens. |
| WEB-093 | Manual screen-reader pass (VoiceOver, NVDA) per release | test | P0 | 2 | S | WEB-092 | P10 | Checklist signed off each release. |
| WEB-094 | Visual regression snapshots per theme and form factor | test | P1 | 1 | M | WEB-019 | — | Snapshot diffs reviewed on PRs. |
| WEB-095 | WCAG 2.2 AA audit before beta | test | P0 | 3 | M | WEB-093 | P10 | External or internal audit report with all AA issues fixed. |
| WEB-096 | Lighthouse CI performance budgets | test | P0 | 1 | S | WEB-007 | D5 | Warm home ≤ 1.0 s on reference laptop profile. |
| WEB-097 | Web app developer guide and adapter docs | docs | P0 | 1 | S | WEB-013 | — | New developer can add a screen in a day. |

### Epic TVW-E01 — TV web foundations and spikes
Make TV web viable before building it out.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| TVW-001 | Confirm browser engine versions per webOS/Tizen/Vega model year | spike | P0 | 0 | S | — | D5 | Table of engine versions and JS features per model year. |
| TVW-002 | Spike: Solid TV build as a Vega OS web app | spike | P0 | 0 | M | WEB-002 | D5 | Budgets met on Fire TV Stick 4K Max and HEVC/HDR10 plays, or RN-for-Vega fallback decided. |
| TVW-003 | Spike: Tizen AVPlay vs `<video>` for HDR10+ and track switching | spike | P0 | 0 | S | — | D2, D7 | One path passes the matrix; per-model choice recorded. |
| TVW-004 | Decision: TV support floor (2021+) and fallback list | decision | P0 | 0 | S | TVW-001 | — | Published supported-models list. |
| TVW-005 | TV build target with legacy transpile and polyfills | infra | P0 | 1 | M | WEB-001, TVW-001 | D5 | TV bundle runs on the oldest supported engine. |
| TVW-006 | TV device lab with remote-key injection and nightly runs | infra | P0 | 2 | M | TVW-005 | D5 | Nightly report of budgets per lab device. |

### Epic TVW-E02 — 10-foot experience
A TV app that feels native.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| TVW-010 | Design: 10-foot IA with left rail and pinned libraries | design | P0 | 2 | M | — | D5, D6 | Approved IA with overscan-safe layouts at 1920×1080. |
| TVW-011 | Design: TV focus states and remote key map per platform | design | P0 | 2 | S | TVW-010 | D5 | Focus visible at 3 m; every action reachable with D-pad + OK + Back. |
| TVW-012 | Left navigation rail with expand-on-focus | feature | P0 | 5 | M | WEB-016, TVW-010 | D6 | Libraries are one press away from any screen. |
| TVW-013 | 10-foot home, library grid, details and search screens | feature | P0 | 5 | L | TVW-012 | J4, J14 | All screens pass walk tests and budgets on lab TVs. |
| TVW-014 | On-screen keyboard and platform voice search hand-off | feature | P1 | 5 | M | TVW-013 | J14 | Search works with keyboard; voice where platform allows. |
| TVW-015 | Pairing screen with code and QR | feature | P0 | 5 | S | WEB-039 | J3 | Paired in < 60 s without typing on the TV. |
| TVW-016 | TV player OSD with seek acceleration and overlays | feature | P0 | 5 | M | WEB-052 | J4, J5 | Hold-to-seek accelerates 10 → 30 → 60 s; overlays take focus. |
| TVW-017 | Per-platform remote key tables (webOS, Tizen, Vega) | feature | P0 | 5 | S | TVW-011 | D5 | Back, media and colour keys behave per spec on each platform. |
| TVW-018 | LG Magic Remote pointer support | feature | P1 | 5 | S | WEB-016 | D5 | Pointer hover focuses; D-pad resumes from that item. |
| TVW-019 | Voice-guide announcements (LG Audio Guidance, Samsung Voice Guide) | feature | P0 | 5 | M | TVW-013 | P10 | Focus changes and player state are announced. |

### Epic TVW-E03 — TV playback and capability probes
Let the TV's own hardware do the work, and know its limits.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| TVW-030 | webOS player adapter on platform `<video>` | feature | P0 | 5 | M | WEB-013 | D1, D2 | HDR10, HLG and Dolby Vision play directly on LG lab TVs. |
| TVW-031 | Tizen AVPlay player adapter | feature | P0 | 5 | M | TVW-003 | D1, D2 | HDR10 and HDR10+ play directly on Samsung lab TVs. |
| TVW-032 | Vega OS player adapter | feature | P0 | 5 | M | TVW-002 | D1, D2 | HEVC, HDR10 and track switching work on the Vega lab stick. |
| TVW-033 | Capability probes for webOS, Tizen and Vega | feature | P0 | 5 | M | WEB-014 | D1, D3 | Probe reports codecs, HDR and audio per device at start. |
| TVW-034 | Per-model override table (Samsung no DV/DTS, LG 2020+ no DTS) | feature | P0 | 5 | S | TVW-033 | D3 | Overrides apply and server converts unsupported audio. |
| TVW-035 | Re-probe on display or audio output change | feature | P1 | 5 | S | TVW-033 | D3 | Connecting a soundbar updates the profile and next decision. |
| TVW-036 | Subtitles on TV: JASSUB where CPU allows, else explained burn-in | feature | P0 | 5 | M | WEB-055, WEB-004 | D7 | Heavy tracks fall back with a visible reason. |
| TVW-037 | TV playback matrix tests on lab devices | test | P0 | 5 | M | TVW-030, TVW-031, TVW-032 | D1, D2 | Reference library results recorded per TV each night. |

### Epic TVW-E04 — Packaging and stores
Get onto LG, Samsung and Amazon stores.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| TVW-040 | webOS `.ipk` packaging script and appinfo | infra | P0 | 4 | S | TVW-005 | — | CI produces an installable `.ipk` for lab TVs. |
| TVW-041 | Tizen `.wgt` packaging with certificate placeholders | infra | P0 | 4 | S | TVW-005 | — | CI produces a `.wgt`; signing slots exist but stay empty. |
| TVW-042 | Vega OS web-app packaging and manifest | infra | P0 | 4 | S | TVW-002 | — | CI produces a Vega package installable in developer mode. |
| TVW-043 | LG Content Store submission | infra | P0 | 5 | M | TVW-040 | — | Submission accepted. |
| TVW-044 | Samsung Apps TV submission | infra | P0 | 5 | M | TVW-041 | — | Submission accepted. |
| TVW-045 | Amazon Appstore (Vega) submission alongside Fire OS listing | infra | P0 | 5 | M | TVW-042 | — | Vega listing live; Fire OS listing unaffected. |
| TVW-046 | Store assets and listing copy per TV store | design | P0 | 5 | S | — | — | Screenshots and copy approved per store. |

### Epic TVW-E10 — Later: low-end TV renderer
Only if Solid DOM is too slow on older or cheaper TVs.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| TVW-090 | Evaluate Lightning renderer for pre-2021 TVs | spike | P3 | 7 | M | WEB-002 | D5 | Business case and performance results recorded. |
| TVW-091 | React Native for Vega shell (if TVW-002 fails) | feature | P3 | 7 | L | TVW-002 | D5 | Native player hosted; tokens reused; budgets met. |
