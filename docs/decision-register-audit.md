# Decision register audit

_Status: **Provisional: Claude's first stab on 2026-11-09, at Sean's request; Sean may refine.** The proposals in §4 are the working format for the register (PGM-035, PGM-044). Report written 2026-11-04 by Claude; the register itself wasn't edited._
_Tickets: [PGM-035](../backlog/program.md#pgm-e05--planning-set-v2-2026-10-29-decisions-and-tiers), [PGM-044](../backlog/program.md#pgm-e07--planning-set-v2-2026-10-29-product-tracking). Audited: [product/00 §12](../product/00-product-plan.md#12-decision-register) as of commit `b086501`._

## 1. The answer first

**Neither ticket's acceptance is met.**
All 51 rows exist, and all E1–E16 and D-1…D-3 are present.
But the register has no owner, status or date column.
Those three facts have to be inferred from bold text and from the decision log in §12.0.

- **Owner:** 21 rows name Sean. **30 name nobody.** The header says they're "defaults that stand unless he objects", so nothing shows who is answerable for them.
- **Status:** 7 decided, 1 partly decided (DR-48), and 43 open. Of those, 30 are defaults that "stand", with no date on which they start to stand.
- **Date:** only the 8 rows in §12.0 have one.
- **Links:** all 64 links in the rows resolve, by file and heading. I didn't follow links into `research/teardown/` (rule in [DR-50](../product/00-product-plan.md#125-experience-and-server-journey-questions)), and no row links there directly.
- **A1–A13 are missing.** [checkpoints.csv](../product/checkpoints.csv) and [product/02](../product/02-checklist-map.md) expect them in the log, and PGM-044 cites them.

**What remains.** Sean reads this, accepts or changes the edits in §4, and then someone applies them. PGM-035 is a decision ticket, so the adoption is Sean's. PGM-044's "reviewed at every checkpoint" starts with the first [checkpoint review](checkpoint-review-template.md).

## 2. Every row

- **Owner on record** comes from "**Sean**" in the row. "None" means the row names nobody.
- **Status** is what the row and §12.0 say. "Open; default stands" means no **Sean** mark, under the header's rule.
- **Date on record** is a decision date in §12.0. No row has an opening date.
- **Opened (git)** is the first commit containing the row, as a proposed value. DR-01 to DR-46 arrived together in `3ca25b3`.
- **Link** for E and D rows is the engineering doc PGM-035 asks for. I corrected two of them; see §3. Other rows link to where they were raised.

| DR | E/D | Decision | Owner on record | Status | Date on record | Opened (git) | Link | Gaps |
|---|---|---|---|---|---|---|---|---|
| [DR-01](../product/00-product-plan.md#121-seans-original-five-plans00-3) | — | Business model | Sean | Decided | 2026-11-03 | 2026-10-29 | [Raised by](../plans/00-program-plan.md#open-decisions-for-sean) | Row has no date of its own; §12.0 holds it. Licence itself still with counsel (PGM-010) |
| [DR-02](../product/00-product-plan.md#121-seans-original-five-plans00-3) | — | Funding model | Sean | Decided | 2026-11-03 | 2026-10-29 | [Raised by](../research/competitive/major-players.md#sustainable-model-options-for-us-options-not-a-decision) | What it unlocks is still open (DR-49) |
| [DR-03](../product/00-product-plan.md#121-seans-original-five-plans00-3) | — | Product name and brand | Sean | Open | None | 2026-10-29 | [§12.1](../product/00-product-plan.md#121-seans-original-five-plans00-3) | Two deadlines in one row. [First-pass search](adr/PGM-002-name-search.md) exists; counsel pending |
| [DR-04](../product/00-product-plan.md#121-seans-original-five-plans00-3) | — | Dolby route, TrueHD Atmos on Apple TV | Sean | Open | None | 2026-10-29 | [Raised by](../engineering/00-engineering-plan.md#10-open-questions-for-sean) | Paired with DR-17; counsel pending |
| [DR-05](../product/00-product-plan.md#121-seans-original-five-plans00-3) | — | TMDB/TVDB commercial licence | Sean | Open | None | 2026-10-29 | [§12.1](../product/00-product-plan.md#121-seans-original-five-plans00-3) | — |
| [DR-06](../product/00-product-plan.md#121-seans-original-five-plans00-3) | — | Music mode in v1 | Sean | Open | None | 2026-10-29 | [§12.1](../product/00-product-plan.md#121-seans-original-five-plans00-3) | Recommendation predates DR-47. [Draft](adr/PGM-003-music-v1.md) proposes a smaller set |
| [DR-07](../product/00-product-plan.md#122-decompile-decisions-d-1d-3) | D-1 | Linux renderer | Sean | Open | None | 2026-10-29 | [engineering/00 §6.3](../engineering/00-engineering-plan.md#63-decisions-raised-by-the-decompile-d-1-d-2-d-3) | Sources in engineering/00 cite a raw teardown summary, which coding sessions may not open (DR-50) |
| [DR-08](../product/00-product-plan.md#122-decompile-decisions-d-1d-3) | D-2 | Windows renderer spike scope | None | Open; default stands | None | 2026-10-29 | [engineering/00 §6.3](../engineering/00-engineering-plan.md#63-decisions-raised-by-the-decompile-d-1-d-2-d-3) | Same teardown citation. No named owner |
| [DR-09](../product/00-product-plan.md#122-decompile-decisions-d-1d-3) | D-3 | Apple mpv fallback | None | Open; default stands | None | 2026-10-29 | [engineering/00 §6.3](../engineering/00-engineering-plan.md#63-decisions-raised-by-the-decompile-d-1-d-2-d-3) | Same teardown citation. No named owner |
| [DR-10](../product/00-product-plan.md#123-engineering-decisions-e1e16) | E1 | Headless app core | None | Open; default stands | None | 2026-10-29 | [core/01](../engineering/core/01-app-core.md) | No named owner. Spike CORE-095 not run |
| [DR-11](../product/00-product-plan.md#123-engineering-decisions-e1e16) | E2 | One interface, generated bindings | None | Open; default stands | None | 2026-10-29 | [core/01 §5](../engineering/core/01-app-core.md#5-the-boundary-one-definition-three-transports) | No named owner. [CORE-005 draft](adr/CORE-005-bindings.md) relates; "one annotation" is unproven |
| [DR-12](../product/00-product-plan.md#123-engineering-decisions-e1e16) | E3 | Whole core as WASM on JS hosts | None | Open; default stands | None | 2026-10-29 | [core/01 §5.2](../engineering/core/01-app-core.md#52-transport-options-compared) | No named owner. Gated by CORE-097, which needs TVs not bought. engineering/00 §6.2 cites core/01 §5.3; the content is in §5.2 |
| [DR-13](../product/00-product-plan.md#123-engineering-decisions-e1e16) | E4 | Capability model with provenance | None | Open; default stands | None | 2026-10-29 | [core/02 §2](../engineering/core/02-playback-core.md#2-client-capability-model) | No named owner |
| [DR-14](../product/00-product-plan.md#123-engineering-decisions-e1e16) | E5 | Remux before transcode | None | Open; default stands | None | 2026-10-29 | [core/02 §3](../engineering/core/02-playback-core.md#3-server-decision-engine) | No named owner |
| [DR-15](../product/00-product-plan.md#123-engineering-decisions-e1e16) | E6 | Per-file engine choice | None | Open; default stands | None | 2026-10-29 | [core/02 §5](../engineering/core/02-playback-core.md#5-per-file-engine-choice) | No named owner |
| [DR-16](../product/00-product-plan.md#123-engineering-decisions-e1e16) | E7 | Dolby Vision policy | None | Open; default stands | None | 2026-10-29 | [core/02 §6](../engineering/core/02-playback-core.md#6-dolby-vision-policy) | No named owner. Proof spike SRV-003 needs real samples (DR-51) |
| [DR-17](../product/00-product-plan.md#123-engineering-decisions-e1e16) | E8 | Atmos on Apple | None | Open; default stands | None | 2026-10-29 | [core/02 §7](../engineering/core/02-playback-core.md#7-audio-routes-including-atmos-and-mat-on-apple) | Row says "see DR-04". Duplicate decision; should merge or say which closes first |
| [DR-18](../product/00-product-plan.md#123-engineering-decisions-e1e16) | E9 | TLS by default on LAN | Sean | Open | None | 2026-10-29 | [core/04 §4](../engineering/core/04-identity-pairing-networking.md#4-connections-and-tls-e9) | Tension with A4 asked in §10 Q2, still open |
| [DR-19](../product/00-product-plan.md#123-engineering-decisions-e1e16) | E10 | OS floors | None | Open; default stands | None | 2026-10-29 | [engineering/00 §5](../engineering/00-engineering-plan.md#5-surfaces-tiers-and-ui-tech-families) | Bundles four platforms. **tvOS 26 keeps Apple TV HD** ([APL-007 draft](adr/APL-007-minimum-os.md)); AND-008 text says API 26 ([draft](adr/AND-008-minimum-sdk.md)). Windows split out to DR-44 |
| [DR-20](../product/00-product-plan.md#123-engineering-decisions-e1e16) | E11 | Vega design | Sean | Open; timing closed by DR-27 | None | 2026-10-29 | [vega-os.md](../engineering/surfaces/vega-os.md) | Timing half closed by DR-27, design half open; row doesn't say so |
| [DR-21](../product/00-product-plan.md#123-engineering-decisions-e1e16) | E12 | tvOS DB is a rebuildable cache | None | Open; default stands | None | 2026-10-29 | [core/03 §2.2](../engineering/core/03-data-sync-offline.md#22-data-classes-and-where-each-must-survive) | No named owner. engineering/00 §6.2 cites core/03 §3; the content is in §2.2 |
| [DR-22](../product/00-product-plan.md#123-engineering-decisions-e1e16) | E13 | One public demo server | None | Open; default stands | None | 2026-10-29 | [core/06 §7](../engineering/core/06-conformance-and-quality.md#7-store-review-readiness) | No named owner. Timing reconciled in P7 |
| [DR-23](../product/00-product-plan.md#123-engineering-decisions-e1e16) | E14 | Core ABI versioning | None | Open; default stands | None | 2026-10-29 | [core/01 §8](../engineering/core/01-app-core.md#8-error-model-and-abi-versioning) | No named owner |
| [DR-24](../product/00-product-plan.md#123-engineering-decisions-e1e16) | E15 | One session timeline schema | None | Open; default stands | None | 2026-10-29 | [core/02 §9](../engineering/core/02-playback-core.md#9-diagnostics-why-did-that-buffer-j12-e15) | No named owner |
| [DR-25](../product/00-product-plan.md#123-engineering-decisions-e1e16) | E16 | TelemetrySink local-only | None | Open; default stands | None | 2026-10-29 | [core/05 §3.15](../engineering/core/05-surface-adapter-contract.md#315-telemetrysink-e16) | No named owner |
| [DR-26](../product/00-product-plan.md#124-tier-phase-and-surface-questions) | — | Surface tiers | Sean | Decided | 2026-11-03 | 2026-10-29 | [Raised by](../engineering/00-engineering-plan.md#10-open-questions-for-sean) | Row and §12.0 name different reviews (CP-5.4 Vega, CP-0.3 tiers) |
| [DR-27](../product/00-product-plan.md#124-tier-phase-and-surface-questions) | — | Vega phase | Sean | Decided | 2026-11-03 | 2026-10-29 | [Raised by](../engineering/surfaces/vega-os.md) | Depends on TVW-108, which is not run |
| [DR-28](../product/00-product-plan.md#124-tier-phase-and-surface-questions) | — | Google Engage application | Sean | Open | None | 2026-10-29 | [Raised by](../engineering/00-engineering-plan.md#10-open-questions-for-sean) | Recommendation "apply now" needs the Play account (AND-006), which needs an entity. AND-133 Phase 1 in backlog, Phase 0 in android-tv.md |
| [DR-29](../product/00-product-plan.md#124-tier-phase-and-surface-questions) | — | CarPlay entitlement timing | None | Open; default stands | None | 2026-10-29 | [Raised by](../engineering/surfaces/car-audio.md) | No named owner. Recommends Phase 0, yet the row needs the Apple account. Moot if music is reduced ([draft](adr/PGM-003-music-v1.md)) |
| [DR-30](../product/00-product-plan.md#124-tier-phase-and-surface-questions) | — | Samsung if Partner Seller refused | Sean | Open | None | 2026-10-29 | [Raised by](../engineering/surfaces/tizen.md) | — |
| [DR-31](../product/00-product-plan.md#124-tier-phase-and-surface-questions) | — | LG early beta | None | Open; default stands | None | 2026-10-29 | [Raised by](../engineering/surfaces/webos.md) | No named owner |
| [DR-32](../product/00-product-plan.md#124-tier-phase-and-surface-questions) | — | Windows code-signing method | None | Open; default stands | None | 2026-10-29 | [Raised by](../engineering/surfaces/windows.md) | No named owner. Depends on entity (DR-03) |
| [DR-33](../product/00-product-plan.md#124-tier-phase-and-surface-questions) | — | Samsung on-screen Return/Exit | Sean | Open | None | 2026-10-29 | [Raised by](../experience/00-experience-plan.md#open-questions-for-sean) | — |
| [DR-34](../product/00-product-plan.md#125-experience-and-server-journey-questions) | — | Public Home-speed promise | None | Open; default stands | None | 2026-10-29 | [Raised by](../experience/00-experience-plan.md#open-questions-for-sean) | No named owner |
| [DR-35](../product/00-product-plan.md#125-experience-and-server-journey-questions) | — | "Who's watching" default | None | Open; default stands | None | 2026-10-29 | [§12.5](../product/00-product-plan.md#125-experience-and-server-journey-questions) | No named owner |
| [DR-36](../product/00-product-plan.md#125-experience-and-server-journey-questions) | — | Who approves a TV pairing | None | Open; default stands | None | 2026-10-29 | [Raised by](../experience/04-journeys-by-surface.md#8-open-questions-for-sean) | No named owner |
| [DR-37](../product/00-product-plan.md#125-experience-and-server-journey-questions) | — | Download rules scope | None | Open; default stands | None | 2026-10-29 | [§12.5](../product/00-product-plan.md#125-experience-and-server-journey-questions) | No named owner |
| [DR-38](../product/00-product-plan.md#125-experience-and-server-journey-questions) | — | Web-TV pairing bar | None | Open; default stands | None | 2026-10-29 | [§12.5](../product/00-product-plan.md#125-experience-and-server-journey-questions) | No named owner |
| [DR-39](../product/00-product-plan.md#125-experience-and-server-journey-questions) | — | Phone switches TV to child profile | None | Open; default stands | None | 2026-10-29 | [§12.5](../product/00-product-plan.md#125-experience-and-server-journey-questions) | No named owner. Recommendation marked assumption |
| [DR-40](../product/00-product-plan.md#125-experience-and-server-journey-questions) | — | Guest defaults | None | Open; default stands | None | 2026-10-29 | [Raised by](../experience/05-roles-and-server-journeys.md#6-open-questions-for-sean) | No named owner |
| [DR-41](../product/00-product-plan.md#125-experience-and-server-journey-questions) | — | Synology before Phase 5 | None | Open; default stands | None | 2026-10-29 | [§12.5](../product/00-product-plan.md#125-experience-and-server-journey-questions) | No named owner |
| [DR-42](../product/00-product-plan.md#125-experience-and-server-journey-questions) | — | QNAP router port | None | Open; default stands | None | 2026-10-29 | [§12.5](../product/00-product-plan.md#125-experience-and-server-journey-questions) | No named owner |
| [DR-43](../product/00-product-plan.md#125-experience-and-server-journey-questions) | — | Raspberry Pi tier | None | Open; default stands | None | 2026-10-29 | [§12.5](../product/00-product-plan.md#125-experience-and-server-journey-questions) | No named owner |
| [DR-44](../product/00-product-plan.md#124-tier-phase-and-surface-questions) | — | Windows 10 for desktop app | None | Open; default stands | None | 2026-10-29 | [§12.4](../product/00-product-plan.md#124-tier-phase-and-surface-questions) | No named owner. Decides by CP-3.3 but affects Windows work now |
| [DR-45](../product/00-product-plan.md#124-tier-phase-and-surface-questions) | — | Phase 0 start date | Sean | Decided | 2026-11-03 | 2026-10-29 | [§12.4](../product/00-product-plan.md#124-tier-phase-and-surface-questions) | §12.0 says roadmap months show order only until CP-0.3; "decide by" months elsewhere have no calendar date |
| [DR-46](../product/00-product-plan.md#125-experience-and-server-journey-questions) | — | Retention measurement | Sean | Open | None | 2026-10-29 | [§12.5](../product/00-product-plan.md#125-experience-and-server-journey-questions) | — |
| [DR-47](../product/00-product-plan.md#125-experience-and-server-journey-questions) | — | Staffing and money | Sean | Decided | 2026-11-03 | 2026-11-03 | [§12.5](../product/00-product-plan.md#125-experience-and-server-journey-questions) | Row text still holds the pre-decision options and dollar check |
| [DR-48](../product/00-product-plan.md#125-experience-and-server-journey-questions) | — | Device lab purchase | Sean | Partly decided | 2026-11-04 (partial) | 2026-11-03 | [Raised by](../product/03-device-lab-pricing.md) | Which devices stays open with no new deadline. CP-0.1 can't fully close |
| [DR-49](../product/00-product-plan.md#125-experience-and-server-journey-questions) | — | What the licence unlocks | Sean | Open | None | 2026-11-03 | [§12.5](../product/00-product-plan.md#125-experience-and-server-journey-questions) | Not in roadmap CP-0.2 exit, though §12.6 lists it. [Draft](adr/PGM-050-licence-unlocks.md); counsel pending |
| [DR-50](../product/00-product-plan.md#125-experience-and-server-journey-questions) | — | Clean-room separation | Sean | Open | None | 2026-11-03 | [§12.5](../product/00-product-plan.md#125-experience-and-server-journey-questions) | **Missing from §12.6.** Due "before the first line of product code", so no checkpoint carries it. [Draft note](clean-room-note.md); counsel pending |
| [DR-51](../product/00-product-plan.md#125-experience-and-server-journey-questions) | — | Dolby Vision test tools | Sean | Decided | 2026-11-04 | 2026-11-04 | [§12.5](../product/00-product-plan.md#125-experience-and-server-journey-questions) | **Missing from §12.6**, though decided. SRV-005 still open |

## 3. Gaps across the register

| # | Gap | Evidence | Size |
|---|---|---|---|
| 1 | No owner, status or date columns | Tables in §12.1–§12.5 | Fails PGM-035 and PGM-044 |
| 2 | Owner roles are "hats" with no wearer named | [Roadmap §1](../product/01-roadmap.md#1-the-answer-first), [checkpoints.csv](../product/checkpoints.csv) still says "Program lead" and so on | A decision needs a person |
| 3 | A1–A13 aren't in the register | Header of §12; [checkpoints.csv](../product/checkpoints.csv) CP-0.1 line 4; [PGM-044](../backlog/program.md#pgm-e07--planning-set-v2-2026-10-29-product-tracking) links A1–A13 | Fails CP-0.1 as written |
| 4 | DR-50 and DR-51 aren't in §12.6 | [§12.6](../product/00-product-plan.md#126-decisions-by-deadline) | DR-50 has no gate, although it blocks product code |
| 5 | DR-49 isn't in the CP-0.2 exit | [Roadmap CP-0.2](../product/01-roadmap.md#cp-02--scope-decisions) lists DR-01, 02, 05, 06, 19 and 26. §12.6 adds DR-49 | Could slip past the gate |
| 6 | "Default stands" has no date | Header of §12 | Silent adoption; no record that Sean saw it |
| 7 | Two wrong section references in engineering/00 §6.2 | E3 cites core/01 §5.3, content is in [§5.2](../engineering/core/01-app-core.md#52-transport-options-compared). E12 cites core/03 §3, content is in [§2.2](../engineering/core/03-data-sync-offline.md#22-data-classes-and-where-each-must-survive) | Small |
| 8 | D-1…D-3 rest on the decompile summary | [engineering/00 §6.3](../engineering/00-engineering-plan.md#63-decisions-raised-by-the-decompile-d-1-d-2-d-3) links `research/teardown/decompile/00-summary.md`. A coding session may not follow it | Counsel question in the [clean-room note](clean-room-note.md#8-questions-for-counsel) |
| 9 | Decide-by months have no calendar meaning until CP-0.3 | [DR-45](../product/00-product-plan.md#120-decision-log), [roadmap §1](../product/01-roadmap.md#1-the-answer-first). Read literally from M0: CP-0.1 ≈ 18 Nov 2026, CP-0.2 ≈ 18 Dec 2026, CP-0.3 ≈ 3 Jan 2027. **My arithmetic, not a commitment** | Urgency hard to judge |
| 10 | Counsel is named everywhere with no budget | DR-01, DR-04, DR-49, DR-50; [PGM-010, PGM-011](../backlog/program.md#pgm-e02--legal-and-licensing), [PGM-038](../backlog/program.md#pgm-e05--planning-set-v2-2026-10-29-decisions-and-tiers) | Several decisions can't close |
| 11 | Numbers out of order | DR-44 and DR-45 sit in §12.4, before DR-34. Harmless, but it makes scanning harder | Small |
| 12 | §12.1 header says "Sean's original five" with six rows | [§12.1](../product/00-product-plan.md#121-seans-original-five-plans00-3) | Small |

## 4. Proposed edits (none applied)

### 4.1 Register format

Add these columns to §12.1–§12.5: `Owner`, `Status`, `Opened`, `Closed`.

| Field | Proposed values |
|---|---|
| Owner | **Sean** on every row, since he's the only person who can decide (DR-47). Add `Prepared by: Claude` where Claude drafts it |
| Status | `Open`, `Default standing`, `Decided`, `Partly decided`, `Awaiting counsel` |
| Opened | From the table in §2 |
| Closed | From §12.0 |

**Ask of Sean:** either accept the 30 "default stands" rows in one go (CP-0.3 is natural for most), or say which ones to reopen.

### 4.2 Row changes

| Row or place | Change |
|---|---|
| Header of §12 | Replace "Status of every row: open unless marked" with the new column |
| New §12.x | Add A1–A13, carried from [engineering/00 §6.1](../engineering/00-engineering-plan.md#61-carried-decisions-a1a13), or change CP-0.1's text so they're not required |
| §12.6 | Add DR-50 at CP-0.1, as it blocks product code. Add DR-51 as decided |
| Roadmap CP-0.2 exit | Add DR-49 |
| DR-17 | Merge into DR-04, or state that DR-04 closes it |
| DR-19 | Split per platform, so the Apple and Android calls can close apart. Add the Apple TV HD finding ([APL-007 draft](adr/APL-007-minimum-os.md)) |
| DR-20 | State that timing closed in DR-27 and design stays open |
| DR-28, DR-29 | Replace "Phase 0" with "when the account exists". The account needs a legal entity, so neither can happen in Phase 0 |
| DR-47 | Trim options and dollar check once adopted, or move them to a note |
| DR-48 | Add when it reopens, for example "on funds, or at CP-0.3 for spike devices" |
| [engineering/00 §6.2](../engineering/00-engineering-plan.md#62-new-engineering-decisions-e1e16) | Fix E3 and E12 references |
| [PGM-035](../backlog/program.md#pgm-e05--planning-set-v2-2026-10-29-decisions-and-tiers) | "Each decision has an owner, status and link" stays; add a link to this audit |
| §12.1 title | "Sean's original five" becomes "original six", or drop the number |

### 4.3 Tickets

| Proposed ticket | Why |
|---|---|
| Budget and engage counsel, with one list of questions | Gap 10. Questions are already in [PGM-050 draft §5](adr/PGM-050-licence-unlocks.md#5-questions-for-counsel), [clean-room note §8](clean-room-note.md#8-questions-for-counsel) and [PGM-002 draft §5](adr/PGM-002-name-search.md#5-next-steps) |
| Sean's pass over the default-stands rows | Gap 6 |

## 5. How this was checked

A script read every row in §12.1–§12.5, resolved each link's file and heading, and compared rows to §12.6.
The script lives outside the repo, and only ran locally.
Owner and status readings are mine, so a person should check a sample.
