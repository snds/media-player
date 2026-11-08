# Web monorepo

SolidJS, TypeScript and Vite, laid out as in [plans/03](../plans/03-web-and-tv-web.md) section 5.1.
Only what exists is listed. Other apps and packages arrive with their tickets.

```
apps/browser/           The browser app: sign in, who's watching, Home and search, a library, an item's details, then play (plain layouts), an admin's server overview, and the devices asking to join.
packages/api/           Typed API client, generated from the server's OpenAPI document (WEB-010).
packages/capabilities/  The browser capability probe and the DeviceCaps types (WEB-014).
packages/data/          The cache-first data layer on IndexedDB (WEB-011).
packages/player/        The PlayerAdapter interface and events (WEB-013), and the HLS adapter (WEB-051).
packages/ui/            Hello component, the stream details panel (WEB-056) and mode helpers.
tooling/                Lint rule and the tests that guard the workspace, download budgets included.
e2e/                    Browse to play, live updates, the admin overview and the pairing queue against the real server binary, and the 10,000-title scroll test, in headless Chromium.
```

## Commands

Run these from this folder. `pnpm install` also installs `../tokens`.

| Command | What it does |
|---|---|
| `pnpm install` | Installs this workspace and the tokens package |
| `pnpm build` | Regenerates tokens from `../tokens/src`, then builds the app |
| `pnpm test` | Runs Vitest with Solid Testing Library in jsdom |
| `pnpm lint` | Runs ESLint, including the ban on other UI frameworks |
| `pnpm typecheck` | Runs TypeScript with no output |
| `pnpm dev` | Starts the dev server on 127.0.0.1. It passes `/api`, `/media` and `/.well-known` to a server at `MP_SERVER_URL`, by default `http://127.0.0.1:8096` |
| `pnpm --filter @web/api run generate` | Rewrites the API client types after the server's `openapi.json` changes |
| `pnpm --filter @web/player run test:browser` | Runs the HLS adapter's contract in headless Chromium, on a checked-in synthetic clip. Uses the same Chromium |
| `pnpm --filter @web/capabilities run test:browser` | Runs the probe in headless Chromium. Install it first with `pnpm --filter @web/capabilities exec playwright-core install chromium-headless-shell` |
| `pnpm --filter @web/e2e run test:e2e` | Builds the app, starts the server binary serving it (`web.root`, SRV-228) on a temporary folder with a synthetic library, then signs in, browses and plays in the app in headless Chromium. Needs `cargo build -p mp-server` and `scripts/build-ffmpeg-lgpl.sh` in `../server` first, or `MP_SERVER_BIN` and `MP_TEST_FFMPEG`. `E2E_CHROMIUM` names a Chromium already on the computer. It also runs the scroll test below |
| `pnpm --filter @web/e2e run test:scroll` | Only the library scroll test (WEB-033): the app against a stand-in API with 10,000 synthetic titles, scrolled end to end in headless Chromium, with the frame times printed. Needs no server binary or FFmpeg |

## Rules

- **One UI paradigm (WEB-005).** `tooling/eslint/no-ui-frameworks.js` fails lint on React, jQuery, Vue, Svelte, Angular and others, in every import form. `tooling/test/no-ui-frameworks.test.ts` proves it, and also checks every `package.json` and the lockfile.
- **Tokens only (WEB-006).** Styles use `var(--token)` from `@ds/tokens/tokens.css`, which is generated. `pnpm build` regenerates it, so a token change reaches the build with no hand edit. `pnpm test` fails if the committed files have drifted from the source, and a test changes a token in a temp copy and checks the built CSS.

- **The API client matches the server (WEB-010).** `packages/api/src/generated/schema.ts` comes from `../server/openapi/openapi.json`. `pnpm test` fails when the two differ, so a server change needs `pnpm --filter @web/api run generate` in the same pull request.
- **Cache first (WEB-011).** `packages/data` saves the libraries, Home's rails, each library's items and each item's page in IndexedDB, and shows them at once on the next visit while it asks the server again. Saved answers are kept apart by server, account and profile, deleted at sign-out or when the server ends the sign-in, trimmed to 500 entries and 8 MB (least recently used go first), and ignored after 30 days. The database version is the number of upgrade steps in `UPGRADES`: add a step to change the layout, and never edit one that has shipped. With no IndexedDB, or a refusal, the app just reads from the network.
- **Staying signed in (WEB-105).** `apps/browser/src/session.ts` asks for the refresh token as a cookie (`X-Token-Transport: cookie`), so the server sets `mp_refresh` as `HttpOnly; Secure; SameSite=Strict`, sent only to the refresh and sign-out paths. Script never sees it, and an answer that still carries a refresh token is refused. The access token stays in memory. Every start, reload or new tab asks for a swap and the cookie rides along, so nothing about the sign-in is kept in sessionStorage, localStorage or IndexedDB; an old refresh token the earlier stopgap left in sessionStorage is deleted on load. The access token is swapped a minute before it runs out, and once more on a 401 `AUTH.TOKEN_EXPIRED`; calls made meanwhile share that one swap. `AUTH.TOKEN_REVOKED`, or a refresh that's refused, goes back to the sign-in form and deletes the saved answers (all of them after a reload, when nobody knows whose they were). `403 AUTH.COOKIE_REFUSED` says to reload the page. Sign-out sends the header and no bearer token, so the server clears the cookie. "This is a shared computer" on the form sends `session-cookie`, which the browser drops when it closes. All tabs share the one cookie, and a refresh token works once, so every swap, sign-in and sign-out holds one Web Lock (`mp-refresh`) for the whole site: two tabs never send the same cookie, which the server would take for theft. No token goes into a URL or a log.
- **Download budgets (WEB-007).** `pnpm test` builds the app in memory and fails when the scripts the page loads first pass 180 KB gzipped, when any chunk loaded later passes 200 KB, when hls.js or the capability probe lands in the first download, or when Vite warns that a dynamic import splits nothing. The budgets are in `tooling/test/bundle-budget.test.ts`.
- **The capability report matches the core (WEB-014).** `packages/capabilities/src/caps.ts` copies `core_capabilities::DeviceCaps` by hand, because the server's document leaves it free-form. `pnpm test` reads the Rust source and fails when a variant, a field or the schema version differs.

