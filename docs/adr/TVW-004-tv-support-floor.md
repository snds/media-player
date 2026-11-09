# TVW-004: TV support floor and fallback list

_Status: **Provisional: Claude's first stab on 2026-11-09, at Sean's request; Sean may refine.** Written 2026-11-04 by Claude. The floor stays provisional until a real 2021 TV runs the core._
_Ticket: [TVW-004](../../backlog/web.md#epic-tvw-e01--tv-web-foundations-and-spikes). Checkpoint: [CP-0.2](../../product/checkpoints.csv). Depends on: [TVW-001 engine table](../../research/surfaces/tv-web-engines.md). Related risk: [K-3](../../product/00-product-plan.md). Evidence: [core-wasm spike](../../spikes/core-wasm/RESULT.md)._

## 1. The recommendation

Keep the floor at **2021 for Samsung and LG**: Tizen 6.0 and webOS 6.
For Fire TV on Vega, set the floor by **OS version**, not by device.
Tell owners of older TVs plainly what else works, through the fallback list in section 5.

Treat the 2021 floor as **provisional until a real 2021 set has run the core**.
No TV has been tested yet, and none is available.
[K-3](../../product/00-product-plan.md) already names raising the floor as a response if the core is too heavy, so this draft states what would trigger that.

**What remains before TVW-004 is met.** Sean decides. The ticket asks for a published supported-models list, and section 4 is a list by OS and year, not by model number. See section 7.

## 2. What the evidence says

All engine numbers are from vendor pages, cited in the [engine table](../../research/surfaces/tv-web-engines.md).

| Year | Samsung | LG | What changes for us at this step |
|---|---|---|---|
| 2020 | Tizen 5.5, Chromium 69 | webOS 5, Chromium 68 | No bulk memory, class fields, `globalThis` or `Promise.allSettled` |
| **2021** | **Tizen 6.0, Chromium 76** | **webOS 6, Chromium 79** | Stable Rust loads with one flag; no `?.`, multi-value or SIMD |
| 2022 | Tizen 6.5, Chromium 85 | webOS 22, Chromium 87 | `?.`, `WeakRef`, multi-value; no SIMD |
| 2023 | Tizen 7.0, Chromium 94 | webOS 23, Chromium 94 | SIMD; OS upgrades start |

**What tests showed, on desktop Chromium only:**

- The spike's core loaded on Chromium 76 and 79 using the stable compiler with `-C target-cpu=mvp`.
- On Chromium 69 that same build failed. A build that also rebuilds Rust's standard library loaded, which needs a nightly-only compiler flag.
- Chromium 68 was not tested.

So 2020 is reachable for the core, but it costs a less supported build, and the JavaScript target falls further too.

**What the tests cannot show:** whether a 2021 set is fast enough. That is the real risk in this decision, and only a TV can answer it. See [RESULT.md](../../spikes/core-wasm/RESULT.md).

## 3. Options

| Option | For | Against |
|---|---|---|
| **A. 2021+** (recommended) | Matches the plans ([webos.md](../../engineering/surfaces/webos.md), [tizen.md](../../engineering/surfaces/tizen.md)), and Jellyfin's Samsung floor as reported in [smart-tv.md](../../research/surfaces/smart-tv.md). Stable compiler. | 2021 hardware is the performance risk and is unproven. Build target stays at Chromium 76, so no native `?.` or `WeakRef`, and no SIMD. |
| B. 2020+ | More TVs. | Needs a nightly-only compiler flag for Samsung, an untested Chromium 68, and an open forum report of WebAssembly failing on a webOS 5 TV. More transpiling and more lab sets for a two-member team. |
| C. 2022+ | Native modern JavaScript, which likely means a smaller bundle. Newer hardware. | Drops 2021 sets, which the plans promise. **No data on how many sets that is.** Still needs the same Rust flag, so it does not remove that work. |
| D. Vega only until a 2021 set is tested | Avoids a commitment that might not hold. | Delays the checkpoint with no new facts, because the lab buy is deferred (DR-48). |

## 4. Proposed supported list

This list is by OS version, because no vendor page gives a clean list of model numbers per floor.

| Platform | Supported | How the app knows at run time | Note |
|---|---|---|---|
| Samsung | Tizen 6.0 and later (2021+), with Chromium 76 or later | User agent, as Samsung's page lists each one | Only 2023+ can take OS upgrades; the key is the engine, not the year |
| LG | webOS 6 and later (2021+), with Chromium 79 or later | `webOS.deviceInfo` `sdkVersion`, plus user agent | Re:New sets may report a newer webOS than their year |
| Fire TV on Vega | The Vega OS version our SDK targets (OS 2.0 today) | Store `os-min` setting | Amazon's rule is per OS. On Stick HD 2026, HEVC hardware decoding is unavailable on OS 2.0 ([known issue](https://developer.amazon.com/docs/vega/2.0/vega-release-notes.html)) |
| Fire TV on Fire OS | Android app, not TV web | Android floor | Outside this ticket |

Samsung's store selects by **TV model group**, so the Samsung row turns into a group selection at submission ([TVW-044](../../backlog/web.md)).

## 5. Proposed fallback list

For TVs below the floor, the app does not exist on the store, so this list goes on the website and in help.

| You have | What we'd suggest | Status |
|---|---|---|
| Samsung or LG TV from 2020 or older | A streaming stick: Fire TV or a Google TV device | Both planned apps; depends on [plans/06](../../plans/06-android.md) |
| Any TV with Google Cast built in | Cast from the phone app | Depends on [WEB-100](../../backlog/web.md) |
| Any TV with AirPlay | AirPlay from an iPhone or iPad | Depends on Apple surface work |
| Any TV with a browser | **Not suggested.** Old TV browsers are not tested and will likely fail | Listed so nobody assumes it |
| Pre-2021 sets as native apps | A Lightning renderer ("Later") would not fix the WebAssembly or engine limits on its own | [TVW-090](../../backlog/web.md), not committed |

## 6. What would change this recommendation

These are proposed triggers, for Sean to accept or change.

1. **Raise the Samsung and LG floor to 2022** if the core fails CORE-097's limit (≤ 400 ms cold, ≤ 24 MB) on a 2021 lab set, and the [CORE-048](../../backlog/core.md) TypeScript port does not rescue it.
2. **Reconsider 2020** only if reach data shows a large audience there. We have none today.
3. **Revisit the JavaScript target** yearly. Each dropped year removes transpile and polyfill work.
4. **Set the Vega floor** when the Vega stick reports its engine. OS 2.0's Chromium version is not published.

## 7. Unknowns

1. **Reach by model year.** I found no vendor data on how many 2021 or 2020 sets remain in use. Any claim about lost audience would be a guess.
2. **Performance of a 2021 set.** This is the largest open item.
3. **Whether a vendor's Chromium fork matches desktop Chromium.** Every feature cell for a TV is inferred.
4. **Whether store review accepts a Rust WebAssembly module.** Samsung's docs name its own Emscripten SDK.
5. **A list of model numbers.** The acceptance wording says "supported-models list". Sean may accept a list by OS and year, or want model numbers filled in from the lab and store model groups.

## 8. Decision for Sean

Choose A, B, C or D. If A, also accept or change the triggers in section 6 and the list form in section 7, item 5.
