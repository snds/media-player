# PGM-003: Does music mode ship in v1?

_Status: **Accepted by Sean on 2026-11-09:** music ships in v1 as a mode, trimmed as §1 recommends (web, iPhone, Android phone first; car apps in 1.1; standalone app after 1.0). Written 2026-11-04 by Claude._
_Ticket: [PGM-003](../../backlog/program.md#pgm-e01--decisions-that-shape-scope)._

## 1. The recommendation

Yes, ship music as a mode in v1, but a smaller one than the backlog describes.
Build it on web, iPhone and Android phone first.
Move the car apps to 1.1, and keep the standalone music app after 1.0.
The original recommendation was written for a team of 19–23. The team is now Sean and Claude ([DR-47](../../product/00-product-plan.md#120-decision-log)), and that changes how much of it can be afforded.

**This is a change from the register.** DR-06 recommends "yes, as a mode" across all apps and doesn't mention trimming.

**What remains before PGM-003 is met.** Sean decides, the decision is recorded, and app backlogs are re-prioritized. Nothing is re-prioritized, because `backlog/` wasn't edited; §5 lists the edits.

## 2. What music mode is

Music is "a dedicated mode in every app (its own home, player and queue), not a tab", and a standalone app follows later ([plans/00 §2](../../plans/00-program-plan.md#music)).
Research behind this says music users want a dedicated experience (D16).
P4, the music collector, is a named persona, whose primary surfaces are `ios`, `android-mobile` and `car-audio` ([product/00 §3.1](../../product/00-product-plan.md#31-personas-design-targets)).

## 3. What it costs

A search of [tickets.csv](../../backlog/tickets.csv) for J8, D16, music, CarPlay and Android Auto finds **30 of the 1,017 tickets**: 8 size L, 13 M and 9 S.
Some aren't music-only: SRV-040, APL-061, APL-131, AND-090 and CORE-105 are needed anyway.

| Group | Tickets | Phase | Needed if "no"? |
|---|---|---|---|
| Server | [SRV-053](../../backlog/server.md) MusicBrainz provider | 2 | No |
| Core | `music` crate in [core/01 §3](../../engineering/core/01-app-core.md#3-module-list), which has **no ticket I could find** | — | No |
| Design system | [DS-111](../../backlog/design-system.md) (L) | 3 | No |
| Web | [WEB-041](../../backlog/web.md) (L) | 2 | No |
| Apple | [APL-085 to APL-088, APL-091](../../backlog/apple.md#epic-apl-e11--music-mode-and-carplay), [APL-106](../../backlog/apple.md) | 2–4 | No |
| Android | [AND-089, AND-091 to AND-093, AND-095](../../backlog/android.md#epic-and-e11--music-mode-session-and-android-auto) | 2–3 | No |
| Car | [APL-089, APL-090](../../backlog/apple.md#epic-apl-e11--music-mode-and-carplay), [AND-094, AND-148](../../backlog/android.md#epic-and-e11--music-mode-session-and-android-auto), [CORE-106](../../backlog/core.md) | 2–3 | No |
| Desktop | [DSK-045](../../backlog/desktop.md) bit-perfect output | **6** | No |
| After 1.0 | [DS-150](../../backlog/design-system.md), [AND-132](../../backlog/android.md), [APL-129](../../backlog/apple.md), [SRV-215](../../backlog/server.md) | 6 | No |

No effort estimate in person-weeks exists. Sizes are the only measure, and they assumed a bigger team.

The [parity matrix](../../engineering/parity-matrix.md) puts music mode on every surface, at Full, Reduced or Adapted.
So "in v1" currently means every Tier 1 surface must meet its music row before 1.0.

## 4. Options

| Option | For | Against |
|---|---|---|
| A. **Yes, as a mode, reduced first set** (recommended): web, iPhone and Android phone at 1.0; TVs and desktop can browse and play with a basic player; car at 1.1; standalone after | Serves P4 on their main surfaces; the server and core work is shared; the [roadmap cut list](../../product/01-roadmap.md#6-cut-list-if-the-date-is-at-risk) already allows car to 1.1 | The parity matrix needs editing; P4 loses the car, and car is one of their three primary surfaces; "basic" TV music needs defining |
| B. Yes, as a mode, everywhere (register's text) | Clear promise; consistent; matches existing tickets | Adds design and test work on every surface for a two-member team, on top of K-10, already rated High |
| C. No music in v1 | Biggest cut; video golden path gets all the attention | Positioning table offers "Music mode at 1.0" if this is yes ([product/00 §4](../../product/00-product-plan.md#4-positioning)), and that wedge is lost; P4 goes unserved; the scanner ticket already detects music folders ([SRV-040](../../backlog/server.md)), so a little cost stays |
| D. Standalone music app at 1.0 | Plexamp-class focus | Second app, second store record ([apple-identifiers.md](../../engineering/surfaces/apple-identifiers.md)), before the first is proven |

**How I'd judge it.** The team's real constraint is golden-path parity on Tier 1 TVs, which [the roadmap](../../product/01-roadmap.md#6-cut-list-if-the-date-is-at-risk) says is never cut. Music must not delay that. So its heavy work should stay behind the TV gates. Option A mostly does this, because most of it sits in Phase 3, the mobile phase. The exceptions are design, the music metadata provider and the web version, which are in Phase 2 today and could move.

## 5. Consequences

### If A is chosen (proposed edits, none made)

| File | Edit |
|---|---|
| [engineering/parity-matrix.md](../../engineering/parity-matrix.md) | Music row: define "basic" for TV and desktop surfaces at 1.0; `car-audio` moves out of 1.0 |
| [product/00 §6, §7](../../product/00-product-plan.md#72-per-surface) | `car-audio`: "Beta CP-3.3 (only if music mode is in v1)" becomes "1.1" |
| [APL-E11](../../backlog/apple.md#epic-apl-e11--music-mode-and-carplay), [AND-E11](../../backlog/android.md#epic-and-e11--music-mode-session-and-android-auto) | Car tickets move to Phase 6; [APL-089](../../backlog/apple.md#epic-apl-e11--music-mode-and-carplay) stays optional, and asking early is free |
| [backlog/00 note](../../backlog/00-index.md) | Merge AND-132 and APL-129 into one epic, as it says to do once PGM-003 is decided |
| [plans/00 §2](../../plans/00-program-plan.md#music) | "in every app" gains the staged wording |
| New ticket | Build the `music` crate (queue, shuffle, repeat, gapless hints) |

### If B is chosen

The tickets stay as they are, but the `music` crate ticket is still needed. CarPlay audio must be requested ([apple-identifiers.md §3](../../engineering/surfaces/apple-identifiers.md#3-entitlements-and-permissions)).

### If C is chosen

Positioning table, persona P4, parity rows, tier row for `car-audio` and about 25 tickets change. The `car-audio` surface leaves 1.0 altogether ([product/00 §7.2](../../product/00-product-plan.md#72-per-surface)). [EX-2](../../experience/00-experience-plan.md) "Music (when on)" stays valid.

## 6. What's unknown

- How much effort music takes. Nothing has been measured.
- How many likely users want music at 1.0. There's no data beyond the persona and D16.
- Whether gapless audio works through the planned engines. No spike covers it, and it's the [acceptance](../../backlog/apple.md#epic-apl-e11--music-mode-and-carplay) of APL-086 and APL-087.

**Proposed spike:** gapless album playback on one Apple and one Android engine, before committing. Assumption: it could run in Phase 2, because it needs no device beyond a simulator for a first read.
