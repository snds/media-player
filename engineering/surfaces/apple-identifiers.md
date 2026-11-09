# Apple bundle IDs, extensions and entitlements

_Status: **Accepted by Sean on 2026-11-09.** Written 2026-11-04 by Claude. Nothing is registered: IDs wait on the product name, prefix and Apple account._
_Ticket: [APL-009](../../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions). Related: [APL-006](../../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) (account), [APL-010](../../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) (universal purchase), [DR-03](../../product/00-product-plan.md#121-seans-original-five-plans00-3) (name)._

## 1. The answer first

Use one bundle ID across iOS, iPadOS, tvOS and macOS, because universal purchase requires it.
Name extensions as direct children of that ID.
Request only one Apple-approved entitlement now: CarPlay audio, and only if music mode ships.
Skip the multicast entitlement unless SSDP stays in scope.

**The product has no name yet.** Every ID below uses the placeholder `<prefix>.PRODUCTNAME`.
`<prefix>` isn't decided either. The spikes used `design.snds`, which is a throwaway choice until Sean confirms it.

**What remains before APL-009 is met.** The ticket's acceptance ends in "reviewed". Claude can't meet that. Sean needs to review this, and the IDs can't be registered until the name, prefix and Apple account exist.

**Don't register early.** A bundle ID, once used in an App Store record, can't be changed (from my general knowledge of App Store Connect; verify before relying on it).

## 2. Bundle IDs

| Target | ID | Platform | Signing | Source |
|---|---|---|---|---|
| Main app | `<prefix>.PRODUCTNAME` | iOS, iPadOS, tvOS, macOS | App Store | One record, [Apple's rule](https://developer.apple.com/help/app-store-connect/create-an-app-record/add-platforms/) |
| Top Shelf extension | `<prefix>.PRODUCTNAME.topshelf` | tvOS | Same | [APL-097](../../backlog/apple.md), [tvos.md §5](tvos.md) |
| Widgets | `<prefix>.PRODUCTNAME.widgets` | iOS, iPadOS, macOS | Same | [plans/05 §6.7](../../plans/05-apple.md#67-store-distribution-and-identity-signing-later-but-planned-now) |
| Notification service | `<prefix>.PRODUCTNAME.notifications` | iOS, iPadOS (reserved, not built at v1) | Same | [ios.md §5](ios.md) |
| Mac direct build | `<prefix>.PRODUCTNAME.direct` (**proposed; see §5**) | macOS | Developer ID, notarized | [macos.md §3](macos.md), [APL-107](../../backlog/apple.md) |
| Mac server | `<prefix>.PRODUCTNAME.server` (**proposed**) | macOS | Developer ID, notarized | [macos.md §3](macos.md) |

**Rules for the ID:**

- Letters, digits and periods only in `PRODUCTNAME`, all lowercase. No hyphens, because Android forbids them, and [the same token](../../docs/adr/AND-010-app-ids.md) is used there.
- An extension must be a direct child of the app ID, with no further dots. This is an Apple engineer's [forum statement](https://developer.apple.com/forums/thread/725667), and I didn't find Apple's formal documentation (**verify**).
- For universal purchase, Apple says the macOS and tvOS apps use the same bundle ID as the iOS app, and their [version numbers can differ](https://developer.apple.com/help/app-store-connect/create-an-app-record/add-platforms/).
- Universal purchase can't be undone once two platforms are approved, and records can't be merged later (same source). So [APL-010](../../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) must close before the first tvOS submission.

**Conflict.** [plans/05 §6.7](../../plans/05-apple.md#67-store-distribution-and-identity-signing-later-but-planned-now) lists `.player`, `.player.tv` and `.player.mac`. Under universal purchase those can't all exist. This plan uses one ID and drops the `.player` part, which adds nothing for a family that has no other products. The standalone music app (1.1) would get its own record, such as `<prefix>.PRODUCTNAME.music` (assumption).

## 3. Entitlements and permissions

| Item | Value | Targets | Needs Apple's approval? | Verified from | Plan |
|---|---|---|---|---|---|
| **CarPlay audio** | `com.apple.developer.carplay-audio` | iOS, iPadOS | **Yes**, requested by the Account Holder ([apple.md §8.1](../../research/surfaces/apple.md)) | [Apple](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.developer.carplay-audio). In iOS 26.3 and later it can't be combined with other CarPlay entitlements | Request once the account exists, **only if [PGM-003](../../docs/adr/PGM-003-music-v1.md) says yes** |
| Multicast networking | `com.apple.developer.networking.multicast` | iOS, iPadOS | **Yes** | [Apple](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.developer.networking.multicast) lists iOS, iPadOS and visionOS. [TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy) says it isn't required on macOS | **Don't request** unless SSDP stays in scope. Browsing our own Bonjour type doesn't need it ([ios.md §5](ios.md), [APL-139](../../backlog/apple.md)) |
| tvOS user management | `com.apple.developer.user-management`, value to be chosen: `runs-as-current-user` or `runs-as-current-user-with-user-independent-keychain` | tvOS 14+ and 16+ | Capability in Xcode, no separate request shown | [Apple](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.developer.user-management) | For [APL-136](../../backlog/apple.md). See the note below |
| App Groups | `group.<prefix>.PRODUCTNAME` | iOS, iPadOS, tvOS, macOS | Registered on the developer site | [Apple](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.security.application-groups). macOS also allows a team-ID form | Main app with Top Shelf and widgets ([APL-131](../../backlog/apple.md)) |
| Associated Domains | `applinks:<domain>` | iOS, iPadOS, macOS, tvOS | No | [Apple](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.developer.associated-domains) | Invite links ([CLD-055](../../backlog/cloud.md)). Needs a domain, which isn't chosen |
| Keychain sharing | `keychain-access-groups` | Main app and extensions | No | [Apple](https://developer.apple.com/documentation/bundleresources/entitlements/keychain-access-groups) | **Only if** an extension needs a token. Tokens never sync to iCloud ([core/05 §3.5](../core/05-surface-adapter-contract.md#35-securestore)) |
| Background modes | `UIBackgroundModes`: `audio` | iOS, iPadOS | No | [ios.md §5](ios.md) | Music and audio-only video. `fetch` and `processing` in plans/05 aren't needed if `BGAppRefreshTask` is the route (**verify**) |
| Local network text | `NSLocalNetworkUsageDescription`, `NSBonjourServices` | iOS, iPadOS, macOS 15+ | No | [TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy): tvOS has no local network privacy | List `_<service>._tcp` and the Cast types (Cast list: **verify**) |
| Push | `aps-environment` | iOS, iPadOS | No | Not checked | Reserved until the optional relay exists |
| App Sandbox | `com.apple.security.app-sandbox`, network client, user-selected files, app-scoped bookmarks | macOS store build | No | [macos.md §3](macos.md); keys not checked | Store build only |
| Hardened runtime | Developer ID | Mac direct and server | No | [macos.md §3](macos.md) | Every bundled library signed by us |
| In-App Purchase | — | — | — | — | **Not requested at 1.0** ([DR-02](../../product/00-product-plan.md#120-decision-log)) |

**Note on tvOS user management.** [Apple's guide](https://developer.apple.com/documentation/tvservices/personalizing-your-app-for-each-user-on-apple-tv) says "Runs as Current User" gives the app the current user's keychain, preferences, iCloud and Game Center data. That matches what [tvos.md §5](tvos.md) wants, a per-user keychain. It has a cost: if tokens live in a per-user keychain, each tvOS user may have to pair the TV again. The value with `user-independent-keychain` avoids that by keeping one keychain. **This is a real product choice for APL-136**, and my recommendation is the independent keychain, so one pairing covers the whole household. The older `get-current-user` value is deprecated from tvOS 16.

## 4. Who does what

| Action | Who | Blocked by |
|---|---|---|
| Choose the name | Sean ([DR-03](../../product/00-product-plan.md#121-seans-original-five-plans00-3)) | Trademark search by counsel |
| Choose the prefix | Sean | Which domain the company will own |
| Enrol the organisation account | Sean, as Account Holder ([APL-006](../../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions)) | Legal entity, D-U-N-S number |
| Register IDs, groups and capabilities | Sean | Above |
| Request CarPlay audio | Sean | Account, and PGM-003 |
| Xcode targets and Info.plist | Claude, by feature branch and pull request | IDs known |

Until the organisation account exists, on-device spikes use an individual developer account (assumption in [roadmap CP-0.3](../../product/01-roadmap.md#cp-03--spike-gate)).
Such builds should use a separate spike ID, such as `design.snds.spike`, so that nothing leaks into the real record.

## 5. Open questions for Sean

1. **Mac direct build ID: same or different?** Recommendation: different (`.direct`). Both builds can then sit on one Mac, with separate privacy grants and containers. The cost is that an owner moving between them starts fresh. This is my judgement and no source settles it.
2. **Is SSDP in scope?** [core/05 §3.7](../core/05-surface-adapter-contract.md#37-networkaccess) and [core/01 §3](../core/01-app-core.md#3-module-list) mention it. It's the only reason to ask for multicast. Recommendation: no SSDP on iOS at 1.0.
3. **Prefix: `design.snds` or a company or product domain?** The prefix is permanent once registered. Recommendation: wait for the entity and its domain.

## 6. Conflicts to resolve (not edited)

| Where | Says | Problem |
|---|---|---|
| [plans/05 §6.7](../../plans/05-apple.md#67-store-distribution-and-identity-signing-later-but-planned-now) | Multicast needed for Bonjour | [TN3179](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy) and [ios.md](ios.md) say not for listed types |
| [APL-033](../../backlog/apple.md) | "(multicast entitlement)" | [APL-139](../../backlog/apple.md) now covers this without it |
| [APL-089](../../backlog/apple.md), [DR-29](../../product/00-product-plan.md#124-tier-phase-and-surface-questions), [car-audio.md §3](car-audio.md), [product/00 P4](../../product/00-product-plan.md#11-changes-to-existing-plans) | Phase 2, Phase 0, and "as soon as the account exists" | The account is Phase 1 at the earliest and needs a legal entity. "Phase 0" can't happen |
| [tvos.md §5](tvos.md) | "Multicast entitlement need on tvOS: verify" | Apple's page doesn't list tvOS. Partly answered |
| CarPlay row, if PGM-003 says "no" | Ticket APL-089 stays open | It should close with PGM-003 |
