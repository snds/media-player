# Experience plan

_Status: experience plan, part A (golden path and surface variances). Documents only; nothing is built. Date: 2026-10-29._
_Part B (per-surface journeys, roles and server-setup journeys) is written separately and uses the same step IDs (GP-1 … GP-10)._

## The answer first

**The TV is the default experience.** We design every flow for a shared living-room TV and a six-button remote first. Then each other surface keeps **the same content and the same words**, and changes only **density and interaction**.

Why TV first:
- It is the hardest surface: 3 m away, a shared room, no typing, slow chips ([context-of-use §1.1](../research/surfaces/context-of-use.md#11-tv--the-golden-surface)).
- A design that works there is simple and focus-driven, and that simplicity transfers well to phones, desktops and the web ([context-of-use §4.2](../research/surfaces/context-of-use.md#42-tensions-when-porting-tv-first-design-to-other-surfaces)).
- TV apps are the most-criticised surface in the market, so it is where we win people ([D5](../docs/03-experience-deltas.md#delta-table)).

What this plan sets:
1. A **golden path** of ten steps, GP-1 to GP-10, specified for TV in enough detail to start wireframes ([01](01-golden-path-tv.md)).
2. **Design considerations per surface class**: who, where, input, needs, numbers, failure modes, and a per-screen checklist ([02](02-context-of-use-and-design-considerations.md)).
3. A **variance matrix**: every surface, every golden-path step and key feature, rated Full / Adapted / Reduced / N/A with the reason ([03](03-surface-variances.md)).

---

## Principles

These extend the experience principles in [plans/00 §6.1](../plans/00-program-plan.md#61-experience-principles) and the twelve TV golden rules in [context-of-use §4.1](../research/surfaces/context-of-use.md#41-tv-first-golden-rules). They do not replace them.

1. **TV is the default.** A flow is not "designed" until it works on TV with arrows, OK and Back alone. Other surfaces are variations of the TV flow.
2. **Same content and words, different density and interaction.** The library, rail order, labels, error text and playback choices are identical everywhere. Density, input, navigation container and timing adapt.
3. **Nothing blocks play.** Resume without asking. Pick the best version, tracks and display mode automatically. Explain afterwards, at a level that matches the loss ([01 §silent vs tell](01-golden-path-tv.md#what-we-do-silently-and-what-we-tell-the-user)).
4. **Never type on a TV.** Pair, sign in and set up with a phone, a QR code or a local approval.
5. **The room is shared.** The right profile is active; switching is one press; children are locked in; mature artwork can be hidden.
6. **Explain in one sentence, then offer one action.** Same rule on every surface.
7. **Variances are deliberate and written down.** If a surface behaves differently and it is not in [03](03-surface-variances.md), it is a bug.
8. **Use the platform's idiom for containers, our design for content.** Tab bars, drawers, back gestures and system keyboards follow the platform. Cards, rails, the player and the stream panel are ours.

### Experience invariants

These never vary across surfaces. The shared app core holds them, so surfaces cannot drift (see the "app core" definition in the planning brief).

| # | Invariant | Owned by |
|---|---|---|
| EX-1 | Home row order: Continue Watching, Next Up, then the user's pinned rows | Core rail model ([CORE-062](../backlog/core.md)) |
| EX-2 | Navigation destinations and order: Home, Search, pinned libraries, Music (when on), profile/Settings | Core navigation intents |
| EX-3 | All user-facing words come from shared string keys | Core strings/i18n |
| EX-4 | The playback decision (version, tracks, engine, server conversion) and its notice level and reason | Core playback decision ([CORE-136](01-golden-path-tv.md#proposed-tickets-imported-to-backlog-2026-10-29-ids-are-final)) |
| EX-5 | Resume position, "watched" rule, and per-show, per-profile track memory | Server + core sync ([SRV-092](../backlog/server.md)) |
| EX-6 | Child-profile ceiling in every data path (rails, search, artwork, links, voice) | Server policy ([SRV-036](../backlog/server.md)) |
| EX-7 | Error and notice content: one sentence, one next action | Core view state + strings |
| EX-8 | Up next, skip intro/credits markers and their timing | Server markers ([SRV-065](../backlog/server.md)) + core player state |

---

## Surface tiers

A **tier** says how much golden-path parity we promise at launch.
This is a proposal from the experience side; the product plan owns the final table.

| Tier | Meaning | Surfaces |
|---|---|---|
| **Tier 1** | At 1.0, golden-path parity required. Every A/R/N/A cell must be in [03](03-surface-variances.md). | `tvos`, `android-tv`, `fire-os`, `webos`, `tizen`, `ios`, `ipados`, `android-mobile`, `web`, `macos`, `windows` |
| **Tier 2** | At or soon after 1.0, with documented deviations. | `vega-os`, `linux` (incl. Steam Deck / Steam Machine), `cast-receiver`, `airplay` (as a target), `car-audio` |
| **Tier 3** | Later; needs a business case. | `roku`, `xbox`, `visionos`, `vidaa`, Titan OS, `steamos` store presence |

Notes on the proposal:
- **Vega OS** is Tier 2 here because of its 1 GB memory and partner-store unknowns, but every new Amazon stick ships Vega ([google-amazon §7.8](../research/surfaces/google-amazon.md#78-risks)). Moving it to Tier 1 is a real option and is flagged below.
- **Update 2026-10-29:** [product/00 §6](../product/00-product-plan.md) moves `macos` and `windows` to Tier 1 (Linux stays Tier 2; Vega promotion review at CP-5.4). Every `windows`/`macos` cell in 03 must now be written. Original reasoning: **Desktop** is Tier 2 because it ships in Phase 4 ([plans/00 §4](../plans/00-program-plan.md#4-phases)), not because it is weaker. Windows is our best home-theatre surface after the Shield.
- **The web** is Tier 1 for reach (guests and admins), never as the fidelity reference.

---

## How to read the set

| File | Use it to… | Main IDs |
|---|---|---|
| [00-experience-plan.md](00-experience-plan.md) | Learn the intent, tiers and changes | EX-1 … EX-8 |
| [01-golden-path-tv.md](01-golden-path-tv.md) | Design and test the TV flow, step by step | GP-1 … GP-10 |
| [02-context-of-use-and-design-considerations.md](02-context-of-use-and-design-considerations.md) | Adapt a screen to another class of device; run the checklist | Classes §1–§9; checklist 1–24 |
| [03-surface-variances.md](03-surface-variances.md) | See what changes on one surface, and why | Rows GP-1 … GP-10, F-1 … F-13 |

**Parity levels** (from the planning brief):
- **Full (F):** same behaviour as the TV golden path.
- **Adapted (A):** same outcome, different interaction.
- **Reduced (R):** a lesser behaviour, documented with its reason.
- **N/A:** cannot or should not exist on that surface, with its reason.

**Markers.** "(assumption)" marks a number or rule we chose and must test. "(verify)" marks a platform fact the research could not confirm. Every platform claim cites a research section or a ticket.

**Typical use.** A designer starting a TV Home screen reads 01 GP-4, then the TV class in 02 §1, then runs the checklist. A designer adapting it to iPhone reads 02 §4, then the `ios` column and notes in 03.

---

## Changes to existing plans and docs

These are recommendations. No other file has been edited. Each says what changes and why.

| # | Where | Change | Reason |
|---|---|---|---|
| C1 | [D5](../docs/03-experience-deltas.md#delta-table), [J4](../docs/02-user-journeys.md#j4--browse-and-play-the-everyday-loop--m) say "home < 1.5 s"; [plans/03 §4.7](../plans/03-web-and-tv-web.md) allows 2.5 s warm on TV web; [plans/06 §5.8](../plans/06-android.md) allows 2.0 s on cheap TVs | Keep 1.5 s as the **golden target** and state the per-class ceilings explicitly in D5 ([01 §Timing budgets](01-golden-path-tv.md#timing-budgets-tv)). Define the measure as "launch to playable Home" (Continue Watching drawn from cache and focusable). | The plans already disagree silently; one named measure with tiered ceilings makes CI and design agree. |
| C2 | [J5](../docs/02-user-journeys.md#j5--enthusiast-playback-play-it-exactly-as-made--m) fallback "offer the choices: transcode video only, convert audio only, or play anyway" | Replace the pre-play choice with **notice levels 0–3** returned by the playback decision. Choices move into the stream details panel. A per-profile opt-in ("Tell me before quality drops") restores the ask for P1. | A pre-play prompt breaks GP-7 ("no prompts") for P3 every time a file needs conversion. "Never silent" is kept: every change is visible. |
| C3 | [J3](../docs/02-user-journeys.md#j3--pair-a-tv-or-new-device--m) puts code + QR first and local approval as an option | Make **local approval the first route** and QR + code the always-visible fallback, on one screen. | Local approval needs no typing and no second device camera; context-of-use §2.2 recommends local first. |
| C4 | [APL-038](../backlog/apple.md), [AND-038](../backlog/android.md), [WEB-036](../backlog/web.md) "last profile remembered" | Specify: open on the last profile's Home with a focusable avatar; map system users silently; "Ask who's watching on launch" per device (default on at 3+ profiles); child profile relaunches locked; **no picker on phones** unless the device is marked shared. | Matches context-of-use §2.1 and §4.2; avoids a ritual on every launch and on personal phones. |
| C5 | [plans/07 §14](../plans/07-design-system.md#14-tv-focus-and-selection-spec-summary) "never move focus" (implied by "Never lost") | Add the one explicit exception: **Skip intro takes focus when it appears**, never while scrubbing or in a panel. Also add the full Back table from [01](01-golden-path-tv.md#back-behaviour) (player, deep links, child Home). | Context-of-use §2.7 names this as a tested exception; the Back rules need to cover the player and deep links, not just rows. |
| C6 | [plans/05](../plans/05-apple.md) (top tab bar), [plans/06](../plans/06-android.md) (left drawer), [TVW-010](../backlog/web.md) (left rail) | Keep the three containers as **Adapted** variances, but make the **destinations and order** an invariant (EX-2). | Resolves research open question 2 (top nav vs drawer): platform idiom for the container, one model for content. |
| C7 | [DS-104](../backlog/design-system.md), track pickers | Add **subtitle style with live preview one step from the player**, saved per profile ([DS-157](01-golden-path-tv.md#proposed-tickets-imported-to-backlog-2026-10-29-ids-are-final)). | FCC "readily accessible" caption settings test (proximity, previewability, persistence); cheap to meet even if we are not covered (verify legal). |
| C8 | Samsung Tizen in [plans/03](../plans/03-web-and-tv-web.md) | Add a Tizen-only **on-screen Return/Exit** variance ([TVW-104](03-surface-variances.md#proposed-tickets-imported-to-backlog-2026-10-29-ids-are-final)) (verify the Samsung checklist). | Samsung's rule conflicts with Google's "no on-screen Back"; must be per-platform. |
| C9 | [plans/00 §2](../plans/00-program-plan.md#2-the-apps-we-will-build) treats Vega as part of TV web in Phase 5 | Flag for the product plan: consider **Vega as Tier 1** and earlier than Phase 5, with a reduced Home (memory) and QR-first pairing. | Every new Amazon stick ships Vega; 1 GB RAM and no mDNS change the experience, not just the engineering. |
| C10 | [AND-100](../backlog/android.md) "Publish TV home-screen channels and Watch Next" | Treat Google TV home-screen presence as **Reduced** until Engage access is granted; Continue Watching inside the app is the guaranteed path. | Engage is allowlisted with a 5-card cap; Watch Next loses support in H2 2027 ([google-amazon §3.4](../research/surfaces/google-amazon.md#34-input-and-context)). |
| C11 | [docs/02 J10](../docs/02-user-journeys.md#j10--set-up-and-use-a-child-profile--s) | Add: "Hide mature artwork on this TV" for adult profiles on shared TVs; time limits finish the current episode by default; deep links above the ceiling ask for a parent PIN. | The shared-room risk is an adult profile left open, not only the child profile ([context-of-use §2.6](../research/surfaces/context-of-use.md#26-parental-controls-in-shared-rooms)). |
| C12 | Discovery on TV web ([plans/03](../plans/03-web-and-tv-web.md)) | Add **phone-assisted discovery** for TVs that cannot scan the network (webOS, Tizen, Vega web view) ([TVW-112](03-surface-variances.md#proposed-tickets-imported-to-backlog-2026-10-29-ids-are-final)). | No raw sockets for mDNS on those platforms ([smart-tv §1.6](../research/surfaces/smart-tv.md#16-networking--background)); GP-1 would otherwise need a typed address. |
| C13 | Experience principle 1 in [plans/00 §6.1](../plans/00-program-plan.md#61-experience-principles) | Add a sentence: "Badges on the title page describe what *this device* will output, not only what the file contains." | Sets honest expectations before Play on Samsung (no DV), LG (no HDR10+), Vega (no DV) and browsers. |

## Proposed tickets (cross-cutting) (imported to backlog 2026-10-29; IDs are final)

Step- and surface-specific tickets are in [01](01-golden-path-tv.md#proposed-tickets-imported-to-backlog-2026-10-29-ids-are-final) and [03](03-surface-variances.md#proposed-tickets-imported-to-backlog-2026-10-29-ids-are-final).

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| PGM-036 | Adopt the surface tiers and parity levels in the program plan | decision | P0 | 0 | S | — | D5 | Tier table agreed by Sean and referenced from plans/00. |
| PGM-037 | Decide whether Vega OS moves to Tier 1 and earlier than Phase 5 | decision | P1 | 0 | S | TVW-002 | D5 | Decision recorded with the Vega spike result. |
| DS-163 | Turn the per-screen checklist into a design-review template | docs | P1 | 1 | S | DS-156 | D5, P10 | Every design review attaches the completed checklist for each surface class. |
| CORE-135 | Experience invariants EX-1 … EX-8 as golden tests in the core | test | P0 | 1 | M | CORE-062, CORE-136 | D6, D8 | Golden tests fail if any surface build changes row order, destinations, strings or notice levels. |

## Open questions for Sean

1. Is "launch to playable Home ≤ 1.5 s" the public promise, with per-class ceilings, or should the promise be the slowest ceiling (2.5 s on 2021 TV web)?
2. Should "Ask who's watching on launch" default by household size (proposed: on at 3+ profiles), or always off?
3. Do we accept Samsung's on-screen Return/Exit if its checklist requires it, even though it breaks the "no on-screen Back" rule elsewhere?
4. Should Vega OS be Tier 1?
5. Should we pursue Google's Engage allowlist now, before we know if a self-hosted app qualifies?
