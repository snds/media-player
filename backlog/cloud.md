# Backlog — Cloud services (`CLD`)

_Plan: [plans/08-cloud-services.md](../plans/08-cloud-services.md). Format: [program plan §8](../plans/00-program-plan.md#8-backlog-structure)._
_Rule for every ticket: the cloud is optional. Nothing here may become required for home use (plan §2)._

### CLD-E01 — Charter, privacy and decisions
Goal: settle what the cloud is allowed to do before building it.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CLD-001 | Draft "free forever" charter including the never-required list | docs | P0 | 0 | S | — | D9, A13 | Charter lists the 9 never-required items; Sean approves. Update 2026-11-09: Sean accepted the charter's five recommendations (`docs/free-forever-charter.md`). Left: lawyer's read before publishing. |
| CLD-002 | Data inventory per service (fields, purpose, retention) | docs | P0 | 0 | S | — | D17, A12 | Every stored field has a purpose and retention period. Provisional 2026-11-09 (Claude's first stab, Sean to refine): Accept `engineering/cloud-data-inventory.md` with its proposed retention periods, and treat its four leaks (public DNS records, public certificate logs, relay connection data, unlisted outside-facing jobs) as design requirements. |
| CLD-003 | Decide which cloud services exist given the business model | decision | P0 | 0 | S | — | A4 | ADR lists services in and out, tied to open decision 1. Provisional 2026-11-09 (Claude's first stab, Sean to refine): Option B: start with the DNS and certificate helper, the directory with a reachability probe, smart links and a static update feed; add relay and push when needed; hold Entitlements; no crash-report service at 1.0; no domain is registered yet. |
| CLD-004 | Relay cost model and free allowance proposal | decision | P0 | 0 | S | — | D11 | Cost per GB per region and proposed free allowance documented. Provisional 2026-11-09 (Claude's first stab, Sean to refine): Working assumption only: run our own relays, give each household 100 GB a month free at up to 8 Mbps, then slow to 2 Mbps up to 300 GB rather than cut off; nothing is rented until relays are measured. |
| CLD-005 | Publish privacy page in plain language | docs | P0 | 5 | S | CLD-002 | D17 | Page published; matches data inventory exactly. |

### CLD-E02 — Platform and operations
Goal: small, cheap, reliable services that are easy to run.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CLD-010 | Infrastructure as code for staging and production | infra | P0 | 1 | M | CLD-003 | — | Both environments created from code; teardown and rebuild tested. |
| CLD-011 | Shared Rust service template (axum, auth, metrics, logs) | infra | P0 | 1 | S | CLD-010 | — | New service scaffolded in < 1 h from template. |
| CLD-012 | Public status page | infra | P0 | 1 | S | CLD-010 | — | Status page shows each service's uptime. |
| CLD-013 | Log retention and IP minimisation | infra | P0 | 1 | S | CLD-002 | D17 | Logs older than 14 days deleted automatically (tested). |

### CLD-E03 — Accounts and directory
Goal: optional identity that lets apps find your servers from anywhere.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CLD-030 | Optional account with passkey sign-in | feature | P1 | 1 | M | CLD-011 | D10, A7 | Account created with a passkey; no password required. |
| CLD-031 | Server registration with server key pair | feature | P0 | 1 | M | CLD-011 | D10 | Server registers without sending any owner password. |
| CLD-032 | Directory: server ID → addresses and iroh node ID | feature | P0 | 1 | M | CLD-031 | J3, D11 | App resolves a linked server's current address in < 500 ms. |
| CLD-033 | Link and unlink server from account | feature | P1 | 1 | S | CLD-030, CLD-031 | D10 | Unlinking removes all directory data for that server within 1 h. |
| CLD-034 | Account web page: servers, devices, data export, delete | feature | P1 | 5 | M | CLD-030 | D17 | User exports and deletes account; deletion completes within 30 days. |

### CLD-E04 — DNS and certificates
Goal: valid HTTPS names for every server without user setup.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CLD-020 | DNS-01 helper for `<server-id>.<domain>` Let's Encrypt certificates | feature | P0 | 1 | M | CLD-031 | D11 | Server obtains and renews a certificate without user action. |
| CLD-021 | Dynamic DNS updates from servers | feature | P0 | 1 | S | CLD-020 | D11 | Address change reflected in DNS within 2 min. |
| CLD-022 | Fallback certificate provider and renewal retries | infra | P1 | 5 | S | CLD-020 | — | Renewal succeeds when primary provider is blocked (test). |

### CLD-E05 — Relay
Goal: remote access for strict networks, priced at cost, never reading content.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CLD-040 | iroh relay deployment, one region | infra | P0 | 2 | M | CLD-010, SRV-008 | D11, A6 | Apps behind CGNAT reach server through relay. |
| CLD-041 | Relay metering per server ID and caps | feature | P0 | 2 | M | CLD-040 | D11 | Bytes counted per server; cap enforced with clear in-app message. |
| CLD-042 | Relays in 3 regions (US, EU, APAC) with routing | infra | P0 | 3 | M | CLD-040 | D11 | App picks nearest relay; failover tested. |
| CLD-043 | Free relay allowance per household | feature | P0 | 3 | S | CLD-041, CLD-004 | D9 | Allowance honoured; no paywall to reach own media within it. |
| CLD-044 | Open-source the relay and self-host guide | docs | P1 | 5 | S | CLD-040 | D10 | Owner runs own relay from one container using the guide. |
| CLD-045 | Relay load test and cost report | test | P0 | 3 | S | CLD-042 | — | Report shows cost per stream-hour per region. |

### CLD-E06 — Push notifications
Goal: optional alerts that the cloud cannot read.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CLD-050 | Push dispatcher for APNs and FCM | feature | P1 | 3 | M | CLD-011 | J7 | Server-originated push arrives on iOS and Android in < 10 s. |
| CLD-051 | Server-encrypted push payloads | feature | P1 | 3 | S | CLD-050 | D17 | Cloud stores and forwards only ciphertext (test). |
| CLD-052 | Push opt-in per device and per event type | feature | P1 | 3 | S | CLD-050 | D17 | User turns off each event type; no further pushes sent. |

### CLD-E07 — Invites and smart links
Goal: an invite link that gets a guest watching in under 3 minutes.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CLD-055 | Smart-link service `go.<domain>/i/<code>` | feature | P0 | 2 | M | CLD-032 | J6, D12 | Link opens installed app or correct store on iOS, Android, Apple TV via phone, web. |
| CLD-056 | Invite landing page states (open, expired, revoked, used) | design | P0 | 2 | S | — | J6, D12 | Each state has plain copy and one action; never asks for an account. |
| CLD-057 | Deferred deep link after app install | feature | P1 | 3 | M | CLD-055 | J6 | Fresh install opens straight into the invite flow. |
| CLD-058 | Localize landing pages | feature | P1 | 5 | S | CLD-056 | — | Pages available in launch languages. |

### CLD-E08 — Never-required guarantee
Goal: prove in CI that home use never depends on our cloud.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CLD-070 | Offline-cloud CI scenario (block our domains) | test | P0 | 1 | M | SRV-191 | D10, A4 | J1, J3, J4, J6 (direct), J9, J16 pass with our domains blocked. |
| CLD-071 | Cloud-outage chaos test for all clients | test | P0 | 3 | M | CLD-070 | D10 | Each client keeps home playback working during simulated outage. |
| CLD-072 | Privacy assertion tests (no forbidden fields stored) | test | P0 | 1 | S | CLD-002 | D17 | Tests fail if titles, file names or playback events are stored. |

### CLD-E09 — Entitlements (only if the business model needs them)
Goal: paid features checked offline, never gating home use.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CLD-080 | Signed entitlement tokens verified offline by server | feature | P2 | 5 | M | CLD-003 | D9 | Server validates token with no network; tampered token rejected. |
| CLD-081 | Grace period on network failure | feature | P2 | 5 | S | CLD-080 | D9 | Paid features keep working 30 days without cloud contact. |
| CLD-082 | Plans page showing free-forever list first | design | P2 | 5 | S | CLD-001 | D9 | Free list appears above any price. |

### CLD-E10 — Security and later phases
Goal: reviewed before launch; ready for federation.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CLD-090 | External security review of cloud services | test | P0 | 5 | M | CLD-040, CLD-055 | — | No open high/critical findings at 1.0. |
| CLD-091 | Abuse handling process and relay terms of use | docs | P0 | 5 | S | CLD-041 | — | Published process; legal-request playbook written. |
| CLD-060 | Federation directory: server-to-server invites | feature | P1 | 6 | L | CLD-032 | — | Two owners share a library via server-to-server invite. |
| CLD-061 | Opt-in encrypted watch-state backup | feature | P2 | 6 | M | CLD-030, SRV-090 | D8 | Restored server recovers history from encrypted backup; cloud cannot read it. |
| CLD-062 | Live TV guide-data proxy (if licensing needs it) | feature | P3 | 7 | M | — | J15 | Guide data reaches servers within licence terms. |
