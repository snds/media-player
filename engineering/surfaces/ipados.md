# Surface plan: iPadOS (iPad)

_Status: engineering plan. Nothing is built. Written 2026-10-29._
_Surface ID: `ipados` · Tier 1 · Owner: Apple team · Backlog prefix `APL`._
_This surface ships in the **same universal binary as [ios.md](ios.md)**. This file records only what differs. Anything not listed here follows ios.md._
_Reads with: [core/05-surface-adapter-contract.md](../core/05-surface-adapter-contract.md), [research/surfaces/apple.md §2](../../research/surfaces/apple.md), [research/surfaces/context-of-use.md §1.2](../../research/surfaces/context-of-use.md), [experience/](../../experience/) (02 surface variances)._

## 1. Intent

**The iPad is three things in one: a personal screen, the household's "kids' device", and a big remote with admin power.**
It must never feel like a stretched phone, and never like a TV layout with focus rings that touch users cannot use ([context-of-use.md §1.2](../../research/surfaces/context-of-use.md)).
- Content model, words and player match the TV.
- Layout follows **window size**, not device type. iPadOS 26 gives free-form windows on every iPad, so a "1/3-width iPad" is a phone layout and a full-screen iPad Pro is close to a desktop.
- Keyboard and trackpad users get focus groups (Tab between areas, arrows within). This is the bridge to the TV focus model.
- A child-locked iPad behaves like the TV: profile picker, PIN to leave the child profile.

**Who uses it.** Members, children, and P5 curators fixing metadata on the sofa.

**Tier 1.** Same beta and launch as iPhone (Phase 3 beta, Phase 5 1.0).

## 2. Targets

| Item | Decision | Source |
|---|---|---|
| Minimum OS | **iPadOS 26** (matches iOS). iPadOS 27 device list: verify. | [apple.md §2.1](../../research/surfaces/apple.md), `APL-007` |
| Reach | iPadOS 26 on 79% of recent and 68% of all iPads (June 2026) | [apple.md §2.1](../../research/surfaces/apple.md) |
| Tiers | Base iPads on A-series (no AV1 before A17 Pro / M4, verify per model); iPad Air M-series; iPad Pro M4/M5 (tandem OLED, reference-grade HDR, AV1) | [apple.md §2.1](../../research/surfaces/apple.md) |
| External display | M1 and later: full external display with Stage Manager. Others mirror. | [apple.md §2.3](../../research/surfaces/apple.md) |

