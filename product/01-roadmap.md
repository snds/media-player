# Roadmap with checkpoints

_Status: plan for Sean's review. Nothing is built. Written 2026-10-29._
_Parent: [00-product-plan.md](00-product-plan.md). Phase numbers are the program plan's ([plans/00 §4](../plans/00-program-plan.md#4-phases)). Tick progress in [02-checklist-map.md](02-checklist-map.md); import [checkpoints.csv](checkpoints.csv) into a tracker._

## 1. The answer first

- **Eight phases, 22 checkpoints.** Phases 0–7 keep the program plan's numbers and exit tests. Each phase now ends in one or more **checkpoints (gates)** with an ID, a month window, an owner, entry criteria and measurable exit criteria.
- **Months are counted from the start of Phase 0 (M0).** Sean set **M0 = 3 November 2026** (DR-45). The team is Sean and Claude (DR-47).
- **The month windows now show order, not dates.** They were sized for ~19–23 people. No calendar date for 1.0 stands until the windows are re-based at CP-0.3, using how long the spikes really took ([PGM-048](../backlog/program.md#pgm-e07--planning-set-v2-2026-10-29-product-tracking)).
- **Owner roles are hats.** Claude writes code, tests and documents. Only Sean can form the legal entity, hold store accounts, sign contracts, spend money, handle physical devices and judge picture and sound. Usability tests and alpha households still need other people.
- **1.0 = CP-5.3 at M20** in the full-team sizing (18–22 months). That is not a date for this team.
- **Launch order:** browser alpha (M7) → TV betas (M10) → phone betas (M13) → desktop betas (M15) → LG/Samsung betas (M17) → 1.0 (M20) → Tier 2 complete (≈M23).
- **Critical path to 1.0:** Phase 0 spikes → core v0 in WASM → server MVP → TV playback gate → … → **TV-web playback and the LG/Samsung store reviews**, which have no service-level promise. Samsung's Partner Seller approval runs in parallel from M7 and is the single longest external wait (§8).
- **Changes reconciled from the engineering and experience sets:** Vega earlier (conditional, M13), Samsung Partner Seller filed in Phase 1, CarPlay entitlement and Engage application in Phase 0, signing from the first public download, demo server built in Phase 1 and live in Phase 2 (§3).

---

## 2. Phases and timeline

| Phase | Name (plans/00) | Months | Checkpoints | Program exit test (unchanged) |
|---|---|---|---|---|
| **0** | Spikes + foundations | M0–M2 | CP-0.1, CP-0.2, CP-0.3 | Every spike has a pass/fail result. Token pipeline outputs Swift, Kotlin and CSS. |
| **1** | Server + web (alpha) | M2–M7 | CP-1.1, CP-1.2, CP-1.3 | A household watches everything in a browser, at home and remotely. |
| **2** | TV apps (beta) | M4–M10 (overlaps 1) | CP-2.1, CP-2.2, CP-2.3 | DV, HDR10, frame-rate match and passthrough pass the device test matrix. |
| **3** | Mobile (beta) | M8–M13 | CP-3.1, CP-3.2, CP-3.3, CP-3.4 (conditional) | Offline downloads and sync survive airplane-mode tests. |
| **4** | Desktop | M11–M15 | CP-4.1, CP-4.2 | HDR10 output, refresh switching, passthrough on Windows. |
| **5** | TV web + v1.0 launch | M14–M20 (+≈3) | CP-5.1, CP-5.2, CP-5.3, CP-5.4 | Runs smoothly on 2021+ TVs. Public 1.0. |
| **6** | Should-haves | M21 onward | CP-6.1, CP-6.2 | Per-epic exit tests. |
| **7** | Later | By business case | CP-7.1 | Business case per item. |

**Timeline at a glance** (one character ≈ one month; `█` = active, `▲` = checkpoint):

```
Month        0    2    4    6    8    10   12   14   16   18   20   22   24
Phase 0      ██▲
Phase 1        ██▲██▲██▲                                    (CP-1.1 M4, 1.2 M5.5, 1.3 M7)
Phase 2            ███████▲██▲█▲                            (CP-2.1 M7.5, 2.2 M9, 2.3 M10)
Phase 3                    ██████▲██▲█▲                     (CP-3.1 M10.5, 3.2 M12, 3.3/3.4 M13)
Phase 4                          ██████▲██▲                 (CP-4.1 M13.5, 4.2 M15)
Phase 5                                 ███████▲███▲██▲███▲ (CP-5.1 M17, 5.2 M18.5, 5.3 M20, 5.4 M23)
Phase 6                                                ██████▲ (CP-6.1 M24–26)
```

**Calendar.** The old indicative calendar (1.0 around July 2028) assumed the full team and no longer applies. It returns after the CP-0.3 re-base.

**Team load.** Phases 1–3 overlap as plans/00 intends: server and TV teams start together once Phase 0 passes. Design runs one phase ahead of engineering for each app family ([plans/00 §6](../plans/00-program-plan.md#6-design-plan-whole-product)).

---

## 3. Phase changes proposed elsewhere, reconciled

| Proposal | Source | Decision here | Where it lands |
|---|---|---|---|
| Ship Vega in Phase 3 (or with the Phase 2 TV apps) instead of Phase 5 | [engineering/00 E11, §10 Q1](../engineering/00-engineering-plan.md#62-new-engineering-decisions-e1e16); [vega-os.md §13](../engineering/surfaces/vega-os.md); [experience/00 C9](../experience/00-experience-plan.md#changes-to-existing-plans-and-docs) | **Accepted, conditional.** Dev-mode alpha at CP-2.3; beta at CP-3.4 if [TVW-108](../backlog/web.md) passes and LAN TLS is GA; else Phase 5. Not with Phase 2: the TV team is full, and Vega needs the certificate helper live. | CP-0.3 decision ([PGM-037](../backlog/program.md)); CP-3.4 |
| Samsung Partner Seller request in Phase 1–2, not Phase 5 | [tizen.md §3, §13](../engineering/surfaces/tizen.md) | **Accepted.** Filed at CP-1.3; certificates at CP-2.1. | CP-1.3, CP-2.1, outcome at CP-5.1 |
| Code signing from the first public beta, not deferred | [windows.md §3](../engineering/surfaces/windows.md); [server-targets.md §3.1](../engineering/surfaces/server-targets.md); [engineering/00 C9](../engineering/00-engineering-plan.md#9-changes-to-existing-plans) | **Accepted and tightened.** Server installers signed from the household alpha (CP-1.3) because households download them. Desktop apps signed from their public beta (CP-4.2). | CP-1.3, CP-4.2 |
| Demo server in Phase 1 vs Phase 2 | [engineering/00 §11](../engineering/00-engineering-plan.md#11-proposed-tickets-program-level-imported-to-backlog-2026-10-29-ids-are-final) (Phase 1); [server-targets.md §13](../engineering/surfaces/server-targets.md) (Phase 2) | **Both.** Built by CP-1.3; live, monitored, with per-store reviewer accounts by CP-2.1. | [SRV-236](../backlog/server.md) |
| CarPlay entitlement in Phase 0 | [car-audio.md §3](../engineering/surfaces/car-audio.md) | **Moved:** needs the Apple organisation account. | CP-1.2 |
| Apply for Google Engage in Phase 0 | [engineering/00 §10 Q6](../engineering/00-engineering-plan.md#10-open-questions-for-sean); [android-tv.md §13](../engineering/surfaces/android-tv.md) | **Moved:** needs the Play account. | CP-1.2 ([AND-133](../backlog/android.md)) |
| LG beta in Phase 3–4 via Developer Mode | [webos.md §13](../engineering/surfaces/webos.md) | **Accepted as optional** (DR-31). | CP-4.2 |
| Phone pairing approver ships with the TV beta | [ios.md §13](../engineering/surfaces/ios.md); [android-mobile.md §13](../engineering/surfaces/android-mobile.md) | **Accepted.** | CP-2.3 |
| Synology compose path in Phase 1 | [experience/05 §4](../experience/05-roles-and-server-journeys.md#4-changes-to-existing-plans) | **Accepted.** | CP-1.3 ([SRV-238](../backlog/server.md)) |
| Flathub dry run in Phase 2 | [linux.md §13](../engineering/surfaces/linux.md) | **Accepted.** | CP-2.1 |
| Tizen/webOS lab, certificates and seller accounts in Phase 2 | [tizen.md §13](../engineering/surfaces/tizen.md); [webos.md §13](../engineering/surfaces/webos.md) | **Accepted.** | CP-2.1 |

---

## 4. Checkpoints

Each checkpoint lists: window, owner, entry criteria, exit criteria (measurable), the tests that prove it, and what it depends on. The per-item checklist with every ticket is in [02-checklist-map.md §(b)](02-checklist-map.md#b-per-checkpoint-checklists). Golden-path acceptance means the scripted GP-1…GP-10 suite ([CORE-131](../backlog/core.md), [core/06 §2.3](../engineering/core/06-conformance-and-quality.md#23-golden-path-acceptance-tests-per-surface)) passes on the surface's lowest lab device at the levels in the [parity matrix](../engineering/parity-matrix.md).

**Owner roles.** Sean (Owner, decisions), Program lead, Design lead, DS lead (design system), Server lead, Cloud lead, Core lead, Apple lead, Android lead, Web lead (web + TV web), Desktop lead (inside the web/desktop group), QA lead (device lab). Team shape: [plans/00 §5](../plans/00-program-plan.md#5-team-shape-for-planning-not-hiring-advice).

### Phase 0 — Spikes and foundations (M0–M2)

### CP-0.1 — Start-up

- **Window:** M0–M0.5 · **Owner:** Program lead
- **Entry:** Sean approves this planning set as the basis for Phase 0. M0 is 3 Nov 2026 (DR-45).
- **Exit (measurable):**
  - Decision log exists with every DR row in [00 §12](00-product-plan.md#12-decision-register) ([PGM-035](../backlog/program.md)).
  - A priced device list is in front of Sean and DR-48 is decided. Starting does not depend on the answer: until then, spikes use the devices on hand.
  - 100% of engineers have signed the clean-room note ([PGM-013](../backlog/program.md#pgm-e02--legal-and-licensing)).
- **Depends on:** nothing.

### CP-0.2 — Scope decisions

- **Window:** M1–M1.5 · **Owner:** Sean
- **Entry:** a one-page options paper for each decision.
- **Exit (measurable):** DR-01, DR-02, DR-05 (route), DR-06, DR-19, DR-26 closed and logged; name shortlist (DR-03) in trademark search; visual direction chosen ([DS-005](../backlog/design-system.md)); charter drafted ([PGM-004](../backlog/program.md#pgm-e01--decisions-that-shape-scope)); cloud scope fits the model ([CLD-003](../backlog/cloud.md)).
- **Tests:** none; this is a decision gate.
- **Depends on:** [PGM-E01](../backlog/program.md#pgm-e01--decisions-that-shape-scope), [PGM-010](../backlog/program.md#pgm-e02--legal-and-licensing), [DS-E01](../backlog/design-system.md).

### CP-0.3 — Spike gate

- **Window:** M2 (hard stop M2.5) · **Owner:** Core lead + QA lead
- **Entry:** lab devices for each spike on hand; reference media v1 with manifests ([PGM-021](../backlog/program.md#pgm-e03--device-lab-and-reference-media), [CORE-134](../backlog/core.md)).
- **Exit (measurable):** every gate in [backlog/00 §2](../backlog/00-index.md#2-technical-spikes-passfail-gates) has a written pass/fail, and each failure has a filed plan change approved by Sean. Specifically:

| Gate | Spikes | Pass means | If it fails |
|---|---|---|---|
| Desktop overlay | [DSK-001](../backlog/desktop.md) (3 paths incl. [DSK-085](../backlog/desktop.md)), [DSK-003](../backlog/desktop.md), [DSK-004](../backlog/desktop.md) → [DSK-002](../backlog/desktop.md) | Tauri UI over mpv with HDR10 on Windows 11 | Qt 6/QML ([DSK-E08](../backlog/desktop.md)); desktop +2–3 months (assumption) |
| Linux renderer | [DSK-091](../backlog/desktop.md) | D-1 option chosen | — |
| Apple playback | [APL-001](../backlog/apple.md), [APL-132](../backlog/apple.md), [APL-002](../backlog/apple.md), [APL-004](../backlog/apple.md), [APL-005](../backlog/apple.md), [APL-135](../backlog/apple.md) | DV 8.1 + TrueHD MKV plays; Atmos reaches receiver as MAT or PCM path known | AVPlayer + server remux for v1 |
| Android playback | [AND-001](../backlog/android.md), [AND-002](../backlog/android.md), [AND-004](../backlog/android.md), [AND-005](../backlog/android.md) | Matrix filled per device; Compose TV home meets budget on cheap device | Narrow device list; libmpv fallback |
| Core | [CORE-002](../backlog/core.md), [APL-003](../backlog/apple.md), [AND-003](../backlog/android.md), [CORE-003](../backlog/core.md), [CORE-095](../backlog/core.md), [CORE-096](../backlog/core.md) | One interface crate drives one screen on SwiftUI, Compose and Solid | Duplicate client logic (costly) |
| WASM | [CORE-097](../backlog/core.md), [CORE-004](../backlog/core.md) | `tv-lite` runs on webOS 6, Tizen 6, a Vega stick within memory | TS fallback ([CORE-048](../backlog/core.md)) |
| Server | [SRV-001](../backlog/server.md), [SRV-002](../backlog/server.md), [SRV-003](../backlog/server.md), [SRV-008](../backlog/server.md) | 50k scan in budget; remux keeps DV/TrueHD; P7→8.1 works; hole punching works | Redesign scanner; DV to Phase 6; relay-first |
| TV web | [WEB-002](../backlog/web.md), [WEB-003](../backlog/web.md), [WEB-004](../backlog/web.md), [TVW-001](../backlog/web.md), [TVW-003](../backlog/web.md) | Rails meet focus budget on 2021 sets with real DOM focus | Raise TV floor |
| Vega | [TVW-002](../backlog/web.md), [TVW-108](../backlog/web.md), [TVW-107](../backlog/web.md), [TVW-109](../backlog/web.md) | Option chosen; < 400 MiB; LAN TLS works | RN fallback ([TVW-091](../backlog/web.md)); Vega Phase 5 |
| Design on TVs | [DS-004](../backlog/design-system.md), [DS-011](../backlog/design-system.md), [DS-050](../backlog/design-system.md) | Type scale legible at 3 m; token modes work | Adjust scale/tooling |

  Also: token pipeline emits CSS, Swift and Kotlin ([DS-E02](../backlog/design-system.md)); adapter contract v0 published ([CORE-127](../backlog/core.md)); parity matrix v0 agreed.
- **Depends on:** the devices approved in DR-48. A spike that lacks its device reports "not run", not "pass". On-device Apple spikes use an individual developer account until the organisation account exists (assumption).

### Phase 1 — Server and web alpha (M2–M7)

### CP-1.1 — Walking skeleton

- **Window:** M4 · **Owner:** Core lead
- **Entry:** CP-0.3 passed or re-planned.
- **Exit (measurable):** a browser on the LAN plays one direct-play and one remux file from a scanned library through the WASM core; items appear during first scan ([SRV-044](../backlog/server.md)); licence, ABI-diff ([CORE-101](../backlog/core.md)) and size gates fail a test PR as designed.
- **Tests:** decision golden table v0 ([CORE-046](../backlog/core.md)); binding conformance ([CORE-100](../backlog/core.md)).
- **Depends on:** [SRV-E02](../backlog/server.md), [SRV-E03](../backlog/server.md), [SRV-E05](../backlog/server.md), [SRV-E07](../backlog/server.md), [CORE-E02](../backlog/core.md), [CORE-098](../backlog/core.md), [WEB-015](../backlog/web.md), [CORE-118](../backlog/core.md).

### CP-1.2 — Internal web alpha

- **Window:** M5.5 · **Owner:** Web lead
- **Entry:** CP-1.1 passed; setup wizard and player designs approved ([SRV-141](../backlog/server.md)–[SRV-147](../backlog/server.md)).
- **Exit (measurable):**
  - Within a week of the legal entity existing (DR-03, target M5): Apple organisation enrolment with D-U-N-S, Google Play organisation account and Amazon developer account are filed ([APL-006](../backlog/apple.md), [AND-006](../backlog/android.md), [AND-007](../backlog/android.md)).
  - CarPlay entitlement ([APL-089](../backlog/apple.md)) and Engage access ([AND-133](../backlog/android.md)) requested, with reference numbers recorded.
  - GP-1…GP-10 scripts pass on `web` in Chrome at its parity levels (GP-7 `R·r08`) ([CORE-131](../backlog/core.md)).
  - Install → first play ≤ 10 min on a packaged server, 5 of 5 moderated runs ([PGM-032](../backlog/program.md#pgm-e04--security-and-launch), [PGM-043](../backlog/program.md)).
  - Every degraded play shows a notice level and reason ([CORE-136](../backlog/core.md)); EX-1…EX-8 golden tests green ([CORE-135](../backlog/core.md)).
  - Search first results ≤ 150 ms on the 50k fixture.
- **Depends on:** [WEB-E03](../backlog/web.md), [WEB-E04](../backlog/web.md), [WEB-E05](../backlog/web.md), [SRV-E04](../backlog/server.md), [SRV-243](../backlog/server.md).

### CP-1.3 — Household alpha (Phase 1 exit)

- **Window:** M7 · **Owner:** Program lead
- **Entry:** CP-1.2 passed; signed installers exist for Docker, Windows, macOS and Linux.
- **Exit (measurable):**
  - ≥ 3 alpha households (assumption) watch in a browser at home **and** remotely for 14 days with no open P0 bug.
  - Remote-access verdict ≤ 20 s ([SRV-123](../backlog/server.md)); remote first frame ≤ 3 s.
  - Installers signed: Authenticode, notarization, GPG, cosign ([SRV-197](../backlog/server.md), [SRV-241](../backlog/server.md)).
  - Demo server built with licensed media only ([SRV-236](../backlog/server.md)).
  - Samsung Partner Seller request filed with a reference number ([TVW-099](../backlog/web.md)).
  - Name final and legal entity formed (DR-03).
- **Tests:** offline-cloud CI scenario green ([CLD-070](../backlog/cloud.md)); playback test matrix published ([PGM-022](../backlog/program.md#pgm-e03--device-lab-and-reference-media)).
- **Depends on:** [SRV-E12](../backlog/server.md), [SRV-E19](../backlog/server.md), [CLD-E02](../backlog/cloud.md), [CLD-E04](../backlog/cloud.md), [SRV-238](../backlog/server.md), [SRV-228](../backlog/server.md).

### Phase 2 — TV apps beta (M4–M10)

### CP-2.1 — TV internal builds

- **Window:** M7.5 · **Owner:** Apple lead + Android lead
- **Entry:** core v1 bindings pass conformance on Swift and Kotlin.
- **Exit (measurable):** tvOS, Android TV and Fire OS builds sign in to the alpha server from TestFlight internal, Play internal and Amazon Live App Testing ([APL-119](../backlog/apple.md), [AND-118](../backlog/android.md), [AND-119](../backlog/android.md)); 32/64-bit + 16 KB CI check green ([AND-135](../backlog/android.md)); demo server live with one reviewer account per store; nightly lab runs green 5 nights in a row.
- **Depends on:** [APL-E02](../backlog/apple.md), [AND-E02](../backlog/android.md), [CORE-110](../backlog/core.md), [CORE-108](../backlog/core.md), [SRV-223](../backlog/server.md), [TVW-100](../backlog/web.md), [TVW-095](../backlog/web.md), [DSK-093](../backlog/desktop.md).

### CP-2.2 — TV playback gate

- **Window:** M9 · **Owner:** QA lead
- **Entry:** engines and output services feature-complete on reference TV devices.
- **Exit (measurable):** DV, HDR10, frame-rate match and passthrough pass the device test matrix on Apple TV 4K, Shield Pro, Google TV Streamer and Fire TV 4K Max (program Phase 2 exit test); decision golden table **100%** match; playback correctness rate ≥ 99% (00 §8.2); first frame ≤ 1.5 s LAN direct play on Apple TV 4K 2nd gen; human check sheet signed ([CORE-132](../backlog/core.md)).
- **Depends on:** [APL-E07](../backlog/apple.md), [AND-E07](../backlog/android.md), [SRV-E09](../backlog/server.md), [CORE-109](../backlog/core.md), [CORE-111](../backlog/core.md), [CORE-112](../backlog/core.md), [CORE-113](../backlog/core.md); DR-04.

### CP-2.3 — TV beta (Phase 2 exit)

- **Window:** M10 · **Owner:** Program lead
- **Entry:** CP-2.2 passed; store betas configured.
- **Exit (measurable):**
  - Golden-path acceptance passes on `tvos` (Apple TV 4K 2nd gen), `android-tv` (Chromecast with Google TV HD and Shield), `fire-os` (Stick 3rd gen 1 GB).
  - Budgets in [core/06 §5](../engineering/core/06-conformance-and-quality.md#5-performance-budgets-proposed-per-surface) met; regression runner live ([CORE-133](../backlog/core.md)).
  - Parity columns signed for the three TV surfaces ([PGM-041](../backlog/program.md)); walk test done ([PGM-042](../backlog/program.md)).
  - External TestFlight beta approved; Play closed track live; Live App Testing live.
  - Phone pairing approver available on iPhone and Android ([APL-034](../backlog/apple.md), [AND-034](../backlog/android.md)).
- **Depends on:** [APL-E04](../backlog/apple.md), [APL-E05](../backlog/apple.md), [APL-E08](../backlog/apple.md), [AND-E04](../backlog/android.md), [AND-E05](../backlog/android.md), [AND-E08](../backlog/android.md), [AND-100](../backlog/android.md), [AND-134](../backlog/android.md), [DS-E10](../backlog/design-system.md).

### Phase 3 — Mobile beta (M8–M13)

### CP-3.1 — Mobile internal builds

- **Window:** M10.5 · **Owner:** Apple lead + Android lead
- **Entry:** TV beta shipped; mobile designs approved.
- **Exit (measurable):** iPhone, iPad and Android builds pass GP-1…GP-6 scripts; local-network permission flows pass on iOS and Android API 37 ([APL-125](../backlog/apple.md), [APL-140](../backlog/apple.md), [AND-134](../backlog/android.md)); size-class tests green ([APL-144](../backlog/apple.md), [AND-142](../backlog/android.md)).
- **Depends on:** [CORE-071](../backlog/core.md), [CORE-074](../backlog/core.md), [CORE-124](../backlog/core.md); DR-37, DR-39.

### CP-3.2 — Offline and casting gate

- **Window:** M12 · **Owner:** QA lead
- **Exit (measurable):** airplane-mode suite ([CORE-076](../backlog/core.md)) passes on iPhone 11-class, Pixel and the low-end phone (program Phase 3 exit test); two-device offline sync test passes ([AND-087](../backlog/android.md), [APL-083](../backlog/apple.md)); cast, AirPlay and take-over resume ≤ 3 s on LAN ([WEB-100](../backlog/web.md), [APL-092](../backlog/apple.md), [AND-137](../backlog/android.md)); CarPlay and Android Auto pass their reviews' quality checks ([APL-090](../backlog/apple.md), [AND-094](../backlog/android.md)).
- **Depends on:** [CORE-E08](../backlog/core.md), [SRV-E16](../backlog/server.md), [APL-E10](../backlog/apple.md), [AND-E10](../backlog/android.md), [APL-E12](../backlog/apple.md), [AND-E12](../backlog/android.md), [SRV-226](../backlog/server.md), [SRV-227](../backlog/server.md), [SRV-225](../backlog/server.md).

### CP-3.3 — Mobile public beta (Phase 3 exit)

- **Window:** M13 · **Owner:** Program lead
- **Exit (measurable):** public beta live on every shipped platform with a feedback path ([PGM-033](../backlog/program.md#pgm-e04--security-and-launch)); golden-path acceptance on `ios`, `ipados`, `android-mobile`; WCAG 2.2 AA audit of `web` passed ([WEB-095](../backlog/web.md)); account-deletion path in place ([APL-142](../backlog/apple.md)); first Tier 3 trigger review recorded ([PGM-039](../backlog/program.md)).
- **Depends on:** CP-3.2; DR-31, DR-32, DR-44, DR-46.

### CP-3.4 — Vega beta (conditional)

- **Window:** M13 · **Owner:** Web lead
- **Entry:** [TVW-108](../backlog/web.md) passed at CP-0.3 and Sean chose Phase 3 (DR-27); LAN DNS name + TLS is GA ([SRV-180](../backlog/server.md), [CLD-020](../backlog/cloud.md)).
- **Exit (measurable):** golden-path acceptance on Fire TV Stick 4K (3rd gen) with app memory < 400 MiB and cold start ≤ 1.5 s (Amazon guidelines, [vega-os.md §3](../engineering/surfaces/vega-os.md)); pairing ≤ 90 s ([TVW-113](../backlog/web.md)); Fire OS ↔ Vega parity check green ([TVW-111](../backlog/web.md)); build accepted for testing on the shared Amazon listing.
- **If the entry is not met:** the same exit criteria move to CP-5.1.
- **Depends on:** [TVW-110](../backlog/web.md), [TVW-032](../backlog/web.md), [TVW-033](../backlog/web.md), [TVW-112](../backlog/web.md), [TVW-042](../backlog/web.md).

### Phase 4 — Desktop (M11–M15)

### CP-4.1 — Desktop playback gate

- **Window:** M13.5 · **Owner:** Desktop lead
- **Entry:** overlay path chosen at CP-0.3 (or Qt fallback re-planned).
- **Exit (measurable):** Windows HDR10 output, refresh switching and WASAPI passthrough pass on the HDR monitor and HDMI-to-TV rig (program Phase 4 exit test; [DSK-025](../backlog/desktop.md), [DSK-027](../backlog/desktop.md), [DSK-041](../backlog/desktop.md)); display state restored after a crash ([DSK-089](../backlog/desktop.md)); macOS EDR passes ([APL-104](../backlog/apple.md)); Linux SDR + HDMI passthrough pass ([DSK-042](../backlog/desktop.md)); [DSK-071](../backlog/desktop.md#epic-dsk-e07--quality-and-accessibility) sheet signed.
- **Depends on:** [DSK-E03](../backlog/desktop.md), [DSK-E04](../backlog/desktop.md), [CORE-013](../backlog/core.md), [APL-149](../backlog/apple.md)–[APL-151](../backlog/apple.md).

### CP-4.2 — Desktop public beta (Phase 4 exit)

- **Window:** M15 · **Owner:** Desktop lead + Apple lead
- **Exit (measurable):** signed betas for `windows` (MSI x64 + ARM64, [DSK-086](../backlog/desktop.md)), `macos` (TestFlight + notarized DMG with Sparkle, [APL-107](../backlog/apple.md)) and `linux` (Flatpak/AppImage); golden-path acceptance in windowed **and** HTPC modes on `windows` and `macos`, and on `linux` minus HDR rows; screen-reader pass ([DSK-074](../backlog/desktop.md)); webOS, Tizen and Vega packages install from CI ([TVW-040](../backlog/web.md)–[TVW-042](../backlog/web.md)); backup and restore pass a rehearsal ([SRV-170](../backlog/server.md)–[SRV-172](../backlog/server.md)).
- **Depends on:** [DSK-E05](../backlog/desktop.md), [DSK-E06](../backlog/desktop.md), [DSK-E07](../backlog/desktop.md), [APL-E14](../backlog/apple.md), [TVW-E04](../backlog/web.md), [SRV-237](../backlog/server.md); DR-38.

### Phase 5 — TV web and 1.0 launch (M14–M20, +≈3)

### CP-5.1 — TV web beta

- **Window:** M17 · **Owner:** Web lead
- **Entry:** TV-web screens, adapters and probes complete; Partner Seller outcome known.
- **Exit (measurable):** golden-path acceptance on every LG and Samsung lab set (2021 and newer); warm Home ≤ 2.5 s and cold ≤ 4.0 s on 2021 sets; pairing ≤ 90 s; LG and Samsung beta distribution working (Samsung beta per model group, [smart-tv.md §1.7](../research/surfaces/smart-tv.md)); Plex and Jellyfin importers pass dry-run on three real libraries ([SRV-173](../backlog/server.md), [SRV-174](../backlog/server.md), [SRV-176](../backlog/server.md)).
- **Depends on:** [TVW-E02](../backlog/web.md), [TVW-E03](../backlog/web.md), [TVW-092](../backlog/web.md)–[TVW-098](../backlog/web.md), [TVW-103](../backlog/web.md)–[TVW-105](../backlog/web.md), [TVW-112](../backlog/web.md); DR-30, DR-33.

### CP-5.2 — Release candidate

- **Window:** M18.5 · **Owner:** Program lead
- **Entry:** feature freeze; interface freeze ([CORE-094](../backlog/core.md)).
- **Exit (measurable):** third-party audit and pen test with **zero open high findings** ([PGM-031](../backlog/program.md#pgm-e04--security-and-launch), [SRV-183](../backlog/server.md)); every Tier 1 surface passes golden-path acceptance and has a signed parity column ([PGM-041](../backlog/program.md)); budgets green on every lowest lab device; human check sheets signed; all store submissions filed with demo-server notes (02 §(d)); privacy policy reviewed ([PGM-014](../backlog/program.md#pgm-e02--legal-and-licensing)).
- **Depends on:** [APL-E17](../backlog/apple.md), [AND-E16](../backlog/android.md), [TVW-E04](../backlog/web.md), [DSK-088](../backlog/desktop.md), [DSK-065](../backlog/desktop.md), [SRV-204](../backlog/server.md), [DS-008](../backlog/design-system.md).

### CP-5.3 — 1.0 general availability

- **Window:** M20 (window M18–M22) · **Owner:** Sean (go/no-go) + Program lead
- **Entry:** CP-5.2 passed; every Tier 1 store approval received.
- **Exit (measurable):** all 11 Tier 1 surfaces live in their stores; web 1.0 passes in Chrome, Edge, Firefox ESR and Safari 17.1+; charter, privacy page, docs site and migration guides public ([PGM-004](../backlog/program.md#pgm-e01--decisions-that-shape-scope), [CLD-005](../backlog/cloud.md), [SRV-204](../backlog/server.md)); launch plan executed ([PGM-034](../backlog/program.md#pgm-e04--security-and-launch)).
- **Go/no-go rule:** ship on time with a Tier 1 surface missing only if Sean accepts it in writing and the surface has a dated plan; otherwise slip, within M22.

### CP-5.4 — Tier 2 complete

- **Window:** 1.0 + ≤ 3 months (≈M23) · **Owner:** Program lead
- **Exit (measurable):** every Tier 2 surface is live, or has a dated plan Sean accepted: Flathub listed ([DSK-065](../backlog/desktop.md)); Vega on the shared listing ([TVW-045](../backlog/web.md)) and Tier 1 promotion reviewed (DR-26); libre build registered ([AND-124](../backlog/android.md)); Synology and Unraid listed ([SRV-194](../backlog/server.md), [SRV-239](../backlog/server.md)).

### Phase 6 — Should-haves (M21 onward)

### CP-6.1 — 1.1 should-haves, wave 1

- **Window:** M24–M26 · **Owner:** Program lead
- **Scope:** standalone music app (merged [APL-129](../backlog/apple.md) / [AND-132](../backlog/android.md)); Linux HDR if [DSK-092](../backlog/desktop.md) passed; MSIX ([DSK-066](../backlog/desktop.md)); QNAP/TrueNAS ([SRV-195](../backlog/server.md)); Emby importer ([SRV-175](../backlog/server.md)); plugins if not in 1.0 ([SRV-130](../backlog/server.md)–[SRV-134](../backlog/server.md)).
- **Exit:** per-epic exit tests pass.

### CP-6.2 — 2.0 scope gate

- **Window:** M30+ (assumption) · **Owner:** Sean
- **Scope candidates:** federation ([SRV-210](../backlog/server.md)), watch together ([SRV-211](../backlog/server.md), [APL-127](../backlog/apple.md)), viewing stats ([SRV-155](../backlog/server.md)), smart collections ([SRV-212](../backlog/server.md)), sonic radio ([SRV-215](../backlog/server.md)), plugin marketplace.
- **Exit:** 2.0 scope chosen with per-epic exit tests, based on 1.x retention and support data.

### Phase 7 — Later

### CP-7.1 — Business-case gate (each later platform)

- **Window:** reviewed at every checkpoint review ([PGM-039](../backlog/program.md)) · **Owner:** Sean
- **Trigger:** a business-case trigger in [tier-3-platforms.md](../engineering/surfaces/tier-3-platforms.md) fires (for example Xbox: HTPC users ≥ 10% of desktop installs and the 1 GB spike [DSK-096](../backlog/desktop.md) passes).
- **Candidates:** live TV/DVR ([SRV-214](../backlog/server.md)), library channels ([SRV-213](../backlog/server.md)), Roku ([TVW-114](../backlog/web.md)), Xbox, native visionOS ([APL-128](../backlog/apple.md)), VIDAA ([TVW-115](../backlog/web.md)), Titan OS ([TVW-116](../backlog/web.md)), low-end TV renderer ([TVW-090](../backlog/web.md)).
- **Exit:** business case accepted or declined in writing; accepted items get their own checkpoints.

---

## 5. External dates that constrain the plan

Dates come from the research files; each is (verify) until re-checked at the checkpoint named.

| Date | What happens | Effect on us | Check at |
|---|---|---|---|
| Since 1 Aug 2026 | Google TV requires 64-bit + 32-bit with 16 KB pages for TV apps ([google-amazon.md §3.2](../research/surfaces/google-amazon.md)) | CI gate [AND-135](../backlog/android.md) | CP-2.1 |
| ~Apr 2027 | Apple raises minimum Xcode/SDK (Xcode 27 SDK) ([tvos.md §3](../engineering/surfaces/tvos.md)) | Toolchain bump before TV beta | CP-2.1 |
| Aug 2027 | Android phones target API 37 ([google-amazon.md short answer 4](../research/surfaces/google-amazon.md)) | Local-network permission work ([AND-134](../backlog/android.md)) before mobile beta | CP-3.1 |
| 2027 (global) | Android developer verification for sideloading ([google-amazon.md §1.7](../research/surfaces/google-amazon.md)) | Register libre key once the Play account exists ([AND-141](../backlog/android.md)) | CP-1.2 |
| Oct 2027 | Windows 10 extended support ends ([desktop-console-web-server.md §1.1](../research/surfaces/desktop-console-web-server.md)) | Desktop app Windows 11 only (DR-44) | CP-3.3 |
| H2 2027 | Google TV Watch Next loses support; Engage is the path ([google-amazon.md §3.4](../research/surfaces/google-amazon.md)) | Engage application at CP-1.2; launcher rows `Reduced` without it | CP-2.3 |
| Every spring | Apple SDK minimum rises | Yearly toolchain ticket ([SRV-222](../backlog/server.md) pattern) | Each spring |

---

## 6. Cut list (if the date is at risk)

If a checkpoint review shows 1.0 cannot land by M22, cut in this order. Each cut keeps the golden path intact on the main TV surfaces.

| Order | Cut or defer to 1.x | Saves | Cost to the promise |
|---|---|---|---|
| 1 | Plugins at 1.0 ([SRV-E13](../backlog/server.md)) | Server weeks | None for viewers |
| 2 | Vega to CP-5.4 (if not already in beta) | TV-web weeks | Fire TV reach on new sticks |
| 3 | Linux to CP-5.4 (already Tier 2) | Desktop weeks | Small audience |
| 4 | `car-audio` to 1.1 | Phone weeks | Music users in cars |
| 5 | Voice search beyond platform hand-off | Weeks per TV | Adapted rows become Reduced |
| 6 | Jellyfin importer kept, Plex importer to 1.1 | Server weeks | Migration wedge weaker |
| 7 | Samsung outside the US (already conditional) | Review time | EU/Asia Samsung owners wait |
| **Never cut** | Golden-path acceptance on any Tier 1 surface; security audit; charter; demo server; reason codes | — | These are the product |

---

## 7. Surface launch sequence

| Surface | Tier | Alpha (internal / dev-mode) | Beta (closed → public) | GA | Store / channel |
|---|---|---|---|---|---|
| `web` + admin console | 1 | CP-1.2 | CP-1.3 household alpha → CP-3.3 public beta | CP-5.3 | Served by the server |
| Server | — | CP-1.2 | CP-1.3 → CP-3.3 | CP-5.3 (NAS stores CP-5.4/6.1) | Docker, MSI, pkg, deb/rpm, winget |
| `tvos` | 1 | CP-2.1 | CP-2.3 | CP-5.3 | App Store / TestFlight |
| `android-tv` | 1 | CP-2.1 | CP-2.3 | CP-5.3 | Google Play |
| `fire-os` | 1 | CP-2.1 | CP-2.3 | CP-5.3 | Amazon Appstore |
| `ios` | 1 | CP-2.3 (approver) · CP-3.1 | CP-3.3 | CP-5.3 | App Store |
| `ipados` | 1 | CP-3.1 | CP-3.3 | CP-5.3 | App Store |
| `android-mobile` | 1 | CP-2.3 (approver) · CP-3.1 | CP-3.3 | CP-5.3 | Google Play (libre CP-5.4) |
| `cast-receiver` | 2 | CP-3.1 | CP-3.3 | CP-5.3 | Cast Developer Console |
| `airplay` | 2 | CP-3.1 | CP-3.3 | CP-5.3 | (inside Apple apps) |
| `car-audio` | 2 | CP-3.1 | CP-3.3 | CP-5.3 | (inside phone apps) |
| `vega-os` | 2 | CP-2.3 (dev mode) | CP-3.4 or CP-5.1 | CP-5.3 or CP-5.4 | Amazon Appstore (shared listing) |
| `macos` | 1 | CP-4.1 | CP-4.2 | CP-5.3 | Mac App Store + notarized DMG |
| `windows` | 1 | CP-4.1 | CP-4.2 | CP-5.3 | MSI, winget, Microsoft Store |
| `linux` | 2 | CP-4.1 | CP-4.2 | CP-5.4 | Flathub, AppImage, deb/rpm |
| `webos` | 1 | CP-4.2 (optional, DR-31) | CP-5.1 | CP-5.3 | LG Content Store |
| `tizen` | 1 | CP-4.2 (lab only) | CP-5.1 | CP-5.3 (US minimum) | Samsung Seller Office |

---

## 8. Critical path

**To 1.0 (longest chain).** Each arrow is a hard dependency.

```
CP-0.2 business model + name ([PGM-001](../backlog/program.md#pgm-e01--decisions-that-shape-scope), [PGM-002](../backlog/program.md#pgm-e01--decisions-that-shape-scope))
  └─► legal entity ─► Samsung Partner Seller filed ([TVW-099](../backlog/web.md#tvw-e12--planning-set-v2-2026-10-29-tizen), CP-1.3) ─► months of waiting ─► outcome (CP-5.1)
CP-0.3 core spikes ([CORE-095](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates)/096/097) ─► screens view-state ([CORE-098](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates)) ─► web on WASM (CP-1.1/1.2)
  ─► core v1 + player FSM ([CORE-110](../backlog/core.md#core-e12--planning-set-v2-2026-10-29-player-capabilities-and-session-timeline)) ─► TV playback gate (CP-2.2) ─► TV beta (CP-2.3)
  ─► tv-lite core on TV web + AVPlay/webOS adapters ([TVW-030](../backlog/web.md#epic-tvw-e03--tv-playback-and-capability-probes)/031/033) ─► TV-web beta (CP-5.1)
  ─► LG and Samsung reviews (no SLA; ~4–30 days Samsung, weeks LG) ─► RC (CP-5.2) ─► 1.0 (CP-5.3)
```

**Why TV web is on the critical path.** It ships last, it depends on the lightest core build and the slowest chips, and both TV stores review every update with no promised time ([webos.md §3](../engineering/surfaces/webos.md), [tizen.md §3](../engineering/surfaces/tizen.md)). Buffer: we plan CP-5.1 at M17 so there are three months for review rounds before M20.

**Near-critical chains** (one slip away from the critical path):
1. **Apple playback:** [APL-001](../backlog/apple.md)/[APL-132](../backlog/apple.md) → [APL-055](../backlog/apple.md) or [APL-133](../backlog/apple.md) → CP-2.2. A failed spike changes the engine, not the date, because AVPlayer + server remux is ready.
2. **Desktop overlay:** [DSK-001](../backlog/desktop.md) → [DSK-002](../backlog/desktop.md) → [DSK-E03](../backlog/desktop.md) → CP-4.1. A Qt fallback adds ~2–3 months (assumption) and eats most of the M15→M18.5 buffer.
3. **Security:** threat model ([PGM-030](../backlog/program.md#pgm-e04--security-and-launch)) → audit booking (book by M14 so it runs M16–M18) → fixes → CP-5.2.
4. **Demo server and review notes:** [SRV-236](../backlog/server.md) → every store submission. Without it, every store review fails (Apple 2.1, Google TV-G5, Amazon, LG, Samsung).

**Weekly signal for Sean.** At every checkpoint review, the Program lead reports: checkpoints passed, the next checkpoint's exit criteria with red/amber/green, open DR rows past their "decide by", and the current critical-path float in weeks.

---

## 9. Changes to existing plans

| File | Change | Reason |
|---|---|---|
| [plans/00 §4](../plans/00-program-plan.md#4-phases) | Add the checkpoint list (§4) and month windows (§2). Phase numbers and exit tests unchanged. | Turns phases into dated gates. |
| plans/00 §4 Phase 5 | Vega conditional in Phase 3 (§3). | E11. |
| [backlog/00 §1–3](../backlog/00-index.md#phase-0-critical-path-do-these-first) | Add CP-0.1 items (CarPlay entitlement, Engage, Vega lab) to "Foundations that start at the same time". | They are long external waits. |
| [server-targets.md §13](../engineering/surfaces/server-targets.md) | Demo server built in Phase 1, live in Phase 2 (both stated). | Reconciles with engineering/00. |
| [windows.md §13](../engineering/surfaces/windows.md), [server-targets.md §3.1](../engineering/surfaces/server-targets.md) | Server signing from household alpha (CP-1.3), not only "first public beta". | Alpha households download installers. |
