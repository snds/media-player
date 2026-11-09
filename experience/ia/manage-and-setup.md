# Manage surface and setup flows

_Status: **Provisional: Claude's first stab on 2026-11-09, at Sean's request; Sean may refine.** Ticket: [WEB-070](../../backlog/web.md#epic-web-e05--admin-console). Written flows only. Written 2026-11-04. Input to [SRV-140](../../backlog/server.md#srv-e14--admin-console-design-specs-built-by-web-team), whose card sort hasn't run ([kit](admin-card-sort.md))._

## Answer first

Manage has seven areas: **Overview · Libraries · People · Playback · Remote access · Server · Plugins (when they exist).**
It starts from [plans/01 §4.1](../../plans/01-server.md#41-information-architecture), and adds things that the journeys need but the map leaves out.
Setup is six steps, with only one required: creating the owner.

The map is a hypothesis until admins sort the cards.
**What remains for WEB-070:** "Approved flows for wizard, libraries, users, remote access, health." Flows exist as drafts here, and approval is Sean's.
**What remains for SRV-140:** the card sort with 6 admins. It can't run yet, because nobody has been recruited.

Failure wording isn't repeated here. It lives in [experience/05](../05-roles-and-server-journeys.md).

---

## 1. Map

```
Manage                            Who sees it (R1 Owner, R2 Admin, R3 Curator)
├── Overview                      R1 R2      health cards · sessions now · alerts
├── Libraries                     R1 R2 R3*  list · add · scan · settings per library
│   ├── Needs review              R1 R2 R3   unmatched and low-confidence items
│   ├── Collections and artwork   R1 R2 R3   added
│   └── Requests                  R1 R2 R3   added; member and guest requests
├── People                        R1 R2
│   ├── Users and profiles        roles, limits, child profiles, PINs
│   ├── Invites                   create, pending, accepted, revoke
│   ├── Devices                   approve queue, paired devices, revoke
│   └── Access tokens             added; for automation (R8)
├── Playback                      R1 R2
│   ├── Sessions                  live; timeline; fix cards
│   ├── History                   per user, per device
│   └── Video conversion          hardware, limits, cache, test
├── Remote access                 R1 R2      status · method · speed test · advanced
├── Plugins (Phase 5–6)           R1 R2      installed · permissions · logs
└── Server                        R1 (R2 where marked)
    ├── General                   name, language, updates
    ├── Metadata sources          added; provider keys (R2)
    ├── Backup and restore        schedule, restore, recovery kit
    ├── Move from another server  Plex, Jellyfin, Emby
    ├── Security                  sign-in methods, sessions, audit log
    ├── Privacy and connections   added; what leaves this server, per service
    └── Diagnostics               logs, support bundle (R2)
```

`*` Curators see Libraries for metadata only: no adding folders, no settings.
**Rule:** the watch surface never mixes with this one, and watch-only users never download this code ([WEB-082](../../backlog/web.md#epic-web-e05--admin-console)).
Words follow [plain language](../05-roles-and-server-journeys.md): "Video conversion", not "Transcoding", except inside details panels (recommendation; the card sort tests it).

### Phone width
Only these appear: Overview, Sessions with timeline, Devices approval, Invites ([plans/01 §4.3](../../plans/01-server.md#43-design-deliverables)). Everything else offers: "Open this on a computer for the full view," and still works when zoomed.

### Added to the map, and why

| Added | Needed by |
|---|---|
| Requests | [experience/05 §2.2, §S7](../05-roles-and-server-journeys.md#s7-kids-profiles-and-curation) |
| Collections and artwork | R3 in [experience/05 §2.1](../05-roles-and-server-journeys.md#21-role--surface-matrix-which-jobs-happen-where) |
| Access tokens | [SRV-221](../../backlog/server.md); R8 tokens are "created here" |
| Metadata sources | [SRV-051](../../backlog/server.md) needs a place to add a key |
| Privacy and connections | [plans/08 §5](../../plans/08-cloud-services.md#5-design-plan), and the "visible outbound-connection list" asked for in [niche-players Part C](../../research/competitive/niche-players-and-pain-points.md#part-c--jobs-to-be-done-and-user-segments) |

## 2. Setup wizard

**Start:** the service starts and opens a local page, with a QR to continue on a phone ([S1](../05-roles-and-server-journeys.md#s1-first-time-setup-j1--common-flow)). Budget: first play on a TV in ≤ 10 min.

### Step 1. Welcome
Choose: **Set up a new server** (focused) · **Restore a backup** · **Move from Plex, Jellyfin or Emby.**
Restore ships in Phase 4 and import in Phase 5, so before then only the first shows ([SRV-171](../../backlog/server.md), [SRV-173](../../backlog/server.md)).
**States:** on the server machine · from a phone by QR · from another computer.

### Step 2. Name the server and create the owner (required)
1. Enter a server name.
2. See the consent: "Get a secure address for this server? This tells our service your server's ID and internet address, nothing else." On by default, if [DR-18](../../product/00-product-plan.md#123-engineering-decisions-e1e16) says so.
3. Create the owner. A secure page offers a passkey. Otherwise a password, with "add a passkey later" ([S5](../05-roles-and-server-journeys.md#s5-https-for-the-lan-web-app)).
4. If the owner says no to the secure address, list in plain words what won't work.

No cloud account appears here (see conflict 2).

### Step 3. Add folders
1. Pick a folder or a network share.
2. The server suggests a type with a confidence level. The owner confirms.
3. Readable files are checked straight away. Failures name the fix ([S1](../05-roles-and-server-journeys.md#s1-first-time-setup-j1--common-flow)).

**Skip:** allowed, and TVs then show "no folders yet".

### Step 4. Scan starts
Items appear in under 30 s, and the scan continues in the background. The hardware test runs silently. Nothing blocks moving on.

### Step 5. Remote access
1. "Testing…", with a verdict within 20 s.
2. One of: **Friends can reach this server** with method and quality · **Works through our relay** with a speed note · **Didn't work** with one named fix · **Skipped.**

### Step 6. Next steps
Install on your TV (store links and QR) · Invite someone · Save your recovery kit.

## 3. Everyday flows

### F1. Health check
1. Open Overview. Cards show: storage, scan, remote access, conversion, updates, backups, plugin errors, certificate.
2. Each card has one sentence and one action.
3. Critical cards come first. Healthy cards shrink.
4. From a phone alert: open the card directly.

**Budget:** see the state of the server in 5 s (assumption).

### F2. Add a library
Libraries → Add → pick folder → confirm type → scan runs. The list shows counts and "12 need review".

### F3. Fix a wrong match
Needs review → pick an item, with the reason shown → Fix match → search by title, year or ID → preview → Apply.
**Budget:** 3 actions ([SRV-145](../../backlog/server.md#srv-e14--admin-console-design-specs-built-by-web-team)). Locks survive rescans.

### F4. Add a user or child
People → Users and profiles → Add → choose Member or Child.
For a child: name, age, ceiling, libraries, bedtime, PIN, then Preview as child ([S7](../05-roles-and-server-journeys.md#s7-kids-profiles-and-curation)).
**Budget:** ≤ 2 min for a child.

### F5. Invite someone
People → Invites → Create → libraries → limits → expiry → link, QR and code → system share.
**Budget:** under 30 s ([SRV-143](../../backlog/server.md#srv-e14--admin-console-design-specs-built-by-web-team)). Warn if remote access is off.

### F6. Approve or remove a device
Phone alert, or People → Devices → Approve → choose a landing profile.
Revoke signs the device out within 10 s ([WEB-074](../../backlog/web.md#epic-web-e05--admin-console)).

### F7. Answer "why did it buffer?"
Alert or report → Playback → Sessions → the session's timeline → cause → one fix button.
**Budget:** ≤ 60 s ([S11](../05-roles-and-server-journeys.md#s11-why-did-that-buffer--the-admins-half-j12)).

### F8. Fix remote access
Remote access → current verdict → the one named fix → retest. Expert options stay under Advanced.

### F9. See what leaves the server (new)
Server → Privacy and connections lists each cloud service, on or off, and one sentence on what it sends. Each has an off switch and says what stops working. It matches the [data inventory](../../engineering/cloud-data-inventory.md).

### F10. Back up, restore, move
As [S9](../05-roles-and-server-journeys.md#s9-backup-move-and-recover-j16). Admin console only.

## 4. Decisions awaiting Sean

All **Draft, awaits Sean**.

| # | Question | Recommendation |
|---|---|---|
| 1 | Accept the five additions to the map? | Yes, subject to the card sort |
| 2 | "Video conversion" or "Transcoding"? | Plain words, with the technical term in brackets where people search for it. Test with admins, since many will know "transcoding" |
| 3 | Recovery kit at Step 6, before Phase 4? | Bring a minimal kit forward to alpha (conflict 3) |
| 4 | Should curators see Overview? | No |
| 5 | Is a phone-width console also in the alpha? | Yes. Weekly admin jobs happen on the phone |

## 5. Conflicts found

| # | Where | Conflict | This draft follows |
|---|---|---|---|
| 1 | [plans/01 §4.1](../../plans/01-server.md#41-information-architecture) vs [plans/03 §4.1](../../plans/03-web-and-tv-web.md) | Two different maps. plans/03 has Devices, Logs and Backup at the top level. | plans/01, because SRV-140 names it |
| 2 | [plans/01 §4.2](../../plans/01-server.md#42-key-screens-and-states) and [J1](../../docs/02-user-journeys.md) "link cloud account" vs [S5](../05-roles-and-server-journeys.md#s5-https-for-the-lan-web-app) "secure address, no account" | Two cloud questions in one step, and the [draft ADR](../../docs/adr/CLD-003-cloud-services.md) defers the account | One question |
| 3 | [S9](../05-roles-and-server-journeys.md#s9-backup-move-and-recover-j16) prompts the recovery kit in setup, but [SRV-172](../../backlog/server.md) is Phase 4 | Alpha owners could be locked out with no kit, and the cloud can't help them | Shown, pending decision 3 |
| 4 | [WEB-081](../../backlog/web.md#epic-web-e05--admin-console) and plans/03 say plugins in Phase 6. [plans/01 §7](../../plans/01-server.md#7-milestones-by-phase) and [S10](../05-roles-and-server-journeys.md#s10-plugin-management) say Phase 5. [product/00 §7.3](../../product/00-product-plan.md#73-per-feature-area) says "if ready". | Timing unclear | "When they exist" |
| 5 | [plans/01 §4.3](../../plans/01-server.md#43-design-deliverables) says test with 6–8 non-technical admins; the SRV-140 card sort says 6 admins | Different groups and methods. Both can stand | Both |
| 6 | [WEB-070](../../backlog/web.md#epic-web-e05--admin-console) and [SRV-140](../../backlog/server.md#srv-e14--admin-console-design-specs-built-by-web-team) | Both own the same map, and SRV-141–146 wait on the card sort | Treat this draft as v0 so design isn't blocked. Sean to confirm |

## Proposed tickets

IDs are placeholders.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| WEB-NEW-a | "Privacy and connections" page | feature | P1 | 1 | S | CLD-002, WEB-071 | D17, charter | Lists each cloud service, its data and an off switch; matches the data inventory. |
| SRV-NEW-b | Minimal recovery kit for the alpha | feature | P0 | 1 | S | SRV-030 | D10, J16 | An alpha owner regains access with the kit alone, with no cloud. |
| SRV-NEW-c | Member request queue | feature | P2 | 2 | S | SRV-036 | exp/05 §S7 | Requests land in one queue with approve and decline. I found no server ticket covering this. |
