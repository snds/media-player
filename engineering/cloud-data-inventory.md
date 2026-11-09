# Cloud data inventory

_Status: **Provisional: Claude's first stab on 2026-11-09, at Sean's request; Sean may refine.** Ticket: [CLD-002](../backlog/cloud.md#cld-e01--charter-privacy-and-decisions). Written 2026-11-04. No service exists yet, so this describes what we plan to store._

## Answer first

Our cloud holds very little: server IDs, public keys, network addresses, byte counts, push tokens and invite codes.
It never holds titles, file names, playback events, passwords or media.
Every stored field below has a purpose and a retention period.

Four things in the plans would leak more than [plans/08](../plans/08-cloud-services.md) says, and they matter most:

1. **Public DNS records can expose home addresses.** Anyone who knows a server's name can look up its record.
2. **Every certificate is listed publicly, for good.** Server IDs can be read from public logs.
3. **The relay can see who connects to whom while it runs.** That must stay in memory, never in a log.
4. **Eight outside-facing jobs in the plans aren't in the plan's service list.** They include the update feed and crash reports (§10).

**What the labels mean.**
- **Plan:** the retention comes from [plans/08 §6.2](../plans/08-cloud-services.md#62-security-and-privacy) or a ticket.
- **Proposed:** I chose the period, and Sean hasn't agreed it.

"Plan" fields were already in the plan. "Added" fields are ones I believe a service needs that the plan's table leaves out.

**What remains.** CLD-002's acceptance is met on paper once Sean accepts the Proposed periods. [CLD-005](../backlog/cloud.md#cld-e01--charter-privacy-and-decisions) (privacy page) must then match this file exactly, and [CLD-072](../backlog/cloud.md#cld-e08--never-required-guarantee) should test it.

---

## 1. Account (optional)

Needed only to see all your servers across devices. Ticket: [CLD-030](../backlog/cloud.md#cld-e03--accounts-and-directory).

| Field | In plan? | Purpose | Retention | Basis |
|---|---|---|---|---|
| Account ID (random) | Added | Links everything else | Until account deletion, done within 30 days | Plan (CLD-034) |
| Passkey public key and credential ID | Plan | Sign-in without a password | Until the passkey is removed or the account deleted | Proposed |
| Email address (optional) | Plan | Recovery; receipts if the owner buys anything | Until removed or the account deleted | Proposed |
| Linked server IDs | Plan | Lists your servers | Removed within 1 h of unlinking | Plan (CLD-033) |
| Account sessions (hashed token, created, expires) | Added | Keeps you signed in | Until expiry, 30 days at most | Proposed |
| Created and last sign-in dates | Added | Finds abandoned accounts | With the account; abandoned accounts deleted after 24 months, with warning if there is an email | Proposed |

**Draft, awaits Sean:** Is an email address allowed at all? [plans/08 §4](../plans/08-cloud-services.md#4-services) says "email or passkey", and CLD-030 says passkey. **Recommendation:** passkey required, email optional and off by default. Without an email, a lost passkey means a new account, which harms nothing at home.

## 2. Directory and server registration

Helps apps find servers. Tickets: [CLD-031, CLD-032](../backlog/cloud.md#cld-e03--accounts-and-directory).

| Field | In plan? | Purpose | Retention | Basis |
|---|---|---|---|---|
| Server ID | Plan | Identifies the server | Removed within 1 h of unlinking | Plan (CLD-033) |
| Server public key | Plan | Proves requests come from that server; no password ever reaches us | As server ID | Plan |
| Latest reachable addresses | Plan | Lets apps connect | Overwritten on change; removed within 1 h of unlinking | Plan |
| iroh node ID (the peer-to-peer library's public identity for the server) | Plan | Lets apps start a peer-to-peer connection | As addresses | Plan |
| Last-seen time (latest value only, no history) | Plan | Marks stale records; triggers the "server offline" alert | Overwritten on each check-in | Plan |
| Registrations with no check-in | Added | Clears dead records | Deleted after 180 days without a check-in | Proposed |
| Server display name | Not stored | The account page would show one, but "Sean's NAS" can identify a person | Recommendation: keep on the client, or encrypted so we can't read it | Proposed |

## 3. DNS names and certificates

Tickets: [CLD-020, CLD-021](../backlog/cloud.md#cld-e04--dns-and-certificates).

| Field | In plan? | Purpose | Retention | Basis |
|---|---|---|---|---|
| Server ID to DNS name | Plan | Gives a stable name | Deleted within 1 h of unlinking | Proposed (extends CLD-033) |
| Public IP in the DNS record | Plan | Remote clients reach the server | Overwritten on change (reflected in 2 min per CLD-021); gone with the name | Plan |
| Private IP in a DNS record | Added | LAN clients reach the server by name ([experience/05 §S5](../experience/05-roles-and-server-journeys.md#s5-https-for-the-lan-web-app)) | As above | Proposed |
| DNS-01 TXT challenge values (short values proving a name is yours to the certificate authority) | Added | Gets a certificate | Deleted once the challenge completes, within 1 h | Proposed |
| Renewal log entry | Added | Spots failing renewals | 14 days, as logs | Plan (CLD-013) |

**Outside our control:**
- **DNS records are public.** Anyone holding the name can read the IP. For a home with a public IP, that is the home's address on the internet.
- **Certificate logs are permanent.** Public certificates are recorded in Certificate Transparency logs, which we can't delete from. The server ID stays visible after unlinking, even though we hold nothing. The privacy page must say this.
- **DNS provider.** It holds a copy of the zone and its own query logs. Terms unverified; provider not chosen.

**Draft, awaits Sean: three design points**, for [CLD-020](../backlog/cloud.md#cld-e04--dns-and-certificates):
1. **Random IDs only.** Recommendation: server IDs are long random values, never derived from a name or a sequence. Lookups then can't walk through every home.
2. **Separate names for LAN and remote.** [experience/05 §S5](../experience/05-roles-and-server-journeys.md#s5-https-for-the-lan-web-app) and [core/04 §4.2](../engineering/core/04-identity-pairing-networking.md#42-tls-on-the-lan-by-default) say one name answers differently for local and remote clients. A public DNS server sees the resolver, not the client, so it can't tell them apart. Recommendation: two names per server, chosen by the client, and an owner setting to publish only the LAN name.
3. **The certificate limit needs a plan before Phase 1.** See [the ADR](../docs/adr/CLD-003-cloud-services.md#4-findings).

## 4. Relay

Tickets: [CLD-040, CLD-041](../backlog/cloud.md#cld-e05--relay). The relay carries only end-to-end encrypted traffic, which [it can't read](https://docs.iroh.computer/concepts/relays).

| Field | In plan? | Purpose | Retention | Basis |
|---|---|---|---|---|
| Bytes per server ID, per month | Plan | Allowance and caps | 90 days | Plan |
| Allowance state for the month | Added | Enforces the cap and shows the message | Reset monthly; old state goes with the byte count | Proposed |
| Region of the relay used, within the monthly count | Added | Cost report per region ([CLD-045](../backlog/cloud.md#cld-e05--relay)) | 90 days | Proposed |
| Paid relay balance, if bought | Added | At-cost billing | Until used or refunded, then as §7 | Proposed |

**In memory only, never written down:** connecting IP addresses, both ends' node IDs, and session timing.
The relay needs these to move packets, but stored together they would show who connects to whom and when.
**Recommendation:** make "no per-session records" a rule that [CLD-072](../backlog/cloud.md#cld-e08--never-required-guarantee) tests. Byte counts stay monthly, not hourly, because hourly counts could reveal viewing times.

**Conflict to settle.** [CLD-033](../backlog/cloud.md#cld-e03--accounts-and-directory) removes "all directory data" within 1 h, but byte counts live 90 days. Recommendation: unlinking drops the link between counts and the server's other records, and counts age out on schedule.

## 5. Push

Tickets: [CLD-050–052](../backlog/cloud.md#cld-e06--push-notifications).

| Field | In plan? | Purpose | Retention | Basis |
|---|---|---|---|---|
| Device push token per server | Plan | Delivers the alert | Until opt-out, unlink or a platform "invalid token" reply; deleted after 90 days with no successful send | Proposed |
| Platform (APNs or FCM, Apple's and Google's push services) | Added | Routes the message | As token | Proposed |
| Event types switched on, per device | Added ([CLD-052](../backlog/cloud.md#cld-e06--push-notifications)) | Honours opt-outs | As token. Better held on the server, so we don't learn them | Proposed |
| Encrypted payload | Plan | The alert itself, unreadable to us | Dropped on hand-off to Apple or Google; 24 h at most in the queue | Proposed |
| "Server offline" payload, encrypted in advance | Added | See conflict below | Replaced at each check-in; gone at unlink | Proposed |
| Device label for the account page | Not stored | [plans/08 §5](../plans/08-cloud-services.md#5-design-plan) shows devices on the account page | Recommendation: encrypted by the client, or a platform type only | Proposed |

**Outside our control:** Apple and Google see that a message went to a device, when, and how big it was.

**Conflict to settle.** [experience/05 §S12](../experience/05-roles-and-server-journeys.md#s12-how-server-readiness-shows-up-on-viewing-surfaces) sends "Home Server is offline" by push. A server that's off can't encrypt anything, but [CLD-051](../backlog/cloud.md#cld-e06--push-notifications) says we forward only ciphertext. Recommendation: while healthy, the server leaves us an encrypted "I went offline" message to send when check-ins stop. The cloud then still can't read it.

## 6. Smart links

Tickets: [CLD-055–057](../backlog/cloud.md#cld-e07--invites-and-smart-links).

| Field | In plan? | Purpose | Retention | Basis |
|---|---|---|---|---|
| Invite code (hashed if possible) | Plan | Finds the server | Until 30 days after expiry or revocation, so the landing page can show "expired" | Proposed |
| Server ID for that code | Plan | Sends the guest to the right server | As code | Proposed |
| Expiry | Plan | Shows the right state | As code | Proposed |
| State (open, revoked, used) | Added ([CLD-056](../backlog/cloud.md#cld-e07--invites-and-smart-links)) | Shows the right page | As code | Proposed |

**Never held:** guest names, guest emails, which libraries were shared, limits.

**Two conflicts to settle.**
1. **The owner's name.** The landing page says "[Owner]'s server isn't reachable" ([experience/05 §S6](../experience/05-roles-and-server-journeys.md#s6-inviting-users-j6)), but we hold no owner name and the server is down. Recommendation: carry the name in the link's `#fragment`, which browsers don't send to us.
2. **Deferred deep links.** [CLD-057](../backlog/cloud.md#cld-e07--invites-and-smart-links) needs to carry a code through an app-store install. Common methods match devices by fingerprint, which breaks [D17](../docs/03-experience-deltas.md#delta-table). Recommendation: require no fingerprinting; use a store-provided route or ask the guest to rescan or paste the code. Store facts unverified.

## 7. Entitlements and payments (only if a licence is sold)

Tickets: [CLD-080–082](../backlog/cloud.md#cld-e09--entitlements-only-if-the-business-model-needs-them). The licence is decided ([DR-02](../product/00-product-plan.md#120-decision-log)); what it unlocks isn't ([DR-49](../product/00-product-plan.md#125-experience-and-server-journey-questions)).

| Field | In plan? | Purpose | Retention | Basis |
|---|---|---|---|---|
| Household ID | Plan | Identifies the licence | While the licence is live, plus the tax period | Proposed; counsel to set |
| Plan and expiry | Plan | Builds the signed token | As above | Proposed |
| Signed token | Plan | Server checks it offline | Reissued on renewal; latest copy only | Proposed |
| Payment reference | Added | Refunds and tax records | Tax period (verify per country) | Counsel |
| Billing email | Added | Receipts | Tax period | Counsel |

**Recommendation:** card details stay with the payment provider and never touch us. A household ID is not tied to any server ID unless the owner activates the licence on one.

## 8. Logs and backups, all services

| Field | In plan? | Purpose | Retention | Basis |
|---|---|---|---|---|
| Service logs | Plan | Fixing faults | 14 days, deleted automatically | Plan ([CLD-013](../backlog/cloud.md#cld-e02--platform-and-operations)) |
| IP addresses in logs | Plan | Abuse handling only | Dropped or shortened by default; kept up to 14 days only on abuse-prone endpoints | Plan, wording narrowed |
| Landing page logs | Added | The page sees each guest's IP and browser | No IP; browser family only; 14 days | Proposed |
| Metrics | Added | Uptime and load | Service totals only, no server IDs; 13 months | Proposed |
| Database backups | Added | Disaster recovery | Rolling 30 days, so deletion finishes within CLD-034's 30 days | Proposed |
| Abuse and legal requests | Added ([CLD-091](../backlog/cloud.md#cld-e10--security-and-later-phases)) | Records what we did | Counsel to set | Counsel |

## 9. Status page

[CLD-012](../backlog/cloud.md#cld-e02--platform-and-operations) stores no user data, only uptime. A hosted status service would keep its own visitor logs; provider not chosen.

## 10. Services in the plans but not in plans/08

Each of these sends data to something we run, or could. [plans/08 §4](../plans/08-cloud-services.md#4-services) lists none of them.

| Job | Where it appears | What it would see | Recommendation (Draft, awaits Sean) |
|---|---|---|---|
| Reachability probe | [experience/05 §S4](../experience/05-roles-and-server-journeys.md#s4-remote-access) "outside probe"; [SRV-123](../backlog/server.md) | Server's public IP and port | Add to Directory. Keep no results; 14-day logs. |
| Upload speed test | [plans/01 §4.2](../plans/01-server.md#42-key-screens-and-states) | Server IP, throughput | Add. Keep nothing, or use a third party with disclosure. |
| Update feed | [experience/05 §S8](../experience/05-roles-and-server-journeys.md#s8-health-monitoring-and-updates) "channel feed"; [SRV-196](../backlog/server.md) | Server IP and version on each check | Static files, no server ID in the request, no IP logging. Must fail safely when blocked. |
| Crash reports | [APL-124](../backlog/apple.md), [AND-126](../backlog/android.md) "our endpoint" | Device, app version, stack traces | Send to the user's server by default; don't run ours at 1.0. |
| Opt-in telemetry | [SRV-182](../backlog/server.md) | Whatever is opted in | Inventory separately before it is built. |
| Support bundles | [SRV-153](../backlog/server.md) | Redacted logs | No intake service. The user sends the file by their own choice. |
| Plugin catalogue and signing | [SRV-132](../backlog/server.md), [plans/01 §7](../plans/01-server.md) | Server IP, plugin list if requested | Static signed index; no per-server request. |
| Aggregate active servers from DNS renewals | [product/00 §8.5](../product/00-product-plan.md#85-retention-and-adoption-needs-a-decision-dr-46) | A single count | Allowed only if [DR-46](../product/00-product-plan.md#125-experience-and-server-journey-questions) says so. Publish the number. |

## 11. What must never be stored

[CLD-072](../backlog/cloud.md#cld-e08--never-required-guarantee) should fail if any of these appears in a cloud database or log:

Titles · file names and paths · library names or sizes · playback events · watch history · guest or profile names · owner or user passwords · media, artwork or thumbnails · search queries · session-level relay records · plain-text push content.

## 12. Timing conflict

**Privacy notice comes too late.** [CLD-005](../backlog/cloud.md#cld-e01--charter-privacy-and-decisions) and [PGM-014](../backlog/program.md#pgm-e02--legal-and-licensing) are Phase 5. But Directory and DNS handle IP addresses from the alpha at Phase 1 ([CP-1.3](../product/01-roadmap.md)). IP addresses are often treated as personal data (verify with counsel). **Recommendation:** publish a short notice, drawn from this file, before any alpha household links a server.

## Proposed tickets

IDs are placeholders.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CLD-NEW-b | Alpha privacy notice drawn from the inventory | docs | P0 | 1 | S | CLD-002 | D17 | Live before the first alpha household links a server; matches the inventory. |
| CLD-NEW-c | Encrypted "server offline" push held by the cloud | feature | P1 | 3 | S | CLD-051 | D17, S12 | Offline alert arrives when check-ins stop; cloud stored only ciphertext (test). |
| CLD-NEW-d | Separate LAN and remote names, with a private-only option | feature | P0 | 1 | S | CLD-020 | D11, D17, S5 | Clients choose the right name; an owner can publish no public IP (test). |
| CLD-NEW-e | Add the unlisted jobs in §10 to plans/08 or remove them | docs | P0 | 0 | S | CLD-003 | D17 | Every outbound call in the plans maps to a listed service. |
