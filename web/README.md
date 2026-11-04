# Web monorepo

SolidJS, TypeScript and Vite, laid out as in [plans/03](../plans/03-web-and-tv-web.md) section 5.1.
Only what exists is listed. Other apps and packages arrive with their tickets.

```
apps/browser/    The browser app. A hello screen only.
packages/ui/     Hello component and mode helpers.
tooling/         Lint rule and the tests that guard the workspace.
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
| `pnpm dev` | Starts the dev server on 127.0.0.1 |

## Rules

- **One UI paradigm (WEB-005).** `tooling/eslint/no-ui-frameworks.js` fails lint on React, jQuery, Vue, Svelte, Angular and others, in every import form. `tooling/test/no-ui-frameworks.test.ts` proves it, and also checks every `package.json` and the lockfile.
- **Tokens only (WEB-006).** Styles use `var(--token)` from `@ds/tokens/tokens.css`, which is generated. `pnpm build` regenerates it, so a token change reaches the build with no hand edit. `pnpm test` fails if the committed files have drifted from the source, and a test changes a token in a temp copy and checks the built CSS.

## Not done

- **Deploying.** No host is chosen and there are no funds for one, so CI builds and stops there.
- **A real browser.** Tests run in jsdom. Nothing has been checked in Chromium, Firefox or Safari by this code.
- **TV browser targets.** The build uses Vite's default target. TV builds need older Chromium targets (TVW-001).
