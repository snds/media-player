# Backlog: web app and TV web (`WEB`, `TVW`)

Plan: [plans/03-web-and-tv-web.md](../plans/03-web-and-tv-web.md). Format: [program plan §8](../plans/00-program-plan.md).
`WEB` = browser app, admin console and shared web packages. `TVW` = LG webOS, Samsung Tizen and Fire TV Vega OS shells.
Priority: `P0` must for its phase · `P1` should · `P2` could · `P3` later. Size: `S` ≤ 3 days · `M` ≤ 2 weeks · `L` ≤ 4 weeks · `XL` split first.

### Epic WEB-E01 — Foundations and spikes
Stand up one web codebase that every shell can use.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| WEB-001 | Create web monorepo (Solid, TypeScript, Vite) with apps and packages layout | infra | P0 | 0 | S | — | A10 | Browser app builds and deploys a hello screen from CI. Partly met: the hello screen builds in CI (web CI run 42042751566 passed on `main` on 2026-11-05). Nothing deploys, because no host is chosen. |
| WEB-002 | Spike: Solid rail screen performance on 2021 LG and Samsung | spike | P0 | 0 | M | WEB-001 | D5 | Focus ≤ 100 ms p95 and scroll ≥ 50 fps with 6 rails × 30 posters, or fallback recorded. Not started. Needs 2021 LG and Samsung TVs. |
| WEB-003 | Spike: browser direct-play reach on reference library | spike | P0 | 0 | S | WEB-001 | D1 | Share of files needing no video transcode measured per browser. Partly met: per-format results in Chromium 152 only ([spikes/browser-reach/RESULT.md](../spikes/browser-reach/RESULT.md)). No share, because there is no reference library. |
| WEB-004 | Spike: JASSUB ASS rendering on 2021 TVs | spike | P1 | 0 | S | WEB-001 | D7 | Typical anime tracks render with no dropped subtitle frames, or burn-in rule recorded. Not started. Needs 2021 TVs. |
| WEB-005 | Decision: lint rule banning a second UI paradigm | decision | P0 | 0 | S | WEB-001 | — | CI blocks imports of React, jQuery or other UI frameworks. Met on 2026-11-07: `tooling/eslint/no-ui-frameworks.js` and its test fail lint on banned imports, package.json entries and lockfile entries; web CI run 42042751566 passed on `main` on 2026-11-05. |
| WEB-006 | Wire generated CSS-variable tokens from the design system | infra | P0 | 0 | S | WEB-001 | A9 | Token changes flow to the web build with no hand edits. Met on 2026-11-07: `tooling/test/token-flow.test.ts` fails on drift and carries a changed token into the built CSS; web CI run 42042751566 passed on `main` on 2026-11-05. |
| WEB-007 | Bundle-size and performance budgets in CI | test | P0 | 1 | S | WEB-001 | D5 | CI fails when initial JS > 180 KB (browser) or > 220 KB (TV). Partly met on 2026-11-07, browser only: `pnpm test` builds the app and fails when the scripts the page loads first pass 180 KB gzipped (they are about 17 KB now), when any chunk loaded later passes 200 KB (hls.js is about 176 KB), or when hls.js or the capability probe lands in the first download (`web/tooling/test/bundle-budget.test.ts`). The probe now loads on the first Play, which also ends Vite's warning about a dynamic import that split nothing. Missing: the TV budget, because there is no TV build yet (TVW-005), and a run on GitHub CI. |