**Lab devices:** iPad 10th gen (A14, base tier and kids' device), iPad Air M2, iPad Pro M4 (HDR reference, AV1), an M-series iPad with an external HDR monitor and a USB-C to HDMI TV connection, Magic Keyboard with trackpad, an Xbox controller.

## 3. Store & distribution

Same App Store record and review plan as [ios.md §3](ios.md). iPad screenshots are required separately.
**visionOS:** mark the iPad build "Designed for iPad" compatible on Apple Vision Pro from day one. It costs nothing and gives some reach before the native `visionos` surface (`APL-128`, Phase 7) ([apple.md §5](../../research/surfaces/apple.md)).

## 4. Tech stack & how the core links

Identical to [ios.md §4](ios.md): one binary, the same Rust `.xcframework`, the same `Features/*` view models.
iPad-specific work is in the view layer only:
- `NavigationSplitView` sidebar that collapses to tabs in compact width (plan §5.1).
- List–detail at expanded width: library on the left, details on the right.
- Multiple scenes (`UIScene`) so the player and the library can be separate windows.
- A second `UIWindowScene` on an external display for the player.
- `UIKeyCommand` / SwiftUI `.keyboardShortcut`, shown in the iPadOS 26 menu bar.

**The core supplies layout-neutral view state.** It never asks "is this an iPad?". The view picks a layout from the size class the window reports. This matches the core rule that surfaces render and adapt but do not re-implement logic ([core/01-app-core.md](../core/01-app-core.md)).

## 5. Adapter contract implementation

Generated interfaces to implement (contract v0, CORE-127): Swift [`CoreAdapters.swift`](../../core/bindings/adapters/swift/CoreAdapters.swift), in [`core/bindings/adapters/`](../../core/bindings/adapters/).

Only rows that differ from [ios.md §5](ios.md) are filled in. "Same" means identical code.

| Interface | iPadOS implementation |
|---|---|
| `PlayerEngine` | Same. |
| `DisplayCaps` | Same probes, **per window scene**: the internal panel and an external display report separately. External display: HDR output and refresh-rate switching are **not app-controllable** (verify). The adapter reports `externalDisplay = mirrorBestEffort` so the core does not promise HDR there ([apple.md §2.3](../../research/surfaces/apple.md)). |
| `AudioOutputCaps` | Same, plus HDMI route when a USB-C adapter is used (LPCM only, verify channel count). |
| `MediaSession` | Same. |
| `SecureStore` | Same. On **Shared iPad** (education/enterprise), keychain is per managed user; Local Network permission is shared by all users ([apple.md §2.5–2.6](../../research/surfaces/apple.md)). |
| `FileStore` | Same; larger default download budget (core storage quota reads device capacity). |
| `NetworkAccess` | Same Local Network rules as iPhone. |
| `BackgroundWork` | Same. |
| `LauncherIntegration` | Same, plus larger widget families. |
| `InputModel` | Touch; **keyboard focus groups** (Tab moves between sidebar, grid and player; arrows move within) ([context-of-use.md §1.2](../../research/surfaces/context-of-use.md)); pointer effects with trackpad; full keyboard shortcuts in the menu bar; game controllers; Pencil hover treated as pointer only. |
| `A11yBridge` | Same, plus Full Keyboard Access and Switch Control tested on iPad (`APL-112`). |
| `Notifications` | Same. |
| `CastHandoff` | Same; also Apple Handoff with Mac (`APL-096`). |
| `Entitlements` | Same (none in v1). |
| `TelemetrySink` | Same. |
| `Lifecycle` | Same, plus scene lifecycle: each window has its own state; the player scene keeps playing when another scene is closed; window resizing never restarts playback. |

## 6. Playback specifics

- Same engines, codecs and subtitle path as iPhone at the same chip tier ([apple.md §2.3](../../research/surfaces/apple.md)).
- **iPad Pro M4/M5** is our best Apple HDR panel after a Mac XDR. Use it as the reference for EDR tone-mapping tests.
- **External display:** treat it as "mirror at best quality", not as a TV mode. `AVPlayer` can use external playback mode; the native pipeline can render into a second window scene. No frame-rate switching, no DV signalling to the external TV (verify). The stream panel says "External display: HDR and frame-rate matching are controlled by iPadOS."
- **Picture in Picture** and **Slide Over** both keep playback; PiP is the preferred way to browse while watching.
- **Split View / small windows:** at compact width the player uses the phone controls; at regular width the TV-style info panel tabs.

## 7. Parity vs golden path

| GP | Parity | Why |
|---|---|---|
| GP-1 Server ready | **Adapted** | As iPhone. A curator can do metadata fixes; server setup still happens on a computer. |
| GP-2 Pair/sign in | **Adapted** | As iPhone; can also approve TVs. |
| GP-3 Who's watching | **Adapted** | Personal iPad: no picker at launch. **Child-locked or family iPad: picker kept** (Full, as TV). Set per device in Settings. |
| GP-4 Home | **Adapted** | Same rails; sidebar instead of tabs at regular width; more cards per row. |
| GP-5 Find | **Full** | Typed search; keyboard shortcut ⌘F. |
| GP-6 Detail | **Adapted** | Two-column at expanded width. |
| GP-7 Start playback | **Adapted** | As iPhone. External display is Reduced (no HDR/AFR control). |
| GP-8 Watching | **Adapted** | Touch or keyboard (Space, ←/→); TV-style track panel at regular width. |
| GP-9 Finish | **Full** | |
| GP-10 Continue elsewhere | **Full** | Hand-off, remote mode, AirPlay, Cast, Apple Handoff to Mac. |

## 8. Surface-specific features

- **Adaptive layouts at every window size**, including iPadOS 26 free-form windows and 1/3-width Split View (`APL-023`, `APL-144`).
- **Multi-window:** library and player in separate windows.
- **Keyboard shortcuts** matching the Mac app ([macos.md](macos.md)) so muscle memory carries across.
- **Kids' device mode:** child profile lock with exit PIN, mature artwork hidden, the same rules as the TV.
- **Curator tools:** the manage surface (metadata edit, collections) at regular width only.

## 9. Performance & resource budgets

Reference: iPad 10th gen (A14).

| Metric | Budget |
|---|---|
| Cold start to cached Home | ≤ 1.0 s |
| Window resize to stable layout | ≤ 150 ms, no playback interruption (new) |
| Scroll | 60/120 fps |
| Play start, LAN direct play | ≤ 1.5 s |
| Memory, browsing (full-screen grid, 3 columns of details) | ≤ 300 MB (new; iPad grids hold more posters) |
| App download size | Shared with iPhone (≤ 60 MB) |

## 10. Risks & spikes

| Risk | Severity | Response |
|---|---|---|
| External display behaviour differs by model and adapter | Medium | Lab test on an M-series iPad with an external HDR monitor; honest stream-panel text. |
| Free-form windows produce untested sizes | Low | Snapshot tests at 1/3, 1/2, 2/3 and full width, and odd free-form sizes (`APL-144`). |
| Keyboard focus groups and touch disagree on "current item" | Low–Medium | One focus model from the design system; keyboard focus never shown during touch input. |
| Shared iPad shares one Local Network state | Low | Document it; nothing to build. |

## 11. Changes to existing plans

| Plan / ticket | Change | Reason |
|---|---|---|
| `APL-023` | Extend "Stage Manager sizes" to iPadOS 26 free-form windows on all iPads | [apple.md §2.3](../../research/surfaces/apple.md) |
| plans/05 §8 lab | Add an M-series iPad with an external HDR monitor | [apple.md §2.9](../../research/surfaces/apple.md) |
| plans/05 §5.2 profile picker | Per-device setting: personal (skip) or family/child (keep) | [context-of-use.md §1.2, §4.2](../../research/surfaces/context-of-use.md) |
| `APL-128` | Note "Designed for iPad" on visionOS from day one | [apple.md §5](../../research/surfaces/apple.md) |

## 12. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-144 | Snapshot tests for iPad window sizes incl. free-form and 1/3 width | test | P0 | 3 | S | APL-031 | D6 | Every key screen has snapshots at 1/3, 1/2, 2/3, full and two free-form sizes; no clipped actions. |
| APL-145 | Keyboard focus groups across sidebar, grid and player on iPad | feature | P1 | 3 | M | APL-028 | GP-4, GP-8 | Tab moves between areas, arrows within; Full Keyboard Access completes J4 without touch. |
| APL-146 | Player on external display via second window scene | feature | P2 | 3 | M | APL-064 | J4 | Player renders on an external monitor while controls stay on the iPad; stream panel states external-display limits. |
| APL-147 | Per-device family/child mode keeping the profile picker | feature | P1 | 3 | S | APL-038 | J10, GP-3 | A device set to family mode shows the picker on launch and requires the PIN to leave a child profile. |
| APL-148 | Mark iPad build compatible with Apple Vision Pro | infra | P2 | 5 | S | APL-013 | — | App installs and plays on visionOS as a "Designed for iPad" app; known gaps recorded. |

## 13. Phase/milestone placement

| Phase | iPadOS milestone |
|---|---|
| 1 | Size-class layouts designed (`APL-023`). |
| 3 | **Beta with iPhone:** sidebar, list–detail, multi-window, keyboard focus groups, family mode, downloads. |
| 5 | **1.0**; "Designed for iPad" on visionOS enabled. |
