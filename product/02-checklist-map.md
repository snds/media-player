# Checklist map

_Status: tracking view for Sean. Nothing is built. Written 2026-10-29._
_Parent: [00-product-plan.md](00-product-plan.md) (tiers, decisions) and [01-roadmap.md](01-roadmap.md) (checkpoint definitions). Every row here is also a row in [checkpoints.csv](checkpoints.csv) (445 item rows plus a header, all `todo`) for import into GitHub Issues, Linear or Jira._

## How to use this page

- **Answer first:** tick boxes here as work lands; the checkpoint passes when its **Entry** and **Exit** boxes and every item under it are ticked, or an unticked item has a written waiver from Sean.
- **Four views of the same work:**
  - **(a)** a grid: one row per surface (plus server, core, design system, cloud and program), one column per group of checkpoints. Use it to see "what does Apple TV still need?" at a glance.
  - **(b)** per-checkpoint checklists with ticket IDs and doc links. Use it in the checkpoint review.
  - **(c)** golden-path acceptance per surface (GP-1…GP-10 at the parity level the [parity matrix](../engineering/parity-matrix.md) promises). Use it in the lab.
  - **(d)** store readiness per store. Use it before every submission.
- **Ticket IDs** are final backlog IDs (the planning-set tickets were imported on 2026-10-29). Each links to its backlog file; search the ID there for its row.
- **Owner roles** are defined in [01-roadmap §4](01-roadmap.md#4-checkpoints).
- **Grid cells** start with the checkpoint number (`0.3` = CP-0.3). A dash means nothing is due for that row in that group.

---

## (a) Surface × checkpoint grid

### Phases 0–3

| Row | Phase 0 | CP-1.x | CP-2.x | CP-3.x |
|---|---|---|---|---|
| `tvos` | ☐ 0.2 OS floor 26: [APL-007](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions); [APL-008](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) +1<br>☐ 0.3 Apple playback spikes: [APL-001](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions); [APL-132](../backlog/apple.md#apl-e21--planning-set-v2-2026-10-29-apple-tv) +3<br>☐ 0.3 LAN TLS + APAC read: [APL-135](../backlog/apple.md#apl-e21--planning-set-v2-2026-10-29-apple-tv); [PGM-038](../backlog/program.md#pgm-e05--planning-set-v2-2026-10-29-decisions-and-tiers) | ☐ 1.2 Apple org account: [APL-006](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions)<br>☐ 1.3 skeletons sign in: [APL-013](../backlog/apple.md#epic-apl-e02--project-foundation); [APL-014](../backlog/apple.md#epic-apl-e02--project-foundation) | ☐ 2.1 TestFlight internal: [APL-119](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness)<br>☐ 2.2 Apple engines: [APL-055](../backlog/apple.md#epic-apl-e07--playback-engines); [APL-133](../backlog/apple.md#apl-e21--planning-set-v2-2026-10-29-apple-tv) +1<br>☐ 2.3 tvOS beta: [APL-097](../backlog/apple.md#epic-apl-e13--os-integrations); [APL-134](../backlog/apple.md#apl-e21--planning-set-v2-2026-10-29-apple-tv) +2<br>☐ 2.3 GP acceptance TV: [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance); [PGM-042](../backlog/program.md#pgm-e06--planning-set-v2-2026-10-29-lab-parity-and-walk-tests) | — |
| `ios` | ☐ 0.2 OS floor 26: [APL-007](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions); [APL-008](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) +1 | ☐ 1.2 Apple org account: [APL-006](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions)<br>☐ 1.2 CarPlay entitlement: [APL-089](../backlog/apple.md#epic-apl-e11--music-mode-and-carplay) | ☐ 2.3 pairing approver: [APL-034](../backlog/apple.md#epic-apl-e04--pairing-sign-in-and-profiles) | ☐ 3.1 iPhone internal: [APL-125](../backlog/apple.md#epic-apl-e18--diagnostics-and-privacy); [APL-140](../backlog/apple.md#apl-e22--planning-set-v2-2026-10-29-iphone-and-ipad) +1<br>☐ 3.2 iOS offline: [APL-079](../backlog/apple.md#epic-apl-e10--downloads-and-offline-iphone-ipad-mac); [APL-080](../backlog/apple.md#epic-apl-e10--downloads-and-offline-iphone-ipad-mac) +3<br>☐ 3.2 Cast senders: [APL-093](../backlog/apple.md#epic-apl-e12--casting-airplay-and-hand-off)<br>☐ 3.3 iOS public beta: [APL-142](../backlog/apple.md#apl-e22--planning-set-v2-2026-10-29-iphone-and-ipad); [APL-116](../backlog/apple.md#epic-apl-e16--quality-performance-and-device-lab)<br>☐ 3.3 GP acceptance mobile: [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance); [PGM-041](../backlog/program.md#pgm-e06--planning-set-v2-2026-10-29-lab-parity-and-walk-tests) |
| `ipados` | ☐ 0.2 OS floor 26: [APL-007](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions); [APL-008](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) +1 | ☐ 1.2 Apple org account: [APL-006](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) | — | ☐ 3.1 iPad layouts: [APL-023](../backlog/apple.md#epic-apl-e03--design-system-on-apple); [APL-144](../backlog/apple.md#apl-e22--planning-set-v2-2026-10-29-iphone-and-ipad) +1<br>☐ 3.3 iOS public beta: [APL-142](../backlog/apple.md#apl-e22--planning-set-v2-2026-10-29-iphone-and-ipad); [APL-116](../backlog/apple.md#epic-apl-e16--quality-performance-and-device-lab)<br>☐ 3.3 GP acceptance mobile: [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance); [PGM-041](../backlog/program.md#pgm-e06--planning-set-v2-2026-10-29-lab-parity-and-walk-tests) |
| `macos` | ☐ 0.2 OS floor 26: [APL-007](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions); [APL-008](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) +1 | ☐ 1.2 Apple org account: [APL-006](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) | — | — |
| `android-tv` | ☐ 0.2 API 28 + ABIs: [AND-008](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions); [AND-009](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) +1<br>☐ 0.3 Media3 matrix: [AND-001](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions); [AND-002](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) +2 | ☐ 1.2 Play org account: [AND-006](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions)<br>☐ 1.2 Engage application: [AND-133](../backlog/android.md#and-e21--planning-set-v2-2026-10-29-android-tv-and-google-tv)<br>☐ 1.3 skeletons sign in: [AND-014](../backlog/android.md#epic-and-e02--project-foundation); [AND-016](../backlog/android.md#epic-and-e02--project-foundation) | ☐ 2.1 Play internal track: [AND-118](../backlog/android.md#epic-and-e16--distribution-and-store-readiness); [AND-135](../backlog/android.md#and-e21--planning-set-v2-2026-10-29-android-tv-and-google-tv)<br>☐ 2.2 Android output: [AND-060](../backlog/android.md#epic-and-e07--playback-engines-and-output); [AND-061](../backlog/android.md#epic-and-e07--playback-engines-and-output) +1<br>☐ 2.3 Android TV beta: [AND-100](../backlog/android.md#epic-and-e13--os-integrations); [AND-134](../backlog/android.md#and-e21--planning-set-v2-2026-10-29-android-tv-and-google-tv) +1<br>☐ 2.3 GP acceptance TV: [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance); [PGM-042](../backlog/program.md#pgm-e06--planning-set-v2-2026-10-29-lab-parity-and-walk-tests) | ☐ 3.2 Cast Connect: [AND-137](../backlog/android.md#and-e21--planning-set-v2-2026-10-29-android-tv-and-google-tv) |
| `fire-os` | ☐ 0.2 API 28 + ABIs: [AND-008](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions); [AND-009](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) +1<br>☐ 0.3 Media3 matrix: [AND-001](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions); [AND-002](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) +2 | ☐ 1.2 Amazon account: [AND-007](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) | ☐ 2.1 amazon variant + LAT: [AND-151](../backlog/android.md#and-e23--planning-set-v2-2026-10-29-fire-os); [AND-119](../backlog/android.md#epic-and-e16--distribution-and-store-readiness)<br>☐ 2.2 Android output: [AND-060](../backlog/android.md#epic-and-e07--playback-engines-and-output); [AND-061](../backlog/android.md#epic-and-e07--playback-engines-and-output) +1<br>☐ 2.3 Fire OS beta: [AND-119](../backlog/android.md#epic-and-e16--distribution-and-store-readiness); [AND-150](../backlog/android.md#and-e23--planning-set-v2-2026-10-29-fire-os)<br>☐ 2.3 GP acceptance TV: [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance); [PGM-042](../backlog/program.md#pgm-e06--planning-set-v2-2026-10-29-lab-parity-and-walk-tests) | — |
| `android-mobile` | ☐ 0.1 signing keys: [AND-012](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions); [AND-141](../backlog/android.md#and-e22--planning-set-v2-2026-10-29-phone-tablet-and-car)<br>☐ 0.2 API 28 + ABIs: [AND-008](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions); [AND-009](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) +1 | ☐ 1.2 Play org account: [AND-006](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) | ☐ 2.3 pairing approver: [AND-034](../backlog/android.md#epic-and-e04--pairing-sign-in-and-profiles) | ☐ 3.1 adaptive layouts: [AND-128](../backlog/android.md#epic-and-e18--large-screens); [AND-142](../backlog/android.md#and-e22--planning-set-v2-2026-10-29-phone-tablet-and-car)<br>☐ 3.2 Android offline: [AND-082](../backlog/android.md#epic-and-e10--downloads-and-offline-phone-tablet); [AND-083](../backlog/android.md#epic-and-e10--downloads-and-offline-phone-tablet) +3<br>☐ 3.2 Cast senders: [AND-096](../backlog/android.md#epic-and-e12--casting-and-hand-off)<br>☐ 3.3 Android beta: [AND-122](../backlog/android.md#epic-and-e16--distribution-and-store-readiness); [AND-115](../backlog/android.md#epic-and-e15--quality-performance-and-device-lab)<br>☐ 3.3 GP acceptance mobile: [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance); [PGM-041](../backlog/program.md#pgm-e06--planning-set-v2-2026-10-29-lab-parity-and-walk-tests) |
| `vega-os` | ☐ 0.1 Vega lab devices (if DR-48 approves): [TVW-106](../backlog/web.md#tvw-e13--planning-set-v2-2026-10-29-vega-os)<br>☐ 0.3 WASM full + tv-lite: [CORE-097](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates); [CORE-004](../backlog/core.md#epic-core-e01--foundations-and-spikes)<br>☐ 0.3 Vega spikes: [TVW-002](../backlog/web.md#epic-tvw-e01--tv-web-foundations-and-spikes); [TVW-108](../backlog/web.md#tvw-e13--planning-set-v2-2026-10-29-vega-os) +3 | — | ☐ 2.3 Vega dev-mode alpha: [TVW-108](../backlog/web.md#tvw-e13--planning-set-v2-2026-10-29-vega-os) | ☐ 3.4 Vega host + player: [TVW-110](../backlog/web.md#tvw-e13--planning-set-v2-2026-10-29-vega-os); [TVW-032](../backlog/web.md#epic-tvw-e03--tv-playback-and-capability-probes) +2<br>☐ 3.4 Vega discovery + package: [TVW-112](../backlog/web.md#tvw-e14--planning-set-v2-2026-10-29-tv-pairing-and-discovery); [TVW-042](../backlog/web.md#epic-tvw-e04--packaging-and-stores) |
| `webos` | ☐ 0.2 TV floor 2021: [TVW-004](../backlog/web.md#epic-tvw-e01--tv-web-foundations-and-spikes)<br>☐ 0.3 WASM full + tv-lite: [CORE-097](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates); [CORE-004](../backlog/core.md#epic-core-e01--foundations-and-spikes)<br>☐ 0.3 TV-web spikes: [WEB-002](../backlog/web.md#epic-web-e01--foundations-and-spikes); [WEB-003](../backlog/web.md#epic-web-e01--foundations-and-spikes) +3 | ☐ 1.3 TV build target: [TVW-005](../backlog/web.md#epic-tvw-e01--tv-web-foundations-and-spikes) | ☐ 2.1 LG account + lab: [TVW-095](../backlog/web.md#tvw-e11--planning-set-v2-2026-10-29-webos); [TVW-093](../backlog/web.md#tvw-e11--planning-set-v2-2026-10-29-webos) +1 | — |
| `tizen` | ☐ 0.2 TV floor 2021: [TVW-004](../backlog/web.md#epic-tvw-e01--tv-web-foundations-and-spikes)<br>☐ 0.3 WASM full + tv-lite: [CORE-097](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates); [CORE-004](../backlog/core.md#epic-core-e01--foundations-and-spikes)<br>☐ 0.3 TV-web spikes: [WEB-002](../backlog/web.md#epic-web-e01--foundations-and-spikes); [WEB-003](../backlog/web.md#epic-web-e01--foundations-and-spikes) +3 | ☐ 1.3 Partner Seller filed: [TVW-099](../backlog/web.md#tvw-e12--planning-set-v2-2026-10-29-tizen)<br>☐ 1.3 TV build target: [TVW-005](../backlog/web.md#epic-tvw-e01--tv-web-foundations-and-spikes) | ☐ 2.1 certificates: [TVW-100](../backlog/web.md#tvw-e12--planning-set-v2-2026-10-29-tizen) | — |
| `web` | — | ☐ 1.1 core in WASM: [WEB-015](../backlog/web.md#epic-web-e02--shared-packages); [CORE-118](../backlog/core.md#core-e13--planning-set-v2-2026-10-29-storage-identity-and-networking)<br>☐ 1.2 GP runner on web: [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance)<br>☐ 1.2 auth + HTTPS: [WEB-105](../backlog/web.md#web-e08--planning-set-v2-2026-10-29-browser-app-setup-and-casting)<br>☐ 1.2 watch + admin: [WEB-071](../backlog/web.md#epic-web-e05--admin-console); [WEB-073](../backlog/web.md#epic-web-e05--admin-console) +1 | — | ☐ 3.3 WCAG + PWA: [WEB-095](../backlog/web.md#epic-web-e06--quality-accessibility-and-release); [WEB-108](../backlog/web.md#web-e08--planning-set-v2-2026-10-29-browser-app-setup-and-casting) +1 |
| `windows` | ☐ 0.3 overlay gate: [DSK-001](../backlog/desktop.md#epic-dsk-e01--the-overlay-gate-phase-0); [DSK-085](../backlog/desktop.md#dsk-e09--planning-set-v2-2026-10-29-windows) +2 | — | — | — |
| `linux` | ☐ 0.3 renderer D-1: [DSK-091](../backlog/desktop.md#dsk-e10--planning-set-v2-2026-10-29-linux); [DSK-003](../backlog/desktop.md#epic-dsk-e01--the-overlay-gate-phase-0) +1 | — | ☐ 2.1 Flathub dry run: [DSK-093](../backlog/desktop.md#dsk-e10--planning-set-v2-2026-10-29-linux); [DSK-094](../backlog/desktop.md#dsk-e10--planning-set-v2-2026-10-29-linux) | — |
| `cast-receiver` | — | — | ☐ 2.1 Cast app ID: [WEB-098](../backlog/web.md#web-e07--planning-set-v2-2026-10-29-cast-web-receiver); [WEB-099](../backlog/web.md#web-e07--planning-set-v2-2026-10-29-cast-web-receiver) | ☐ 3.2 Cast receiver: [WEB-100](../backlog/web.md#web-e07--planning-set-v2-2026-10-29-cast-web-receiver); [WEB-101](../backlog/web.md#web-e07--planning-set-v2-2026-10-29-cast-web-receiver) +3 |
| `airplay` | — | — | — | ☐ 3.2 AirPlay: [APL-092](../backlog/apple.md#epic-apl-e12--casting-airplay-and-hand-off); [APL-153](../backlog/apple.md#apl-e24--planning-set-v2-2026-10-29-airplay-and-admin-actions) +1 |
| `car-audio` | — | ☐ 1.2 CarPlay entitlement: [APL-089](../backlog/apple.md#epic-apl-e11--music-mode-and-carplay) | — | ☐ 3.2 CarPlay + Android Auto: [APL-090](../backlog/apple.md#epic-apl-e11--music-mode-and-carplay); [AND-094](../backlog/android.md#epic-and-e11--music-mode-session-and-android-auto) +2 |
| `server` | ☐ 0.2 metadata licences: [SRV-059](../backlog/server.md#srv-e06--metadata)<br>☐ 0.2 FFmpeg + DV tool: [SRV-004](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions); [SRV-005](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions)<br>☐ 0.3 server spikes: [SRV-001](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions); [SRV-002](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions) +2 | ☐ 1.1 server skeleton: [SRV-010](../backlog/server.md#srv-e02--foundations); [SRV-011](../backlog/server.md#srv-e02--foundations) +3<br>☐ 1.1 scan + play API: [SRV-044](../backlog/server.md#srv-e05--library-and-scanner); [SRV-060](../backlog/server.md#srv-e07--playback-decision-and-sessions) +1<br>☐ 1.2 invites + detectors: [SRV-243](../backlog/server.md#srv-e25--planning-set-v2-2026-10-29-households-and-operations); [SRV-231](../backlog/server.md#srv-e23--planning-set-v2-2026-10-29-setup-checks-and-secure-address) +2<br>☐ 1.3 signed installers: [SRV-190](../backlog/server.md#srv-e19--distribution); [SRV-191](../backlog/server.md#srv-e19--distribution) +5<br>☐ 1.3 Synology compose path: [SRV-238](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review)<br>☐ 1.3 remote access v1: [SRV-120](../backlog/server.md#srv-e12--remote-access); [SRV-121](../backlog/server.md#srv-e12--remote-access) +2<br>☐ 1.3 secure-home consent: [SRV-228](../backlog/server.md#srv-e23--planning-set-v2-2026-10-29-setup-checks-and-secure-address)<br>☐ 1.3 demo server built: [SRV-236](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review) | ☐ 2.1 demo server live: [SRV-236](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review)<br>☐ 2.1 signed media URLs: [SRV-223](../backlog/server.md#srv-e22--planning-set-v2-2026-10-29-receivers-and-media-delivery); [SRV-224](../backlog/server.md#srv-e22--planning-set-v2-2026-10-29-receivers-and-media-delivery)<br>☐ 2.2 Dolby Vision: [SRV-E09](../backlog/server.md#srv-e09--dolby-vision) (epic) | ☐ 3.2 download API: [SRV-160](../backlog/server.md#srv-e16--downloads-for-offline); [SRV-161](../backlog/server.md#srv-e16--downloads-for-offline) +2<br>☐ 3.3 server public beta: [SRV-196](../backlog/server.md#srv-e19--distribution); [SRV-239](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review) |
| `core` | ☐ 0.3 bindings + sync: [CORE-002](../backlog/core.md#epic-core-e01--foundations-and-spikes); [CORE-003](../backlog/core.md#epic-core-e01--foundations-and-spikes) +1<br>☐ 0.3 headless runtime: [CORE-095](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates); [CORE-096](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates)<br>☐ 0.3 WASM full + tv-lite: [CORE-097](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates); [CORE-004](../backlog/core.md#epic-core-e01--foundations-and-spikes)<br>☐ 0.3 adapter contract v0: [CORE-127](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) | ☐ 1.1 screens/nav/i18n/flags: [CORE-098](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates); [CORE-102](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates) +2<br>☐ 1.1 capability model: [CORE-040](../backlog/core.md#epic-core-e05--playback-decision-and-media-info); [CORE-107](../backlog/core.md#core-e12--planning-set-v2-2026-10-29-player-capabilities-and-session-timeline) +1<br>☐ 1.1 conformance gates: [CORE-100](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates); [CORE-101](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates) +1<br>☐ 1.1 native packages: [CORE-010](../backlog/core.md#epic-core-e02--build-and-distribution); [CORE-011](../backlog/core.md#epic-core-e02--build-and-distribution)<br>☐ 1.2 notice levels + invariants: [CORE-136](../backlog/core.md#core-e15--planning-set-v2-2026-10-29-experience-behaviours); [CORE-135](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) | ☐ 2.1 player FSM: [CORE-110](../backlog/core.md#core-e12--planning-set-v2-2026-10-29-player-capabilities-and-session-timeline); [CORE-108](../backlog/core.md#core-e12--planning-set-v2-2026-10-29-player-capabilities-and-session-timeline)<br>☐ 2.2 decision golden: [CORE-046](../backlog/core.md#epic-core-e05--playback-decision-and-media-info); [CORE-109](../backlog/core.md#core-e12--planning-set-v2-2026-10-29-player-capabilities-and-session-timeline) +2 | ☐ 3.1 downloads + remote: [CORE-071](../backlog/core.md#epic-core-e08--downloads); [CORE-074](../backlog/core.md#epic-core-e08--downloads) +1<br>☐ 3.2 airplane-mode suite: [CORE-076](../backlog/core.md#epic-core-e08--downloads) |
| `design-system` | ☐ 0.1 pattern audit: [DS-001](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name); [DS-002](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name)<br>☐ 0.2 visual direction: [DS-003](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name); [DS-005](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name)<br>☐ 0.3 TV design spikes: [DS-004](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name); [DS-011](../backlog/design-system.md#ds-e02--token-pipeline-one-token-source-builds-swift-kotlin-css-and-figma) +1<br>☐ 0.3 token pipeline: [DS-010](../backlog/design-system.md#ds-e02--token-pipeline-one-token-source-builds-swift-kotlin-css-and-figma); [DS-012](../backlog/design-system.md#ds-e02--token-pipeline-one-token-source-builds-swift-kotlin-css-and-figma) +2 | ☐ 1.1 Figma + components: [DS-015](../backlog/design-system.md#ds-e02--token-pipeline-one-token-source-builds-swift-kotlin-css-and-figma); [DS-016](../backlog/design-system.md#ds-e02--token-pipeline-one-token-source-builds-swift-kotlin-css-and-figma)<br>☐ 1.1 TV wireframes: [DS-156](../backlog/design-system.md#ds-e15--planning-set-v2-2026-10-29-experience-designs-and-checks)<br>☐ 1.2 admin designs: [SRV-141](../backlog/server.md#srv-e14--admin-console-design-specs-built-by-web-team); [SRV-142](../backlog/server.md#srv-e14--admin-console-design-specs-built-by-web-team) +3 | ☐ 2.3 TV system: [TVW-010](../backlog/web.md#epic-tvw-e02--10-foot-experience); [TVW-011](../backlog/web.md#epic-tvw-e02--10-foot-experience) | — |
| `cloud` | ☐ 0.2 cloud scope: [CLD-003](../backlog/cloud.md#cld-e01--charter-privacy-and-decisions); [CLD-004](../backlog/cloud.md#cld-e01--charter-privacy-and-decisions) | ☐ 1.3 cloud v1: [CLD-010](../backlog/cloud.md#cld-e02--platform-and-operations); [CLD-012](../backlog/cloud.md#cld-e02--platform-and-operations) +3 | — | — |
| `program` | ☐ 0.1 decision log: [PGM-035](../backlog/program.md#pgm-e05--planning-set-v2-2026-10-29-decisions-and-tiers)<br>☐ 0.1 clean-room note: [PGM-013](../backlog/program.md#pgm-e02--legal-and-licensing)<br>☐ 0.1 lab, if DR-48 approves: [PGM-020](../backlog/program.md#pgm-e03--device-lab-and-reference-media); [PGM-040](../backlog/program.md#pgm-e06--planning-set-v2-2026-10-29-lab-parity-and-walk-tests)<br>☐ 0.1 ref media v0: [PGM-021](../backlog/program.md#pgm-e03--device-lab-and-reference-media); [CORE-134](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance)<br>☐ 0.2 business model: [PGM-001](../backlog/program.md#pgm-e01--decisions-that-shape-scope)<br>☐ 0.2 funding model: [PGM-005](../backlog/program.md#pgm-e01--decisions-that-shape-scope)<br>☐ 0.2 music in v1: [PGM-003](../backlog/program.md#pgm-e01--decisions-that-shape-scope)<br>☐ 0.2 name search: [PGM-002](../backlog/program.md#pgm-e01--decisions-that-shape-scope)<br>☐ 0.2 tiers adopted: [PGM-036](../backlog/program.md#pgm-e05--planning-set-v2-2026-10-29-decisions-and-tiers)<br>☐ 0.2 LGPL counsel: [PGM-010](../backlog/program.md#pgm-e02--legal-and-licensing)<br>☐ 0.2 charter draft: [PGM-004](../backlog/program.md#pgm-e01--decisions-that-shape-scope)<br>☐ 0.3 parity matrix v0: [PGM-035](../backlog/program.md#pgm-e05--planning-set-v2-2026-10-29-decisions-and-tiers) | ☐ 1.1 threat model: [PGM-030](../backlog/program.md#pgm-e04--security-and-launch)<br>☐ 1.2 usability round 1: [PGM-032](../backlog/program.md#pgm-e04--security-and-launch); [PGM-043](../backlog/program.md#pgm-e06--planning-set-v2-2026-10-29-lab-parity-and-walk-tests)<br>☐ 1.3 playback matrix: [PGM-022](../backlog/program.md#pgm-e03--device-lab-and-reference-media) | ☐ 2.2 human checks + budgets: [CORE-132](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance); [CORE-133](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance)<br>☐ 2.3 parity sign-off TV: [PGM-041](../backlog/program.md#pgm-e06--planning-set-v2-2026-10-29-lab-parity-and-walk-tests) | ☐ 3.3 public beta programme: [PGM-033](../backlog/program.md#pgm-e04--security-and-launch)<br>☐ 3.3 Tier 3 review: [PGM-039](../backlog/program.md#pgm-e05--planning-set-v2-2026-10-29-decisions-and-tiers) |

### Phases 4–5

| Row | CP-4.x | CP-5.1 | CP-5.2–5.4 |
|---|---|---|---|
| `tvos` | — | — | ☐ 5.2 App Store submission: [APL-120](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness); [APL-121](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness) +2<br>☐ 5.3 App Store live: [APL-121](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness); [APL-107](../backlog/apple.md#epic-apl-e14--mac-app) |
| `ios` | — | — | ☐ 5.2 App Store submission: [APL-120](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness); [APL-121](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness) +2<br>☐ 5.3 App Store live: [APL-121](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness); [APL-107](../backlog/apple.md#epic-apl-e14--mac-app) |
| `ipados` | — | — | ☐ 5.2 App Store submission: [APL-120](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness); [APL-121](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness) +2<br>☐ 5.3 App Store live: [APL-121](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness); [APL-107](../backlog/apple.md#epic-apl-e14--mac-app) |
| `macos` | ☐ 4.1 Mac output: [APL-104](../backlog/apple.md#epic-apl-e14--mac-app); [APL-149](../backlog/apple.md#apl-e23--planning-set-v2-2026-10-29-mac) +2<br>☐ 4.2 Mac beta: [APL-107](../backlog/apple.md#epic-apl-e14--mac-app); [APL-152](../backlog/apple.md#apl-e23--planning-set-v2-2026-10-29-mac)<br>☐ 4.2 GP acceptance desktop: [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) | — | ☐ 5.2 App Store submission: [APL-120](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness); [APL-121](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness) +2<br>☐ 5.3 App Store live: [APL-121](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness); [APL-107](../backlog/apple.md#epic-apl-e14--mac-app) |
| `android-tv` | — | — | ☐ 5.2 Play + Amazon submission: [AND-120](../backlog/android.md#epic-and-e16--distribution-and-store-readiness); [AND-121](../backlog/android.md#epic-and-e16--distribution-and-store-readiness) +3<br>☐ 5.3 Google Play live: [AND-120](../backlog/android.md#epic-and-e16--distribution-and-store-readiness) |
| `fire-os` | — | — | ☐ 5.2 Play + Amazon submission: [AND-120](../backlog/android.md#epic-and-e16--distribution-and-store-readiness); [AND-121](../backlog/android.md#epic-and-e16--distribution-and-store-readiness) +3<br>☐ 5.3 Amazon live: [AND-119](../backlog/android.md#epic-and-e16--distribution-and-store-readiness) |
| `android-mobile` | — | — | ☐ 5.2 Play + Amazon submission: [AND-120](../backlog/android.md#epic-and-e16--distribution-and-store-readiness); [AND-121](../backlog/android.md#epic-and-e16--distribution-and-store-readiness) +3<br>☐ 5.3 Google Play live: [AND-120](../backlog/android.md#epic-and-e16--distribution-and-store-readiness)<br>☐ 5.4 libre + ChromeOS: [AND-124](../backlog/android.md#epic-and-e16--distribution-and-store-readiness); [AND-143](../backlog/android.md#and-e22--planning-set-v2-2026-10-29-phone-tablet-and-car) |
| `vega-os` | ☐ 4.2 TV-web packages: [TVW-040](../backlog/web.md#epic-tvw-e04--packaging-and-stores); [TVW-041](../backlog/web.md#epic-tvw-e04--packaging-and-stores) +1 | ☐ 5.1 phone-assisted discovery: [TVW-112](../backlog/web.md#tvw-e14--planning-set-v2-2026-10-29-tv-pairing-and-discovery); [TVW-113](../backlog/web.md#tvw-e14--planning-set-v2-2026-10-29-tv-pairing-and-discovery) | ☐ 5.2 TV store submission: [TVW-043](../backlog/web.md#epic-tvw-e04--packaging-and-stores); [TVW-044](../backlog/web.md#epic-tvw-e04--packaging-and-stores) +3<br>☐ 5.4 Vega live or dated: [TVW-045](../backlog/web.md#epic-tvw-e04--packaging-and-stores); [PGM-037](../backlog/program.md#pgm-e05--planning-set-v2-2026-10-29-decisions-and-tiers) |
| `webos` | ☐ 4.2 TV-web packages: [TVW-040](../backlog/web.md#epic-tvw-e04--packaging-and-stores); [TVW-041](../backlog/web.md#epic-tvw-e04--packaging-and-stores) +1<br>☐ 4.2 LG trusted-tester alpha: [TVW-030](../backlog/web.md#epic-tvw-e03--tv-playback-and-capability-probes) | ☐ 5.1 10-foot screens: [TVW-012](../backlog/web.md#epic-tvw-e02--10-foot-experience); [TVW-013](../backlog/web.md#epic-tvw-e02--10-foot-experience) +4<br>☐ 5.1 webOS playback: [TVW-030](../backlog/web.md#epic-tvw-e03--tv-playback-and-capability-probes); [TVW-033](../backlog/web.md#epic-tvw-e03--tv-playback-and-capability-probes) +3<br>☐ 5.1 TV-web tables + subs: [TVW-034](../backlog/web.md#epic-tvw-e03--tv-playback-and-capability-probes); [TVW-036](../backlog/web.md#epic-tvw-e03--tv-playback-and-capability-probes) +1<br>☐ 5.1 phone-assisted discovery: [TVW-112](../backlog/web.md#tvw-e14--planning-set-v2-2026-10-29-tv-pairing-and-discovery); [TVW-113](../backlog/web.md#tvw-e14--planning-set-v2-2026-10-29-tv-pairing-and-discovery)<br>☐ 5.1 GP acceptance TV web: [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) | ☐ 5.2 TV store submission: [TVW-043](../backlog/web.md#epic-tvw-e04--packaging-and-stores); [TVW-044](../backlog/web.md#epic-tvw-e04--packaging-and-stores) +3<br>☐ 5.3 TV stores live: [TVW-043](../backlog/web.md#epic-tvw-e04--packaging-and-stores); [TVW-044](../backlog/web.md#epic-tvw-e04--packaging-and-stores) |
| `tizen` | ☐ 4.2 TV-web packages: [TVW-040](../backlog/web.md#epic-tvw-e04--packaging-and-stores); [TVW-041](../backlog/web.md#epic-tvw-e04--packaging-and-stores) +1 | ☐ 5.1 10-foot screens: [TVW-012](../backlog/web.md#epic-tvw-e02--10-foot-experience); [TVW-013](../backlog/web.md#epic-tvw-e02--10-foot-experience) +4<br>☐ 5.1 Tizen playback: [TVW-031](../backlog/web.md#epic-tvw-e03--tv-playback-and-capability-probes); [TVW-103](../backlog/web.md#tvw-e12--planning-set-v2-2026-10-29-tizen) +2<br>☐ 5.1 TV-web tables + subs: [TVW-034](../backlog/web.md#epic-tvw-e03--tv-playback-and-capability-probes); [TVW-036](../backlog/web.md#epic-tvw-e03--tv-playback-and-capability-probes) +1<br>☐ 5.1 phone-assisted discovery: [TVW-112](../backlog/web.md#tvw-e14--planning-set-v2-2026-10-29-tv-pairing-and-discovery); [TVW-113](../backlog/web.md#tvw-e14--planning-set-v2-2026-10-29-tv-pairing-and-discovery)<br>☐ 5.1 GP acceptance TV web: [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance)<br>☐ 5.1 Partner Seller outcome: [TVW-099](../backlog/web.md#tvw-e12--planning-set-v2-2026-10-29-tizen) | ☐ 5.2 TV store submission: [TVW-043](../backlog/web.md#epic-tvw-e04--packaging-and-stores); [TVW-044](../backlog/web.md#epic-tvw-e04--packaging-and-stores) +3<br>☐ 5.3 TV stores live: [TVW-043](../backlog/web.md#epic-tvw-e04--packaging-and-stores); [TVW-044](../backlog/web.md#epic-tvw-e04--packaging-and-stores) |
| `web` | — | — | ☐ 5.3 web 1.0: [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) |
| `windows` | ☐ 4.1 Windows output: [DSK-025](../backlog/desktop.md#epic-dsk-e03--video-engine-and-display); [DSK-026](../backlog/desktop.md#epic-dsk-e03--video-engine-and-display) +4<br>☐ 4.2 Windows beta: [DSK-086](../backlog/desktop.md#dsk-e09--planning-set-v2-2026-10-29-windows); [DSK-060](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep) +4<br>☐ 4.2 GP acceptance desktop: [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance); [DSK-073](../backlog/desktop.md#epic-dsk-e07--quality-and-accessibility) +1 | — | ☐ 5.2 desktop store submission: [DSK-088](../backlog/desktop.md#dsk-e09--planning-set-v2-2026-10-29-windows); [DSK-065](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep) +1<br>☐ 5.3 Windows live: [DSK-088](../backlog/desktop.md#dsk-e09--planning-set-v2-2026-10-29-windows); [DSK-087](../backlog/desktop.md#dsk-e09--planning-set-v2-2026-10-29-windows) |
| `linux` | ☐ 4.1 Linux output: [DSK-042](../backlog/desktop.md#epic-dsk-e04--audio); [DSK-092](../backlog/desktop.md#dsk-e10--planning-set-v2-2026-10-29-linux)<br>☐ 4.2 Linux beta: [DSK-061](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep); [DSK-062](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep) +1<br>☐ 4.2 GP acceptance desktop: [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance); [DSK-073](../backlog/desktop.md#epic-dsk-e07--quality-and-accessibility) +1 | — | ☐ 5.2 desktop store submission: [DSK-088](../backlog/desktop.md#dsk-e09--planning-set-v2-2026-10-29-windows); [DSK-065](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep) +1<br>☐ 5.4 Flathub listed: [DSK-065](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep); [DSK-062](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep) |
| `cast-receiver` | — | — | — |
| `airplay` | — | — | — |
| `car-audio` | — | — | — |
| `server` | ☐ 4.2 backup + restore: [SRV-170](../backlog/server.md#srv-e17--backup-restore-and-migration); [SRV-171](../backlog/server.md#srv-e17--backup-restore-and-migration) +1 | ☐ 5.1 importers: [SRV-173](../backlog/server.md#srv-e17--backup-restore-and-migration); [SRV-174](../backlog/server.md#srv-e17--backup-restore-and-migration) +1 | ☐ 5.2 server docs + NAS: [SRV-204](../backlog/server.md#srv-e20--performance-and-test-infrastructure); [SRV-194](../backlog/server.md#srv-e19--distribution)<br>☐ 5.3 server 1.0: [SRV-E19](../backlog/server.md#srv-e19--distribution) (epic)<br>☐ 5.4 NAS listed: [SRV-194](../backlog/server.md#srv-e19--distribution); [SRV-239](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review) |
| `core` | ☐ 4.1 Tauri transport: [CORE-013](../backlog/core.md#epic-core-e02--build-and-distribution) | — | ☐ 5.2 ABI freeze: [CORE-094](../backlog/core.md#epic-core-e10--quality-simulator-and-docs) |
| `design-system` | — | — | ☐ 5.2 final brand: [DS-008](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name) |
| `cloud` | — | — | ☐ 5.4 cert fallback: [CLD-022](../backlog/cloud.md#cld-e04--dns-and-certificates) |
| `program` | ☐ 4.1 desktop lab sheet: [DSK-071](../backlog/desktop.md#epic-dsk-e07--quality-and-accessibility) | — | ☐ 5.2 audit + pen test: [PGM-031](../backlog/program.md#pgm-e04--security-and-launch)<br>☐ 5.2 privacy + launch docs: [PGM-014](../backlog/program.md#pgm-e02--legal-and-licensing); [PGM-004](../backlog/program.md#pgm-e01--decisions-that-shape-scope) +1<br>☐ 5.2 Tier 1 parity sign-off: [PGM-041](../backlog/program.md#pgm-e06--planning-set-v2-2026-10-29-lab-parity-and-walk-tests); [CORE-132](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance)<br>☐ 5.3 launch: [PGM-034](../backlog/program.md#pgm-e04--security-and-launch); [PGM-004](../backlog/program.md#pgm-e01--decisions-that-shape-scope) |


---

## (b) Per-checkpoint checklists

Each block repeats the checkpoint's entry and exit criteria from [01-roadmap.md](01-roadmap.md#4-checkpoints), then every item with its tickets, surfaces and source document.

### CP-0.1 — Start-up

_Phase 0 · M0–M0.5 · owner: Program lead · [roadmap entry](01-roadmap.md#cp-01--start-up)_

- [ ] **Entry:** Sean approves this planning set as the basis for Phase 0.
- [ ] **Exit:** Decision log exists; DR-48 device list decided by Sean; clean-room note signed by every engineer.
- [ ] Decision log created with A1–A13, E1–E16, D-1…D-3 and the register in product/00 §12 — [PGM-035](../backlog/program.md#pgm-e05--planning-set-v2-2026-10-29-decisions-and-tiers) · `program` · [doc](00-product-plan.md)
- [ ] Every engineer signs the clean-room rule — [PGM-013](../backlog/program.md#pgm-e02--legal-and-licensing) · `program` · [doc](../backlog/program.md)
- [ ] DR-48 decided: priced device list approved or trimmed by Sean, then ordered — [PGM-020](../backlog/program.md#pgm-e03--device-lab-and-reference-media); [PGM-040](../backlog/program.md#pgm-e06--planning-set-v2-2026-10-29-lab-parity-and-walk-tests) · `program` · [doc](../engineering/core/06-conformance-and-quality.md)
- [ ] Reference media library started with manifests — [PGM-021](../backlog/program.md#pgm-e03--device-lab-and-reference-media); [CORE-134](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) · `program` · [doc](../engineering/core/06-conformance-and-quality.md)
- [ ] Vega lab devices bought if DR-48 approves (Stick 4K 3rd gen, 4K Select, Stick HD) — [TVW-106](../backlog/web.md#tvw-e13--planning-set-v2-2026-10-29-vega-os) · `vega-os` · [doc](../engineering/surfaces/vega-os.md)
- [ ] Competitor UI audit and design-system principles v1 — [DS-001](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name); [DS-002](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name) · `design-system` · [doc](../backlog/00-index.md)

### CP-0.2 — Scope decisions

_Phase 0 · M1–M1.5 · owner: Sean · [roadmap entry](01-roadmap.md#cp-02--scope-decisions)_

- [ ] **Entry:** Options papers for each decision are written (one page each).
- [ ] **Exit:** [PGM-001](../backlog/program.md#pgm-e01--decisions-that-shape-scope), [PGM-005](../backlog/program.md#pgm-e01--decisions-that-shape-scope), [PGM-003](../backlog/program.md#pgm-e01--decisions-that-shape-scope) decided and recorded; tier table adopted; OS floors closed; name shortlist in trademark search.
- [ ] Business model decided (open source / open core / proprietary) — [PGM-001](../backlog/program.md#pgm-e01--decisions-that-shape-scope) · `program` · [doc](../backlog/program.md)
- [ ] Funding model chosen from the six options — [PGM-005](../backlog/program.md#pgm-e01--decisions-that-shape-scope) · `program` · [doc](../backlog/program.md)
- [ ] Music mode in v1 decided (recommended: yes, as a mode) — [PGM-003](../backlog/program.md#pgm-e01--decisions-that-shape-scope) · `program` · [doc](../backlog/program.md)
- [ ] Product name shortlist in trademark and store-name search — [PGM-002](../backlog/program.md#pgm-e01--decisions-that-shape-scope) · `program` · [doc](../backlog/program.md)
- [ ] Surface tier table in product/00 §6 adopted — [PGM-036](../backlog/program.md#pgm-e05--planning-set-v2-2026-10-29-decisions-and-tiers) · `program` · [doc](00-product-plan.md)
- [ ] Counsel guidance on LGPL in app stores — [PGM-010](../backlog/program.md#pgm-e02--legal-and-licensing) · `program` · [doc](../backlog/program.md)
- [ ] Free-forever charter drafted with the never-required list — [PGM-004](../backlog/program.md#pgm-e01--decisions-that-shape-scope); [CLD-001](../backlog/cloud.md#cld-e01--charter-privacy-and-decisions) · `program` · [doc](../backlog/program.md)
- [ ] Visual direction chosen with Sean — [DS-003](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name); [DS-005](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name) · `design-system` · [doc](../backlog/00-index.md)
- [ ] TMDB/TVDB commercial licence route decided — [SRV-059](../backlog/server.md#srv-e06--metadata) · `server` · [doc](../backlog/00-index.md)
- [ ] FFmpeg build and DV conversion tool decided — [SRV-004](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions); [SRV-005](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions) · `server` · [doc](../backlog/00-index.md)
- [ ] Cloud services list and relay cost model fit the business model — [CLD-003](../backlog/cloud.md#cld-e01--charter-privacy-and-decisions); [CLD-004](../backlog/cloud.md#cld-e01--charter-privacy-and-decisions) · `cloud` · [doc](../backlog/00-index.md)
- [ ] Apple OS floor set to 26; Apple TV HD dropped; universal purchase decided — [APL-007](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions); [APL-008](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions); [APL-010](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) · `tvos`, `ios`, `ipados`, `macos` · [doc](../engineering/00-engineering-plan.md)
- [ ] Android floor API 28; armeabi-v7a + arm64-v8a, 16 KB aligned; app IDs fixed with Vega in mind — [AND-008](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions); [AND-009](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions); [AND-010](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) · `android-tv`, `fire-os`, `android-mobile` · [doc](../engineering/00-engineering-plan.md)
- [ ] TV-web floor 2021 (webOS 6, Tizen 6) and fallback list — [TVW-004](../backlog/web.md#epic-tvw-e01--tv-web-foundations-and-spikes) · `webos`, `tizen` · [doc](../engineering/surfaces/webos.md)

### CP-0.3 — Spike gate

_Phase 0 · M2 (hard stop M2.5) · owner: Core lead + QA lead · [roadmap entry](01-roadmap.md#cp-03--spike-gate)_

- [ ] **Entry:** Lab devices for each spike are on hand; reference media v1 exists.
- [ ] **Exit:** Every spike gate in backlog/00-index.md has a written pass/fail; each failed gate has a filed plan change; token pipeline emits Swift, Kotlin and CSS; adapter contract v0 published.
- [ ] [DSK-001](../backlog/desktop.md#epic-dsk-e01--the-overlay-gate-phase-0) run on three paths incl. composition swapchain; [DSK-002](../backlog/desktop.md#epic-dsk-e01--the-overlay-gate-phase-0) decided — [DSK-001](../backlog/desktop.md#epic-dsk-e01--the-overlay-gate-phase-0); [DSK-085](../backlog/desktop.md#dsk-e09--planning-set-v2-2026-10-29-windows); [DSK-002](../backlog/desktop.md#epic-dsk-e01--the-overlay-gate-phase-0); [DSK-005](../backlog/desktop.md#epic-dsk-e01--the-overlay-gate-phase-0) · `windows` · [doc](../engineering/surfaces/windows.md)
- [ ] Linux renderer decided under LGPL (D-1); WebKitGTK performance measured — [DSK-091](../backlog/desktop.md#dsk-e10--planning-set-v2-2026-10-29-linux); [DSK-003](../backlog/desktop.md#epic-dsk-e01--the-overlay-gate-phase-0); [DSK-004](../backlog/desktop.md#epic-dsk-e01--the-overlay-gate-phase-0) · `linux` · [doc](../engineering/surfaces/linux.md)
- [ ] Native pipeline, in-process remux, AVPlayer HLS, libass and MPVKit Metal spikes have results — [APL-001](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions); [APL-132](../backlog/apple.md#apl-e21--planning-set-v2-2026-10-29-apple-tv); [APL-002](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions); [APL-004](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions); [APL-005](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) · `tvos` · [doc](../engineering/surfaces/tvos.md)
- [ ] AVPlayer over LAN TLS spike; legal read on APAC route — [APL-135](../backlog/apple.md#apl-e21--planning-set-v2-2026-10-29-apple-tv); [PGM-038](../backlog/program.md#pgm-e05--planning-set-v2-2026-10-29-decisions-and-tiers) · `tvos` · [doc](../engineering/surfaces/tvos.md)
- [ ] Media3 matrix, libmpv fallback, libass in tunnelling and Compose-for-TV performance spikes have results — [AND-001](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions); [AND-002](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions); [AND-004](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions); [AND-005](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) · `android-tv`, `fire-os` · [doc](../engineering/surfaces/android-tv.md)
- [ ] UniFFI on Swift and Kotlin, sync convergence and binding strategy decided — [CORE-002](../backlog/core.md#epic-core-e01--foundations-and-spikes); [APL-003](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions); [AND-003](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions); [CORE-003](../backlog/core.md#epic-core-e01--foundations-and-spikes); [CORE-005](../backlog/core.md#epic-core-e01--foundations-and-spikes) · `core` · [doc](../engineering/core/01-app-core.md)
- [x] CORE-002 gate passed on simulators and emulators, 2026-11-03; hardware runs still open — [result](../spikes/core-bindings/RESULT.md)
- [ ] SRV-001 to SRV-003 partly run, 2026-11-04: no gate closed; needs N100, hardware and P7 samples — [result](../spikes/server-media/RESULT.md)
- [ ] Device-independent Phase 0 work run, 2026-11-04: drafts await Sean; device gates stay open — [status](04-phase-0-status.md)
- [ ] Headless runtime drives one screen on SwiftUI, Compose and Solid from one interface crate — [CORE-095](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates); [CORE-096](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates) · `core` · [doc](../engineering/core/01-app-core.md)
- [ ] Full and tv-lite WASM core run on webOS 6, Tizen 6 and a Vega stick — [CORE-097](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates); [CORE-004](../backlog/core.md#epic-core-e01--foundations-and-spikes) · `core`, `webos`, `tizen`, `vega-os` · [doc](../engineering/core/01-app-core.md)
- [ ] 50k scan, MKV→fMP4 remux, DV 7→8.1 and iroh hole-punching spikes have results — [SRV-001](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions); [SRV-002](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions); [SRV-003](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions); [SRV-008](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions) · `server` · [doc](../backlog/00-index.md)
- [ ] Solid rails on 2021 sets with real DOM focus, browser reach, JASSUB, engine table, AVPlay vs video — [WEB-002](../backlog/web.md#epic-web-e01--foundations-and-spikes); [WEB-003](../backlog/web.md#epic-web-e01--foundations-and-spikes); [WEB-004](../backlog/web.md#epic-web-e01--foundations-and-spikes); [TVW-001](../backlog/web.md#epic-tvw-e01--tv-web-foundations-and-spikes); [TVW-003](../backlog/web.md#epic-tvw-e01--tv-web-foundations-and-spikes) · `webos`, `tizen` · [doc](../engineering/surfaces/tizen.md)
- [ ] Vega option A vs B, Rust in a Turbo Module, HTTP allow-list/LAN TLS; Vega phase decided — [TVW-002](../backlog/web.md#epic-tvw-e01--tv-web-foundations-and-spikes); [TVW-108](../backlog/web.md#tvw-e13--planning-set-v2-2026-10-29-vega-os); [TVW-107](../backlog/web.md#tvw-e13--planning-set-v2-2026-10-29-vega-os); [TVW-109](../backlog/web.md#tvw-e13--planning-set-v2-2026-10-29-vega-os); [PGM-037](../backlog/program.md#pgm-e05--planning-set-v2-2026-10-29-decisions-and-tiers) · `vega-os` · [doc](../engineering/surfaces/vega-os.md)
- [ ] TV legibility/focus spike on real TVs; Style Dictionary modes; artwork palette prototype — [DS-004](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name); [DS-011](../backlog/design-system.md#ds-e02--token-pipeline-one-token-source-builds-swift-kotlin-css-and-figma); [DS-050](../backlog/design-system.md#ds-e06--artwork-derived-colour-every-title-gets-a-safe-matching-palette) · `design-system` · [doc](../backlog/00-index.md)
- [ ] Token pipeline outputs CSS, Swift and Kotlin from one DTCG source — [DS-010](../backlog/design-system.md#ds-e02--token-pipeline-one-token-source-builds-swift-kotlin-css-and-figma); [DS-012](../backlog/design-system.md#ds-e02--token-pipeline-one-token-source-builds-swift-kotlin-css-and-figma); [DS-013](../backlog/design-system.md#ds-e02--token-pipeline-one-token-source-builds-swift-kotlin-css-and-figma); [DS-014](../backlog/design-system.md#ds-e02--token-pipeline-one-token-source-builds-swift-kotlin-css-and-figma) · `design-system` · [doc](../backlog/00-index.md)
- [ ] Surface adapter contract v0 published to surface teams — [CORE-127](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) · `core` · [doc](../engineering/core/05-surface-adapter-contract.md)
- [ ] Parity matrix v0 agreed by every surface lead — [PGM-035](../backlog/program.md#pgm-e05--planning-set-v2-2026-10-29-decisions-and-tiers) · `program` · [doc](../engineering/parity-matrix.md)

### CP-1.1 — Walking skeleton

_Phase 1 · M4 · owner: Core lead · [roadmap entry](01-roadmap.md#cp-11--walking-skeleton)_

- [ ] **Entry:** CP-0.3 passed, or its failures were re-planned and approved by Sean.
- [ ] **Exit:** A browser on the LAN plays one direct-play and one remux file from a scanned library, through the WASM core; licence, ABI and size CI gates are live.
- [ ] Workspace, CI with licence scan and SBOM, DB layer, API skeleton, generated clients — [SRV-010](../backlog/server.md#srv-e02--foundations); [SRV-011](../backlog/server.md#srv-e02--foundations); [SRV-012](../backlog/server.md#srv-e02--foundations); [SRV-020](../backlog/server.md#srv-e03--api-and-real-time-events); [SRV-021](../backlog/server.md#srv-e03--api-and-real-time-events) · `server` · [doc](../backlog/00-index.md)
- [ ] Scanner shows items during first scan; playback session API with shared decision crate; HLS packager — [SRV-044](../backlog/server.md#srv-e05--library-and-scanner); [SRV-060](../backlog/server.md#srv-e07--playback-decision-and-sessions); [SRV-074](../backlog/server.md#srv-e08--transcode-remux-and-packaging) · `server` · [doc](../backlog/00-index.md)
- [ ] View-state for GP screens, navigation, i18n and flags crates — [CORE-098](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates); [CORE-102](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates); [CORE-104](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates); [CORE-103](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates) · `core` · [doc](../engineering/core/01-app-core.md)
- [ ] Capability schema with display, audio output, engines and provenance; reason-code catalogue v1 — [CORE-040](../backlog/core.md#epic-core-e05--playback-decision-and-media-info); [CORE-107](../backlog/core.md#core-e12--planning-set-v2-2026-10-29-player-capabilities-and-session-timeline); [CORE-116](../backlog/core.md#core-e12--planning-set-v2-2026-10-29-player-capabilities-and-session-timeline) · `core` · [doc](../engineering/core/02-playback-core.md)
- [ ] Binding conformance suite and ABI-diff gate in CI — [CORE-100](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates); [CORE-101](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates); [CORE-014](../backlog/core.md#epic-core-e02--build-and-distribution) · `core` · [doc](../engineering/core/01-app-core.md)
- [ ] XCFramework and AAR built in CI — [CORE-010](../backlog/core.md#epic-core-e02--build-and-distribution); [CORE-011](../backlog/core.md#epic-core-e02--build-and-distribution) · `core` · [doc](../backlog/00-index.md)
- [ ] Web loads the WASM core in a worker with IndexedDB storage — [WEB-015](../backlog/web.md#epic-web-e02--shared-packages); [CORE-118](../backlog/core.md#core-e13--planning-set-v2-2026-10-29-storage-identity-and-networking) · `web` · [doc](../engineering/surfaces/web.md)
- [ ] Figma variables import; core components started — [DS-015](../backlog/design-system.md#ds-e02--token-pipeline-one-token-source-builds-swift-kotlin-css-and-figma); [DS-016](../backlog/design-system.md#ds-e02--token-pipeline-one-token-source-builds-swift-kotlin-css-and-figma) · `design-system` · [doc](../backlog/00-index.md)
- [ ] GP-1…GP-10 TV wireframes in all states — [DS-156](../backlog/design-system.md#ds-e15--planning-set-v2-2026-10-29-experience-designs-and-checks) · `design-system` · [doc](../experience/01-golden-path-tv.md)
- [ ] Whole-system threat model reviewed — [PGM-030](../backlog/program.md#pgm-e04--security-and-launch); [SRV-006](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions) · `program` · [doc](../backlog/program.md)

### CP-1.2 — Internal web alpha

_Phase 1 · M5.5 · owner: Web lead · [roadmap entry](01-roadmap.md#cp-12--internal-web-alpha)_

- [ ] **Entry:** CP-1.1 passed; setup wizard and player designs approved.
- [ ] **Exit:** GP-1…GP-10 scripts pass on web in Chrome at the levels in the parity matrix; install to first play ≤ 10 min on a packaged server; moderated test round 1 done.
- [ ] Legal entity exists (DR-03, target M5); the six filings below go in within a week
- [ ] Apple Developer Program organisation enrolment (D-U-N-S) filed — [APL-006](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) · `tvos`, `ios`, `ipados`, `macos` · [doc](../engineering/surfaces/tvos.md)
- [ ] CarPlay audio entitlement requested by the Account Holder (moved from Phase 2) — [APL-089](../backlog/apple.md#epic-apl-e11--music-mode-and-carplay) · `ios`, `car-audio` · [doc](../engineering/surfaces/car-audio.md)
- [ ] Google Play organisation account opened — [AND-006](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) · `android-tv`, `android-mobile` · [doc](../engineering/surfaces/android-tv.md)
- [ ] Amazon developer account opened — [AND-007](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) · `fire-os` · [doc](../engineering/surfaces/fire-os.md)
- [ ] Google Engage SDK access applied for; outcome recorded — [AND-133](../backlog/android.md#and-e21--planning-set-v2-2026-10-29-android-tv-and-google-tv) · `android-tv` · [doc](../engineering/surfaces/android-tv.md)
- [ ] Standard and libre signing keys registered for developer verification — [AND-012](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions); [AND-141](../backlog/android.md#and-e22--planning-set-v2-2026-10-29-phone-tablet-and-car) · `android-mobile` · [doc](../engineering/surfaces/android-mobile.md)
- [ ] Surface-neutral golden-path runner passes GP-1…GP-10 on web (Chrome) — [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) · `web` · [doc](../engineering/core/06-conformance-and-quality.md)
- [ ] Passkeys, session cookies, server serves web app over HTTPS — [SRV-031](../backlog/server.md#srv-e04--auth-users-and-permissions); [WEB-105](../backlog/web.md#web-e08--planning-set-v2-2026-10-29-browser-app-setup-and-casting); [SRV-228](../backlog/server.md#srv-e23--planning-set-v2-2026-10-29-setup-checks-and-secure-address) · `web` · [doc](../engineering/surfaces/web.md)
- [ ] Browser watch experience, player and admin console (wizard, users, invites) — [WEB-071](../backlog/web.md#epic-web-e05--admin-console); [WEB-073](../backlog/web.md#epic-web-e05--admin-console); [WEB-074](../backlog/web.md#epic-web-e05--admin-console) · `web` · [doc](../engineering/surfaces/web.md)
- [ ] Invite backend; folder, container and CGNAT detectors — [SRV-243](../backlog/server.md#srv-e25--planning-set-v2-2026-10-29-households-and-operations); [SRV-231](../backlog/server.md#srv-e23--planning-set-v2-2026-10-29-setup-checks-and-secure-address); [SRV-229](../backlog/server.md#srv-e23--planning-set-v2-2026-10-29-setup-checks-and-secure-address); [SRV-232](../backlog/server.md#srv-e23--planning-set-v2-2026-10-29-setup-checks-and-secure-address) · `server` · [doc](../experience/05-roles-and-server-journeys.md)
- [ ] Notice level 0–3 on every decision; EX-1…EX-8 golden tests — [CORE-136](../backlog/core.md#core-e15--planning-set-v2-2026-10-29-experience-behaviours); [CORE-135](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) · `core` · [doc](../experience/00-experience-plan.md)
- [ ] Setup wizard, sessions, invites and remote-access designs — [SRV-141](../backlog/server.md#srv-e14--admin-console-design-specs-built-by-web-team); [SRV-142](../backlog/server.md#srv-e14--admin-console-design-specs-built-by-web-team); [SRV-143](../backlog/server.md#srv-e14--admin-console-design-specs-built-by-web-team); [SRV-144](../backlog/server.md#srv-e14--admin-console-design-specs-built-by-web-team); [SRV-147](../backlog/server.md#srv-e14--admin-console-design-specs-built-by-web-team) · `design-system` · [doc](../backlog/00-index.md)
- [ ] Moderated usability test round 1 (≥ 5 people) incl. setup tests — [PGM-032](../backlog/program.md#pgm-e04--security-and-launch); [PGM-043](../backlog/program.md#pgm-e06--planning-set-v2-2026-10-29-lab-parity-and-walk-tests) · `program` · [doc](../backlog/program.md)

### CP-1.3 — Household alpha (Phase 1 exit)

_Phase 1 · M7 · owner: Program lead · [roadmap entry](01-roadmap.md#cp-13--household-alpha-phase-1-exit)_

- [ ] **Entry:** CP-1.2 passed; signed server installers exist for all four install targets.
- [ ] **Exit:** At least 3 alpha households (assumption) watch in a browser at home and remotely for 14 days with no P0 bug open; remote-access verdict ≤ 20 s; demo server built.
- [ ] Docker (cosign), Windows (Authenticode), macOS (notarized), Linux packages; winget/apt/dnf — [SRV-190](../backlog/server.md#srv-e19--distribution); [SRV-191](../backlog/server.md#srv-e19--distribution); [SRV-192](../backlog/server.md#srv-e19--distribution); [SRV-193](../backlog/server.md#srv-e19--distribution); [SRV-197](../backlog/server.md#srv-e19--distribution); [SRV-241](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review); [SRV-240](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review) · `server` · [doc](../engineering/surfaces/server-targets.md)
- [ ] Supported Synology Container Manager compose path with self-tests — [SRV-238](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review) · `server` · [doc](../experience/05-roles-and-server-journeys.md)
- [ ] Port mapping, DNS name + certificate, reachability verdict, TLS off-LAN — [SRV-120](../backlog/server.md#srv-e12--remote-access); [SRV-121](../backlog/server.md#srv-e12--remote-access); [SRV-123](../backlog/server.md#srv-e12--remote-access); [SRV-180](../backlog/server.md#srv-e18--security-and-privacy) · `server` · [doc](../engineering/core/04-identity-pairing-networking.md)
- [ ] Setup offers secure home connections with a plain explanation — [SRV-228](../backlog/server.md#srv-e23--planning-set-v2-2026-10-29-setup-checks-and-secure-address); [WEB-107](../backlog/web.md#web-e08--planning-set-v2-2026-10-29-browser-app-setup-and-casting) · `server` · [doc](../engineering/core/04-identity-pairing-networking.md)
- [ ] Public demo server built with licensed media only — [SRV-236](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review) · `server` · [doc](../engineering/surfaces/server-targets.md)
- [ ] Cloud infra, status page, DNS-01 helper, dynamic DNS, offline-cloud CI — [CLD-010](../backlog/cloud.md#cld-e02--platform-and-operations); [CLD-012](../backlog/cloud.md#cld-e02--platform-and-operations); [CLD-020](../backlog/cloud.md#cld-e04--dns-and-certificates); [CLD-021](../backlog/cloud.md#cld-e04--dns-and-certificates); [CLD-070](../backlog/cloud.md#cld-e08--never-required-guarantee) · `cloud` · [doc](../backlog/00-index.md)
- [ ] Samsung Seller Office account and Partner Seller request filed — [TVW-099](../backlog/web.md#tvw-e12--planning-set-v2-2026-10-29-tizen) · `tizen` · [doc](../engineering/surfaces/tizen.md)
- [ ] Shared TV build target transpiles for Chromium 76 — [TVW-005](../backlog/web.md#epic-tvw-e01--tv-web-foundations-and-spikes) · `webos`, `tizen` · [doc](../engineering/surfaces/webos.md)
- [ ] tvOS and Android TV skeletons sign in to the alpha server — [APL-013](../backlog/apple.md#epic-apl-e02--project-foundation); [APL-014](../backlog/apple.md#epic-apl-e02--project-foundation); [AND-014](../backlog/android.md#epic-and-e02--project-foundation); [AND-016](../backlog/android.md#epic-and-e02--project-foundation) · `tvos`, `android-tv` · [doc](../engineering/surfaces/tvos.md)
- [ ] Cross-platform playback test matrix published — [PGM-022](../backlog/program.md#pgm-e03--device-lab-and-reference-media) · `program` · [doc](../backlog/program.md)

### CP-2.1 — TV internal builds

_Phase 2 · M7.5 · owner: Apple lead + Android lead · [roadmap entry](01-roadmap.md#cp-21--tv-internal-builds)_

- [ ] **Entry:** Core v1 bindings pass conformance on Swift and Kotlin.
- [ ] **Exit:** tvOS, Android TV and Fire OS builds sign in to the alpha server from internal tracks; demo server live and monitored; nightly lab runs green.
- [ ] TestFlight groups with automated uploads — [APL-119](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness) · `tvos` · [doc](../engineering/surfaces/tvos.md)
- [ ] Play internal/closed tracks; 32/64-bit and 16 KB CI check — [AND-118](../backlog/android.md#epic-and-e16--distribution-and-store-readiness); [AND-135](../backlog/android.md#and-e21--planning-set-v2-2026-10-29-android-tv-and-google-tv) · `android-tv` · [doc](../engineering/surfaces/android-tv.md)
- [ ] amazon variant in CI with libre-dependency check; Live App Testing set up — [AND-151](../backlog/android.md#and-e23--planning-set-v2-2026-10-29-fire-os); [AND-119](../backlog/android.md#epic-and-e16--distribution-and-store-readiness) · `fire-os` · [doc](../engineering/surfaces/fire-os.md)
- [ ] Demo server live, monitored on the status page, one reviewer account per store — [SRV-236](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review); [CLD-012](../backlog/cloud.md#cld-e02--platform-and-operations) · `server` · [doc](../engineering/surfaces/server-targets.md)
- [ ] Signed short-lived media URLs and web-safe variants — [SRV-223](../backlog/server.md#srv-e22--planning-set-v2-2026-10-29-receivers-and-media-delivery); [SRV-224](../backlog/server.md#srv-e22--planning-set-v2-2026-10-29-receivers-and-media-delivery) · `server` · [doc](../engineering/core/02-playback-core.md)
- [ ] Engine-agnostic player state machine and model tables — [CORE-110](../backlog/core.md#core-e12--planning-set-v2-2026-10-29-player-capabilities-and-session-timeline); [CORE-108](../backlog/core.md#core-e12--planning-set-v2-2026-10-29-player-capabilities-and-session-timeline) · `core` · [doc](../engineering/core/02-playback-core.md)
- [ ] Samsung author/distributor certificates with lab DUIDs — [TVW-100](../backlog/web.md#tvw-e12--planning-set-v2-2026-10-29-tizen) · `tizen` · [doc](../engineering/surfaces/tizen.md)
- [ ] LG Seller Lounge company account; dev-mode auto-extend in the lab — [TVW-095](../backlog/web.md#tvw-e11--planning-set-v2-2026-10-29-webos); [TVW-093](../backlog/web.md#tvw-e11--planning-set-v2-2026-10-29-webos); [TVW-006](../backlog/web.md#epic-tvw-e01--tv-web-foundations-and-spikes) · `webos` · [doc](../engineering/surfaces/webos.md)
- [ ] Flathub from-source build dry run; app ID reserved on our domain — [DSK-093](../backlog/desktop.md#dsk-e10--planning-set-v2-2026-10-29-linux); [DSK-094](../backlog/desktop.md#dsk-e10--planning-set-v2-2026-10-29-linux) · `linux` · [doc](../engineering/surfaces/linux.md)
- [ ] Cast application ID registered and receiver hosting set up; TLS spike — [WEB-098](../backlog/web.md#web-e07--planning-set-v2-2026-10-29-cast-web-receiver); [WEB-099](../backlog/web.md#web-e07--planning-set-v2-2026-10-29-cast-web-receiver) · `cast-receiver` · [doc](../engineering/surfaces/cast-receiver.md)

### CP-2.2 — TV playback gate

_Phase 2 · M9 · owner: QA lead · [roadmap entry](01-roadmap.md#cp-22--tv-playback-gate)_

- [ ] **Entry:** Engines and output services feature-complete on the reference TV devices.
- [ ] **Exit:** Dolby Vision, HDR10, frame-rate match and passthrough pass the device test matrix on Apple TV 4K, Shield, Google TV Streamer and Fire TV 4K Max; decision golden table 100% match; human check sheet signed.
- [ ] Winning Stage-2 engine and Atmos route pass the lab matrix — [APL-055](../backlog/apple.md#epic-apl-e07--playback-engines); [APL-133](../backlog/apple.md#apl-e21--planning-set-v2-2026-10-29-apple-tv); [CORE-113](../backlog/core.md#core-e12--planning-set-v2-2026-10-29-player-capabilities-and-session-timeline) · `tvos` · [doc](../engineering/surfaces/tvos.md)
- [ ] HDR/DV paths, passthrough/decode and audio-sink probe pass the lab matrix — [AND-060](../backlog/android.md#epic-and-e07--playback-engines-and-output); [AND-061](../backlog/android.md#epic-and-e07--playback-engines-and-output); [AND-136](../backlog/android.md#and-e21--planning-set-v2-2026-10-29-android-tv-and-google-tv) · `android-tv`, `fire-os` · [doc](../engineering/surfaces/android-tv.md)
- [ ] Decision golden table 100% match on client and server; engine choice and fallback — [CORE-046](../backlog/core.md#epic-core-e05--playback-decision-and-media-info); [SRV-203](../backlog/server.md#srv-e20--performance-and-test-infrastructure); [CORE-109](../backlog/core.md#core-e12--planning-set-v2-2026-10-29-player-capabilities-and-session-timeline); [CORE-111](../backlog/core.md#core-e12--planning-set-v2-2026-10-29-player-capabilities-and-session-timeline); [CORE-112](../backlog/core.md#core-e12--planning-set-v2-2026-10-29-player-capabilities-and-session-timeline) · `core` · [doc](../engineering/core/02-playback-core.md)
- [ ] DV profile 7→8.1 on the server — [SRV-E09](../backlog/server.md#srv-e09--dolby-vision) (epic) · `server` · [doc](../backlog/00-index.md)
- [ ] Human check sheet signed; lab budget runner live — [CORE-132](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance); [CORE-133](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) · `program` · [doc](../engineering/core/06-conformance-and-quality.md)

### CP-2.3 — TV beta (Phase 2 exit)

_Phase 2 · M10 · owner: Program lead · [roadmap entry](01-roadmap.md#cp-23--tv-beta-phase-2-exit)_

- [ ] **Entry:** CP-2.2 passed; store betas configured; demo server live.
- [ ] **Exit:** GP-1…GP-10 acceptance passes on tvos, android-tv and fire-os lowest lab devices; core/06 budgets met; parity columns signed; external beta approved by Apple, Google and Amazon.
- [ ] External TestFlight approved; Top Shelf; purgeable cache; VoiceOver script — [APL-097](../backlog/apple.md#epic-apl-e13--os-integrations); [APL-134](../backlog/apple.md#apl-e21--planning-set-v2-2026-10-29-apple-tv); [APL-113](../backlog/apple.md#epic-apl-e15--accessibility); [APL-121](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness) · `tvos` · [doc](../engineering/surfaces/tvos.md)
- [ ] Closed-track beta; Engage/Watch Next; local-network permission; TalkBack script — [AND-100](../backlog/android.md#epic-and-e13--os-integrations); [AND-134](../backlog/android.md#and-e21--planning-set-v2-2026-10-29-android-tv-and-google-tv); [AND-110](../backlog/android.md#epic-and-e14--accessibility) · `android-tv` · [doc](../engineering/surfaces/android-tv.md)
- [ ] Live App Testing beta; CAMERA permission removed — [AND-119](../backlog/android.md#epic-and-e16--distribution-and-store-readiness); [AND-150](../backlog/android.md#and-e23--planning-set-v2-2026-10-29-fire-os) · `fire-os` · [doc](../engineering/surfaces/fire-os.md)
- [ ] Phone pairing approver (QR scan) ships with the TV beta — [APL-034](../backlog/apple.md#epic-apl-e04--pairing-sign-in-and-profiles); [AND-034](../backlog/android.md#epic-and-e04--pairing-sign-in-and-profiles); [WEB-039](../backlog/web.md#epic-web-e03--browser-watch-experience) · `ios`, `android-mobile` · [doc](../engineering/surfaces/ios.md)
- [ ] GP-1…GP-10 acceptance on the three TV surfaces; golden-path walk test — [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance); [PGM-042](../backlog/program.md#pgm-e06--planning-set-v2-2026-10-29-lab-parity-and-walk-tests) · `tvos`, `android-tv`, `fire-os` · [doc](../engineering/core/06-conformance-and-quality.md)
- [ ] Parity columns signed for tvos, android-tv, fire-os — [PGM-041](../backlog/program.md#pgm-e06--planning-set-v2-2026-10-29-lab-parity-and-walk-tests) · `program` · [doc](../engineering/parity-matrix.md)
- [ ] Vega dev-mode alpha on lab sticks (only if [TVW-108](../backlog/web.md#tvw-e13--planning-set-v2-2026-10-29-vega-os) passed) — [TVW-108](../backlog/web.md#tvw-e13--planning-set-v2-2026-10-29-vega-os) · `vega-os` · [doc](../engineering/surfaces/vega-os.md)
- [ ] TV IA, focus states and key maps designed — [TVW-010](../backlog/web.md#epic-tvw-e02--10-foot-experience); [TVW-011](../backlog/web.md#epic-tvw-e02--10-foot-experience) · `design-system` · [doc](../backlog/00-index.md)

### CP-3.1 — Mobile internal builds

_Phase 3 · M10.5 · owner: Apple lead + Android lead · [roadmap entry](01-roadmap.md#cp-31--mobile-internal-builds)_

- [ ] **Entry:** TV beta shipped; mobile designs approved.
- [ ] **Exit:** iPhone, iPad and Android phone/tablet builds pass GP-1…GP-6 scripts on internal tracks; local-network permission flows pass on both OSes.
- [ ] iPhone internal build; local-network pre-prompt and denied recovery — [APL-125](../backlog/apple.md#epic-apl-e18--diagnostics-and-privacy); [APL-140](../backlog/apple.md#apl-e22--planning-set-v2-2026-10-29-iphone-and-ipad); [APL-139](../backlog/apple.md#apl-e22--planning-set-v2-2026-10-29-iphone-and-ipad) · `ios` · [doc](../engineering/surfaces/ios.md)
- [ ] iPad size classes, snapshot tests and keyboard focus groups — [APL-023](../backlog/apple.md#epic-apl-e03--design-system-on-apple); [APL-144](../backlog/apple.md#apl-e22--planning-set-v2-2026-10-29-iphone-and-ipad); [APL-145](../backlog/apple.md#apl-e22--planning-set-v2-2026-10-29-iphone-and-ipad) · `ipados` · [doc](../engineering/surfaces/ipados.md)
- [ ] Adaptive layouts and size-class/foldable tests at target API 37 — [AND-128](../backlog/android.md#epic-and-e18--large-screens); [AND-142](../backlog/android.md#and-e22--planning-set-v2-2026-10-29-phone-tablet-and-car) · `android-mobile` · [doc](../engineering/surfaces/android-mobile.md)
- [ ] Download queue, rendition requests; remote-control and take-over protocol — [CORE-071](../backlog/core.md#epic-core-e08--downloads); [CORE-074](../backlog/core.md#epic-core-e08--downloads); [CORE-124](../backlog/core.md#core-e13--planning-set-v2-2026-10-29-storage-identity-and-networking) · `core` · [doc](../engineering/core/04-identity-pairing-networking.md)

### CP-3.2 — Offline and casting gate

_Phase 3 · M12 · owner: QA lead · [roadmap entry](01-roadmap.md#cp-32--offline-and-casting-gate)_

- [ ] **Entry:** Download, cast and AirPlay features complete.
- [ ] **Exit:** Airplane-mode suite ([CORE-076](../backlog/core.md#epic-core-e08--downloads)) passes on iPhone, Pixel and the low-end phone; cast, AirPlay and take-over resume within 3 s on LAN.
- [ ] Background downloads, rules, quality, offline play, progress sync — [APL-079](../backlog/apple.md#epic-apl-e10--downloads-and-offline-iphone-ipad-mac); [APL-080](../backlog/apple.md#epic-apl-e10--downloads-and-offline-iphone-ipad-mac); [APL-081](../backlog/apple.md#epic-apl-e10--downloads-and-offline-iphone-ipad-mac); [APL-082](../backlog/apple.md#epic-apl-e10--downloads-and-offline-iphone-ipad-mac); [APL-083](../backlog/apple.md#epic-apl-e10--downloads-and-offline-iphone-ipad-mac) · `ios` · [doc](../engineering/surfaces/ios.md)
- [ ] WorkManager downloads, rules, quality, offline play, two-device sync test — [AND-082](../backlog/android.md#epic-and-e10--downloads-and-offline-phone-tablet); [AND-083](../backlog/android.md#epic-and-e10--downloads-and-offline-phone-tablet); [AND-084](../backlog/android.md#epic-and-e10--downloads-and-offline-phone-tablet); [AND-086](../backlog/android.md#epic-and-e10--downloads-and-offline-phone-tablet); [AND-087](../backlog/android.md#epic-and-e10--downloads-and-offline-phone-tablet) · `android-mobile` · [doc](../engineering/surfaces/android-mobile.md)
- [ ] Download jobs, storage-aware transcodes, resumable downloads, plain reasons — [SRV-160](../backlog/server.md#srv-e16--downloads-for-offline); [SRV-161](../backlog/server.md#srv-e16--downloads-for-offline); [SRV-162](../backlog/server.md#srv-e16--downloads-for-offline); [SRV-163](../backlog/server.md#srv-e16--downloads-for-offline) · `server` · [doc](../backlog/00-index.md)
- [ ] Airplane-mode test suite passes on the three phones — [CORE-076](../backlog/core.md#epic-core-e08--downloads) · `core` · [doc](../engineering/core/03-data-sync-offline.md)
- [ ] Custom Web Receiver with capability report and progress; scoped token; CORS — [WEB-100](../backlog/web.md#web-e07--planning-set-v2-2026-10-29-cast-web-receiver); [WEB-101](../backlog/web.md#web-e07--planning-set-v2-2026-10-29-cast-web-receiver); [WEB-102](../backlog/web.md#web-e07--planning-set-v2-2026-10-29-cast-web-receiver); [SRV-226](../backlog/server.md#srv-e22--planning-set-v2-2026-10-29-receivers-and-media-delivery); [SRV-227](../backlog/server.md#srv-e22--planning-set-v2-2026-10-29-receivers-and-media-delivery) · `cast-receiver` · [doc](../engineering/surfaces/cast-receiver.md)
- [ ] AirPlay with receiver profile, image-subtitle burn-in for receivers — [APL-092](../backlog/apple.md#epic-apl-e12--casting-airplay-and-hand-off); [APL-153](../backlog/apple.md#apl-e24--planning-set-v2-2026-10-29-airplay-and-admin-actions); [SRV-225](../backlog/server.md#srv-e22--planning-set-v2-2026-10-29-receivers-and-media-delivery) · `airplay` · [doc](../engineering/surfaces/airplay.md)
- [ ] Cast senders on iPhone and Android — [APL-093](../backlog/apple.md#epic-apl-e12--casting-airplay-and-hand-off); [AND-096](../backlog/android.md#epic-and-e12--casting-and-hand-off) · `ios`, `android-mobile` · [doc](../engineering/surfaces/cast-receiver.md)
- [ ] Cast Connect receiver in the TV app — [AND-137](../backlog/android.md#and-e21--planning-set-v2-2026-10-29-android-tv-and-google-tv) · `android-tv` · [doc](../engineering/surfaces/android-tv.md)
- [ ] CarPlay and Android Auto in music mode; car browse profile; DHU tests — [APL-090](../backlog/apple.md#epic-apl-e11--music-mode-and-carplay); [AND-094](../backlog/android.md#epic-and-e11--music-mode-session-and-android-auto); [CORE-106](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates); [AND-148](../backlog/android.md#and-e22--planning-set-v2-2026-10-29-phone-tablet-and-car) · `car-audio` · [doc](../engineering/surfaces/car-audio.md)

### CP-3.3 — Mobile public beta (Phase 3 exit)

_Phase 3 · M13 · owner: Program lead · [roadmap entry](01-roadmap.md#cp-33--mobile-public-beta-phase-3-exit)_

- [ ] **Entry:** CP-3.2 passed; public beta programme ready ([PGM-033](../backlog/program.md#pgm-e04--security-and-launch)).
- [ ] **Exit:** Public beta live on every shipped platform with a feedback path; GP acceptance passes on ios, ipados, android-mobile; WCAG 2.2 AA audit of web passed.
- [ ] Public beta channels live on every shipped platform with a feedback path — [PGM-033](../backlog/program.md#pgm-e04--security-and-launch) · `program` · [doc](../backlog/program.md)
- [ ] Public TestFlight link; account-deletion path; XCUITest flows — [APL-142](../backlog/apple.md#apl-e22--planning-set-v2-2026-10-29-iphone-and-ipad); [APL-116](../backlog/apple.md#epic-apl-e16--quality-performance-and-device-lab) · `ios`, `ipados` · [doc](../engineering/surfaces/ios.md)
- [ ] Open/closed beta; foreground-service declarations; Compose UI tests — [AND-122](../backlog/android.md#epic-and-e16--distribution-and-store-readiness); [AND-115](../backlog/android.md#epic-and-e15--quality-performance-and-device-lab) · `android-mobile` · [doc](../engineering/surfaces/android-mobile.md)
- [ ] GP-1…GP-10 acceptance on iPhone 11-class, iPad, low-end Android phone — [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance); [PGM-041](../backlog/program.md#pgm-e06--planning-set-v2-2026-10-29-lab-parity-and-walk-tests) · `ios`, `ipados`, `android-mobile` · [doc](../engineering/core/06-conformance-and-quality.md)
- [ ] WCAG 2.2 AA audit passed; PWA manifest and versioned app shell — [WEB-095](../backlog/web.md#epic-web-e06--quality-accessibility-and-release); [WEB-108](../backlog/web.md#web-e08--planning-set-v2-2026-10-29-browser-app-setup-and-casting); [WEB-109](../backlog/web.md#web-e08--planning-set-v2-2026-10-29-browser-app-setup-and-casting) · `web` · [doc](../engineering/surfaces/web.md)
- [ ] Server public beta on stable/beta channels; Synology developer application filed — [SRV-196](../backlog/server.md#srv-e19--distribution); [SRV-239](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review) · `server` · [doc](../engineering/surfaces/server-targets.md)
- [ ] Tier 3 trigger review recorded — [PGM-039](../backlog/program.md#pgm-e05--planning-set-v2-2026-10-29-decisions-and-tiers) · `program` · [doc](../engineering/surfaces/tier-3-platforms.md)

### CP-3.4 — Vega beta (conditional)

_Phase 3 · M13 · owner: Web lead · [roadmap entry](01-roadmap.md#cp-34--vega-beta-conditional)_

- [ ] **Entry:** [TVW-108](../backlog/web.md#tvw-e13--planning-set-v2-2026-10-29-vega-os) passed at CP-0.3 and Sean chose Phase 3 (DR-27); LAN TLS is GA.
- [ ] **Exit:** GP acceptance passes on Fire TV Stick 4K (3rd gen) with app memory < 400 MiB; pairing ≤ 90 s; build accepted on the shared Amazon listing for testing.
- [ ] RN host shell, Vega player adapter, probes, Fire OS↔Vega parity check — [TVW-110](../backlog/web.md#tvw-e13--planning-set-v2-2026-10-29-vega-os); [TVW-032](../backlog/web.md#epic-tvw-e03--tv-playback-and-capability-probes); [TVW-033](../backlog/web.md#epic-tvw-e03--tv-playback-and-capability-probes); [TVW-111](../backlog/web.md#tvw-e13--planning-set-v2-2026-10-29-vega-os) · `vega-os` · [doc](../engineering/surfaces/vega-os.md)
- [ ] Phone-assisted discovery; Vega packaging — [TVW-112](../backlog/web.md#tvw-e14--planning-set-v2-2026-10-29-tv-pairing-and-discovery); [TVW-042](../backlog/web.md#epic-tvw-e04--packaging-and-stores) · `vega-os` · [doc](../engineering/surfaces/vega-os.md)

### CP-4.1 — Desktop playback gate

_Phase 4 · M13.5 · owner: Desktop lead · [roadmap entry](01-roadmap.md#cp-41--desktop-playback-gate)_

- [ ] **Entry:** Overlay path chosen at CP-0.3 (or Qt fallback re-planned).
- [ ] **Exit:** Windows: HDR10 output, refresh switching and WASAPI passthrough pass; macOS: EDR and AVFoundation passthrough pass; Linux: SDR, refresh and HDMI passthrough pass; [DSK-071](../backlog/desktop.md#epic-dsk-e07--quality-and-accessibility) sheet signed.
- [ ] HDR switching, DV tone-map note, refresh match, WASAPI passthrough, display restore — [DSK-025](../backlog/desktop.md#epic-dsk-e03--video-engine-and-display); [DSK-026](../backlog/desktop.md#epic-dsk-e03--video-engine-and-display); [DSK-027](../backlog/desktop.md#epic-dsk-e03--video-engine-and-display); [DSK-041](../backlog/desktop.md#epic-dsk-e04--audio); [DSK-043](../backlog/desktop.md#epic-dsk-e04--audio); [DSK-089](../backlog/desktop.md#dsk-e09--planning-set-v2-2026-10-29-windows) · `windows` · [doc](../engineering/surfaces/windows.md)
- [ ] EDR output, HDMI passthrough spike, mpv OpenGL+EDR engine, HDR/SDR window moves — [APL-104](../backlog/apple.md#epic-apl-e14--mac-app); [APL-149](../backlog/apple.md#apl-e23--planning-set-v2-2026-10-29-mac); [APL-150](../backlog/apple.md#apl-e23--planning-set-v2-2026-10-29-mac); [APL-151](../backlog/apple.md#apl-e23--planning-set-v2-2026-10-29-mac) · `macos` · [doc](../engineering/surfaces/macos.md)
- [ ] PipeWire/ALSA HDMI passthrough; HDR window spike (D-1b) — [DSK-042](../backlog/desktop.md#epic-dsk-e04--audio); [DSK-092](../backlog/desktop.md#dsk-e10--planning-set-v2-2026-10-29-linux) · `linux` · [doc](../engineering/surfaces/linux.md)
- [ ] Core exposed to Tauri in-process with the shared message protocol — [CORE-013](../backlog/core.md#epic-core-e02--build-and-distribution) · `core` · [doc](../engineering/core/01-app-core.md)
- [ ] HDR, refresh and passthrough lab checklist signed — [DSK-071](../backlog/desktop.md#epic-dsk-e07--quality-and-accessibility) · `program` · [doc](../engineering/core/06-conformance-and-quality.md)

### CP-4.2 — Desktop public beta (Phase 4 exit)

_Phase 4 · M15 · owner: Desktop lead + Apple lead · [roadmap entry](01-roadmap.md#cp-42--desktop-public-beta-phase-4-exit)_

- [ ] **Entry:** CP-4.1 passed; signing certificates in CI.
- [ ] **Exit:** Signed betas ship for windows, macos and linux; GP acceptance passes in windowed and HTPC modes on windows and macos and on linux except HDR rows; TV-web packages install from CI.
- [ ] Signed MSI x64+ARM64, updater channels, winget, HTPC mode, caption styles — [DSK-086](../backlog/desktop.md#dsk-e09--planning-set-v2-2026-10-29-windows); [DSK-060](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep); [DSK-063](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep); [DSK-087](../backlog/desktop.md#dsk-e09--planning-set-v2-2026-10-29-windows); [DSK-054](../backlog/desktop.md#epic-dsk-e05--desktop-integrations-and-htpc-mode); [DSK-090](../backlog/desktop.md#dsk-e09--planning-set-v2-2026-10-29-windows) · `windows` · [doc](../engineering/surfaces/windows.md)
- [ ] TestFlight + notarized DMG with Sparkle; server launchd package; same CI on both builds — [APL-107](../backlog/apple.md#epic-apl-e14--mac-app); [SRV-237](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review); [APL-152](../backlog/apple.md#apl-e23--planning-set-v2-2026-10-29-mac) · `macos` · [doc](../engineering/surfaces/macos.md)
- [ ] Flatpak manifest, AppImage/deb/rpm, distro matrix — [DSK-061](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep); [DSK-062](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep); [DSK-072](../backlog/desktop.md#epic-dsk-e07--quality-and-accessibility) · `linux` · [doc](../engineering/surfaces/linux.md)
- [ ] GP acceptance windowed + HTPC (Linux minus HDR rows); screen-reader pass — [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance); [DSK-073](../backlog/desktop.md#epic-dsk-e07--quality-and-accessibility); [DSK-074](../backlog/desktop.md#epic-dsk-e07--quality-and-accessibility) · `windows`, `macos`, `linux` · [doc](../engineering/core/06-conformance-and-quality.md)
- [ ] webOS .ipk, Tizen .wgt and Vega packages install from CI — [TVW-040](../backlog/web.md#epic-tvw-e04--packaging-and-stores); [TVW-041](../backlog/web.md#epic-tvw-e04--packaging-and-stores); [TVW-042](../backlog/web.md#epic-tvw-e04--packaging-and-stores) · `webos`, `tizen`, `vega-os` · [doc](../engineering/surfaces/webos.md)
- [ ] Optional LG Developer Mode alpha with trusted testers (DR-31) — [TVW-030](../backlog/web.md#epic-tvw-e03--tv-playback-and-capability-probes) · `webos` · [doc](../engineering/surfaces/webos.md)
- [ ] Scheduled backup, restore with path remap, recovery kit — [SRV-170](../backlog/server.md#srv-e17--backup-restore-and-migration); [SRV-171](../backlog/server.md#srv-e17--backup-restore-and-migration); [SRV-172](../backlog/server.md#srv-e17--backup-restore-and-migration) · `server` · [doc](../experience/05-roles-and-server-journeys.md)

### CP-5.1 — TV web beta

_Phase 5 · M17 · owner: Web lead · [roadmap entry](01-roadmap.md#cp-51--tv-web-beta)_

- [ ] **Entry:** TV-web screens, adapters and probes complete; Samsung Partner Seller outcome known.
- [ ] **Exit:** GP acceptance passes on every LG and Samsung lab set; warm home ≤ 2.5 s on 2021 sets; pairing ≤ 90 s; importers pass dry-run on three real libraries.
- [ ] Left rail, home/library/details/search, pairing, OSD, key tables, voice guide — [TVW-012](../backlog/web.md#epic-tvw-e02--10-foot-experience); [TVW-013](../backlog/web.md#epic-tvw-e02--10-foot-experience); [TVW-015](../backlog/web.md#epic-tvw-e02--10-foot-experience); [TVW-016](../backlog/web.md#epic-tvw-e02--10-foot-experience); [TVW-017](../backlog/web.md#epic-tvw-e02--10-foot-experience); [TVW-019](../backlog/web.md#epic-tvw-e02--10-foot-experience) · `webos`, `tizen` · [doc](../engineering/surfaces/webos.md)
- [ ] webOS adapter, probes, DTS spike, low-RAM mode, Back behaviour — [TVW-030](../backlog/web.md#epic-tvw-e03--tv-playback-and-capability-probes); [TVW-033](../backlog/web.md#epic-tvw-e03--tv-playback-and-capability-probes); [TVW-092](../backlog/web.md#tvw-e11--planning-set-v2-2026-10-29-webos); [TVW-098](../backlog/web.md#tvw-e11--planning-set-v2-2026-10-29-webos); [TVW-097](../backlog/web.md#tvw-e11--planning-set-v2-2026-10-29-webos) · `webos` · [doc](../engineering/surfaces/webos.md)
- [ ] AVPlay adapter, caption layer, suspend/resume, on-screen Return/Exit if required — [TVW-031](../backlog/web.md#epic-tvw-e03--tv-playback-and-capability-probes); [TVW-103](../backlog/web.md#tvw-e12--planning-set-v2-2026-10-29-tizen); [TVW-105](../backlog/web.md#tvw-e12--planning-set-v2-2026-10-29-tizen); [TVW-104](../backlog/web.md#tvw-e12--planning-set-v2-2026-10-29-tizen) · `tizen` · [doc](../engineering/surfaces/tizen.md)
- [ ] Per-model override table, JASSUB/burn-in subtitles, playback matrix tests — [TVW-034](../backlog/web.md#epic-tvw-e03--tv-playback-and-capability-probes); [TVW-036](../backlog/web.md#epic-tvw-e03--tv-playback-and-capability-probes); [TVW-037](../backlog/web.md#epic-tvw-e03--tv-playback-and-capability-probes) · `webos`, `tizen` · [doc](../engineering/surfaces/tizen.md)
- [ ] Phone-assisted discovery; 90 s pairing pass bar — [TVW-112](../backlog/web.md#tvw-e14--planning-set-v2-2026-10-29-tv-pairing-and-discovery); [TVW-113](../backlog/web.md#tvw-e14--planning-set-v2-2026-10-29-tv-pairing-and-discovery) · `webos`, `tizen`, `vega-os` · [doc](../experience/03-surface-variances.md)
- [ ] GP acceptance on every LG and Samsung lab set — [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) · `webos`, `tizen` · [doc](../engineering/core/06-conformance-and-quality.md)
- [ ] Plex and Jellyfin importers with dry-run preview — [SRV-173](../backlog/server.md#srv-e17--backup-restore-and-migration); [SRV-174](../backlog/server.md#srv-e17--backup-restore-and-migration); [SRV-176](../backlog/server.md#srv-e17--backup-restore-and-migration) · `server` · [doc](../experience/05-roles-and-server-journeys.md)
- [ ] Partner Seller outcome recorded; US-only fallback decided if refused (DR-30) — [TVW-099](../backlog/web.md#tvw-e12--planning-set-v2-2026-10-29-tizen) · `tizen` · [doc](../engineering/surfaces/tizen.md)

### CP-5.2 — Release candidate

_Phase 5 · M18.5 · owner: Program lead · [roadmap entry](01-roadmap.md#cp-52--release-candidate)_

- [ ] **Entry:** Feature freeze; ABI freeze ([CORE-094](../backlog/core.md#epic-core-e10--quality-simulator-and-docs)).
- [ ] **Exit:** Security audit and pen test high findings fixed; every Tier 1 surface passes GP acceptance and its parity column is signed; budgets green; all store submissions filed with demo-server notes.
- [ ] Third-party security audit and pen test; high findings fixed — [PGM-031](../backlog/program.md#pgm-e04--security-and-launch); [SRV-183](../backlog/server.md#srv-e18--security-and-privacy) · `program` · [doc](../backlog/program.md)
- [ ] Privacy policy, charter final, launch plan — [PGM-014](../backlog/program.md#pgm-e02--legal-and-licensing); [PGM-004](../backlog/program.md#pgm-e01--decisions-that-shape-scope); [PGM-034](../backlog/program.md#pgm-e04--security-and-launch); [CLD-005](../backlog/cloud.md#cld-e01--charter-privacy-and-decisions) · `program` · [doc](../backlog/program.md)
- [ ] Interface freeze for 1.0 and migration guide — [CORE-094](../backlog/core.md#epic-core-e10--quality-simulator-and-docs) · `core` · [doc](../engineering/core/01-app-core.md)
- [ ] Every Tier 1 parity column signed; human check sheets for every Tier 1 RC — [PGM-041](../backlog/program.md#pgm-e06--planning-set-v2-2026-10-29-lab-parity-and-walk-tests); [CORE-132](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) · `program` · [doc](../engineering/parity-matrix.md)
- [ ] Privacy manifest, review notes with demo server, LGPL materials, screenshots — [APL-120](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness); [APL-121](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness); [APL-122](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness); [APL-123](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness) · `tvos`, `ios`, `ipados`, `macos` · [doc](../engineering/surfaces/tvos.md)
- [ ] TV quality review, Data Safety + Amazon privacy, LGPL materials, assets, account-deletion statement — [AND-120](../backlog/android.md#epic-and-e16--distribution-and-store-readiness); [AND-121](../backlog/android.md#epic-and-e16--distribution-and-store-readiness); [AND-123](../backlog/android.md#epic-and-e16--distribution-and-store-readiness); [AND-125](../backlog/android.md#epic-and-e16--distribution-and-store-readiness); [AND-145](../backlog/android.md#and-e22--planning-set-v2-2026-10-29-phone-tablet-and-car) · `android-tv`, `android-mobile`, `fire-os` · [doc](../engineering/surfaces/android-tv.md)
- [ ] LG, Samsung and Vega submissions with store assets and LG UX scenario doc — [TVW-043](../backlog/web.md#epic-tvw-e04--packaging-and-stores); [TVW-044](../backlog/web.md#epic-tvw-e04--packaging-and-stores); [TVW-045](../backlog/web.md#epic-tvw-e04--packaging-and-stores); [TVW-046](../backlog/web.md#epic-tvw-e04--packaging-and-stores); [TVW-096](../backlog/web.md#tvw-e11--planning-set-v2-2026-10-29-webos) · `webos`, `tizen`, `vega-os` · [doc](../engineering/surfaces/webos.md)
- [ ] Microsoft Store Win32 listing; Flathub PR; LGPL notices — [DSK-088](../backlog/desktop.md#dsk-e09--planning-set-v2-2026-10-29-windows); [DSK-065](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep); [DSK-067](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep) · `windows`, `linux` · [doc](../engineering/surfaces/windows.md)
- [ ] Server docs site; Synology and Unraid packages submitted — [SRV-204](../backlog/server.md#srv-e20--performance-and-test-infrastructure); [SRV-194](../backlog/server.md#srv-e19--distribution) · `server` · [doc](../engineering/surfaces/server-targets.md)
- [ ] Final name and logo applied in every stack — [DS-008](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name) · `design-system` · [doc](../backlog/00-index.md)

### CP-5.3 — 1.0 general availability

_Phase 5 · M20 (window M18–M22) · owner: Sean (go/no-go) + Program lead · [roadmap entry](01-roadmap.md#cp-53--10-general-availability)_

- [ ] **Entry:** CP-5.2 passed; every Tier 1 store approval received.
- [ ] **Exit:** Every Tier 1 surface is live in its store; charter, privacy policy, docs site and migration guides are public; launch plan executed.
- [ ] Live on the App Store (universal purchase); Mac notarized download live — [APL-121](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness); [APL-107](../backlog/apple.md#epic-apl-e14--mac-app) · `tvos`, `ios`, `ipados`, `macos` · [doc](../engineering/surfaces/tvos.md)
- [ ] Live on Google Play with TV Tier 2 'TV Optimized' approval — [AND-120](../backlog/android.md#epic-and-e16--distribution-and-store-readiness) · `android-tv`, `android-mobile` · [doc](../engineering/surfaces/android-tv.md)
- [ ] Live on the Amazon Appstore listing that will also carry Vega — [AND-119](../backlog/android.md#epic-and-e16--distribution-and-store-readiness) · `fire-os` · [doc](../engineering/surfaces/fire-os.md)
- [ ] Live on LG Content Store and Samsung (US at minimum) — [TVW-043](../backlog/web.md#epic-tvw-e04--packaging-and-stores); [TVW-044](../backlog/web.md#epic-tvw-e04--packaging-and-stores) · `webos`, `tizen` · [doc](../engineering/surfaces/tizen.md)
- [ ] Signed MSI download, winget and Microsoft Store listing live — [DSK-088](../backlog/desktop.md#dsk-e09--planning-set-v2-2026-10-29-windows); [DSK-087](../backlog/desktop.md#dsk-e09--planning-set-v2-2026-10-29-windows) · `windows` · [doc](../engineering/surfaces/windows.md)
- [ ] Web 1.0 GP acceptance in Chrome, Edge, Firefox and Safari; ships with the server — [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) · `web` · [doc](../engineering/surfaces/web.md)
- [ ] Server 1.0 on Docker, Windows, macOS, Linux, winget, apt/dnf — [SRV-E19](../backlog/server.md#srv-e19--distribution) (epic) · `server` · [doc](../engineering/surfaces/server-targets.md)
- [ ] Launch plan executed; charter and migration guides public — [PGM-034](../backlog/program.md#pgm-e04--security-and-launch); [PGM-004](../backlog/program.md#pgm-e01--decisions-that-shape-scope) · `program` · [doc](../backlog/program.md)

### CP-5.4 — Tier 2 complete

_Phase 5 · 1.0 + ≤ 3 months (≈M23) · owner: Program lead · [roadmap entry](01-roadmap.md#cp-54--tier-2-complete)_

- [ ] **Entry:** 1.0 shipped.
- [ ] **Exit:** Every Tier 2 surface is live or has a dated plan Sean accepted; Vega Tier 1 promotion reviewed; NAS packages listed.
- [ ] Flathub listing live (stable only); AppImage/deb/rpm repos — [DSK-065](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep); [DSK-062](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep) · `linux` · [doc](../engineering/surfaces/linux.md)
- [ ] Vega on the shared listing, or a dated plan; Tier 1 promotion reviewed (DR-26) — [TVW-045](../backlog/web.md#epic-tvw-e04--packaging-and-stores); [PGM-037](../backlog/program.md#pgm-e05--planning-set-v2-2026-10-29-decisions-and-tiers) · `vega-os` · [doc](../engineering/surfaces/vega-os.md)
- [ ] libre build published and registered; ChromeOS deviations documented — [AND-124](../backlog/android.md#epic-and-e16--distribution-and-store-readiness); [AND-143](../backlog/android.md#and-e22--planning-set-v2-2026-10-29-phone-tablet-and-car) · `android-mobile` · [doc](../engineering/surfaces/android-mobile.md)
- [ ] Synology Package Center and Unraid Community Apps listings — [SRV-194](../backlog/server.md#srv-e19--distribution); [SRV-239](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review) · `server` · [doc](../engineering/surfaces/server-targets.md)
- [ ] Fallback certificate provider and renewal retries — [CLD-022](../backlog/cloud.md#cld-e04--dns-and-certificates) · `cloud` · [doc](../backlog/00-index.md)

### CP-6.1 — 1.1 should-haves, wave 1

_Phase 6 · M24–M26 · owner: Program lead · [roadmap entry](01-roadmap.md#cp-61--11-should-haves-wave-1)_

- [ ] **Entry:** 1.0 stable for 60 days (assumption).
- [ ] **Exit:** Per-epic exit tests pass for each item shipped in the wave.
- [ ] Standalone music app (merged [APL-129](../backlog/apple.md#epic-apl-e20--later-platforms) / [AND-132](../backlog/android.md#epic-and-e20--device-lab-prerequisites) epic) — [APL-129](../backlog/apple.md#epic-apl-e20--later-platforms); [AND-132](../backlog/android.md#epic-and-e20--device-lab-prerequisites) · `program` · [doc](../plans/00-program-plan.md)
- [ ] Linux HDR via mpv-owned window if the spike passed — [DSK-029](../backlog/desktop.md#epic-dsk-e03--video-engine-and-display); [DSK-092](../backlog/desktop.md#dsk-e10--planning-set-v2-2026-10-29-linux) · `linux` · [doc](../engineering/surfaces/linux.md)
- [ ] MSIX package (optional Store-managed updates) — [DSK-066](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep) · `windows` · [doc](../engineering/surfaces/windows.md)
- [ ] QNAP and TrueNAS packages; Emby importer — [SRV-195](../backlog/server.md#srv-e19--distribution); [SRV-175](../backlog/server.md#srv-e17--backup-restore-and-migration) · `server` · [doc](../engineering/surfaces/server-targets.md)
- [ ] Sandboxed plugins with signing and docs (if not in 1.0) — [SRV-130](../backlog/server.md#srv-e13--plugins); [SRV-131](../backlog/server.md#srv-e13--plugins); [SRV-132](../backlog/server.md#srv-e13--plugins); [SRV-134](../backlog/server.md#srv-e13--plugins) · `server` · [doc](../backlog/00-index.md)

### CP-6.2 — 2.0 scope gate

_Phase 6 · M30+ (assumption) · owner: Sean · [roadmap entry](01-roadmap.md#cp-62--20-scope-gate)_

- [ ] **Entry:** 1.x retention and support data reviewed.
- [ ] **Exit:** 2.0 scope chosen from Phase 6 epics with per-epic exit tests.
- [ ] Federation, watch-together coordinator, stats dashboard, smart collections — [SRV-210](../backlog/server.md#srv-e21--later-phases-placeholders); [SRV-211](../backlog/server.md#srv-e21--later-phases-placeholders); [SRV-155](../backlog/server.md#srv-e15--diagnostics); [SRV-212](../backlog/server.md#srv-e21--later-phases-placeholders) · `server` · [doc](../backlog/00-index.md)
- [ ] Watch together with SharePlay — [APL-126](../backlog/apple.md#epic-apl-e19--watch-together-phase-6); [APL-127](../backlog/apple.md#epic-apl-e19--watch-together-phase-6) · `tvos`, `ios` · [doc](../backlog/00-index.md)

### CP-7.1 — Business-case gate (each later platform)

_Phase 7 · Reviewed every phase · owner: Sean · [roadmap entry](01-roadmap.md#cp-71--business-case-gate-each-later-platform)_

- [ ] **Entry:** A Tier 3 trigger in surfaces/tier-3-platforms fires.
- [ ] **Exit:** Business case accepted or declined in writing; accepted items get their own checkpoints.
- [ ] Live TV/DVR, library channels, Roku, Xbox, visionOS, low-end TV renderer by business case — [SRV-214](../backlog/server.md#srv-e21--later-phases-placeholders); [SRV-213](../backlog/server.md#srv-e21--later-phases-placeholders); [DSK-096](../backlog/desktop.md#dsk-e11--planning-set-v2-2026-10-29-consoles-and-steam-tier-3); [APL-128](../backlog/apple.md#epic-apl-e20--later-platforms); [TVW-090](../backlog/web.md#epic-tvw-e10--later-low-end-tv-renderer) · `program` · [doc](../engineering/surfaces/tier-3-platforms.md)

---

## (c) Golden-path acceptance per surface

The shared script runner ([CORE-131](../backlog/core.md)) runs GP-1…GP-10 from one script set on each surface's lowest lab device ([core/06 §2.3](../engineering/core/06-conformance-and-quality.md#23-golden-path-acceptance-tests-per-surface)). Each line gives the level the [parity matrix](../engineering/parity-matrix.md) promises, with its reason code (reasons are in [parity-matrix §5](../engineering/parity-matrix.md#5-reasons)). A `Reduced` line passes only if the surface degrades **exactly** as documented, with the documented reason code. Tier 1 surfaces must pass every line before their checkpoint; Tier 2 surfaces before theirs.

**Shared acceptance per step** (from [core/06 §2.3](../engineering/core/06-conformance-and-quality.md#23-golden-path-acceptance-tests-per-surface)): GP-1 finds the server or shows the right state, ≤ 3 s on LAN · GP-2 local approval and QR + code both work with no TV typing, ≤ 2 presses after approval · GP-3 last profile's Home opens; child profile cannot leave without PIN · GP-4 cached Home renders then refreshes; Continue Watching first · GP-5 "lotr" finds *The Lord of the Rings*, first results ≤ 150 ms · GP-6 primary action is Resume with time left; badges match the decision · GP-7 reference file plays with the expected engine, display mode and audio route; reasons match the golden table · GP-8 audio/subs one press away; track memory applies to the next episode · GP-9 up-next countdown, Back cancels, marked watched · GP-10 progress appears on a second device ≤ 3 s; handoff resumes.

#### `tvos` — Tier 1 · must pass by CP-2.3

_Lowest lab device: Apple TV 4K 2nd gen (A12). Driver tests: [APL-116](../backlog/apple.md#epic-apl-e16--quality-performance-and-device-lab); [APL-113](../backlog/apple.md#epic-apl-e15--accessibility); shared runner [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) ([core/06 §2.3](../engineering/core/06-conformance-and-quality.md)). Levels: [parity-matrix.md](../engineering/parity-matrix.md)._

- [ ] **GP-1 Server ready** — expected `F`
- [ ] **GP-2 Pair / sign in** — expected `F`
- [ ] **GP-3 Who's watching** — expected `F`
- [ ] **GP-4 Home** — expected `F`
- [ ] **GP-5 Find** — expected `F`
- [ ] **GP-6 Detail** — expected `F`
- [ ] **GP-7 Start playback** — expected `F`
- [ ] **GP-8 Watching** — expected `F`
- [ ] **GP-9 Finish** — expected `F`
- [ ] **GP-10 Continue elsewhere** — expected `F`
- [ ] Re-run passed at CP-5.2 release candidate

#### `android-tv` — Tier 1 · must pass by CP-2.3

_Lowest lab device: Chromecast with Google TV HD + Shield Pro. Driver tests: [AND-114](../backlog/android.md#epic-and-e15--quality-performance-and-device-lab); [AND-110](../backlog/android.md#epic-and-e14--accessibility); shared runner [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) ([core/06 §2.3](../engineering/core/06-conformance-and-quality.md)). Levels: [parity-matrix.md](../engineering/parity-matrix.md)._

- [ ] **GP-1 Server ready** — expected `F`
- [ ] **GP-2 Pair / sign in** — expected `F`
- [ ] **GP-3 Who's watching** — expected `F`
- [ ] **GP-4 Home** — expected `F`
- [ ] **GP-5 Find** — expected `F`
- [ ] **GP-6 Detail** — expected `F`
- [ ] **GP-7 Start playback** — expected `F`
- [ ] **GP-8 Watching** — expected `F`
- [ ] **GP-9 Finish** — expected `F`
- [ ] **GP-10 Continue elsewhere** — expected `F`
- [ ] Re-run passed at CP-5.2 release candidate

#### `fire-os` — Tier 1 · must pass by CP-2.3

_Lowest lab device: Fire TV Stick 3rd gen (1 GB) + 4K Max. Driver tests: [AND-114](../backlog/android.md#epic-and-e15--quality-performance-and-device-lab); shared runner [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) ([core/06 §2.3](../engineering/core/06-conformance-and-quality.md)). Levels: [parity-matrix.md](../engineering/parity-matrix.md)._

- [ ] **GP-1 Server ready** — expected `F`
- [ ] **GP-2 Pair / sign in** — expected `F`
- [ ] **GP-3 Who's watching** — expected `F`
- [ ] **GP-4 Home** — expected `F`
- [ ] **GP-5 Find** — expected `F`
- [ ] **GP-6 Detail** — expected `F`
- [ ] **GP-7 Start playback** — expected `F`
- [ ] **GP-8 Watching** — expected `F`
- [ ] **GP-9 Finish** — expected `F`
- [ ] **GP-10 Continue elsewhere** — expected `F`
- [ ] Re-run passed at CP-5.2 release candidate

#### `ios` — Tier 1 · must pass by CP-3.3

_Lowest lab device: iPhone 11-class. Driver tests: [APL-116](../backlog/apple.md#epic-apl-e16--quality-performance-and-device-lab); shared runner [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) ([core/06 §2.3](../engineering/core/06-conformance-and-quality.md)). Levels: [parity-matrix.md](../engineering/parity-matrix.md)._

- [ ] **GP-1 Server ready** — expected `A·r03`
- [ ] **GP-2 Pair / sign in** — expected `A·r04`
- [ ] **GP-3 Who's watching** — expected `A·r02`
- [ ] **GP-4 Home** — expected `A·r01`
- [ ] **GP-5 Find** — expected `A·r01`
- [ ] **GP-6 Detail** — expected `A·r01`
- [ ] **GP-7 Start playback** — expected `F`
- [ ] **GP-8 Watching** — expected `A·r01`
- [ ] **GP-9 Finish** — expected `F`
- [ ] **GP-10 Continue elsewhere** — expected `F`
- [ ] Re-run passed at CP-5.2 release candidate

#### `ipados` — Tier 1 · must pass by CP-3.3

_Lowest lab device: Oldest supported iPad. Driver tests: [APL-144](../backlog/apple.md#apl-e22--planning-set-v2-2026-10-29-iphone-and-ipad); shared runner [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) ([core/06 §2.3](../engineering/core/06-conformance-and-quality.md)). Levels: [parity-matrix.md](../engineering/parity-matrix.md)._

- [ ] **GP-1 Server ready** — expected `A·r03`
- [ ] **GP-2 Pair / sign in** — expected `A·r04`
- [ ] **GP-3 Who's watching** — expected `A·r02`
- [ ] **GP-4 Home** — expected `A·r01`
- [ ] **GP-5 Find** — expected `A·r01`
- [ ] **GP-6 Detail** — expected `A·r01`
- [ ] **GP-7 Start playback** — expected `F`
- [ ] **GP-8 Watching** — expected `A·r01`
- [ ] **GP-9 Finish** — expected `F`
- [ ] **GP-10 Continue elsewhere** — expected `F`
- [ ] Re-run passed at CP-5.2 release candidate

#### `android-mobile` — Tier 1 · must pass by CP-3.3

_Lowest lab device: Low-end Android phone + Pixel. Driver tests: [AND-115](../backlog/android.md#epic-and-e15--quality-performance-and-device-lab); [AND-142](../backlog/android.md#and-e22--planning-set-v2-2026-10-29-phone-tablet-and-car); shared runner [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) ([core/06 §2.3](../engineering/core/06-conformance-and-quality.md)). Levels: [parity-matrix.md](../engineering/parity-matrix.md)._

- [ ] **GP-1 Server ready** — expected `A·r03`
- [ ] **GP-2 Pair / sign in** — expected `A·r04`
- [ ] **GP-3 Who's watching** — expected `A·r02`
- [ ] **GP-4 Home** — expected `A·r01`
- [ ] **GP-5 Find** — expected `A·r01`
- [ ] **GP-6 Detail** — expected `A·r01`
- [ ] **GP-7 Start playback** — expected `F`
- [ ] **GP-8 Watching** — expected `A·r01`
- [ ] **GP-9 Finish** — expected `F`
- [ ] **GP-10 Continue elsewhere** — expected `F`
- [ ] Re-run passed at CP-5.2 release candidate

#### `macos` — Tier 1 · must pass by CP-4.2

_Lowest lab device: M1 Mac + HDR display. Driver tests: [APL-152](../backlog/apple.md#apl-e23--planning-set-v2-2026-10-29-mac); shared runner [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) ([core/06 §2.3](../engineering/core/06-conformance-and-quality.md)). Levels: [parity-matrix.md](../engineering/parity-matrix.md)._

- [ ] **GP-1 Server ready** — expected `A·r03`
- [ ] **GP-2 Pair / sign in** — expected `A·r04`
- [ ] **GP-3 Who's watching** — expected `A·r02`
- [ ] **GP-4 Home** — expected `A·r01`
- [ ] **GP-5 Find** — expected `A·r01`
- [ ] **GP-6 Detail** — expected `A·r01`
- [ ] **GP-7 Start playback** — expected `F`
- [ ] **GP-8 Watching** — expected `A·r01`
- [ ] **GP-9 Finish** — expected `F`
- [ ] **GP-10 Continue elsewhere** — expected `F`
- [ ] Re-run passed at CP-5.2 release candidate

#### `windows` — Tier 1 · must pass by CP-4.2

_Lowest lab device: Intel N100 mini-PC + HDR monitor (windowed and HTPC). Driver tests: [DSK-073](../backlog/desktop.md#epic-dsk-e07--quality-and-accessibility); shared runner [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) ([core/06 §2.3](../engineering/core/06-conformance-and-quality.md)). Levels: [parity-matrix.md](../engineering/parity-matrix.md)._

- [ ] **GP-1 Server ready** — expected `F`
- [ ] **GP-2 Pair / sign in** — expected `A·r04`
- [ ] **GP-3 Who's watching** — expected `A·r02`
- [ ] **GP-4 Home** — expected `A·r01`
- [ ] **GP-5 Find** — expected `A·r01`
- [ ] **GP-6 Detail** — expected `A·r01`
- [ ] **GP-7 Start playback** — expected `F`
- [ ] **GP-8 Watching** — expected `A·r01`
- [ ] **GP-9 Finish** — expected `F`
- [ ] **GP-10 Continue elsewhere** — expected `F`
- [ ] Re-run passed at CP-5.2 release candidate

#### `webos` — Tier 1 · must pass by CP-5.1

_Lowest lab device: LG 2021 (webOS 6), LG 2023 OLED, LG 2024+. Driver tests: [TVW-037](../backlog/web.md#epic-tvw-e03--tv-playback-and-capability-probes); shared runner [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) ([core/06 §2.3](../engineering/core/06-conformance-and-quality.md)). Levels: [parity-matrix.md](../engineering/parity-matrix.md)._

- [ ] **GP-1 Server ready** — expected `A·r06`
- [ ] **GP-2 Pair / sign in** — expected `F`
- [ ] **GP-3 Who's watching** — expected `F`
- [ ] **GP-4 Home** — expected `F`
- [ ] **GP-5 Find** — expected `F`
- [ ] **GP-6 Detail** — expected `F`
- [ ] **GP-7 Start playback** — expected `F`
- [ ] **GP-8 Watching** — expected `F`
- [ ] **GP-9 Finish** — expected `F`
- [ ] **GP-10 Continue elsewhere** — expected `F`
- [ ] Re-run passed at CP-5.2 release candidate

#### `tizen` — Tier 1 · must pass by CP-5.1

_Lowest lab device: Samsung 2021 (Tizen 6), Samsung 2024+. Driver tests: [TVW-037](../backlog/web.md#epic-tvw-e03--tv-playback-and-capability-probes); shared runner [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) ([core/06 §2.3](../engineering/core/06-conformance-and-quality.md)). Levels: [parity-matrix.md](../engineering/parity-matrix.md)._

- [ ] **GP-1 Server ready** — expected `A·r06`
- [ ] **GP-2 Pair / sign in** — expected `F`
- [ ] **GP-3 Who's watching** — expected `F`
- [ ] **GP-4 Home** — expected `F`
- [ ] **GP-5 Find** — expected `F`
- [ ] **GP-6 Detail** — expected `F`
- [ ] **GP-7 Start playback** — expected `F`
- [ ] **GP-8 Watching** — expected `F`
- [ ] **GP-9 Finish** — expected `F`
- [ ] **GP-10 Continue elsewhere** — expected `F`
- [ ] Re-run passed at CP-5.2 release candidate

#### `web` — Tier 1 · must pass by CP-1.2 (Chrome) → CP-5.2 (all four browsers)

_Lowest lab device: Mid laptop: Chrome, Edge, Firefox ESR, Safari 17.1+. Driver tests: [WEB-091](../backlog/web.md#epic-web-e06--quality-accessibility-and-release); shared runner [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) ([core/06 §2.3](../engineering/core/06-conformance-and-quality.md)). Levels: [parity-matrix.md](../engineering/parity-matrix.md)._

- [ ] **GP-1 Server ready** — expected `A·r05`
- [ ] **GP-2 Pair / sign in** — expected `A·r04`
- [ ] **GP-3 Who's watching** — expected `A·r02`
- [ ] **GP-4 Home** — expected `A·r01`
- [ ] **GP-5 Find** — expected `A·r01`
- [ ] **GP-6 Detail** — expected `A·r01`
- [ ] **GP-7 Start playback** — expected `R·r08`
- [ ] **GP-8 Watching** — expected `A·r01`
- [ ] **GP-9 Finish** — expected `F`
- [ ] **GP-10 Continue elsewhere** — expected `F`
- [ ] Re-run passed at CP-5.2 release candidate

#### `vega-os` — Tier 2 · must pass by CP-3.4 or CP-5.1

_Lowest lab device: Fire TV Stick 4K (3rd gen, Vega). Driver tests: [TVW-111](../backlog/web.md#tvw-e13--planning-set-v2-2026-10-29-vega-os); shared runner [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) ([core/06 §2.3](../engineering/core/06-conformance-and-quality.md)). Levels: [parity-matrix.md](../engineering/parity-matrix.md)._

- [ ] **GP-1 Server ready** — expected `A·r07`
- [ ] **GP-2 Pair / sign in** — expected `F`
- [ ] **GP-3 Who's watching** — expected `F`
- [ ] **GP-4 Home** — expected `F`
- [ ] **GP-5 Find** — expected `F`
- [ ] **GP-6 Detail** — expected `F`
- [ ] **GP-7 Start playback** — expected `F`
- [ ] **GP-8 Watching** — expected `F`
- [ ] **GP-9 Finish** — expected `F`
- [ ] **GP-10 Continue elsewhere** — expected `F`
- [ ] Re-run passed at CP-5.2 release candidate

#### `linux` — Tier 2 · must pass by CP-4.2 (minus HDR rows)

_Lowest lab device: KDE Plasma 6.4+ Wayland, GNOME 48+, Steam Machine. Driver tests: [DSK-073](../backlog/desktop.md#epic-dsk-e07--quality-and-accessibility); [DSK-072](../backlog/desktop.md#epic-dsk-e07--quality-and-accessibility); shared runner [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) ([core/06 §2.3](../engineering/core/06-conformance-and-quality.md)). Levels: [parity-matrix.md](../engineering/parity-matrix.md)._

- [ ] **GP-1 Server ready** — expected `F`
- [ ] **GP-2 Pair / sign in** — expected `A·r04`
- [ ] **GP-3 Who's watching** — expected `A·r02`
- [ ] **GP-4 Home** — expected `A·r01`
- [ ] **GP-5 Find** — expected `A·r01`
- [ ] **GP-6 Detail** — expected `A·r01`
- [ ] **GP-7 Start playback** — expected `F`
- [ ] **GP-8 Watching** — expected `A·r01`
- [ ] **GP-9 Finish** — expected `F`
- [ ] **GP-10 Continue elsewhere** — expected `F`
- [ ] Re-run passed at CP-5.2 release candidate

#### `cast-receiver` — Tier 2 · must pass by CP-3.2

_Lowest lab device: Google TV Streamer as Cast target. Driver tests: [WEB-101](../backlog/web.md#web-e07--planning-set-v2-2026-10-29-cast-web-receiver); shared runner [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) ([core/06 §2.3](../engineering/core/06-conformance-and-quality.md)). Levels: [parity-matrix.md](../engineering/parity-matrix.md)._

- [ ] **GP-7 Start playback** — expected `A·r10`
- [ ] **GP-8 Watching** — expected `A·r10`
- [ ] **GP-9 Finish** — expected `A·r10`
- [ ] **GP-10 Continue elsewhere** — expected `A·r10`
- Not tested (N/A by design): GP-1 (N/A·r09), GP-2 (N/A·r09), GP-3 (N/A·r09), GP-4 (N/A·r09), GP-5 (N/A·r09), GP-6 (N/A·r09)
- [ ] Re-run passed at CP-5.2 release candidate

#### `airplay` — Tier 2 · must pass by CP-3.2

_Lowest lab device: Apple TV receiver + one AirPlay TV. Driver tests: [APL-153](../backlog/apple.md#apl-e24--planning-set-v2-2026-10-29-airplay-and-admin-actions); shared runner [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) ([core/06 §2.3](../engineering/core/06-conformance-and-quality.md)). Levels: [parity-matrix.md](../engineering/parity-matrix.md)._

- [ ] **GP-7 Start playback** — expected `A·r10`
- [ ] **GP-8 Watching** — expected `A·r10`
- [ ] **GP-9 Finish** — expected `A·r10`
- [ ] **GP-10 Continue elsewhere** — expected `A·r10`
- Not tested (N/A by design): GP-1 (N/A·r09), GP-2 (N/A·r09), GP-3 (N/A·r09), GP-4 (N/A·r09), GP-5 (N/A·r09), GP-6 (N/A·r09)
- [ ] Re-run passed at CP-5.2 release candidate

#### `car-audio` — Tier 2 · must pass by CP-3.2

_Lowest lab device: CarPlay simulator + Android Auto Desktop Head Unit. Driver tests: [AND-148](../backlog/android.md#and-e22--planning-set-v2-2026-10-29-phone-tablet-and-car); shared runner [CORE-131](../backlog/core.md#core-e14--planning-set-v2-2026-10-29-adapter-contract-and-conformance) ([core/06 §2.3](../engineering/core/06-conformance-and-quality.md)). Levels: [parity-matrix.md](../engineering/parity-matrix.md)._

- [ ] **GP-4 Home** — expected `A·r16`
- [ ] **GP-5 Find** — expected `A·r16`
- [ ] **GP-7 Start playback** — expected `A·r16`
- [ ] **GP-8 Watching** — expected `A·r16`
- [ ] **GP-9 Finish** — expected `A·r16`
- [ ] **GP-10 Continue elsewhere** — expected `F`
- Not tested (N/A by design): GP-1 (N/A·r09), GP-2 (N/A·r09), GP-3 (N/A·r09), GP-6 (N/A·r16)
- [ ] Re-run passed at CP-5.2 release candidate

---

## (d) Store readiness per store

Due checkpoints follow [01-roadmap.md](01-roadmap.md#4-checkpoints). Every store reviewer needs a working server and login, so the public demo server ([SRV-236](../backlog/server.md)) appears in almost every list ([core/06 §7](../engineering/core/06-conformance-and-quality.md#7-store-review-readiness)). Facts are from the surface plans' §3 and the research files they cite; items marked (verify) there stay (verify) here.

#### App Store (iOS, iPadOS, tvOS, macOS)

_Surfaces: `tvos`, `ios`, `ipados`, `macos` · owner: Apple lead · sources: [tvos.md](../engineering/surfaces/tvos.md), [ios.md](../engineering/surfaces/ios.md), [apple.md](../research/surfaces/apple.md)_

- [ ] Organisation account with D-U-N-S; Account Holder named — [APL-006](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) · due **CP-1.2**
- [ ] Bundle, extension and entitlement plan; one universal-purchase record — [APL-009](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions); [APL-010](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) · due **CP-0.2**
- [ ] CarPlay audio entitlement granted (only if music mode ships) — [APL-089](../backlog/apple.md#epic-apl-e11--music-mode-and-carplay) · due **CP-3.2**
- [ ] Purpose strings read clearly: local network, camera (QR), Bonjour list — [APL-125](../backlog/apple.md#epic-apl-e18--diagnostics-and-privacy); [APL-139](../backlog/apple.md#apl-e22--planning-set-v2-2026-10-29-iphone-and-ipad) · due **CP-3.1**
- [ ] Guideline 4.2: first launch shows discovery, the demo server and a 'set up a server' explainer — never a bare address field — [APL-121](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness) · due **CP-2.3**
- [ ] Guideline 2.1: review notes carry demo-server address and a per-store reviewer account — [APL-121](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness); [SRV-236](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review) · due **CP-2.3**
- [ ] Guidelines 5.2.x: no copyrighted posters in screenshots or on the demo server; no ripping/indexer copy — [APL-123](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness); [SRV-236](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review) · due **CP-5.2**
- [ ] Guideline 2.5.2: server-sent layouts are data, never code — [CORE-098](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates) · due **CP-2.3**
- [ ] Guideline 5.1.1: privacy policy link; in-app delete path for accounts the app creates — [APL-142](../backlog/apple.md#apl-e22--planning-set-v2-2026-10-29-iphone-and-ipad); [PGM-014](../backlog/program.md#pgm-e02--legal-and-licensing) · due **CP-3.3**
- [ ] Privacy manifest and nutrition labels ('Data Not Collected' except opt-in diagnostics) — [APL-120](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness) · due **CP-5.2**
- [ ] LGPL: FFmpeg/MPVKit as dynamic frameworks we sign; relinking materials published; licence screen — [APL-021](../backlog/apple.md#epic-apl-e02--project-foundation); [APL-122](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness); [PGM-010](../backlog/program.md#pgm-e02--legal-and-licensing) · due **CP-5.2**
- [ ] Age rating via Apple's questionnaire; not listed in Kids category — [APL-120](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness) · due **CP-5.2**
- [ ] Screenshots and previews per device class — [APL-123](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness) · due **CP-5.2**
- [ ] Current minimum Xcode/SDK met (raised every spring) — [APL-018](../backlog/apple.md#epic-apl-e02--project-foundation) · due **CP-5.2**
- [ ] iPad build marked compatible with Apple Vision Pro — [APL-148](../backlog/apple.md#apl-e22--planning-set-v2-2026-10-29-iphone-and-ipad) · due **CP-5.2**

#### TestFlight (all Apple betas)

_Surfaces: `tvos`, `ios`, `ipados`, `macos` · owner: Apple lead · sources: [apple.md](../research/surfaces/apple.md)_

- [ ] Internal groups (≤ 100) with automated uploads — [APL-119](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness) · due **CP-2.1**
- [ ] External groups (≤ 10,000): first build of each version passes beta review with demo-server notes — [APL-119](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness); [APL-121](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness) · due **CP-2.3**
- [ ] Public invite link for the public beta programme — [PGM-033](../backlog/program.md#pgm-e04--security-and-launch) · due **CP-3.3**
- [ ] Build-expiry calendar: no tester build older than 90 days — [APL-119](../backlog/apple.md#epic-apl-e17--distribution-and-store-readiness) · due **CP-2.3**

#### Mac direct download (notarized)

_Surfaces: `macos` · owner: Apple lead · sources: [macos.md](../engineering/surfaces/macos.md)_

- [ ] Developer ID signing, hardened runtime, notarization with notarytool; every bundled dylib signed — [APL-107](../backlog/apple.md#epic-apl-e14--mac-app) · due **CP-4.2**
- [ ] Sparkle updates with signed appcasts; beta channel — [APL-107](../backlog/apple.md#epic-apl-e14--mac-app) · due **CP-4.2**
- [ ] Same CI suite on App Store and direct builds — [APL-152](../backlog/apple.md#apl-e23--planning-set-v2-2026-10-29-mac) · due **CP-4.2**
- [ ] Server for Mac as a separate notarized pkg with a launchd daemon — [SRV-237](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review) · due **CP-4.2**

#### Google Play (phones, tablets, Android TV, Google TV)

_Surfaces: `android-tv`, `android-mobile` · owner: Android lead · sources: [android-tv.md](../engineering/surfaces/android-tv.md), [android-mobile.md](../engineering/surfaces/android-mobile.md), [google-amazon.md](../research/surfaces/google-amazon.md)_

- [ ] Organisation account (avoids the 12-tester × 14-day rule) — [AND-006](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) · due **CP-1.2**
- [ ] One listing for phone + TV; App Bundle; Play App Signing; TV form factor opted in — [AND-010](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) · due **CP-2.1**
- [ ] Internal, closed and open tracks with automated uploads — [AND-118](../backlog/android.md#epic-and-e16--distribution-and-store-readiness) · due **CP-2.1**
- [ ] armeabi-v7a + arm64-v8a, 16 KB aligned for TV — [AND-009](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions); [AND-135](../backlog/android.md#and-e21--planning-set-v2-2026-10-29-android-tv-and-google-tv) · due **CP-2.1**
- [ ] TV-G5: working reviewer login on the demo server — [SRV-236](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review) · due **CP-2.3**
- [ ] TV-G4/LB/BN/ML/MT/WB: unaltered TV screenshot, 320×180 banner, LEANBACK launcher, touchscreen not required, never opens a browser — [AND-125](../backlog/android.md#epic-and-e16--distribution-and-store-readiness) · due **CP-2.3**
- [ ] TV quality 'Tier 2 TV Optimized' plus TV-FR, TV-AO, TV-AX items — [AND-120](../backlog/android.md#epic-and-e16--distribution-and-store-readiness) · due **CP-5.2**
- [ ] Engage access or Watch Next fallback for Continue Watching — [AND-133](../backlog/android.md#and-e21--planning-set-v2-2026-10-29-android-tv-and-google-tv); [AND-100](../backlog/android.md#epic-and-e13--os-integrations) · due **CP-2.3**
- [ ] Data Safety form; foreground-service type declarations — [AND-121](../backlog/android.md#epic-and-e16--distribution-and-store-readiness); [AND-122](../backlog/android.md#epic-and-e16--distribution-and-store-readiness) · due **CP-3.3**
- [ ] Account-deletion statement and link (accounts live on the user's server) — [AND-145](../backlog/android.md#and-e22--planning-set-v2-2026-10-29-phone-tablet-and-car) · due **CP-5.2**
- [ ] Target API 37 for phones by Aug 2027; local-network permission handled — [AND-134](../backlog/android.md#and-e21--planning-set-v2-2026-10-29-android-tv-and-google-tv) · due **CP-3.1**
- [ ] Developer verification: standard and libre keys registered — [AND-012](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions); [AND-141](../backlog/android.md#and-e22--planning-set-v2-2026-10-29-phone-tablet-and-car) · due **CP-1.2**
- [ ] LGPL relinking materials published — [AND-123](../backlog/android.md#epic-and-e16--distribution-and-store-readiness) · due **CP-5.2**
- [ ] Android Auto form factor opted in (if music mode ships) — [AND-094](../backlog/android.md#epic-and-e11--music-mode-session-and-android-auto) · due **CP-3.2**
- [ ] Store copy never mentions torrents, IPTV lists or 'free movies' — [AND-125](../backlog/android.md#epic-and-e16--distribution-and-store-readiness) · due **CP-5.2**

#### Amazon Appstore — Fire OS

_Surfaces: `fire-os` · owner: Android lead · sources: [fire-os.md](../engineering/surfaces/fire-os.md), [google-amazon.md](../research/surfaces/google-amazon.md)_

- [ ] Amazon developer account — [AND-007](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) · due **CP-1.2**
- [ ] Package name fixed so the Vega binary can share the listing — [AND-010](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) · due **CP-0.2**
- [ ] amazon variant: no Play Services, libre-dependency check, no CAMERA permission — [AND-151](../backlog/android.md#and-e23--planning-set-v2-2026-10-29-fire-os); [AND-150](../backlog/android.md#and-e23--planning-set-v2-2026-10-29-fire-os) · due **CP-2.1**
- [ ] Fire TV test criteria: D-pad UI, landscape, scales to 480p, ≤ 4 GB installed, tested on a physical device — [AND-114](../backlog/android.md#epic-and-e15--quality-performance-and-device-lab) · due **CP-2.3**
- [ ] Live App Testing beta — [AND-119](../backlog/android.md#epic-and-e16--distribution-and-store-readiness) · due **CP-2.3**
- [ ] Amazon privacy and data-collection declaration — [AND-121](../backlog/android.md#epic-and-e16--distribution-and-store-readiness) · due **CP-5.2**
- [ ] Demo-server credentials in submission notes; clean listing copy (piracy crackdown) — [SRV-236](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review); [AND-125](../backlog/android.md#epic-and-e16--distribution-and-store-readiness) · due **CP-5.2**

#### Amazon Appstore — Vega OS (shared listing)

_Surfaces: `vega-os` · owner: Web lead · sources: [vega-os.md](../engineering/surfaces/vega-os.md), [google-amazon.md](../research/surfaces/google-amazon.md)_

- [ ] Same listing and package name as Fire OS — [AND-010](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions); [TVW-045](../backlog/web.md#epic-tvw-e04--packaging-and-stores) · due **CP-0.2**
- [ ] Manifest: launcher category; static HTTP allow-list; LAN TLS behaviour proven — [TVW-109](../backlog/web.md#tvw-e13--planning-set-v2-2026-10-29-vega-os) · due **CP-0.3**
- [ ] Vega packaging installs in developer mode from CI — [TVW-042](../backlog/web.md#epic-tvw-e04--packaging-and-stores) · due **CP-4.2**
- [ ] Amazon KPIs treated as hard budgets: memory < 400 MiB, cold TTFF < 1.5 s, first frame < 2.5 s — [TVW-108](../backlog/web.md#tvw-e13--planning-set-v2-2026-10-29-vega-os); [TVW-111](../backlog/web.md#tvw-e13--planning-set-v2-2026-10-29-vega-os) · due **CP-3.4**
- [ ] Confirm whether Live App Testing covers Vega builds (verify) — [AND-119](../backlog/android.md#epic-and-e16--distribution-and-store-readiness) · due **CP-3.4**
- [ ] Submission alongside the Fire OS listing, with demo-server notes — [TVW-045](../backlog/web.md#epic-tvw-e04--packaging-and-stores); [SRV-236](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review) · due **CP-5.2**

#### LG Content Store (webOS)

_Surfaces: `webos` · owner: Web lead · sources: [webos.md](../engineering/surfaces/webos.md), [smart-tv.md](../research/surfaces/smart-tv.md)_

- [ ] LG Seller Lounge account as the company; app name reserved — [TVW-095](../backlog/web.md#tvw-e11--planning-set-v2-2026-10-29-webos) · due **CP-2.1**
- [ ] Developer Mode lab with scripted session auto-extend and expiry alert — [TVW-093](../backlog/web.md#tvw-e11--planning-set-v2-2026-10-29-webos); [TVW-006](../backlog/web.md#epic-tvw-e01--tv-web-foundations-and-spikes) · due **CP-2.1**
- [ ] `.ipk` packaging and appinfo from CI — [TVW-040](../backlog/web.md#epic-tvw-e04--packaging-and-stores) · due **CP-4.2**
- [ ] UX scenario document and current self-checklist — [TVW-096](../backlog/web.md#tvw-e11--planning-set-v2-2026-10-29-webos) · due **CP-5.2**
- [ ] Store assets and listing copy ('your own media server'; no 'play any URL') — [TVW-046](../backlog/web.md#epic-tvw-e04--packaging-and-stores) · due **CP-5.2**
- [ ] All countries requested at first submission; demo-server reviewer account in notes — [TVW-043](../backlog/web.md#epic-tvw-e04--packaging-and-stores); [SRV-236](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review) · due **CP-5.2**
- [ ] Release cadence: batched (proposal: monthly) because every update is re-reviewed — [TVW-043](../backlog/web.md#epic-tvw-e04--packaging-and-stores) · due **CP-5.3**

#### Samsung Seller Office (Tizen)

_Surfaces: `tizen` · owner: Web lead · sources: [tizen.md](../engineering/surfaces/tizen.md), [smart-tv.md](../research/surfaces/smart-tv.md)_

- [ ] Seller Office account as the company; Partner Seller requested (needs entity + name) — [TVW-099](../backlog/web.md#tvw-e12--planning-set-v2-2026-10-29-tizen); [PGM-002](../backlog/program.md#pgm-e01--decisions-that-shape-scope) · due **CP-1.3**
- [ ] Author and distributor certificates with every lab TV's DUID — [TVW-100](../backlog/web.md#tvw-e12--planning-set-v2-2026-10-29-tizen) · due **CP-2.1**
- [ ] `.wgt` packaging with certificates from CI — [TVW-041](../backlog/web.md#epic-tvw-e04--packaging-and-stores) · due **CP-4.2**
- [ ] On-screen Return/Exit if Samsung's checklist requires (Tizen build only) — [TVW-104](../backlog/web.md#tvw-e12--planning-set-v2-2026-10-29-tizen) · due **CP-5.1**
- [ ] Assets: icons ≤ 300 KB PNG, screenshots 1280×720 or 1920×1080 ≤ 500 KB, PPTX UI description — [TVW-046](../backlog/web.md#epic-tvw-e04--packaging-and-stores) · due **CP-5.2**
- [ ] Test info with demo-server credentials; TV model groups chosen — [TVW-044](../backlog/web.md#epic-tvw-e04--packaging-and-stores); [SRV-236](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review) · due **CP-5.2**
- [ ] Countries: US as Public Seller; others only with Partner Seller (DR-30) — [TVW-099](../backlog/web.md#tvw-e12--planning-set-v2-2026-10-29-tizen) · due **CP-5.1**
- [ ] No 'play any URL / M3U' feature on TV — [TVW-046](../backlog/web.md#epic-tvw-e04--packaging-and-stores) · due **CP-5.2**

#### Microsoft Store (Win32 listing)

_Surfaces: `windows` · owner: Desktop lead · sources: [windows.md](../engineering/surfaces/windows.md), [desktop-console-web-server.md](../research/surfaces/desktop-console-web-server.md)_

- [ ] Code signing method chosen for the legal entity (Azure Artifact Signing or OV on HSM) — [DSK-086](../backlog/desktop.md#dsk-e09--planning-set-v2-2026-10-29-windows) · due **CP-3.3**
- [ ] MSI signed by a trusted CA, x64 + ARM64, silent install — [DSK-060](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep); [DSK-086](../backlog/desktop.md#dsk-e09--planning-set-v2-2026-10-29-windows) · due **CP-4.2**
- [ ] Store listing with the Win32 MSI; our updater keeps working — [DSK-088](../backlog/desktop.md#dsk-e09--planning-set-v2-2026-10-29-windows) · due **CP-5.2**
- [ ] IARC age rating; demo-server notes for reviewers — [DSK-088](../backlog/desktop.md#dsk-e09--planning-set-v2-2026-10-29-windows); [SRV-236](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review) · due **CP-5.2**
- [ ] MSIX (Store-managed updates) only if wanted later — [DSK-066](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep) · due **CP-6.1**

#### winget

_Surfaces: `windows`, `server` · owner: Desktop lead · sources: [windows.md](../engineering/surfaces/windows.md), [server-targets.md](../engineering/surfaces/server-targets.md)_

- [ ] Server manifest PR to microsoft/winget-pkgs (stable versioned URL, silent switch) — [SRV-240](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review) · due **CP-1.3**
- [ ] Desktop app manifest — [DSK-087](../backlog/desktop.md#dsk-e09--planning-set-v2-2026-10-29-windows) · due **CP-4.2**

#### Flathub

_Surfaces: `linux` · owner: Desktop lead · sources: [linux.md](../engineering/surfaces/linux.md), [desktop-console-web-server.md](../research/surfaces/desktop-console-web-server.md)_

- [ ] App ID on a domain we control, verified for the badge — [DSK-094](../backlog/desktop.md#dsk-e10--planning-set-v2-2026-10-29-linux) · due **CP-2.1**
- [ ] From-source, offline build dry run (Tauri, libmpv, FFmpeg, vendored crates and npm) — [DSK-093](../backlog/desktop.md#dsk-e10--planning-set-v2-2026-10-29-linux) · due **CP-2.1**
- [ ] Flatpak manifest: minimal permissions; justify any --device=all for passthrough — [DSK-061](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep) · due **CP-4.2**
- [ ] AppStream metainfo, full English UI, Freedesktop 25.08+ runtime, VA driver extensions — [DSK-061](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep) · due **CP-4.2**
- [ ] PR on the new-pr branch with demo-server notes (stable releases only) — [DSK-065](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep); [SRV-236](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review) · due **CP-5.2**
- [ ] Listed — [DSK-065](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep) · due **CP-5.4**

#### Snap Store (optional, low priority)

_Surfaces: `linux` · owner: Desktop lead · sources: [desktop-console-web-server.md](../research/surfaces/desktop-console-web-server.md)_

- [ ] Decide whether to publish a strict-confinement Snap (automatic review) — [DSK-062](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep) · due **CP-5.4**

#### Own repositories (AppImage, apt, dnf)

_Surfaces: `linux`, `server` · owner: Desktop lead · sources: [linux.md](../engineering/surfaces/linux.md), [server-targets.md](../engineering/surfaces/server-targets.md)_

- [ ] Server deb/rpm and apt/dnf repos with GPG-signed metadata — [SRV-193](../backlog/server.md#srv-e19--distribution); [SRV-240](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review) · due **CP-1.3**
- [ ] Desktop AppImage (self-updating), deb and rpm — [DSK-062](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep); [DSK-064](../backlog/desktop.md#epic-dsk-e06--packaging-updates-and-signing-prep) · due **CP-4.2**

#### Containers (GHCR / Docker Hub)

_Surfaces: `server` · owner: Server lead · sources: [server-targets.md](../engineering/surfaces/server-targets.md)_

- [ ] amd64 + arm64 images, host-networking docs, cosign signatures — [SRV-190](../backlog/server.md#srv-e19--distribution); [SRV-241](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review) · due **CP-1.3**
- [ ] Docker-on-Mac, bridge-networking and GPU-visibility detectors in the wizard — [SRV-229](../backlog/server.md#srv-e23--planning-set-v2-2026-10-29-setup-checks-and-secure-address) · due **CP-1.2**

#### NAS stores (Synology, QNAP, Unraid, TrueNAS)

_Surfaces: `server` · owner: Server lead · sources: [server-targets.md](../engineering/surfaces/server-targets.md), [desktop-console-web-server.md](../research/surfaces/desktop-console-web-server.md)_

- [ ] Synology: supported Container Manager compose path — [SRV-238](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review) · due **CP-1.3**
- [ ] Synology: developer application filed; DSM 7 unprivileged SPK, os_min_ver ≥ 7.0-40000, LGPL FFmpeg — [SRV-239](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review) · due **CP-3.3**
- [ ] Synology Package Center and Unraid Community Apps submitted — [SRV-194](../backlog/server.md#srv-e19--distribution) · due **CP-5.2**
- [ ] Unraid: OSI licence on the template repo, valid XML template, ca_profile.xml (needed whatever DR-01 says) — [SRV-194](../backlog/server.md#srv-e19--distribution); [PGM-001](../backlog/program.md#pgm-e01--decisions-that-shape-scope) · due **CP-5.4**
- [ ] Synology and Unraid listed — [SRV-194](../backlog/server.md#srv-e19--distribution) · due **CP-5.4**
- [ ] QNAP (QDK signing, tested platforms only, ask before opening a port) and TrueNAS (community train PR) — [SRV-195](../backlog/server.md#srv-e19--distribution) · due **CP-6.1**

#### Google Cast Developer Console

_Surfaces: `cast-receiver` · owner: Web lead · sources: [cast-receiver.md](../engineering/surfaces/cast-receiver.md), [google-amazon.md](../research/surfaces/google-amazon.md)_

- [ ] Registration ($5) and application ID; receiver hosted at a fixed HTTPS URL; lab serials registered — [WEB-098](../backlog/web.md#web-e07--planning-set-v2-2026-10-29-cast-web-receiver) · due **CP-2.1**
- [ ] Cast media over our TLS, self-signed and plain HTTP tested — [WEB-099](../backlog/web.md#web-e07--planning-set-v2-2026-10-29-cast-web-receiver) · due **CP-2.1**
- [ ] Versioned sender ↔ receiver message contract; Cast design checklist review — [WEB-100](../backlog/web.md#web-e07--planning-set-v2-2026-10-29-cast-web-receiver); [WEB-102](../backlog/web.md#web-e07--planning-set-v2-2026-10-29-cast-web-receiver) · due **CP-5.2**
