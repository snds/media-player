# Design system principles v1

_Status: **Provisional: Claude's first stab on 2026-11-09, at Sean's request; Sean may refine.** Ticket: [DS-002](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name). Written 2026-11-04. Depends on the [pattern board](01-pattern-board.md)._

## Answer first

These eight principles decide design arguments.
Each one has a test, so a reviewer can say yes or no.
They start from the eight in [plans/07 §2](../plans/07-design-system.md#2-principles) and change three things, which need Sean's agreement (§2).

**What remains:** DS-002's acceptance asks for agreement from "design lead and Sean". The team is Sean and Claude ([DR-47](../product/00-product-plan.md#120-decision-log)), so there's no design lead, and Sean's agreement alone may have to do. That is a ticket change for Sean to make.

## 1. The eight

### 1. Content is the interface, and the library is theirs
Artwork and video carry the look, and chrome stays quiet.
The default is dark, and TV is dark only.
The viewer sets the order of libraries and rows, and nothing from outside their library appears unless they ask for it.
- **Test:** Cover the content. Is anything left competing for attention? Can the viewer reach any pinned library in one press from the nav?
- **From:** [D-1, X-1, X-3](01-pattern-board.md), [D6](../docs/03-experience-deltas.md#delta-table).

### 2. Focus is unmistakable
On TV, one thing has focus, always, and you can see it from 3 metres.
Scale, light and outline work together, never colour alone.
Selected and focused look different.
- **Test:** From 3 m, can a person point at the focused item within a second? Does it still work in high contrast and with reduced motion?
- **From:** [D-7](01-pattern-board.md), [context-of-use §4.1](../research/surfaces/context-of-use.md#41-tv-first-golden-rules).

### 3. One name for every value and every word
No hard-coded colour, size or duration ships.
No user-facing string lives in one app alone.
- **Test:** Does lint pass? Does this string come from a shared key ([EX-3](../experience/00-experience-plan.md#experience-invariants))?
- **From:** [plans/07 §2 principle 4](../plans/07-design-system.md#2-principles), [X-5](01-pattern-board.md).

### 4. Native feel, our voice
Scrolling, back gestures, system keyboards and screen readers behave as each platform expects.
Containers follow the platform; cards, rails and the player are ours.
- **Test:** Would a daily user of this platform call any behaviour wrong? Would they recognise the product from a screenshot of the content area?
- **From:** [experience/00 principle 8](../experience/00-experience-plan.md#principles), [X-11](01-pattern-board.md).

### 5. Motion explains
Motion shows where something came from and where focus went.
If it explains nothing, remove it.
Every motion has a reduced version and fits the low-power TV budget.
- **Test:** Turn it off. Does anything become harder to follow? If not, cut it.
- **From:** [plans/07 §2 principle 6](../plans/07-design-system.md#2-principles).

### 6. Say what happened, in one sentence
Every error and quality change gets one plain sentence and one next action, at a level that matches the loss.
Technical detail stays one step away for those who want it.
- **Test:** Does it fit one sentence and one action? Are there no codes in the first line? Could a casual viewer act on it?
- **From:** [D-14, X-6](01-pattern-board.md), [D4](../docs/03-experience-deltas.md#delta-table), [notice levels](../experience/01-golden-path-tv.md#what-we-do-silently-and-what-we-tell-the-user).

### 7. Accessible by default
Contrast, text scaling, screen readers, captions and reduced motion are part of done.
- **Test:** Does it pass the [per-screen checklist](../experience/02-context-of-use-and-design-considerations.md#per-screen-checklist-run-once-per-screen-per-surface-class) items 19–23 on a real screen reader for that surface?
- **From:** [P10](../docs/01-user-roles-and-personas.md), [plans/07 §2 principle 7](../plans/07-design-system.md#2-principles).

### 8. Measured on real screens
TV decisions are checked on real TVs in a dim room, and speed is measured on the lowest device of each class.
A monitor or a simulator doesn't count as evidence for TV.
- **Test:** Which device, how far away, and on what date? If those are missing, the result is "not run".
- **From:** [plans/07 §2 principle 8](../plans/07-design-system.md#2-principles), [DR-48](../product/00-product-plan.md#120-decision-log).

## 2. What changed from plans/07 §2

**Draft, awaits Sean.** Recommendation: accept all three.

| Change | Reason | Alternative |
|---|---|---|
| "Dark first" folded into principle 1, alongside viewer control of the library | Plex's redesign shows navigation control is a design-system matter, and eight is the limit | Keep "Dark first" alone and drop principle 6 |
| "One value, one name" widened to include words | [EX-3](../experience/00-experience-plan.md#experience-invariants) already requires shared strings | Leave strings to the core plan |
| New principle 6, "Say what happened" | The product's main promise ([I-2](../product/00-product-plan.md#2-vision-and-intent)) wasn't in the design-system list | Leave it to product principles |

If accepted, [plans/07 §2](../plans/07-design-system.md#2-principles) needs updating to match. This draft doesn't edit it.

## 3. Conflicts and limits

- **Principle 8 can't be met right now.** There are no TVs in the lab, and none will be bought for now ([DR-48](../product/00-product-plan.md#120-decision-log)). Until there are, TV design results must read "not run" rather than "pass". This also holds up [DS-004](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name). **Decision for Sean:** can a TV already in the house count as a first real screen? **Recommendation:** yes, for early legibility checks, with the model recorded. It doesn't replace the wider device matrix.
- **Principle 1 meets one exception.** Light mode exists on handheld and desktop only.
- **Principle 2 meets one exception.** [Skip intro takes focus](../experience/01-golden-path-tv.md#gp-8--watching), the single allowed focus jump.
- **Principle 4 meets one exception.** Samsung's on-screen Return/Exit ([DR-33](../product/00-product-plan.md#124-tier-phase-and-surface-questions)) is still open.

## 4. How the lists relate

[product/00 §5](../product/00-product-plan.md#5-product-principles) settles scope. [experience/00](../experience/00-experience-plan.md#principles) settles flows. This page settles components and visual choices. When they clash, the product list wins.
