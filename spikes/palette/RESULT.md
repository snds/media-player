# DS-050 spike: palette extraction on 50 posters

_Status: **done, with a change needed.** Stock Material Color Utilities (MCU) is not good enough alone. One small rule fixes most of it. Throwaway code, not product code._
_Run 2026-11-04 on this Mac. MCU 0.4.0 for TypeScript. One reviewer, me, looking at thumbnails on a contact sheet. Raw output: [results/](results/)._

## Answer

**Contrast is not the problem. Colour choice is.**

With the plan's tone-based accents, all 50 posters pass contrast by a wide margin. But stock scoring often picks paper, black or a background rather than the colour you'd remember.

In 8 of 50 posters, stock MCU missed a clear colour. *Metropolis* gave grey-green rather than its red. *Cause of Death: Unknown* gave near-black rather than red.

**A chroma floor fixes most of this.** Chroma means how colourful a colour is. Removing colour clusters below chroma 20 before scoring fixed all 8 by eye, and the brand fallback dropped to 5 posters.

**A new problem appeared: too many posters end up the same salmon pink.** At tone 80, 18 posters land on nearly the same salmon. The brand fallback looks the same too, so 23 of 50 look alike. This matters more than muddy or garish cases.

## The sample

**50 of 50 obtained.** All come from Wikimedia Commons, and each is listed with source URL and licence in [results/manifest.json](results/manifest.json).

| Measure | Count |
|---|---|
| Labelled modern, 2001 to 2026, plus one 1984 poster (084) I mislabelled | 30 |
| Labelled older, 1912 to 1987 | 20 |
| Public domain | 17 |
| CC0 | 1 |
| CC BY | 6 |
| CC BY-SA | 26 |

Images are not in git. They are 500 px thumbnails in `media/posters/`, about 7 MB.

**The sample is not the real library, in three ways.**
- **Old posters are unrepresentative.** They are lithographs on yellowed paper with strong inks, often scanned with damage. Their stock median chroma is 35, against 25 for the modern ones. Real libraries are mostly modern.
- **Modern posters here are small films.** There is no big studio artwork, because that isn't openly licensed. Studio posters are often dark photos with one graded colour, which is the hard case, and only some of these look like that.
- **Licences are as stated on Commons.** I didn't check them independently. I left out commercial posters marked public domain where the claim looked doubtful (*Morbius*, *Smile*, *The Moment*), and photos of posters on a station wall.

Two of the older scans carry a poster dealer's watermark (035 and 068). One poster (084) is for an erotic film. Its image stays in the ignored folder, like all the others.

## Results

| Measure, on 50 posters | Stock MCU | With chroma floor of 20 and chroma cap of 48 |
|---|---|---|
| Fell back to the brand accent | 2 | 5 |
| Clear colour missed, by eye (011, 012, 023, 038, 052, 068, 114, 125) | 8 | 0 |
| Weak pick, a small or skin-tone colour on a near-monochrome poster, by eye | Not counted | 5 (019, 034, 051, 059, 084) |
| Muted seed colour flagged | 23 | Not re-flagged |
| Very loud seed, chroma 80 or more | 6 | 7 (tamed by the cap) |
| Looks salmon at tone 80, including fallback | Not counted | 23 |

Both palette sets are in [results/palettes.json](results/palettes.json) and [results/palettes-guarded.json](results/palettes-guarded.json).

**Muddy cases.** Most of what's left is honest. These posters really are muted, like the brown *Elephants Dream*. The accent looks muted because the poster is. I'd accept that.

**Garish cases.** None at tone 80. Loud seeds such as `#FA2503` only look garish if used raw. Tone 80 turns them pastel.

The rule also has a limit. Fallbacks came from 4 modern and 1 older poster, and 3 of those 5 are close to true monochrome. The other two (024 and 104) are a dark teal photo and a white poster with almost no colour.

## Contrast checks

