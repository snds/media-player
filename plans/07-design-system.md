# Design system plan

_Status: plan for review. Nothing is built yet._
_Inputs: [design-system evaluation](../design-system/evaluation.md), [program plan](00-program-plan.md), [experience deltas](../docs/03-experience-deltas.md), [journeys](../docs/02-user-journeys.md)._
_Backlog: [backlog/design-system.md](../backlog/design-system.md) (prefix `DS`)._

## 1. The answer first

We build **our own design system**, in four layers, for **three UI stacks**:

| Layer | What it is | Who owns it |
|---|---|---|
| **Tokens** | Every design value (colour, type, spacing, motion, focus) named once, in one file format, in git. | DS team |
| **Behaviour** | Focus, keyboard, screen readers, gestures. Borrowed per stack, never rewritten. | Each stack's DS engineer |
| **Visual + motion** | Our look: components, media patterns, motion. This is the brand. | DS team |
| **TV focus** | How a remote moves focus between rows and items. One spec, three implementations. | DS team + TV engineers |

The three stacks, from the [program plan](00-program-plan.md):

| Stack | Covers | Behaviour layer | TV focus | Token output |
|---|---|---|---|---|
| **SwiftUI** | iPhone, iPad, Apple TV, Mac | Native SwiftUI controls | tvOS focus engine | Swift (`Color`, `Font`, `CGFloat`, motion structs) |
| **Jetpack Compose** | Android phones, tablets, Android TV, Google TV, Fire TV | Compose foundation + Material 3 internals, fully re-themed; Compose for TV (`tv-material`) | Compose for TV focus | Kotlin (`Color`, `TextStyle`, `Dp`, motion specs) |
| **SolidJS** | Browser, LG webOS, Samsung Tizen, Windows/Linux desktop (Tauri) | Ark UI (on Zag.js state machines, MIT) | Norigin Spatial Navigation (MIT) | CSS custom properties + TypeScript constants |

**Effort:** about **270 person-weeks for v1** (range 260–330 with a risk buffer), over roughly **14 months** with a peak team of 6–8.
The evaluation's figure of ~177 person-weeks covered one stack plus web TV. We add SwiftUI and Compose at about 40–60 person-weeks each. Section 12 shows the sums.

**Phases 0 and 1 can start before the product has a name.** Brand exploration runs on a working name; tokens are named by meaning, not by brand.

## 2. Principles

These come from the program plan's experience principles, turned into design-system rules.

1. **Content is the interface.** Artwork, backdrops and video carry the look. Chrome is quiet, thin and translucent.
2. **Dark first.** Dark is the default everywhere. Light exists on handheld and desktop only. TV is dark only.
3. **Focus is unmistakable.** On TV, the focused item is obvious from 3 metres. Scale, light and outline together. Never colour alone.
4. **One value, one name.** No hard-coded colour, size or duration in any component. If a value isn't a token, it doesn't ship.
5. **Native feel, our voice.** Each platform's controls behave natively (scrolling, back gestures, screen readers). Our brand shows in colour, type, motion and media components.
6. **Motion explains.** Motion shows where things came from and where focus went. Every motion has a reduced-motion version.
7. **Accessible by default.** Contrast, text scaling, screen readers and captions are part of "done", not a later pass.
8. **Measured on real screens.** TV decisions are checked on real TVs, not monitors.

## 3. Brand and visual direction (Phase 0)

