# Device lab pricing (DR-48)

_Priced 2026-11-04 for [DR-48](00-product-plan.md#125-experience-and-server-journey-questions) and [PGM-049](../backlog/program.md#pgm-e07--planning-set-v2-2026-10-29-product-tracking). **Nothing is being bought now**, because there are no funds. Anything bought later may be secondhand or a revision or two behind._

## Short answer

**The smallest useful start is two used streaming boxes, about $105–150, if you already have a Dolby Vision TV.** That covers both halves of [SRV-002](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions) and the device half of [SRV-003](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions).

The whole Phase 0 set below comes to **about $360–530**, or **$560–750** if you also need a TV. All prices are US dollars, before tax and shipping.

Used prices are rough. eBay and Swappa block automated reads, so these come from listing snapshots and not from sold prices. Check sold listings before buying anything.

**Confidence labels:**
- **Good:** a current retailer or Apple price.
- **Rough:** a few listings, often undated.
- **Guess:** my estimate. I found no price.

## What to buy, in order

| Step | Device | Secondhand price | Confidence | What it unblocks |
|---|---|---|---|---|
| 1 | **Apple TV 4K 2nd gen** (2021, model A2169), with remote | $75–110 | Rough | Apple half of SRV-002, SRV-003 (it plays P8 but not full P7), [APL-001](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions), [APL-002](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions), [APL-004](../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions), and the simulator playlist question |
| 1 | **Chromecast with Google TV 4K**, with remote | $30–40 | Rough | Android half of SRV-002, on a device with Dolby Vision |
| 2 | **Chromecast with Google TV HD**, with remote | $15–30 | Guess | [AND-003](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) 32-bit run, [AND-004](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions), and the TV half of [AND-155](../backlog/android.md) |
| 2 | **Low-end Android phone**, any used model still updating | $40–80 | Guess | The phone half of AND-155 |
| 3 | **Intel N100 mini PC** | $200–270 new | Rough | The time limit in [SRV-001](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions) |
| If needed | **4K TV with Dolby Vision**, such as a 43-inch TCL S5 or Hisense E6 | $200–220 new | Rough | Seeing the Dolby Vision signal on a screen, which APL-001 and SRV-003 need |

| Running total | Without a TV | With a TV |
|---|---|---|
| After step 1 | $105–150 | $305–370 |
| After step 2 | $160–260 | $360–480 |
| After step 3 | $360–530 | $560–750 |

## Why these choices

- **Apple TV 2nd gen over 3rd gen.** It costs about $20–30 less, runs tvOS 27 and supports Dolby Vision. It's also our lowest supported Apple TV, so performance results there are the ones that matter. The risk is that a later tvOS drops it first. Refurbished 3rd gen units run about $103–129 and are the fallback.
- **Chromecast 4K over Shield or Streamer for now.** It costs a third or less, and it's enough for SRV-002. It doesn't finish [AND-001](../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions), which names other devices.
- **The HD Chromecast has no Dolby Vision, on purpose.** It's our cheap reference device, and it tests the case where Dolby Vision is missing.
- **The N100 comes last.** It's the most expensive item and helps the fewest spikes. We can also build the faster probe helper ([SRV-248](../backlog/server.md#srv-e26--spike-findings-2026-11-03-media-pipeline)) first, which may change the result. I found no used N100 prices, and memory shortages have been pushing new prices up, so this may get dearer.
- **A budget TV is enough for signal checks only.** It can show that Dolby Vision switched on. It can't settle [SRV-250](../backlog/server.md#srv-e26--spike-findings-2026-11-03-media-pipeline), the FEL picture comparison, which needs a better display.

## What to check before buying used

- **Model numbers.** One eBay "3rd generation" Apple TV listing carried A1469, which looks like a much older model. The Apple TV HD and the first Apple TV 4K no longer get tvOS 27, so avoid both.
- **The remote.** Both Chromecasts and the Apple TV need theirs for setup, and used units often lack one.
- **Factory reset.** A unit still signed in to someone's account can be unusable.

## Costs that aren't devices

| Item | Cost | Note |
|---|---|---|
| Apple signing | $0 to try, then $99 a year | Free signing with an Apple ID lasts about 7 days. Some people report Apple TV problems with it, and I haven't tested it on tvOS 27. The roadmap assumes a paid individual account |
| Five legal P7 samples ([PGM-021](../backlog/program.md#pgm-e03--device-lab-and-reference-media)) | Not priced | We still have no legal source, and SRV-003 can't close without them |
| HDMI and Ethernet cables | Probably on hand | Not priced |

## Later, not needed to start

| Device | Price | Confidence | For |
|---|---|---|---|
| Nvidia Shield 2019, used | $100–160 | Rough | AND-001. New now costs $299.99 for the Pro, after an October price rise, and the cheaper model is gone |
| Google TV Streamer | $100 at retailers still on the old price, $150 list | Good | AND-001, Cast target. Refurbished units were €74–95 in Europe |
| Fire TV Stick 4K Max, used | $35–50 | Rough | AND-001. The listing's generation isn't confirmed |
| Fire TV Stick 4K 3rd gen (Vega) | About $40–60 new | Guess | [TVW-108](../backlog/web.md#tvw-e13--planning-set-v2-2026-10-29-vega-os) |

Not priced yet: 2021 LG and Samsung TVs, the AV receiver, a Synology, Raspberry Pi 5, and the rest of the [full lab list](../engineering/core/06-conformance-and-quality.md#4-device-lab-replaces-plans00-7-list). They aren't needed for the spikes above. I found no reliable used price for the LG sets.

## Until there are funds

- **Borrowing works just as well.** A spike only needs the device for a session or two, apart from the N100 scan.
- **Spikes without a device report "not run", not "pass"**, as the [roadmap](01-roadmap.md) already says.
- **Some Phase 0 work needs no purchase**, such as [CORE-003](../backlog/core.md#epic-core-e01--foundations-and-spikes) sync tests, [CORE-095](../backlog/core.md#epic-core-e01--foundations-and-spikes) on simulators, and the [TVW-001](../backlog/web.md#epic-tvw-e01--tv-web-foundations-and-spikes) engine-version table.

## Sources

Seen 2026-11-04. Many pages are undated snapshots.

- Apple TV: [Apple refurbished store](https://www.apple.com/uk/shop/refurbished/appletv), [refurb.me 3rd gen prices](https://www.refurb.me/stats/apple-tv/apple-tv-4k-2022-(3rd-generation)), [eBay 3rd gen listings](https://www.ebay.com/b/Apple-TV-4K-3rd-Generation/bn_7119083198), [eBay 2nd gen sale](https://www.ebay.com/itm/156899957319), [Swappa 2nd gen listing](https://swappa.com/listing/view/LAFM51414)
- Chromecast: [Slickdeals 4K at $38](https://slickdeals.net/f/17145985-google-chromecast-w-google-tv-4k-streaming-media-player-38-free-shipping), [eBay used prices](https://ebay.com/t/Google-Chromecast-2nd-Generation-HDMI-Home-Internet-Media-Streamers/168058/bn_93471550), [HD has no Dolby Vision](https://trashbox.ru/link/2022-09-22-google-vypustila-novyj-chromecast-deshevle-predyduschego-no-bez-4k)
- N100 and memory prices: [Tom's Hardware](https://www.tomshardware.com/raspberry-pi/raspberry-pi-and-mini-pc-home-lab-prices-hit-parity-as-dram-costs-skyrocket-price-hikes-force-hobbyists-to-weigh-up-performance-versus-power-consumption), [HackerNoon](https://hackernoon.com/lite/the-$300-hobbyist-computer-is-disappearing), [Jeff Geerling](https://www.jeffgeerling.com/blog/2026/raspberry-pi-cheaper-than-mini-pc/)
- TVs: [TCL S5 roundup](https://digitalnpq.org/best-and-cheapest-tv/), [Hisense E6 sale](https://www.technobezz.com/best/hisense-43-e6-cinema-hi-qled-4k-uhd-now-20999-down-from-34999)
- Shield: [price rise](https://thinkcomputers.org/nvidia-raises-shield-tv-pro-price-to-299-99-7-years-later/), [Swappa listing](https://swappa.com/listing/view/LVHR98975)
- Streamer: [Droid Life on the price rise](https://www.droid-life.com/2026/08/31/google-streamer-gets-substantial-price-increase/), [refurbished in Spain](https://www.chollometro.com/ofertas/google-tv-streamer-reacondicionado-caja-abierta-bueno-1993655), [refurbished in France](https://www.powerplanetonline.com/fr/google-tv-streamer-4k-version-importee-class-a-refurbished)
- Fire TV: [camelcamelcamel used history](https://camelcamelcamel.com/product/B0BP9SNVH9)
- Apple signing: [free provisioning limits](https://mail.mybyways.com/blog/new-limitations-imposed-on-free-apple-developer-account/), [Apple forum on expiry](https://developer.apple.com/forums/thread/70282), [Apple TV provisioning thread](https://developer.apple.com/forums/thread/48472)
- What each device supports: [research/surfaces/apple.md](../research/surfaces/apple.md), [research/surfaces/google-amazon.md](../research/surfaces/google-amazon.md)