| Pairing | Worst | Below 4.5:1 |
|---|---|---|
| Raw seed on `#1F1B18`, stock | 1.03:1 | **26 of 50** (17 below 3:1) |
| Tone 80 on `#14110F` | 11.0:1 | 0 |
| Tone 80 on `#1F1B18` | 10.0:1 | 0 |
| Tone 20 text on tone 80 | 7.6:1 | 0 |
| White text on tone 40 | 6.4:1 | 0 |
| White text over a tone 10 scrim at 72%, on poster art | 6.8:1 | 0 |

So **never use the raw seed** as an accent. Tone-based colours pass almost whatever the poster is, because a tone is tied closely to brightness. Across hues, contrast at a given tone varied by under 0.1.

That gives room to fight the salmon problem.

| Accent tone on `#1F1B18` | Worst contrast | Passes 4.5:1 |
|---|---|---|
| 50 | 3.8:1 | No |
| 55 | 4.5:1 | Yes, barely |
| 60 | 5.4:1 | Yes |
| 65 | 6.3:1 | Yes |
| 70 | 7.4:1 | Yes |
| 80 | 10.0:1 | Yes |

Tone 80 has about twice the contrast needed. A tone near 65 keeps more of a red poster's character. I haven't reviewed how that looks, so this is a lead rather than a finding.

Tone 80, tone 20 and white-on-tone-40 figures shown are the worse of the two palette sets where both were measured. The scrim figure uses the stock palette and the lightest 5% of the bottom third of each poster, not the single lightest pixel. The scrim could go as low as 60% on this sample.

## What surprised me

- **MCU's built-in filter is very permissive.** It removes colours only below chroma 5, so cream paper and near-black pass.
- **The brand accent sits in the crowded hue.** The sample brand colour, `#E56A2C`, is the same salmon at tone 80. A fallback then looks like a red poster's colour. The final brand accent should consider this.
- **MCU has no official Rust version, and our server is Rust.** The [plan](../../plans/07-design-system.md) has the server run MCU. A community crate, `material-colors` 0.5.0, exists. I didn't test it, and its results may differ from these.
- **The npm package's main entry fails in plain Node.** It has an import with no file extension. I imported files by path instead.

## Files

- [results/manifest.json](results/manifest.json): source URL and licence for each poster.
- [results/swatches.html](results/swatches.html): derived colours with no poster images. Safe for git.
- `media/contact-sheet.html`: the same with posters, ignored by git. Run `scripts/03-extract.mjs` to make it. Open it from `media/`.
- `media/montage.png` and `media/montage-guarded.jpg`: what I reviewed, ignored by git.
- [results/summary.json](results/summary.json), [results/summary-guarded.json](results/summary-guarded.json), [results/tone-floor.log](results/tone-floor.log): the numbers.

## Not tested

- Real titles from a real library, or 500 of them. The floor and cap were chosen on these 50, so they may be overfitted.
- Review by a designer, or by anyone but me. Muddy and garish are judgement calls.
- Real TVs. Colours were judged on this Mac in sRGB. The design question for dim rooms and big screens is open.
- Backdrops and album covers. Only posters were tried.
- Dynamic scrim and on-accent colours in real UI.
- Accent contrast against the light or high-contrast themes.
- Whether users notice or like the colour, and the tone 65 idea.
- Extraction speed on real server hardware.

## Proposed tickets

- **DS-new:** Add the chroma floor (start at 20) and chroma cap (start at 48) to DS-051, and test them on a bigger real set.
- **DS-new:** Fix the salmon problem: review a lower accent tone, about 60 to 70, and hue-specific tones. Feeds DS-051.
- **DS-new:** Choose a brand accent hue that a fallback can't be mistaken for a poster colour. Feeds the visual direction work.
- **SRV-new:** Choose how the Rust server runs MCU: test the `material-colors` crate against this set, or port the small part we need.