The product has no name yet ([program plan, open decision 2](00-program-plan.md#open-decisions-for-sean)). We run visual direction without one.

| Step | What happens | Output | Weeks |
|---|---|---|---|
| 1. Audit | Review competitor UIs (Plex, Infuse, Apple TV app, Netflix, Kodi skins, Plexamp) for patterns to model and to avoid. Reference only. | Pattern board with do/don't notes | 1 |
| 2. Mood directions | Three distinct directions (for example "warm cinema", "gallery calm", "night-drive neon"). Each with colour, type, motion and focus sketches. | 3 direction boards | 1.5 |
| 3. TV legibility and focus spike | Real Apple TV, Android TV and webOS/Tizen sets. Two type families × three focus treatments × two neutral ramps. Viewed at 3 m in a dim room. | Test report with a pick | 1 |
| 4. Choose and refine | Sean picks a direction. Refine into a direction spec: neutral ramp, accent, type, radius, focus, motion personality. | Visual direction spec v1 | 1 |
| 5. Name-ready slots | Logo and wordmark slots in the system that accept the final name later without layout changes. | Placeholder logo tokens and components | 0.5 |

Rule: the direction is described in tokens (values and meanings), so renaming the product later only changes the logo and copy.

## 4. Token architecture

### 4.1 Format and tool

- **Format:** W3C Design Tokens (DTCG) format, stable version 2025.10. Files: `tokens/**/*.tokens.json` in the monorepo.
- **Tool: Style Dictionary** (Apache-2.0).

**Why Style Dictionary over Terrazzo.**
Both read DTCG files. Style Dictionary has mature, built-in output formats for **Swift (iOS) and Kotlin (Compose)**, which are two of our three stacks. It has a larger user base and more examples for multi-platform builds.
Terrazzo is DTCG-native and strong on CSS and JavaScript, but its Swift and Kotlin outputs are thinner, so we would write more custom plugins.
We keep Terrazzo as a fallback. The token files are the same either way, so switching later costs only the build scripts. (**Verify** in Phase 1: Style Dictionary's current support for DTCG theme/mode resolution. If it lacks it, we compose modes in our own small pre-build step.)

### 4.2 Tiers

| Tier | Purpose | Example |
|---|---|---|
| **Reference** | Raw values. Never used directly by components. | `color.palette.ember.500`, `size.scale.7` |
| **System** | Meaning. What components use. | `color.surface.raised`, `color.text.secondary`, `motion.focus.enter` |
| **Component** | One component's specific choices. | `posterCard.focus.scale`, `scrubber.track.height` |
| **Dynamic** | Filled at runtime from artwork. Few on purpose. | `color.dynamic.accent`, `color.dynamic.scrim`, `color.dynamic.onAccent` |

### 4.3 Modes

Modes are sets of overrides on top of the base. They combine on two axes plus one accessibility switch.

| Axis | Values | Notes |
|---|---|---|
| **Theme** | `dark` (default), `light`, `high-contrast` | `light` only for handheld and desktop. `high-contrast` follows the OS setting. |
| **Form factor (density)** | `handheld`, `desktop`, `tv` | Changes type scale, spacing, hit targets, focus scale, motion distance. |
| **Reduced motion** | on / off | Swaps motion tokens to fades or instant changes. Follows the OS setting. |

The build outputs one file per stack containing all combinations, so apps switch modes at runtime without reloading.

### 4.4 Outputs

| Stack | Output | How apps use it |
|---|---|---|
| SwiftUI | Swift package `DSTokens` (colours as asset-catalog-free `Color` values, fonts, spacing, radii, motion as `Animation` presets) | `@Environment` theme object; form factor picked by platform |
| Compose | Kotlin module `ds-tokens` (`Color`, `TextStyle`, `Dp`, `AnimationSpec`) | `CompositionLocal` theme; TV mode on Android TV |
| Solid / web | `tokens.css` (custom properties per mode via `[data-theme]`, `[data-form]`) + `tokens.ts` | CSS variables in components; TS for motion and canvas |
| Figma | Variables JSON for import | Variable collections with modes (§9) |
| Docs | Generated token reference pages | Docs site (§10) |

CI fails if any generated file is edited by hand, or if a component uses a raw value.

### 4.5 Artwork-derived palettes

1. **Server** extracts colours from each poster, backdrop and album cover when it ingests the item, using **Material Color Utilities** (Apache-2.0): quantise → score → tonal palette.
2. It stores 3–5 tones per item and sends them with the item's metadata. Every client, including future Roku, gets the same palette without computing it.
3. **Clients** map tones to the four dynamic tokens. A **contrast guard** clamps tones so text on them stays at or above 4.5:1 (WCAG AA).
4. Fallback: brand accent when the artwork is missing, too grey, or fails the guard.
5. Curators (R3) can override a title's palette in the admin console.

The server half is a server ticket; the DS owns the mapping rules, guard and tests. (Cross-link: `SRV` backlog.)

## 5. Foundations

| Foundation | Decisions we make | TV specifics |
|---|---|---|
| **Colour** | Warm-dark neutral ramp (not pure black), one brand accent, semantic roles (surface, text, border, state, success/warning/error), state layers, scrims and gradients over imagery. | No large pure-white areas (glare, OLED burn-in). |
| **Typography** | One variable UI family (Inter or a warmer OFL family, chosen in the TV spike), optional display face, roles: display, title, headline, body, label, caption, timecode (tabular figures). | Separate 10-foot scale: body 28–32 px at 1080p layout, titles 48–72 px, nothing under 24 px. |
| **Subtitles** | Subtitle style tokens: size steps, background box, edge style, colour. Default face **Atkinson Hyperlegible Next** (OFL). User settings override. ASS files render as authored. | Size steps tuned for 3 m viewing. |
| **Spacing and layout** | 4-point grid; layout grids per form factor; safe areas. | 1920×1080 design canvas, 5% overscan-safe margins, 2–3 rows visible. |
| **Shape** | Radius scale; poster, landscape, square and circle masks. | Slightly larger radii at TV scale. |
| **Elevation** | Elevation shown by lighter tone, glow and scale, not drop shadow alone. | Focus = highest elevation. |
| **Imagery** | Aspect ratios 2:3, 16:9, 1:1, 21:9; focal points; blur-hash placeholders; legibility gradients; image size tiers per form factor. | Title-treatment logos over backdrops. |
| **Iconography** | §8. | Filled variants and thicker strokes on TV. |
| **Motion** | §7. | Transform and opacity only on low-power TVs. |
| **Sound and haptics** | Optional focus sound on TV (off by default); haptic tokens on mobile. | — |
| **Accessibility** | Contrast rules, minimum targets (44 pt iOS, 48 dp Android, 24 px web pointer minimum), text scaling to 200%, screen reader patterns per component. | TV screen readers announce focus and position ("3 of 20"). |

## 6. Component inventory and ownership

### 6.1 How each component is built per stack

- **SwiftUI:** wrap native controls where they exist (buttons, toggles, lists, sheets, menus, search). Build our own only for media components. On tvOS, rely on the system focus engine and style with `.focusEffect` / button styles.
- **Compose:** build on Compose foundation; use Material 3 components only as internal behaviour, never their default look. On TV, use `tv-material` components (cards, carousels, immersive lists) re-themed with our tokens.
- **Solid:** Ark UI for behaviour (dialogs, menus, tabs, selects, toggles, sliders), our CSS for the look, Norigin for TV focus on webOS, Tizen and desktop 10-foot mode.

### 6.2 Inventory

**Core (22):** Button (incl. icon button), Toggle/Switch, Checkbox/Radio, Text field, Search field, Select/Menu, Dialog/Sheet, Tabs/Segmented control, Chip/Tag, Badge (4K, HDR, Dolby Vision, Atmos, rating), Avatar, Progress (linear/ring), Skeleton, Toast, Tooltip (pointer only), List item, Navigation (tab bar, side rail, top bar), Top bar, Empty state, Error state, On-screen keyboard (TV), Image (placeholder + focal point).

**Media (18):** Poster card, Hero/billboard, Shelf/rail, Grid/wall, Details page, Episode list, Player chrome (OSD), Scrubber with trickplay, Track pickers, Up next / skip intro / skip credits, Mini-player / PiP controls, Now playing (audio), Search results, Settings patterns, Onboarding and device-code sign-in, Profile switcher, Cast/device picker, **Stream details panel** (new; delta D4: "Direct play · DV P8 · Atmos passthrough").

**Admin patterns (6, web only in v1):** Data table, Form section, Health card, Session timeline (journey J12), Log viewer, Wizard stepper.

### 6.3 Ownership

| Component group | Design owner | Build owner | Platforms |
|---|---|---|---|
| Core | DS designer | DS engineer per stack | All three |
| Media | Product designer + DS designer | DS engineer per stack; player components co-owned with each app's playback engineer | All three |
| TV variants | DS designer (TV) | TV engineers (Apple TV, Android TV, TV web) | SwiftUI tvOS, Compose TV, Solid TV |
| Admin patterns | Product designer | Web team | Solid |

## 7. Motion system

| Part | Spec |
|---|---|
| **Duration tokens** | `instant` 0, `fast` 120 ms, `base` 200 ms, `slow` 320 ms, `scene` 480 ms (start values; tuned in Phase 1). |
| **Easing tokens** | `standard`, `enter` (decelerate), `exit` (accelerate), `emphasised`. |
| **Springs** | `focus` (quick, slight overshoot), `gentle` (sheets), `snappy` (toggles). Expressed as stiffness/damping, mapped per stack. |
| **Core choreography** | Focus grow-and-lift (1.05–1.10 scale, 150–200 ms); poster → details shared-element transition; hero crossfade; OSD fade-in on input, auto-hide after 4 s; scrubber thumbnail follows the playhead; sheet and panel slide. |
| **Reduced motion** | Every motion token has a reduced pair: crossfade or instant. |
| **TV budget** | On TV web, animate only `transform` and `opacity`; no blur animations; at most one large image animating at a time. |
| **Prototyping** | Key transitions prototyped in Figma motion, Rive or Lottie; values copied back as tokens. |

## 8. Icons and fonts

| Asset | Choice | Licence | Notes |
|---|---|---|---|
| Base icon set | **Phosphor** | MIT | Six weights; we use regular, bold, fill. |
| Media glyphs | Custom: play/pause morph, skip ±10/±30, subtitles, audio track, HDR, Dolby Vision, Atmos, cast, AirPlay-style output, PiP, chapters, up next | Ours | Drawn on Phosphor's grid. Dolby/DTS/AirPlay logos only under their trademark rules. |
| UI typeface | Inter (OFL) or a warmer OFL family picked in the TV spike | OFL 1.1 | Variable font, tabular figures. |
| Subtitle default | Atkinson Hyperlegible Next | OFL 1.1 | Legibility-focused. |
| Platform faces | SF Pro only on Apple platforms if we choose system type there | Apple licence | **Never** SF Symbols or SF Pro outside Apple platforms. No Segoe UI. |

Delivery: icons as SVG source → SF-compatible vector assets (Apple), Android vector drawables, and an SVG sprite or Solid components (web). One build step, from the same source.

## 9. Figma library plan

Standing rule: **every screen uses real library components, never hand-built shapes.**

| File | Contents |
|---|---|
| `DS / Foundations` | Variable collections: Colour (modes: dark, light, high-contrast), Form factor (handheld, desktop, tv), Motion (documentation). Type styles per scale. |
| `DS / Icons` | Phosphor subset + custom media glyphs as components. |
| `DS / Core` | 22 core components; variants for state (rest, hover, focus, pressed, selected, disabled), size and form factor. |
| `DS / Media` | 18 media components with all states. |
| `DS / TV` | 10-foot variants; focus states first-class; overscan-safe frame. |
| `DS / Admin` | Admin patterns. |
| `DS / Templates` | Home, details, player, search, settings, onboarding per form factor — built only from library instances. |

- **Sync:** Figma variables ⇄ DTCG JSON through a token plugin or Figma's variables export. Git is the source of truth; Figma is updated from it.
- **Code Connect:** each component mapped to its SwiftUI, Compose and Solid code.
- **Sample artwork:** a placeholder poster set we have rights to, for testing dynamic palettes.
- **Checks:** a monthly audit for detached instances and raw values in product files.

## 10. Documentation site

- **Astro Starlight** site with live Solid components embedded (fits the Solid stack better than Storybook's React-first tooling). Storybook for Solid stays an option for isolated component work.
- Pages per foundation and component: purpose, anatomy, states, do/don't, accessibility, tokens used, code for each stack.
- Native components shown with screenshots and short videos generated from snapshot tests.
- **TV simulator page:** arrow-key navigation over real Solid components at 1080p with the safe-area overlay.
- Token reference generated from the token files on every build.

## 11. Governance, contribution and QA

### 11.1 Governance

- **Core team:** design lead, DS designer, three DS engineers (one per stack), part-time accessibility specialist, part-time docs.
- **Contribution flow:** proposal (problem, usage, platforms) → design review → build in all three stacks (or a ticket per stack) → docs → release. A component isn't "done" until it exists in every stack that needs it.
- **Versioning:** semantic versions for tokens and each stack's component package; changelog; one-minor-version deprecation window.
- **Cadence:** weekly office hours; monthly pattern review; quarterly Figma ↔ code drift audit.
- **Metrics:** share of screens built from DS components, token coverage, accessibility defects open, time to build a new screen.

### 11.2 Definition of done for a component

1. Uses tokens only.
2. All states, including focus and selected-plus-focused.
3. Screen reader labels and roles checked on each platform.
4. Reduced-motion variant.
5. Handheld, desktop and TV variants where relevant.
6. Snapshot or visual tests in each stack.
7. Docs page and Figma component with Code Connect.
8. TV components reviewed on real hardware.

### 11.3 QA

| Check | Tool / method | Where |
|---|---|---|
| Visual regression (web) | Playwright screenshots | CI, every PR |
| Snapshot (SwiftUI) | Swift snapshot testing | CI |
| Snapshot (Compose) | Compose screenshot testing (Paparazzi or Roborazzi) | CI |
| Contrast | Token-level contrast tests for every text/surface pair, every mode | CI |
| Dynamic palette guard | Run the guard against 500 real artworks; fail below 4.5:1 | CI (nightly) |
| Accessibility (web) | axe-core + manual keyboard and screen reader passes | CI + each release |
| Accessibility (native) | VoiceOver, TalkBack, TV screen readers | Each release |
| TV legibility and focus | Real TVs at 3 m, dim room, scripted checklist | Each phase gate |
| TV performance | Frame-rate traces on a 2021 webOS and Tizen set during rail scrolling | Phase 2 onward |

## 12. Effort

| Phase | Weeks | Person-weeks | Output |
|---|---|---|---|
| 0. Direction | 4 | ~12 | Direction spec, TV spike result, principles |
| 1. Foundations + token pipeline | 8 | ~34 | Token repo, Style Dictionary build to Swift, Kotlin, CSS/TS, Figma variables, palette guard, icon set v0 |
| 2. Core components (Solid first) | 12 | ~51 | 22 core components in Solid + docs |
| 3. Media + TV components (Solid + TV web) | 12 | ~69 | 18 media components, Norigin focus, TV web hardware testing |
| 4. Docs, governance, adoption | 6 | ~15 | Docs site, contribution process |
| **Subtotal (evaluation's base)** | | **~181** | |
| + SwiftUI component layer (iOS, iPadOS, tvOS, macOS) | ~12 (parallel) | ~50 | Core + media in SwiftUI, tvOS focus styling |
| + Compose component layer (mobile + Compose for TV) | ~12 (parallel) | ~45 | Core + media in Compose and Compose for TV |
| **Total v1** | **~14 months elapsed** | **~276 (range 260–330)** | |

Run cost after v1: 3–4 people (one design, one engineer per stack part-time or two shared).

## 13. Milestones aligned to app phases

| App phase ([program plan §4](00-program-plan.md#4-phases)) | DS milestone |
|---|---|
| 0. Spikes + foundations | Direction chosen; TV spike done; token pipeline produces Swift, Kotlin, CSS; Figma foundations live. |
| 1. Server + web | Solid core components + admin patterns + first media components ready for the web app. |
| 2. TV apps | SwiftUI tvOS and Compose TV media components + TV focus spec implemented; poster card, shelf, hero, details, player OSD, scrubber, pickers. |
| 3. Mobile | SwiftUI and Compose handheld variants; mini-player, downloads UI, cast picker, now playing. |
| 4. Desktop | Desktop density mode; pointer states; window chrome; 10-foot HTPC mode in Solid. |
| 5. TV web + v1.0 | TV web performance pass; docs site public; DS 1.0 tagged. |
| 6. Should-haves | Music app patterns; watch-together; advanced metadata editing. |

## 14. TV focus and selection spec (summary)

One spec, three implementations (tvOS focus engine, Compose for TV, Norigin).

| Rule | Spec |
|---|---|
| States | `rest`, `focused`, `selected`, `selected+focused`, `pressed`, `disabled`, `playing`. Each has a distinct look. |
| Focused look | Scale 1.05–1.10, raised tone + soft glow, 2–3 px outline in high-contrast mode. Never colour only. |
| Movement | Arrows move to the nearest item in that direction. Moving into a row restores that row's last focused item. |
| Rows | Horizontal rows scroll to keep focus at a fixed "focus column" (left-aligned, Netflix-style) or centred — chosen in the TV spike. |
| Back | Back always goes up one level; on a row's later items, first Back jumps to the row start, second leaves. |
| Long press / menu key | Opens the context menu (mark watched, add to list, versions). |
| Never lost | Focus never lands on nothing. After content loads, focus is restored to the remembered item. |
| Announcement | Screen readers announce label, position ("4 of 20") and state. |
| Timing | Focus visual responds in under 100 ms; scroll animation finishes before the next key repeat. |

## 15. Risks

| Risk | Effect | Mitigation |
|---|---|---|
| Three stacks drift apart | Inconsistent product | Tokens shared; component specs written once; drift audit; one DS engineer per stack in the same team |
| TV web performance on 2021 sets | Laggy rails | Early hardware tests in Phase 0–1; motion budget; Lightning renderer as later fallback |
| Artwork palettes ugly or low-contrast | Brand damage, unreadable text | Contrast guard, curated overrides, nightly test on 500 artworks |
| Brand name arrives late | Rework | Name-ready logo slots; tokens named by meaning |
| Style Dictionary mode support gaps | Build complexity | Own pre-build step; Terrazzo fallback with same token files |
| Figma ⇄ code sync breaks | Designers and code disagree | Git is the source of truth; automated import; monthly audit |
| Licence slips (SF Symbols, trademarks) | Legal risk | Licence checklist in DS definition of done; CI asset scan |
