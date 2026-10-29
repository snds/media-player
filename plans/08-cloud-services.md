# Plan 08 — Cloud services (optional)

_Status: plan for review. Nothing is built yet._
_Inputs: [program plan](00-program-plan.md) (decisions A4, A6, A12, A13), [tech-stack §4.10–4.11](../docs/tech-stack-evaluation.md), [major players §4](../research/competitive/major-players.md), [experience deltas](../docs/03-experience-deltas.md) D9, D10, D11, D12, D17._
_Backlog: [backlog/cloud.md](../backlog/cloud.md) (prefix `CLD`)._

## 1. The answer first

Our cloud is a **convenience layer, never a dependency**.
It does five small jobs: help apps **find** servers, help remote viewers **connect** (DNS names, certificates, relay), send **push** notifications, turn invites into **smart links**, and — only if the business model needs it — check **entitlements** (what a household has paid for).

It **never stores media, never sees what anyone watches, and is never needed to play at home.**
If our cloud disappeared tomorrow, every household would keep working on its own network, and direct remote access would keep working too.

This is the direct answer to Plex's two biggest trust problems: the paywall on reaching your own media (D9) and the cloud being required for sign-in and sharing (D10).

## 2. What the cloud must NEVER be required for

Written into the "free forever" charter (A13) and enforced by tests (CLD-E07):

1. Installing or setting up a server.
2. Signing in at home, creating users or profiles.
3. Browsing, searching or playing anything on the home network.
4. Watch history, resume points or sync between devices on the same server.
5. Pairing a TV or new device on the home network.
6. Remote access when the server is directly reachable (port mapped or user-managed domain).
7. Inviting a guest by direct server link or code.
8. Backing up or restoring a server.
9. Reading or exporting your own data.

**Test:** a CI scenario blocks all traffic to our domains and runs journeys J1, J3, J4, J6 (direct mode), J9 and J16. All must pass.

## 3. Goals and non-goals

### Goals
- **Directory:** a server can register (opt-in) so an owner's apps find it from anywhere.
- **Connectivity:** stable DNS names and certificates for servers; peer-to-peer coordination; relay as the last resort, priced at cost.
- **Push:** optional notifications (new episode, invite accepted, server problem) through Apple and Google push services.
- **Invite smart links:** one link that opens the right app store or the installed app, then joins the server.
- **Entitlements:** only if the business model includes paid features; must degrade safely when offline.
- **Privacy by design:** minimal data, short retention, published data inventory.