- **Who's watching (WEB-036).** After a sign-in to an account with more than one profile, `apps/browser/src/ProfilePicker.tsx` asks who's watching: one row, a "Kids" tag on child profiles, focus on the last profile used, one tab stop, and arrows, Home and End along the row for a keyboard or a TV remote. The rules are in `profiles.ts`. The server binds a profile only at sign-in, so picking another profile is a second sign-in that names it, and the first device is then signed out with its own bearer token, which leaves the new cookie alone. The password is held in memory only until a profile is picked. The choice is remembered in localStorage (`mp-last-profile`: the sign-in name and IDs, never a token), so the next sign-in goes straight to it; a shared computer remembers nothing and asks every time, and sign-out forgets it. **Switch profile** asks for the account password first, which is what keeps a child in a kids profile: the server shows a child only its own profile. The saved answers of a profile being left are deleted.
- **Home, library and details (WEB-032, WEB-033, WEB-034).** `apps/browser/src/ItemScreens.tsx` draws them, and `items.ts` holds their rules, tested without a DOM. They read the server's items route, Home (`/api/v1/home`) and search (`/api/v1/search`), which every profile may use and which the server filters by the profile's libraries and rating ceiling, so the app never filters titles itself. The admin-only file list isn't used to browse. Every list of cards is one tab stop with a roving tabindex: arrows move by card and, in a grid, by row (the columns are counted from the layout), Home and End go to the ends. A version that's missing or unreadable can't be picked or played.
- **Admin overview (WEB-076).** `apps/browser/src/OverviewScreen.tsx` draws it and `admin.ts` holds its rules. The account bar offers **Server overview** only when the server lists `manage_playback` for this sign-in; a 403 from the server shows the not-allowed screen (`NotAllowed.tsx`) and stops asking. It reads the admin session list 2 s after each read ends (never two at once), and at once when the event channel reconnects, since the channel has no session events yet. Account, device and file names are read only when a session names one not known yet, at most every 30 s. What the server doesn't report (progress, CPU and GPU use, why a session converts) is said plainly, never guessed. The screen is its own chunk, loaded only when opened.
- **Devices asking to join (WEB-039, SRV-039).** `apps/browser/src/PairingScreen.tsx` draws it and `pairing.ts` holds its rules. The account bar offers it, next to Server overview, only when the server lists `manage_devices`; a 403 shows the not-allowed screen. Each request shows what the device claims (name, kind, model), its address, how long ago it asked, when it runs out, and the short code on its screen, with a warning when `same_name_count` is above 0. Approve asks for a profile (the admin's own, then each account's they may bind) and whether the device is unattended, in a modal `<dialog>`; Turn away asks to confirm. Focus goes back to the button that opened the dialog, or to the heading if its row went. The list is read on `pairing.queue_changed` and on reconnect, never on a timer; a request is dropped at its `expires_at` on the screen's own timer, since running out sends no event. Its own chunk, loaded only when opened.

## Not done

- **Deploying.** No host is chosen and there are no funds for one, so CI builds and stops there.
- **Real browsers.** Most tests run in jsdom or Node. Only the capability probe, the HLS adapter and the browse-to-play test run in a real browser, headless Chromium. Nothing has been checked in Chrome, Firefox, Safari or Edge.
- **WebSocket events in the API client.** The server has no event channel yet (SRV-022), so there's nothing to generate.
- **Profile PINs.** The server has no PINs and no way to switch a device's profile, so the account password stands in for both (WEB-036).
- **The sign-in cookie outside Chromium.** The cookie is checked in headless Chromium only. Safari may not keep a `Secure` cookie on plain-HTTP `localhost`, so a Safari developer may need HTTPS until SRV-228.
- **Shared-computer cache.** A shared-computer sign-in still saves the library list in IndexedDB, deleted at sign-out. Closing the browser without signing out leaves it, for up to 30 days. The app can't tell a shared-computer sign-in after a reload, because the server's answer doesn't say; that needs a field from the server.
- **TV budgets.** The 220 KB TV budget waits for a TV build (TVW-005).
- **TV browser targets.** The build uses Vite's default target. TV builds need older Chromium targets (TVW-001).
