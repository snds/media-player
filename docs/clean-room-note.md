# Clean-room note

_Status: **Provisional: Claude's first stab on 2026-11-09, at Sean's request; Sean may refine.** Counsel pending. Written 2026-11-04 by Claude, who isn't a lawyer. [DR-50](../product/00-product-plan.md#125-experience-and-server-journey-questions) stays open, and this follows its default rule._
_Ticket: [PGM-013](../backlog/program.md#pgm-e02--legal-and-licensing). Rule source: [docs/00-scope-and-method.md](00-scope-and-method.md#clean-room-rule-for-the-build-phase)._

## 1. The rule

**A session writing product code never opens decompiled output, GPL source or raw teardown reports. It works from our own plans.**

That's the default until DR-50 closes.
Whether it's enough is a question for counsel, and it may not be.

**This isn't a true clean room.** A true clean room keeps the people who read the other code away from the people who write ours. Here the same team did both ([DR-47](../product/00-product-plan.md#120-decision-log)). Separate people aren't possible today. So this rule reduces exposure and leaves a record, and it doesn't remove the risk.

## 2. Why it exists

- Jellyfin, Kodi and mpv are GPL, and VLC is mostly LGPL. Copying their code could bind ours to their licence.
- We also decompiled proprietary apps. Sean accepted the terms-of-service risk, and most of those terms forbid reverse engineering ([scope and method](00-scope-and-method.md#how-the-teardown-works-and-its-limits)).
- First-party apps are closed source ([DR-01](../product/00-product-plan.md#120-decision-log)). Copied GPL code would be a real conflict.

## 3. What each session may read

| | Coding sessions | Research-only sessions |
|---|---|---|
| `plans/`, `engineering/`, `experience/`, `backlog/`, `product/`, `research/surfaces/`, `docs/` | **Yes** | Yes |
| `research/competitive/` | Yes; public sources (assumption for counsel) | Yes |
| `spikes/` | Yes; our own code | Yes |
| `_teardown-cache/` (decompiled output and downloads) | **Never** | Under [existing limits](00-scope-and-method.md#how-the-teardown-works-and-its-limits) |
| `research/teardown/` raw reports | **Never** | Under existing limits |
| Source of a GPL project (Jellyfin, Kodi, mpv, and others) | **Never** | Plain-language notes only |
| Public API docs, standards, and licences of libraries we link | Yes | Yes |

**Plans link to the teardown.** [core/01](../engineering/core/01-app-core.md), [core/02](../engineering/core/02-playback-core.md) and some surface plans link into `research/teardown/`. A coding session reads the plan's sentence and doesn't follow the link.

## 4. How work moves

1. A research session reads a source, and writes findings as plain-language notes: what it does and why it matters, never the code.
2. Those notes go into a plan, as requirements in our own words.
3. A separate coding session starts from the plan.
4. If the plan is missing something, the coding session **stops and asks**. It doesn't go and look. A research session answers in plain language.

**Never in notes or plans:** code, pseudo-code that follows the original's structure, identifiers from their source, their text, or their assets. Also no keys or tokens found inside builds ([scope and method](00-scope-and-method.md#how-the-teardown-works-and-its-limits)).

## 5. Separate decisions

These are allowed, but they aren't covered by this note.

| Topic | Rule | Where |
|---|---|---|
| Linking libraries, such as libmpv under LGPL | A deliberate licensing decision | [A8](../engineering/00-engineering-plan.md#61-carried-decisions-a1a13), [PGM-010](../backlog/program.md#pgm-e02--legal-and-licensing), counsel pending |
| Test tools `dovi_tool` (MIT) and `mkvmerge` (GPL-2.0) | Decided: test-only, not linked, not shipped | [DR-51](../product/00-product-plan.md#120-decision-log) |
| Calling a tool or reading its public documentation | Allowed; reading its source isn't, if it's GPL | This note, for counsel to confirm |

## 6. Practical steps for Claude sessions

Claude can't forget what past sessions did, and each session starts with only what it's given. Three things help:

1. **Say the rule in the prompt.** Every coding session starts with this note in its instructions.
2. **Block the paths.** A read-deny setting for `_teardown-cache/` and `research/teardown/` would enforce this better than a promise. It's Sean's call, and it would be a settings change, which isn't made here. See §9.
3. **Watch memory tools.** A persistent memory plugin could bring old teardown detail into a coding session. **Unverified whether this happens here.** Proposal: coding sessions on product code turn off, or scope, memory search over teardown sessions.

The record is the git history and each session's stated rule. No session log is kept today, so that part of the record is thin.

## 7. Acknowledgement

CP-0.1 requires "100% of engineers have signed" ([roadmap](../product/01-roadmap.md#cp-01--start-up)). The team is two.

| Who | Acknowledges | Date | Signature |
|---|---|---|---|
| Sean Sands | I've read this note and will follow it. | ________ | ________ |
| Claude | Can't sign, and doesn't carry memory between sessions by itself. Each coding session states the rule at its start instead. | n/a | n/a |

**PGM-013's acceptance isn't met.** It needs each engineer to acknowledge before product code starts. Sean hasn't yet. Whether a stated rule per session is enough for Claude is a question for counsel.

**Until DR-50 closes, no product code should start**, as DR-50 is due "before the first line of product code". Spikes have been treated as outside this ("throwaway code, not product code"), and counsel should confirm that too.

## 8. Questions for counsel

1. Same people, no separation: is this rule enough for GPL sources? For the proprietary decompiles?
2. Plans cite teardown findings as concepts. A few name specific products and specific patterns, such as "Stremio's five JNI calls" in [core/01 §5.1](../engineering/core/01-app-core.md#51-what-the-boundary-looks-like). Is that acceptable in documents that guide product code?
3. Should those references be removed from the plans, leaving a requirement only?
4. Should the plans' links to `research/teardown/` be removed?
5. Should `research/teardown/` stay in the same repository as the product code? It's tracked in git today.
6. Is an AI model, trained on public code, a separate exposure we should document? I can't assess this, and it's a question I'd want a lawyer to answer.
7. Do the spikes need anything more, given they're throwaway?
8. What record would help most if this were ever challenged?

## 9. Proposed changes, not applied

| File or ticket | Change | Reason |
|---|---|---|
| [docs/00-scope-and-method.md](00-scope-and-method.md#clean-room-rule-for-the-build-phase) | Link to this note | One source |
| `.claude/settings.json` | Read-deny `_teardown-cache/` and `research/teardown/` for product work | §6. Not edited; Sean's call |
| New ticket | Move `research/teardown/` to a separate private repository before Phase 1 | §8 question 5, if counsel agrees |
| New ticket | Counsel review of the clean-room rule | DR-50 says to ask, and no ticket does |
| [PGM-013](../backlog/program.md#pgm-e02--legal-and-licensing) | Replace "every engineer acknowledges" with wording that fits Sean and Claude | DR-47 |
| [checkpoints.csv](../product/checkpoints.csv) | "Every engineer signs" likewise | DR-47 |