### Non-goals
- Media storage, transcoding or caching in the cloud.
- A social graph, activity feeds or "what your friends watched" (Plex's Discover Together lesson).
- Ads, recommendations from viewing data, or selling data.
- Account-required sign-in for apps.

## 4. Services

| Service | What it does | Data it holds | If it's down |
|---|---|---|---|
| **Account (optional)** | One identity to see all your servers across devices | Email or passkey, list of linked server IDs | Apps fall back to LAN discovery and saved server addresses |
| **Directory** | Server ID → current reachable addresses and iroh node ID | Server ID, public key, last addresses, last-seen time | Saved addresses still work; LAN works |
| **DNS + certificates** | `<server-id>.<ourdomain>` names; DNS-01 challenge helper for Let's Encrypt | Server ID, current public IP | Existing certificates keep working until expiry (90 days); renewal retries |
| **Relay** | Forwards encrypted traffic when peer-to-peer fails | Byte counts per server for billing/caps; no content (end-to-end encrypted) | Remote viewers behind strict NAT can't connect; direct and P2P still work |
| **Push** | Sends notifications to phones/TVs | Device push tokens per server, opaque payloads | No notifications; nothing else breaks |
| **Smart links** | `go.<ourdomain>/i/<code>` → app or store → join server | Invite code → server ID mapping, expiry | Invite by direct link or code still works |
| **Entitlements (conditional)** | Signed licence tokens the server verifies offline | Household ID, plan, expiry | Last valid token honoured for a grace period (proposed 30 days); free features never gated |
| **Status page** | Public uptime of cloud services | — | — |

## 5. Design plan

The cloud is mostly invisible. Its user-facing surfaces are:

| Surface | Screens and states |
|---|---|
| **Link cloud account** (setup wizard step 2, Settings) | Off (default) · Linking · Linked · Unlinked. Copy explains exactly what is shared and what isn't. |
| **Remote access** (admin console) | Shows method; when relay is in use: "Using relay — speed limited to X Mbps. Direct connection would be faster: [fix]". Relay opt-out toggle. |
| **Invite landing page** (`go.<ourdomain>/i/...`) | Device detection → "Open in app" / "Get the app" (correct store) / "Watch in browser". Expired, revoked and already-used states. Never asks for an account. |
| **Account web page** (minimal) | Linked servers, devices with push enabled, data export, delete account. |
| **Privacy page** | Plain-language data inventory per service, retention, and the "never required" list. |
| **Plans page** (conditional) | Only if the business model needs it; shows the free-forever list first. |

Design rule: any screen that involves the cloud says, in one sentence, what data leaves the house.

## 6. Engineering plan

### 6.1 Architecture
- Small Rust services (axum) sharing crates with the server where possible.
- Postgres for account/directory; Redis-free design (keep ops small).
- Relay: iroh relay servers in 3 regions at launch (US, EU, APAC), horizontally scalable, bandwidth metered per server ID.
- DNS: authoritative DNS provider with API; our helper only proxies DNS-01 TXT records for the server's own name.
- Push: APNs and FCM through one dispatcher; payloads are encrypted by the server so the cloud cannot read them.
- Infrastructure as code; two environments (staging, production).

### 6.2 Security and privacy
- Servers authenticate to the cloud with their own key pair (created at install); no owner password ever reaches the cloud.
- All relay traffic is end-to-end encrypted between app and server (iroh/QUIC with TLS); the relay sees encrypted packets only.
- Data minimisation: no titles, no file names, no playback events.
- Retention: relay byte counters 90 days; directory addresses overwritten on change; logs 14 days without IPs beyond what's needed for abuse handling.
- Abuse handling: relay rate limits and per-server caps; a process for legal requests that can only ever disclose the little we hold.
- External security review before launch.

### 6.3 Cost model (relay "at cost")
- Peer-to-peer is expected to succeed for most connections; relay only for strict NATs.
- Free relay allowance per household (proposed: enough for one 1080p remote stream at a time) to keep the "remote access is never paywalled" promise honest.
- Above that: either self-host a relay (documented, one container) or pay a published at-cost rate. Exact numbers are a business-model decision (program plan open decision 1).

### 6.4 Entitlements (only if needed)
- Signed tokens (Ed25519) the server verifies offline. Clients ask their server, never the cloud.
- Grace period on network failure. Never gate: home playback, remote access to your own media, users, sync, backups.

### 6.5 Reliability targets
Directory and DNS 99.9%; relay 99.5% per region; push best-effort. A cloud outage must never stop home playback (tested by CLD-E07).

### 6.6 Testing
Contract tests between server and each service; chaos tests (cloud unreachable) run as part of the server's CI; load tests for relay throughput; privacy tests that assert no forbidden fields are stored.

## 7. Risks

| Risk | Mitigation |
|---|---|
| Relay costs grow faster than revenue | Peer-to-peer first; caps; self-hosted relay; at-cost pricing published |
| Users don't trust any cloud | Off by default; full function without it; published data inventory; open-source the relay |
| Abuse of relay for piracy distribution | Caps per server; only authenticated server↔app pairs; terms of use |
| DNS/certificate provider rate limits | Batched renewals; fallback provider |
| Push service changes (APNs/FCM) | One dispatcher; easy to swap |

## 8. Milestones by phase

| Phase | Cloud milestones |
|---|---|
| 0 | Data inventory and charter draft; decide which services exist given the business model; relay cost model. |
| 1 | Directory, DNS + certificate helper, account (optional), status page, offline-cloud CI test. |
| 2 | iroh relays in one region; device-pairing via directory; smart links v1. |
| 3 | Push dispatcher (mobile); relay in 3 regions. |
| 4 | — (no desktop-specific needs) |
| 5 | Security review; privacy page; entitlements (if needed); invite landing pages localized; public 1.0. |
| 6 | Federation directory support (server-to-server invites); encrypted watch-state backup (opt-in). |
| 7 | Live TV guide-data proxy (if licensing requires a central fetch). |
