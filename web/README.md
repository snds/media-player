# Web monorepo

SolidJS, TypeScript and Vite, laid out as in [plans/03](../plans/03-web-and-tv-web.md) section 5.1.
Only what exists is listed. Other apps and packages arrive with their tickets.

```
apps/browser/           The browser app: sign in, libraries, a file's details, then play (plain layouts).
packages/api/           Typed API client, generated from the server's OpenAPI document (WEB-010).
packages/capabilities/  The browser capability probe and the DeviceCaps types (WEB-014).
packages/data/          The cache-first data layer on IndexedDB (WEB-011).
packages/player/        The PlayerAdapter interface and events (WEB-013), and the HLS adapter (WEB-051).
packages/ui/            Hello component, the stream details panel (WEB-056) and mode helpers.
tooling/                Lint rule and the tests that guard the workspace, download budgets included.
e2e/                    Browse to play against the real server binary, in headless Chromium.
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
| `pnpm --filter @web/e2e run test:e2e` | Starts the server binary on a temporary folder with a synthetic library, then signs in, browses and plays in the app in headless Chromium. Needs `cargo build -p mp-server` and `scripts/build-ffmpeg-lgpl.sh` in `../server` first, or `MP_SERVER_BIN` and `MP_TEST_FFMPEG`. `E2E_CHROMIUM` names a Chromium already on the computer |

## Rules

- **One UI paradigm (WEB-005).** `tooling/eslint/no-ui-frameworks.js` fails lint on React, jQuery, Vue, Svelte, Angular and others, in every import form. `tooling/test/no-ui-frameworks.test.ts` proves it, and also checks every `package.json` and the lockfile.
- **Tokens only (WEB-006).** Styles use `var(--token)` from `@ds/tokens/tokens.css`, which is generated. `pnpm build` regenerates it, so a token change reaches the build with no hand edit. `pnpm test` fails if the committed files have drifted from the source, and a test changes a token in a temp copy and checks the built CSS.

- **The API client matches the server (WEB-010).** `packages/api/src/generated/schema.ts` comes from `../server/openapi/openapi.json`. `pnpm test` fails when the two differ, so a server change needs `pnpm --filter @web/api run generate` in the same pull request.
- **Cache first (WEB-011).** `packages/data` saves the libraries and files the app reads in IndexedDB, and shows them at once on the next visit while it asks the server again. Saved answers are kept apart by server, account and profile, deleted at sign-out or when the server ends the sign-in, trimmed to 500 entries and 8 MB (least recently used go first), and ignored after 30 days. The database version is the number of upgrade steps in `UPGRADES`: add a step to change the layout, and never edit one that has shipped. With no IndexedDB, or a refusal, the app just reads from the network.
- **Staying signed in (WEB-105, partly).** `apps/browser/src/session.ts` keeps the access token in memory and the refresh token in the tab's sessionStorage, so a reload stays signed in and closing the tab ends it. The access token is swapped a minute before it runs out, and once more on a 401 `AUTH.TOKEN_EXPIRED`; calls made meanwhile share that one swap. `AUTH.TOKEN_REVOKED` goes back to the sign-in form and deletes that account's saved answers. A duplicated tab drops its copy of the refresh token unless the original tab has closed (Web Locks), because two tabs using one refresh token looks like theft to the server and signs the device out. No token goes into a URL, a log or IndexedDB.
- **Download budgets (WEB-007).** `pnpm test` builds the app in memory and fails when the scripts the page loads first pass 180 KB gzipped, when any chunk loaded later passes 200 KB, when hls.js or the capability probe lands in the first download, or when Vite warns that a dynamic import splits nothing. The budgets are in `tooling/test/bundle-budget.test.ts`.
- **The capability report matches the core (WEB-014).** `packages/capabilities/src/caps.ts` copies `core_capabilities::DeviceCaps` by hand, because the server's document leaves it free-form. `pnpm test` reads the Rust source and fails when a variant, a field or the schema version differs.

## Not done

- **Deploying.** No host is chosen and there are no funds for one, so CI builds and stops there.
- **Real browsers.** Most tests run in jsdom or Node. Only the capability probe, the HLS adapter and the browse-to-play test run in a real browser, headless Chromium. Nothing has been checked in Chrome, Firefox, Safari or Edge.
- **WebSocket events in the API client.** The server has no event channel yet (SRV-022), so there's nothing to generate.
- **The sign-in cookie (WEB-105).** The threat model wants no long-lived token readable by script (TOK-3), which needs the server to set an `HttpOnly` cookie. It can't yet, so the refresh token sits in the tab's sessionStorage for now (see "Staying signed in"). No "shared computer" option yet either.
- **TV budgets.** The 220 KB TV budget waits for a TV build (TVW-005).
- **TV browser targets.** The build uses Vite's default target. TV builds need older Chromium targets (TVW-001).
