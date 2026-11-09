# Checkpoint review template

_Status: **Provisional: Claude's first stab on 2026-11-09, at Sean's request; Sean may refine.** Template, written 2026-11-04 by Claude. Ticket: [PGM-045](../backlog/program.md#pgm-e07--planning-set-v2-2026-10-29-product-tracking)._

## How to use it

Each checkpoint gets one review note, using the template below.
Claude prepares the note and the evidence.
**Sean alone signs.** Claude can't pass a checkpoint, and a Claude-written "pass" means nothing until Sean signs.
Save each note as `docs/checkpoints/CP-x.y-review.md` (proposed path; no such file exists yet).

**Four verdicts, and nothing else:**

| Verdict | Means |
|---|---|
| **Pass** | The criterion was met, and the evidence link shows it |
| **Fail** | Tried, and not met |
| **Not run** | Couldn't be tried, for example no device. **Never counts as a pass** ([roadmap CP-0.3](../product/01-roadmap.md#cp-03--spike-gate)) |
| **Waived** | Sean accepts going ahead without it. Needs a reason and a follow-up ticket |

A simulator or emulator result is recorded as such. For example, [CORE-002](../spikes/core-bindings/RESULT.md) is "pass on simulators and emulators", not "pass".

**What remains before PGM-045 is met.** The ticket needs a dated review note for each checkpoint. There are none yet, as this is only the template. [CP-0.1](../product/01-roadmap.md#cp-01--start-up) is the first one due.

---

## Template

Copy from here.

```markdown
# CP-x.y review: <checkpoint name>

_Review date: YYYY-MM-DD. Window in roadmap: Mx–My. Prepared by: Claude. Signed by: (Sean, pending)._

## Result

**<Passed / Passed with waivers / Failed / Not ready>.** One sentence on why.

## Entry criteria

| Criterion (from product/01) | Verdict | Evidence |
|---|---|---|
| | | |

## Exit criteria

| Criterion (from product/01) | Verdict | Evidence | Notes |
|---|---|---|---|
| | | | |

## Tests and spikes

| Test or ticket | Verdict | Where it ran (real device, simulator, emulator) | Evidence |
|---|---|---|---|
| | | | |

## Item checklist

Rows from product/checkpoints.csv for this checkpoint.

| Item | Ticket | Surface | Status |
|---|---|---|---|
| | | | |

Totals: _ done, _ not done, _ not applicable.

## Decision register (PGM-044)

- Decisions due at this checkpoint (product/00 §12.6):

| DR | Decision | Status | Date | Owner | Next action |
|---|---|---|---|---|---|
| | | | | | |

- New decisions opened since the last review:
- Rows whose owner, status or date is missing:

## Risks

Risks with this checkpoint in "Watched at" (product/00 §10):

| Risk | Likelihood now | Impact now | Change since last review | Action |
|---|---|---|---|---|
| | | | | |

K-10 (scope against team) is reviewed every time. Does a cut list step (product/01 §6) need to run now?

## External dates

Dates from product/01 §5 falling before the next checkpoint:

| Date | What | Are we ready? |
|---|---|---|
| | | |

## Failures and waivers

| Item | Plan change or follow-up | Ticket | Approved by Sean? |
|---|---|---|---|
| | | | |

## Review gaps

Anything a role was meant to review (a "lead", for example), and who really did. Claude can't review its own work.

## What's next

- Next checkpoint and its window:
- Is the roadmap still in order? (DR-45 and DR-47):

## Signature

| Who | Decision | Date |
|---|---|---|
| Sean Sands | | |
```

---

## Checkpoints to review

22 checkpoints, from [product/01 §4](../product/01-roadmap.md#4-checkpoints).

| Checkpoint | Name | Owner in roadmap | Extra to check |
|---|---|---|---|
| [CP-0.1](../product/01-roadmap.md#cp-01--start-up) | Start-up | Program lead | Decision log; [clean-room note](clean-room-note.md); DR-48 |
| [CP-0.2](../product/01-roadmap.md#cp-02--scope-decisions) | Scope decisions | Sean | All of §12.6 for CP-0.2, **including DR-49** |
| [CP-0.3](../product/01-roadmap.md#cp-03--spike-gate) | Spike gate | Core lead + QA lead | Every gate row; re-base month windows (DR-45); tier review for two people (DR-47) |
| [CP-1.1](../product/01-roadmap.md#cp-11--walking-skeleton) | Walking skeleton | Core lead | |
| [CP-1.2](../product/01-roadmap.md#cp-12--internal-web-alpha) | Internal web alpha | Web lead | |
| [CP-1.3](../product/01-roadmap.md#cp-13--household-alpha-phase-1-exit) | Household alpha | Program lead | DR-03 final |
| [CP-2.1](../product/01-roadmap.md#cp-21--tv-internal-builds) | TV internal builds | Apple lead + Android lead | |
| [CP-2.2](../product/01-roadmap.md#cp-22--tv-playback-gate) | TV playback gate | QA lead | tvOS floor ([APL-007 draft](adr/APL-007-minimum-os.md)) |
| [CP-2.3](../product/01-roadmap.md#cp-23--tv-beta-phase-2-exit) | TV beta | Program lead | |
| [CP-3.1](../product/01-roadmap.md#cp-31--mobile-internal-builds) | Mobile internal builds | Apple lead + Android lead | |
| [CP-3.2](../product/01-roadmap.md#cp-32--offline-and-casting-gate) | Offline and casting gate | QA lead | |
| [CP-3.3](../product/01-roadmap.md#cp-33--mobile-public-beta-phase-3-exit) | Mobile public beta | Program lead | |
| [CP-3.4](../product/01-roadmap.md#cp-34--vega-beta-conditional) | Vega beta (conditional) | Web lead | |
| [CP-4.1](../product/01-roadmap.md#cp-41--desktop-playback-gate) | Desktop playback gate | Desktop lead | |
| [CP-4.2](../product/01-roadmap.md#cp-42--desktop-public-beta-phase-4-exit) | Desktop public beta | Desktop lead + Apple lead | |
| [CP-5.1](../product/01-roadmap.md#cp-51--tv-web-beta) | TV web beta | Web lead | |
| [CP-5.2](../product/01-roadmap.md#cp-52--release-candidate) | Release candidate | Program lead | |
| [CP-5.3](../product/01-roadmap.md#cp-53--10-general-availability) | 1.0 general availability | Sean (go/no-go) + Program lead | |
| [CP-5.4](../product/01-roadmap.md#cp-54--tier-2-complete) | Tier 2 complete | Program lead | |
| [CP-6.1](../product/01-roadmap.md#cp-61--11-should-haves-wave-1) | 1.1 should-haves, wave 1 | Program lead | |
| [CP-6.2](../product/01-roadmap.md#cp-62--20-scope-gate) | 2.0 scope gate | Sean | |
| [CP-7.1](../product/01-roadmap.md#cp-71--business-case-gate-each-later-platform) | Business-case gate | Sean | Repeats per platform |

## Illustration: CP-0.1 as of 2026-11-04

**This isn't a review, and nobody has signed it.** It shows how rows read, using today's real state.

| Exit criterion | Verdict | Evidence |
|---|---|---|
| Decision log exists with every DR row, PGM-035 | **Fail for now** | [Audit](decision-register-audit.md): 51 DR rows exist, but no owner, status or date columns |
| Priced device list in front of Sean, DR-48 decided | **Partial**: list priced, "no purchase for now" | [DR-48](../product/00-product-plan.md#120-decision-log), [pricing](../product/03-device-lab-pricing.md) |
| 100% of engineers signed the clean-room note | **Not run**: note is a draft | [Clean-room note](clean-room-note.md) |

## Proposed changes, not applied

| File | Change | Reason |
|---|---|---|
| [checkpoints.csv](../product/checkpoints.csv) | Keep the role names, but add who wears each hat | [Roadmap §1](../product/01-roadmap.md#1-the-answer-first) calls roles "hats", yet a signature needs a person |
| [PGM-045](../backlog/program.md#pgm-e07--planning-set-v2-2026-10-29-product-tracking) | "Signed exit criteria" becomes "signed by Sean" | Same |
| New ticket | Claude drafts each review note a week before the checkpoint's window ends | Keeps it from being skipped by a two-member team |
