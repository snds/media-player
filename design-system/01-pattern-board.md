# Pattern board: do and don't

_Status: **Provisional: Claude's first stab on 2026-11-09, at Sean's request; Sean may refine.** Ticket: [DS-001](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name). Written 2026-11-04. Text only, by request: no images, no Figma._

## Answer first

The strongest lesson across all six products: **people forgive a plain interface, but not one that gets between them and their own library.**
Plex shows this most clearly. Its 2026 TV redesign removed the pinned library sidebar, users reported tasks going from about two clicks to six, and Plex began [bringing the side menu back](https://www.aftvnews.com/plex-is-rolling-back-some-of-the-changes-brought-on-by-its-recent-redesign/).

This board has **16 do notes and 16 don't notes**, covering Plex, Infuse, the Apple TV app, Netflix, Kodi skins and Plexamp.

**Three things to know about how it was made:**
- **No hands-on audit.** It comes from public material and our experience documents only, with no device testing, since there are no devices ([DR-48](../product/00-product-plan.md#120-decision-log)). It says what products are reported to do. It doesn't measure them.
- **Some sources couldn't be read directly.** Apple's design pages returned no body text and the Kodi wiki refused the request, so those notes rely on the citations in [context-of-use](../research/surfaces/context-of-use.md) and [evaluation](evaluation.md).
- **Nothing here is to be copied.** See §4.

**DS-001 acceptance:** coverage and counts are met. No approval was asked for in this ticket.

**How strong is the evidence?**
- **A:** the maker's own material.
- **B:** press or research with a citation.
- **C:** forum or user reports, or a single source.
- **D:** our inference. Test it.

---

## 1. Do

| # | From | Do | Why it matters to us | Evidence |
|---|---|---|---|---|
| D-1 | Plex (pre-2026) | Keep libraries pinned and one press away, in an order the viewer sets. | Users pushed to get this back. It's [D6](../docs/03-experience-deltas.md#delta-table) and [EX-2](../experience/00-experience-plan.md#experience-invariants). | B: [PiunikaWeb](https://piunikaweb.com/2026/05/04/plex-fire-tv-redesign-unusable-users-slam-navigation/), [AFTVnews](https://www.aftvnews.com/plex-is-rolling-back-some-of-the-changes-brought-on-by-its-recent-redesign/) |
| D-2 | Plex | Offer skip intro, skip credits, post-play up next and seek thumbnails. | People now expect these. They sit in [GP-8, GP-9](../experience/01-golden-path-tv.md#gp-8--watching). | B: [major-players §3.1](../research/competitive/major-players.md#31-plex-plex-media-server-plex-pass-plexamp-plex-htpc--desktop) |
| D-3 | Plex | Give the owner a now-playing view and a simple invite flow. | The admin decides whether the household stays. We go further by saying *why*. | B: same |
| D-4 | Infuse | Turn raw files into a rich poster library automatically: artwork, cast, ratings. | Our library should look finished without curation. | A: [Firecore](https://firecore.com/infuse) |
| D-5 | Infuse | Keep audio and subtitle pickers detailed but tidy. | P1 and P7 need the detail; P3 must not be scared by it. Human label first, technical label second. | B: [major-players §3.5](../research/competitive/major-players.md#35-infuse-firecore) |
| D-6 | Infuse | Filter by genre, rating, resolution and watched state. Let people pin favourites. | Cheap to build, and useful in big libraries. | A: [Firecore](https://firecore.com/infuse) |
| D-7 | Apple TV / tvOS | Show focus with lift, scale and shadow, and let content lead. | The reference for focus at 3 m. Never colour alone. | A (via our research): [context-of-use §1.1](../research/surfaces/context-of-use.md#11-tv--the-golden-surface), [evaluation §4.3](evaluation.md#43-reference-only-systems-cannot-be-adopted-worth-studying) |
| D-8 | Apple TV / tvOS | Resume without asking. Offer Start over as a second choice. | One fewer question before every film. [GP-7](../experience/01-golden-path-tv.md#gp-7--start-playback). | A (via our research): same |
| D-9 | Apple TV / tvOS | Tell a press from a tap on the clickpad during video. | People tap by accident when passing the remote. | A (via our research): same |
| D-10 | Netflix | Build browsing from rows, and let the focused card reveal more facts. | The form people already know. Facts appear only when wanted. | B: [evaluation §4.3](evaluation.md#43-reference-only-systems-cannot-be-adopted-worth-studying) |
| D-11 | Netflix | Pair a TV by QR or by a code at a short address. | No typing on the TV. | A (URL unverified): [context-of-use §2.2](../research/surfaces/context-of-use.md#22-pairing-and-sign-in-on-tvs) |
| D-12 | Kodi skins | Let people build their own home rows. | Answers [D6](../docs/03-experience-deltas.md#delta-table) for collectors. Offer it after good defaults. | B: [niche-players](../research/competitive/niche-players-and-pain-points.md) (Arctic Fuse) |
| D-13 | Kodi skins | Offer wall, poster and list views, and context menus for power actions. | Proven 10-foot layouts for large local libraries. Hold OK maps to this. | B: [evaluation §4.3](evaluation.md#43-reference-only-systems-cannot-be-adopted-worth-studying), [major-players §3.4](../research/competitive/major-players.md#34-kodi) |
| D-14 | Kodi skins | Keep a technical info overlay one step away. | The model for our stream details panel ([D4](../docs/03-experience-deltas.md#delta-table)). | B: [major-players §3.4](../research/competitive/major-players.md#34-kodi) |
| D-15 | Plexamp | Give music its own player, with gapless play, loudness levelling and smooth crossfades. | Music as a tab inside a video app is the common failure ([D16](../docs/03-experience-deltas.md#delta-table)). | A: [Plexamp](https://www.plex.tv/plexamp/) |
| D-16 | Plexamp | Tint the player from the artwork, and pre-cache so music survives a weak signal. | Supports [DS-E06](../backlog/design-system.md#ds-e06--artwork-derived-colour-every-title-gets-a-safe-matching-palette) and car use. | A: [Plexamp](https://www.plex.tv/plexamp/) |

---

## 2. Don't

| # | From | Don't | What we do instead | Evidence |
|---|---|---|---|---|
| X-1 | Plex (2026) | Remove the library sidebar for a top menu without keeping fast library switching. | Whatever the container, libraries stay one press from the nav. | B: [PiunikaWeb](https://piunikaweb.com/2026/05/04/plex-fire-tv-redesign-unusable-users-slam-navigation/), [major-players §3.9](../research/competitive/major-players.md#39-the-commercial-benchmark-netflix-apple-tv-app-disney-youtube) |
| X-2 | Plex (2026) | Let common tasks grow from about two presses to six. | Set a press budget per journey, and test it. | C: same |
| X-3 | Plex | Put outside content ahead of the viewer's own library. | No outside content on Home. | C: [major-players §3.1](../research/competitive/major-players.md#31-plex-plex-media-server-plex-pass-plexamp-plex-htpc--desktop) |
| X-4 | Plex | Share what someone watched with others, by default or by surprise. | No activity feeds, ever. | B: [major-players §3.1](../research/competitive/major-players.md#31-plex-plex-media-server-plex-pass-plexamp-plex-htpc--desktop) |
| X-5 | Plex | Ship different navigation on different platforms by accident. | Written variances only ([experience/03](../experience/03-surface-variances.md)). | C: [PiunikaWeb](https://piunikaweb.com/2026/05/04/plex-fire-tv-redesign-unusable-users-slam-navigation/) |
| X-6 | Plex | Convert styled subtitles or squeeze quality silently. | Render on the client; state any change with a reason. | B: [major-players §3.1](../research/competitive/major-players.md#31-plex-plex-media-server-plex-pass-plexamp-plex-htpc--desktop) |
| X-7 | Infuse | Rebuild the whole server library on the client. | The server owns the index, and clients fetch what they need. | C: [niche-players B-extra](../research/competitive/niche-players-and-pain-points.md#b-extra-infuse-specific-complaints) |
| X-8 | Infuse | Let client features depend on what a third-party server exposes, so skip buttons vanish. | Server markers are part of our contract ([EX-8](../experience/00-experience-plan.md#experience-invariants)). | C: same |
| X-9 | Infuse | Put picture and sound quality behind a paid tier. | Fidelity stays on the [free list](../docs/free-forever-charter.md). | B: [major-players §3.5](../research/competitive/major-players.md#35-infuse-firecore) |
| X-10 | Apple TV / tvOS | Depend only on the system's "who's watching" signal. | Our avatar switch always works. | C, verify: [experience/03 tvos](../experience/03-surface-variances.md#tvos) |
| X-11 | Apple TV / tvOS | Use SF Pro or SF Symbols outside Apple platforms. | Our own type and icon kit. | A: [evaluation §7](evaluation.md#7-licence-summary-commercial-use) |
| X-12 | Netflix | Autoplay previews on Home by default. | Off by default. A muted loop only as a per-profile option. | D: [GP-4](../experience/01-golden-path-tv.md#gp-4--home); [evaluation §4.3](evaluation.md#43-reference-only-systems-cannot-be-adopted-worth-studying) names the pattern |
| X-13 | Netflix | Change artwork per person using viewing data. | We keep no viewing data centrally ([D17](../docs/03-experience-deltas.md#delta-table)). Fixed art, chosen on the server. | D: [evaluation §4.3](evaluation.md#43-reference-only-systems-cannot-be-adopted-worth-studying) |
| X-14 | Kodi skins | Make the first run a blank screen that the viewer must build. | Good default rows from the first launch; customising comes later. | C: community guide for Arctic Fuse 2, version from January 2025 ([guide](https://docs.google.com/document/d/1wMdRjubGmq7-zcP2P4dqaXcEOjUB2QLHTj7zsYu_XlY/export?format=pdf)) |
| X-15 | Kodi skins | Make depth of options the price of a good experience. | P3 never sees a setting to reach the golden path. | B: [major-players §3.4](../research/competitive/major-players.md#34-kodi) |
| X-16 | Plexamp | Run heavy sound analysis without regard for the host, or lock offline listening behind a paid tier. | Background work respects quiet hours and modest hardware. Downloads stay free. | C and A: [niche-players](../research/competitive/niche-players-and-pain-points.md), [Plexamp](https://www.plex.tv/plexamp/) |

---

## 3. Coverage

| Product | Do | Don't |
|---|---|---|
| Plex | D-1, D-2, D-3 | X-1 to X-6 |
| Infuse | D-4, D-5, D-6 | X-7, X-8, X-9 |
| Apple TV app / tvOS | D-7, D-8, D-9 | X-10, X-11 |
| Netflix | D-10, D-11 | X-12, X-13 |
| Kodi skins | D-12, D-13, D-14 | X-14, X-15 |
| Plexamp | D-15, D-16 | X-16 |

---

## 4. Rules for using this board

- **Ideas only, never assets.** Estuary is GPL-2.0, and copying its assets or XML would impose copyleft ([evaluation §7](evaluation.md#7-licence-summary-commercial-use)). Arctic Fuse is CC BY-NC-SA ([niche-players](../research/competitive/niche-players-and-pain-points.md)), which rules out commercial use. Treat every skin as reference only.
- **Fonts and icons.** SF Pro, SF Symbols, Netflix Sans and Segoe UI stay out ([evaluation §7](evaluation.md#7-licence-summary-commercial-use)).
- **Clean room.** This board used public material, `research/competitive/`, `research/surfaces/context-of-use.md`, `experience/` and `design-system/evaluation.md`. It used no teardown reports.

## 5. Open points

1. **Top bar or side menu on Apple TV?** The evidence is mixed. Netflix [moved shortcuts to a top menu](https://9to5mac.com/2025/08/13/netflix-just-rolled-out-a-big-tvos-redesign-for-apple-tv-4k-users/) resembling Apple's, while Plex's rollback [restored a left menu, including on Apple TV](https://www.aftvnews.com/plex-is-rolling-back-some-of-the-changes-brought-on-by-its-recent-redesign/) in a preview. See [experience/ia/apple-tv.md](../experience/ia/apple-tv.md).
2. **Liquid Glass.** Apple's translucent look is left off this board on purpose. Legibility over video can only be judged on a real TV, which belongs to [DS-004](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name).
3. **A hands-on pass would add a lot.** Sean could spend an hour with Plex, Infuse and Netflix on any TV he owns, and mark up this board. It's optional for this ticket.

## 6. Sources

Internal: [major-players](../research/competitive/major-players.md), [niche-players](../research/competitive/niche-players-and-pain-points.md), [context-of-use](../research/surfaces/context-of-use.md), [evaluation](evaluation.md), [experience/](../experience/00-experience-plan.md).
External, read 2026-11-04: [Firecore Infuse](https://firecore.com/infuse), [Plexamp](https://www.plex.tv/plexamp/), [PiunikaWeb](https://piunikaweb.com/2026/05/04/plex-fire-tv-redesign-unusable-users-slam-navigation/), [AFTVnews](https://www.aftvnews.com/plex-is-rolling-back-some-of-the-changes-brought-on-by-its-recent-redesign/), [9to5Mac](https://9to5mac.com/2025/08/13/netflix-just-rolled-out-a-big-tvos-redesign-for-apple-tv-4k-users/).
Not readable by our tools: [Apple HIG, tvOS](https://developer.apple.com/design/human-interface-guidelines/designing-for-tvos), [Kodi wiki, Skins](https://kodi.wiki/view/Skins). Treat notes that rest on them as secondhand.
