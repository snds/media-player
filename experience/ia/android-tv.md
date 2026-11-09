# Android TV information architecture

_Status: **Provisional: Claude's first stab on 2026-11-09, at Sean's request; Sean may refine.** Ticket: [AND-023](../../backlog/android.md#epic-and-e03--design-system-on-android). Covers `android-tv` and `fire-os` (one app). Written flows only. Written 2026-11-04. Not tested on a device._

## Answer first

The Android TV app has a left drawer that collapses to icons, in this order: **Home · Search · pinned libraries · All libraries · Music (when on) · Profile and Settings.**
Pressing Left at the start of a row opens the drawer.
Destinations and words match Apple TV. Only the container differs.

Pinned libraries are one or two presses from any first card, which is what users asked Plex for ([D-1](../../design-system/01-pattern-board.md)).

**What remains for AND-023:** "Approved flows for home, drawer, libraries, search, settings." These exist as drafts, and approval is Sean's. No device check can run yet ([DR-48](../../product/00-product-plan.md#120-decision-log)).

Golden-path details are in [01-golden-path-tv.md](../01-golden-path-tv.md). Per-surface facts are in [03 android-tv](../03-surface-variances.md#android-tv).

---

## 1. Map

```
Launch
├── First run: Find server (GP-1) → Join (GP-2) → Who's watching (GP-3)
└── Left drawer (collapsed to icons; expands on focus)
    ├── Home
    │   ├── Continue Watching → Next Up → pinned rows
    │   └── Any card → Title page → Player
    ├── Search
    ├── [Pinned library 1 … n], in the viewer's order
    │   └── Grid → Title page → Player
    ├── All libraries (proposed; same as Apple TV)
    ├── Music (only if on; DR-06 open)
    └── Profile and Settings
        ├── Switch profile
        ├── Pin and order libraries
        ├── Home rows
        ├── Playback (quality, frame-rate match, passthrough per format)
        ├── Subtitle style · Accessibility
        ├── This TV (ask who's watching, hide mature artwork)
        └── About and server status
```

**Never on TV:** admin controls ([experience/05 §2.1](../05-roles-and-server-journeys.md#21-role--surface-matrix-which-jobs-happen-where)).

## 2. Flows

Press counts are assumptions until tested.

### F1. Carry on watching
1. Open the app. Home appears from cache in ≤ 1.2 s on a good device, ≤ 2.0 s on a cheap one ([timing](../01-golden-path-tv.md#timing-budgets-tv)).
2. Focus is on the first Continue Watching card.
3. OK → title page, with Resume focused.
4. OK → playback, with no question asked.

**Budget:** 2 presses.

### F2. Go to a pinned library
1. At a row's first card, press Left. The drawer expands, focused on the current destination.
2. Press Up or Down to the library.
3. Press OK or Right. Focus enters the grid. The drawer collapses to icons.

**From deep in a row:** press Back to reach the row's first card, then Left (or Back again).
**Budget (assumption):** ≤ 3 presses plus Up or Down moves.

### F3. Pin, order and hide libraries
1. Drawer → Profile and Settings → Pin and order libraries.
2. Each library has a toggle. OK pins or unpins.
3. Hold OK to pick it up, press Up or Down to move, press OK to drop.
4. Back saves at once. The drawer updates. The order syncs per profile.

**Shortcut:** hold OK on a library in All libraries → Pin.
**Long lists:** the drawer scrolls, so it needs no limit like the tab bar's. Focus stays visible.
**Child profile:** set by a parent. No settings entry.

### F4. Arrange Home rows
Same as [Apple TV F4](apple-tv.md#f4-arrange-home-rows). Hold OK or press the Menu or Options key. Nothing depends on a Menu key alone ([TV-DM rule](../03-surface-variances.md#android-tv)).

### F5. Find something
1. Drawer → Search, or press the mic. A mic press opens search already listening.
2. Input focuses at once with the system keyboard. Fire OS uses Alexa voice routes (verify).
3. Before typing: recent searches and popular items.
4. Results update after each letter, grouped as on every surface.
5. Right from the keyboard edge enters results. Back returns to the keyboard, and Back again leaves search with the query kept.

### F6. Settings
One-level lists. Back returns. The bottom entry shows server status in a plain sentence, with no controls.

### F7. Switch profile
Move to the avatar in the drawer, press OK, pick a profile. Home appears from cache in ≤ 1 s (assumption). PIN and child rules are in [GP-3](../01-golden-path-tv.md#gp-3--whos-watching).

### F8. From the launcher
From a Google TV or Fire TV row: open the title page. Back → Home. Back → system home ([Google's rule](../03-surface-variances.md#android-tv)).
Launcher rows are limited: Engage needs allowlisting ([DR-28](../../product/00-product-plan.md#124-tier-phase-and-surface-questions)). Continue Watching inside the app is the guaranteed path.

### F9. Back from Home
1. Focus past the first card: Back jumps to the first card.
2. On the first card: Back moves to the drawer.
3. In the drawer on Home: Back leaves to the system home, with no exit dialog.

On Fire OS the same applies. [plans/06 §5.4](../../plans/06-android.md) adds a toast on Fire OS; see §4.

### F10. Server not ready
Same states as [experience/05 §S12](../05-roles-and-server-journeys.md#s12-how-server-readiness-shows-up-on-viewing-surfaces). The cached library stays.

## 3. Android-only variances

| Variance | What changes | Status |
|---|---|---|
| Local-network permission on API 37 | Explain before the system prompt. Prefer the system picker. | [GP-1](../01-golden-path-tv.md#gp-1--server-ready); picker's TV look untested (verify) |
| Fire TV remote | FF and RW map to ±10 s and hold-to-scrub. PIN uses an on-screen pad. | [03 fire-os](../03-surface-variances.md#fire-os) |
| Passthrough settings per format | Android TV only, because the hardware varies | [plans/06 §5.2](../../plans/06-android.md) |
| `vega-os` | Not in this file. It's a different app with a left rail ([03 vega-os](../03-surface-variances.md#vega-os)). No IA ticket covers it, as far as I found. | See proposed ticket |

## 4. Decisions awaiting Sean

All **Draft, awaits Sean**.

| # | Question | Recommendation |
|---|---|---|
| 1 | Add "All libraries" here too? | Yes, same as Apple TV. It's one [EX-2](../00-experience-plan.md#experience-invariants) change. |
| 2 | Hero billboard at the top of Home? [plans/06](../../plans/06-android.md) has one. [GP-4](../01-golden-path-tv.md#gp-4--home) doesn't. | No hero. Continue Watching stays first. |
| 3 | Fire OS toast on exit? | No toast, unless testing shows confusion. The GP table allows no exit gate, and a toast adds little. |
| 4 | Is the Android drawer the model for all web TVs? [TVW-010](../../backlog/web.md) already uses a rail. | Yes. That leaves Apple TV as the one exception. |

## 5. Conflicts found

| Where | Conflict | This draft follows |
|---|---|---|
| [plans/06 §5.4](../../plans/06-android.md) "Up from the top rail goes to the hero" | [GP-4](../01-golden-path-tv.md#gp-4--home) has no hero; [GP-10](../01-golden-path-tv.md#gp-10--continue-elsewhere) puts a resume banner above the first row | GP |
| [plans/06 §5.4](../../plans/06-android.md) Back on Home scrolls to top, then exits | [GP Back table](../01-golden-path-tv.md#back-behaviour) | GP table |
| [plans/03 §4.1](../../plans/03-web-and-tv-web.md) "Back on Home asks to exit" (TV web) | [GP Back table](../01-golden-path-tv.md#back-behaviour) bans our own exit dialog | GP table. Affects [TVW-010](../../backlog/web.md), not this ticket |
| [AND-023](../../backlog/android.md#epic-and-e03--design-system-on-android) Phase 0 depends on "DS foundations" | Foundations are Phase 1 | Written flows need no tokens |

## Proposed tickets

IDs are placeholders. See also CORE-NEW-a in [apple-tv.md](apple-tv.md#proposed-tickets).

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| TVW-NEW-b | Design: TV web and Vega information architecture | design | P0 | 2 | S | AND-023 | D5, D6 | Written flows for the left rail on webOS, Tizen and Vega match EX-2 and name each variance. |
