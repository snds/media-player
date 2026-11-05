# Decision recommendations

_Written 2026-11-04 by Claude, at Sean's request: "For open DRs, make your best informed judgement & recommendation." The [register](00-product-plan.md#12-decision-register) stays the record of what's decided._

## Short answer

**I've made a call on every open decision, and work now builds on these calls until Sean changes one.** They are working calls, not Sean's decisions. Sean can overrule any of them with one line.

**Four kinds of decision can't be closed by my call:** a chosen name, spending money, legal advice, and visual direction. Each is marked below.

**Legal questions don't slow building ([DR-54](00-product-plan.md#120-decision-log)).** Legal answers and Dolby files count as unavailable. Each blocked item takes a cautious working assumption, recorded in the [legal check list](../docs/legal-check-list.md). All of it gets checked before anything reaches a store or the public.

**Three calls are costly to undo later:**
- [DR-52](00-product-plan.md#125-experience-and-server-journey-questions), because the reset rule becomes part of the stored sync format.
- Application IDs ([AND-010](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions)), because they can't change after release.
- The shared certificate domain in [DR-18](00-product-plan.md#123-engineering-decisions-e1e16), because certificate logs are permanent.

**Key:**
- **Build:** work proceeds on this call.
- **Later:** the call stands, but nothing acts on it until the named gate.
- **Counsel:** a working default we build on now, listed in the [legal check list](../docs/legal-check-list.md). No release before it's checked.
- **Sean:** only Sean can do this.

## DR-52: what Start over removes

### Why this decision exists

Each device keeps a log of events, such as "reached 1:02:00". Devices swap logs through the server and merge them.

The normal rule is simple: **the furthest point wins**. The [spike](../spikes/core-sync/RESULT.md) tested it with a device clock wrong by a whole year, and no run lost progress. [CORE-003](../backlog/core.md#epic-core-e01--foundations-and-spikes) passes on that.

Start over is different, because it's the one action that deliberately goes backwards. The merge then has to know which events the reset wipes, and the plans never said.

### The two options, on one example

You're at 1:10:00 of a film on the TV. Your phone was offline on a flight and reached 1:30:00, and the TV hasn't heard about that yet. You press Start over on the TV. Later the phone comes back online.

| | A: clear everything with an earlier timestamp | B: clear only events the reset had seen |
|---|---|---|
| How it decides | Compares device clocks | The reset lists the newest event it has seen from each device |
| In this example | Phone's 1:30:00 is wiped. The film stays at the start | Phone's 1:30:00 survives. The film shows 1:30:00 |
| If the phone's clock runs slow and you really watched **after** the reset | **That progress is wiped**, and nothing tells you | Kept |
| What it gets wrong | Real viewing vanishes silently | Start over can appear not to have worked |
| How you fix the mistake | You have to find your place by hand | Press Start over again. The reset has now seen that event, so it sticks |

### The numbers

Each figure comes from 10,000 simulated runs at ±10 minutes of clock error. The test is deliberately harsh: 3 items, heavy contention, and Start over on about 7% of actions. Use the numbers to compare the rules, not to predict real life.

| | A | B |
|---|---|---|
| Runs that lost progress | 523 | **0** |
| Runs that lost progress, one clock a year ahead | 5,163 | **0** |
| Reset items where Start over got undone | 2.2% | 25.8% |
| Devices disagree at the end | 0 | 0 |

### My call: B

- **Mistakes:** B's mistake is visible and takes one press to fix. A's mistake is invisible and can cost a whole film's progress.
- **Fit:** B matches the plans' promise that progress is never lost (D8).
- **With the real action table:** Mark unwatched also sends a reset, which raises "undone" to 31.4% in the same harsh test. Losses stay at 0, on [the real code](../core/sim/results/matrix-10000.txt) too.
- **Unknown:** I can't say how often a real household would see Start over undone. It needs another device holding unseen progress on the same item, which should be rare, but nobody has measured it.
- **Possible follow-up:** when progress returns after a Start over, the app could offer "You also watched to 1:30:00 on Phone". This is an idea only, not designed or tested.

## DR-53: real Dolby Vision samples

**Yes, please provide the remux.** I meant Dolby Vision profile 7 specifically. Profile 7 is the format on UHD Blu-ray discs, and our synthetic clips can't stand in for real ones. If the file also has a TrueHD Atmos track, that's useful too.

**My call:** use your file and synthetic clips now, for private local testing. Your emails to Dolby stay out, and nothing waits on a reply.

| | Your remux | Samples from Dolby |
|---|---|---|
| Real-world conversion check on this Mac | **Yes** | Yes |
| Committed to the repo, used in CI, or shared | **No, never** | Depends on their terms |
| Meets [SRV-003](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions)'s five samples | Only if you have five, covering both FEL and MEL | Possibly |
| Counts toward the legal library, [PGM-021](../backlog/program.md#pgm-e03--device-lab-and-reference-media) | No | Possibly |

**How I'd handle your file:**
- It stays where it is, outside the repo, and I only read it.
- Converted test output goes to a temporary folder and gets deleted afterwards.
- The repo records only measurements and a checksum, not the file name or any of the media.

**What this can and can't close:** [SRV-003](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions) also needs a device that only plays profile 8. A Mac can show that conversion and macOS playback work, but it can't close the gate. This also isn't a legal view on making the remux, so it stays out of anything we ship or share.

## Every open decision

### Scope and business

| Decision | My call | Why | Kind |
|---|---|---|---|
| [DR-03](00-product-plan.md#121-seans-original-five-plans00-3) Name | Keep neutral code names in the code. When funds exist, have counsel search [Lanthorn, Parlour and Hearth](../docs/adr/PGM-002-name-search.md). Sean should add other candidates | My search was one pass and checked no trademark register | **Sean** |
| [DR-04](00-product-plan.md#121-seans-original-five-plans00-3) and [DR-17](00-product-plan.md#123-engineering-decisions-e1e16) Atmos on Apple TV | Route A: decode TrueHD Atmos to 7.1 PCM at 1.0. Merge the two rows | It needs no Dolby licence. Route B and C wait for counsel | Counsel |
| [DR-05](00-product-plan.md#121-seans-original-five-plans00-3) Metadata licences | Each owner's own TMDB key while nothing is sold. A signed agreement before the first licence sale. Ask TMDB and TheTVDB in writing now | [The draft](../docs/adr/SRV-059-metadata-licences.md) found that owners' own keys aren't a proven shield, and TMDB's six-month cache limit conflicts with our storage | Counsel |
| [DR-06](00-product-plan.md#121-seans-original-five-plans00-3) Music in v1 | Yes, smaller: web, iPhone and Android phone first. Car apps at 1.1, and a standalone app after 1.0 | [The draft](../docs/adr/PGM-003-music-v1.md): the old answer assumed 19–23 people, and the team is two (DR-47) | Build |
| [DR-46](00-product-plan.md#125-experience-and-server-journey-questions) Retention | Beta groups plus total certificate-renewal counts. Publish what we count | It respects the no-tracking stance | Later |
| [DR-48](00-product-plan.md#125-experience-and-server-journey-questions) Devices | Buy nothing yet. First purchase when funds exist: [two used boxes, $105–150](03-device-lab-pricing.md), and tell me if you own or can borrow any device | Real hardware is now the biggest blocker | **Sean** |
| [DR-49](00-product-plan.md#125-experience-and-server-journey-questions) Licence unlocks | A paid feature must be fully usable without opening a store app. In practice that means admin tools and backups. **Don't sell the relay until counsel answers** | [The draft](../docs/adr/PGM-050-licence-unlocks.md): the relay has no clean Apple exception | Counsel |
| [DR-50](00-product-plan.md#125-experience-and-server-journey-questions) Clean room | Adopt the rule now: sessions writing product code never open teardown output, raw reports or GPL source. Ask counsel if it's enough | Product code today is written by fresh agents for this reason. **It lowers the risk and doesn't remove it**, because the same team did the teardown | Counsel |

### Architecture

| Decision | My call | Why | Kind |
|---|---|---|---|
| [DR-07](00-product-plan.md#122-decompile-decisions-d-1d-3) Linux renderer | SDR via mpv's OpenGL API at 1.0 | Simplest route under LGPL. HDR gets its own spike | Later |
| [DR-08](00-product-plan.md#122-decompile-decisions-d-1d-3) Windows renderer | Test all three options in [DSK-001](../backlog/desktop.md#epic-dsk-e01--the-overlay-gate-phase-0) | No evidence yet, and it needs a Windows machine | Later |
| [DR-09](00-product-plan.md#122-decompile-decisions-d-1d-3) Apple mpv fallback | iOS and tvOS: MPVKit as a fallback for standard-range video, confirmed on one real Apple TV. Mac: OpenGL + EDR. HDR never depends on mpv | [The spike](../spikes/mpv-apple/RESULT.md) played MPEG-2 on simulators. MPVKit's frameworks are static, and its "Metal" runs through Vulkan and MoltenVK | Later |
| [DR-10](00-product-plan.md#123-engineering-decisions-e1e16) Headless core | Adopt | [CORE-095](../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates) drew identical screens on five surfaces (simulators, an emulator and Chromium) | Build |
| [DR-11](00-product-plan.md#123-engineering-decisions-e1e16) One interface | Adopt, with UniFFI pinned to exactly 0.32.2 | [CORE-002](../backlog/core.md#epic-core-e01--foundations-and-spikes) passed | Build |
| [DR-12](00-product-plan.md#123-engineering-decisions-e1e16) WASM core on TVs | Adopt, and keep the gate open. Build with `-C target-cpu=mvp` | The default build fails on old engines. Load took 486–710 ms against a 400 ms limit, and memory was 30.6 MB against 24 MB at 50,000 items, both in a stand-in rather than a TV | Build |
| [DR-13](00-product-plan.md#123-engineering-decisions-e1e16) to [DR-15](00-product-plan.md#123-engineering-decisions-e1e16) Capabilities, remux first, per-file engine | Adopt | Nothing found against them | Build |
| [DR-16](00-product-plan.md#123-engineering-decisions-e1e16) Dolby Vision policy | Adopt, and never claim FEL | Conversion worked on synthetic clips. Real samples are still missing | Build |
| [DR-18](00-product-plan.md#123-engineering-decisions-e1e16) LAN security | Keep it on by default, with one-sentence consent. **Add three things**: a Public Suffix List entry, random server IDs, and a plain statement that certificate logs are public and permanent | [APL-135](../backlog/apple.md#apl-e21--planning-set-v2-2026-10-29-apple-tv): only a trusted certificate played in AVPlayer without a workaround. The limit of 50 certificates a week [caps new installs near 2,600 a year](../engineering/server-threat-model.md) | Build |
| [DR-19](00-product-plan.md#123-engineering-decisions-e1e16) OS floors | Apple 26, and review tvOS at the Phase 2 TV gate. Android API 28 everywhere. TVs from 2021, provisional. Safari 17.1. Split this row by platform | [tvOS 26 still runs Apple TV HD](../docs/adr/APL-007-minimum-os.md), which four documents get wrong. [Fire OS 7 is API 28](../docs/adr/AND-008-minimum-sdk.md). No real TV has run the core | Build |
| [DR-20](00-product-plan.md#123-engineering-decisions-e1e16) Vega design | Adopt. DR-27 already settled the timing | Depends on [TVW-108](../backlog/web.md#tvw-e13--planning-set-v2-2026-10-29-vega-os) | Later |
| [DR-21](00-product-plan.md#123-engineering-decisions-e1e16) tvOS database as a cache | Adopt, **but keep the sync clock outside it** | The [sync spike](../spikes/core-sync/RESULT.md) broke clock order in 2,168 of 10,000 runs when that clock was lost | Build |
| [DR-22](00-product-plan.md#123-engineering-decisions-e1e16) to [DR-25](00-product-plan.md#123-engineering-decisions-e1e16) Demo server, versioning, timeline, local telemetry | Adopt | Nothing found against them | Build |

### Surfaces and experience

| Decision | My call | Why | Kind |
|---|---|---|---|
| [DR-28](00-product-plan.md#124-tier-phase-and-surface-questions) Google Engage | Apply once the Play account exists | The account needs a legal entity, so it can't happen in Phase 0 | Later |
| [DR-29](00-product-plan.md#124-tier-phase-and-surface-questions) CarPlay entitlement | Apply once the Apple account exists, and no sooner than the car apps need it | [DR-06](00-product-plan.md#121-seans-original-five-plans00-3) moves car apps to 1.1 | Later |
| [DR-30](00-product-plan.md#124-tier-phase-and-surface-questions) Samsung if refused | US-only at 1.0, and keep applying | Register default | Later |
| [DR-31](00-product-plan.md#124-tier-phase-and-surface-questions) LG early beta | Yes, trusted testers, if the TV spikes pass | Cheap early signal | Later |
| [DR-32](00-product-plan.md#124-tier-phase-and-surface-questions) Windows signing | Choose when the entity exists | Options depend on its country | Later |
| [DR-33](00-product-plan.md#124-tier-phase-and-surface-questions) Samsung on-screen Return | Accept, in the Samsung build only | Register default | Later |
| [DR-34](00-product-plan.md#125-experience-and-server-journey-questions) Home speed promise | Promise 1.5 s on native TV apps, and publish a limit per device class | The WASM numbers suggest old TVs won't reach it | Later |
| [DR-35](00-product-plan.md#125-experience-and-server-journey-questions) Who's watching | On at 3 or more profiles | Register default | Later |
| [DR-36](00-product-plan.md#125-experience-and-server-journey-questions) TV pairing approval | Members may approve, for their own profile only | Register default | Later |
| [DR-37](00-product-plan.md#125-experience-and-server-journey-questions) Download rules | Per device and profile, with "copy rule" | Register default | Later |
| [DR-38](00-product-plan.md#125-experience-and-server-journey-questions) Web TV pairing | 90 s bar at 1.0 | A draft found that webOS and Tizen pairing may need typing without our cloud | Later |
| [DR-39](00-product-plan.md#125-experience-and-server-journey-questions) Phone switches a TV to a child profile | Allow for adult members, never guests | Marked as an assumption, so it needs testing with parents | Later |
| [DR-40](00-product-plan.md#125-experience-and-server-journey-questions) Guest defaults | 1 stream, 8 Mbps, no downloads, owner can edit | Register default | Later |
| [DR-41](00-product-plan.md#125-experience-and-server-journey-questions) Synology | Phase 1 Compose route | Register default | Later |
| [DR-42](00-product-plan.md#125-experience-and-server-journey-questions) QNAP router port | Ask first, and default to peer-to-peer | Register default | Later |
| [DR-43](00-product-plan.md#125-experience-and-server-journey-questions) Raspberry Pi | Official direct-play tier, with clear wording | An LGPL build has no software H.264 or HEVC encoder, so a Pi was never going to transcode with it | Later |
| [DR-44](00-product-plan.md#124-tier-phase-and-surface-questions) Windows desktop floor | Windows 11 only | The beta lands after Windows 10 support ends | Later |

## Conflicts the drafts found

| Conflict | My call |
|---|---|
| F-Droid against closed-source apps ([DR-01](00-product-plan.md#121-seans-original-five-plans00-3), [AND-011](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions)) | Drop F-Droid. Offer the `libre` build from our own repo |
| Paid feature flags in [core/01](../engineering/core/01-app-core.md) against [DR-49](00-product-plan.md#125-experience-and-server-journey-questions) | Remove them. Apps unlock nothing at 1.0 |
| [AND-008](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) says API 26, plans say 28 | API 28 |
| [Tech-stack §4.12](../docs/tech-stack-evaluation.md) says last write wins for position | Wrong. Furthest point wins, as the plans say |
| Metadata as plugins (Phase 5) against TMDB in Phase 1 | Build TMDB in directly, then move it behind the plugin interface later |
| [SRV-006](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions) says "two engineers" | Sean and Claude ([DR-47](00-product-plan.md#120-decision-log)) |

## Smaller calls

| Item | My call |
|---|---|
| [APL-008](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) Apple TV HD | Don't block it, don't promise it. Decide after a device test |
| [APL-010](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) App Store records | One universal record, because the apps are free and sell nothing at 1.0 |
| [AND-009](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) 32-bit Android | Keep it until [AND-003](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) measures a real stick |
| [Threat model T-1 to T-7](../engineering/server-threat-model.md) | Accept the draft answers: pin server keys in native apps, a fresh check for risky remote admin, one-use 7-day invites, plugins in a separate process, no auth plugins at 1.0, opaque hashed tokens, and encrypted backups. T-8, who reviews the model, stays open |
| [DS-165](../backlog/design-system.md#ds-e16--spike-findings-2026-11-04-tokens-and-palette) Token resolver | [Terrazzo's parser plus our own generators](../tokens/docs/resolver-decision.md), because it refused more broken files than Style Dictionary |

## Calls from the playback engine

**Changed by Sean on 2026-11-04.** My first versions of the first two rows below were wrong, and are recorded here so the change is visible.

| Question | Where it stands | Status |
|---|---|---|
| Should transcoding ask first? | **No ([DR-55](00-product-plan.md#120-decision-log)).** It's a settings control and happens silently. Something is presented only if a stream fails to play. Details stay in the stream details panel | Sean's decision. Engine change in progress |
| Profile 7 with TrueHD Atmos: keep Dolby Vision or Atmos? | **Both, when the device supports both ([DR-56](00-product-plan.md#120-decision-log)).** I said Atmos was lost, but our packaging rule caused that, not the formats. The engine gains a Matroska route that carries both | Engine change in progress. Unproven on a device |
| The screen's HDR support is unknown | **My old rule was wrong for HDR10.** The [colour test](../spikes/colour-scenarios/RESULT.md) scored HDR10 on an SDR screen as washed out, about as far off as profile 5 once converted. **Decided ([DR-57](00-product-plan.md#120-decision-log)):** tone-map HDR10 to SDR unless the chain is known to convert it, keep sending HLG, and never send profile 5's raw base layer | Sean's decision. Engine change in progress. Evidence is arithmetic plus macOS only |

## What this doesn't cover

- **No lawyer has read any of this.** I'm not one, and the store-rule readings are mine.
- **Most "Adopt" rows rest on simulators, emulators and one browser.** Real devices can still overturn them.
- **Visual direction stays with Sean.** [DS-003](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name) to [DS-006](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name) belong in Figma, so token values stay neutral placeholders until then.
