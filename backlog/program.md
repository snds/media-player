# Program backlog (`PGM`)

_Program-wide decisions, legal, lab and launch work that no single app owns. Format: [program plan §8](../plans/00-program-plan.md)._

### PGM-E01 — Decisions that shape scope
Goal: settle the five open decisions in program plan §3 before Phase 1 starts.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| PGM-001 | Decide business model: open source, open core, or proprietary | decision | P0 | 0 | M | — | D9, A8 | A written decision with reasons, signed off by Sean; licence of our own code named. |
| PGM-002 | Decide product name and trademark search | decision | P0 | 0 | M | PGM-001 | DS-005 | Name chosen; trademark and app-store name searches show no blocking conflict. |
| PGM-003 | Decide whether music mode ships in v1 | decision | P0 | 0 | S | — | J8, D16 | Decision recorded; app backlogs re-prioritized to match. |
| PGM-004 | Write the "free forever" charter | docs | P0 | 0 | S | PGM-001 | D9, A13 | Public-ready charter lists what stays free, including remote access to your own media. |
| PGM-005 | Decide funding model from the six options | decision | P0 | 0 | M | PGM-001 | D9 | One model chosen; CLD-003 and AND-013 updated to match. |

### PGM-E02 — Legal and licensing
Goal: get counsel's view on every licensing risk before any public build.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| PGM-010 | Counsel review of LGPL shipping in app stores | decision | P0 | 0 | M | PGM-001 | A8 | Written guidance on dynamic linking and relink obligations per store. |
| PGM-011 | Counsel review of codec patent exposure (HEVC, AV1 pool) | decision | P0 | 1 | M | PGM-010 | A8 | Written guidance on software decode and server encode exposure. |
| PGM-012 | Open Dolby and DTS licensing conversations | decision | P1 | 1 | L | PGM-001 | APL-011, D3 | Terms and cost known for MAT output and for using the "Dolby Vision"/"Atmos" names. |
| PGM-013 | Clean-room rule and onboarding note for engineers | docs | P0 | 0 | S | — | — | Every engineer acknowledges the rule in docs/00-scope-and-method.md before writing product code. |
| PGM-014 | Privacy policy and data-handling statement | docs | P0 | 5 | M | PGM-001 | D17 | Policy matches the opt-in telemetry design and is reviewed by counsel. |
| PGM-015 | Content policy for plugins and add-ons | docs | P1 | 5 | S | PGM-001 | SRV-130 | Policy bans piracy-oriented plugins and defines takedown process. |

### PGM-E03 — Device lab and reference media
Goal: one shared lab and test library that every team uses.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| PGM-020 | Buy and set up the device lab | infra | P0 | 0 | M | — | — | Every device in program plan §7 is on a shelf, updated and inventoried. |
| PGM-021 | Build the legal reference media library | test | P0 | 0 | L | — | D1, D2, D3, D7 | Library covers each codec, HDR format, DV profile 5/7/8, audio format and subtitle type, with a manifest. |
| PGM-022 | Publish the cross-platform playback test matrix | test | P0 | 1 | M | PGM-020, PGM-021 | J5 | Matrix of file × device × expected result, runnable by QA each release. |

### PGM-E04 — Security and launch
Goal: ship 1.0 safely.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| PGM-030 | Whole-system threat model | docs | P0 | 1 | M | — | A6, A7 | Threat model covers server, remote access, invites, cloud and plugins; reviewed by the leads. |
| PGM-031 | Third-party security audit before 1.0 | test | P0 | 5 | L | PGM-030 | — | Audit report received; all high findings fixed. |
| PGM-032 | Moderated usability tests each phase | test | P0 | 1 | M | — | J1, J3, J4, J6 | At least 5 participants per phase; findings filed as tickets. |
| PGM-033 | Public beta programme | infra | P1 | 3 | M | — | — | Beta channels live on every shipped platform with a feedback path. |
| PGM-034 | v1.0 launch plan | docs | P0 | 5 | M | PGM-004, PGM-014 | — | Launch checklist covers stores, docs site, support, migration guides and the charter. |
