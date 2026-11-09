# Android signing keys and secrets

_Status: **Accepted by Sean on 2026-11-09.** Where Sean stores the keys (§4) is decided when the keys are made. Written 2026-11-04 by Claude. No key exists yet._
_Ticket: [AND-012](../../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions). IDs from the [AND-010 draft](../../docs/adr/AND-010-app-ids.md). Related: [AND-141](../../backlog/android.md), [AND-118](../../backlog/android.md)._

## 1. The answer first

Let Google hold the Play signing key, because a lost Google-held key isn't our disaster.
Keep two keys ourselves: a Play upload key, and a `libre` signing key.
Amazon needs no key of its own to protect, because it replaces our signature with its own.
**The `libre` key is the only one whose loss can't be repaired, so it gets the most care.**

Sean creates and holds every key. Claude never sees a key, a password or a token, and CI doesn't sign anything until a secure signing step exists.

**What remains before AND-012 is met.** The ticket needs a plan covering Play App Signing, the Amazon key, the libre key, storage and rotation. This covers all five. The storage choice in §4 is Sean's call, and two facts need checking in a real console (§7).

## 2. Keys and secrets

| Item | Used for | Who holds it | If lost | Source |
|---|---|---|---|---|
| **Play app signing key** | Signs what users install from Play | Google. Choose "Google generates" at setup | Not our loss to fix. Google's page doesn't discuss a lost Google-held key (**verify**) | [Play App Signing](https://support.google.com/googleplay/android-developer/answer/9842756) |
| **Play upload key** | Signs bundles sent to Google | Sean | **Recoverable:** Google can reset it after a request in Play Console | Same |
| **Amazon signing** | Amazon removes our signature and applies one of its own, unique to our account and the same across its apps | Amazon | Nothing to recover. Upload still needs a release signature | [Amazon docs](https://developer.amazon.com/docs/video-skills-fire-tv-apps/sign-your-app-and-configure-security-profile.html) (old page; **verify**) |
| **Amazon upload key** | Signs builds we send to Amazon | Sean; a separate key, as in [plans/06 §6.7](../../plans/06-android.md#67-store-distribution-and-identity-signing-later-planned-now) | Low risk, on the point above. Must use APK Signature Scheme v2 for Fire OS 8 ([Amazon](https://developer.amazon.com/docs/fire-tv/fire-os-8.html)) | Same |
| **`libre` signing key** | Signs what users install from our repo | Sean | **Not recoverable.** No updates reach existing installs, and "you won't be able to register your packages" | [Developer verification FAQ](https://developer.android.com/developer-verification/guides/faq) |
| Keystore passwords | Unlock the three keys above | Sean | Same as losing the key | — |
| Play service account file | Automated uploads ([AND-118](../../backlog/android.md)) | CI secret, once CI exists | Revoke and reissue | Assumption |
| Amazon App Submission API credentials | Automated uploads ([AND-119](../../backlog/android.md)) | CI secret | Revoke and reissue | Assumption; API not read |
| Android Developer Console account | Registers `libre` ($25) | Sean | Account recovery | [google-amazon.md §1.7](../../research/surfaces/google-amazon.md#17-store-and-distribution-google-play) |

**Vega isn't covered.** Its signing rules weren't read for this plan. [vega-os.md](vega-os.md) and [TVW-045](../../backlog/web.md) should add them.

## 3. Rules

1. **No key, password or token in the repo.** Ever. That includes `gradle.properties` and CI logs. Add a secret scanner to CI (proposed ticket, §8).
2. **Sean creates keys on his own machine.** Claude writes the commands, but never runs them on real keys and never reads the output.
3. **Three separate keys.** One leak then exposes one channel only.
4. **Builds are unsigned or debug-signed until a release.** Release signing is a separate, deliberate step.
5. **Use Play App Signing with a Google-generated key.** New apps are enrolled automatically ([Play Help](https://support.google.com/googleplay/android-developer/answer/9842756)). This also registers the package for developer verification automatically ([FAQ](https://developer.android.com/developer-verification/guides/faq)).
6. **Keep a written key inventory.** Fingerprints only, kept in the workspace: which key, which package, created when, stored where. Fingerprints aren't secret, and this makes rotation and API registration simple.

## 4. Where keys are stored: Sean's call

[plans/06 §6.7](../../plans/06-android.md#67-store-distribution-and-identity-signing-later-planned-now) says "a hardware-backed secret store". No device or service is named, and [DR-48](../../product/00-product-plan.md#120-decision-log) says no funds for now.

| Option | Cost | For | Against |
|---|---|---|---|
| **Password manager vault, plus one encrypted offline copy** (recommended for now) | Existing subscription, if Sean has one (assumption) | Works today; no new purchase; survives a lost laptop | Not hardware-backed, so it doesn't meet the plan's wording. A plan edit or waiver is needed |
| Hardware token such as a YubiKey, two units | Not priced | Meets the wording; key can't be copied off | Purchase; `libre` key must be generated so that a backup exists; workflow needs testing |
| Cloud key service (a Cloud KMS) | Monthly, not priced | Works with CI; audit log | Sets up an account and billing; a [`rotateAppSigningKey`](https://support.google.com/googleplay/android-developer/answer/9842756) route exists if self-managing the Play key, which this plan avoids |

**Recommendation.** Start with the vault and offline copy until the first public `libre` release, and move the `libre` key to hardware before that release. Generating any `libre` key later is fine, since nothing is published under it until [AND-124](../../backlog/android.md) in Phase 5.

## 5. Rotation

| Key | How | When |
|---|---|---|
| Upload key | New key, certificate exported as PEM, request to Google | If exposed or lost |
| Play signing key | Key upgrade, available annually for installs on Android 17 (API 37) or higher, per [Google](https://support.google.com/googleplay/android-developer/answer/9842756). Enforcement varies by Android version | If exposed, or if a stronger key is needed |
| `libre` key | APK Signature Scheme v3 rotation, with a proof-of-rotation chain. Added in Android 9, which is our `minSdk` ([AOSP](https://source.android.com/docs/security/features/apksigning/v3), [AND-008 draft](../../docs/adr/AND-008-minimum-sdk.md)) | If exposed. Needs the old key to sign the new one, so it can't rescue a *lost* key |
| Service account, API credentials | Revoke and reissue | Yearly, and after any suspected leak (proposed) |

After any signing key change, re-register fingerprints wherever they're registered: [Android Developer Console](https://developer.android.com/developer-verification/guides/faq) (which allows several keys per package), Cast, and [App Links](https://developer.android.com/training/app-links) `assetlinks.json`.

## 6. Timeline

| Step | Who | When | Blocked by |
|---|---|---|---|
| Decide storage (§4) | Sean | With this plan | — |
| Name and prefix | Sean | [DR-03](../../product/00-product-plan.md#121-seans-original-five-plans00-3), final by CP-1.3 | Counsel's trademark search |
| Google Play organisation account | Sean ([AND-006](../../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions)) | Phase 1 | Legal entity, D-U-N-S number (up to 28 days per the [FAQ](https://developer.android.com/developer-verification/guides/faq)) |
| Amazon account | Sean ([AND-007](../../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions)) | Phase 1 | Above |
| Create upload keys | Sean | First internal track ([AND-118](../../backlog/android.md), Phase 2) | Account |
| Create and register `libre` key | Sean ([AND-141](../../backlog/android.md)) | [CP-1.2](../../product/checkpoints.csv) | Package name, account |
| Move `libre` key to hardware | Sean | Before AND-124 | Funds |

**Global enforcement starts in 2027** for all apps on certified devices, and Google's [form-factor note](https://developer.android.com/developer-verification/guides/faq) limits non-Play enforcement to phones and tablets in the first regions. That is why `libre` must be registered.

## 7. What's unverified

- What happens if a Google-held signing key is lost by Google. Google's page covers only the self-managed case.
- Amazon's current signing rules. The page I found is old. Check it again when the account exists.
- Whether Play App Signing enrolment is still optional for existing apps. It doesn't affect us, since we have none.
- Exact Play Console steps for a two-bundle TV track, per the [AND-010 draft](../../docs/adr/AND-010-app-ids.md).
- Vega signing.

## 8. Proposed changes, not applied

| File or ticket | Change | Reason |
|---|---|---|
| New ticket | Add a secret scanner to CI in Phase 1 | Rule 1 |
| [AND-141](../../backlog/android.md) | Phase 1 in backlog, Phase 0 in [android-mobile.md §12](android-mobile.md), CP-1.2 in checkpoints. Pick one: recommend CP-1.2 | Conflict |
| [AND-141](../../backlog/android.md) acceptance | "Keys in the hardware-backed store" needs a matching storage decision | §4 |
| [AND-141](../../backlog/android.md) | `standard` registers automatically through Play App Signing, so only `libre` needs a manual step | [FAQ](https://developer.android.com/developer-verification/guides/faq) |
| [plans/06 §6.7](../../plans/06-android.md#67-store-distribution-and-identity-signing-later-planned-now) | "F-Droid or our own repo" becomes "our own repo" | DR-01 closes the main F-Droid repo; see [AND-010 draft §6](../../docs/adr/AND-010-app-ids.md#6-conflicts-to-resolve-not-edited) |
