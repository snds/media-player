# AND-008: Minimum Android SDK for mobile and TV

_Status: **Accepted by Sean on 2026-11-09** (API 28 everywhere). Written 2026-11-04 by Claude._
_Ticket: [AND-008](../../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions). Register: [DR-19 / E10](../../product/00-product-plan.md#123-engineering-decisions-e1e16), decide by CP-0.2._

## 1. The recommendation

Set `minSdk` to API 28 (Android 9) on phone, tablet, Android TV and Fire OS.
Keep one floor everywhere, because Fire OS 7 is API 28 exactly and one floor means one set of code paths.
API 28 reached about 95% of active Android devices in Google's last data.
**No public share data exists for TV**, so the TV half of this decision rests on reasoning, not on numbers.

**What remains before AND-008 is met.** Sean decides. The ticket asks for "device-share data": phone data is below, and TV data needs a Play Console account, which needs [AND-006](../../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) and a legal entity.

## 2. Device-share data

### 2.1 Phones and tablets

| Android | API | Share, 1 Dec 2025 | Reach if this is `minSdk` (my addition) |
|---|---|---|---|
| 16 | 36 | 7.5% | — |
| 15 | 35 | 19.3% | — |
| 14 | 34 | 17.2% | — |
| 13 | 33 | 13.9% | — |
| 12 | 31–32 | 11.4% | — |
| 11 | 30 | 13.7% | About 83% |
| 10 | 29 | 7.8% | About 91% |
| **9** | **28** | **4.5%** | **About 95%** |
| 8.1 | 27 | 2.3% | About 98% |
| 8 | 26 | 0.8% | About 98% |

- Source for shares: [9to5Google, 30 Jan 2026](https://9to5google.com/2026/01/30/android-16-is-on-7-5-of-devices-in-latest-distribution-numbers-update/), reporting Google's Android Studio data. Reach figures are my own running total, and rounding leaves about 0.4% unaccounted for.
- A newer third-party copy says 97.0% for API 28, 99.0% for API 26, 93.9% for API 29, 88.2% for API 30 and 77.7% for API 31 ([Composables chart](https://composables.com/android-distribution-chart), updated 1 Oct 2026, says its source is Google's servers). **Unverified: I couldn't confirm it against Google directly.** Both sources tell the same story.
- These figures predate Android 17 (API 37), which went stable on 16 Jun 2026 ([google-amazon.md §1.1](../../research/surfaces/google-amazon.md#11-reach)).
- [Google's own dashboard page](https://developer.android.com/about/dashboards) now points developers to Play Console's "Reach and devices", which needs an account.

### 2.2 TV

| Question | Answer | Source |
|---|---|---|
| Share by Android TV version | **No public data found. Unverified either way** | My search, 2026-11-04 |
| Total active devices | More than 300 million, Google TV and Android TV together | [google-amazon.md §3.1](../../research/surfaces/google-amazon.md#31-reach) |
| Google's rule | `minSdkVersion` 31 or lower required for TV | [google-amazon.md §3.1](../../research/surfaces/google-amazon.md#31-reach) (TV-PS) |
| Fire OS 7 | API 28: Stick 3rd gen, Stick Lite, Cube 3rd gen | [Amazon, via fire-os.md §2](../../engineering/surfaces/fire-os.md) |
| Fire OS 8 | API 29/30: 4K Max 2nd gen, 4K Plus | Same |
| Fire OS 6 | API 25, dropped at any floor above 25 | [fire-os.md §2](../../engineering/surfaces/fire-os.md) |

**What we can't say.** How many Android TV sets still run Android 8 (API 26–27). I'd expect few, and the plan calls this a "verify" too ([android-tv.md §2](../../engineering/surfaces/android-tv.md)). The first real number arrives when Play Console's Reach and devices page is available.

### 2.3 Library floors

These limit how low we can go, and none blocks API 28.

| Library | Floor | Source |
|---|---|---|
| Media3 1.11.1 (stable, 10 Sep 2026) | `minSdk` 23 since 1.9.0 | [Media3 releases](https://developer.android.com/jetpack/androidx/releases/media3) |
| Media3 1.12.0-alpha01 (21 Oct 2026) | Raises to 24 | Same |
| The spike's app | Built with `minSdk` 28, `targetSdk` 36, compile SDK 37 | [build.gradle.kts](../../spikes/core-bindings/android/app/build.gradle.kts) |

## 3. Options

| Option | Reach (phones) | For | Against |
|---|---|---|---|
| **API 28 everywhere** (recommended) | About 95% | Matches Fire OS 7; one floor; v3 signature rotation exists from Android 9 ([AOSP](https://source.android.com/docs/security/features/apksigning/v3)), which [the signing plan](../../engineering/surfaces/android-signing.md) uses | Drops Android 8 TVs; unmeasured |
| API 26 on TV, 28 on phone (the [ticket's text](../../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions)) | Same for phones | Keeps older sets | Two floors. Fire OS gains nothing, as it has no API 26–27 branch in the table |
| API 29 or 30 everywhere | About 91% or 83% | Simpler scoped storage and service code ([google-amazon.md §1.1](../../research/surfaces/google-amazon.md#11-reach)) | Drops Fire OS 7, which is the cheapest Fire TV reference ([fire-os.md §2](../../engineering/surfaces/fire-os.md)). Two-floor risk returns |

## 4. What this decision doesn't cover

| Topic | Owner | Current position |
|---|---|---|
| `targetSdk` | [android-mobile.md §2](../../engineering/surfaces/android-mobile.md) | API 36 now, API 37 by Aug 2027, with local-network permission work in [AND-134](../../backlog/android.md) |
| 32-bit and 16 KB rules | [AND-009](../../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) | Both ABIs, 16 KB aligned. 32-bit hasn't run on any device ([spike](../../spikes/core-bindings/RESULT.md)) |
| App IDs | [AND-010 draft](AND-010-app-ids.md) | Separate |

## 5. Conflicts to resolve (not edited)

| Where | Says | Problem |
|---|---|---|
| [AND-008 acceptance](../../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) | "proposal: TV API 26" | [engineering/00 C2](../../engineering/00-engineering-plan.md#9-changes-to-existing-plans), DR-19 and [checkpoints.csv](../../product/checkpoints.csv) CP-0.2 all say 28 |
| [plans/00 §2](../../plans/00-program-plan.md#2-the-apps-we-will-build) | "Android 8+ (TV)" | C2 already replaces this, not yet edited |
| [google-amazon.md §3.1](../../research/surfaces/google-amazon.md#31-reach) | "The plan's API 26 is fine" | Written before E10 settled on 28; still true as a fact, no longer the plan |

**Proposed ticket:** "Re-check TV floor in Play Console Reach and devices once the account exists", tied to AND-006. If Android 8 TV share is high, reopen this.

## Sources

[9to5Google](https://9to5google.com/2026/01/30/android-16-is-on-7-5-of-devices-in-latest-distribution-numbers-update/), [Composables chart](https://composables.com/android-distribution-chart) (third party), [Android dashboards](https://developer.android.com/about/dashboards), [Media3 releases](https://developer.android.com/jetpack/androidx/releases/media3), [AOSP v3 signing](https://source.android.com/docs/security/features/apksigning/v3), and [research/surfaces/google-amazon.md](../../research/surfaces/google-amazon.md).
