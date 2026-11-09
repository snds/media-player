# PGM-002: Product name, first-pass search

_Status: **Next step agreed by Sean on 2026-11-09:** send Lanthorn, Parlour and Hearth (and any others Sean adds) to a trademark search. The name itself is still Sean's choice. Written 2026-11-04 by Claude._
_Ticket: [PGM-002](../../backlog/program.md#pgm-e01--decisions-that-shape-scope). Register: [DR-03](../../product/00-product-plan.md#121-seans-original-five-plans00-3): shortlist at CP-0.2, final at CP-1.3._

## 1. The answer first

**This is no substitute for a trademark search by counsel.** It's public web and app-store searching, by a non-lawyer, in one sitting, in English and on US listings.
A name that looks clear here may still be blocked, and I checked no trademark register directly.

Of ten candidates, three look worth a counsel search: **Lanthorn**, **Parlour** and **Hearth**.
Four have a problem close to our field, and three should be dropped on what this search already shows.
I'm proposing these as a screen, not recommending any name.
Sean, and possibly a brand designer, should add better candidates, because these came from one first pass.

**What remains before PGM-002 is met.** Sean chooses, and "trademark and app-store name searches show no blocking conflict". Neither has happened. This pass only helps choose what to send to counsel.

## 2. Method

**Directions.** The [product plan](../../product/00-product-plan.md#2-vision-and-intent) says: your own films, shows and music, played as they were made, no account at a company. So I looked for words from the home, the cinema room and old film equipment. Each candidate stands for a direction.

**Tests, in order.**

| Test | How | Limit |
|---|---|---|
| App Store | Public [iTunes Search API](https://performance-partners.apple.com/search-api), US, `entity=software`, top 8 | US only; ranking isn't exact-match |
| Google Play | Public search page, US, top 6 | Page order; not exact-match |
| GitHub | Repository names containing the word and "media", top 3 | Rough signal only |
| Web | One search per name, with "media player" or similar | Search engines miss things |
| Trademark | **Not searched directly.** Hits appear only if the web search happened to surface them | The USPTO search needs a browser session, and I didn't drive it |

**Not checked.** USPTO, EUIPO, WIPO or other registers. Common-law use. Domain availability. Amazon, Samsung, LG, Roku or Microsoft store names. Non-English meanings. Pronunciation and spelling testing.

**Technical fit.** Lowercase letters only, so it fits [both ID systems](AND-010-app-ids.md).

**Key.** Green: nothing close seen. Amber: same word in unrelated fields, or a weak neighbour. Red: same or confusable name in video, audio or media software.

## 3. Screening

Searched 2026-11-04.

| # | Candidate | Direction | App Store | Google Play | Web | Screen | Note |
|---|---|---|---|---|---|---|---|
| 1 | **Lanthorn** | Old spelling of "lantern"; light in the home | One hit: Lanthorn: Cozy Block Puzzle (game) | No exact hit | A [student newspaper](https://scholarworks.gvsu.edu/lanthorn_vol51/55) (Grand Valley State); [dictionary entry](https://dictionary.com/browse/lanthorn) | **Green-amber** | Hard to spell and say. People will type "lantern", which brings up [Lantern](https://talents.vaia.com/companies/lantern/), a censorship-bypass app, so a store reviewer or a search may blur them |
| 2 | **Parlour** | The room where the family sits | Parlor social app; Parlour Pizza; salons | Parlour Pizza, salon games, Parlor social | No media player found | **Amber** | UK and US spellings split the name, as `parlor` and `parlour`. No media neighbour seen |
| 3 | **Hearth** | Heart of the home | Hearth for Contractors (finance); Hearth Companion App; Hearth: Cozy Fireplace; Hearthstone (game) | Hearth for Contractors; Hearth: Couples Budget; Hearth: Browser That Remembers; one called just Hearth | No media server found | **Amber** | Crowded common word. Several active app brands. [Hearth-media-card](https://github.com/Timeteo/hearth-media-card) on GitHub, 0 stars. Hearthstone is a famous mark in a different field |
| 4 | **Oriel** | A bay window, a place to look out from | Oriel Home Security Camera; Oriel (business); The Oriel | The Oriel; two "Oriel"; Oriel: Sleep Sounds & Rain | [Oriel for Mac](https://alternativeto.net/software/oriel-for-mac/about/), a music app in the notch | **Amber-red** | A music app and an audio app share the name, with a security camera in the home space |
| 5 | **Mezzanine** | Cinema balcony | Mezzanine Theater Diary (Entertainment) | No exact hit | [Mezzmo](https://alternativeto.net/software/mezzmo/), a media server, sounds close | **Amber-red** | "Mezzanine file" is also a film-industry term for a high-quality master (from my general knowledge). Might read as descriptive |
| 6 | **Arclamp** | The arc lamp in old projectors | No exact hit | A developer called Arclamp publishes trivia and calculator apps | USPTO [ARCLAMP, serial 86485516](https://gleanmark.com/trademark/uspto-86485516), Electronic Theatre Controls, a stage lighting company (third-party listing; confirm in USPTO) | **Amber-red** | A registered mark from an entertainment-lighting company. Goods and classes not read |
| 7 | **Homereel** | Home films | HomeReel (Productivity); Real Estate Video - HomeReel | HomeReel | No other brand found | **Amber-red** | Exact name already on both stores, in video for real estate. Also plain and descriptive |
| 8 | **Spool** | Film spool | Spool - Music Video Editor (Photo & Video); others in crafts and screen time | Spool, and filament apps | [Spooly](https://noted.lol/spooly/), a tool for your own media; [Muxcore-Media/spool](https://github.com/Muxcore-Media/spool) on GitHub; a [video save-for-later service](https://www.journalism.co.uk/tool-of-the-week-for-journalists-spool-an-instapaper-for-video/) | **Red** | Several near neighbours in our field, including one in self-hosted media |
| 9 | **Intermission** | The break at the cinema | The Intermission (Health); theatre apps | The Intermission | [Intermission by Rogue Amoeba](https://www.macworld.com/article/221820/hands-on-intermission-lets-you-pause-and-rewind-live-audio-on-your-mac.html), a Mac audio app | **Red** | Established Mac audio product with the exact name |
| 10 | **TrueCut** | "As it was made" | TrueCut Insurance; Construction Calc | TrueCut Insurance; Truecut | [Pixelworks' TrueCut](https://pixelworks.gcs-web.com/news-releases/news-release-details/pixelworks-announces-truecutr-video-platform-cinematic-motion), described as a registered trademark, for film motion grading | **Red** | Same word, same industry. **Drop** |

## 4. What this suggests

- **Send to counsel, if Sean likes them:** Lanthorn, Parlour, Hearth. All three have weaknesses a lawyer can't fix: spelling, spelling split, and crowding.
- **Hold:** Oriel, Mezzanine, Arclamp, Homereel. Each could survive, but counsel time should go elsewhere first.
- **Drop:** Spool, Intermission, TrueCut.
- **Common words are hard.** The strongest marks tend to be invented words (general trademark principle, for counsel to confirm). All ten here are real words. A second pass should try made-up names, and I have none to propose yet.

## 5. Next steps

| Step | Who | Blocked by |
|---|---|---|
| Add or remove candidates | Sean | — |
| Pick 3–5 for counsel | Sean | CP-0.2 shortlist |
| Trademark search, in classes 9, 38, 41 and 42 (classes proposed; counsel to confirm), in the US and EU at least | Counsel | Money. [DR-48](../../product/00-product-plan.md#120-decision-log) says no funds for devices; legal budget is unstated |
| Store-name checks on Apple, Google, Amazon, Samsung, LG | Claude can re-run | Shortlist |
| Domain check and a prefix choice ([AND-010 draft](AND-010-app-ids.md)) | Sean | Shortlist |
| Legal entity | Sean ([DR-03](../../product/00-product-plan.md#121-seans-original-five-plans00-3)) | Name; Samsung filing at CP-1.3 depends on it |

## 6. Conflicts and proposals (not edited)

- [PGM-002](../../backlog/program.md#pgm-e01--decisions-that-shape-scope) doesn't name who pays for counsel. **Proposed ticket:** "Budget and engage trademark counsel". Counsel now appears in PGM-010, PGM-011, PGM-038, PGM-050, DR-50 and here, with no budget line.
- The DR-03 row says "trademark cleared and legal entity formed by M5". The [DR-45](../../product/00-product-plan.md#120-decision-log) re-base at CP-0.3 may move this.
- [DS-E01](../../backlog/design-system.md) is "a look we can build on, before the product has a name", so that work isn't blocked by this.

## Sources

Listed inline. All App Store and Play results came from public searches on 2026-11-04, and their order and contents will change.
