# AND-010: Application IDs and Play listing structure

_Status: **Structure accepted by Sean on 2026-11-09.** Final IDs wait on the product name (DR-03). Written 2026-11-04 by Claude._
_Ticket: [AND-010](../../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions). Register: [DR-27](../../product/00-product-plan.md#120-decision-log) requires an ID that fits both Fire OS and Vega. Due [CP-0.2](../../product/checkpoints.csv)._

## 1. The recommendation

Use one application ID, `<prefix>.PRODUCTNAME`, for phone, tablet, Android TV, Fire OS and Vega.
Use one Play listing, with a dedicated Android TV track that carries the separate TV build.
Give the `libre` build its own ID, `<prefix>.PRODUCTNAME.libre`.

**The name and prefix are placeholders.** `PRODUCTNAME` waits on [DR-03](../../product/00-product-plan.md#121-seans-original-five-plans00-3). `design.snds` was used in [the spikes](../../spikes/core-bindings/android/app/build.gradle.kts), and using it for real is Sean's call. **An application ID can't change after release** (long-standing Android rule; not re-read today, so verify).

**What remains before AND-010 is met.** Sean decides, and the IDs and listing structure are recorded in the plan. The final IDs can't be recorded until the name exists. The structure can be decided now.

## 2. What constrains the ID

| Rule | Effect | Source |
|---|---|---|
| Fire OS and Vega binaries in one listing **must use the same package name** | Fire OS's ID is also the Vega ID, permanently | [Amazon Vega docs](https://developer.amazon.com/docs/vega/0.24/app-submission) |
| Fire OS version codes and Vega build numbers are independent, and both must increase | Separate counters | Same |
| Google recommends one app for mobile and TV; separate apps can share a listing | Favours one ID | [Android TV docs](https://developer.android.com/training/tv/get-started/create) |
| Keeping the same package name for the TV app is "strongly recommended", and a dedicated TV track controls TV releases separately | One ID still allows a separate TV build | [Distribute to Android TV](https://developer.android.com/training/tv/publishing/distribute), [Play Help](https://support.google.com/googleplay/android-developer/answer/13295490) |
| The registered key is tied to the package name; a lost key can't register | Each ID is a long-lived asset | [Developer verification FAQ](https://developer.android.com/developer-verification/guides/faq) |
| If a package name is already in use, your key may not be eligible to claim it | Check the name before relying on it | Same |
| Form factors: "if a developer distributes apps on Google Play, their apps across all form factors must be registered" | TV is covered for Play apps | Same |
| Android IDs allow letters, digits and underscores, with no hyphens (**verify**); Apple's allow hyphens but no underscores (**verify**) | `PRODUCTNAME` uses lowercase letters and digits only, so one token works on both | [Apple plan](../../engineering/surfaces/apple-identifiers.md#2-bundle-ids) |

## 3. Options

### 3.1 IDs

| Option | For | Against |
|---|---|---|
| **One ID for all form factors; separate `libre`** (recommended) | Meets Amazon's rule; follows Google's advice; one listing, one set of ratings | The `app-tv` and `app-mobile` modules must not clash on Play (see §3.2) |
| Two IDs, `.player` and `.player.tv` (the [plans/06 §6.7 placeholder](../../plans/06-android.md#67-store-distribution-and-identity-signing-later-planned-now)) | Fully separate releases | Two Play listings; two sets of reviews; goes against [android-tv.md §3](../../engineering/surfaces/android-tv.md). **Vega would need to match the TV one** |

### 3.2 Play listing

| Option | For | Against |
|---|---|---|
| **One listing, a dedicated Android TV track, two bundles** (recommended) | Fits the two-module plan in [plans/06](../../plans/06-android.md); [lets TV and phone ship apart](https://support.google.com/googleplay/android-developer/answer/13295490) | Must meet the phone target API rule across the listing ([google-amazon.md §3.7](../../research/surfaces/google-amazon.md#37-store-and-distribution)); version codes need a scheme |
| One listing, one bundle for both | Simplest upload; a single artifact is Google's first preference | Forces TV and phone to ship together. TV ships in Phase 2, phone in Phase 3 |
| Two listings | Fully separate | As above |

Google's guidance says a first-time TV experience "must use an Android TV-enabled app bundle". How that sits with a separate TV build isn't fully clear from what I read (**verify in Play Console when the account exists**).

### 3.3 The full table

| Build | Store | ID | Flavour | Signing |
|---|---|---|---|---|
| Phone, tablet | Google Play | `<prefix>.PRODUCTNAME` | `standard` | [Signing plan](../../engineering/surfaces/android-signing.md) |
| Android TV, Google TV | Google Play, TV track | `<prefix>.PRODUCTNAME` | `standard` | Same |
| Fire OS TV | Amazon Appstore | `<prefix>.PRODUCTNAME` | `amazon` | Amazon re-signs |
| Vega OS | Amazon Appstore, same listing | `<prefix>.PRODUCTNAME` | n/a; React Native | Vega rules, not read |
| Fire tablets, if built ([AND-146](../../backlog/android.md)) | Amazon Appstore | `<prefix>.PRODUCTNAME` | `amazon` | Same as Fire OS |
| `libre` | Own repo ([AND-011](../../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions)) | `<prefix>.PRODUCTNAME.libre` | `libre` | Own key |
| Debug, internal | None | Suffix `.debug` | Any | Local |

**Why `libre` has its own ID.** Android won't update an app signed with a different key, so same-ID builds from two channels would collide on one device. Owners can also keep both. The cost is that moving between them loses local state.

**Not covered here.** Cast Developer Console app ID ([WEB-098](../../backlog/web.md)) and the Flathub ID ([DSK-094](../../backlog/desktop.md)). Flathub also needs a domain we control ([linux.md §3](../../engineering/surfaces/linux.md)), which is one more reason to settle the prefix on a domain we'll keep.

## 4. Things that depend on this

- [TVW-045](../../backlog/web.md): Vega submission and shared listing.
- [AND-012 plan](../../engineering/surfaces/android-signing.md): keys per ID.
- [AND-141](../../backlog/android.md): key registration.
- [AND-133](../../backlog/android.md): Engage application needs an app.
- Version code scheme: a proposal is needed once two bundles share one listing.

## 5. Open questions for Sean

1. Approve one ID, plus one listing with a TV track?
2. Is `<prefix>` `design.snds`, or a company or product domain? The listing can be transferred between accounts (**verify**), but the ID stays forever.
3. Approve `.libre` as a separate ID?

## 6. Conflicts to resolve (not edited)

| Where | Says | Problem |
|---|---|---|
| [plans/06 §6.7](../../plans/06-android.md#67-store-distribution-and-identity-signing-later-planned-now) | `.player` and `.player.tv` | Two IDs; Amazon rule and android-tv.md favour one |
| [plans/06 §6.7](../../plans/06-android.md#67-store-distribution-and-identity-signing-later-planned-now) | "F-Droid or our own repo" | [F-Droid requires every app to be free software](https://f-droid.org/docs/Inclusion_Policy/), and [DR-01](../../product/00-product-plan.md#120-decision-log) keeps first-party apps closed. So the main F-Droid repo is out. [AND-011](../../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) should say so |
| Flavour name `libre` | Suggests free software | The app is closed source under DR-01. It only means "no Play Services". Consider renaming it, for example `noplay`, before it reaches users |
| [fire-os.md §13](../../engineering/surfaces/fire-os.md) | App ID fixed in Phase 0 | IDs can't be final until the name is, and DR-03's final name is CP-1.3. CP-0.2 can fix only the structure |
| [AND-012](../../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) | Depends on AND-010 | Fine; the signing plan is written against placeholders |

## Sources

[Vega submission](https://developer.amazon.com/docs/vega/0.24/app-submission), [Android TV setup](https://developer.android.com/training/tv/get-started/create), [Distribute to Android TV](https://developer.android.com/training/tv/publishing/distribute), [Play form factor tracks](https://support.google.com/googleplay/android-developer/answer/13295490), [Developer verification FAQ](https://developer.android.com/developer-verification/guides/faq), [F-Droid Inclusion Policy](https://f-droid.org/docs/Inclusion_Policy/), all read 2026-11-04.
