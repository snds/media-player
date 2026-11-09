# Apple TV information architecture

_Status: **Provisional: Claude's first stab on 2026-11-09, at Sean's request; Sean may refine.** Ticket: [APL-022](../../backlog/apple.md#epic-apl-e03--design-system-on-apple). Written flows only: no visuals, no Figma. Written 2026-11-04. Not tested on an Apple TV._

## Answer first

The Apple TV app has one top tab bar, in this order: **Home · Search · pinned libraries · All libraries · Music (when on) · Profile and Settings.**
Press Back up to two times from any row and you reach that bar.
Everything a viewer does daily is reachable with arrows, OK and Back.

Two things need Sean:
1. **Top bar or side menu?** Recommendation: keep the top bar for now, and test it with six or more libraries.
2. **"All libraries" is new.** The plans give no way on TV to reach a library that isn't pinned.

**What remains for APL-022:** "Approved flows for home, pinned libraries, search, settings on TV." These flows exist as drafts. Approval is Sean's. A check on a real Apple TV can't run yet ([DR-48](../../product/00-product-plan.md#120-decision-log)).

Golden-path details are not repeated here. See [01-golden-path-tv.md](../01-golden-path-tv.md) and [03 tvos](../03-surface-variances.md#tvos).

---

## 1. Map

```
Launch
├── First run: Find server (GP-1) → Join (GP-2) → Who's watching (GP-3)
└── Top tab bar
    ├── Home
    │   ├── Continue Watching → Next Up → pinned rows
    │   └── Any card → Title page → Player
    ├── Search
    ├── [Pinned library 1 … n], in the viewer's order
    │   └── Grid → Title page → Player
    ├── All libraries (new; see decision 2)
    ├── Music (only if on; DR-06 open)
    └── Profile and Settings (far right)
        ├── Switch profile
        ├── Pin and order libraries
        ├── Home rows
        ├── Playback · Subtitle style · Accessibility
        ├── This Apple TV (ask who's watching, hide mature artwork)
        └── About and server status
```

**Never on TV:** admin controls of any kind ([experience/05 §2.1](../05-roles-and-server-journeys.md#21-role--surface-matrix-which-jobs-happen-where)). Calm health notices only.

Order follows [EX-2](../00-experience-plan.md#experience-invariants). The container follows [C6](../00-experience-plan.md#changes-to-existing-plans-and-docs).

## 2. Flows

Press counts are assumptions until tested.

### F1. Carry on watching (the daily path)
1. Open the app. The last profile's Home appears from cache, in ≤ 1.2 s.
2. Focus is on the first Continue Watching card.
3. Press OK. The title page opens, with Resume focused.
4. Press OK. Playback starts with no question asked.

**Budget:** 2 presses. Play/Pause on the remote skips step 3.
**Empty case:** the row is hidden, and focus takes the first card of the next row.

### F2. Go to a pinned library
1. From any card in a row: press Back. Focus jumps to the row's first card.
2. Press Back again. Focus moves to the tab bar, on the current tab.
3. Press Right until the library is focused. The tab opens as focus lands (assumption; check against the tvOS tab bar).
4. Press Down. Focus enters the grid at the first item, or the last one opened.

**Budget (assumption):** 2 Back presses, the Right moves, then 1 Down. With six pinned libraries, that can reach about 9 presses, against about 2 on the old Plex side menu by users' reports. This is where a top bar could fail, so it's the first thing to test.

### F3. Pin, order and hide libraries
1. Tab bar → Profile and Settings → Pin and order libraries.
2. A list shows every library the profile can see. Each has a toggle.
3. Press OK on a library to pin or unpin it. Hold OK to pick it up, press Up or Down to move it, and press OK to drop.
4. Back saves at once, and the tab bar updates.
5. The order syncs per profile across devices ([D6](../../docs/03-experience-deltas.md#delta-table)).

**Shortcut:** hold OK on a library in All libraries → Pin.
**First run:** all libraries are pinned up to the limit in decision 3, in server order.
**Child profile:** the parent sets this. No settings entry appears in the child's bar.

### F4. Arrange Home rows
1. On Home, hold OK on a row title → Move up, Move down, Hide.
2. Settings → Home rows lists hidden rows, and offers Show and Add a row (a library's Recently Added, a collection or a playlist).
3. Continue Watching and Next Up stay first and second ([EX-1](../00-experience-plan.md#experience-invariants)). They can be hidden, but not moved.

**Open point:** [D6](../../docs/03-experience-deltas.md#delta-table) says users can hide and reorder rails. EX-1 fixes the first two. I've assumed both hold as written above.

### F5. Find something
1. Tab bar → Search, or press the Siri button on the remote.
2. Search opens with input ready, using the system keyboard. iPhone typing and dictation work ([GP-5](../01-golden-path-tv.md#gp-5--find-browse-search-voice)).
3. Before typing: recent searches and popular items in the library.
4. Results update after each letter, grouped: Movies, Shows, Episodes, People, Music, Collections.
5. Press OK on a result → title page.
6. Back returns to the results. Back again returns to the keyboard, with the query kept.

**No results:** "Nothing called 'xyz' in your library."
**Child profile:** results stay under the ceiling, with no "hidden" message.

### F6. Settings
1. Tab bar → Profile and Settings. Focus starts on Switch profile.
2. Every entry opens a one-level list. Back returns.
3. Settings stay for viewers only. The bottom entry shows server status in a plain sentence, plus "Ask [admin] to fix this", never a control.

### F7. Switch profile
From anywhere in the bar, move to the avatar and press OK, then pick a profile. Home appears from cache in ≤ 1 s (assumption). PIN and child rules are in [GP-3](../01-golden-path-tv.md#gp-3--whos-watching).

### F8. Deep links
From Top Shelf or Siri: open the title page. Back → Home. Back → system home ([Back table](../01-golden-path-tv.md#back-behaviour)). Content above the profile's ceiling opens the PIN gate.

### F9. Server not ready
Every state is one screen, with one action, from [experience/05 §S12](../05-roles-and-server-journeys.md#s12-how-server-readiness-shows-up-on-viewing-surfaces). The cached library stays. Designs belong to [DS-159](../../backlog/design-system.md#ds-e15--planning-set-v2-2026-10-29-experience-designs-and-checks).

## 3. Decisions awaiting Sean

All **Draft, awaits Sean**.

| # | Question | Options | Recommendation |
|---|---|---|---|
| 1 | Container | **A.** Top tab bar ([plans/05](../../plans/05-apple.md)). **B.** Left side menu, same as other TVs. | A for now, on tvOS idiom, and because [C6](../00-experience-plan.md#changes-to-existing-plans-and-docs) keeps it. Switch to B if F2 fails its press budget. Evidence is mixed: Plex's rollback [restored a left menu on Apple TV](https://www.aftvnews.com/plex-is-rolling-back-some-of-the-changes-brought-on-by-its-recent-redesign/) in a preview. |
| 2 | Reaching unpinned libraries | **A.** An "All libraries" entry after pinned ones. **B.** All libraries pinned, always. | A. It changes [EX-2](../00-experience-plan.md#experience-invariants) slightly, which needs your agreement. |
| 3 | Pinned library limit on a tab bar | No limit, or a limit such as 6 (assumption) | Limit it, and let the rest fall under All libraries. The real number comes from a device test. |
| 4 | Hero billboard | Hero ([plans/05](../../plans/05-apple.md)) or focused-card backdrop ([GP-4](../01-golden-path-tv.md#gp-4--home)) | Backdrop. Continue Watching stays first with no extra press. |
| 5 | Music | Depends on [DR-06](../../product/00-product-plan.md#121-seans-original-five-plans00-3) | Keep the slot either way. |

## 4. Conflicts found

| Where | Conflict | This draft follows |
|---|---|---|
| [plans/05 §5.1](../../plans/05-apple.md) vs [plans/06 §5.1](../../plans/06-android.md) | plans/05 calls the "Plex 2026 sidebar mistake". plans/06 and [major-players](../../research/competitive/major-players.md#31-plex-plex-media-server-plex-pass-plexamp-plex-htpc--desktop) say Plex *removed* its sidebar. The plans/05 reason appears to be backwards. | Press-count test, not that reason |
| [plans/05 §5.1](../../plans/05-apple.md) "Home · Libraries · Search" | [EX-2](../00-experience-plan.md#experience-invariants) has Home, Search, pinned libraries | EX-2 |
| [plans/05 §5.4](../../plans/05-apple.md) Back on Home goes to top, then exits | [GP Back table](../01-golden-path-tv.md#back-behaviour) has row first card, then nav, then exit | GP table |
| [plans/05 §5.2](../../plans/05-apple.md) hero billboard | [GP-4](../01-golden-path-tv.md#gp-4--home) has no hero | GP-4, pending decision 4 |
| [experience/03](../03-surface-variances.md#tv-surfaces) F-11 "approve this device" on TV | [experience/05 §2.1](../05-roles-and-server-journeys.md#21-role--surface-matrix-which-jobs-happen-where) says approval is never on TV | experience/05 |
| [APL-022](../../backlog/apple.md#epic-apl-e03--design-system-on-apple) Phase 0 depends on "DS foundations" | Foundations are Phase 1 ([DS-E03](../../backlog/design-system.md#ds-e03--foundations-colour-type-spacing-shape-elevation-imagery-and-accessibility-rules)) | Written flows need no tokens. The ticket's dependency should change |

## 5. Unverified

- tvOS tab bar behaviour with many items, and whether it collapses on scroll. Apple's pages couldn't be read by our tools. Check on a device or in the simulator.
- Whether holding OK to reorder feels natural with the Siri Remote.

## Proposed tickets

IDs are placeholders.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-NEW-a | Add "All libraries" to the navigation model and EX-2 | feature | P0 | 2 | S | CORE-062 | D6, EX-2 | Every surface reaches an unpinned library by the same route (golden test). |
| APL-NEW-a | Test tab bar with 6+ libraries against the press budget | test | P0 | 2 | S | APL-022 | D5, D6 | Written result on a real Apple TV, or "not run" if there's no device. Picks top bar or side menu. |
