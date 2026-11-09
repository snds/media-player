# Backlog — Design system (`DS`)

Plan: [plans/07-design-system.md](../plans/07-design-system.md). Format: [program plan §8](../plans/00-program-plan.md#8-backlog-structure).
Priorities: `P0` must for its phase · `P1` should · `P2` could · `P3` later. Sizes: `S` ≤ 3 days · `M` ≤ 2 weeks · `L` ≤ 4 weeks · `XL` split first.

### DS-E01 — Brand and visual direction: pick a look we can build on, before the product has a name

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DS-001 | Audit competitor UIs and write a do/don't pattern board | design | P0 | 0 | S | — | D5, D6 | Board covers Plex, Infuse, Apple TV app, Netflix, Kodi skins, Plexamp, with at least 10 do and 10 don't notes. Provisional 2026-11-09 (Claude's first stab, Sean to refine): Use the 16 do and 16 don't notes in `design-system/01-pattern-board.md` as the reference for the principles and the TV flows. |
| DS-002 | Write design-system principles v1 | docs | P0 | 0 | S | DS-001 | A9 | Eight principles published in the docs repo and agreed by design lead and Sean. Provisional 2026-11-09 (Claude's first stab, Sean to refine): Adopt the eight principles in `design-system/02-principles.md`, with its three changes, and let Sean's agreement alone stand in for the design lead's. |
| DS-003 | Produce three visual direction boards | design | P0 | 0 | M | DS-001 | — | Each board shows colour, type, focus and motion sketches on home, details and player screens. Provisional 2026-11-09 (Claude's first stab, Sean to refine): Written directions only, in `product/06-first-stab-decisions-2026-11-09.md`: three directions in words (Gallery calm, Warm cinema, Night drive), with no boards and no Figma. |
| DS-004 | Run TV legibility and focus spike on real TVs | spike | P0 | 0 | M | DS-003 | D5, J4 | Two type families × three focus treatments tested on Apple TV, Android TV and a webOS or Tizen set at 3 m; report names a winner. |
| DS-005 | Decide visual direction with Sean | decision | P0 | 0 | S | DS-003, DS-004 | — | One direction chosen and recorded with reasons. Provisional 2026-11-09 (Claude's first stab, Sean to refine): Gallery calm as the working direction: a dark neutral ramp, one restrained accent, a bright focus ring, plain type and quiet motion; it waits on the DS-004 TV test and Sean's eye. **Decided 2026-11-09 by Sean: Warm Cinema**, which replaces Gallery calm: deep warm blacks, warm off-white ink and one amber light (#E0A458), titles in DM Serif Display and everything else in DM Sans (DM Mono for technical lines), 12px corners, a 3px amber focus ring 3px out, and three modes: cinema (default), matinee (light) and projector (high contrast). Its files are kept unchanged in `web/packages/tokens/warm-cinema/` (`tokens.json`, the brand book `README.md`, the reference `bundle.css`). **On the web, on this Mac, 2026-11-08, not yet on GitHub CI:** the browser app is drawn in it (see [WEB-006](web.md) and [WEB-018](web.md)), with a mode choice in Settings, and a test measures WCAG contrast for every text, edge and focus pair the brand book lists, in every mode: all pass (4.5:1 text, 7:1 in projector, 3:1 edges, focus and progress). Not done: the reasons are Sean's and aren't written down here beyond the brand book; Apple, Android and TV still use the placeholder tokens in `tokens/` (Warm Cinema isn't in that package's W3C format yet); the brand book's icons and components such as Chip, Badge, Hero and TopNav aren't built; nobody has looked at the three modes in a browser (no visual check). |
| DS-006 | Write visual direction spec v1 | design | P0 | 0 | M | DS-005 | — | Spec lists neutral ramp, accent, type, radius, focus look and motion personality as candidate token values. |
| DS-007 | Add name-ready logo and wordmark slots | design | P1 | 0 | S | DS-006 | — | Logo slot components exist in Figma and code; swapping the logo changes no layout. |
| DS-008 | Apply final name and logo once chosen | design | P1 | 5 | S | DS-007 | — | Final brand assets replace placeholders across Figma, tokens and docs. |

### DS-E02 — Token pipeline: one token source builds Swift, Kotlin, CSS and Figma

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DS-010 | Set up token repo structure in DTCG 2025.10 format | infra | P0 | 0 | S | — | A9 | `tokens/` holds reference, system and component tiers; files validate against the DTCG schema in CI. |
| DS-011 | Verify Style Dictionary mode support; choose pre-build approach | spike | P0 | 0 | S | DS-010 | A9 | Written result says whether modes resolve natively or need our pre-build step; Terrazzo fallback noted. |
| DS-012 | Build CSS custom properties and TS constants output | infra | P0 | 0 | M | DS-011 | A9 | `tokens.css` switches by `[data-theme]` and `[data-form]`; `tokens.ts` exports typed values. |
| DS-013 | Build Swift package output (`DSTokens`) | infra | P0 | 0 | M | DS-011 | A9 | Swift package compiles for iOS, tvOS and macOS and exposes colours, fonts, spacing and motion presets per mode. |
| DS-014 | Build Kotlin module output (`ds-tokens`) | infra | P0 | 0 | M | DS-011 | A9 | Kotlin module compiles and exposes Compose `Color`, `TextStyle`, `Dp` and animation specs per mode. |
| DS-015 | Build Figma variables import from tokens | infra | P0 | 1 | M | DS-012 | A9 | Running the import updates Figma variable collections and modes with no manual edits. |
| DS-016 | Publish token packages from CI with semantic versions | infra | P0 | 1 | S | DS-012, DS-013, DS-014 | — | Tagging a release publishes CSS/TS, Swift and Kotlin packages with a changelog. |
| DS-017 | Add CI guard against hand-edited generated files | infra | P0 | 1 | S | DS-016 | — | A PR that edits a generated file fails CI with a clear message. |
| DS-018 | Add lint rule against raw values in components (all stacks) | infra | P1 | 1 | M | DS-016 | — | Lint fails on hard-coded colours, sizes or durations in Solid, Swift and Kotlin component code. |

### DS-E03 — Foundations: colour, type, spacing, shape, elevation, imagery and accessibility rules

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DS-020 | Define colour reference ramps and semantic roles | design | P0 | 1 | M | DS-006, DS-010 | — | Neutral, accent and status ramps plus semantic roles exist as tokens for dark, light and high-contrast. |
| DS-021 | Define handheld/desktop type scale | design | P0 | 1 | S | DS-006 | — | Display to caption roles plus timecode role exist as tokens with line heights. |
| DS-022 | Define 10-foot TV type scale | design | P0 | 1 | S | DS-004, DS-021 | D5 | TV body is 28–32 px at 1080p layout and nothing is under 24 px. |
| DS-023 | Define subtitle style tokens | design | P0 | 1 | S | DS-021 | D7, J9 | Size steps, background, edge and colour tokens exist; default face is Atkinson Hyperlegible Next. |
| DS-024 | Define spacing, grids and safe areas per form factor | design | P0 | 1 | S | DS-010 | — | 4-pt scale, layout grids and a 5% TV overscan-safe margin exist as tokens. |
| DS-025 | Define shape and elevation tokens | design | P0 | 1 | S | DS-020 | — | Radius scale and elevation-by-tone-and-glow tokens exist for each theme. |
| DS-026 | Define imagery rules: ratios, focal points, placeholders, gradients | design | P0 | 1 | S | DS-020 | J4 | Spec covers 2:3, 16:9, 1:1, 21:9, blur-hash placeholders and legibility gradients. |
| DS-027 | Write accessibility foundations: contrast, targets, scaling, screen reader patterns | docs | P0 | 1 | M | DS-020, DS-021 | D5 | Rules published; every text/surface token pair meets 4.5:1 (3:1 for large text). |
| DS-028 | Define optional TV focus sound and mobile haptic tokens | design | P2 | 2 | S | DS-020 | — | Tokens exist; sound is off by default. |

### DS-E04 — Icons and fonts: a licensed, consistent icon and type kit for every platform

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DS-030 | Select Phosphor subset and weights | design | P0 | 1 | S | DS-006 | — | Subset list of needed icons in regular, bold and fill is in the repo with the MIT licence. |
| DS-031 | Draw custom media glyphs on Phosphor grid | design | P0 | 1 | M | DS-030 | D4, J5 | Play/pause, skip ±10/±30, subtitles, audio track, HDR, DV, Atmos, cast, PiP, chapters, up next drawn and reviewed at TV size. |
| DS-032 | Build icon pipeline to Apple, Android and web formats | infra | P0 | 1 | M | DS-030 | — | One source SVG set builds Apple vector assets, Android vector drawables and Solid components in CI. |
| DS-033 | Animate play/pause morph per stack | feature | P1 | 2 | S | DS-031, DS-040 | — | Morph runs in SwiftUI, Compose and Solid and has a reduced-motion version. |
| DS-034 | Package UI and subtitle fonts with licences | infra | P0 | 1 | S | DS-004 | — | Variable UI font and Atkinson Hyperlegible Next ship in all three stacks with OFL files included. |
| DS-035 | Write licence checklist for icons, fonts and trademarks | docs | P0 | 1 | S | DS-030, DS-034 | — | Checklist bans SF Symbols/SF Pro outside Apple, Segoe UI and Kodi assets, and covers Dolby/DTS logo rules. |

### DS-E05 — Motion system: motion tokens, springs and choreography that explain changes

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DS-040 | Define duration, easing and spring tokens with reduced pairs | design | P0 | 1 | S | DS-006 | — | Every motion token has a reduced-motion pair; tokens output to all three stacks. |
| DS-041 | Prototype focus grow-and-lift on real TVs | spike | P0 | 1 | S | DS-040, DS-004 | D5 | Prototype runs on Apple TV, Android TV and a webOS/Tizen set; values recorded as tokens. |
| DS-042 | Prototype poster-to-details shared-element transition | design | P1 | 1 | M | DS-040 | J4 | Prototype exists with durations and easings recorded as tokens. |
| DS-043 | Specify player OSD show/hide and scrubber motion | design | P0 | 1 | S | DS-040 | J5 | Spec covers fade-in on input, 4 s auto-hide and thumbnail tracking. |
| DS-044 | Write TV motion budget rules | docs | P0 | 1 | S | DS-041 | D5 | Rules published: transform/opacity only on TV web, one large animating image at a time. |

### DS-E06 — Artwork-derived colour: every title gets a safe, matching palette

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DS-050 | Prototype palette extraction on 50 real titles | spike | P0 | 0 | S | — | A11 | Material Color Utilities run on 50 posters; results reviewed for muddy or garish cases. |
| DS-051 | Define dynamic token mapping and contrast guard rules | design | P0 | 1 | M | DS-050, DS-020 | A11 | Rules map 3–5 tones to four dynamic tokens and clamp text contrast to ≥ 4.5:1. |
| DS-052 | Hand palette spec to server team for ingest | docs | P0 | 1 | S | DS-051 | A11 | Server ticket created with the data shape and guard rules (cross-link SRV). |
| DS-053 | Implement dynamic tokens and guard in Solid | feature | P0 | 1 | S | DS-051, DS-012 | A11 | Details page tints from the item palette and falls back to brand accent when the guard fails. |
| DS-054 | Implement dynamic tokens and guard in SwiftUI | feature | P0 | 2 | S | DS-051, DS-013 | A11 | Same behaviour as DS-053 on iOS and tvOS. |
| DS-055 | Implement dynamic tokens and guard in Compose | feature | P0 | 2 | S | DS-051, DS-014 | A11 | Same behaviour as DS-053 on Android phone and TV. |
| DS-056 | Add curator palette override UI spec | design | P2 | 6 | S | DS-051 | J2 | Admin can pick or reset a title's palette; spec handed to web team. |

### DS-E07 — Figma library: real, variable-bound components designers build every screen from

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DS-060 | Create Foundations file with variables and modes | design | P0 | 1 | M | DS-015, DS-020 | A9 | Colour (dark/light/high-contrast) and Form factor (handheld/desktop/tv) collections live and bound to type styles. |
| DS-061 | Create Icons file as components | design | P0 | 1 | S | DS-031 | — | All icons and media glyphs are published components. |
| DS-062 | Build core components in Figma with all states | design | P0 | 1 | L | DS-060 | — | 22 core components with rest/hover/focus/pressed/selected/disabled variants, bound to variables. |
| DS-063 | Build media components in Figma with all states | design | P0 | 2 | L | DS-062 | J4, J5 | 18 media components including stream details panel, bound to variables. |
| DS-064 | Build TV variants file with overscan-safe frames | design | P0 | 2 | M | DS-063, DS-022 | D5 | TV variants exist for every component used on TV, with focus as a first-class variant. |
| DS-065 | Build admin patterns in Figma | design | P0 | 1 | M | DS-062 | J1, J12 | Data table, form section, health card, session timeline, log viewer and wizard stepper exist. |
| DS-066 | Build page templates from library instances only | design | P1 | 2 | M | DS-063, DS-064 | J4 | Home, details, player, search, settings and onboarding templates per form factor contain zero detached shapes. |
| DS-067 | Set up Code Connect for all three stacks | infra | P1 | 3 | M | DS-062, DS-080 | — | Each core and media component shows SwiftUI, Compose and Solid snippets in Figma Dev Mode. |
| DS-068 | Assemble licensed sample artwork set | design | P0 | 1 | S | — | — | A placeholder poster/backdrop set we have rights to is in the library for palette testing. |

### DS-E08 — Core components: the 22 generic building blocks in all three stacks

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DS-070 | Write component spec template (anatomy, states, a11y, tokens) | docs | P0 | 1 | S | DS-002 | — | Template used by every component spec. |
| DS-071 | Spec all 22 core components | design | P0 | 1 | L | DS-070, DS-062 | — | Each spec lists anatomy, states, behaviour, a11y and tokens; reviewed by one engineer per stack. |
| DS-072 | Set up Solid component package with Ark UI | infra | P0 | 1 | S | DS-012 | A10 | Package builds, tree-shakes and loads tokens; Ark UI pinned. |
| DS-073 | Build Solid: Button, Icon button, Toggle, Checkbox, Radio | feature | P0 | 1 | M | DS-071, DS-072 | — | Components meet DS definition of done in Solid. |
| DS-074 | Build Solid: Text field, Search field, Select/Menu | feature | P0 | 1 | M | DS-071, DS-072 | — | Components meet definition of done; keyboard and screen reader tested. |
| DS-075 | Build Solid: Dialog/Sheet, Tabs, Chip, Badge, Avatar | feature | P0 | 1 | M | DS-071, DS-072 | — | Components meet definition of done. |
| DS-076 | Build Solid: Progress, Skeleton, Toast, Tooltip, List item | feature | P0 | 1 | M | DS-071, DS-072 | — | Components meet definition of done. |
| DS-077 | Build Solid: Navigation, Top bar, Empty and Error states, Image | feature | P0 | 1 | M | DS-071, DS-072 | J4 | Components meet definition of done; Image shows blur-hash placeholder and focal-point crop. |
| DS-078 | Build Solid: Admin patterns (table, form, health card, timeline, logs, wizard) | feature | P0 | 1 | L | DS-065, DS-072 | J1, J12 | Admin patterns meet definition of done and power the setup wizard prototype. |
| DS-079 | Set up SwiftUI component package | infra | P0 | 2 | S | DS-013 | A10 | Swift package builds for iOS, tvOS, macOS and loads tokens via environment. |
| DS-080 | Build SwiftUI core components (styles over native controls) | feature | P0 | 2 | L | DS-071, DS-079 | — | All 22 core components exist in SwiftUI and meet definition of done on iOS and tvOS. |
| DS-081 | Set up Compose component module | infra | P0 | 2 | S | DS-014 | A10 | Module builds for phone and TV targets and loads tokens via CompositionLocal. |
| DS-082 | Build Compose core components (re-themed foundation) | feature | P0 | 2 | L | DS-071, DS-081 | — | All 22 core components exist in Compose and meet definition of done on phone and TV. |
| DS-083 | Build on-screen keyboard for TV web | feature | P0 | 2 | M | DS-073, DS-090 | J3, J14 | Keyboard works with Norigin on webOS and Tizen, supports layouts and a voice button slot. |
| DS-084 | Add macOS pointer and desktop density variants (SwiftUI) | feature | P1 | 4 | M | DS-080 | — | Hover states and desktop density work on macOS. |
| DS-085 | Add desktop density and pointer states (Solid/Tauri) | feature | P1 | 4 | M | DS-077 | — | Desktop mode passes definition of done on Windows and Linux. |

### DS-E09 — Media components: the 18 patterns that make it feel like a media product

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DS-100 | Spec all 18 media components | design | P0 | 1 | L | DS-070, DS-063 | J4, J5, J9 | Specs approved by product design and one engineer per stack. |
| DS-101 | Build Solid: Poster card, Shelf, Grid, Hero | feature | P0 | 1 | L | DS-100, DS-077 | J4 | Components meet definition of done; shelf virtualises 500 items smoothly in a browser. |
| DS-102 | Build Solid: Details page, Episode list | feature | P0 | 1 | M | DS-101 | J4 | Components meet definition of done with dynamic palette. |
| DS-103 | Build Solid: Player chrome, Scrubber with trickplay | feature | P0 | 1 | L | DS-100, DS-043 | J4, J5 | OSD auto-hides; scrubber shows thumbnails, chapters and buffered range. |
| DS-104 | Build Solid: Track pickers, Stream details panel | feature | P0 | 1 | M | DS-103 | J5, J9, D4 | Pickers label forced/SDH/commentary; panel shows direct play/transcode reason. |
| DS-105 | Build Solid: Up next, Skip intro/credits, Search results | feature | P0 | 1 | M | DS-103 | J4, J14 | Countdown can be cancelled; results grouped by type. |
| DS-106 | Build Solid: Onboarding + device code, Profile switcher, Settings patterns | feature | P0 | 1 | M | DS-100 | J1, J3 | Device-code screen shows code and QR; profile switcher supports PIN. |
| DS-107 | Build SwiftUI media components (tvOS + iOS) | feature | P0 | 2 | XL | DS-100, DS-080 | J4, J5, J9 | Split into per-component tickets before start; all 18 meet definition of done on tvOS and iOS. |
| DS-108 | Build Compose media components (TV + phone) | feature | P0 | 2 | XL | DS-100, DS-082 | J4, J5, J9 | Split into per-component tickets before start; all 18 meet definition of done on Android TV and phone, using tv-material where it fits. |
| DS-109 | Build mini-player, PiP controls, cast picker (SwiftUI, Compose) | feature | P0 | 3 | M | DS-107, DS-108 | J13 | Components meet definition of done on iOS and Android phones. |
| DS-110 | Build downloads UI patterns (SwiftUI, Compose) | feature | P0 | 3 | M | DS-107, DS-108 | J7, D15 | Download states (queued, downloading, paused, failed with reason, done) are clear in both stacks. |
| DS-111 | Build Now Playing (audio) and music mode patterns, all stacks | feature | P1 | 3 | L | DS-100 | J8, D16 | Now Playing with tinted background and queue exists in all three stacks. |
| DS-112 | Build 10-foot HTPC mode for desktop (Solid) | feature | P1 | 4 | M | DS-101, DS-090 | J4 | Desktop app runs the TV layout with keyboard and remote input. |

### DS-E10 — TV focus system: focus is always visible, predictable and never lost

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DS-090 | Write TV focus and selection spec v1 | design | P0 | 1 | M | DS-004, DS-041 | D5, J4 | Spec covers states, movement, row memory, Back rules, long press, announcements and timing. |
| DS-091 | Implement focus spec on tvOS (focus engine styling) | feature | P0 | 2 | M | DS-090, DS-080 | D5 | Scripted focus checklist passes on Apple TV 4K. |
| DS-092 | Implement focus spec in Compose for TV | feature | P0 | 2 | M | DS-090, DS-082 | D5 | Scripted focus checklist passes on Shield and Google TV Streamer. |
| DS-093 | Implement focus spec with Norigin in Solid | feature | P0 | 2 | M | DS-090, DS-101 | D5 | Scripted focus checklist passes on webOS and Tizen 2021 sets. |
| DS-094 | Build TV focus checklist test script | test | P0 | 2 | S | DS-090 | D5 | Checklist runnable by QA on any TV build in under 30 minutes. |
| DS-095 | Measure focus latency on reference TVs | test | P0 | 2 | S | DS-091, DS-092, DS-093 | D5 | Focus visual changes in under 100 ms on all reference devices, or a bug is filed. |

### DS-E11 — Documentation site: one place to learn and use the system

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DS-120 | Set up Astro Starlight docs site with live Solid components | infra | P0 | 1 | M | DS-072 | — | Site builds in CI and renders a live Button. |
| DS-121 | Generate token reference pages from token files | infra | P0 | 1 | S | DS-120, DS-016 | — | Token pages update on every token release. |
| DS-122 | Write foundation pages | docs | P0 | 1 | M | DS-120, DS-027 | — | Colour, type, spacing, motion, focus, imagery and accessibility pages published. |
| DS-123 | Write component pages with per-stack code | docs | P0 | 2 | L | DS-120, DS-071 | — | Each core and media component has a page with SwiftUI, Compose and Solid examples. |
| DS-124 | Add native screenshots and videos from snapshot tests | infra | P1 | 2 | M | DS-131, DS-132 | — | Native component pages show auto-generated images. |
| DS-125 | Build TV simulator page with safe-area overlay | feature | P1 | 2 | M | DS-093, DS-120 | D5 | Arrow-key navigation over real components at 1080p with a toggleable safe area. |
| DS-126 | Publish docs site publicly for 1.0 | docs | P1 | 5 | S | DS-123 | — | Public URL live with brand applied. |

### DS-E12 — Governance: a clear way to change, version and grow the system

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DS-140 | Write contribution process and proposal template | docs | P0 | 1 | S | DS-002 | — | Process published; first proposal goes through it. |
| DS-141 | Write component definition of done | docs | P0 | 1 | S | DS-002 | — | Eight-point checklist published and used in PR template. |
| DS-142 | Set versioning, changelog and deprecation policy | docs | P0 | 1 | S | DS-016 | — | Policy published; changelog generated per release. |
| DS-143 | Start weekly office hours and monthly pattern review | docs | P1 | 1 | S | — | — | Calendar set; notes kept in repo. |
| DS-144 | Run quarterly Figma ↔ code drift audit | test | P1 | 2 | S | DS-067 | — | Audit report lists drift items with tickets. |
| DS-145 | Define and report adoption metrics | docs | P2 | 3 | S | DS-140 | — | Dashboard or report shows DS coverage of screens and open a11y defects. |

### DS-E13 — Quality: automated and real-device checks that keep the system honest

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DS-130 | Add Playwright visual regression for Solid components | test | P0 | 1 | M | DS-073 | — | Every PR runs screenshots for each component in each mode. |
| DS-131 | Add SwiftUI snapshot tests | test | P0 | 2 | M | DS-080 | — | Snapshots run in CI for iOS and tvOS in each mode. |
| DS-132 | Add Compose screenshot tests | test | P0 | 2 | M | DS-082 | — | Snapshots run in CI for phone and TV in each mode. |
| DS-133 | Add token contrast tests for all modes | test | P0 | 1 | S | DS-020 | — | CI fails if any text/surface pair falls below its contrast rule. |
| DS-134 | Add nightly palette-guard test on 500 artworks | test | P0 | 1 | S | DS-053 | A11 | Nightly run reports any palette below 4.5:1 after the guard. |
| DS-135 | Add axe-core checks and manual a11y script for web | test | P0 | 1 | S | DS-073 | — | CI runs axe on every component story; manual script published. |
| DS-136 | Run native screen reader pass per release (VoiceOver, TalkBack, TV readers) | test | P0 | 2 | M | DS-080, DS-082 | — | Checklist completed each release with defects filed. |
| DS-137 | Run real-TV legibility check at each phase gate | test | P0 | 2 | S | DS-064 | D5 | Checklist completed on reference TVs at 3 m before each phase exit. |
| DS-138 | Profile TV web rail scrolling on 2021 webOS and Tizen | test | P0 | 2 | M | DS-093 | D5 | Rail scroll holds 50+ fps on reference sets, or optimisation tickets are filed. |
| DS-139 | Add CI asset licence scan | test | P1 | 1 | S | DS-035 | — | CI fails if a banned font, icon set or logo appears in a build. |

### DS-E14 — Should-have and later: extend the system after v1

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DS-150 | Extend patterns for standalone music app | design | P1 | 6 | L | DS-111 | J8, D16 | Music app templates built from library components only. |
| DS-151 | Design watch-together components | design | P2 | 6 | M | DS-100 | J11 | Join, presence and shared-control components specced and built in Solid. |
| DS-152 | Design metadata power-editing patterns | design | P2 | 6 | M | DS-078 | J2, D14 | Bulk edit, field lock and fix-match patterns specced. |
| DS-153 | Add Roku SceneGraph token output | infra | P3 | 7 | M | DS-016 | — | Tokens build to a SceneGraph theme file. |
| DS-154 | Evaluate Lightning renderer for very low-end TVs | spike | P3 | 7 | M | DS-138 | — | Spike reports frame rate and a11y trade-offs on a low-end set. |
| DS-155 | Add right-to-left layout support across stacks | feature | P1 | 5 | M | DS-080, DS-082, DS-077 | — | Core and media components mirror correctly in an RTL locale on all three stacks. |

### DS-E15 — Planning set v2 (2026-10-29): experience designs and checks
Goal: design every golden-path step and surface variance, and check them each release.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DS-156 | Wireframes for GP-1 … GP-10 on TV in all states | design | P0 | 1 | L | DS-022 | J3, J4, J9, experience/01-golden-path-tv.md | Every step has loading, cached, empty, error, offline and child states, reviewed on a real TV at 3 m. |
| DS-157 | Subtitle style panel with live preview, one step from the player | design | P0 | 1 | M | DS-104 | J9, P10, experience/01-golden-path-tv.md | Style changes preview on the paused frame and persist per profile. |
| DS-158 | Up next, "Still watching?" and end-of-series cards | design | P1 | 1 | S | DS-105 | J4, experience/01-golden-path-tv.md | Countdown, cancel and end states designed with reduced-motion variants. |
| DS-159 | Design: TV server-state screens (§S12) | design | P0 | 2 | M | TVW-010, AND-023, APL-022 | S12, experience/05-roles-and-server-journeys.md | All states approved with one action each and no error codes. |
| DS-160 | Pointer-mode spec for LG Magic Remote (hover = focus, hand-back to arrows) | design | P1 | 2 | S | DS-090 | D5, experience/03-surface-variances.md | Spec covers hover, wheel, drag-to-scrub and the hand-back rule; reviewed on a 2021 LG set. |
| DS-161 | Design: phone remote screen with keyboard relay | design | P1 | 2 | M | DS-109 | X1, J14, experience/04-journeys-by-surface.md | Remote screen approved incl. different-network and TV-suspended states. |
| DS-162 | Design: "Play on" list and mechanism labels | design | P1 | 2 | S | DS-109 | X4, experience/04-journeys-by-surface.md | One list design for iOS, Android, web; labels approved. |
| DS-163 | Turn the per-screen checklist into a design-review template | docs | P1 | 1 | S | DS-156 | D5, P10, experience/00-experience-plan.md | Every design review attaches the completed checklist for each surface class. |
| DS-164 | Parity audit of the variance matrix per release | test | P1 | 2 | S | DS-156 | D5, D6, experience/03-surface-variances.md | Every A/R/N/A cell is checked on device; undocumented differences are filed as bugs. |

### DS-E16 — Spike findings (2026-11-04): tokens and palette

Goal: carry the DS-011 and DS-050 findings into the design system.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| DS-165 | Choose the token resolver: Style Dictionary or Terrazzo | decision | P0 | 0 | S | DS-011 | spikes/design-tokens/RESULT.md | Choice recorded; both need our pre-build and generators; unblocks DS-012. Provisional 2026-11-09 (Claude's first stab, Sean to refine): Terrazzo's parser with our own generators, because it rejected more broken token files than Style Dictionary; plans/07 §4.1 needs updating to match. |
| DS-166 | Own Swift and Kotlin token generators | infra | P0 | 1 | M | DS-165 | spikes/design-tokens/RESULT.md | Generators have unit tests for px, rem and time; DS-013 and DS-014 sizes re-estimated. |
| DS-167 | Palette rules: chroma floor and cap, tone and fallback hue | feature | P1 | 1 | S | DS-050 | spikes/palette/RESULT.md | Rules tested on a larger real set; the salmon problem is gone or accepted; feeds DS-051. |
| DS-168 | Decide focus ring width in high contrast on TV | design | P1 | 1 | S | DS-004 | tokens/docs/resolver-decision.md | Width set from a real TV test; the 8 px placeholder is gone. |
| DS-169 | Decide how springs are stored in tokens | decision | P1 | 1 | S | DS-165 | plans/07-design-system.md | Springs have a recorded home, as DTCG has no spring type. |
| DS-170 | Express tabular figures for the timecode role | feature | P1 | 1 | S | DS-012 | tokens/ | Timecode text uses tabular figures on every output. |
| DS-171 | Ship font resources in `ds-tokens` | infra | P1 | 1 | S | DS-006, DS-014 | tokens/ | Named fonts load on Android; the generator's loud failure no longer fires. |
