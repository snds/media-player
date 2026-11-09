# PGM-050: What the supporter licence unlocks

_Status: **Provisional: Claude's first stab on 2026-11-09, at Sean's request; Sean may refine.** A working assumption only, and counsel pending: nothing is sold. Written 2026-11-04 by Claude, who isn't a lawyer. [DR-49](../../product/00-product-plan.md#125-experience-and-server-journey-questions) stays open._
_Ticket: [PGM-050](../../backlog/program.md#pgm-e07--planning-set-v2-2026-10-29-product-tracking). Store text read 2026-11-04. Decided already: open core and a household supporter licence, nothing sold inside store apps at 1.0 ([DR-01, DR-02](../../product/00-product-plan.md#120-decision-log))._

## 1. The answer first

The register's recommendation holds on Apple's text, with one tightening.
"Paid features live on the server" isn't enough by itself.
**A paid feature is only low risk if someone could use all of it without opening a store app.**
Five candidates pass that test, and they're mostly admin tools and backups.
Anything a viewer sees or uses inside an Apple store app carries real risk under 3.1.1 and 3.1.3(b), so I'd hold those until counsel answers.

**The relay needs counsel first.** DR-02 already decided an optional at-cost relay, and people would use it through store apps. It's the highest-stakes item here, and it has no clean Apple exception.

**What remains before PGM-050 is met.** The ticket says "counsel confirms". That hasn't happened and isn't something Claude can provide. Sean also has to approve the list.

## 2. What the rules say

### 2.1 Apple

Text from the [App Review Guidelines](https://developer.apple.com/app-store/review/guidelines/), with no date shown on the page.

| Rule | Text | Plain meaning for us |
|---|---|---|
| **3.1.1** | "If you want to unlock features or functionality within your app… you must use in-app purchase. Apps may not use their own mechanisms to unlock content or functionality, such as license keys…" | An app can't check our licence to switch on an in-app feature |
| **3.1.3(b)** | "Apps that operate across multiple platforms may allow users to access content, subscriptions, or features they have acquired in your app on other platforms or your web site… provided those items are also available as in-app purchases within the app." | If a web-bought feature is reachable in the app, Apple can expect it to be on sale in-app too |
| **3.1.3** (intro) | Apps in this section "cannot, within the app, encourage users to use a purchasing method other than in-app purchase, except for apps on the United States storefront and as set forth in 3.1.1(a) and 3.1.3(a)." | No "buy on our site" prompt outside the US |
| **3.1.3(a)** | Reader apps "may allow a user to access previously purchased content or content subscriptions (specifically: magazines, newspapers, books, audio, music, and video)." | About content, not feature unlocks. It doesn't fit, as [apple.md §8.6](../../research/surfaces/apple.md#86-payments-only-if-the-business-model-includes-paid-features) also says |
| **3.1.3(e)** | Goods and services "consumed outside of the app" must use other payment methods | May cover server work, or may mean physical services only. **Question for counsel** |
| **3.1.3(f)** | Free apps "acting as a stand-alone companion to a paid web-based tool for VoIP, Cloud Storage, Email Services, or Web Hosting do not need to use in-app purchase, provided there is no purchasing inside the app, or calls to action for purchase outside of the app." | The nearest fit for a relay, but a relay isn't obviously any of those four |

### 2.2 Google Play

From the [Payments policy](https://support.google.com/googleplay/android-developer/answer/9858738) and its [help article](https://support.google.com/googleplay/android-developer/answer/10281818). No dates shown.

| Rule | Text | Plain meaning for us |
|---|---|---|
| Billing required | "Play-distributed apps requiring or accepting payment for access to in-app features or services" must use Play billing. Examples include "new features not available in the free version" and "cloud software and services" | Same line as Apple's for anything sold in the app |
| **Consumption-only** | "Google Play allows any app to be consumption-only, even if it is part of a paid service." | A helpful carve-out that Apple has no match for |
| Outside the app | "Digital goods consumed only outside a Play-distributed app" don't require Play billing | Pure server tools are fine |
| No steering | "apps may not lead users to a payment method other than Google Play's billing system", including in-app buttons, links and sign-up flows | No purchase link in the app, except through enrolled programmes |
| Information | Consumption-only services may give "additional information about purchasing options without direct links" | Softer than Apple's rule, per the help article |
| US and regional | Enrolled programmes allow other billing or links, with fees and reporting ([google-amazon.md §10](../../research/surfaces/google-amazon.md#10-payments-google-after-epic-v-google)) | Not needed if we sell nothing in-app. Settlement status is marked verify there |

### 2.3 Other stores

| Store | Rule | Source |
|---|---|---|
| Amazon Appstore | Digital content sold in an app must use Amazon's In-App Purchasing, and you may not direct customers to other payment methods. One Amazon blog says an app that sells outside IAP will be rejected | [Amazon monetization policy](https://developer.amazon.com/docs/policy-center/monetization.html), [IAP FAQ](https://developer.amazon.com/docs/in-app-purchasing/iap-faqs.html). Read only as search summaries; **verify** |
| Samsung, LG | Stay free with no in-app purchase. LG billing rules unconfirmed | [smart-tv.md §B.4](../../research/surfaces/smart-tv.md), [webos.md](../../engineering/surfaces/webos.md) |

**Apple is the tightest rule, so it sets the bar.** Amazon may be equally strict on steering.

### 2.4 What others do

Public sources, not proof that any approach is allowed:

- **Emby:** the store app is free to browse; a one-time in-app purchase or Emby Premiere unlocks playback, and Premiere is linked to the server. Its App Store listing shows in-app subscriptions ([App Store](https://apps.apple.com/us/app/emby/id992180193), [Emby forum](https://emby.media/community/topic/82052-app-unlock-restricted-to-device-or-server)).
- **Plex:** an in-app unlock or a Plex Pass tied to the account, also with in-app options ([Plex support](https://support.plex.tv/articles/205556278-unlocking-or-activating-plex-for-ios/)).

**Both seem to pair outside purchase with in-app purchase**, which is how 3.1.3(b) reads. This suggests that "no in-app purchase, but server unlocks affect the app" has less precedent than the register assumes. I didn't find an example of it. This doesn't prove none exists.

## 3. What this means for the design

Three plan items are in tension with DR-49's recommendation.

| Item | Today | Problem |
|---|---|---|
| [core/01 §5.3 rule 4](../../engineering/core/01-app-core.md#53-the-stremio-lesson-applied) | "Paid features, if any, are flags inside the core" | A flag in a store app that turns on a paid feature looks like "their own mechanisms to unlock content or functionality" (3.1.1) |
| [core/01 §7.1](../../engineering/core/01-app-core.md#71-feature-flags) | Server features turn modules on and off in the app | Fine for "the server has music". Not fine if the server sends "this household paid" |
| [core/05 §3.14](../../engineering/core/05-surface-adapter-contract.md#314-entitlements) and [macos.md §5](../../engineering/surfaces/macos.md) | `Entitlements` and "a separate licence path" | Keep the default of "nothing to buy", and add no licence path to any app |

**Proposed design rules (for counsel to test):**

1. The licence is checked only by the server ([CLD-080](../../backlog/cloud.md), [CLD-081](../../backlog/cloud.md)). No app ever reads it.
2. Store apps show no locked items, no upsell, no prices and no mention of the licence.
3. A store app behaves the same on a licensed and an unlicensed server, unless counsel clears a specific feature.
4. Admin features live in the web console, not in store apps. The console is on the browser surface, where buying is allowed without a store cut ([web.md](../../engineering/surfaces/web.md)).
5. Charter items are never candidates: playback, transcoding, local and remote access, sharing, and downloads ([major-players §4](../../research/competitive/major-players.md#sustainable-model-options-for-us-options-not-a-decision), [PGM-004](../../backlog/program.md#pgm-e01--decisions-that-shape-scope)).

## 4. Candidate features, checked

**No list existed**, so I assembled this one from later-phase items in [the roadmap and backlog](../../product/01-roadmap.md). Each is a candidate, not a proposal to sell it. "Risk" is my reading of the text, not legal advice.

| # | Candidate | Where it runs | Apple 3.1.1 | Apple 3.1.3(b) | Play | Risk | Recommendation |
|---|---|---|---|---|---|---|---|
| 1 | Metadata power tools ([roadmap Phase 6](../../plans/00-program-plan.md#4-phases)) | Web console only | Not in the app | Results are just library data | Consumed outside the app | **Low** | Keep; **counsel confirms** |
| 2 | Encrypted watch-state backup ([CLD-061](../../backlog/cloud.md)) | Server to cloud | Not in the app | Nothing to acquire in-app | Outside the app | **Low** | Keep; counsel confirms |
| 3 | Supporter-only early server builds | Server installers | No app involved | None | None | **Low** | Keep; counsel confirms. Must not hold back security fixes (assumption) |
| 4 | Server health history and extra admin reports (assumption; extends [SRV-150](../../backlog/server.md)) | Web console | Not in the app | Nothing | Outside the app | **Low** | Keep, **unless** it pushes to phones (see 9) |
| 5 | A thank-you badge in the web console or community (assumption) | Web only | Not in the app | Nothing | None | **Low** | Keep; must not appear in store apps |
| 6 | Federation between servers ([CLD-060](../../backlog/cloud.md)) | Server to server; the shared library then appears in apps | **Arguable.** The app shows more content, with no app code unlocked | **Arguable.** A "feature acquired on your web site", reached through the app | Likely consumption-only | **Medium** | Hold for counsel |
| 7 | Paid server plugins ([SRV-E13](../../backlog/server.md), [PGM-015](../../backlog/program.md#pgm-e02--legal-and-licensing)) | Server, some surfacing in apps | Depends on the plugin | Depends on the plugin | Depends on the plugin | **Medium** | Hold. Plugins are also first on the [cut list](../../product/01-roadmap.md#6-cut-list-if-the-date-is-at-risk) |
| 8 | Sonic radio ([SRV-215](../../backlog/server.md)) | Computed on the server; used in the player | **High.** Viewers use a visibly different feature in the app | **High** | Consumption-only may cover it | **High** on Apple | Hold; prefer free or IAP |
| 9 | Push alerts ([CLD-050](../../backlog/cloud.md), [AND-149](../../backlog/android.md)) | Cloud to app | **High.** App behaviour changes | **High.** | "Cloud software and services" is named | **High** | Don't sell. Keep any push free, or at cost inside the relay question |
| 10 | Watch together ([roadmap Phase 6](../../plans/00-program-plan.md#4-phases)) | In the apps | **High.** Plainly a feature in the app | **High** | In-app feature, billing required if sold | **High** | Not a licence candidate without in-app purchase |
| 11 | Standalone music app at 1.1 ([PGM-003 draft](PGM-003-music-v1.md)) | A store app | **High** if unlocked by licence | **High** | Billing required | **High** | Keep free, or use in-app purchase. Needs a DR-02 change |
| 12 | **Optional relay above the free allowance** ([DR-02](../../product/00-product-plan.md#120-decision-log), [CLD-043](../../backlog/cloud.md)) | Cloud, used by apps | **Unclear.** The app doesn't unlock anything, as it just connects, yet the service bought on the web is used in the app | **Unclear.** Could read as a "subscription" acquired on our site | "Cloud software and services" is named, but consumption-only and "manage… but don't provide access" may help | **High stakes, unclear** | **First question for counsel.** See §5 |

**Not candidates (charter):** hardware transcoding, remote access to your own media, sharing, downloads, playback formats.

## 5. Questions for counsel

1. **Relay:** a household buys relay capacity on our website, and their iPhone app connects through it with no purchase, prompt or mention in the app. Does this need in-app purchase under 3.1.1 or 3.1.3(b)? Does 3.1.3(f) apply?
2. **Server-side features:** does a feature that runs on the owner's server, and only changes what data a store app receives, count as "unlocking features or functionality within your app"?
3. **3.1.3(e):** does server work bought on the web count as a service "consumed outside of the app"?
4. **Charter wording:** can a public charter describe the licence on our website if the app stays silent? Apple's 3.1.3 allows communications outside the app, and Play's rule covers in-app and the listing.
5. **Regions:** are the US link rules ([apple.md §8.6](../../research/surfaces/apple.md#86-payments-only-if-the-business-model-includes-paid-features)) worth using at all, given the fee is undecided?
6. **Amazon and TV stores:** is the same structure safe under Amazon's policy?
7. **Store-review risk versus legal risk:** Guidelines are enforced by reviewers, so counsel's view won't guarantee approval. What fallback do we hold if Apple asks for in-app purchase? Options are in-app purchase later (`Entitlements` exists for this) or removing the feature's effect from apps.

## 6. Options for Sean

| Option | Revenue potential | Store risk | Fits DR-02? |
|---|---|---|---|
| **A. Only low-risk items at 1.0; hold the rest for counsel** (recommended) | Thin. Five admin-side extras may not feel like much to a household | Low | Yes |
| B. Add medium items | More | Medium | Yes |
| C. Offer in-app purchase as well as the licence | Most, and matches what Plex and Emby seem to do | Low on rules; 15–30% cost (rates: **verify**) | **No.** Reverses "nothing sold in-app at 1.0", and pulls `Entitlements` into the critical path |
| D. Apps unlock nothing and no paid extras at 1.0 | None from the licence; donation-like support only | Lowest | Partly |

**Commercial warning.** Options A and D leave a licence that buys little a viewer can see. [major-players §4](../../research/competitive/major-players.md#sustainable-model-options-for-us-options-not-a-decision) names "must keep shipping visible extras" as this model's weakness, and store rules squeeze exactly those extras. This doesn't reverse DR-02, but Sean should weigh it.

## 7. Conflicts and proposals (not edited)

| Where | Problem | Proposal |
|---|---|---|
| [core/01 §5.3 rule 4](../../engineering/core/01-app-core.md#53-the-stremio-lesson-applied) | See §3 | Change to "paid features live on the server, and apps hold no paid flags" |
| [CLD-E09](../../backlog/cloud.md) "only if the business model needs them", P2, Phase 5 | DR-02 now says it does need them | Raise priority, and remove "only if" |
| [AND-013](../../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions), [APL-010](../../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) | Pricing implications | Close AND-013 as "deferred, none at 1.0" once DR-49 closes |
| [DR-49 row](../../product/00-product-plan.md#125-experience-and-server-journey-questions) | Says 3.1.3(b) "requires web-bought features to also be sold in-app" | Correct per the text, but add the relay as an explicit sub-question |
| [roadmap CP-0.2 exit](../../product/01-roadmap.md#cp-02--scope-decisions) | Leaves out DR-49 although [§12.6](../../product/00-product-plan.md#126-decisions-by-deadline) includes it | Add it |

**Proposed ticket:** "Counsel review of licence and relay under store rules", linked to PGM-050. PGM-010's scope is LGPL only, so no ticket pays for this question today.
