# Free-forever charter

_Status: **Part 2's five recommendations accepted by Sean on 2026-11-09; music joins the free list (PGM-003).** Not published: it needs a lawyer's read and the CLD-070 tests first. Tickets: [CLD-001](../backlog/cloud.md#cld-e01--charter-privacy-and-decisions) and [PGM-004](../backlog/program.md#pgm-e01--decisions-that-shape-scope). Written 2026-11-04._

## Answer first

The charter below is ready for Sean to read as public text.
It lists the nine things our cloud is never required for, and the things money never unlocks.
Three of the nine cannot be promised as [plans/08 §2](../plans/08-cloud-services.md#2-what-the-cloud-must-never-be-required-for) words them, so the draft says where the limits are.
Those three are items 3, 5 and 6.
The reasons and five decisions for Sean are in Part 2.

**What remains before these tickets close:**
- CLD-001 needs Sean's approval. This draft is not that approval.
- PGM-004 needs the public-ready wording approved, and the bracketed items settled.
- The text needs a lawyer's read before anyone publishes it (recommendation; no ticket covers this yet).
- The product has no name yet ([DR-03](../product/00-product-plan.md#121-seans-original-five-plans00-3)), so the text says "this product".

---

## Part 1: Public text (draft)

> Everything between here and Part 2 is written for the public. Square brackets mark text that waits on a decision.

### Our promise

Your films, shows and music are yours.
They stay on your own server, in your own home.
This charter says what we will never charge for, and what will never depend on us.
If we break it, you should stop trusting us.

### What our cloud is never required for

Our cloud is a set of small optional services.
If it disappeared tomorrow, all of this would keep working:

1. **Installing or setting up a server.**
2. **Signing in at home, and creating users or profiles.** You don't need an account with us.
3. **Browsing, searching and playing anything on your home network.** The one exception is listed below.
4. **Watch history, resume points and sync** between devices on the same server.
5. **Pairing a TV or a new device on your home network.** On some TVs this means entering your server's address with the remote. See below.
6. **Remote access when your server can be reached directly,** using your own domain or address.
7. **Inviting a guest** with a direct link or code from your server.
8. **Backing up or restoring your server.**
9. **Reading or exporting your own data.**

We test this. Every release runs these journeys with our own services blocked, and the result is public. [Publish only once the test exists: CLD-070.]

### Where our cloud does help, and what happens without it

We would rather tell you now than surprise you later.

| Without our cloud | What changes |
|---|---|
| **New Fire TV sticks and Chromecast** | These devices insist on a secure address with a real certificate. Our free helper gives your server one. Without it, you need your own domain, or those devices can't play from your server. |
| **LG and Samsung TVs, and new Fire TV sticks** | These TV apps can't search your network for a server. Our cloud or your phone can help them find it. Without our cloud, you may need to enter the address with the remote once. [Wording depends on the pairing test.] |
| **Passkeys in a browser** | Browsers allow passkeys only on secure addresses. Without one, you sign in with a password, except on the server machine itself. |
| **Remote access through our name** | If you use the address we give your server, that address depends on us. Your own domain or address does not. |
| **Connecting from strict networks** | Some networks block direct connections. Our relay carries encrypted traffic for those cases. You can run your own relay instead. |
| **Phone notifications** | Without our service, your apps show alerts inside the app. |
| **Invite smart links** | Without them, guests use a direct link or code from your server. |

### What stays free, for good

You never pay us for any of these:

- **Playing your own media,** in every format your device can play. That includes HDR, Dolby Vision and lossless audio where your hardware supports them.
- **Converting video on your server,** including with your graphics hardware.
- **Reaching your own media from anywhere.** Direct and peer-to-peer connections are free, without limit from us. Our relay includes a free allowance, and you can always run your own relay for free. [Allowance: see relay cost model.]
- **Sharing with family and friends.** Nobody pays per viewer.
- **Downloads** for offline viewing.
- **Users, profiles and child controls.**
- **Sync, watch history and resume.**
- **Subtitles and audio choices.**
- **Backup, restore, and moving your data out.**
- [**The first-party apps needed to do all of the above.** Decision 2.]

### Lines we won't cross

- **No retroactive paywalls.** A feature that was free stays free. A price change never takes a feature back.
- **No ads in your library.**
- **No account needed for home use.**
- **No tracking.** We collect nothing about what you do unless you opt in.
- **We never see what you watch.** Our services hold no titles, no file names and no playback events.
- **We never hold your media.** We don't store it, convert it or cache it.
- **No per-viewer charges.**

### How we pay for this

The server, the shared core and the protocol are open source.
You can read them, run them and keep them.
A household supporter licence pays for development: one price per household.
It funds new conveniences only, and it never unlocks anything on this page.
The optional relay is priced at what it costs us, and we publish how that number is worked out.

### If we go away

[Decision 3. Proposed text:] The open-source server and relay stay available to anyone.
If we ever close our cloud, we will give at least [12 months'] notice, and we will explain how to move to your own domain and relay first.

### Changes to this charter

We can add to this list.
We will never remove anything from it.
Every change is public and dated.

---

## Part 2: Notes for Sean (not public)

### Where the wording moves away from plans/08 §2

| Item | Plan wording | Draft wording | Why |
|---|---|---|---|
| 3 | "Browsing, searching or playing anything on the home network." | Adds one named exception | `vega-os` and `cast-receiver` can't play without a real certificate ([experience/05 §S5](../experience/05-roles-and-server-journeys.md#s5-https-for-the-lan-web-app), [core/04 §4.3](../engineering/core/04-identity-pairing-networking.md#43-what-each-surface-needs)). The experience plan already asks for this note ([experience/05 §4](../experience/05-roles-and-server-journeys.md#4-changes-to-existing-plans)). |
| 5 | "Pairing a TV or new device on the home network." | Adds that some TVs may need a typed address | See finding 2 below. |
| 6 | "Port mapped or user-managed domain." | "Your own domain or address" | See finding 1 below. |

### Findings

1. **Item 6 is weaker than the plan says.**
   [plans/08 §1](../plans/08-cloud-services.md#1-the-answer-first) says direct remote access keeps working if our cloud disappears.
   That is true only for an owner's own domain or a saved address.
   A server using `<server-id>.<our-domain>` loses its name when our DNS stops answering, which is sooner than certificate expiry.
   [plans/08 §4](../plans/08-cloud-services.md#4-services) gives only the 90-day expiry case.
   That figure will also be out of date: Let's Encrypt plans a 45-day maximum [by February 2028](https://letsencrypt.org/docs/cert-lifetimes/), with a [64-day step reported for February 2027](https://linuxiac.com/lets-encrypt-to-cut-certificate-lifetimes-to-45-days-by-2028/) (the 64-day date is from secondary sources; verify).
2. **Item 5 may not be achievable on webOS, Tizen and Vega without typing.**
   Those TV apps can't scan the network ([core/04 §2.2](../engineering/core/04-identity-pairing-networking.md#22-per-surface-constraints)).
   [TVW-112](../backlog/web.md) says the phone tells the TV the server's address.
   It doesn't say how the phone reaches the TV when our cloud is blocked, and I could not find a route in the plans.
   The QR flow also opens "our approval page" ([GP-2](../experience/01-golden-path-tv.md#gp-2--pair-this-device--sign-in)), which fails if that page lives on our domain.
   Treat this as unverified until a test runs. The draft keeps a typed address as the honest fallback, as [core/04 §2.2](../engineering/core/04-identity-pairing-networking.md#22-per-surface-constraints) already lists.
3. **Item 9 has no ticket.**
   No server or web ticket covers exporting your own data. The nearest are backup ([SRV-170](../backlog/server.md)) and cloud account export ([CLD-034](../backlog/cloud.md#cld-e03--accounts-and-directory)).
   Backup files are for restoring, not for reading.
4. **The test doesn't cover items 6 and 9 directly.**
   [CLD-070](../backlog/cloud.md#cld-e08--never-required-guarantee) runs J1, J3, J4, J6, J9 and J16.
   See the table below.
5. **"Free remote access" and "relay at cost" pull against each other for some homes.**
   A home where only the relay works has no free route once the allowance runs out, unless it self-hosts.
   For that family, a hard stop would read as Plex's paywall.
   The [relay cost draft](adr/CLD-004-relay-cost.md) recommends slowing down instead of cutting off.

### Test coverage of the nine items

| # | Item | Covered by CLD-070 today? | Gap |
|---|---|---|---|
| 1 | Install and set up | J1 | — |
| 2 | Sign in, users, profiles | J1 partly | Creating further users isn't a named step |
| 3 | Browse, search, play | J4, J9 | Search (J14) isn't named |
| 4 | History, resume, sync | J4 partly | Needs an explicit two-device check |
| 5 | Pair on home network | J3 | Must run on webOS, Tizen and Vega too |
| 6 | Direct remote access | Not named | Needs an own-domain scenario |
| 7 | Direct invite | J6 (direct) | — |
| 8 | Backup and restore | J16 | Ships in Phase 4 ([SRV-170](../backlog/server.md)), later than CLD-070 in Phase 1 |
| 9 | Read or export data | No | No feature and no test yet |

### Decisions for Sean

Each is **Draft, awaits Sean**. The recommendation is mine, not a decision.

| # | Question | Recommendation | Why |
|---|---|---|---|
| 1 | Accept the three narrowed items (3, 5, 6)? | Yes. | An over-promise here is named risk [K-11](../product/00-product-plan.md#10-risks), and trust is the wedge. |
| 2 | Do first-party apps stay free for everything on the list? [DR-01](../product/00-product-plan.md#120-decision-log) says "free at 1.0" only. | Yes, promise it. | If TV apps could cost money later, then "playing your own media" is not really free. You may still charge for new extras. |
| 3 | Include the "if we go away" clause, and how long is the notice? | Include it, at 12 months. | It costs little and answers the top fear. It is a new commitment, so it's your call. |
| 4 | Does the relay allowance appear as a number? | Keep the number on a separate, dated page. | Costs change. The charter should promise that the allowance exists and how it's priced. |
| 5 | Publish before the tests exist? | No. The draft can be shared, but with "planned" wording. | [A13](../plans/00-program-plan.md#3-decisions-that-tie-the-plans-together) says before launch. "We test this" must be true when it's published. |

**Linked open decisions:** [DR-18](../product/00-product-plan.md#123-engineering-decisions-e1e16) (secure address default) changes the exceptions table. [DR-49](../product/00-product-plan.md#125-experience-and-server-journey-questions) (what the licence unlocks) must not touch this list. [DR-06](../product/00-product-plan.md#121-seans-original-five-plans00-3) (music) decides whether music appears in the free list.

### Legal items to check (not advice)

These need a lawyer. "Forever", "never" and "for good" are strong promises for a future company to inherit. The Dolby and DTS names may need licences before they appear in public text ([PGM-012](../backlog/program.md#pgm-e02--legal-and-licensing)). No legal entity exists yet ([DR-03](../product/00-product-plan.md#121-seans-original-five-plans00-3)).

### Sources

Internal: [plans/08](../plans/08-cloud-services.md), [product/00 §9 and §12](../product/00-product-plan.md#9-business-model-dependency-pgm-001-pgm-005), [major-players §4 guardrails](../research/competitive/major-players.md#4-pricing-and-business-model-comparison), [D9, D10, D17](03-experience-deltas.md#delta-table).
External: [Let's Encrypt certificate lifetimes](https://letsencrypt.org/docs/cert-lifetimes/) (read 2026-11-04).

### Proposed tickets

IDs are placeholders, so they can't collide with the final numbers.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-NEW-a | Export my data in a readable format | feature | P0 | 4 | S | SRV-012 | D10, D17, charter item 9 | Owner and each member export their own data as documented JSON or CSV with our domains blocked. |
| CLD-NEW-a | Extend CLD-070 to all nine charter items | test | P0 | 1 | S | CLD-070 | D10, charter | Each of the nine items has a named scenario, including own-domain remote access and pairing on webOS, Tizen and Vega. |
| TVW-NEW-a | Spike: pairing a web-based TV with our cloud blocked | spike | P0 | 0 | S | — | J3, D10, TVW-112 | Written answer on whether webOS, Tizen and Vega can pair without our cloud and without typing an address. |
