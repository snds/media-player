# ADR CLD-003: Which cloud services exist

_Status: **Provisional: Claude's first stab on 2026-11-09, at Sean's request; Sean may refine.** An ADR (architecture decision record) is a short note of a decision and its reasons. Ticket: [CLD-003](../../backlog/cloud.md#cld-e01--charter-privacy-and-decisions). Written 2026-11-04. Nothing below is decided until Sean says so._

## Answer first

**Recommendation:** run four small services at first, add two when a real need appears, and hold one back until a licence decision.

- **Build first (Phases 1 and 2):** DNS and certificate helper, Directory (which includes a reachability probe), Smart links, and a static update feed.
- **Then, when needed:** Relay (one region first, measured before adding more) and Push.
- **Hold until [DR-49](../../product/00-product-plan.md#125-experience-and-server-journey-questions):** Entitlements.
- **Later and optional:** Account (cut from Phase 1).
- **Out:** media storage, cloud transcoding, a social graph, ads, viewing-based recommendations, and any required sign-in.

The biggest change from [plans/08](../../plans/08-cloud-services.md) is scale.
That plan assumed a staffed team. The team is now Sean and Claude ([DR-47](../../product/00-product-plan.md#120-decision-log)), with no funds for now ([DR-48](../../product/00-product-plan.md#120-decision-log)).

**What remains:** Sean's approval, and the seven decisions in §6. The ticket's "open decision 1" is already answered by DR-01, so it no longer blocks this.

## 1. Context

| Input | State | Effect here |
|---|---|---|
| [DR-01](../../product/00-product-plan.md#120-decision-log) open core | Decided | Relay and server open source; self-hosting is first-class |
| [DR-02](../../product/00-product-plan.md#120-decision-log) household licence + relay at cost | Decided | Relay is a priced service; a licence must be checkable somewhere |
| [DR-47](../../product/00-product-plan.md#120-decision-log) team is Sean and Claude | Decided | Every service is on-call work for one person |
| [DR-48](../../product/00-product-plan.md#120-decision-log) no funds for now | Partly decided | Fixed monthly costs must be tiny |
| [DR-18](../../product/00-product-plan.md#123-engineering-decisions-e1e16) secure address default | **Open** | Decides whether DNS is effectively used by most servers |
| [DR-49](../../product/00-product-plan.md#125-experience-and-server-journey-questions) what the licence unlocks | **Open** | Decides whether Entitlements exist at 1.0 |
| [DR-03](../../product/00-product-plan.md#121-seans-original-five-plans00-3) product name | **Open** | The DNS domain is hard to change later |
| [A4](../../plans/00-program-plan.md#3-decisions-that-tie-the-plans-together) cloud optional; [charter](../free-forever-charter.md) | Draft | Each service needs a fallback |

## 2. Recommendation by service

| Service | Verdict | Phase | Why | If it's down, or off |
|---|---|---|---|---|
| **DNS + certificate helper** ([CLD-E04](../../backlog/cloud.md#cld-e04--dns-and-certificates)) | **In** | 1 | Vega, Cast, browsers and passkeys need a real certificate | LAN falls back as in [core/04 §4.2](../../engineering/core/04-identity-pairing-networking.md#42-tls-on-the-lan-by-default). Names stop resolving if our DNS stops |
| **Directory + reachability probe** ([CLD-E03](../../backlog/cloud.md#cld-e03--accounts-and-directory)) | **In** | 1 | Finds servers away from home; names the remote-access fix | Saved addresses and LAN work |
| **Update feed** (not in plans/08) | **In**, as static files | 1 | Servers need to learn of updates ([SRV-196](../../backlog/server.md)) | No update notice. Manual update works |
| **Status page** ([CLD-012](../../backlog/cloud.md#cld-e02--platform-and-operations)) | **In** | 1 | Tells owners a fault isn't theirs | Must be hosted apart from what it reports on |
| **Smart links** ([CLD-E07](../../backlog/cloud.md#cld-e07--invites-and-smart-links)) | **In** | 2 | Guest journey under 3 minutes ([J6](../../docs/02-user-journeys.md)) | Direct link from the server ([SRV-243](../../backlog/server.md)) |
| **Relay** ([CLD-E05](../../backlog/cloud.md#cld-e05--relay)) | **In**, one region first | 2 | Last resort for strict networks; part of the remote-access promise | Direct and peer-to-peer work. Relay-only homes lose remote access |
| **Push** ([CLD-E06](../../backlog/cloud.md#cld-e06--push-notifications)) | **In, later** | 3 | Device approval and alerts on phones | In-app badge |
| **Optional account** ([CLD-030](../../backlog/cloud.md#cld-e03--accounts-and-directory)) | **Defer** past Phase 1 | Decide at CP-2.x | Server key pairs do the core job with no personal data. Account adds email and recovery work | Apps use LAN and saved addresses |
| **Entitlements** ([CLD-E09](../../backlog/cloud.md#cld-e09--entitlements-only-if-the-business-model-needs-them)) | **Conditional** on DR-49 | 5, if at all | Offline-checked tokens; needed only if a server feature is licensed | Grace period; free list never gated |
| **Federation directory** ([CLD-060](../../backlog/cloud.md#cld-e10--security-and-later-phases)) | Later | 6 | Not a 1.0 goal | Direct sharing |
| **Encrypted watch-state backup** ([CLD-061](../../backlog/cloud.md#cld-e10--security-and-later-phases)) | Later, opt-in | 6 | Storage cost; local backup covers it | Local backup |
| **Live TV guide proxy** ([CLD-062](../../backlog/cloud.md#cld-e10--security-and-later-phases)) | Later | 7 | Business case first | — |
| **Crash-report endpoint** ([APL-124](../../backlog/apple.md), [AND-126](../../backlog/android.md)) | **Out at 1.0** | — | Reports go to the user's own server; ours adds data and work | — |
| **Support bundle intake** ([SRV-153](../../backlog/server.md)) | **Out** | — | The user sends the file themselves | — |
| **Demo server** ([SRV-236](../../backlog/server.md)) | Separate | 1 | For store reviewers. Holds no customer data, so it isn't part of the household cloud | Store reviews stall |

### Out, for good

These follow [plans/08 §3](../../plans/08-cloud-services.md#non-goals): media storage, transcoding or caching · social graph or activity feeds · ads or selling data · recommendations from viewing data · required sign-in for apps.

## 3. Options considered

| Option | For | Against | Verdict |
|---|---|---|---|
| A. All of plans/08 as written, 3 relay regions at launch | Matches existing tickets | Too much on-call and cost for two members | Not recommended |
| **B. Small first, grow on evidence** (this draft) | Keeps costs small; each service earns its place | Slower for APAC homes; deferring account may disappoint multi-server owners | **Recommended** |
| C. No first-party cloud; rely on owners' domains | No cost; maximum trust | Fails the 10-minute setup; breaks Vega and Cast by default; hands Jellyfin's top pain back | Not recommended |
| D. Buy managed relay ([iroh services](https://www.iroh.computer/pricing)) | No relay operations | $199 per region per month plus $0.09/GB is too high to call "at cost" | Keep as a stopgap only |

## 4. Findings

1. **The Let's Encrypt limit is a launch blocker unless handled.**
   The limit is [50 new certificates per registered domain every 7 days](https://letsencrypt.org/docs/rate-limits/), globally.
   All `<server-id>.<our-domain>` names share one registered domain, so new installs would cap at about 2,600 a year.
   Renewals using ARI (Let's Encrypt's renewal timing protocol) are exempt.
   The page offers an override form that takes "a few weeks", and it says registered domains are worked out from the Public Suffix List.
   Listing our domain there is another route, but its rules are unverified.
   [plans/08 §7](../../plans/08-cloud-services.md#7-risks) mentions batched renewals, which doesn't fix new-certificate limits.
2. **Renewal will get much more frequent.**
   [plans/08 §4](../../plans/08-cloud-services.md#4-services) assumes 90-day certificates.
   Let's Encrypt plans [a 45-day maximum by February 2028](https://letsencrypt.org/docs/cert-lifetimes/).
   A dead helper then breaks servers sooner, so its uptime matters more.
3. **The DNS domain should not wait for the brand.**
   Vega apps allow-list a domain in a static manifest ([core/04 §4.3](../../engineering/core/04-identity-pairing-networking.md#43-what-each-surface-needs)), and deep links and certificates depend on it.
   [DR-03](../../product/00-product-plan.md#121-seans-original-five-plans00-3) closes at CP-1.3, after this helper must exist.
   **Recommendation:** register a neutral infrastructure domain now, separate from the brand.
4. **Browser guests may rely on the relay more than expected.**
   Browsers can't use peer-to-peer hole punching ([tech-stack §4.10](../tech-stack-evaluation.md)).
   That evaluation says they reach servers through direct access or "a relay-backed HTTPS endpoint".
   No ticket builds that endpoint, and [CLD-040](../../backlog/cloud.md#cld-e05--relay) covers apps only.
   It must also stay end-to-end encrypted, or the promise that the relay never reads content fails. A guest on a browser, with a host behind carrier-grade NAT, is the hard case. An unfinished `spikes/browser-reach` folder from another session may bear on this; I didn't read it.
5. **Web Push and the libre Android build sit outside the push plan.**
   [experience/03 F-8](../../experience/03-surface-variances.md#desktop-web-and-other-surfaces) has web notifications, while [CLD-050](../../backlog/cloud.md#cld-e06--push-notifications) covers only APNs and FCM. The libre build ([AND-022](../../backlog/android.md)) bars Google services.
6. **Reliability targets assume a team.**
   [plans/08 §6.5](../../plans/08-cloud-services.md#65-reliability-targets) asks for 99.9%, which allows about 43 minutes of downtime a month.
   One person can't promise that overnight. **Recommendation:** publish what the status page actually measures, and design so outages hurt little.

## 5. Consequences if accepted

- **Cheaper start:** see [CLD-004](CLD-004-relay-cost.md) for fixed and variable costs.
- **Ticket changes needed:** [CLD-030](../../backlog/cloud.md#cld-e03--accounts-and-directory) moves later, and [CLD-033](../../backlog/cloud.md#cld-e03--accounts-and-directory) with it. [CLD-042](../../backlog/cloud.md#cld-e05--relay) becomes trigger-based. Tickets aren't edited by this draft.
- **Journey change:** J1 step 2 says "link a cloud account". With the account deferred, the wizard offers only the secure address ([experience/05 §S5](../../experience/05-roles-and-server-journeys.md#s5-https-for-the-lan-web-app)).
- **Cost of the choice:** owners with several servers can't see them all on a new device until account ships. They would add each server by QR or code.
- **External costs remain:** [CLD-090](../../backlog/cloud.md#cld-e10--security-and-later-phases) security review and counsel both need money that isn't there yet.

## 6. Decisions for Sean

All **Draft, awaits Sean**.

| # | Question | Recommendation |
|---|---|---|
| 1 | Accept option B? | Yes |
| 2 | Defer the optional account past Phase 1? | Yes |
| 3 | Is the relay one region until measured demand? Trigger? | Yes. Add a region when more than 20% of relay sessions come from that region's users (estimate; review after [CLD-045](../../backlog/cloud.md#cld-e05--relay)) |
| 4 | Register a neutral infrastructure domain now? (Small cost.) | Yes |
| 5 | How do we clear the certificate limit? | Apply for the override before alpha; check the Public Suffix List route |
| 6 | Run a crash-report endpoint? | No at 1.0 |
| 7 | Sell the licence before or after 1.0? [product/00 §9](../../product/00-product-plan.md#9-business-model-dependency-pgm-001-pgm-005) says no store sales at 1.0, but its table also says no `Entitlements` at 1.0. A server-side licence still needs a check. | Decide with DR-49. Until then, build no Entitlements |

## 7. Plan conflicts found

| Where | Conflict | Suggested fix |
|---|---|---|
| [plans/08 §2, §6.5](../../plans/08-cloud-services.md#2-what-the-cloud-must-never-be-required-for) | Cites CLD-E07 for the never-required tests; those are in [CLD-E08](../../backlog/cloud.md#cld-e08--never-required-guarantee). E07 is invites. | Correct the reference |
| [plans/08 §1](../../plans/08-cloud-services.md#1-the-answer-first) | Says direct remote access survives us. True only with the owner's own name | Reword as in the [charter](../free-forever-charter.md) |
| [plans/08 §6.1](../../plans/08-cloud-services.md#61-architecture) vs [CLD-042](../../backlog/cloud.md#cld-e05--relay) | "3 regions at launch" against a two-member team | Trigger-based |
| [SRV-125](../../backlog/server.md) vs [product/00 §7.3](../../product/00-product-plan.md#73-per-feature-area) | Self-hosted relay is Phase 5 in the ticket, 1.x in the product table. The charter relies on it at 1.0 | Set it to 1.0 |
| [CLD-041](../../backlog/cloud.md#cld-e05--relay) vs [CLD-043](../../backlog/cloud.md#cld-e05--relay) | Meters "per server ID", but allowance is "per household". A home with two servers gets two allowances | Define household = one server ID, or accept it |
| [CLD-040](../../backlog/cloud.md#cld-e05--relay) (Phase 2) vs [CLD-043](../../backlog/cloud.md#cld-e05--relay) (Phase 3) | Relay runs a phase before the free allowance exists | Ship together |

## Proposed tickets

IDs are placeholders.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CLD-NEW-f | Clear the Let's Encrypt new-certificate limit | infra | P0 | 0 | S | — | D11 | Override granted or Public Suffix listing live; capacity exceeds expected installs. |
| CLD-NEW-g | Register a neutral infrastructure domain | infra | P0 | 0 | S | — | D11, DR-03 | Domain held; not tied to the product name. |
| CLD-NEW-h | Static update feed with no server identity | infra | P1 | 1 | S | CLD-010 | SRV-196, D17 | Feed serves updates; request carries no server ID; blocked feed never breaks a server. |
| CLD-NEW-i | Browser route through the relay, end-to-end encrypted | spike | P0 | 1 | S | CLD-040 | J6, D11 | Written result: a browser guest reaches a relay-only server and the relay can't read content, or the gap is stated. |
