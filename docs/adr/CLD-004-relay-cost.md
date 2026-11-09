# ADR CLD-004: Relay cost and free allowance

_Status: **Provisional: Claude's first stab on 2026-11-09, at Sean's request; Sean may refine.** A working assumption only: nothing is bought or rented. Ticket: [CLD-004](../../backlog/cloud.md#cld-e01--charter-privacy-and-decisions). Prices read 2026-11-04. No relay has been measured, so every usage number is an **estimate** and is labelled as one._

## Answer first

**Bandwidth is cheap enough to give a real free allowance, if we run our own relays.**

| Region | Planning cost per GB | Range found |
|---|---|---|
| **EU** | **$0.0012** | $0.0012 to $0.02 (excluding AWS) |
| **US** | **$0.005** | $0.0012 (secondary source) to $0.02; AWS $0.09 |
| **APAC** | **$0.01** | $0.01 to $0.04; India higher at some providers |

**Proposed free allowance (Draft, awaits Sean):** 100 GB per household per month, one stream at up to 8 Mbps.
That is about 28 hours of 1080p a month.
It costs us at most **$0.12 to $1.00** per household per month if fully used.

**After the allowance, slow down instead of cutting off:** 2 Mbps, with a hard ceiling at 300 GB.
A cut-off would strand homes where only the relay works, which would read as Plex's paywall.

**What remains:** Sean's approval, and real measurements from [CLD-045](../../backlog/cloud.md#cld-e05--relay).

## 1. Provider prices

Outbound traffic only. Every provider listed charges nothing or very little for inbound.
"Status" says how far to trust the row.

| Provider | Region | Included | Over-allowance price | Cheapest plan seen | Status |
|---|---|---|---|---|---|
| [Hetzner Cloud](https://docs.hetzner.com/robot/general/traffic/) | EU | 20 TB (CX, CAX, CPX) | €1/TB ($1.20) ≈ $0.0012/GB | [From €6.49/mo](https://www.hetzner.com/cloud/) | Official. The €1 rate is stated in the root-server section; the cloud rate is confirmed only secondhand |
| [Hetzner Cloud](https://docs.hetzner.com/robot/general/traffic/) | US | 1–5 TB by plan | [$1.20/TB](https://egresscost.com/hetzner) | — | Allowance official; rate from a third party, read by them 2026-09-30 |
| [Hetzner Cloud](https://docs.hetzner.com/robot/general/traffic/) | Singapore | 0.5–5 TB by plan | **Not confirmed** | — | Unverified. Don't plan on the EU rate |
| [DigitalOcean](https://docs.digitalocean.com/platform/billing/bandwidth/) | All, incl. Singapore, Sydney, Bangalore | [500 GiB at $4, 1,000 GiB at $6](https://www.digitalocean.com/pricing/droplets) | $0.01/GiB, no regional variation | $4/mo | Official |
| [Vultr](https://docs.vultr.com/support/platform/billing/what-is-the-bandwidth-overage-rate) | Worldwide | Plan-dependent; sources disagree | $0.01/GB | Not confirmed | Rate official; pricing page blocked our fetch |
| [Akamai (Linode)](https://egresscost.com/linode) | Most | 1 TB on the $5 plan (secondary) | $0.005/GB. Jakarta $0.015 and São Paulo $0.007 appeared in one undated search result | $5/mo (secondary) | **Third-party only.** [Akamai's pricing page](https://www.akamai.com/cloud/pricing) didn't show these. Verify |
| [Fly.io](https://docs.fly.io/about/pricing) | North America, Europe | None | $0.02/GB | $2.19/mo | Official |
| [Fly.io](https://docs.fly.io/about/pricing) | Asia Pacific, Oceania, South America | None | $0.04/GB | | Official |
| [Fly.io](https://docs.fly.io/about/pricing) | Africa, India | None | $0.12/GB | | Official |
| [AWS](https://aws.amazon.com/ec2/pricing/on-demand/) | US East | 100 GB/mo across the account | [$0.09/GB first 10 TB](https://www.digitalocean.com/resources/articles/aws-egress-costs) | — | Allowance official; rate secondary. Asia rates not confirmed |
| [OVHcloud](https://www.ovhcloud.com/en/vps/) | Not confirmed | "Unlimited traffic" at 500 Mbps | None stated | $4.54/mo | Footnote unread; APAC limits unknown. **Don't plan on this** |
| [iroh services](https://www.iroh.computer/pricing) (managed relay) | Pro, shared | 100 GB | $0.09/GB; 5 MB/s limit | $19/mo | Official |
| [iroh services](https://www.iroh.computer/pricing) | Dedicated | 250 GB | $0.09/GB | $218/mo per region | Official |

**Effective cost if a bundle is fully used:** Hetzner EU ≈ $0.0004/GB (€6.49 over 20 TB, assuming that plan has the 20 TB; verify). DigitalOcean $0.006–$0.008/GiB.

**Region pick (recommendation):** Hetzner in the EU, a low-cost host in the US, and a flat-rate provider in APAC. Fly and AWS are too dear for streaming.

## 2. What a stream uses

Plain arithmetic, not an estimate.

| Bitrate | Example (estimate) | GB per hour | Hours in 100 GB |
|---|---|---|---|
| 2 Mbps | Low quality | 0.9 | 111 |
| 5 Mbps | Good 1080p | 2.25 | 44 |
| 8 Mbps | Proposed guest cap ([DR-40](../../product/00-product-plan.md#125-experience-and-server-journey-questions), open) | 3.6 | 28 |
| 25 Mbps | 4K | 11.25 | 9 |

Add relay overhead of roughly 5% (estimate; measure it).

## 3. Free allowance options

All **Draft, awaits Sean**.
[plans/08 §6.3](../../plans/08-cloud-services.md#63-cost-model-relay-at-cost) proposes "one 1080p stream at a time". That sets a speed, not a monthly amount, so it can't bound cost alone.

| Option | Hours at 8 Mbps | Our cost if fully used, EU / US / APAC | Feel |
|---|---|---|---|
| 50 GB | 14 | $0.06 / $0.25 / $0.50 | A few films |
| **100 GB (recommended)** | **28** | **$0.12 / $0.50 / $1.00** | About an hour a day |
| 200 GB | 56 | $0.24 / $1.00 / $2.00 | Heavy family use |

**Why 100 GB.** It covers ordinary remote use, costs at most about $12 a year per fully using home at APAC rates, and one $40-a-year supporter ([assumed price](../../product/00-product-plan.md#125-experience-and-server-journey-questions)) would cover about three such homes.

**For comparison:** a [2020 forum post](https://forums.plex.tv/t/need-help-understanding-plex-relay/587558) summarising a Plex support article gives relay caps of 1 Mbps free and 2 Mbps with Plex Pass. That is secondhand and old; verify.

### After the allowance

| Option | For | Against |
|---|---|---|
| A. Stop relay; [experience/05 §S4](../../experience/05-roles-and-server-journeys.md#s4-remote-access) wording | Simple; cost is bounded | Relay-only homes lose remote access. Reads as a paywall |
| **B. Slow to 2 Mbps, then stop at 300 GB (recommended)** | Keeps "you can always reach your media" | Costs up to $3 per home per month at APAC rates. Needs metering at the speed cap |
| C. Unlimited at 2 Mbps | Cleanest promise | Worst case is 648 GB per stream-month, and it invites abuse |

Then the owner can run their own relay ([CLD-044](../../backlog/cloud.md#cld-e05--relay), free) or buy more.

## 4. Fleet cost scenarios

**These are estimates.** Nobody has measured our share of relay use.

Two inputs:
- **Share of homes needing relay.** iroh's documentation says [roughly 9 in 10 conditions allow a direct connection](https://docs.iroh.computer/concepts/relays), but an [iroh issue report](https://github.com/n0-computer/iroh/issues/2317) saw much worse. A [study of libp2p](https://arxiv.org/pdf/2510.27500), a different system, measured 70% ± 7.1% for hole punching. Browser guests can't hole-punch at all. So I use **10% to 30%**.
- **Use per relaying home:** 30 GB to 60 GB a month.

| Linked servers | Low case (10%, 30 GB) | Monthly bandwidth, $0.0012–$0.01/GB | High case (30%, 60 GB) | Monthly bandwidth, $0.0012–$0.01/GB |
|---|---|---|---|---|
| 1,000 | 3 TB | $4–$30 | 18 TB | $22–$180 |
| 10,000 | 30 TB | $36–$300 | 180 TB | $216–$1,800 |
| 100,000 | 300 TB | $360–$3,000 | 1,800 TB | $2,160–$18,000 |

**Fixed floor (estimate):** about $8 a month for one EU server, and about $20 a month for three regions at the cheapest plans. Add a backup server and monitoring.
Real capacity per server is unknown. One 1 Gbps port carries about 125 streams at 8 Mbps at most, and CPU may limit it sooner. [CLD-045](../../backlog/cloud.md#cld-e05--relay) must test this.

**Conflict.** The free allowance has a real cost, and there are no funds now ([DR-48](../../product/00-product-plan.md#120-decision-log)). [DR-02](../../product/00-product-plan.md#120-decision-log) says relay "at cost" and doesn't mention free. [CLD-043](../../backlog/cloud.md#cld-e05--relay) and [plans/08 §6.3](../../plans/08-cloud-services.md#63-cost-model-relay-at-cost) do. Sean should confirm a free allowance is intended.

## 5. At-cost pricing

**Proposed (Draft, awaits Sean):** prepaid packs, not a meter.
Card fees are [2.9% + 30¢](https://stripe.com/pricing) on domestic US cards, which would eat small monthly bills.

| Pack | After fees | GB at $0.01/GB | Hours at 8 Mbps |
|---|---|---|---|
| $5 | $4.56 | About 455 | 126 |
| $10 | $9.41 | About 940 | 261 |
| $20 | $19.12 | About 1,910 | 531 |

These figures cover bandwidth only. A published at-cost rate should also include server rent, spare capacity and support tools, so the price must wait for measurements.
**Recommendation:** publish the formula, the inputs and the result together, and review them twice a year.
Selling needs a legal entity ([DR-03](../../product/00-product-plan.md#121-seans-original-five-plans00-3)), and store rules apply if bought through an app ([DR-49](../../product/00-product-plan.md#125-experience-and-server-journey-questions)). Sell only on the web at first.

## 6. Decisions for Sean

| # | Question | Recommendation |
|---|---|---|
| 1 | Is there a free relay allowance at all? | Yes |
| 2 | Size? | 100 GB a month per household, up to 8 Mbps |
| 3 | After the allowance? | Slow to 2 Mbps, hard stop at 300 GB |
| 4 | What's the budget ceiling while there are no funds? If usage passes it, what gives? | Set one, such as $50 a month. On breach, tighten only new-month allowances, with notice, and never without saying so |
| 5 | At-cost format? | Prepaid packs on the web, not at alpha |
| 6 | Is 4K allowed on the free relay? | No. Above 8 Mbps uses direct, peer-to-peer or a paid or self-hosted relay |

## 7. Limits of this estimate

- **No relay ran for this.** [spikes/remote-iroh](../../spikes/) exists in the working tree but wasn't used, since it's another session's unfinished work.
- **Hetzner's own rates** for the US and Singapore need checking in its console.
- **Provider terms** weren't checked for video relaying. Sustained high use can break "fair use" on low-cost hosts.
- **Currency:** I used Hetzner's own €1 = $1.20 conversion.
- **Tax** is excluded from all prices.

## Sources

Linked inline above. Provider pages: [Hetzner traffic](https://docs.hetzner.com/robot/general/traffic/), [Hetzner Cloud](https://www.hetzner.com/cloud/), [DigitalOcean bandwidth](https://docs.digitalocean.com/platform/billing/bandwidth/), [Vultr overage](https://docs.vultr.com/support/platform/billing/what-is-the-bandwidth-overage-rate), [Fly.io pricing](https://docs.fly.io/about/pricing), [iroh pricing](https://www.iroh.computer/pricing), [OVHcloud VPS](https://www.ovhcloud.com/en/vps/), [AWS EC2 pricing](https://aws.amazon.com/ec2/pricing/on-demand/).

## Proposed tickets

IDs are placeholders.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CLD-NEW-j | Slow lane after the free relay allowance | feature | P0 | 2 | S | CLD-041 | D9, D11, charter | After the allowance a stream continues at the lower speed with a clear message; stops only at the hard ceiling (test). |
| CLD-NEW-k | Measure relay throughput per server and per region early | test | P0 | 2 | S | CLD-040 | D11 | Report gives streams per server and real cost per GB, before the allowance is published. Brings part of CLD-045 forward. |
