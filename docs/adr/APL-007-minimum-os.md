# APL-007: Minimum OS versions on Apple

_Status: **Accepted by Sean on 2026-11-09**, with Sean's rule: support the current major OS and the one before it, reviewed each September. Today that is 26 on iOS, iPadOS, tvOS and macOS (Apple silicon); tvOS is reviewed again at the Phase 2 TV gate. Written 2026-11-04 by Claude._
_Ticket: [APL-007](../../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions). Register: [DR-19 / E10](../../product/00-product-plan.md#123-engineering-decisions-e1e16), decide by CP-0.2. Related: [APL-008](../../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions)._

## 1. The recommendation

Set iOS 26, iPadOS 26 and macOS 26 on Apple silicon as the floors.
For tvOS there is a real choice that the plans missed, and it needs Sean's call.
**tvOS 26 still runs on Apple TV HD**, so a tvOS 26 floor doesn't drop that box.
My recommendation is tvOS 26 now, with the floor reviewed at the Phase 2 TV gate, once a real rail screen can be tested.
Set the floor as low as the plan needs today, because raising it later is cheap and lowering it isn't useful.

**What remains before APL-007 is met.** Sean decides, and the decision is recorded in the plan. The ticket also asks for device-share data. Apple's data is below, but **no share data exists for tvOS or macOS from any source I'd trust**.

## 2. The finding that changes the plan

Four documents say a floor of 26 drops Apple TV HD:

- [engineering/00 C1](../../engineering/00-engineering-plan.md#9-changes-to-existing-plans): "Close APL-008 as 'No'".
- [tvos.md §2](../../engineering/surfaces/tvos.md): "Dropped: Apple TV HD (A8). tvOS 27 dropped it."
- [research/surfaces/apple.md §3.1](../../research/surfaces/apple.md#31-reach-and-hardware): "now settled: no".
- [product/checkpoints.csv](../../product/checkpoints.csv), CP-0.2: "Apple OS floor set to 26; Apple TV HD dropped".

But dropping a box in tvOS 27 only stops it updating past 26.
MacRumors lists Apple TV HD and Apple TV 4K (1st gen) as compatible with tvOS 26, and Apple gives the 2nd-gen 4K as the tvOS 27 floor ([MacRumors, Sep 2026](https://www.macrumors.com/2026/09/15/tvos-27-compatible-apple-tv-models/), [9to5Mac, Jun 2026](https://9to5mac.com/2026/06/08/tvos-27-drops-support-for-two-apple-tv-models/)).
So **a tvOS 26 floor keeps both old boxes in scope**: A8 at 1080p with no HDR, and A10X.

I found no App Store setting that blocks one chip on tvOS while keeping a floor of 26 (unverified; check `UIRequiredDeviceCapabilities` for tvOS).

## 3. Device-share data

| Platform | Figure | Date | Source | Trust |
|---|---|---|---|---|
| iOS | iOS 26 on **79%** of all iPhones; **86%** of iPhones from the last four years | 7 Jun 2026 | [Apple](https://developer.apple.com/support/app-store/) | High, but 5 months old, and counts only devices that used the App Store that day |
| iPadOS | iPadOS 26 on **68%** of all iPads; **79%** of iPads from the last four years | 7 Jun 2026 | [Apple](https://developer.apple.com/support/app-store/) | Same |
| iOS, by version | iOS 26.6 at 56.35%, iOS 27 at 2.41% | Sep 2026 | [StatCounter](https://gs.statcounter.com/ios-version-market-share/), via search snippet | **Low. Unverified.** It has misread iOS 26 versions before, as [MacRumors reported](https://www.macrumors.com/2026/01/08/ios-26-shows-unusually-slow-adoption/) |
| tvOS | **No data.** Apple publishes none | — | [apple.md §3.1](../../research/surfaces/apple.md#31-reach-and-hardware) | Unknown |
| macOS | **No usable data.** StatCounter's worldwide page shows Catalina at 53%, an artefact of Apple's fixed browser version string | Jul 2026 | [StatCounter](https://gs.statcounter.com/macos-version-market-share), via search snippet | **Not usable** |

Apple's page has no iOS 27 figure yet. Apple's numbers for iOS 26 also can't say how many devices run 26 **or later** today.

### What each floor covers

| Floor | Hardware floor | Excludes | Source |
|---|---|---|---|
| iOS 26 | iPhone 11, SE 2nd gen and later; same list as iOS 27 | iPhone XS, XR and older | [apple.md §1.1](../../research/surfaces/apple.md#11-reach) |
| iPadOS 26 | List not checked here (**verify**) | — | [apple.md §2.1](../../research/surfaces/apple.md#21-reach) marks it unverified too |
| tvOS 26 | Apple TV HD and all 4K models | Nothing still sold or recently sold | Above |
| tvOS 27 | Apple TV 4K 2nd gen and later | Apple TV HD, 4K 1st gen | Above |
| macOS 26, Apple silicon | M1 and later | All Intel Macs, including those that can run macOS 26 | [apple.md §4.1](../../research/surfaces/apple.md#41-reach) |

## 4. Options

### 4.1 iOS and iPadOS

| Option | For | Against |
|---|---|---|
| **iOS and iPadOS 26** (recommended) | Same hardware as iOS 27; SwiftUI and Liquid Glass without fallbacks; matches [ios.md](../../engineering/surfaces/ios.md) | About 21% of iPhones and 32% of iPads weren't on 26 in June 2026, and that gap shrinks by 1.0 |
| iOS 18 | Wider reach today | Two sets of SwiftUI behaviour for a two-member team |
| iOS 17, today's text in [plans/00 §2](../../plans/00-program-plan.md#2-the-apps-we-will-build) | Widest | Stale; engineering/00 C1 already replaces it |

### 4.2 tvOS

| Option | For | Against |
|---|---|---|
| **tvOS 26, review at CP-2.2** (recommended) | Keeps A10X 4K owners; no decision needed before a test can inform it; [tvos.md §2](../../engineering/surfaces/tvos.md) already chose 26 | **Apple TV HD can install it**, so it must play, or fail honestly, on A8 with no HDR. Needs a device we don't have ([DR-48](../../product/00-product-plan.md#125-experience-and-server-journey-questions)) |
| tvOS 27 | Really drops A8 and A10X; matches what the plans meant; one less lab device; no test burden | Loses all first-gen 4K owners, who still have Dolby Vision hardware. Owners of those boxes are plausible early users (assumption) |
| tvOS 26, block A8 by device capability | Keeps A10X, drops A8 | Mechanism unverified |

**Why not decide tvOS 27 today.** The roadmap's old 1.0 date no longer applies ([DR-47](../../product/00-product-plan.md#120-decision-log)). The tvOS beta comes later, and raising the floor before it costs nothing.

### 4.3 macOS

| Option | For | Against |
|---|---|---|
| **macOS 26, Apple silicon only** (recommended) | Matches [macos.md §2](../../engineering/surfaces/macos.md); arm64 build only; the spike already built with a macOS 26 target | Intel Macs that run macOS 26 are excluded, though macOS 26 was their last release |
| macOS 15 | [engineering/00 §5](../../engineering/00-engineering-plan.md#5-surfaces-tiers-and-ui-tech-families) leaves "or 15, verify" open | Different SwiftUI; would need real need to justify it |

## 5. Consequences if accepted

- `APL-008` can't close as a plain "No" under a tvOS 26 floor, and its ticket also asks for a performance test. See §6.
- The floor device for iOS testing becomes iPhone 11 (A13), per [ios.md §11](../../engineering/surfaces/ios.md).
- Apple raises required Xcode and SDK versions every spring (**verify date**, per [tvos.md §3](../../engineering/surfaces/tvos.md)). That is separate from this floor.
- The floor should be reviewed once more before 1.0, because the 1.0 date is now unknown.

## 6. Conflicts to resolve (not edited)

| Where | Says | Problem |
|---|---|---|
| [APL-008](../../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) vs [engineering/00 C1](../../engineering/00-engineering-plan.md#9-changes-to-existing-plans) | Ticket needs a prototype rail test; C1 says just close it | The premise is wrong, as §2 shows |
| [checkpoints.csv](../../product/checkpoints.csv) CP-0.2 | "Apple OS floor set to 26; Apple TV HD dropped" | Both can only be true with a further mechanism |
| [plans/00 §2](../../plans/00-program-plan.md#2-the-apps-we-will-build) | Floors of 17+ and macOS 14+ | Stale; C1 already notes this |
| [tvos.md §2](../../engineering/surfaces/tvos.md) | "Covers Apple TV 4K 2nd gen and later (and the 1st gen 4K…)" | Leaves out Apple TV HD |

**Proposed ticket:** "Decide tvOS floor at CP-2.2 with a rail test on A10X, and on A8 if kept". It replaces APL-008's current wording.

## Sources

[Apple App Store support page](https://developer.apple.com/support/app-store/), [MacRumors](https://www.macrumors.com/2026/09/15/tvos-27-compatible-apple-tv-models/), [9to5Mac](https://9to5mac.com/2026/06/08/tvos-27-drops-support-for-two-apple-tv-models/), [StatCounter iOS](https://gs.statcounter.com/ios-version-market-share/), [StatCounter macOS](https://gs.statcounter.com/macos-version-market-share), and [research/surfaces/apple.md](../../research/surfaces/apple.md).
