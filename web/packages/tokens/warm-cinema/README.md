A dark, warm room as the lights go down. Deep warm blacks, warm off-white text and one amber light: the colour of a lamp in a cinema foyer. Titles are set like a film poster in DM Serif Display; everything you read or press is DM Sans. The system serves the media player on TV (10-foot), phone and web. The product has no name yet: write "the media player" in copy, and leave the wordmark as the literal `[PRODUCT NAME]` until one is chosen.

## Voice

Plain, warm, and never clever at the user's expense.

- **Say what happens, in ordinary words.** "Play", "Resume from 18:04", "More about it". Not "Dive in" or "Let's go".
- **Warm, not cute.** The interface is a good usher: it points the way and steps back. No jokes on errors, no exclamation marks, no emoji.
- **Never blame.** Errors say what to do next: "We can't reach the server. Check it's switched on, then try again." Not "Connection failed" or "Invalid input".
- **You and we.** Address the viewer as "you". The media player speaks as "we" only when it did something ("We saved your place").
- **Sentence case** everywhere: buttons, rails, dialog titles. The overline is written in sentence case and shown in capitals by style.
- **Facts joined by a middle dot**, with spaces: "1958 · Drama · 2 h 4 min · Dolby Vision · 5.1". Times as "2 h 4 min" and "18 min left".
- **Name formats as their owners do:** Dolby Vision, Dolby Atmos, 4K, HDR10, 5.1.

Real copy from the mockups: overline "Tonight's feature"; rail "Continue watching"; secondary button "More about it"; description "Every night a girl walks the old harbour road lighting lamps her father can no longer reach, until the town decides it wants the dark."

## Visual foundations

### Colour

