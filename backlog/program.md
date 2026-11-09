# Program backlog (`PGM`)

_Program-wide decisions, legal, lab and launch work that no single app owns. Format: [program plan §8](../plans/00-program-plan.md)._

### PGM-E01 — Decisions that shape scope
Goal: settle the five open decisions in program plan §3 before Phase 1 starts.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| PGM-001 | Decide business model: open source, open core, or proprietary | decision | P0 | 0 | M | — | D9, A8 | A written decision with reasons, signed off by Sean; licence of our own code named. Provisional 2026-11-09 (Claude's first stab, Sean to refine): Open core is Sean's decision (DR-01); the working licence pick for our own open code is Apache-2.0 for the shared core and protocol and AGPL-3.0 for the server, until counsel picks. |
| PGM-002 | Decide product name and trademark search | decision | P0 | 0 | M | PGM-001 | DS-005 | Name chosen; trademark and app-store name searches show no blocking conflict. Update 2026-11-09: Sean agreed to send Lanthorn, Parlour and Hearth to a trademark search; the name is still his choice. |
| PGM-003 | Decide whether music mode ships in v1 | decision | P0 | 0 | S | — | J8, D16 | Decision recorded; app backlogs re-prioritized to match. Met on 2026-11-09: Sean said yes; music ships in v1 as a trimmed mode (web, iPhone, Android phone first; car apps in 1.1; standalone app after 1.0). App backlogs still to re-prioritize. |
| PGM-004 | Write the "free forever" charter | docs | P0 | 0 | S | PGM-001 | D9, A13 | Public-ready charter lists what stays free, including remote access to your own media. Update 2026-11-09: Sean accepted the charter's five recommendations. Left: lawyer's read, and publish only once CLD-070's tests exist. |
| PGM-005 | Decide funding model from the six options | decision | P0 | 0 | M | PGM-001 | D9 | One model chosen; CLD-003 and AND-013 updated to match. Provisional 2026-11-09 (Claude's first stab, Sean to refine): Working assumption only: the funding model is decided (DR-02); plan on one yearly household licence sold on our own website, never in a store app, and sell nothing before counsel and the TMDB agreement. |

### PGM-E02 — Legal and licensing
Goal: get counsel's view on every licensing risk before any public build.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| PGM-010 | Counsel review of LGPL shipping in app stores | decision | P0 | 0 | M | PGM-001 | A8 | Written guidance on dynamic linking and relink obligations per store. |
| PGM-011 | Counsel review of codec patent exposure (HEVC, AV1 pool) | decision | P0 | 1 | M | PGM-010 | A8 | Written guidance on software decode and server encode exposure. |
| PGM-012 | Open Dolby and DTS licensing conversations | decision | P1 | 1 | L | PGM-001 | APL-011, D3 | Terms and cost known for MAT output and for using the "Dolby Vision"/"Atmos" names. |
| PGM-013 | Clean-room rule and onboarding note for engineers | docs | P0 | 0 | S | — | — | Every engineer acknowledges the rule in docs/00-scope-and-method.md before writing product code. Provisional 2026-11-09 (Claude's first stab, Sean to refine): Adopt `docs/clean-room-note.md` as written; every coding lane's brief carries the rule, which counts as each session's acknowledgement, and Sean acknowledges it once for himself. |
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

### PGM-E05 — Planning set v2 (2026-10-29): decisions and tiers
Goal: record the engineering and experience decisions and settle the open tier, legal and partner calls they raise.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| PGM-035 | Adopt engineering set: record E1–E16 and D-1..D-3 in the decision log | decision | P0 | 0 | S | — | A2, A4, engineering/00-engineering-plan.md | Each decision has an owner, status and link to its engineering doc. Provisional 2026-11-09 (Claude's first stab, Sean to refine): Record E1 to E16 and D-1 to D-3 with the calls in `product/05-decision-recommendations.md`, Sean as owner and Claude as preparer, using the columns proposed in `docs/decision-register-audit.md` §4.1. |
| PGM-036 | Adopt the surface tiers and parity levels in the program plan | decision | P0 | 0 | S | — | D5, experience/00-experience-plan.md | Tier table agreed by Sean and referenced from plans/00. Provisional 2026-11-09 (Claude's first stab, Sean to refine): Keep the tier table in product/00 §6.3 as confirmed (DR-26), and review it at CP-0.3 for a team of two. |
| PGM-037 | Decide Vega OS tier and phase (Tier 1? Phase 3 vs 5) after TVW-002 | decision | P0 | 0 | S | TVW-002 | D5, engineering/00-engineering-plan.md, experience/00-experience-plan.md | Decision recorded with spike data and Fire TV reach estimate: Vega's tier and its phase (3 or 5). |
| PGM-038 | Counsel read on the TrueHD → APAC → MAT re-render route for Atmos (option C) | decision | P1 | 0 | S | PGM-012 | D3, A8, engineering/00-engineering-plan.md, engineering/surfaces/tvos.md | Written counsel opinion on Dolby/DTS licensing exposure; APL-011 updated with option C status. |
| PGM-039 | Tier 3 trigger review each phase (usage, support asks, partner replies) | docs | P2 | 3 | S | SRV-182 | engineering/surfaces/tier-3-platforms.md | Each phase review lists every trigger with its current value and a promote/hold call. |

### PGM-E06 — Planning set v2 (2026-10-29): lab, parity and walk tests
Goal: prove each surface matches the parity matrix and golden path on real devices before its beta.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| PGM-040 | Expand device lab per core/06 §4 | infra | P0 | 0 | M | PGM-020 | D1–D3, engineering/core/06-conformance-and-quality.md | Every listed device is on hand and enrolled in nightly runs by end of the phase it is first needed. |
| PGM-041 | Parity matrix sign-off per Tier 1 surface before its beta | test | P0 | 2 | M | PGM-022 | D1–D8, engineering/00-engineering-plan.md | Every Tier 1 surface's matrix column is verified in the lab; deviations match the written reasons. |
| PGM-042 | Golden-path walk test per TV surface each release | test | P0 | 2 | M | DS-156 | D5, experience/01-golden-path-tv.md | Scripted GP-1 … GP-10 run on each lab TV with timings recorded against this page. |
| PGM-043 | Moderated setup tests per install target | test | P0 | 1 | M | PGM-032 | J1, experience/05-roles-and-server-journeys.md | Each packaged target meets its §S13 budget with 5 P2 participants. |

### PGM-E07 — Planning set v2 (2026-10-29): product tracking
Goal: run the decision register, checkpoint reviews, metrics and store readiness from product/.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| PGM-044 | Run the decision register in product/00 §12 as a live log | docs | P0 | 0 | S | PGM-035 | product/00-product-plan.md §12 | Every DR row has an owner, status and date; reviewed at every checkpoint. Provisional 2026-11-09 (Claude's first stab, Sean to refine): Add Owner, Status, Opened and Closed columns to the register as `docs/decision-register-audit.md` §4.1 proposes; Claude updates the register in every decision PR, and each checkpoint review checks it. |
| PGM-045 | Checkpoint review ritual: one review per CP with signed exit criteria | docs | P0 | 0 | S | — | product/01-roadmap.md | Each CP in product/01 has a dated review note with pass/fail per exit criterion. Provisional 2026-11-09 (Claude's first stab, Sean to refine): Use `docs/checkpoint-review-template.md` as written: four verdicts, Sean alone signs, and a not-run check never counts as a pass. |
| PGM-046 | Product metrics plan that respects A12 (lab, store consoles, beta cohorts) | decision | P0 | 3 | S | PGM-014 | product/00-product-plan.md §8, D17 | DR-46 decided; metric sources in product/00 §8 confirmed or replaced. |
| PGM-047 | Store-readiness tracker per store from product/02 §(d) | infra | P1 | 2 | S | SRV-236 | product/02-checklist-map.md | Every store has a live checklist; first external beta submission uses it. |
| PGM-048 | Decide who does the work and how the build is paid for | decision | P0 | 0 | M | PGM-005 | product/00-product-plan.md DR-47 | Team recorded as Sean and Claude (2026-11-03); roadmap windows re-based at CP-0.3 from how long the spikes took; tier table reviewed for this team. Provisional 2026-11-09 (Claude's first stab, Sean to refine): Working assumption only: spend nothing until funds exist; Sean approves each cost (accounts, devices, counsel) one at a time; the roadmap is re-dated at CP-0.3 from how long the spikes took. |
| PGM-049 | Decide the device lab purchase from a priced list | decision | P0 | 0 | S | — | product/00-product-plan.md DR-48, product/03-device-lab-pricing.md | Priced list approved or trimmed by Sean before any device is ordered. |
| PGM-050 | Define what the supporter licence unlocks under store rules | decision | P0 | 0 | S | PGM-001, PGM-005 | product/00-product-plan.md DR-49 | Written list of paid features, each checked against Apple 3.1.1 and 3.1.3(b) and Play rules; counsel confirms. Provisional 2026-11-09 (Claude's first stab, Sean to refine): Working assumption only: the licence unlocks only things used outside store apps (metadata power tools, encrypted backup, early server builds, extra admin reports, a web thank-you badge); apps unlock nothing, and the relay isn't sold before counsel answers. |
| PGM-051 | Run the colour device checklist | test | P0 | 2 | S | PGM-049 | spikes/colour-scenarios/RESULT.md | D1 to D12 recorded for each lab device. |
| PGM-052 | Find a non-identity profile 5 sample | test | P1 | 1 | S | PGM-021 | spikes/colour-scenarios/RESULT.md | One lawful sample with real reshaping curves, or a stated alternative. |
