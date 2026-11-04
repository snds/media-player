# DS-011 spike: Style Dictionary and modes

_Status: **answered.** Modes do not resolve natively. We need our own pre-build step. Throwaway code, not product code._
_Run 2026-11-04 on this Mac. Style Dictionary 5.8.0, Terrazzo 2.10.0, Swift 6 (Xcode 26.1.1), Kotlin with Compose 1.12.1 classes. Raw output: [results/](results/)._

## Answer

**Style Dictionary 5.8.0 has no mode support.** It has no theme, mode or resolver feature in its code or public API.

Given the DTCG Resolver file (the DTCG format's way to describe modes), it finds **0 tokens** and raises no error.

**Choice: use a small pre-build step.** It reads the resolver file, runs Style Dictionary once per mode combination, and writes one file per stack holding every combination. It works on the sample and passed every check below.

**A surprise matters more than the modes.** Style Dictionary's stock Swift and Kotlin outputs are wrong for 2025.10 values, so we need our own Swift and Kotlin generators anyway. Those stock outputs were the [plan's main reason](../../plans/07-design-system.md) for picking Style Dictionary over Terrazzo.

## What stock Style Dictionary does with 2025.10 tokens

This merged one combination, high contrast on TV, using stock transforms and formats. Saved in [results/stock-style-dictionary/](results/stock-style-dictionary/).

| Token | Should be | CSS | Swift | Kotlin (Compose) |
|---|---|---|---|---|
| `focus.ring.width` | 4 px | `4px`, correct | `CGFloat(64.00)`, **16 times too big** | `64.00.dp`, **16 times too big** |
| `size.hit.min` | 96 px | `96px`, correct | `CGFloat(1536.00)`, **wrong** | `1536.00.dp`, **wrong** |
| `motion.duration.fast` | 120 ms | `0.12s`, correct | `[object Object]`, **not code** | `[object Object]`, **not code** |
| `motion.easing.standard` | curve | `cubic-bezier(...)`, correct | `0.2,0,0,1`, **not code** | `0.2,0,0,1`, **not code** |
| `size.type.body` | 1.75 rem | `1.75rem`, correct | `CGFloat(28.00)`, correct | `28.00.dp`, a font size in `dp` rather than `sp` |
| Colours, including alpha | object form | correct | correct | correct |

The size error is silent. The Swift and Kotlin transforms treat every number as rem and multiply by 16, with `px` in the value.

The stock Swift also imports `UIKit`, which macOS doesn't have, and it doesn't typecheck for iOS either.

## The pre-build step

The sample has 33 tokens in reference, system, component and dynamic tiers, with three axes: theme, form factor and reduced motion.

| Measure | Result |
|---|---|
| Mode combinations | 16 of 18, because light on TV is removed |
| Tokens that vary by no mode, one axis, two axes | 19, 12, 2 |
| Build time | About 0.2 s for all 16 |
| Pre-build code | About 25 lines |
| Generator code | About 150 lines for CSS, Swift and Kotlin |
| Output size | CSS 2.7 KB, Swift 8.2 KB, Kotlin 6.3 KB |

Generated files: [tokens.css](results/tokens.css), [DSTokens.swift](results/DSTokens.swift), [DSTokens.kt](results/DSTokens.kt).

The CSS writes a selector only for the axes a token really depends on. So `focus.ring.width` depends on theme and form factor, and most tokens need only one selector.

| Check | Result |
|---|---|
| CSS: set attributes, read computed values in a browser | 1,056 checks, **0 wrong** |
| Swift: typecheck in Swift 6 mode for macOS, iOS and tvOS | **Passes on all three** |
| Swift and Kotlin: run on this Mac, compare values | 240 checks, **0 wrong** |
| Kotlin: compile against real Compose classes | **Passes** |
| Terrazzo resolving the same file, compared with the pre-build | 528 values, **0 differ** |

The Terrazzo row is the useful one. A separate implementation of the resolver format got the same answer for every value in every combination.

## Terrazzo as the fallback

Terrazzo 2.10.0 is a real fallback for the token files, and a weak one for the outputs.

- **Modes:** it reads the same resolver file natively, with no changes.
- **CSS:** its CSS plugin produced mode blocks from the same files.
- **Swift:** `@terrazzo/plugin-swift` 0.3.4 makes a colour asset catalogue only. The [plan](../../plans/07-design-system.md) asks for no asset catalogue, and for spacing, fonts and motion as well.
- **Kotlin:** no `@terrazzo/plugin-kotlin`, `-android` or `-compose` package exists on npm.

So switching means keeping our Swift and Kotlin generators. Those generators read a neutral table, so they don't care which tool filled it.

**Recommendation: stay on Style Dictionary with the pre-build for now.** The evidence doesn't force a switch. But the reason to prefer it has mostly gone, so the choice is closer than the plan says. Terrazzo would replace our 25-line pre-build and also lint the token files.

## Rules the pipeline will have to carry

- **Convert units ourselves.** Never use Style Dictionary's stock size or time transforms for Swift or Kotlin.
- **Light on TV.** The resolver format can't say a combination isn't allowed, so the pre-build holds that rule.
- **Order matters.** High contrast on TV gives a 4 px focus ring, because theme comes after form factor in the resolution order. That may not be what we want, since TV alone asks for 6 px. A design decision, not a tooling one.
- **Naming.** Terrazzo's default lint rejects `posterCard`, which is the plan's own example name, and asks for kebab-case. We'd switch off that rule or rename.

## Not tested

- Real token volume. The sample has 33 tokens, and the real set will have hundreds.
- Typography, shadow, gradient and other composite types, apart from transition.
- The `tokens.ts`, Figma variables and docs outputs.
- Filling dynamic tokens at runtime. Only the fallback value is covered.
- Swift on iOS or tvOS at run time. Those were typecheck only.
- Kotlin on a device. It ran on the desktop Java runtime, using the Android Compose class files.
- CSS in Firefox and Safari. The check ran only in Chromium 152, in the Claude desktop Browser pane, because the sandbox stopped Playwright's browsers from starting.
- Whether Style Dictionary rejects invalid token files. Not tried.

## Proposed tickets

- **DS-new:** Decide finally between Style Dictionary and Terrazzo as the resolver, given both need our generators. Blocks DS-012.
- **DS-new:** Write the Swift and Kotlin generators in DS-013 and DS-014 as our own code, with unit tests for px, rem and time conversion. Size estimates there may be low, because the plan assumed stock outputs.
- **DS-new:** Decide which wins for focus ring width in high contrast on TV.

## Re-run

Run these from this folder after `npm install`:

```sh
node scripts/01-native-probe.mjs
node scripts/02-prebuild.mjs
zsh scripts/03-check-swift.sh
zsh scripts/04-check-kotlin.sh
node scripts/06-terrazzo.mjs
node scripts/07-compare.mjs
```

The Kotlin check borrows the JDK and compiler from `spikes/core-bindings/build/tools` and Compose from the Gradle cache. To repeat the CSS check, serve this folder and open `scripts/check-css.html`.