Colour comes in two layers. **Ramps** are the raw paint: `neutral-50`..`neutral-950` (11 steps, hue held warm), `amber-50`..`amber-950` (11 steps; `amber-400` is the brand #E0A458), small `success-`, `warning-` and `danger-` ramps (100, 300, 500, 700, 900), the `reserved-rose` and `reserved-brass` alternate accents, and the mockup's art browns `media-hero`, `media-1`..`media-4`. **Semantic tokens** are what components use; each one points at a ramp step per mode. Build with semantic tokens only. Reach for a ramp only when you are changing what a semantic token means.

Which token goes where:

| You are painting | Use | Text on it |
| --- | --- | --- |
| The page or screen | `surface-0` | `ink`, `ink-muted`, `ink-subtle` |
| Nav bar on web, dialogs, menus | `surface-1` | `ink`, `ink-muted`, `ink-subtle` |
| The feature banner (Hero) | `surface-2` | `ink`, `ink-muted`, `accent-text` |
| Cards without art, text fields | `surface-3` | `ink`, `ink-muted`, `ink-subtle` |
| Quiet buttons, chips | `fill-quiet` (hover `fill-quiet-hover`) | `ink` |
| The main action, selected chip, profile tile | `accent` (hover `accent-hover`) | `accent-ink`, never white |
| Amber words: overline, wordmark, links | `accent-text` on surface-0, -1, -2 | — |
| Artwork and its stand-ins | `media-1`..`media-4`, `media-hero` | `on-media` |
| Controls on top of artwork | `scrim-media` | `on-media` |
| Dialog scrim | `overlay` | — |
| Edges of buttons, fields, outline icons | `border-control` (3:1 on every surface) | — |
| Hairline dividers | `border` (decorative only) | — |
| Progress on a surface / on art | `progress-fill` on `progress-track` / `progress-fill-media` on `progress-track-media` | — |
| Success, warning, danger | `success`, `warning`, `danger` on surface-0, -1 or their `-surface` tint | always with an icon or a word |
| A destructive button | `danger` | `on-danger` |

Rules:
- One amber thing should catch the eye per view: the Play button, or the focused card. The overline and wordmark are small enough not to compete.
- Art stays dark in every mode. That is why `on-media` is the same light ink in cinema and matinee.
- No gradients. Separate layers by stepping through `surface-0` to `surface-3`, not by fading.
- Success is a blue-leaning teal, kept off the red-green axis, and it is lighter than danger in every mode. Status never relies on colour alone.

Contrast, measured (WCAG 2) for every text pair above in every mode: `ink` 8.9:1 or better; `ink-muted` 5.8:1 (cinema), 6.0:1 (matinee); `ink-subtle` 4.7:1 at worst; `accent-ink` on `accent` 8.7:1 (cinema), 6.5:1 (matinee hover); `accent-text` 6.2:1 (cinema), 5.1:1 (matinee); `on-media` 7.6:1. In projector every text pair is 7:1 or better. Non-text marks: `border-control` 3.2:1 at worst, `focus-ring` 4.6:1 at worst, progress fill against its track 3.1:1 at worst.

### Type

Two Google Fonts and a mono: DM Serif Display (titles, weight 400 only, never bold), DM Sans (interface and reading, 400 / 500 / 700) and DM Mono (technical metadata). The families are `--font-serif`, `--font-sans`, `--font-mono`.

There are two scales. Phone and web use `display` 42, `title-1` 32, `title-2` 24, `title-3` 20, `headline` 16 bold, `body` 15, `body-small` 13, `label` 14, `caption` 12 and `overline` 12 bold with 0.12em tracking. TV (a 1280×720 layout seen from the sofa) uses `tv-display` 72, `tv-title-1` 44, `tv-title-2` 32, `tv-title-3` 26, `tv-headline` 17, `tv-body` 18, `tv-label` 16, `tv-caption` 14 and `tv-overline` 14. Technical lines use `mono` 13 (phone) or `tv-mono` 16, and format badges use `mono-badge`.

- Set one title per view in serif. Card titles and buttons stay in DM Sans bold.
- Nothing on TV is smaller than 14px; nothing on phone is smaller than 12px.
- The overline is uppercase by style (`text-transform`), not by typing capitals. The `wc-overline` class does it.
- Mono is for codecs, bitrates, file paths and server versions ("HEVC Main10 · 18.4 Mb/s"), never for prose.

### Space, shape and depth

- **Spacing** is a 4px base: `space-1` 4 through `space-16` 64. Two in-between steps keep the mockup exact: `space-2.5` (10px, icon to label in buttons) and `space-3.5` (14px, the inset inside cards). TV screens keep `space-16` (64px) side gutters; phone screens `space-5` (20px).
- **Radius:** `radius-md` (12px) is the house radius for cards, buttons, icon buttons and fields. `radius-pill` for chips and the watched mark, `radius-sm` (6px) for format badges, `radius-lg` (20px) for dialogs, `radius-xs` (2px) for progress bars.
- **Depth:** cinema separates layers by surface steps; its shadows are near-invisible. Matinee leans on `shadow-1` (cards at rest), `shadow-2` (focused or hovered) and `shadow-3` (dialogs). Projector has no shadows: it draws `border-control` edges instead.
- **Imagery:** posters and stills are the colour. Never tint or wash them; never set text over a poster. Text on a still sits on a solid `scrim-media` band.

### Motion

The format has no motion family, so timing lives here. Motion is the lights dimming, not a trick.

| Name | Duration | Easing | Use |
| --- | --- | --- | --- |
| instant | 0 ms | — | Focus moves on TV: the outline jumps, it never slides. |
| quick | 120 ms | ease-out | Hover and pressed colour changes. |
| settle | 160 ms | ease-out | Card shadow on focus, chip selection. |
| enter | 240 ms | cubic-bezier(0.2, 0, 0, 1) | Dialog and sheet in (fade plus 8px rise). |
| exit | 160 ms | ease-in | Dialog and sheet out. |
| dim | 600 ms | ease-in-out | Player chrome fading away during playback. |

With `prefers-reduced-motion`, drop movement and keep only fades of 120 ms or less. The loading spinner slows down rather than stopping.

## Focus and TV rules

- **Focus is always visible.** Every focusable thing shows a 3px solid outline in `focus-ring`, offset 3px (`focus-width`, `focus-offset`). It follows the 12px radius. Never remove it, never replace it with a glow, scale or colour change alone. `focus-ring` holds 4.6:1 or better on every surface in every mode.
- **Targets:** 48px minimum on TV (`target-tv`), 44px minimum on phone (`target-touch`). The `sm` Button (36px) is for web with a mouse only.
- On TV, one thing has focus at all times, and it starts on the main action (Play) or the first card of the first rail.
- A TV focus engine that moves focus itself sets `focused` on cards (or adds the `is-focused` class). Real `:focus-visible` shows the same look.
- Up and down move between rails; left and right move within a rail; the focused card scrolls into view with the 64px gutter kept.
- Back always goes back one level. It never exits the app from a detail page.

## Iconography

Inline SVG stroke icons drawn for this system in the free Lucide style (ISC licence): a 24px grid, 2px stroke, round caps and joins, `currentColor`. They are drawn here, not copied from the Lucide files. Use the `Icon` component: `play`, `pause`, `plus`, `check`, `search`, `chevron-left`, `chevron-right`, `x`, `info`, `alert`, `list`, `subtitles`, `user`, `loader`.

- `play` and `pause` are filled; all others are strokes.
- 20px inside controls, 16 to 18px in chips and small buttons, 24px on TV.
- An icon alone needs a label: IconButton requires `label`.
- Never emoji. To add an icon, draw it on the same grid and stroke and add it to `ICONS` in `components/bundle.js`.

There is no logo yet. The wordmark is the product name set in DM Serif Display in `accent-text`.

## Modes

Three modes, each a theme in `tokens.json`:

- **`cinema`** (first, the default): the dark warm room. Use it for TV and as the default everywhere.
- **`matinee`**: a warm light mode (paper #FBF7F1, ink #2A1F17) for phone and web in daylight. Amber text darkens to `amber-700` and the focus ring follows it, so both pass on the light grounds; the Play fill stays the brand amber.
- **`projector`**: high contrast. Every text pair is 7:1 or better, borders replace shadows, and surfaces are set apart by `border-control` edges, not shade alone.

Switch modes by setting `data-theme` on `<html>` or on any container: `<html data-theme="matinee">`. Every component reads tokens through CSS custom properties (`var(--surface-0)`, `var(--accent)`), so a switch restyles everything with no other change. A container with its own `data-theme` needs its own background: add the `wc-theme` class. Follow `prefers-color-scheme` and `prefers-contrast: more` for the starting mode, and let people choose in settings.

## Using the components

The components are React 18 function components in `components/bundle.js`, exposed as `window.WarmCinema` (Button, IconButton, Chip, Badge, ProgressBar, PosterCard, ContinueCard, Rail, Hero, TopNav, Dialog, TextField, Icon). Load the token CSS, then `components/bundle.css`, then React and ReactDOM 18, then the bundle. Props are documented in `components/index.d.ts` and each component's guidelines. Classes are prefixed `wc-`.

## How to change things

This system is built to be adjusted as the product finds its feet. Change the meaning in one place and let it flow:

- **Try a different accent:** point `accent`, `accent-text`, `focus-ring` and `progress-fill` at `reserved-rose` or `reserved-brass` in cinema. Both already pass with `accent-ink` (6.1:1 and 9.2:1).
- **Warmer or cooler darks:** adjust the `neutral-` ramp. The surfaces follow, because they alias it.
- **A step lighter or darker for one role:** repoint the semantic token at a different ramp step for that mode only (`ink-muted` in matinee, say). Don't add a one-off hex in a component.
- **Bigger TV type:** change the `tv-` styles; phone stays as it is.
- **Rounder or squarer:** change `radius-md`; every card, button and field follows.
- After any colour change, re-check the text pairs listed under Colour in every mode: 4.5:1 for text (7:1 in projector), 3:1 for borders, focus and progress.
