# Autonomous build plan

_Written 2026-11-07 at Sean's request: "a plan that is independent of human approvals", with several agents moving through as much work as possible without Sean's input._

## The answer first

**Four lanes of agents work in parallel, each on its own branch, one ticket (a "slice") at a time.** Claude coordinates: it checks every slice itself, merges it to `main` once CI passes, updates the ticket rows and the [build tracker](https://claude.ai/artifact/6qTWB9VVzDdHftZbAaGpMQ), and starts the lane's next slice. Sean isn't asked anything along the way.

**What no agent does** is anything only Sean can do: buy or handle hardware, spend money, choose the visual direction or funding model, sign anything, hold store accounts, or judge picture and sound. Legal answers count as unavailable ([DR-54](05-decision-recommendations.md)): agents write a cautious assumption in [the legal check list](../docs/legal-check-list.md) and keep going. A ticket that truly can't move without Sean is **parked** in the list below with one line on why, and the lane moves on.

**How to stop it:** say "stop the lanes". Each agent finishes or drops its current slice, and nothing more is merged.

## How work gets to `main`

**Approved by Sean on 2026-11-07** ("Yes, merge after checks"): a standing approval for this plan to commit, push lane branches, open pull requests, and merge them to `main` after the checks below. It doesn't cover tags, releases, store submissions, or anything outside this repository. It ends when Sean says "stop the lanes".

1. **One slice, one branch, one pull request.** A lane works in its own git worktree on `lane/<name>/<ticket>`, cut from the latest `main`.
2. **The lane agent proves its slice.** Format, lint and every test target, including the real-FFmpeg runs where it touches media. It pushes the branch and opens a pull request with its test counts and what it couldn't test.
3. **Claude checks it independently.** It reruns the checks itself, removes the new guards one at a time to confirm a test catches each, and reads the diff for clean-room and privacy problems. Then it confirms GitHub CI passed on Linux, macOS and Windows.
4. **Claude merges, squashed, to `main`,** regenerates `backlog/tickets.csv`, and updates the tracker. A slice that fails any step goes back to its lane with the failure. It's never merged on a "probably".
5. **Nothing is reported as passed that wasn't seen passing.** A gate that needs a device stays open, with the result labelled "this Mac", "simulator" or "CI".

## Rules every lane agent gets

- **Clean room ([DR-50](05-decision-recommendations.md)).** Never open `_teardown-cache/`, `research/teardown/` or any GPL source. Only this repo, official docs and public standards. Claude ran the teardown, so Claude writes no product code itself. Fresh agents do.
- **Synthetic test media only.** No file from outside the repo, and never Sean's own films.
- **No visible windows,** no real players, no devices.
- **One slice at a time,** ending in a pull request and a short report: files changed, test counts, what wasn't tested, and the ticket text written.
- **Ticket rows** are updated in the same pull request, in the backlog's plain style. `tickets.csv` is left to Claude, so lanes don't conflict over it.
- **Before each push:** rebase on `main`, and remove any stray `server/crates/.claude` folder (it breaks the Cargo workspace).

## The lanes

Each lane starts by checking its tickets against the code, because the backlog doesn't track progress consistently: much of SRV-010 to SRV-035 already exists. Each slice is one ticket, or a few small ones together.

### Lane A — Server playback and delivery
Picks up after [SRV-283](../backlog/server.md) (plain Matroska, in progress now).
1. SRV-223: signed short-lived media links, so AirPlay and Cast receivers can play.
2. SRV-290: count direct file reads against a profile's streams and its download right.
3. SRV-282: build the keyframe index during the library scan.
4. SRV-289, SRV-284, SRV-287, SRV-288: test timing and session fixes.
5. SRV-286: let admins stop other people's playback.
6. SRV-285: FFmpeg tests in CI on macOS and Windows.
7. SRV-078: a segment cache size cap across all sessions.

### Lane B — Server library and platform
1. Audit SRV-010 to SRV-058 against the code. Mark what's met, and list the gaps.
2. Close the Phase 1 gaps in this order:
   - jobs (SRV-015)
   - scan, watch and fingerprints (SRV-040 to SRV-044)
   - search and home rails (SRV-046, SRV-047)
   - the WebSocket event channel (SRV-022)
   - discovery (SRV-024)
   - rate limits (SRV-026)
   - generated clients (SRV-021)
3. Matching from local sources only: NFO files, embedded tags and file names (SRV-050, SRV-054, SRV-055). The TMDB provider (SRV-051) is built behind a bring-your-own key and tested against recorded synthetic answers. The commercial licence question (SRV-059) stays parked.
4. Item ratings, read from NFO files and tags, which unblock SRV-291 (rating ceilings). Lane A picks that up once ratings exist.

### Lane C — Shared core
1. Audit CORE tickets against `core/crates`.
2. CORE-020, CORE-021, CORE-022: the typed API client from the server's OpenAPI document, with retries and the event channel.
3. CORE-080: the error catalogue.
4. CORE-082: the local log ring buffer.
5. CORE-090: a fake server and network-conditions harness.
6. CORE-041, CORE-042, CORE-043, CORE-045: decision engine gaps found by the audit.
7. CORE-033, CORE-034, CORE-036: the sync event log and merge rules. The Start-over rule uses Claude's working call (rule B, CORE-148) until Sean decides, and the code keeps both rules easy to swap.
8. CORE-010, CORE-011: build the Apple and Android packages in CI.

### Lane D — Web browser alpha (logic first)
The goal is a browser that plays a film from a dev server, end to end, in an automated headless test. Screens use the existing tokens and plain layouts. Final visuals wait for the visual direction ([DS-005](../backlog/design-system.md)), so nothing here locks a look in.
1. WEB-010: the TypeScript client generated from OpenAPI.
2. WEB-013, WEB-014: the player adapter interface, and a browser capability probe that sends the server's `DeviceCaps` report.
3. WEB-051: an MSE player with hls.js, and native HLS in Safari.
4. WEB-056: a stream details panel showing the decision reasons.
5. WEB-011: a cache-first data layer.
6. WEB-007: bundle-size and performance budgets in CI.
7. A thin browse-to-play path: library list, then details, then play. That's an end-to-end test against the real server binary with a synthetic library.

## Parked: needs Sean

Waits in the tracker's "Needs you" filter. No lane blocks on it.
- **Devices and money:** every hardware gate (DR-48).
- **Your decisions:**
  - funding model (PGM-005)
  - visual direction (DS-003, DS-005)
  - product name (PGM-002)
  - Apple purchase model (APL-010)
  - libre flavour (AND-011)
  - Start-over rule (CORE-148)
  - token resolver (DS-165)
- **Counsel:** LGPL in stores (PGM-010), and the Atmos route (PGM-038, APL-011).
- **The 32 drafts waiting for your review.**

## Order and limits

- **Lanes run side by side,** each with one slice open at a time. Lanes A and B both touch `server/`, so each rebases before its pull request, and Claude merges one at a time.
- **About four agents at once,** plus Claude coordinating.
- **When a lane runs out of work** that needs nothing from Sean, it stops, and Claude says so.
- **Progress shows in three places:** the tracker, the ticket rows, and the workspace session notes after each merge.
