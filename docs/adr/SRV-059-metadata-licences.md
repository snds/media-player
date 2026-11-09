# ADR SRV-059: Metadata licences (draft)

_Status: **Provisional: Claude's first stab on 2026-11-09, at Sean's request; Sean may refine.** A working assumption only: nothing is signed or bought ([DR-05](../../product/00-product-plan.md#121-seans-original-five-plans00-3), route due at CP-0.2). Counsel pending. Written 2026-11-04 from each provider's own pages, read that day. Prices may change._
_Ticket: [SRV-059](../../backlog/server.md). Business model, already decided: [open core with a household supporter licence](../../product/00-product-plan.md#120-decision-log) ([§9](../../product/00-product-plan.md#9-business-model-dependency-pgm-001-pgm-005)). This ADR doesn't reopen that._

## 1. The answer first

**Recommendation: TMDB through each owner's own key while nothing is sold, and a signed TMDB commercial agreement before the first supporter licence is sold.** Ask TMDB and TheTVDB in writing now, because their answers could change the plan.

**Four findings matter most:**

1. **Bring-your-own-key isn't a proven shield.** TMDB's terms don't mention end-user keys. They ban commercial use unless agreed, and [TMDB alone decides](https://www.themoviedb.org/api-terms-of-use) what's commercial. The plan's [risk table](../../plans/01-server.md#6-risks) treats this as a mitigation, and that's unproven.
2. **TMDB's six-month cache limit conflicts with how our server stores metadata.** The plan keeps metadata for good, and TMDB's terms cap cached data at six months.
3. **TMDB's "no derivatives" term may touch our artwork features:** resizing ([SRV-057](../../backlog/server.md)) and colour palettes ([SRV-216](../../backlog/server.md)). Counsel pending.
4. **TMDB publishes no commercial price.** One blog says $149 a month, and I couldn't confirm it.

## 2. Provider terms

### TMDB (The Movie Database)

From the [API terms](https://www.themoviedb.org/api-terms-of-use) (last updated 20 October 2023) and [FAQ](https://developer.themoviedb.org/docs/faq):

| Topic | What the terms say |
|---|---|
| Free use | For non-commercial use, with attribution |
| Commercial use | Needs a separate written agreement, which may involve fees |
| What counts | Includes charging users a fee for your application, and selling an application that uses TMDB |
| Who decides | TMDB, "in its sole discretion" |
| FAQ's test | Commercial if the project's "primary purpose is to create revenue for the owner" |
| Open source or free apps | Not mentioned |
| End-user keys | Not mentioned. The licence can't be sublicensed |
| Cache | **No longer than six months** |
| Derivatives | Creating them from TMDB content is banned. "Derivative" isn't defined in what I read |
| On termination | Stop use, and delete all content, including caches |
| Attribution | TMDB logo, less prominent than your own, plus a notice that TMDB doesn't endorse the app |
| AI training | Banned without an agreement |
| Price | **Not published.** [sales@themoviedb.org](mailto:sales@themoviedb.org) |

**Unverified price.** An [API.market blog](https://api.market/blog/sleeyax/entertainment/best-movie-apis) says $149 a month under $1M in revenue. If that's right, it costs $1,788 a year, or about 45 households at the plan's [assumed $40 a year](../../product/00-product-plan.md#125-experience-and-server-journey-questions). Don't plan on this figure until TMDB confirms it.

### TheTVDB

From [API information](https://thetvdb.com/api-information), [support FAQ](https://support.thetvdb.com/kb/faq.php?id=62), [subscribe page](https://thetvdb.com/subscribe) and [terms](https://thetvdb.com/tos) (updated 23 October 2020):

| Topic | What the pages say |
|---|---|
| Two routes | A licensed key under contract, or a **user-supported key**, where every end user must hold a subscription and PIN |
| User subscription | **$11.99 a year** (subscribe page) |
| Licensed price | Not published. Depends on usage, company size and how the data is used. [sales@whipmedia.com](mailto:sales@whipmedia.com) |
| Open source | "Significant discounts" for free or open-source projects |
| Attribution | A direct link to TheTVDB shown to end users, with sample wording "Metadata provided by TheTVDB" |
| Redistribution | Can't resell, distribute or sublicense the API or data |
| Images | **The API licence doesn't cover images or trailers.** You get those rights from their owners yourself |
| Caching | Not addressed directly |

**Conflicting figures.** A [third-party note](https://notes.dsebastien.net/30+Areas/33+Permanent+notes/33.02+Content/TheTVDB) lists free under $50k revenue, $1,000 a year up to $250k, and $10,000 a year up to $1M, with no date. [APIs.io](https://apis.io/plans/tvdb/tvdb-plans-pricing/) says TheTVDB publishes no plans. I found none of these figures on TheTVDB's own pages. **Treat them as unverified.**

**BYO key doesn't map across.** Search summaries of TheTVDB's FAQ say v4 keys are per project and not for individual users, though my fetch of that FAQ didn't show that sentence. So [SRV-052](../../backlog/server.md) likely needs a project relationship either way.

### Alternatives

| Source | Covers | Licence | Commercial position | Limits |
|---|---|---|---|---|
| [Wikidata](https://www.wikidata.org/wiki/Wikidata:Licensing) | Films, shows, people, IDs | **CC0** for structured data | Free | Coverage and synopsis quality unmeasured. Images have their own licences, file by file |
| [MusicBrainz](https://musicbrainz.org/doc/About/Data_License) | Music | **Core data CC0.** Supplementary data CC BY-NC-SA 3.0 | [MetaBrainz tiers](https://metabrainz.org/supporters/account-type): companies with revenue start at $100 a month. Non-profit and open-source authors $0 and up | Which tier fits an open-core household licence: ask MetaBrainz |
| [TVmaze](https://www.tvmaze.com/api) | TV | **CC BY-SA 4.0** | Any purpose, under share-alike. Enterprise terms by contact | What share-alike means for a local database: counsel. No films |
| [IMDb datasets](https://data.imdb.com/non-commercial-datasets/) | Films, TV | Personal and non-commercial only | By contact | Not suitable for a paid product |
| [fanart.tv](https://fanart.tv/terms-and-conditions/) | Artwork, [named in plan 01](../../plans/01-server.md#54-scanning-and-metadata) | **Unverified:** page refused our fetch | Unknown | Read before relying on it |
| Cover Art Archive | Album art, [SRV-053](../../backlog/server.md) | **Unverified:** not read | Unknown | Images likely belong to their rights holders |
| Local NFO files and embedded tags | Whatever the owner has | The owner's own | No provider terms | [SRV-050](../../backlog/server.md) already reads them first |

No alternative replaces TMDB on films today, as far as I could establish. I measured no coverage for any source. A real comparison needs a test against [SRV-050's](../../backlog/server.md) 97% match goal.

## 3. How this applies to open core

| Our situation | Reading (counsel pending) |
|---|---|
| Server is open source, and apps are free at 1.0 | TMDB's terms don't exempt open source. Being free helps only until something is sold |
| Supporter licence sold per household | Likely commercial, under "charging users a fee". The paid features may not touch metadata, and that could matter to TMDB, or not. **Ask them** |
| At-cost relay | Probably not itself use of TMDB. Ask, because it's still revenue tied to the product |
| Owner brings their own key | Each owner holds their own licence. If our product is commercial, it's unclear that their key covers it |
| Public demo server ([SRV-236](../../backlog/server.md)) | Our own use, with our key. Only under an agreement or clearly non-commercial |
| TMDB key needs an account with TMDB | Sits badly with the guardrail ["no account for local use"](../../product/00-product-plan.md#9-business-model-dependency-pgm-001-pgm-005), and with first-run simplicity. A library works without one, but with [file names only](../../experience/05-roles-and-server-journeys.md) |

## 4. Options

| | A. BYO key now, sign before revenue (recommended) | B. Commercial agreement now | C. Open data first (Wikidata, NFO), TMDB optional | D. Cloud proxy with our key |
|---|---|---|---|---|
| Cost now | $0 | Unknown, and [no funds](../../product/00-product-plan.md#120-decision-log) | $0 | Agreement plus running cost |
| Good first-run experience | Weak: owner needs a key | **Best:** no key needed, if terms allow | Weak on synopses and art | Good |
| Licence risk before revenue | Lower, unless TMDB disagrees | Lowest | Lowest | Needs an agreement from the start |
| Licence risk after revenue | Needs signing first | Covered | Covered for open data | Covered |
| Conflict with "cloud optional" | No | No | No | **Yes.** It needs our cloud |
| Build effort | [SRV-051](../../backlog/server.md) as planned | Same | Extra matching work and unknown quality | Extra service |

**Recommendation: A, plus NFO and local tags as now, Draft, awaits Sean.** Treat open data as a fallback to measure, not a replacement.

## 5. Launch gating

**Draft, awaits Sean.**

| Gate | When | Requires |
|---|---|---|
| G0 | Now, before CP-0.2 | Sean sends the §7 questions to TMDB and TheTVDB, and asks MetaBrainz. Sending is his |
| G1 | Before the household alpha ([CP-1.3](../../product/01-roadmap.md)) | Attribution done. A refresh job that respects six months. Owner's key flow in setup. TMDB's written reply on BYO key |
| G2 | Before public beta or any store listing | Written answers filed here. Counsel's view on derivatives. Demo server's use settled |
| **G3** | **Before the first supporter licence is sold** | **Signed TMDB agreement, or a written statement from TMDB that none is needed. TheTVDB route settled if SRV-052 has shipped. MetaBrainz tier settled if music ships** |
| G4 | If TMDB refuses, or the price doesn't work | Sean's call: delay paid features, drop built-in TMDB, or rely on owner-supplied plugins after counsel's view |

**A cost check at G3.** Agreements get paid before the licence earns anything. Sean should see the real figure before setting a price under [DR-49](../../product/00-product-plan.md#125-experience-and-server-journey-questions).

## 6. What it changes in engineering, if accepted

| Ticket | Change |
|---|---|
| [SRV-050](../../backlog/server.md), [SRV-054](../../backlog/server.md) | Record the source and fetch date for each field. Refresh TMDB fields within six months. Locked fields need counsel: if the owner typed the value, it's theirs; if it came from TMDB and was locked, it may still be TMDB data |
| [SRV-057](../../backlog/server.md) | Artwork cache follows the same limit. Cache capped by age as well as size |
| [SRV-216](../../backlog/server.md) | Palettes from TMDB art: counsel on derivatives first |
| [SRV-170](../../backlog/server.md) | Backups can keep data beyond six months. Counsel: does this count as caching, on an owner's own machine? |
| [SRV-051](../../backlog/server.md) | Logo plus the not-endorsed notice in clients. Design system needs a slot on every client |
| [SRV-052](../../backlog/server.md) | TheTVDB's link attribution. Art needs its own rights answer |
| Provider switch | A switch for each provider, so one can be removed fast. TMDB's termination clause requires deleting everything |

## 7. Questions

### For TMDB, sent by Sean

1. Is an open-source self-hosted server with a separately sold household licence commercial, when the paid features don't involve TMDB?
2. Can each owner use their own key under the free terms, with us shipping only the client code?
3. Does the six-month limit apply to data stored on an owner's own server, and does refreshing it restart the period?
4. Is resizing artwork, or computing a colour palette from it, a derivative?
5. What does a commercial agreement cost for a two-person project with small or no revenue?
6. Can a commercial agreement cover all our users, so no owner needs a key?

### For TheTVDB, sent by Sean

1. Which route fits an open-source server with a separately sold licence?
2. What's the open-source discount, and on what terms?
3. Can owners use a user-supported key with their own $11.99 subscription?
4. What are the rights in artwork, given that the API licence excludes it?

### For MetaBrainz, sent by Sean

1. Which tier fits, if the server's open source and a household licence exists?

### For counsel

Counsel pending on all of these:

1. Is "derivative" in TMDB's terms likely to reach thumbnails and palettes?
2. How does share-alike apply to a local database built from TVmaze?
3. Does a user's own key move the licence duties to them?
4. What happens to owners' stored data if our agreement ends?
5. Does [Apple's store rule](../../research/surfaces/apple.md) on artwork raise anything further for screenshots?

## 8. Conflicts with existing plans

| Where | Conflict |
|---|---|
| [Plan 01 §6](../../plans/01-server.md#6-risks) | Lists bring-your-own-key as a mitigation. The terms don't confirm it |
| [Plan 01 §5.2](../../plans/01-server.md#52-data-model-outline), SRV-057 | Metadata and art are stored indefinitely, against TMDB's six months |
| [Plan 01 §5.4](../../plans/01-server.md#54-scanning-and-metadata) vs SRV-130 | "Providers are plugins", though plugins arrive in Phase 5 and TMDB in Phase 1 |
| [Product plan §9](../../product/00-product-plan.md#9-business-model-dependency-pgm-001-pgm-005) "no account for local use" | TMDB's key needs a TMDB account, or the library shows only file names |
| [J1 setup target](../../plans/01-server.md#2-goals-and-non-goals) of 10 minutes | Getting a key adds a step outside our control. No timing measured |
| Plan 01 §5.4 lists fanart.tv and OpenSubtitles | Neither appears in SRV-059. Their terms need the same check |

## 9. Not verified

- All provider readings come through a page-summarising fetch tool. Counsel should read the originals.
- TMDB's $149 figure and TheTVDB's revenue tiers.
- Coverage or quality of any alternative.
- fanart.tv, Cover Art Archive and OpenSubtitles terms.
- Whether TMDB has an API sales page: the [address I tried](https://www.themoviedb.org/api-sales) returned 404, although the FAQ mentions one.

## 10. Proposed tickets

Not added to the backlog. IDs get assigned on import.

| Title | Type | Priority, phase | Depends on | Acceptance |
|---|---|---|---|---|
| Send provider questions and file replies | decision | P0, 0 | — | Each §7 question has a written answer, or a dated "no reply", in this ADR |
| Per-field source and fetch date, with a refresh job | feature | P0, 1 | SRV-050 | No TMDB-sourced field or image is older than six months on a test library |
| Attribution slot on every client | design | P0, 1 | SRV-051 | TMDB logo, not-endorsed notice and TheTVDB link appear on each surface |
| Provider off-switch and purge | feature | P1, 1 | SRV-050 | Turning a provider off removes its data and keeps owner-entered data (test) |
| Measure open data as a fallback | spike | P2, 1 | SRV-050 | Wikidata and TVmaze match rates on the QA library, against the 97% goal |
| Check fanart.tv, Cover Art Archive and OpenSubtitles terms | docs | P1, 1 | — | Terms recorded in this ADR, or provider dropped |
