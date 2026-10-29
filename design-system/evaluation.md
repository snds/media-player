# Design system evaluation — consumer media player family

*Date: 2026-10-28 · Scope: desktop (Windows/macOS/Linux), web, iOS, Android, TV (tvOS, Android TV, webOS, Tizen, maybe Roku) · Status: recommendation, not yet decided*

---

## 1. The answer first

**No off-the-shelf design system fits.** None of the candidates is consumer-first, cinematic, motion-rich, TV-ready *and* cross-platform at the same time.

**Recommendation: build our own design system as a hybrid.**
- Write our own **design tokens** (named design values such as `color.surface.scrim` or `motion.focus.duration`) once, in the W3C standard file format.
- Generate per-platform code from those tokens with **Terrazzo** or **Style Dictionary** (build tools that turn one token file into CSS, Swift, Kotlin, Dart and so on).
- Borrow **behaviour** (keyboard handling, focus, screen-reader support) from proven open-source "headless" libraries. Headless means the library gives behaviour but no visual look.
- Own the **visual layer** ourselves: the look, the motion, the media components.
- Add a dedicated **spatial navigation** layer for TV (moving focus with arrow keys or a remote's D-pad).

**Best building blocks by stack** (details in section 5):

| If the tech stack ends up as… | Use for behaviour | Use for TV focus | Visual layer |
|---|---|---|---|
| React web + Tauri desktop (+ web-based TV) | React Aria Components or Base UI | Norigin Spatial Navigation | Our own |
| React Native (+ react-native-tvos) | RN core + Expo UI where native feel is wanted | RN TV focus engine + Norigin RN package or react-tv-space-navigation | Our own (Tamagui or NativeWind as styling engine) |
| Flutter | Flutter widgets (Material as a base, heavily re-themed) | Flutter focus system + `dpad` package | Our own |
| Kotlin / Compose Multiplatform | Compose foundation | Compose for TV (Android TV only; tvOS is not official) | Our own |
| Native SwiftUI + Jetpack Compose | Platform controls | tvOS focus engine; Compose for TV | Our own, following Apple HIG and Material guidance |
| Lightning.js / Solid for low-power TVs | Lightning Blits or Solid Lightning | Built-in focus manager | Our own theme on top of `solid-ui` or Blits |

**Licence check: every recommended piece allows commercial use.** All are MIT, Apache-2.0, BSD or ISC for code, and SIL Open Font Licence (OFL) for fonts. Three things must stay out of the shipped product: **SF Symbols and SF Pro outside Apple platforms**, **Segoe UI**, and **any Kodi skin assets** (GPL). Section 7 has the full licence table.

**Effort for version 1: about 175–235 person-weeks (roughly 9–11 months with 5–7 people)** for one main stack plus web TV. Each additional rendering stack adds about 40–60 person-weeks. Section 10 breaks this down.

---

## 2. What "consumer" means here

The current stack (React + shadcn/ui + Radix) is built for productivity apps. That shows in dense forms, small type, neutral grey surfaces and subtle motion.

A consumer media player needs different things:

1. **Content is the interface.** Artwork, backdrops and video carry the look. The interface chrome steps back.
2. **Dark-first.** Most viewing happens in dim rooms. Light mode is secondary or absent on TV.
3. **Colour from artwork.** Surfaces and accents can tint themselves from the poster or album art (like Apple Music and Spotify do).
4. **Motion is part of the brand.** Focus growth, shared-element transitions (a poster that flies into its details page) and smooth scrubbing matter more than in a form-heavy app.
5. **10-foot UI.** On TV, people sit about 3 metres away and use a remote. Everything must be reachable by up / down / left / right / select / back. Focus must always be visible and obvious.
6. **Distinctive brand.** It should not look like "a Google app" or "an Apple app" or "a shadcn site."

---

## 3. How we scored

Each candidate gets 1–5 on eight criteria. 5 is best.

| Criterion | What it means | Weight |
|---|---|---|
| **Licence** | Can we ship it commercially without fees or odd terms? | Pass / fail gate (not weighted) |
| **Consumer feel** | Does it look and feel cinematic and media-forward out of the box? | 15% |
| **Theming depth** | Tokens, dark-first, runtime colour from artwork | 10% |
| **Motion** | Built-in motion system, springs, shared-element transitions | 15% |
| **Accessibility** | Screen readers, keyboard, contrast, reduced motion | 10% |
| **TV / spatial focus** | D-pad focus, 10-foot sizing, TV platforms | 20% |
| **Cross-platform reach** | How many of our targets it covers | 15% |
| **Momentum** | Maturity, release activity, community | 5% |
| **Brandability** | How easily we can make it look like *us* | 10% |

TV support and cross-platform reach weigh most. They are the hardest things to add later.

---

## 4. Scored comparison

### 4.1 Full design systems and styled kits

| # | Candidate | Licence | Consumer | Theming | Motion | A11y | TV | Reach | Momentum | Brand | **Weighted** |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | Material 3 Expressive + Compose for TV | Pass (Apache-2.0) | 4 | 5 | 5 | 4 | 4 | 3 | 4 | 2 | **3.90** |
| 2 | Flutter Material / Cupertino | Pass (BSD-3) | 3 | 5 | 4 | 4 | 3 | 5 | 4 | 3 | **3.80** |
| 3 | Lightning (Blits / Solid + solid-ui) | Pass (Apache-2.0) | 4 | 3 | 5 | 2 | 5 | 2 | 4 | 4 | **3.75** |
| 4 | Apple HIG / tvOS (SwiftUI) | Pass with limits (Apple-only assets) | 5 | 3 | 4 | 5 | 5 | 1 | 5 | 2 | **3.75** |
| 5 | Tamagui | Pass (MIT) | 3 | 5 | 4 | 3 | 2 | 4 | 3 | 4 | **3.40** |
| 6 | HeroUI v3 (+ HeroUI Native) | Pass (MIT; "Pro" tier is paid) | 4 | 4 | 4 | 4 | 1 | 4 | 4 | 3 | **3.30** |
| 7 | Expo UI | Pass (MIT) | 3 | 3 | 4 | 5 | 2 | 3 | 4 | 2 | **3.10** |
| 8 | NativeWind + gluestack-ui | Pass (MIT) | 2 | 4 | 3 | 3 | 2 | 4 | 4 | 4 | **3.05** |
| 9 | Chakra v3 / Ark UI / Park UI | Pass (MIT) | 3 | 5 | 3 | 4 | 1 | 2 | 3 | 4 | **2.85** |
| 10 | React Native Paper | Pass (MIT) | 2 | 4 | 3 | 4 | 2 | 3 | 3 | 2 | **2.75** |
| 11 | forui / shadcn_flutter | Pass (MIT / BSD-3) | 2 | 4 | 3 | 3 | 1 | 4 | 3 | 3 | **2.70** |
| 12 | Fluent 2 | Pass for code; Segoe font not shippable | 2 | 4 | 3 | 5 | 1 | 3 | 3 | 2 | **2.65** |
| 13 | React Spectrum S2 | Pass for code (Apache-2.0); Adobe Clean font not ours | 2 | 3 | 3 | 5 | 2 | 2 | 5 | 1 | **2.60** |
| 14 | Mantine | Pass (MIT) | 2 | 4 | 2 | 4 | 1 | 2 | 4 | 2 | **2.30** |
| 15 | Radix Themes | Pass (MIT) | 2 | 3 | 2 | 4 | 1 | 2 | 2 | 2 | **2.10** |

**How to read this.** The top scores belong to *platform* systems (Material, Flutter, Apple, Lightning). Each is strong on its home turf and weak elsewhere. None scores above 4 on both TV and reach. None scores above 3 on brandability except Lightning and the headless-leaning kits.

### 4.2 Headless behaviour layers and infrastructure (scored differently)

These are not design systems. They supply behaviour or plumbing under *our* visual layer. So "consumer feel" does not apply.

| Candidate | What it is | Licence | A11y | TV / focus | Reach | Momentum | Brand freedom | Verdict |
|---|---|---|---|---|---|---|---|---|
| **React Aria Components** (Adobe) | Unstyled, accessible React components and hooks | Apache-2.0 | 5 | 2 (excellent focus scopes, no D-pad spatial nav) | Web, Tauri | 5 | 5 | **Top pick for React web behaviour** |
| **Base UI** (MUI; v1 stable since late 2025, now v1.6+) | Unstyled React components, from the Radix / MUI / Floating UI teams | MIT | 5 | 1 | Web, Tauri | 5 | 5 | **Strong alternative; natural shadcn/Radix successor** |
| **Radix Primitives** | What the team uses today | MIT | 4 | 1 | Web | 2 (slower since WorkOS) | 5 | Keep only for migration |
| **Ark UI** (Zag.js state machines) | Unstyled; React, Vue, Solid, Svelte | MIT | 4 | 1 | Web, multi-framework | 3 | 5 | Good if Solid is chosen for web |
| **Panda CSS** | Build-time CSS-in-JS with tokens and "recipes" | MIT | — | — | Web | 3 | 5 | Fine styling engine; not a DS |
| **Norigin Spatial Navigation** | D-pad focus engine; web TVs + React Native TV | MIT | — | 5 | Tizen, webOS, VIDAA, Vizio, Titan, Android TV, Apple TV (RN) | 4 (nominated Streaming Innovation of the Year 2026) | — | **Top pick for TV focus in JS stacks** |
| **react-tv-space-navigation** (BAM) | D-pad focus for React Native TV and web | MIT | — | 4 | RN TV, web | 3 | — | Alternative to Norigin for RN |
| **Compose for TV** (`tv-foundation` 1.0, `tv-material` 1.1 stable May 2026) | Google's TV focus + TV components | Apache-2.0 | 4 | 5 | Android TV only | 4 | 3 | **Use for native Android TV** |
| **Material Color Utilities** | Extracts and scores colours from an image; builds tonal palettes | Apache-2.0 | — | — | C++, Dart, Java, Kotlin, Swift, TypeScript | 4 | 5 | **Use for artwork-derived colour, any stack** |
| **Terrazzo / Style Dictionary** | Token build tools | MIT / Apache-2.0 | — | — | All outputs | 4 | 5 | **Use one of these** |

### 4.3 Reference-only systems (cannot be adopted, worth studying)

| System | What is public | Licence status | What to learn from it |
|---|---|---|---|
| **Netflix** | No public design system. Public talks, tech blog, and the shipped apps. | Not available | Hero/billboard pattern, row-based browse, preview-on-focus, aggressive artwork personalisation, focus that scales the card and reveals metadata. |
| **Spotify Encore** | Blog posts (2019 talk; "Can I get an Encore?" 2022). Not open source. | Not available | "Family of systems" model: shared foundation tokens, then per-platform layers run by distributed teams. A colour algorithm that generates semantic token layers from a few inputs. Spotify Mix font is proprietary. |
| **Samsung One UI** | Public design guidelines and a Figma kit. | Guidelines free to read; the kit and SamsungOne font are Samsung's. Do not ship them. | Content-in-the-lower-half reachability on phones; big, friendly headers; Tizen TV patterns. |
| **Apple TV app / tvOS 26** | HIG text and WWDC sessions. | Guidelines free to follow; SF Pro and SF Symbols are Apple-only. | Focus with lift, shadow and parallax; "Clear" Liquid Glass over video; content stays the focal point during playback. |
| **Kodi skins (Estuary, Arctic Zephyr, Aeon)** | Full source. | GPL-2.0 (Estuary); others vary. Copying assets or XML would force copyleft. **Reference only.** | Proven 10-foot layouts for large local libraries: info panels, widgets, wall/poster/list views, OSD (on-screen display) layouts. |

---

## 5. Candidate notes (one paragraph each)

**Material 3 Expressive + Compose for TV.** The most complete *system* on the list. Strong motion (spring-based "motion physics"), shape morphing, a mature dynamic-colour model, and the only first-party TV component set outside Apple (`tv-material` 1.1, stable May 2026). Google TV itself is moving to Expressive. Weaknesses: it reads as "Google" unless heavily re-skinned, the web implementation (Material Web) has been in maintenance mode since 2024, and there is no TV story outside Android. **Take its colour science and motion tokens as a model. Do not take its look.**

**Apple HIG / tvOS.** The gold standard for 10-foot focus behaviour (the focus engine, parallax, lift). tvOS 26 added Liquid Glass with a "Clear" variant meant for video. It is a guideline, not portable code. SF Pro and SF Symbols are licensed for Apple-platform software only. **Follow it on Apple platforms; borrow its focus model everywhere.**

**Fluent 2.** Excellent accessibility and a mature token system. It is productivity-first by design. Segoe UI is not redistributable. No TV support. **Not a fit.**

**Tamagui (v2, MIT).** The best styling engine for one codebase across web and React Native, with an optimising compiler and strong theme/token support. No official TV support. Paid "Takeout" starter is optional and not needed. **Good styling engine for a React Native + web stack; not a visual system for us.**

**NativeWind + gluestack-ui (v5 stable June 2026, MIT).** Tailwind classes on React Native, with copy-paste components. Productive, but looks generic and has no TV focus story. **Acceptable styling layer; not a design language.**

**React Native Paper (MIT).** Material 3 for React Native. Solid accessibility. Looks like Material. **Not distinctive enough.**

**Expo UI (stable SDK 56, May 2026, MIT).** Lets React Native render real SwiftUI and Jetpack Compose controls, including Liquid Glass effects. Great for system-native sheets, menus and pickers. TV support is not documented. **Use for "native-feeling" settings and pickers inside a React Native app.**

**Chakra v3 / Ark UI / Park UI / Panda CSS (MIT).** A well-designed web stack: Ark UI behaviour on Zag.js state machines, Panda CSS for tokens, Park UI as the styled layer. Web only. **Ark UI is a good choice if we pick Solid for web.**

**Mantine (v9, MIT).** Broad, polished, admin-oriented. **Not consumer-flavoured.**

**HeroUI v3 (MIT; stable March 2026).** The most consumer-looking of the React web kits. Built on React Aria and Tailwind v4, with a separate React Native library (HeroUI Native, 37 components). Its "Pro" components and templates are paid. No TV support. **Useful as a visual reference; we would still re-skin everything.**

**Radix Themes (MIT).** Clean but enterprise-leaning. Radix activity has slowed under WorkOS. **Do not adopt; plan migration of primitives to Base UI or React Aria.**

**React Aria / React Spectrum S2 (Apache-2.0).** React Aria is the best accessibility and focus-management behaviour layer on the web: focus scopes, focus restoration, roving focus in grids and lists, `useFocusRing`, internationalisation. It does not do directional (D-pad) spatial navigation, so pair it with Norigin on TV. Spectrum S2 is Adobe's visual layer and its font (Adobe Clean) is not ours to ship. **Use React Aria; skip Spectrum.**

**Base UI (MIT; v1 stable, now v1.6+).** Unstyled, well-maintained, from the people behind Radix and MUI. The shadcn ecosystem now supports it as an alternative to Radix. **Easiest migration path from today's stack.**

**Flutter Material / Cupertino (BSD-3).** One codebase reaches iOS, Android, web, desktop, and (via Samsung's flutter-tizen) Tizen. `ColorScheme.fromImageProvider` builds a theme from artwork natively. Android TV works with Flutter's focus system plus a package like `dpad` (MIT). tvOS and webOS are not officially supported. **If the stack is Flutter, re-theme Material deeply and build our own media widgets.**

**forui / shadcn_flutter.** shadcn-style kits for Flutter. Same enterprise flavour we are trying to leave. **Not a fit.**

**Lightning (Blits, Solid Lightning + solid-ui; Apache-2.0).** A WebGL/canvas renderer built for low-power smart TVs and set-top boxes (RDK, Comcast, Sky). Smooth 60 fps motion on weak hardware, built-in focus management. Accessibility depends on a text-to-speech "announcer," not the DOM, so screen-reader support is weaker. TV only. **Best choice for webOS/Tizen/set-top boxes if web DOM performance is not enough.**

**Roku.** Roku apps use BrightScript and SceneGraph. No design system from any other stack runs there. **Only our tokens (exported to SceneGraph XML/JSON) and our Figma specs carry over.**

---

## 6. Which design approach fits which stack

| Stack scenario | Best behaviour layer | TV focus | Styling engine | Artwork colour | Fit of "own DS" hybrid |
|---|---|---|---|---|---|
| **A. React web + Tauri desktop; web build for Tizen/webOS** | React Aria Components (or Base UI) | Norigin Spatial Navigation | CSS variables from tokens (Panda CSS, vanilla-extract or plain CSS) + Motion (formerly Framer Motion) | Material Color Utilities (TypeScript) | Excellent |
| **B. React Native + react-native-tvos + react-native-web** | RN core; Expo UI for native pickers and sheets | RN TV focus engine + Norigin RN package or react-tv-space-navigation | Tamagui *or* NativeWind (Uniwind) driven by our tokens; Reanimated for motion | MCU (TypeScript) or native module | Very good |
| **C. Flutter** | Flutter widgets (Material base, fully re-themed) | Flutter `FocusTraversalGroup` + `dpad` | `ThemeExtension`s generated from tokens | `ColorScheme.fromImageProvider` / MCU Dart | Very good (except tvOS, webOS) |
| **D. Compose Multiplatform** | Compose foundation | Compose for TV on Android TV; tvOS only via community forks | Generated Kotlin token objects | MCU Kotlin | Good on Android; weak on Apple TV |
| **E. Native SwiftUI + Jetpack Compose (+ web separately)** | Platform controls | tvOS focus engine; Compose for TV | Generated Swift + Kotlin tokens | MCU Swift / Kotlin, or platform APIs | Good; highest build cost |
| **F. Lightning / Solid for TV (alongside A or B)** | Blits or Solid Lightning | Built-in focus manager | Generated JS token theme for `solid-ui` / Blits | MCU TypeScript | Good for TV only |
| **Roku (any scenario)** | SceneGraph | SceneGraph focus | Tokens exported to SceneGraph | Server-side palette extraction | Tokens and specs only |

**Key point:** artwork colour extraction should run **server-side** once per title (with MCU), and ship as palette metadata with the catalogue. That keeps colour identical on every platform, including Roku, and avoids decoding images on weak TVs.

---

## 7. Licence summary (commercial use)

**Code**

| Item | Licence | Commercial use | Link |
|---|---|---|---|
| Material Components / Compose (incl. TV) | Apache-2.0 | Yes | [androidx LICENSE](https://github.com/androidx/androidx/blob/androidx-main/LICENSE.txt) · [MDC-Android LICENSE](https://github.com/material-components/material-components-android/blob/master/LICENSE) |
| Material Color Utilities | Apache-2.0 | Yes | [LICENSE](https://github.com/material-foundation/material-color-utilities/blob/main/LICENSE) |
| Flutter | BSD-3-Clause | Yes | [LICENSE](https://github.com/flutter/flutter/blob/master/LICENSE) |
| forui | MIT | Yes | [repo](https://github.com/forus-labs/forui) |
| shadcn_flutter | BSD-3-Clause | Yes | [repo](https://github.com/sunarya-thito/shadcn_flutter) |
| Fluent UI React | MIT (code); fonts/icons under Microsoft assets terms | Code yes; **Segoe UI no** | [LICENSE](https://github.com/microsoft/fluentui/blob/master/LICENSE) |
| Tamagui | MIT (Takeout starter is paid, optional) | Yes | [LICENSE](https://github.com/tamagui/tamagui/blob/main/LICENSE) |
| NativeWind | MIT | Yes | [LICENSE](https://github.com/nativewind/nativewind/blob/main/LICENSE) |
| gluestack-ui | MIT | Yes | [README licence note](https://github.com/gluestack/gluestack-ui) |
| React Native Paper | MIT | Yes | [LICENSE](https://github.com/callstack/react-native-paper/blob/main/LICENSE.md) |
| Expo / Expo UI | MIT | Yes | [LICENSE](https://github.com/expo/expo/blob/main/LICENSE) |
| react-native-tvos | MIT | Yes | [repo](https://github.com/react-native-tvos/react-native-tvos) |
| Ark UI / Park UI / Chakra / Panda CSS | MIT | Yes | [Ark](https://github.com/chakra-ui/ark/blob/main/LICENSE) · [Panda](https://github.com/chakra-ui/panda/blob/main/LICENSE.md) · [Chakra](https://github.com/chakra-ui/chakra-ui/blob/main/LICENSE) |
| Mantine | MIT | Yes | [LICENSE](https://github.com/mantinedev/mantine/blob/master/LICENSE) |
| HeroUI | MIT (Pro tier is **paid**) | Yes (free tier) | [LICENSE](https://github.com/heroui-inc/heroui/blob/main/LICENSE) |
| Radix Primitives / Themes | MIT | Yes | [Themes LICENSE](https://github.com/radix-ui/themes/blob/main/LICENSE) |
| React Aria / React Spectrum | Apache-2.0 | Yes (Adobe Clean font excluded) | [LICENSE](https://github.com/adobe/react-spectrum/blob/main/LICENSE) |
| Base UI | MIT | Yes | [LICENSE](https://github.com/mui/base-ui/blob/master/LICENSE) |
| LightningJS Blits / Renderer | Apache-2.0 | Yes | [Blits](https://github.com/lightning-js/blits) · [Renderer](https://github.com/lightning-js/renderer) |
| Solid Lightning / solid-ui | Apache-2.0 (verify per package) | Yes | [lightning-tv/solid](https://github.com/lightning-tv/solid) · [rdkcentral/solid-ui](https://github.com/rdkcentral/solid-ui) |
| Norigin Spatial Navigation | MIT | Yes | [repo + LICENSE](https://github.com/NoriginMedia/Norigin-Spatial-Navigation) |
| react-tv-space-navigation | MIT | Yes | [repo](https://github.com/bamlab/react-tv-space-navigation) |
| Style Dictionary | Apache-2.0 | Yes | [LICENSE](https://github.com/amzn/style-dictionary/blob/main/LICENSE) |
| Terrazzo | MIT | Yes | [repo](https://github.com/terrazzoapp/terrazzo) |
| Kodi skins (Estuary) | **GPL-2.0** | **Reference only** — copying assets/XML would impose copyleft | [skin.estuary](https://github.com/xbmc/xbmc/tree/master/addons/skin.estuary) |

**Icons**

| Set | Licence | Commercial use | Notes | Link |
|---|---|---|---|---|
| **Phosphor** | MIT | Yes | 6 weights incl. fill and duotone. Good for a warm consumer feel. | [LICENSE](https://github.com/phosphor-icons/homepage/blob/master/LICENSE) |
| **Lucide** | ISC | Yes | What shadcn uses. Clean, but reads "tool-like." | [LICENSE](https://github.com/lucide-icons/lucide/blob/main/LICENSE) |
| **Material Symbols** | Apache-2.0 | Yes | Variable font (fill, weight, grade, optical size). Strong media set. Reads "Google." | [LICENSE](https://github.com/google/material-design-icons/blob/master/LICENSE) |
| **Fluent System Icons** | MIT | Yes | Large set, filled/regular. | [LICENSE](https://github.com/microsoft/fluentui-system-icons/blob/main/LICENSE) |
| **Tabler** | MIT | Yes | Big, consistent outline set. | [LICENSE](https://github.com/tabler/tabler-icons/blob/main/LICENSE) |
| **SF Symbols** | Apple licence | **Apple platforms only.** Not for Android, Windows, Linux, web or non-Apple TVs. Not in logos or app icons. Some symbols are further restricted. | Use via system APIs on iOS/macOS/tvOS only. | [SF Symbols](https://developer.apple.com/sf-symbols/) · [Apple fonts](https://developer.apple.com/fonts/) |
| Remix Icon | Changed from Apache-2.0 to its own "Remix Icon License" in 2024 | Product use allowed; read the terms before adopting | Verify current terms | [repo](https://github.com/Remix-Design/RemixIcon) |

**Recommendation:** start our own icon set **based on Phosphor (MIT)** for the 80% of generic icons, and **draw custom media icons** (play/pause morph, skip ±10, audio/subtitle tracks, AirPlay/Cast, HDR/Dolby badges). Ship as SVG plus a variable icon font. On Apple platforms, SF Symbols may be used *inside native system controls* only.

**Type families**

| Family | Licence | Commercial use | Fit | Link |
|---|---|---|---|---|
| **Inter** (v4, variable, optical size) | SIL OFL 1.1 | Yes | Very legible at TV distance; very common (less distinctive). | [LICENSE](https://github.com/rsms/inter/blob/master/LICENSE.txt) |
| **Geist** (Vercel) | SIL OFL 1.1, no reserved name | Yes | Crisp, technical; reads "developer brand." | [LICENSE](https://github.com/vercel/geist-font/blob/main/LICENSE.TXT) |
| **Roboto Flex** | SIL OFL 1.1 | Yes | Many axes (width, grade) useful for TV. Reads "Android." | [repo](https://github.com/googlefonts/roboto-flex) |
| **Atkinson Hyperlegible Next** | SIL OFL 1.1 | Yes | Designed for low-vision legibility; good for subtitles/captions and TV body text. | [Braille Institute](https://www.brailleinstitute.org/freefont/) |
| **Manrope / Plus Jakarta Sans / Instrument Sans / Mona Sans** | SIL OFL 1.1 | Yes | Warmer, more consumer candidates for display + UI. | Google Fonts / GitHub repos |
| **Fraunces / Instrument Serif** | SIL OFL 1.1 | Yes | Editorial display face for titles and hero moments. | Google Fonts |
| Satoshi / General Sans (Fontshare) | ITF Free Font Licence | Commercial use allowed; not open source; redistribution limits | Read terms first | [Fontshare licence](https://www.fontshare.com/licenses) |
| SF Pro, Segoe UI, Netflix Sans, Spotify Mix, SamsungOne | Proprietary | **No** (outside their owners' platforms) | — | — |

**Recommendation:** pick one OFL **variable** family for UI (Inter or a warmer alternative) plus an optional OFL display face for titles. Keep Atkinson Hyperlegible Next as a selectable caption/subtitle font. Self-host all fonts on every platform. Run a short type study on a real TV at 3 m before committing.

---

## 8. Scope of our own design system

### 8.1 Architecture

```
          ┌──────────────────────────────────────────────┐
          │  Figma variables  ⇄  tokens/*.tokens.json     │  ← one source of truth
          │  (W3C DTCG 2025.10 format, in git)            │
          └───────────────┬──────────────────────────────┘
                          │  Terrazzo or Style Dictionary
   ┌─────────┬────────────┼───────────┬────────────┬───────────┬──────────┐
   CSS vars  TS objects   Swift       Kotlin       Dart        SceneGraph
   (web,     (RN, Solid,  (SwiftUI)   (Compose)    (Flutter)   (Roku)
   Tauri)    Lightning)
      │          │           │            │            │
   Headless behaviour per stack (React Aria / Base UI · RN core + Expo UI · Flutter · Compose · Lightning)
      │          │           │            │            │
   Spatial-navigation layer on TV (Norigin · RN TV focus · Compose for TV · tvOS focus engine · Lightning focus)
      │
   Our visual + motion layer (components, media patterns)  ← the part that makes it ours
```

**Layers, in plain words:**

1. **Tokens.** One set of named values in the W3C **DTCG** (Design Tokens Community Group) format. The format reached its first stable version, 2025.10, on 2025-10-28. Three tiers:
   - *Reference tokens:* raw values (`color.palette.ember.500`).
   - *System tokens:* meaning (`color.surface.raised`, `motion.focus.enter`).
   - *Component tokens:* specific uses (`posterCard.focus.scale`).
   Themes are token sets: `dark` (default), `light` (handheld only), `high-contrast`, and **form-factor modes** (`handheld`, `desktop`, `tv`). The DTCG Resolver module handles these combinations.
2. **Build.** Terrazzo (MIT, DTCG-native) or Style Dictionary (Apache-2.0) generates platform files in CI. Generated files are never hand-edited.
3. **Behaviour.** Per-stack headless layer for accessibility and interaction (see section 6). We do not rewrite what React Aria or the platform already does well.
4. **Focus / spatial navigation.** One shared *focus contract* (what "focused," "selected," "active," "disabled" look like, and how focus moves between rows) implemented per stack.
5. **Visual + motion layer.** Our components. This is the brand.
6. **Runtime palette.** Per-title palettes (from server-side extraction) feed a small set of *dynamic* tokens (`color.dynamic.accent`, `color.dynamic.scrim`) with contrast guards.

### 8.2 Foundations

| Foundation | What we define | Consumer / TV specifics |
|---|---|---|
| **Colour** | Neutral ramp (warm-dark, not pure black), brand accent, semantic roles, state layers, scrims/gradients over imagery. | **Artwork-derived palettes:** extract with Material Color Utilities (quantise → score → tonal palette) at ingest. Store 3–5 tones per title. Clamp to keep text contrast ≥ 4.5:1 (WCAG AA) and avoid muddy or neon results. Fall back to brand accent. Respect HDR-adjacent limits: avoid pure white large areas on TV (eye strain, OLED burn-in). |
| **Typography** | Variable UI family + optional display face; named roles (display, title, headline, body, label, caption, numeric/timecode). | **Two scales:** handheld/desktop and 10-foot. TV body ~28–32 px at 1080p (layout pixels), titles 48–72 px, nothing below ~24 px. Tabular numbers for timecodes. Subtitle styling tokens (size, background, edge) per accessibility settings on each platform. |
| **Spacing & layout** | 4-pt base grid; layout grids per form factor. | TV: design at 1920×1080, 5% **overscan-safe area** (title-safe margins), 2–3 visible rows. Handheld: thumb reach. Desktop: resizable window, mini-player. |
| **Shape & elevation** | Corner radii scale; elevation as **light, scale and shadow**, not just shadow. | On dark surfaces, elevation reads through lighter tone + glow, not drop shadow. |
| **Motion** | Duration and easing tokens; spring presets (stiffness/damping); choreography rules; reduced-motion variants. | Focus "grow + lift" (~1.05–1.1 scale, 150–200 ms), shared-element poster→details, hero crossfades, OSD fade with auto-hide timer, scrubber thumbnail tracking. Every motion has a `reduced` alternative. Budget motion for low-power TVs (transform/opacity only). |
| **Iconography** | Grid, stroke, fill rules; media glyph set; animated icons (play↔pause morph). | Thicker strokes and filled variants on TV for legibility. |
| **Focus & selection states** | A shared state model: rest, hover (pointer), focus (keyboard/remote), pressed, selected, disabled, playing. | **Focus must be unmistakable at 3 m:** scale + outline/glow + elevation, never colour alone. Selected ≠ focused (both can be true; they need distinct looks). |
| **Imagery** | Aspect ratios (2:3 poster, 16:9 landscape, 1:1 square art, 21:9 hero), crops, focal points, placeholders (blurhash/thumbhash), gradients for legibility. | Artwork tiers per form factor (resolution, format AVIF/WebP/HEIC). Title-treatment logos over backdrops. |
| **Sound & haptics** (optional) | UI click/focus sounds (TV), haptic tokens (mobile). | Many TV UIs use subtle focus sounds; keep optional and off by default if unsure. |
| **Accessibility** | Contrast rules, target sizes, screen reader patterns, captions, reduced motion, text scaling. | TV screen readers (VoiceOver on tvOS, TalkBack on Android TV, Samsung/LG voice guides) announce focus. Lightning needs its announcer configured. |

### 8.3 Component inventory (version 1)

**Core (generic, needed everywhere)** — about 22 components:
Button (incl. icon button), Toggle/Switch, Checkbox/Radio, Text field, Search field, Select/Menu, Dialog/Sheet, Tabs/Segmented control, Chip/Tag, Badge (HD/4K/HDR/Dolby/age rating), Avatar, Progress (linear/ring), Skeleton/Placeholder, Toast/Snackbar, Tooltip (pointer only), List/List item, Navigation bar/rail/side menu, Top bar, Empty state, Error state, Keyboard (on-screen, TV), Image (with placeholder + focal point).

**Media-specific** — about 18 components and patterns:

| Component | Notes |
|---|---|
| **Poster card / tile** | Variants: poster 2:3, landscape 16:9, square, "continue watching" with progress, live badge. Focus state with metadata reveal. |
| **Hero / backdrop / billboard** | Full-bleed art, title treatment, gradient scrim, CTA row; optional preview video on focus/idle. |
| **Shelf / rail / row** | Horizontal list with snap, peek, "see all"; virtualisation; remembers focus position per row on TV. |
| **Grid / wall** | Library view with sort/filter; jump-to-letter on TV. |
| **Details page** | Title, metadata line, synopsis (expandable), cast row, seasons, related shelf, primary/secondary actions. |
| **Episode list** | Season picker, episode rows with thumbnail, progress, runtime, watched state. |
| **Player chrome / OSD** | Top bar (title, back), centre transport (play/pause, skip ±10/±30), bottom bar; auto-hide; TV vs pointer vs touch layouts. |
| **Scrubber with trickplay** | Seek bar, buffered range, chapter marks, thumbnail preview (BIF/WebVTT sprites), time tooltip; D-pad step/accelerate on TV; drag on touch. |
| **Track pickers** | Audio language, subtitles (incl. "off," forced, SDH), quality, playback speed. Sheet on mobile, side panel on TV. |
| **Up-next / skip-intro / skip-credits** | Timed overlays with countdown. |
| **Mini-player / PiP controls** | Desktop and mobile. |
| **Now-playing (audio)** | Large art, artwork-tinted background, queue, lyrics (if licensed). |
| **Search** | Query field, TV on-screen keyboard + voice entry, recent searches, results grouped by type. |
| **Settings** | Grouped lists, toggles, value pickers; uses Expo UI / native controls where it makes sense. |
| **Onboarding** | Welcome, sign-in (TV: QR / device code), permissions, preferences picker. |
| **Profile switcher** | Avatars grid ("who's watching"), add/edit profile, kids mode. |
| **Toasts / notifications** | Download complete, casting connected, errors. |
| **Cast / device picker** | AirPlay, Chromecast, DLNA lists. |

### 8.4 Figma library plan

Following the standing rule: **all screens use real library components, never hand-built shapes.**

- **Files:** `Foundations` (variables: colour, type, spacing, radius, motion as documentation), `Icons`, `Core components`, `Media components`, `TV components` (10-foot variants and focus states), `Patterns & templates` (home, details, player, search, settings per form factor).
- **Variables and modes:** collections for `Theme` (dark/light/high-contrast) and `Form factor` (handheld/desktop/tv). Sync with the token repo using a token plugin that reads/writes DTCG JSON (or Figma's native variables export).
- **Components:** variants for state (rest/focus/pressed/selected/disabled), size, form factor. Focus states are first-class variants, not overlays.
- **Code Connect:** map each Figma component to its code per stack so developers see real code snippets.
- **Motion specs:** prototype key transitions in Figma motion tools or Rive/Lottie; record durations and easings as tokens.
- **Sample artwork:** a licensed/placeholder poster set to test artwork-derived palettes.

### 8.5 Documentation site

- A single site (Storybook 9 or a docs framework such as Astro Starlight) with **live web components**, plus screenshots/videos for native and TV.
- Pages per foundation and component: purpose, anatomy, states, do/don't, accessibility notes, per-platform code, tokens used.
- A **TV simulator page**: arrow-key navigation over real components at 1080p with safe-area overlay.
- Auto-generated token reference from the token files.
- Visual regression tests (Chromatic, Playwright screenshots) on web; snapshot tests on native.

### 8.6 Governance

- **Owners:** a small core DS team (design lead + DS engineers) owns tokens and core/media components. Product teams contribute through a proposal → review → build → document process.
- **Versioning:** semantic versioning for token and component packages; changelogs; deprecation windows (one minor version with warnings before removal).
- **Quality gates:** each component ships with tokens only (no hard-coded values), all states including focus, accessibility check (screen reader + keyboard/remote), reduced-motion variant, TV review on real hardware.
- **Cadence:** weekly DS office hours; monthly design review of new patterns; quarterly audit of drift between Figma and code.
- **Metrics:** adoption (% of screens using DS components), token coverage, accessibility defects, time-to-build a new screen.

---

## 9. Recommended hybrid (summary)

1. **Own:** tokens, visual language, motion language, media components, icon set (Phosphor-based + custom media glyphs), Figma library, docs.
2. **Borrow (behaviour):** React Aria or Base UI on web; RN core + Expo UI on React Native; Flutter or Compose widgets on those stacks; platform controls on native.
3. **Borrow (TV focus):** Norigin Spatial Navigation (web TVs, RN TV), Compose for TV (Android TV), tvOS focus engine (Apple TV), Lightning focus manager (low-power TVs).
4. **Borrow (colour science):** Material Color Utilities for artwork palettes, run server-side.
5. **Model, don't copy:** Material 3 Expressive motion and colour roles; Apple tvOS focus behaviour; Netflix/Spotify browse patterns; Kodi's 10-foot library layouts.
6. **Migrate:** move off Radix primitives toward Base UI or React Aria as components are rebuilt; drop shadcn styling.

---

## 10. Effort estimate

Assumes **one primary rendering stack** (for example React web + Tauri, or React Native) **plus web-based TV**, and a v1 with ~22 core and ~18 media components.

| Phase | Weeks | Main roles (FTE) | Person-weeks | Output |
|---|---|---|---|---|
| **0. Direction** | 4 | Design lead 1, product designer 1, motion designer 0.5, DS eng lead 0.5 | ~12 | Brand/art direction, principles, audit of current UI, type and colour studies on a real TV |
| **1. Foundations + token pipeline** | 8 | Design lead 1, designer 1, motion 0.5, token/tooling engineer 1, a11y specialist 0.25 | ~30 | DTCG token repo, build to each platform, Figma variables, artwork-palette service prototype, icon set v0 |
| **2. Core components** | 12 | Designers 1.5, DS engineers 2, a11y 0.25, docs 0.5 | ~51 | ~22 core components with all states, tests, docs |
| **3. Media + TV components** | 12 | Designers 1.5, motion 0.5, DS engineers 2, TV engineer 1, a11y 0.25, docs 0.5 | ~69 | Poster card, shelf, hero, details, player OSD, scrubber/trickplay, pickers, search, onboarding, profiles; spatial-nav integration; TV hardware testing |
| **4. Docs site, governance, adoption** | 6 | Docs/DS engineer 1, designer 0.5, DS engineer 1 | ~15 | Docs site, contribution process, migration guide, first product screens rebuilt |
| **Total v1** | **~42 weeks (~10 months)** | Team of 5–7 | **~177 (range 175–235 with risk buffer)** | |

**Add-ons:**
- Each extra rendering stack (e.g. native SwiftUI, Compose, Flutter, Lightning): **+40–60 person-weeks** for that stack's component layer.
- Roku (SceneGraph): **+25–40 person-weeks** for a reduced component set fed by tokens.
- Ongoing run cost after v1: **2–3 FTE** (design 1, engineering 1–2).

**Biggest risks:**
- TV performance on low-end webOS/Tizen sets (mitigation: early hardware tests; Lightning fallback).
- Artwork palettes producing low-contrast or garish results (mitigation: contrast clamping, curated overrides per title).
- Stack decision arriving late (mitigation: phases 0–1 are stack-neutral; start them now).

---

## 11. Next steps

1. Start Phase 0 now. It does not depend on the tech-stack decision.
2. Run a one-week **TV legibility and focus spike**: Inter vs one warmer OFL family, three focus treatments, on a real Android TV, Apple TV and a webOS/Tizen set.
3. Prototype the **artwork-palette service** with Material Color Utilities on 50 real titles.
4. Once the stack is chosen, pick the matching behaviour layer from section 6 and begin Phase 1 builds.

---

## Sources

- Compose for TV releases — [developer.android.com/jetpack/androidx/releases/tv](https://developer.android.com/jetpack/androidx/releases/tv) · Use Compose on Android TV — [developer.android.com/training/tv/playback/compose](https://developer.android.com/training/tv/playback/compose)
- Google TV Material 3 Expressive rollout — [Android Authority](https://www.androidauthority.com/google-tv-material-3-expressive-partial-rollout-3577125)
- tvOS 26 design — [Apple Newsroom](https://www.apple.com/newsroom/2025/06/apple-tv-brings-a-beautiful-redesign-and-enhanced-home-entertainment-experience) · [What's new in tvOS 26](https://developer.apple.com/wwdc25/guides/tvos/) · [MacStories overview](https://www.macstories.net/news/tvos-26-the-macstories-overview/)
- SF Symbols licence discussion — [Apple Developer Forums 757407](https://developer.apple.com/forums/thread/757407) · [706089](https://developer.apple.com/forums/thread/706089)
- Expo UI stable (SDK 56) — [expo.dev blog](https://expo.dev/blog/expo-ui-stable-sdk-56) · [SDK 56 changelog](https://expo.dev/changelog/sdk-56)
- Base UI v1 — [InfoQ](https://infoq.com/news/2026/02/baseui-v1-accessible/) · [MUI: 2026 and beyond](https://mui.com/blog/2026-and-beyond/)
- HeroUI v3 — [release notes](https://heroui.com/docs/react/releases/v3-0-0) · [InfoQ](https://infoq.com/news/2026/07/heroui-v3-rewrite)
- gluestack-ui v5 stable — [gluestack blog](https://gluestack.io/blogs/gluestack-ui-v5-stable-release)
- Tamagui v2 releases — [newreleases.io](https://newreleases.io/project/github/tamagui/tamagui/release/v2.0.0)
- Mantine 9.x — [Mantine release 9.5.1](https://newreleases.io/project/github/mantinedev/mantine/release/9.5.1)
- Chakra v3 / Park UI — [Chakra v3 announcement](https://chakra-ui.com/blog/announcing-v3) · [Park UI joins Chakra](https://park-ui.com/blog/park-ui-joins-the-chakra-ui-organization)
- Radix status (third-party) — [pkgpulse comparison](https://www.pkgpulse.com/guides/shadcn-ui-vs-base-ui-vs-radix-components-2026)
- Norigin Spatial Navigation — [GitHub](https://github.com/NoriginMedia/Norigin-Spatial-Navigation) · [2026 award nomination](https://noriginmedia.com/norigin-spatial-navigation-react-native-tv-nominated-for-streaming-innovation-of-the-year-2026/)
- LightningJS — [Blits](https://github.com/lightning-js/blits) · [Renderer](https://github.com/lightning-js/renderer) · [solid-ui on npm](https://www.npmjs.org/package/@lightningjs/solid-ui)
- Compose Multiplatform on tvOS (community) — [ProAndroidDev](https://proandroiddev.com/my-journey-making-compose-multiplatform-work-on-tvos-and-what-i-learned-28744910489e)
- Flutter D-pad — [`dpad` package](https://pub.dev/packages/dpad)
- Material Color Utilities — [GitHub](https://github.com/material-foundation/material-color-utilities/)
- Design Tokens 2025.10 stable — [W3C announcement](https://www.w3.org/community/design-tokens/2025/10/28/design-tokens-specification-reaches-first-stable-version/) · [Format module](https://www.designtokens.org/tr/2025.10/)
- Spotify Encore — ["Can I get an Encore?"](https://cur.at/q8afwkA?m=web) · [Figma blog](https://www.figma.com/blog/creating-coherence-how-spotifys-design-system-goes-beyond-platforms/)
- Geist licence — [vercel/geist-font](https://github.com/vercel/geist-font)
- Fluent UI licence — [microsoft/fluentui](https://github.com/microsoft/fluentui)

**Confidence notes.** Licences for MIT/Apache projects were checked against repositories or package metadata. Items marked "verify" (Solid Lightning per-package licences, Remix Icon's current terms, Material Web's maintenance status, Expo UI on tvOS) should be confirmed before adoption. Scores are judgement calls meant to compare options, not precise measurements.