### Epic WEB-E02 — Shared packages
Build the pieces every shell shares.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| WEB-010 | Generate TypeScript API client and WebSocket events from OpenAPI | feature | P0 | 1 | M | WEB-001 | A3 | Client regenerates in CI; contract tests pass against the server. Partly met: `web/packages/api` is generated from `server/openapi/openapi.json`, and `pnpm test` fails in CI when it drifts. Since 2026-11-07, contract tests run against the real server binary too (`web/e2e`, in CI): the running server reports the same `spec_version` and serves the same document the client was made from, and sign-in, libraries, files, playback start and stop, and a problem answer all match the generated types. Missing: WebSocket events (the server has none yet, SRV-022). |
| WEB-011 | Cache-first data layer on IndexedDB | feature | P0 | 1 | M | WEB-010 | J4, D5 | Home renders from cache before the network returns. Partly met on 2026-11-07: `web/packages/data` keeps the libraries and files the browser app reads in IndexedDB, and the app shows them at once, then the server's answer. Saved answers are kept apart by server, account and profile, deleted at sign-out or when the server ends the sign-in (WEB-105; after a reload, when nobody knows whose they were, every saved answer goes), held to 500 entries, 8 MB and 30 days, and the database has a numbered upgrade path. Unit tests run on an IndexedDB fake. The end-to-end test (`web/e2e`) reloads headless Chromium on this Mac and sees the saved library list while the server's answer is held back, still signed in from the `HttpOnly` cookie since 2026-11-07 (WEB-105), and an empty cache after sign-out. Since 2026-11-08 Home's rails, each library's items and each item's page are read through the same layer (WEB-032, WEB-033, WEB-034); search isn't saved. Since 2026-11-08 a shared-computer sign-in (the server's `shared_computer: true`, WEB-105) writes nothing to IndexedDB and deletes what's there: its answers are kept in memory only (`memoryCache()` in `web/packages/data`), so screens still show what was read a moment ago, until a reload. Missing: a run on GitHub CI. |
| WEB-012 | Live store updates from WebSocket events | feature | P0 | 1 | S | WEB-010 | D8, J13 | Progress from another device appears within 2 s. Met on this Mac on 2026-11-08: the browser app listens to the server's event channel (SRV-022) and updates the open page without a reload. In the end-to-end test (`web/e2e/src/live-updates.e2e.test.ts`, headless Chromium against the real server), progress pushed from another device showed in Continue watching 278 ms later in one run and 267 ms in the next. One connection per device for all of a browser's tabs: the tabs share it through a Web Lock named after the device, the tab holding it passes events to the others on a BroadcastChannel, and the next tab takes over when it closes. Each connection opens with a one-time ticket, never the access token. A dropped connection opens again after a wait that doubles from 1 s to at most 30 s, with jitter, and then reads the screen again. A device signed out (close code 4001) goes straight to the sign-in form and never reconnects; the e2e test saw the form 53 ms and 55 ms after the device was revoked elsewhere. Replaced by another connection (4002), it waits at least a minute, then longer. Events of an unknown type or a newer version are ignored. A watch-state change reads Home's rails and an open item's page again; new or changed items read the rails, the open library and the open item again; a scan shows a quiet progress line to admins. A burst of events costs one read of each. Reads go through the same cache layer, so a shared computer still keeps nothing in IndexedDB. The kids profile heard of the new G film and nothing of the R film. Also fixed: a tab whose access token was dropped because another tab refreshed the shared cookie now refreshes too, instead of failing. Missing: a run on GitHub CI, and pausing while the page is hidden (not needed: one tab holds the connection for all). |
| WEB-013 | PlayerAdapter interface and event model | feature | P0 | 1 | S | WEB-001 | A1 | One interface used by every adapter; documented. Met on 2026-11-07: `PlayerAdapter` and its events in `web/packages/player`, documented in its README, with a contract suite every adapter runs. The fake adapter and the HLS adapter (WEB-051) both pass the suite. |
| WEB-014 | Capability probe package (browser) | feature | P0 | 1 | M | WEB-013 | D1 | Probe reports codecs, HDR and audio to the server at start. Partly met: `web/packages/capabilities` reports codecs, HDR and audio as `DeviceCaps`, checked in headless Chromium and against the Rust type. Since 2026-11-07 the browser app measures it fresh each time Play is pressed and sends it with the start; the end-to-end test (`web/e2e`) checks the report the real server received from headless Chromium. Missing: the test-clip decode, re-probing on a display change, and Chrome, Firefox, Safari and Edge themselves. |
| WEB-015 | Load core decision WASM with TypeScript fallback | feature | P1 | 1 | S | WEB-014 | A2 | Decision runs via WASM where available, TS otherwise, same results. Not started. |
| WEB-016 | Focus package: Solid wrappers over Norigin spatial navigation | feature | P0 | 1 | L | WEB-001 | D5, A10 | FocusRow, FocusGrid and FocusTrap work with D-pad, keyboard and pointer. Not started. |
| WEB-017 | Focus "never lost" recovery and walk tests | test | P0 | 1 | M | WEB-016 | D5 | Automated walk tests on every screen never leave focus on nothing. Not started. |
| WEB-018 | Component library on Ark UI with our tokens | feature | P0 | 1 | L | WEB-006 | A9, A10 | Core components pass axe and keyboard tests. Not started. |
| WEB-019 | Media components: poster card, rail, hero, details header | feature | P0 | 1 | L | WEB-018 | J4 | Components match design specs in all states and both form factors. Not started. |
| WEB-020 | i18n package with plural rules and right-to-left support | feature | P0 | 1 | M | WEB-001 | — | All strings externalised; RTL layout snapshot tests pass. Not started. |

### Epic WEB-E03 — Browser watch experience
Daily watching in a browser, at home and away.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| WEB-030 | Design: browser IA, top bar with pinnable libraries | design | P0 | 1 | M | — | D6, J4 | Approved IA with pin/reorder/hide flows. Not started. |
| WEB-031 | Design: five states for every watch screen | design | P0 | 1 | M | WEB-030 | D4, D5 | Loading, loaded, empty, error, offline designed for each screen. Not started. |
| WEB-032 | Home screen with continue watching, next up and library rails | feature | P0 | 1 | M | WEB-011, WEB-019 | J4, D6 | Rail order matches the core rail spec. Partly met on 2026-11-08: Home in the browser app (`web/apps/browser/src/ItemScreens.tsx`) reads `GET /api/v1/home` and shows the libraries first, a search box, then Continue watching, Next up and Recently added, in the order GP-4 gives. Empty rails are left out. Continue watching says the time left ("38 min left"). Each rail is one tab stop that arrows, Home and End move along, for a keyboard or a TV remote, and each card tells a screen reader its title, kind, year and place ("1 of 12"). The rails are read cache-first like the libraries (WEB-011), kept apart per profile, and a profile's rails never show for the next one. Search (`GET /api/v1/search`) runs after a pause in typing, groups Films, Shows and Episodes with their counts, and says "Nothing called … in your library" when nothing matches. Tests in jsdom, and the end-to-end test (`web/e2e`) in headless Chromium on this Mac against the real server: a kids profile's Home and search show its G film and never the R film. Missing: pinned per-library rails, hiding and reordering (WEB-038, CORE-062), the focused card's backdrop, artwork (the server has none yet), the visual design (DS-005), and a run on GitHub CI. |
| WEB-033 | Library grid with sort, filter and A–Z jump | feature | P0 | 1 | M | WEB-019 | J4 | 10k-item library scrolls at 60 fps (virtualised). Partly met on 2026-11-08: a library opens as a grid from the items route (`GET /api/v1/libraries/{id}/items`), which every profile may read, so members and kids profiles browse too, not only admins. Sort by title (the server's sort title), year or date added; a Films/Shows filter when a library holds both; an A–Z jump that moves focus to the first title under a letter. The grid is one tab stop; arrows move by card and by row, using the layout to count the columns. Read cache-first and kept per profile. Tests in jsdom; the end-to-end test opens the kids profile's library by keyboard in headless Chromium on this Mac and sees only the G film. Since 2026-11-08 the grid is virtualised (`web/apps/browser/src/VirtualGrid.tsx`, sums in `grid-window.ts`): only the rows on screen and three either side are in the page, the focused card stays drawn when a wheel scrolls away from it, and the A–Z jump and End scroll to a card however far down it is. Page Up and Page Down move a screenful. Each card still says its place ("37 of 10000") and its list item carries `aria-setsize` and `aria-posinset`. Cards across follow the window's width. A long library shows its first page at once and grows as the rest arrives, saying "1,800 titles so far"; the route has no sort order or count of its own, so a title-sorted grid still reads every page. A saved full list stays on screen until the fresh one is whole. A new test (`web/e2e/src/library-scroll.e2e.test.ts`) signs in to a stand-in API holding 10,000 synthetic titles and scrolls the grid end to end in headless Chromium on this Mac (Apple M3 Max): no long tasks, median frame 8.3 ms, p95 10.0 ms, no frame over 25 ms, at most 121 cards in the page at once; with the processor slowed 4×, p95 10.1 ms and no long tasks, where the same grid drawn whole (not virtualised) missed frames more than half the time. Missing: the same check on a TV or a slow phone, the Unwatched, Genre and Resolution filters (the items route doesn't carry them yet), loading only what's on screen (needs the server to sort and count), posters, and a run on GitHub CI. |
| WEB-034 | Details pages for movie, show, season and episode | feature | P0 | 1 | M | WEB-019 | J4, J9 | Versions and languages are visible before pressing play. Met on this Mac on 2026-11-08, not yet seen on GitHub CI: the details page (`GET /api/v1/items/{id}`) shows the facts line (year · rating · running time) and summary, then every version with its edition or picture size, picture, each sound track's language, codec and channels, and each subtitle's language. With more than one, the viewer picks which plays; the biggest playable one is chosen first, and one that's missing or unreadable can't be picked. Admins also see each version's file name; nobody else gets a path. A show lists its seasons and a season its episodes, from the same items route; Back goes up the way it came. Play starts the chosen file. Tests in jsdom; in headless Chromium on this Mac the kids profile plays its G film from the details page with real pictures. Missing: Resume and Start over (no positions in the app yet), cast, trailers, "best for this device" from the core engine, and the visual design (DS-005). |
| WEB-035 | Search with grouped results | feature | P0 | 1 | M | WEB-010 | J14 | First results in ≤ 150 ms on LAN. Not started. |
| WEB-036 | Profile picker, kids profiles and PIN entry | feature | P0 | 1 | M | WEB-018 | J10, R6 | Child profiles cannot reach content above their ceiling. Partly met on 2026-11-08: after signing in to an account with more than one profile, the browser app asks "Who's watching?" (`web/apps/browser/src/ProfilePicker.tsx`): one row, a "Kids" tag on child profiles, focus on the last profile used, one tab stop, and arrows, Home and End along the row for a keyboard or a TV remote. The server binds a profile only at sign-in, so another pick is a second sign-in naming it, and the first device is signed out. The choice is remembered for the next sign-in, except on a shared computer, and sign-out forgets it. **Switch profile** asks for the account password first, so a child can't leave a kids profile, and the server shows a child no other profile's name. A profile's saved answers are deleted when it's left, and the next profile never sees them. Tests in jsdom, and the end-to-end test (`web/e2e`) in headless Chromium on this Mac against the real server: the picker, the switch back with the password, and a sign-in naming the kids profile reaching only the film under its ceiling of 10. Since 2026-11-08 the app browses through the items route (WEB-033), and the end-to-end test has the kids profile play its G film and never see the R film on Home, in search, in its library or in any answer. Missing: PIN entry, because the server has no PINs ([SRV-037](server.md)), so the account password stands in; the visual design (DS-005); and a run on GitHub CI. |
| WEB-037 | Personal settings: subtitles style, quality, language | feature | P0 | 1 | S | WEB-018 | J9 | Settings sync to other devices. Not started. |
| WEB-038 | Pin, reorder and hide libraries and rails | feature | P0 | 1 | S | WEB-032 | D6 | User order persists and syncs. Not started. |
| WEB-039 | Pairing approval page for TV device codes | feature | P0 | 1 | S | WEB-010 | J3 | Entering a code pairs the TV in under 60 s end to end. Partly met on 2026-11-08: the local-network half is built, typing a code is not. An admin's account bar has **Devices asking to join**, next to Server overview (only when the server lists `manage_devices`; a 403 shows the not-allowed screen). It lists each TV that asked from the local network ([SRV-039](server.md)): its name, kind, model, address, how long ago it asked, when it runs out, and the short code on its screen to compare. A warning shows when another device or waiting request uses the same name (`same_name_count` above 0), and the server's advice is said on each. **Approve** asks, in a labelled dialog, which profile the TV gets (the admin's own, then each account's they may bind) and whether it plays with nobody signed in; **Turn away** asks to confirm. Focus goes back to the button that opened the dialog. `DEVICE.*` problems are said in plain words. The list is read again at each `pairing.queue_changed` event and when the event channel reconnects, and a request is dropped at its `expires_at` on the screen's own timer. Tests in jsdom (`App.pairing.test.tsx`, `pairing.test.ts`), and the end-to-end test (`web/e2e/src/pairing-queue.e2e.test.ts`, headless Chromium against the real server with `discovery.advertise` on): a TV asking from 127.0.0.1 showed 26 ms and 27 ms after it asked, by the event alone; the approved TV got tokens on the chosen profile at its next poll, and the one turned away was told so. Missing: the page for typing a code (`/api/v1/device-codes/lookup` and `approve`), a timed pairing from a real TV (no app asks yet, and the server listens only on this computer), a real screen reader, and a run on GitHub CI. |
| WEB-040 | Guest invite landing page with smart app links | feature | P0 | 1 | M | WEB-010 | J6, D12 | Guest is watching in < 3 min in moderated tests. Not started. |
| WEB-041 | Music mode in browser: home, album, artist, queue, now playing | feature | P1 | 2 | L | WEB-019 | J8, D16 | Gapless album playback in Chrome and Safari. |
| WEB-042 | Shared-element transitions with View Transitions API | feature | P2 | 2 | S | WEB-034 | — | Poster → details transition; reduced-motion fallback. |

### Epic WEB-E04 — Browser player
Honest, capable playback within browser limits.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| WEB-050 | Design: player chrome, track panel and stream-details panel | design | P0 | 1 | M | — | J5, J9, D4 | Approved designs for pointer, keyboard and touch. Not started. |
| WEB-051 | MSE player adapter with hls.js; native HLS in Safari | feature | P0 | 1 | L | WEB-013 | D1 | Reference library plays per S-WEB-2 results in all four browsers. Partly met: `HlsAdapter` in `web/packages/player` plays HLS through hls.js over MSE, or natively in Safari, and passes the adapter contract in headless Chromium on a synthetic 8 s clip, in CI too. Since 2026-11-07 it also plays the real server's HLS in headless Chromium (`web/e2e`, in CI): a synthetic Matroska file the server repackages, through `urls.play` with the bearer header and through `urls.signed_play` with no header at all, until real pictures decode and the position moves. Missing: the reference library (none exists), Chrome, Firefox, Safari and Edge themselves, and the Safari native path, which no test has run. |
| WEB-052 | Player chrome with auto-hide and keyboard shortcuts | feature | P0 | 1 | M | WEB-050, WEB-051 | J4 | All shortcuts work; controls hide after 3 s. Not started. |
| WEB-053 | Trickplay scrubber with chapter marks | feature | P0 | 1 | M | WEB-052 | J4 | Thumbnails appear within 100 ms of hover. Not started. |
| WEB-054 | Audio and subtitle track panel with clear labels | feature | P0 | 1 | M | WEB-052 | J9, D7 | Track choice remembered per show and profile. Not started. |
| WEB-055 | ASS via JASSUB; PGS canvas renderer; WebVTT native | feature | P0 | 1 | L | WEB-051 | D7 | No server burn-in for ASS/PGS in Chrome, Edge, Safari, Firefox. Not started. |
| WEB-056 | Stream-details panel with decision reasons | feature | P0 | 1 | M | WEB-051 | D4, J5 | Shows direct play/stream/transcode and plain-language reasons. Met on 2026-11-07: `StreamDetails` in `web/packages/ui` names the route, what to expect, and each reason's words and code from the server's answer, tested in jsdom. It isn't on a player screen yet (WEB-052), and its look waits for WEB-050 and DS-005. |
| WEB-057 | Skip intro, skip credits and up-next overlays | feature | P0 | 1 | M | WEB-052 | J4 | Overlays appear at server markers and can be dismissed. Not started. |
| WEB-058 | Picture-in-Picture and media session controls | feature | P1 | 2 | S | WEB-051 | — | OS media keys and PiP work in Chrome and Safari. |
| WEB-059 | "Report a problem" from the player | feature | P0 | 1 | S | WEB-056 | J12 | Report attaches the session log only with user consent. Not started. |
| WEB-060 | Playback matrix tests across browsers | test | P0 | 1 | M | WEB-051 | D1 | Play-start, seek and track switch automated in CI for 4 browsers. Not started. |

### Epic WEB-E05 — Admin console
Set up, run and fix the server from one place.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| WEB-070 | Design: manage-surface IA and setup wizard | design | P0 | 0 | M | — | J1, D13 | Approved flows for wizard, libraries, users, remote access, health. Partly met: flows drafted in [experience/ia/manage-and-setup.md](../experience/ia/manage-and-setup.md), awaiting Sean's approval. The admin card sort hasn't run. |
| WEB-071 | Setup wizard (owner, folders, type detection, remote access) | feature | P0 | 1 | L | WEB-070, WEB-010 | J1, D13 | First play on a TV in < 10 min in moderated tests. Not started. |
| WEB-072 | Libraries management with live scan progress | feature | P0 | 1 | M | WEB-071 | J1 | Items appear during scan; scan never blocks the UI. Not started. |
| WEB-073 | Users, roles and invites | feature | P0 | 1 | M | WEB-071 | J6, R1–R8 | Admin creates invite links with library and quality limits. Not started. |
| WEB-074 | Devices list with revoke | feature | P0 | 1 | S | WEB-073 | R7 | Revoking a device signs it out within 10 s. Not started. |
| WEB-075 | Remote access status and guided fixes | feature | P0 | 1 | M | WEB-071 | J1, D11 | Shows route in use and a named fix when unreachable. Not started. |
| WEB-076 | Overview dashboard: sessions, transcodes, CPU/GPU | feature | P0 | 1 | M | WEB-012 | J12 | Live session list updates every 2 s. Partly met on 2026-11-08: the list part is met, CPU/GPU is not. An admin's account bar has **Server overview** (only when the server lists `manage_playback` for the sign-in; anyone else gets no button, and a 403 shows the not-allowed screen and stops asking). It reads `GET /api/v1/admin/playback-sessions` again 2 s after each read ends, and at once when the event channel reconnects, because the channel carries no session events. It shows who (account display name), what (file name), which device (its own name), direct play or converting, and how long it has played; the conversions running; and how full the segment space is (SRV-078), with a meter. Names come from the users, devices and files lists, read only when a session names something not known yet, at most once every 30 s. In the end-to-end test (`web/e2e/src/admin-overview.e2e.test.ts`, headless Chromium against the real server): 3 reads in 6.5 s; a member's film showed 1.8 s after Play and left 1.6 s after Stop; the owner reached the screen by Tab and Enter. The screen is a separate download, fetched only when an admin opens it. Missing, because the server doesn't report them: how far into the title each session is, the item's title (only the file name), the profile's name, why and how a session converts (codecs, speed, hardware or processor), processor and graphics use, and a session event on the channel. The screen says so instead of guessing. Since 2026-11-08 the server gives all of these ([SRV-292](server.md), [SRV-293](server.md)): the screen doesn't use them yet. Not checked with a real screen reader, and no `/manage` address yet. |
| WEB-077 | Session timeline diagnostics with one-tap fixes | feature | P0 | 1 | L | WEB-076 | J12, D4 | Top 10 failure causes show a plain explanation and a fix button. Not started. |
| WEB-078 | Playback and transcoding settings with hardware test | feature | P0 | 1 | M | WEB-071 | D13 | Hardware encoder auto-detected and tested from the UI. Not started. |
| WEB-079 | Backup, restore and migration screens | feature | P1 | 5 | M | WEB-071 | J16, D18 | Import from Plex/Jellyfin/Emby runs from the console. |
| WEB-080 | Metadata fix-match and bulk edit | feature | P1 | 6 | L | WEB-072 | J2, D14 | Mismatch fixed in 3 actions; locks survive rescans. |
| WEB-081 | Plugin management screens | feature | P2 | 6 | M | WEB-071 | — | Install, configure and remove sandboxed plugins. |
| WEB-082 | Code-split manage surface by role | infra | P0 | 1 | S | WEB-070 | — | Watch-only users never download admin code. Not started. |

### Epic WEB-E06 — Quality, accessibility and release
Ship a browser app people can rely on.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| WEB-090 | Unit and component test setup (Vitest, Solid Testing Library) | test | P0 | 0 | S | WEB-001 | — | Tests run on every PR. Met on 2026-11-07: Vitest with Solid Testing Library runs in `.github/workflows/web.yml` on every pull request that touches `web/`; web CI run 42042751566 passed on `main` on 2026-11-05. |
| WEB-091 | Playwright end-to-end suite for watch and admin flows | test | P0 | 1 | M | WEB-032, WEB-071 | J1, J4, J6 | J1, J4, J6 automated and green. Not started. |
| WEB-092 | axe accessibility checks in CI | test | P0 | 1 | S | WEB-018 | P10 | No serious axe violations on key screens. Not started. |
| WEB-093 | Manual screen-reader pass (VoiceOver, NVDA) per release | test | P0 | 2 | S | WEB-092 | P10 | Checklist signed off each release. |
| WEB-094 | Visual regression snapshots per theme and form factor | test | P1 | 1 | M | WEB-019 | — | Snapshot diffs reviewed on PRs. Not started. |
| WEB-095 | WCAG 2.2 AA audit before beta | test | P0 | 3 | M | WEB-093 | P10 | External or internal audit report with all AA issues fixed. |
| WEB-096 | Lighthouse CI performance budgets | test | P0 | 1 | S | WEB-007 | D5 | Warm home ≤ 1.0 s on reference laptop profile. Not started. |
| WEB-097 | Web app developer guide and adapter docs | docs | P0 | 1 | S | WEB-013 | — | New developer can add a screen in a day. Partly met: adapter docs only, in `web/packages/player/README.md`. No developer guide for adding a screen. |

### Epic TVW-E01 — TV web foundations and spikes
Make TV web viable before building it out.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| TVW-001 | Confirm browser engine versions per webOS/Tizen/Vega model year | spike | P0 | 0 | S | — | D5 | Table of engine versions and JS features per model year. |
| TVW-002 | Spike: Solid TV build as a Vega OS web app | spike | P0 | 0 | M | WEB-002 | D5 | Budgets met on Fire TV Stick 4K Max and HEVC/HDR10 plays, or RN-for-Vega fallback decided. |
| TVW-003 | Spike: Tizen AVPlay vs `<video>` for HDR10+ and track switching | spike | P0 | 0 | S | — | D2, D7 | One path passes the matrix; per-model choice recorded. |
| TVW-004 | Decision: TV support floor (2021+) and fallback list | decision | P0 | 0 | S | TVW-001 | — | Published supported-models list. |
| TVW-005 | TV build target with legacy transpile and polyfills | infra | P0 | 1 | M | WEB-001, TVW-001 | D5 | TV bundle runs on the oldest supported engine. |
| TVW-006 | TV device lab with remote-key injection and nightly runs | infra | P0 | 2 | M | TVW-005 | D5 | Nightly report of budgets per lab device. |

### Epic TVW-E02 — 10-foot experience
A TV app that feels native.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| TVW-010 | Design: 10-foot IA with left rail and pinned libraries | design | P0 | 2 | M | — | D5, D6 | Approved IA with overscan-safe layouts at 1920×1080. |
| TVW-011 | Design: TV focus states and remote key map per platform | design | P0 | 2 | S | TVW-010 | D5 | Focus visible at 3 m; every action reachable with D-pad + OK + Back. |
| TVW-012 | Left navigation rail with expand-on-focus | feature | P0 | 5 | M | WEB-016, TVW-010 | D6 | Libraries are one press away from any screen. |
| TVW-013 | 10-foot home, library grid, details and search screens | feature | P0 | 5 | L | TVW-012 | J4, J14 | All screens pass walk tests and budgets on lab TVs. |
| TVW-014 | On-screen keyboard and platform voice search hand-off | feature | P1 | 5 | M | TVW-013 | J14 | Search works with keyboard; voice where platform allows. |
| TVW-015 | Pairing screen with code and QR | feature | P0 | 5 | S | WEB-039 | J3 | Paired in < 60 s without typing on the TV. |
| TVW-016 | TV player OSD with seek acceleration and overlays | feature | P0 | 5 | M | WEB-052 | J4, J5 | Hold-to-seek accelerates 10 → 30 → 60 s; overlays take focus. |
| TVW-017 | Per-platform remote key tables (webOS, Tizen, Vega) | feature | P0 | 5 | S | TVW-011 | D5 | Back, media and colour keys behave per spec on each platform. |
| TVW-018 | LG Magic Remote pointer support | feature | P1 | 5 | S | WEB-016 | D5 | Pointer hover focuses; D-pad resumes from that item. |
| TVW-019 | Voice-guide announcements (LG Audio Guidance, Samsung Voice Guide) | feature | P0 | 5 | M | TVW-013 | P10 | Focus changes and player state are announced. |

### Epic TVW-E03 — TV playback and capability probes
Let the TV's own hardware do the work, and know its limits.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| TVW-030 | webOS player adapter on platform `<video>` | feature | P0 | 5 | M | WEB-013 | D1, D2 | HDR10, HLG and Dolby Vision play directly on LG lab TVs. |
| TVW-031 | Tizen AVPlay player adapter | feature | P0 | 5 | M | TVW-003 | D1, D2 | HDR10 and HDR10+ play directly on Samsung lab TVs. |
| TVW-032 | Vega OS player adapter | feature | P0 | 5 | M | TVW-002 | D1, D2 | HEVC, HDR10 and track switching work on the Vega lab stick. |
| TVW-033 | Capability probes for webOS, Tizen and Vega | feature | P0 | 5 | M | WEB-014 | D1, D3 | Probe reports codecs, HDR and audio per device at start. |
| TVW-034 | Per-model override table (Samsung no DV/DTS, LG 2020+ no DTS) | feature | P0 | 5 | S | TVW-033 | D3 | Overrides apply and server converts unsupported audio. |
| TVW-035 | Re-probe on display or audio output change | feature | P1 | 5 | S | TVW-033 | D3 | Connecting a soundbar updates the profile and next decision. |
| TVW-036 | Subtitles on TV: JASSUB where CPU allows, else explained burn-in | feature | P0 | 5 | M | WEB-055, WEB-004 | D7 | Heavy tracks fall back with a visible reason. |
| TVW-037 | TV playback matrix tests on lab devices | test | P0 | 5 | M | TVW-030, TVW-031, TVW-032 | D1, D2 | Reference library results recorded per TV each night. |

### Epic TVW-E04 — Packaging and stores
Get onto LG, Samsung and Amazon stores.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| TVW-040 | webOS `.ipk` packaging script and appinfo | infra | P0 | 4 | S | TVW-005 | — | CI produces an installable `.ipk` for lab TVs. |
| TVW-041 | Tizen `.wgt` packaging with certificate placeholders | infra | P0 | 4 | S | TVW-005 | — | CI produces a `.wgt`; signing slots exist but stay empty. |
| TVW-042 | Vega OS web-app packaging and manifest | infra | P0 | 4 | S | TVW-002 | — | CI produces a Vega package installable in developer mode. |
| TVW-043 | LG Content Store submission | infra | P0 | 5 | M | TVW-040 | — | Submission accepted. |
| TVW-044 | Samsung Apps TV submission | infra | P0 | 5 | M | TVW-041 | — | Submission accepted. |
| TVW-045 | Amazon Appstore (Vega) submission alongside Fire OS listing | infra | P0 | 5 | M | TVW-042 | — | Vega listing live; Fire OS listing unaffected. |
| TVW-046 | Store assets and listing copy per TV store | design | P0 | 5 | S | — | — | Screenshots and copy approved per store. |

### Epic TVW-E10 — Later: low-end TV renderer
Only if Solid DOM is too slow on older or cheaper TVs.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| TVW-090 | Evaluate Lightning renderer for pre-2021 TVs | spike | P3 | 7 | M | WEB-002 | D5 | Business case and performance results recorded. |
| TVW-091 | React Native for Vega shell (if TVW-002 fails) | feature | P3 | 7 | L | TVW-002 | D5 | Native player hosted; tokens reused; budgets met. |

### WEB-E07 — Planning set v2 (2026-10-29): Cast Web Receiver
Goal: our own Cast receiver plays our server's media and reports to it directly.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| WEB-098 | Register Cast application ID and host the receiver | infra | P1 | 2 | S | — | engineering/surfaces/cast-receiver.md | App ID registered; receiver served over HTTPS from a versioned static URL; lab devices registered for testing. |
| WEB-099 | Spike: Cast media over A6 TLS, self-signed TLS and plain HTTP on LAN | spike | P1 | 2 | S | SRV-121 | A6, engineering/surfaces/cast-receiver.md | Written result per receiver model; default LAN route chosen. |
| WEB-100 | Build the custom Cast Web Receiver (CAF v3) | feature | P1 | 3 | L | WEB-098, SRV-223, CORE-097, SRV-074 | J13, D1, engineering/surfaces/cast-receiver.md, engineering/00-engineering-plan.md | HLS fMP4 and MP4 from our server play on Streamer, CCwGTV and Chromecast 3rd gen with WebVTT subtitles; idle screen shown with no sender; receiver reports capabilities to the core; AND-096 and APL-093 unblocked. |
| WEB-101 | Receiver capability report via canDisplayType sent to the core | feature | P1 | 3 | S | WEB-100, CORE-040 | D1, D2, engineering/surfaces/cast-receiver.md | Report lists video codecs/HDR, DV P5, AC-3/E-AC-3 and Atmos flags; server decision uses it; report appears in diagnostics. |
| WEB-102 | Receiver reports progress to the server with a scoped session token | feature | P1 | 3 | S | SRV-226, WEB-100 | A5, GP-9, engineering/surfaces/cast-receiver.md | With the sender asleep, progress is saved every 10 s and on stop; token cannot be used outside that session. |
| WEB-103 | Design: receiver idle, loading and error screens | design | P2 | 3 | S | WEB-100 | D4, engineering/surfaces/cast-receiver.md | Screens use design-system tokens and pass the Cast design checklist items for receivers. |

### WEB-E08 — Planning set v2 (2026-10-29): browser app, setup and casting
Goal: the browser app is installable, secure on shared computers, and starts fast; setup explains the secure address.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| WEB-104 | Spike: ManagedMediaSource playback on iPhone (eviction, AirPlay quirk) | spike | P0 | 1 | S | WEB-051 | engineering/surfaces/web.md | 2-hour HEVC and H.264 HLS plays on iOS 26 Safari and home-screen app without stalls; fallback rules recorded. Not started. |
| WEB-105 | Session cookie auth (HttpOnly, SameSite) with shared-computer mode | feature | P0 | 1 | S | CORE-024 | D12, engineering/surfaces/web.md | No long-lived token readable by JS; shared-computer sessions end on browser close. **Met on 2026-11-07 on this Mac, in headless Chromium.** The browser app sends `X-Token-Transport: cookie` on sign-in, refresh and sign-out, so the refresh token lives only in the server's `mp_refresh` cookie (`HttpOnly; Secure; SameSite=Strict`, sent only to the refresh and sign-out paths) and never in the JSON. An answer that still carries a refresh token is refused. The access token stays in memory and is swapped before it runs out, and once more on `AUTH.TOKEN_EXPIRED`, with one swap shared by every call waiting on it. A reload or a new tab asks for a swap and the cookie rides along; nothing about the sign-in is kept in sessionStorage, localStorage or IndexedDB, and the old stopgap's saved refresh token is deleted on load. A revoked or run-out sign-in goes back to the form and deletes the saved answers. `403 AUTH.COOKIE_REFUSED` says to reload. Sign-out sends the header and no bearer token, so the server clears the cookie. "This is a shared computer" on the form sends `session-cookie`: the cookie has no expiry, so the browser drops it when it closes. All tabs share the one cookie, so every swap, sign-in and sign-out holds one Web Lock for the whole site, and two tabs never send the same cookie (the server would take that for theft). The duplicated-tab lock from the stopgap is gone. Server half: `server/crates/api/src/refresh_cookie.rs`, 15 tests in `server/crates/api/tests/refresh_cookie.rs` (one added on 2026-11-08 for `shared_computer`), the log check in `tests/refresh_cookie_logs.rs` and 5 unit tests there. Web tests: 30 in `web/apps/browser/src/session.test.ts` and 9 in `App.test.tsx`. The end-to-end test (`web/e2e`) against the real server sees the cookie as `HttpOnly`, `Secure` and `SameSite=Strict` on the two paths, invisible to `document.cookie`; a reload and a second tab show the library with no sign-in form; no `mpr_` or `mpa_` value in sessionStorage, localStorage or any IndexedDB store; the cookie cleared at sign-out; and a shared-computer cookie with no expiry. **Not checked:** closing a real browser (some browsers bring session cookies back when they restore tabs), Safari, which may not keep a `Secure` cookie on plain-HTTP `localhost`, and a run on GitHub CI. Since 2026-11-08 the server says which kind a sign-in is: the sign-in, setup and refresh answers carry `shared_computer` (`true` or `false`) whenever the refresh token is in the cookie, read from the cookie itself, so every refresh after a reload repeats what sign-in chose, whatever the request asks (pull request #25). Since 2026-11-08 the browser app follows it. After the sign-in and after every refresh, including the one that picks the sign-in up after a reload, a `true` means: every saved answer in IndexedDB is deleted, nothing more is written there (answers are kept in the tab's memory only, and go at a reload), and no profile is remembered in localStorage. The server's answer replaces the app's old guess, which the Switch profile form used after a reload; the guess is left only for a server from before the field. Tests: 6 more in `session.test.ts` and 6 more in `App.test.tsx`, including a reload, a refresh that says `true` mid-session, and the server's answer beating the box on the form. The end-to-end test signs in with the box ticked over an earlier ordinary sign-in's saved answers, browses, reloads, and finds no saved answers in IndexedDB and nothing in localStorage; without the box, the answers are saved and the profile remembered. |
| WEB-106 | Detect DNS-rebinding-blocked routers with router-exception guidance | feature | P1 | 1 | S | SRV-228, WEB-075, CLD-020 | D11, S5, engineering/surfaces/web.md, experience/05-roles-and-server-journeys.md | Wizard and clients detect that the DNS name does not resolve to the LAN address (blocked private answers), show router-exception guidance, and offer relay or expert mode; LAN falls back where allowed. Not started. |
| WEB-107 | Setup wizard: secure-address consent and passkey-later path | design | P0 | 1 | S | WEB-070, CLD-020 | J1, S5, experience/05-roles-and-server-journeys.md | Prototype test: owners understand what leaves the house; phone setup completes without passkey. Not started. |
| WEB-108 | Service worker app shell keyed to server version | feature | P1 | 2 | S | WEB-001 | SRV-196, engineering/surfaces/web.md | After a server update the client prompts reload; an old shell never calls a newer API. |
| WEB-109 | PWA manifest with shortcuts (Continue Watching, Search) | feature | P2 | 2 | S | WEB-032 | engineering/surfaces/web.md | Installable on Chrome, Edge, Safari macOS and iOS home screen; shortcuts open the right screen. |
| WEB-110 | Cast Web Sender (Chrome) and AirPlay button (Safari) in the player | feature | P1 | 3 | M | WEB-051 | J13, engineering/surfaces/web.md | Cast to the custom receiver and AirPlay to an Apple TV both start at the current position. |
| WEB-111 | Predictive remux start from Detail screen | feature | P1 | 2 | S | WEB-056, SRV-074 | J4, experience/04-journeys-by-surface.md | When the core predicts a remux, play-start ≤ 3 s in browser tests. |

### TVW-E11 — Planning set v2 (2026-10-29): webOS
Goal: LG sets pass review, keep developer mode alive in the lab, and handle DTS, Back and low RAM correctly.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| TVW-092 | Spike: in-app DTS and DTS:X playback on LG 2023 OLED and QNED85+ | spike | P1 | 2 | S | TVW-006 | D3, TVW-034, engineering/surfaces/webos.md | DTS track plays (or fails) from our app via `<video>`; result recorded per model; table row set. |
| TVW-093 | LG Developer Mode session auto-extend and expiry alert in the lab | infra | P0 | 2 | S | TVW-006 | engineering/surfaces/webos.md | Lab TVs stay in Developer Mode for 30 days unattended; alert fires 24 h before expiry. |
| TVW-094 | Check whether webOS Re:New upgrades change the web engine | spike | P2 | 2 | S | TVW-001 | TVW-005, engineering/surfaces/webos.md | A 2022/2023 lab set upgraded in place reports its engine and probe results; table keys updated. |
| TVW-095 | Register LG Seller Lounge account (company) and reserve app name | infra | P1 | 2 | S | PGM-002 | TVW-043, engineering/surfaces/webos.md | Seller account active; app ID reserved; self-checklist template downloaded. |
| TVW-096 | LG UX scenario document and self-checklist for submission | docs | P0 | 5 | S | TVW-013, SRV-236 | TVW-043, engineering/surfaces/webos.md | Documents match the shipped build; reviewer can play on the demo server from the notes. |
| TVW-097 | webOS exit and Back behaviour via `webOS.platformBack()` | feature | P0 | 5 | S | TVW-017 | experience/02, engineering/surfaces/webos.md | Back on root shows LG's exit popup; Back elsewhere goes to parent; walk test passes. |
| TVW-098 | Low-RAM mode for sets reporting ≤ 1.5 GB `ddrSize` | feature | P1 | 5 | S | TVW-033 | D5, engineering/surfaces/webos.md | Smaller posters and JASSUB off by default; budgets met on the 2021 LCD. |

### TVW-E12 — Planning set v2 (2026-10-29): Tizen
Goal: Samsung partnership, signing and AVPlay details are in place for the Samsung launch.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| TVW-099 | Samsung Partner Seller application and follow-up | decision | P0 | 1 | M | PGM-002, PGM-004 | TVW-044, engineering/surfaces/tizen.md | Partnership request filed by end of Phase 1; outcome (approved, or US-only launch) recorded by end of Phase 3. |
| TVW-100 | Samsung author and distributor certificates with lab DUIDs | infra | P0 | 2 | S | TVW-099 | TVW-041, engineering/surfaces/tizen.md | CI signs `.wgt`; every lab TV installs it; certificate secrets in CI slots. |
| TVW-101 | Spike: HEVC Main10 and HDR10 on a 2025 PREMIUM3/4 set | spike | P2 | 2 | S | TVW-006 | TVW-034, engineering/surfaces/tizen.md | 10-bit HDR10 sample plays or fails; table row set. |
| TVW-102 | Smart Hub Preview tiles served per device | feature | P2 | 5 | S | TVW-015, SRV-062 | TVW-012, engineering/surfaces/tizen.md | Tiles show Continue Watching on a set that supports Preview; deep link opens the title. |
| TVW-103 | AVPlay caption layer: draw `onsubtitlechange` cues with our styles | feature | P0 | 5 | S | TVW-031, WEB-037 | D7, engineering/surfaces/tizen.md | WebVTT/SRT cues render with user caption style over AVPlay; position and timing match the reference clip. |
| TVW-104 | Tizen on-screen Return/Exit controls (Tizen build only, if Samsung's checklist requires) | feature | P1 | 5 | S | TVW-013, TVW-011 | D5, experience/02, experience/03-surface-variances.md, engineering/surfaces/tizen.md | Samsung UX checklist requirement confirmed or recorded as not required; if required, controls appear only on Tizen, are focusable, never take default focus, pass a walk test and the checklist review. |
| TVW-105 | AVPlay suspend/resume handling | feature | P0 | 5 | S | TVW-031 | engineering/surfaces/tizen.md | Home → back to app resumes at the same position within 3 s; no decoder leak after 20 cycles. |

### TVW-E13 — Planning set v2 (2026-10-29): Vega OS
Goal: choose and build the Vega shell on measured data from real Fire TV sticks.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| TVW-106 | Buy Vega lab devices (Stick 4K 3rd gen, 4K Select, Stick HD) | infra | P0 | 0 | S | PGM-020 | TVW-006, engineering/surfaces/vega-os.md | Devices in developer mode in the lab. |
| TVW-107 | Spike: Rust core static library inside a Vega C++ Turbo Module | spike | P0 | 0 | M | CORE-001 | TVW-002, E11, engineering/surfaces/vega-os.md, engineering/core/01-app-core.md | A decision call returns from Rust on the Stick 4K 3rd gen; target triple, libc and toolchain steps recorded; or failure recorded and WASM/TS chosen. |
| TVW-108 | Spike: option A vs option B on Fire TV Stick 4K 3rd gen (memory, layering, playback) | spike | P0 | 0 | L | WEB-016, TVW-107 | TVW-002, D5, engineering/surfaces/vega-os.md | Both options measured: memory during 4K HDR < 400 MiB, OSD visible over native video, MKV/HEVC HDR10 direct play, VoiceView reads focus; choice recorded. |
| TVW-109 | Spike: Vega HTTP allow-list and LAN TLS behaviour | spike | P0 | 0 | S | SRV-180 | CLD-020, engineering/surfaces/vega-os.md | Confirmed whether LAN IP over HTTP is possible; DNS-name TLS path works against a test server. |
| TVW-110 | RN host shell: WebView, message bridge, native player, key events | feature | P0 | 5 | L | TVW-108 | TVW-032, TVW-042, engineering/surfaces/vega-os.md | Golden path runs end to end on the lab stick within Amazon KPIs. |
| TVW-111 | Fire OS ↔ Vega parity check in the conformance suite | test | P1 | 5 | S | TVW-110, AND-116 | core/06, engineering/surfaces/vega-os.md | Screen order, strings and reason codes match between the two builds. |

### TVW-E14 — Planning set v2 (2026-10-29): TV pairing and discovery
Goal: web TVs that cannot scan the network still pair quickly.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| TVW-112 | Phone-assisted server discovery for TVs without mDNS (webOS, Tizen, Vega) | feature | P0 | 5 | M | TVW-015, WEB-039 | J3, D10, experience/03-surface-variances.md | Scanning the TV's QR with a signed-in phone tells the TV the server address; paired in ≤ 60 s. |
| TVW-113 | Pass bar for pairing on web TVs set at 90 s | test | P0 | 5 | S | TVW-015 | J3, experience/04-journeys-by-surface.md | Moderated tests on webOS, Tizen, Vega meet ≤ 90 s. |

### TVW-E15 — Planning set v2 (2026-10-29): Tier 3 TV platforms
Goal: answer the gating questions for Roku, VIDAA and Titan OS before committing to them.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| TVW-114 | Check Roku on-device-authentication rule against device-code pairing | spike | P3 | 6 | S | TVW-015 | smart-tv.md §3.7, engineering/surfaces/tier-3-platforms.md | Written answer (from Roku docs or partner support) on whether QR/code pairing passes certification. |
| TVW-115 | VIDAA partner enquiry and engine/codec questionnaire | decision | P3 | 6 | S | PGM-002 | smart-tv.md §4, engineering/surfaces/tier-3-platforms.md | Enquiry sent; engine version and partner terms recorded. |
| TVW-116 | Titan OS hosted TV build, key map and per-model table | feature | P3 | 6 | M | TVW-013, TVW-034 | smart-tv.md §6, engineering/surfaces/tier-3-platforms.md | Build passes DevView self-test on a 2025 Philips set; intake test passes. |

### WEB-E9 — Spike findings (2026-11-04): browser reach

Goal: finish WEB-003 and carry its finding into the player.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| WEB-112 | Run the direct-play matrix in real browsers | test | P0 | 0 | S | WEB-003 | spikes/browser-reach/RESULT.md | Chrome, Firefox, Safari and Edge on macOS and Windows have per-format results. Not started. The spike ran Chromium only. |
| WEB-113 | Check playback support before playing | feature | P0 | 1 | S | WEB-112 | spikes/browser-reach/RESULT.md | The player checks MediaCapabilities first and treats silently missing audio or video as a failure. Partly met: the capability probe asks MediaCapabilities first, so it never claims AC-3, DTS or TrueHD that would play silently. There is no player yet to treat missing audio or video as a failure. |
