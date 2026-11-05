# Design tokens

One source, four outputs. **Every value here is a neutral placeholder**, until [DS-003 to DS-006](../backlog/design-system.md) settle the visual direction. The greys, the system font and the sizes aren't a design. Rules from [plans/07](../plans/07-design-system.md) are the exception and are enforced by tests: TV text sizes, target sizes, the 5% TV safe area, 4.5:1 text contrast.

## Layout

```
src/                  Source of truth, DTCG 2025.10
  tokens.resolver.json   How the files combine into modes
  reference/             Raw values. Never reach the outputs.
  system/                Meaning: color.text.primary, motion.focus.enter
  component/             One component's choices: posterCard.radius
  modes/form|theme|motion/   Overrides per mode
schema/               Official DTCG schemas, unchanged
lib/                  Resolver adapter, validator, generators
scripts/              Command-line entry points
test/                 Generator and output tests
docs/                 Decisions
generated/            CSS, TS and the neutral table (generated)
swift/DSTokens/       Swift package (Package.swift and tests by hand; source generated)
kotlin/ds-tokens/     Gradle Android library (build files by hand; source generated)
```

## Commands

Run from this folder after `pnpm install`.

| Command | What it does |
|---|---|
| `pnpm run validate` | Checks the source: DTCG schemas, Terrazzo parser, our rules |
| `pnpm run build` | Regenerates every output |
| `pnpm run drift` | Fails if a generated file doesn't match the source |
| `pnpm run test` | Runs generator and output tests |
| `pnpm run check` | Runs validate, drift and test |
| `pnpm run check:swift` | Compiles for macOS, iOS and tvOS and runs value tests. Needs Xcode. |
| `pnpm run check:kotlin` | Compiles against Compose and compares values on a JVM. Needs `DS_JAVA_HOME` set to a JDK 21 and its jars in the Gradle cache: run `gradle assembleRelease` in `kotlin/ds-tokens` first. |

To build the Kotlin module with Gradle, use JDK 21, Gradle 9.8.2 and an Android SDK whose licences you've accepted.

## Generated files are committed

Generated files are **committed and checked for drift**, not git-ignored. Reasons:

- An Apple or Android developer can build without Node.
- A token change shows up in review as its effect on each platform.
- The trade-off is that a change touches more files, and a hand edit is possible. `pnpm run drift` fails on one, in CI and in the web tests.

Every generated file starts with a `GENERATED FILE` and `PLACEHOLDER VALUES` header.

## Modes

| Axis | Values | Attribute on `<html>` |
|---|---|---|
| `form` | `handheld` (default), `desktop`, `tv` | `data-form` |
| `theme` | `dark` (default), `light`, `high-contrast` | `data-theme` |
| `motion` | `full` (default), `reduced` | `data-motion` |

Light on TV isn't offered. Every output treats it as dark instead of failing, so a setting synced from a phone can't break a TV. That is Claude's working call. See [docs/resolver-decision.md](docs/resolver-decision.md).

## Adding a token

1. Put raw colours, durations and curves in `src/reference/`.
2. Alias them from `src/system/` or `src/component/`. Validation refuses a raw colour, duration or curve anywhere else.
3. Add overrides in `src/modes/`. A mode file can only override a token that a base file defines.
4. Run `pnpm run build` and commit the source and the generated files together.

A named font family fails the Kotlin generator on purpose, because it needs font resources in the module first (DS-006).
