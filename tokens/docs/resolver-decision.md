# Token resolver: Terrazzo's parser, with our own generators

_Status: **Provisional: Claude's first stab on 2026-11-09, at Sean's request; Sean may refine.** Ticket: [DS-165](../../backlog/design-system.md). Written 2026-11-04. It's cheap to reverse: Terrazzo is used in `lib/table.mjs` and through one function in `lib/validate.mjs`._

## Answer first

Use **`@terrazzo/parser` 2.10.0** to read and resolve the token files, and our own generators for every output.

This differs from the [DS-011 spike](../../spikes/design-tokens/RESULT.md), which said to stay on Style Dictionary for now. The spike didn't test invalid files. That test, below, decides it.

**Decision for Sean:** accept Terrazzo, or ask for Style Dictionary. **Recommendation:** accept. [plans/07 §4.1](../../plans/07-design-system.md) would need updating, because it names Style Dictionary.

## What each option has to do

The spike showed both options need our generators, because neither produces usable Swift and Kotlin for 2025.10 values. So the tool's only job is to read DTCG files, resolve aliases and modes, and reject bad input.

| | Style Dictionary 5.8.0 | Terrazzo parser 2.10.0 |
|---|---|---|
| Reads the DTCG resolver file | **No.** Finds 0 tokens and raises no error | **Yes** |
| Mode handling | Our pre-build runs it once per combination | `resolver.apply(mode)`, built in |
| Invalid files rejected (below) | 2 of 10 | 7 of 10 |
| Agreement with the other on 528 values (spike) | Same | Same |
| Direct dependencies | 13, including Prettier and a zip library | 9 |
| Size of the package itself | 6.3 MB | 1.1 MB |
| Licence | Apache-2.0 | MIT |
| Maturity | Older, wider use | Younger; its API may move more |

## The test the spike skipped

Each invalid file went through all three checks, on this Mac, on 2026-11-04.

| Invalid input | Style Dictionary | Terrazzo | Official JSON schema |
|---|---|---|---|
| Alias to a token that doesn't exist | Rejected | Rejected | Accepted |
| Circular alias | Rejected | Rejected | Accepted |
| Colour as a string, `"#fff"` | **Accepted** | Rejected | Rejected |
| Colour with two components | **Accepted** | Rejected | Rejected |
| Dimension in `em` | **Accepted** | Accepted | Rejected |
| Duration in `min` | **Accepted** | Rejected | Rejected |
| No `$type` anywhere | **Accepted** | Accepted | Accepted |
| Unknown `$type` | **Accepted** | Accepted | Rejected |
| Alias to a different type | **Accepted** | Rejected | Accepted |
| Curve out of range | **Accepted** | Rejected | Rejected |

No single check catches everything, so validation runs three layers: the official schema, Terrazzo, and our own rules (`lib/validate.mjs`). Together they refuse all ten, and `test/validate.test.mjs` proves it.

A later finding: the schema checks a value only when the token states its own `$type`, so inherited types slipped past it, and Terrazzo let a string colour through in that case too. The validator now rechecks each token with its effective type.

## Why not stay on Style Dictionary

Its stock Swift and Kotlin outputs were the plan's main reason to pick it, and they're wrong. What's left is a tool we'd run once per mode, that accepts bad values, plus a pre-build to make up for it.

## Risks of this choice

- **A younger tool.** The API may change. The exact version is pinned and all use is in two files. The maintainer base wasn't checked: **verify** before v1.
- **Lint defaults.** Its default naming rule rejects `posterCard`, the plan's own name, so that rule is switched off.
- **Real volume.** This has run on 98 tokens in the source, 57 in the outputs. Real volume will be several hundred, and neither tool has been tried at that size.

## What would change this

- Terrazzo's API breaks badly at an upgrade. Fall back to a small resolver of our own or to Style Dictionary with the pre-build. The generators read a neutral table, so they don't change.
- Sean prefers the older, more widely used tool, accepting weaker built-in checks. The schema and our rules would still run.

## Related calls, also Claude's, also awaiting Sean

| Call | Why | Alternative |
|---|---|---|
| Light on TV shows dark rather than failing | A setting synced from a phone must not break a TV | Refuse it at build or at run time |
| High contrast on TV gives an 8 px ring, not the 4 px the spike's order produced | High contrast shouldn't thin the focus ring. Each form sets its own high-contrast width, so resolution order can't shrink it | A design decision under DS-004 may replace this |
| Reference tokens never reach the outputs | Components must never use them ([plans/07 §4.2](../../plans/07-design-system.md)), and absence enforces that | Expose them and rely on lint |
