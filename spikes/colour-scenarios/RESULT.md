# Colour scenarios: which mistakes show the wrong colours

_Status: **spike, not product code.** It answers Sean's request: "Let's make sure to test to figure out what scenarios present the wrong colors." No TV was used, so nothing here says what a real TV shows._
_Run 2026-11-04 on this Mac, macOS 26.5.2, Xcode 26.1.1. Static LGPL FFmpeg 9.0.2, dovi_tool 2.3.4, MKVToolNix 103.0. Homebrew's GPL FFmpeg only encoded test clips. Standard-library Python. Raw output: [results/](results/). Picture of every row: [contact-sheet.png](results/contact-sheet.png), [contact-sheet-tonemap.png](results/contact-sheet-tonemap.png). The sheets are previews on an SDR image, not colour-accurate._

## The short answer

- **The worst mistake is showing a profile 5 base layer as if it were normal video.** Profile 5 is the Dolby Vision type with no HDR10-compatible picture inside. Hues land about 75° off: skin goes purple and blue sky goes green. It scored ΔE ITP 154 to 168 (a colour-difference score where about 1 is just noticeable), about as bad as swapping red, green and blue (171). This also happened for real: macOS and our FFmpeg build both hand over those wrong colours.
- **Sending HDR10 to a screen that can't take it is the second big risk.** If nothing in the chain converts, the picture is flat and washed out: colour falls to 39% and hue moves 11°. **So it isn't safe to send HDR10 blind, and the working call should change.**
- **HLG is milder.** HLG is the other HDR brightness code, made for broadcast. Sent to an SDR screen it looks normal but less saturated, and it still fails the visibility test. It's survivable, but not "made to look right".
- **The profile 5 claim is half true.** The raw base layer does show wrong colours. But once profile 5 is correctly converted, a wrong guess about the screen looks the same as with HDR10. And sending SDR doesn't rescue it: without the reshaping step, the SDR version has the same wrong hues. **That reshaping step doesn't exist in our FFmpeg build.**
- **A second trap sits in the tone-map.** Tone-mapping squeezes HDR into SDR. FFmpeg's `scale` filter clips everything above about 203 nits to white unless told otherwise, and our build has no video encoder at all.
- **Subtitles and UI need one tested step.** Writing SDR values straight into a PQ layer makes them blaze. PQ is the HDR10 brightness code.

**Words used.**

- **Base layer:** the main video stream a plain decoder sees.
- **RPU:** Dolby Vision's per-frame data.
- **Reshaping:** undoing the curves a Dolby Vision encoder applied, using the RPU.
- **BT.709 and BT.2020:** the standard and the wide colour ranges. P3 sits between them.
- **ST 2086 and MaxCLL:** metadata saying how bright the master and content are.
- **ICtCp and IPT:** colour spaces that split brightness from colour.
- **Nits:** a unit of screen brightness.

## Direct answers

### (a) Is the profile 5 claim true?

**Half true.** The claim is that a wrong guess shows wrong colours, so profile 5 goes to SDR.

| Part of the claim | Finding | Evidence |
|---|---|---|
| Raw base layer shown as PQ shows wrong colours | **True, and the worst case here.** ΔE ITP 154 to 168 across narrow, full and modelled reshaping | Arithmetic, then seen on macOS: real frames match the prediction to 0.14 |
| A wrong guess about the *screen* is special to profile 5 | **False.** A correctly converted P5 on an SDR screen scores 58.8. Plain HDR10 scores 58.9 | Arithmetic, rows 1i and 3a |
| Tone-mapping to SDR is the safe route | **Only with reshaping.** Row 1j passes at 0.2. Without reshaping the real route scores 106, hues about 85° off | Row 1j is arithmetic. O3 is a real clip through the real LGPL decoder and filter |

So the engine's reason holds for the raw base layer, and doesn't explain why P5 and HDR10 get different rules on an unknown screen. Both should follow one rule, and P5 additionally needs a converter. Mutant `P5HasBaseLayer` is right to count as a wrong answer.

**What's approximated.** No real profile 5 file was used.

- **Exact, from a stock RPU written by dovi_tool.** The RPU is the Dolby Vision per-frame data. Its two matrices match the published IPT inverse (Ebner and Fairchild 1998) and a 2% crosstalk mix.
- **Approximated: XYZ to LMS.** I used the Hunt-Pointer-Estevez D65 matrix from the same paper, because the RPU doesn't carry one.
- **Approximated: reshaping.** Real titles carry per-scene curves. I modelled a power on I and a gain on P and T, in the form Dolby's public papers describe, at 0.9 and 1.1 and gain 1.3. Real values vary by title. The hue finding held at every setting. Brightness and saturation moved.
- **Not a measurement of the look.** Purple skin and green sky match how this fault is widely described, but no real title was compared.

### (b) Is it safe to send HDR10 and HLG when the screen's HDR support is unknown?

**HDR10: no. HLG: not invisible, but acceptable.** Here's what each guess costs. "Everyday colours" means skin and ColorChecker patches after the best single brightness change, which separates colour faults from plain level differences.

| You send | The screen really is | ΔE ITP mean | Everyday colours | Colour left, hue shift | In plain terms |
|---|---|---|---|---|---|
| HDR10 | HDR, signalled | 0.4 | 0.6 | 100%, 0° | Correct |
| HDR10 | SDR, and the system converts | macOS only: 30.7 | 3.4 | Keeps colour | Fine. Differences are in highlights |
| **HDR10** | **SDR, and nothing converts** | **58.9** (ΔE2000 18.3) | **37.2** | **39%, 11°** | **Washed out and flat. The fault in question** |
| SDR tone-map | SDR | 0.2 | 0.3 | 100%, 0° | Correct |
| SDR tone-map | HDR, system shows SDR at 203 nits | 67.4 | **3.4** | **100%, 0°** | Colours right. Highlights lost: top white is 203 nits, not 1,000 |
| HLG | HLG | 0.2 | 0.3 | 100%, 0° | Correct |
| HLG | SDR BT.709 | 41.0 (ΔE2000 12.6) | 15.1 | 77%, 9° | Looks normal, less saturated, a little dark |
| HLG | PQ-only TV that stays in SDR | 97.5 | 10.1 | 101%, 2° | Colours fine, far less bright |
| HLG | Chain forces PQ and reads HLG as PQ | 67.9 | 64.0 | 203%, 4° | Far too bright. Needs a chain or code bug, not just an unknown screen |

Raw ΔE ITP makes the SDR fallback look as bad as washed-out HDR10, because it counts lost highlights as heavily as wrong colour. So the mean alone can't settle this. The split can: SDR's loss is range, and HDR10's loss is colour.

**Proposed rule for an Unknown screen. This is a product trade-off for Sean, because it gives up HDR on some screens that could do it.**

| Source | Chain known to convert for SDR screens | Chain not known |
|---|---|---|
| HDR10, HDR10+, DV 8.1 or 7 base layer | Send it | **Tone-map to SDR, on the client if it can, otherwise the server** |
| HLG, DV 8.4 base layer | Send it | Send HLG. Convert primaries if the client can |
| DV profile 5 | Convert with reshaping, then send | Convert with reshaping, tone-map to SDR. **Never the raw base layer.** With no converter, fail plainly |
| No converter or encoder available | – | Send HDR10 and keep the `CAPS.ASSUMED` reason, or fail for P5 |

- "Known to convert" should be a new per-platform fact, and it should stay Unknown until the device checklist has passed on that platform.
- Golden rows like `H-HDR10, unknown-everything` would change from direct play to tone-mapping. In the [device profiles](../../core/crates/decision/tests/common/devices.rs), Chromecast with Google TV is marked Unknown for HDR, so it would be affected.
- The bigger gain is having fewer Unknown screens. A setting saying "this screen does HDR" stays quiet in line with [DR-55](../../product/00-product-plan.md#120-decision-log).

### (c) What should the conformance checks be, and what must wait for a device?

**Can run in CI now, with no hardware:**

1. The maths matches published values: PQ, HLG, ICtCp, BT.2087 and CIEDE2000.
2. Every scenario keeps its verdict, and the controls behave.
3. The real filter route: a known curve stays within limits, and known traps still fail.
4. Tags and metadata survive every remux and re-encode: primaries, transfer, matrix, range, ST 2086 and MaxCLL. Not built yet.
5. Engine golden rules: Unknown never gives raw P5, and HDR10 follows the new rule. Not built yet.
6. A P5 converter test with non-identity curves. Rows 1f, 1g and 1h must fail, so the test can catch a shortcut. Not built yet, because the converter doesn't exist.
7. macOS change detectors on a Mac runner. They fail if Apple changes what the video output returns.

**Must wait for a device:** what any real screen does. That covers HDMI signalling, mode switching, TV tone-mapping and metadata use, what real SoCs do with an unknown path, real Dolby Vision rendering, range over HDMI, and overlays through real compositors. See the [checklist](#device-checklist-one-page).

## How this was measured

**Test patterns, in linear light.** All generated by [content.py](content.py).

- 24 skin and ColorChecker patches, 6 of the skin tones chosen by hand across a range of depths. They're anchored so sRGB white would be 203 nits, the BT.2408 HDR reference white.
- 24 saturated BT.2020 and P3 colours.
- A greyscale ramp from 0.1 to 4,000 nits.
- 8 highlights, such as a flame and neon signs.
- A small made-up scene, 64 by 36 pixels.
- Separate SDR and HLG versions. HLG can't hold everything, so that content is first limited to what the HLG signal can carry.

**Each scenario** is a source signal coded to real integer codes, what the decoder or engine does, and what the display assumes. Comparison is against the correct picture *for that display*:

- **HDR panel:** BT.2390 roll-off to 1,000 nits, on an ideal BT.2020 panel.
- **SDR panel:** my reference tone-map. BT.2390 roll-off in ICtCp with 203 nits as SDR white, then BT.709 by desaturating. It isn't the only fair picture: see [the fallback table](#not-faults-the-cost-of-a-fallback).

**The numbers.**

- **ΔE ITP** (BT.2124) measures the colour difference in actual light. About 1 is a just-noticeable step in the most sensitive side-by-side conditions. All rows use it, so they can be compared.
- **ΔE2000** is given as well for SDR rows.
- **"Everyday colours matched"** is my addition, the best-brightness view above.
- A display black of 0.005 nits on HDR and 0.05 on SDR is added to both pictures, so near-black doesn't dominate.

**Pass or fail.** These bands were set before the first run. The verdict column uses ΔE ITP, and ΔE2000 is shown alongside for SDR rows, where the same pass numbers would apply.

| Band | Rule, ΔE ITP over all patches |
|---|---|
| Pass | Mean ≤ 1 and worst patch ≤ 3 |
| Fail: subtle | Mean under 5 |
| Fail: visible | Mean under 15 |
| Fail: obvious | Mean under 40 |
| Fail: severe | Mean 40 or more |

The pass line follows BT.2124's scale. **The upper bands are my own, to rank things. No standard says what a viewer notices at home without a reference.** The saturated and highlight patches push means up, so read the everyday column as well.

**Ranking** is the average of the raw mean and the mean after the best brightness match. So brightness counts, and it doesn't count double against a colour fault. This is a judgement call.

### Arithmetic or observed

| Kind | What it covers |
|---|---|
| **Arithmetic** | Every numbered scenario: a calculation of what a pipeline would do. No video runs |
| **Real filter, arithmetic on its output** | Scenario 6 routes, and O3. Real LGPL FFmpeg libraries read and write the pixels. The score is then computed, assuming an ideal BT.1886 screen |
| **Observed, macOS** | Scenario 9: real decode through `AVPlayerItemVideoOutput`, with no window. Real pixels and tags from this Mac. No screen was involved |

### Do the sums hold up?

[check_maths.py](check_maths.py) passes 47 of 47 against published values, including PQ 0.5081 at 100 nits, 0.7518 at 1,000 nits, 10-bit codes 520 and 769, BT.2087's matrix, HLG 75% = 203 nits, and six CIEDE2000 pairs from Sharma, Wu and Dalal. The BT.2446 anchor check comes from working the formula by hand, not from a published table.

The model also agrees with the observations where they overlap. Real macOS output for tag-stripped HDR10 scores 58.8 against the model's 58.9. Untagged 360p SDR scores 4.8 against 4.9.

| ID | Control | Expected | ΔE ITP mean / worst | Result |
|---|---|---|---|---|
| C1 | HDR10 on an ideal 4,000-nit PQ display | pass | 0.52 / 2.6 | pass |
| C2 | HDR10, right metadata, 1,000-nit TV, BT.2390 roll-off | pass | 0.41 / 1.2 | pass |
| C3 | SDR BT.709 on an SDR screen | pass | 0.53 / 1.2 | pass |
| C4 | HLG on a 1,000-nit HLG display | pass | 0.21 / 0.6 | pass |
| C5 | Profile 5 correctly reshaped, stock metadata, HDR display | pass | 0.23 / 0.5 | pass |
| C6 | Profile 5, reshaping modelled and undone, HDR display | pass | 0.19 / 0.4 | pass |
| C7 | Sensitivity: 1% too bright | pass | 0.69 / 0.8 | pass |
| C8 | Known wrong: R, G and B swapped | fail | 170.85 / 548.6 | fail: severe |
| C9 | Known wrong: everything one stop too dark | fail | 46.98 / 54.2 | fail: severe |
| 7g | UI correctly mapped to 203 nits, then through TV roll-off | pass | 0.00 / 0.0 | pass |
| 8c | Display in HDR, SDR converted properly to 203-nit PQ | pass | 0.76 / 1.7 | pass |

Three controls changed after their first run, and these are the reasons. C4 first failed because some patches were beyond what HLG can carry, so HLG content now starts within its range. C6 first failed because a chroma gain of 1.5 or more clipped BT.2020 colours, so the sweep stops at 1.3, which doesn't clip. C7 was first 2%, which scored 1.38 and failed, so a 2% brightness change sits right at the pass line. It's now 1%.

## Ranked: every scenario, most to least visibly wrong

Rows with identical pipelines are merged. Device check codes refer to the [checklist](#device-checklist-one-page), which also says how real hardware could differ. **Every row could differ on real hardware.**

| # | ID | What goes wrong | When it could happen in our product | Symptom | ΔE ITP: mean / everyday colours matched / worst | ΔE2000 mean | Verdict | Source | What the engine should do | Device check |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | O1 | Real P5 clip through AVPlayerItemVideoOutput, `dvh1` and `hvc1`, asked for PQ | A client reading frames itself, such as a custom renderer, on macOS. | Base layer handed over unreshaped and tagged PQ BT.2020. Matches the model of 1b to 0.14 | 180.5 / 125.7 / 445 | – | fail: severe | observed, macOS | Never treat a frame's PQ tag as proof it's HDR10. Check the DV profile. | D2 |
| 2 | 1c | As 1b with a modelled reshape, I power 1.1, chroma gain 1.3 | A profile 5 stream reaches a decoder that doesn't apply Dolby Vision, on a device or path that plays it as plain HEVC. Also our server if it copied or re-encoded without reshaping. | As 1b, and midtones 0.6 stops dark | 166.7 / 149.7 / 412 | – | fail: severe | arithmetic | Never send profile 5 to anything but a confirmed DV path. Keep Mutant::P5HasBaseLayer failing in golden tests. | D2 |
| 3 | 1d | As 1b with a modelled reshape, I power 0.9, chroma gain 1.3 | A profile 5 stream reaches a decoder that doesn't apply Dolby Vision, on a device or path that plays it as plain HEVC. Also our server if it copied or re-encoded without reshaping. | As 1b, and midtones 0.6 stops bright | 168.4 / 139.5 / 378 | – | fail: severe | arithmetic | Never send profile 5 to anything but a confirmed DV path. Keep Mutant::P5HasBaseLayer failing in golden tests. | D2 |
| 4 | 1a | P5 base layer read as narrow PQ BT.2020, no reshaping | A profile 5 stream reaches a decoder that doesn't apply Dolby Vision, on a device or path that plays it as plain HEVC. Also our server if it copied or re-encoded without reshaping. | Skin purple, blue sky green, green goes orange. Greys near right but shadows crushed | 161.1 / 135.9 / 410 | – | fail: severe | arithmetic | Never send profile 5 to anything but a confirmed DV path. Keep Mutant::P5HasBaseLayer failing in golden tests. | D2 |
| 5 | 1b | P5 base layer read as full-range PQ BT.2020, no reshaping | A profile 5 stream reaches a decoder that doesn't apply Dolby Vision, on a device or path that plays it as plain HEVC. Also our server if it copied or re-encoded without reshaping. | Skin purple, blue sky green, green goes orange. Hues about 75° off, greys almost right | 154.0 / 125.5 / 408 | – | fail: severe | arithmetic | Never send profile 5 to anything but a confirmed DV path. Keep Mutant::P5HasBaseLayer failing in golden tests. | D2 |
| 6 | S6 | swscale perceptual with `flags=unstable` | A server tone-map built on this FFmpeg build. | Broken output on this build: hues about 105° off, green greys | 123.5 / 104.6 / 276 | 44.5 | fail: severe | real filter, arithmetic on its output | See the tone-map section. | D3 |
| 7 | O2 | Same clip, asked for BT.709 | Same. | macOS tone-maps the unreshaped picture. Hues about 85° off the source | 105.8 / 99.1 / 240 | – | fail: severe | observed, macOS | As O1. | D2 |
| 8 | O3 | Real P5 clip, LGPL decoder, swscale tone-map to SDR | Our server's P5 route if built only from this FFmpeg build. | Decoder attaches DV data but doesn't apply it, so hues stay about 85° off. **SDR doesn't rescue P5** | 106.1 / 96.9 / 239 | 36.3 | fail: severe | real filter, arithmetic on its output | ServerToneMap for P5 needs a reshaping step that doesn't exist yet. | D3 |
| 9 | 1h | Reshaped, but read with BT.2100 ICtCp matrices | Our converter treats IPT as ICtCp, an easy mistake. | Hues about 75° off | 98.7 / 64.7 / 305 | – | fail: severe | arithmetic | Use the RPU's own matrices, not ICtCp. | D3 |
| 10 | 7a | SDR UI code values written straight into a PQ layer | Subtitles and player controls over HDR, where our code composites: mpv's on-screen layer, Android surface overlays, burn-in. | Subtitles and UI blazing at near-peak. Colours oversaturated | 140.5 / 54.4 / 215 | – | fail: severe | arithmetic | All UI goes through one 'SDR to display' step. Test it with a pixel readback. | D12 |
| 11 | 5l | Untagged 10-bit SDR assumed HDR10 | A player that treats 10-bit as meaning HDR. | As 5d | 118.8 / 90.2 / 241 | – | fail: severe | arithmetic | Never infer HDR from bit depth. Keep the current default for files with no HDR evidence. | D9 |
| 12 | 5d | SDR gamma treated as PQ, BT.2020, TV in HDR mode | SDR frames tagged as HDR, or display stuck in HDR mode. | Far too bright and contrasty, oversaturated, whites blown out | 118.8 / 89.4 / 239 | – | fail: severe | arithmetic | Never tag SDR as HDR. See 8b. | D10 |
| 13 | 8b | Display in HDR while SDR frames arrive, no conversion | Video ends or a trailer starts, and the display doesn't return to SDR. | Far too bright and contrasty, oversaturated, whites blown out | 108.5 / 57.3 / 220 | – | fail: severe | arithmetic | Switch mode back before SDR frames, or convert them. | D10 |
| 14 | 1e | P5 base layer read as BT.709 SDR on an SDR screen | A profile 5 stream reaches a decoder that doesn't apply Dolby Vision, on a device or path that plays it as plain HEVC. Also our server if it copied or re-encoded without reshaping. | Hues about 80° off, as 1b, and 0.7 stops dark | 80.1 / 67.0 / 183 | 31.2 | fail: severe | arithmetic | Never send profile 5 to anything but a confirmed DV path. Keep Mutant::P5HasBaseLayer failing in golden tests. | D2 |
| 15 | 7e | Scrim and text blended in PQ code values, not linear light | Subtitles and player controls over HDR, where our code composites: mpv's on-screen layer, Android surface overlays, burn-in. A shader blending in the wrong space. | Scrim lets far too little through: 500 nits under a 50% scrim shows as 25 | 74.6 / – / 216 | – | fail: severe | arithmetic | Blend in linear light, or the platform's blend space, and test with scrim patches. | D12 |
| 16 | 7f | SDR UI code values written straight into an HLG layer | Subtitles and player controls over HDR, where our code composites: mpv's on-screen layer, Android surface overlays, burn-in. HLG video. | UI blazing: SDR white reaches near the 1,000-nit peak | 84.0 / 49.7 / 123 | – | fail: severe | arithmetic | SDR white goes to HLG 75%. | D12 |
| 17 | 7c | SDR white stretched to the panel peak, 1,000 nits | Subtitles and player controls over HDR, where our code composites: mpv's on-screen layer, Android surface overlays, burn-in. | White text at 1,000 nits, 2.3 stops too bright. Dazzling in dark scenes | 119.1 / 2.5 / 123 | – | fail: severe | arithmetic | Never scale UI by display peak. | D12 |
| 18 | 4c | HLG read as PQ on a PQ-only path | A chain that forces PQ mode and drops the HLG flag, or a mistaken 'HDR is PQ' shortcut in our code. | Bright parts far too bright, shadows crushed, oversaturated | 67.9 / 64.0 / 142 | – | fail: severe | arithmetic | Test our own code path. Convert HLG to PQ rather than relabel it. | D5 |
| 19 | 5c | PQ treated as SDR gamma, primaries still BT.2020 | Transfer tag lost, on a wide-gamut screen. | Washed out and flat, hue about right | 63.9 / 29.5 / 248 | 17.8 | fail: severe | arithmetic | See 5k for the rule on missing tags. | D1 |
| 20 | 3j | 1,000-nit HDR10 master on an SDR BT.709 screen, no tone-map | As 3a. The more common master, for comparison with HLG rows. | As 3a, slightly worse: chroma 39%, hue 11° off | 65.6 / 39.2 / 203 | 20.5 | fail: severe | arithmetic | Don't send PQ blind unless the platform is known to convert or the screen said yes. | D1 |
| 21 | T-naive | Convert to linear with swscale, then `tonemap=hable` | A server tone-map built on this FFmpeg build. | Highlights already clipped before tonemap sees them. Dark | 78.6 / 6.4 / 190 | 23.5 | fail: severe | real filter, arithmetic on its output | See the tone-map section. | D3 |
| 22 | O6 | HLG asked for BT.709: Apple's own conversion vs our reference | As O5, HLG. | About a stop darker than our reference (203 shows as 30 nits). Colours right after brightness match | 60.3 / 10.7 / 194 | – | fail: severe | observed, macOS | Shows how wide the fair range for HLG on SDR is. | D6 |
| 23 | 4a | HLG on an SDR BT.2020-aware screen, no conversion | Unknown screen, send HLG, it's SDR but reads BT.2020 correctly (few do). | Picture looks normal, about 0.3 stops dark. Worst figures come from BT.2020 colours an ideal screen would show | 53.5 / 9.3 / 265 | 12.7 | fail: severe | arithmetic | Acceptable. This is HLG's designed fallback. | D6 |
| 24 | 3b | As 3a, and the screen also uses the BT.709 matrix | As 3a, with YCbCr passed through to the screen. | As 3a | 59.0 / 37.2 / 189 | 18.4 | fail: severe | arithmetic | Don't send PQ blind unless the platform is known to convert or the screen said yes. | D1 |
| 25 | 5k | Untagged HDR10 assumed SDR BT.709, our current default | A PQ file missing colour tags. core-mediainfo reads anything but PQ or HLG as SDR. | As 3a | 59.0 / 37.2 / 189 | 18.4 | fail: severe | arithmetic | If tags are missing and ST 2086 or MaxCLL is present, treat as PQ. Log it. | D9 |
| 26 | 3a, 8a, 1i | HDR10 code values on an SDR BT.709 screen, no tone-map, no signal | Unknown screen, guess HDR, guess wrong, and nothing in the chain converts. | Washed out: flat and dim. Everyday chroma 39%, hue 11° off, 4,000 nits shows as 78 | 58.9 / 37.2 / 191 | 18.3 | fail: severe | arithmetic | Don't send PQ blind unless the platform is known to convert or the screen said yes. | D1 |
| 27 | O4 | HDR10 with transfer tag missing, ST 2086 present, asked for BT.709 | A badly tagged file on macOS. | macOS calls it not HDR and passes the values through. Washed out, matching the model of 3a | 58.8 / 37.2 / 191 | – | fail: severe | observed, macOS | See 5k. | D9 |
| 28 | 4b | HLG on an SDR P3 phone or laptop panel, read as gamma | A wide-colour SDR screen with no BT.2020 handling. | Looks normal, slightly dark, slight hue shift | 45.2 / 10.3 / 226 | 12.7 | fail: severe | arithmetic | Convert primaries. | D6 |
| 29 | S1 | swscale perceptual intent with ST 2086 | A server tone-map built on this FFmpeg build. | Dim, 203 nits shows as 31. Keeps colour. Hue p90 12° | 51.9 / 5.3 / 183 | 14.9 | fail: severe | real filter, arithmetic on its output | See the tone-map section. | D3 |
| 30 | 2e | Profile 8.4 or HLG on an SDR BT.709 screen, no conversion | Engine's Picture::HlgAsSdr when the path ignores BT.2020. | Looks normal but less saturated: chroma 77%, hue 9° off, slightly dark | 41.0 / 15.1 / 194 | 12.6 | fail: severe | arithmetic | Convert primaries at least. Don't call this the correct picture. | D6 |
| 31 | 6b | Hable on each of R, G, B, then BT.709 clip, vs reference | Simple per-channel server tone-map. | Dimmer, saturated highlights shift hue | 43.1 / 6.1 / 184 | 12.4 | fail: severe | arithmetic | See section on tone-map operators. | D3 |
| 32 | 5a | BT.2020 treated as BT.709 primaries, HDR10 on HDR TV | Primaries tag lost or ignored, on a TV or by us in HLS. | Undersaturated, chroma 72% | 30.9 / 18.3 / 96 | – | fail: obvious | arithmetic | Golden test: output tags equal input tags on every path. | D9 |
| 33 | O5 | HDR10 asked for BT.709: Apple's own tone-map vs our reference | macOS converting for an SDR target, in the video output path. | Skin and everyday colours close to the reference. Keeps colour in highlights, clips above about 1,000 nits | 30.7 / 3.4 / 184 | – | fail: obvious | observed, macOS | Trust this path once tested on an SDR Mac screen. | D3 |
| 34 | S3 | swscale default intent, the setting you get if you don't choose | A server tone-map built on this FFmpeg build. | Everything above about 203 nits clips to white. Midtones fine | 27.4 / 5.9 / 162 | 8.2 | fail: obvious | real filter, arithmetic on its output | See the tone-map section. | D3 |
| 35 | T-hable | `tonemap=hable`, default desat=2, fed correct linear light | A server tone-map built on this FFmpeg build. | Saturated highlights turn white or pastel: hue p90 25° | 27.3 / 8.7 / 100 | 9.1 | fail: obvious | real filter, arithmetic on its output | See the tone-map section. | D3 |
| 36 | 7b | SDR white shown at 100 nits on PQ, not 203 | Subtitles and player controls over HDR, where our code composites: mpv's on-screen layer, Android surface overlays, burn-in. | UI one stop dimmer than it should be next to the video. Colours right | 49.3 / 1.1 / 52 | – | fail: severe | arithmetic | Anchor at 203 nits (BT.2408), or the platform's reference white. | D12 |
| 37 | 5b | BT.709 treated as BT.2020, SDR on a wide-gamut screen | Wrong tag on SDR, or a compositor that skips the conversion. | Oversaturated, chroma 150% | 24.0 / 27.1 / 83 | 5.2 | fail: obvious | arithmetic | Convert or tag properly. Same test as 5a. | D9 |
| 38 | 7d | UI BT.709 colours not converted to BT.2020 (right brightness) | Subtitles and player controls over HDR, where our code composites: mpv's on-screen layer, Android surface overlays, burn-in. | UI colours oversaturated. Grey and white right | 23.4 / 23.4 / 73 | – | fail: obvious | arithmetic | Same one step as 7a. | D12 |
| 39 | 8d | Display in HDR, SDR at 100 nits absolute instead of 203 | A converter using 100 nits as SDR white. | SDR content one stop dim against HDR. Colours right | 43.8 / 1.0 / 52 | – | fail: severe | arithmetic | Anchor at 203 nits. | D10 |
| 40 | 1f | IPT matrix applied, RPU curves skipped, I power 1.1, gain 1.3 | Our own converter reads the matrix but drops the per-scene curves. | Hues right, oversaturated by 30%, midtones 0.6 stops dark | 23.1 / 20.9 / 63 | – | fail: obvious | arithmetic | A P5 converter must apply RPU curves. Test it with a non-identity RPU. | D3 |
| 41 | 4d | HLG with system gamma 1.0 instead of 1.2 | A display or shader with no HLG system gamma. | Flat look, 0.9 stops bright in midtones | 27.7 / 6.6 / 54 | – | fail: obvious | arithmetic | Client tone-map shaders must apply the BT.2100 gamma. | D5 |
| 42 | 4e | HLG with system gamma 1.4 instead of 1.2 | A display using a gamma for a far brighter panel. | Too contrasty, 0.9 stops dark in midtones | 25.9 / 6.6 / 49 | – | fail: obvious | arithmetic | As 4d. | D5 |
| 43 | 4f | HLG on a 400-nit display using fixed gamma 1.2, not 1.03 | A client shader hard-codes gamma 1.2. | Too contrasty, 0.6 stops dark in midtones | 20.9 / 5.3 / 40 | – | fail: obvious | arithmetic | Use the formula with the real panel peak. | D5 |
| 44 | 5g | Limited range read as full, HDR10 | As 5e on HDR. | Raised blacks, lower contrast | 14.8 / 9.8 / 38 | – | fail: visible | arithmetic | As 5e. | D11 |
| 45 | 5h | Full range read as limited, HDR10 | As 5f on HDR. SRV-002 saw ExoPlayer report 'Full range' on a limited stream. | Crushed shadows, whites too bright | 12.2 / 11.3 / 38 | – | fail: visible | arithmetic | As 5e. Check what ExoPlayer really does on a device. | D11 |
| 46 | 5e | Limited range read as full, SDR | Range flag wrong or ignored, common with HDMI RGB and some decoders. | Raised blacks and dull whites, lower contrast | 11.3 / 7.2 / 35 | 2.7 | fail: visible | arithmetic | Golden test on range flags. Pass flags through. | D11 |
| 47 | 5f | Full range read as limited, SDR | A full-range source, like a screen recording, read as limited. | Crushed shadows and blown whites | 9.5 / 7.8 / 35 | 2.2 | fail: visible | arithmetic | As 5e. | D11 |
| 48 | 1g | Reshaped, but the 2% crosstalk mix not undone | Our converter takes a shortcut. | Saturated colours drift. Everyday colours just visible | 9.0 / 4.1 / 40 | – | fail: visible | arithmetic | Use the RPU's rgb_to_lms values. | D3 |
| 49 | 5n | HDR10 with the BT.709 matrix on an HDR TV | Matrix tag missing, transfer tag right. | Small shift in saturated colours. Greys right | 5.8 / 2.6 / 35 | – | fail: visible | arithmetic | Same test as 5a. | D9 |
| 50 | 5j | BT.601 content decoded with the BT.709 matrix | SD file with missing tag, always decoded as BT.709. | Small shift in saturated colours, greens most. Greys right | 5.4 / 6.7 / 28 | 2.1 | fail: visible | arithmetic | As 5i. | D9 |
| 51 | 5i | BT.709 content decoded with the BT.601 matrix | Missing matrix tag and a size-based guess that picks SD. | Small shift in reds and greens. Greys right | 4.9 / 7.0 / 15 | 1.8 | fail: subtle | arithmetic | Default by height: 720 and up is BT.709, below is BT.601. | D9 |
| 52 | O7 | Untagged 360p SDR, 10-bit, content actually BT.709 | A small file with no tags. macOS picks BT.601 and SMPTE C by size. | Small shift, matches the model of 5i | 4.8 / 6.9 / 15 | – | fail: subtle | observed, macOS | Size-based default, same as the platform. See 5i. | D9 |
| 53 | 3f | 1,000-nit master, metadata says 10,000, 600-nit TV | A default of 10,000 written by an encoder. | Highlights too dim: the brightest grey shows as 479, should be 600 | 4.2 / 0.6 / 28 | – | fail: subtle | arithmetic | Never write a default of 10,000 in our re-encodes. | D7 |
| 54 | 3i | HDR10+ ignored on a 600-nit TV, 800-nit scene, static 4,000 | As 3h on a dimmer TV. | Highlights compressed: the brightest grey shows as 504, should be 600. Rest correct | 2.7 / 0.6 / 19 | – | fail: subtle | arithmetic | As 3h. | D8 |
| 55 | 3c, 3d | HDR10 on a TV that hard-clips at 1,000 nits, no roll-off | A TV in a game mode, or one with dynamic tone-mapping off. | Highlights above 1,000 nits clip. Rest correct | 2.4 / 0.6 / 44 | – | fail: subtle | arithmetic | Nothing the engine can do. Not a bug in our path. | D7 |
| 56 | 3e | 1,000-nit master, metadata says 4,000, 600-nit TV | Wrong metadata in the file, or written by us. | Highlights dimmed a little. Rest correct | 2.1 / 0.6 / 19 | – | fail: subtle | arithmetic | Pass through what the file says. If we write it, measure MaxCLL. | D7 |
| 57 | 3g | 4,000-nit master, metadata missing, 600-nit TV clips above 1,000 | As 3d on a dimmer TV. | Highlights lose detail. Rest correct | 1.6 / 0.6 / 16 | – | fail: subtle | arithmetic | As 3d. | D7 |
| 58 | 3h, 2b | HDR10+ ignored on a 1,000-nit TV, 800-nit scene, static 4,000 | HDR10+ file on a screen or path that only reads static metadata. | Highlight detail compressed. Rest correct | 1.3 / 0.6 / 8 | – | fail: subtle | arithmetic | Fine to send. Note 'HDR10+ not used' in the stream panel. | D8 |
| 59 | 8c | Display in HDR, SDR converted properly to 203-nit PQ | tvOS or Android with the mode locked to HDR, system converts. | Correct | 0.8 / 0.9 / 2 | – | pass | arithmetic | Fine. | D10 |
| 60 | 2d | Profile 8.4 or HLG converted properly to PQ, HDR10 TV | The server or client rewrites HLG to PQ for an HDR10-only screen. | Correct | 0.5 / 0.7 / 2 | – | pass | arithmetic | Use this route for known HDR10-only screens. Today hlg_path sends HLG as SDR there. | D5 |
| 61 | 2a | Profile 8.1 or 7 base layer shown as HDR10, RPU ignored | DV can't reach the screen and the base layer is used. Compared with the HDR10 grade of the same picture. | Correct | 0.4 / 0.6 / 1 | – | pass | arithmetic | Safe. Keep the base-layer rule. The picture is the HDR10 grade, not the DV one. | D4 |
| 62 | 1j | Correctly converted and tone-mapped to SDR, SDR screen | The engine's working call, on a screen that really is SDR. | Correct | 0.2 / 0.3 / 1 | 0.1 | pass | arithmetic | Keep, but only once a real converter exists. | D3 |
| 63 | 4g | HLG properly converted to SDR BT.709 | Known SDR screen, and we convert. | Correct | 0.2 / 0.3 / 0 | 0.1 | pass | arithmetic | The right answer for a known SDR screen. | D6 |
| 64 | 5m | Untagged 10-bit SDR assumed SDR BT.709 | The usual case: re-encoded SDR, often anime. | Correct | 0.1 / 0.2 / 0 | 0.1 | pass | arithmetic | Current default. Correct. | D9 |
| 65 | 7g | UI correctly mapped to 203 nits, then through TV roll-off | The correct path, as a control. | Correct | 0.0 / 0.0 / 0 | – | pass | arithmetic | This is the target. | D12 |

Rows at the bottom pass. For 2a (profile 8.1 or 7 base layer shown as HDR10, RPU ignored) that's only a floor, because it assumes the base layer is a true HDR10 grade. A real profile 7 grade could differ, and the FEL, its full enhancement layer, isn't modelled.

### Not faults: the cost of a fallback

These rows aren't errors, so they aren't ranked with the faults. The everyday column shows why.

| ID | Comparison | ΔE ITP mean | Everyday colours matched | Chroma, everyday | Hue, everyday | Why it isn't a fault |
|---|---|---|---|---|---|---|
| 8e | SDR tone-map on an HDR-capable TV in SDR mode, vs its HDR picture | 104.8 | 4.4 | 0.92 | 0.2° | SDR on a TV that could do HDR, TV in SDR mode. Mostly a level difference plus lost highlights |
| 8f | SDR tone-map shown on HDR TV via correct conversion, 203 anchor | 67.4 | 3.4 | 1.0 | 0.0° | Same, with the system showing SDR at 203 nits. The fair version of the cost |
| 2c | Profile 8.4 HLG base layer, HDR10-only TV stays in SDR mode | 97.5 | 10.1 | 1.01 | 1.6° | HLG read as SDR on a PQ-only TV. Lost range, colours fine |
| 6a | Second standard's SDR picture: BT.2446-1 Method A vs reference | 72.3 | 6.6 | 0.76 | 0.6° | Two published tone-maps compared, 4,000-nit source. BT.2446-A is about 1.75 stops darker here |
| 6c | BT.2446-1 Method A vs reference, 1,000-nit master, its intended peak | 37.8 | 7.0 | 0.84 | 0.4° | Same at 1,000 nits, the peak BT.2446 is written for |

So the gap between two defensible SDR pictures is itself ΔE ITP 38 to 72. macOS's own tone-map sits close to my reference on everyday colours (3.4, midtones nearly identical), which supports the 203-nit anchor. BT.2446-A is much darker. **Below that range, calling a tone-map "wrong" is a matter of taste. So [SRV-077](../../backlog/server.md)'s "matches reference frames within tolerance" needs to name its reference.**

## Scenario 6: our own tone-map

**Operators tested:** FFmpeg's `tonemap` filter with hable, mobius, reinhard, clip, gamma and linear, `scale` with all four intents, and `lut3d` with our own curve. All ran in the LGPL libraries. `zscale` and `libplacebo` aren't in this build. The `colorspace` filter rejects PQ, or misreads it if you tell it PQ is BT.2020 gamma.

| Route | Filter settings | 26 / 203 / 1,000 / 4,000 nits shows as | ΔE ITP mean | ΔE ITP, everyday colours matched | Hue vs source, saturated: median / p90 | Colours turned white, of 31 |
|---|---|---|---|---|---|---|
| L1 | lut3d, our reference curve baked into a 65-point cube | 13 / 62 / 95 / 100 | 1.1 | 1.2 | 8.0° / 15.2° | 6 |
| T-reinhard | tonemap=reinhard, nominal 100 nits, peak 4,000 | 21 / 84 / 99 / 100 | 22.6 | 10.6 | 11.3° / 25.0° | 7 |
| T-hable | tonemap=hable, nominal 100 nits, peak 4,000 | 8 / 64 / 97 / 100 | 27.3 | 8.7 | 12.3° / 25.0° | 7 |
| T-mobius | tonemap=mobius, nominal 100 nits, peak 4,000 | 26 / 91 / 100 / 100 | 30.1 | 10.2 | 11.7° / 25.0° | 7 |
| S3 | swscale, default intent (relative colorimetric) | 13 / 98 / 100 / 100 | 27.4 | 5.9 | 1.2° / 4.5° | 0 |
| S5 | swscale, absolute colorimetric intent | 13 / 98 / 100 / 100 | 27.4 | 5.9 | 1.2° / 4.5° | 0 |
| T-clip | tonemap=clip, nominal 100 nits, peak 4,000 | 26 / 100 / 100 / 100 | 37.2 | 7.8 | 15.2° / 24.7° | 7 |
| T-hable203 | tonemap=hable, nominal 203 nits, peak 4,000 | 4 / 39 / 93 / 100 | 47.3 | 2.3 | 8.4° / 17.0° | 5 |
| T-gamma | tonemap=gamma, nominal 100 nits, peak 4,000 | 6 / 30 / 82 / 100 | 50.0 | 12.9 | 12.8° / 25.0° | 7 |
| T-hable0 | tonemap=hable, desat=0, nominal 100 nits | 8 / 41 / 81 / 100 | 49.0 | 2.9 | 2.4° / 12.3° | 0 |
| S1 | swscale, perceptual intent, ST 2086 says 4,000 | 7 / 32 / 64 / 99 | 51.9 | 5.3 | 6.5° / 12.2° | 0 |
| S2 | swscale, perceptual intent, no mastering metadata | 6 / 30 / 60 / 85 | 55.4 | 4.6 | 7.2° / 12.2° | 0 |
| X1 | colorspace filter told PQ is BT.2020 gamma, BT.709 out | 10 / 27 / 50 / 78 | 55.1 | 29.6 | 3.9° / 14.1° | 0 |
| X2 | setparams relabels PQ as BT.709, nothing converted | 10 / 27 / 50 / 78 | 59.3 | 37.2 | 11.4° / 18.1° | 1 |
| T-naive | scale to linear, then tonemap=hable (highlights already clipped) | 4 / 36 / 37 / 37 | 78.6 | 6.4 | 2.3° / 8.3° | 0 |
| S4 | swscale, saturation intent | 2 / 12 / 38 / 97 | 94.9 | 13.7 | 4.0° / 8.2° | 0 |
| T-linear | tonemap=linear, nominal 100 nits, peak 4,000 | 1 / 12 / 70 / 100 | 105.8 | 16.4 | 12.8° / 25.0° | 8 |
| S6 | swscale, perceptual, flags=unstable | 11 / 37 / 51 / 56 | 123.5 | 104.6 | 103.0° / 152.1° | 4 |
| macOS, for comparison | AVPlayerItemVideoOutput asked for BT.709. Observed, not ours to ship on a server | 13 / 79 / 100 / 100 | 30.7 | 3.4 | 3.7° / 17.0° | 0 |

What this shows:

1. **The default is a trap.** Plain `scale` to BT.709 clips everything above about 203 nits. The `tonemap` filter can't be fed through `scale` either, because `scale` has already clipped. To reach it I had to linearise with `geq`.
2. **`flags=unstable` gave broken colours in this build.** Don't use it.
3. **Default `desat=2` turns saturated highlights white or pastel:** 7 of the 31 colours turned white, and hue p90 was 25°. With `desat=0` none turned white, and hue p90 was 12°.
4. **Missing metadata changes swscale's picture a little.** With no ST 2086, the 4,000-nit grey shows as 85 rather than 99 nits.
5. **`lut3d` is the most controllable LGPL route.** It reproduced our curve to ΔE ITP 1.1 mean, 7 worst. It can't apply per-scene P5 curves unless it's rebuilt per scene.
6. **Whether highlights stay coloured is a look decision.** My reference turns 6 of 31 very bright colours nearly white. macOS and swscale keep them coloured. The "highlight" ΔE scores measure this choice as much as any error. Only a look at real footage on a real screen can settle it.
7. **The server can't output any of this yet.** The LGPL build is configured with `--disable-encoders`, audio only. So I wrote [a small C program](filters/lgpl_filter.c) to read pixels from the libraries. Tone-mapping on a server needs a video encoder, which [SRV-072](../../backlog/server.md) and [SRV-004](../../backlog/server.md) cover and this spike didn't test. GPU tone-mapping, which is what SRV-077 asks for, wasn't tested either.

Suggested acceptance for SRV-077:

- State the reference.
- Midtones within ±0.5 stops of the 203-nit anchor. This is a proposal, to confirm on a device.
- Greys stay distinct up to the source peak.
- Hue p90 under 15° on saturated highlights.
- No route may use the default intent.

No stock operator here meets all of these, so expect to bake our own curve.

## Scenario 7: subtitles and UI

Every row is arithmetic, and the design tokens' accent is a neutral (`#d0d0d0`), so I added sample coloured accents.

- **Correct:** SDR white at 203 nits, BT.709 converted to BT.2020, blended in linear light. macOS does this for video: SDR through its PQ output lands at 203 nits, ΔE ITP 0.86.
- **Worst:** SDR code values written straight into PQ, or stretched to panel peak. Both are dazzling.
- **Easy to miss:** blending a scrim in PQ codes. A 50% scrim over a 1,000-nit highlight shows 25 nits rather than 500.
- **Where it matters:** wherever our code composites, such as mpv's on-screen layer, burn-in, and Android surfaces. A system compositor may do this correctly on its own. That's untested.

## Scenario 8: display mode

Arithmetic. Display stuck in SDR with HDR frames gives the 3a result. Display stuck in HDR with raw SDR frames is worse (ΔE ITP 108) because SDR white reads as near peak. If the system converts SDR correctly, it passes (8c, 0.76). Timing of mode switches wasn't measured.

## Scenario 9: what macOS really does

Observed through `AVPlayerItemVideoOutput` with no window, on this Mac, which reports HDR-eligible. **macOS only.** These are pixels handed to an app, and they may not be what a screen shows.

| Clip | HDR flag on the track | What the frames are tagged (transfer, primaries, matrix) | Y'CbCr codes vs source | Asked for PQ BT.2020 vs the right picture, ΔE ITP | Asked for BT.709 |
|---|---|---|---|---|---|
| `hdr10` | True | SMPTE_ST_2084_PQ, ITU_R_2020, ITU_R_2020 | off by up to 0 | 0.72 | ΔE ITP 30.74; everyday colours matched 3.4 |
| `hlg` | True | ITU_R_2100_HLG, ITU_R_2020, ITU_R_2020 | off by up to 0 | 0.33 | ΔE ITP 60.29; everyday colours matched 10.7 |
| `sdr709` | False | ITU_R_709_2, ITU_R_709_2, ITU_R_709_2 | off by up to 5 | 0.86 | ΔE ITP 0.72; everyday colours matched 1.0 |
| `sdr709full` | False | ITU_R_709_2, ITU_R_709_2, ITU_R_709_2 | off by up to 3 | 0.62 | ΔE ITP 0.48; everyday colours matched 0.6 |
| `p81_dvh1` | True | SMPTE_ST_2084_PQ, ITU_R_2020, ITU_R_2020 | off by up to 0 | 0.72 | ΔE ITP 30.74; everyday colours matched 3.4 |
| `p81_hvc1` | True | SMPTE_ST_2084_PQ, ITU_R_2020, ITU_R_2020 | off by up to 0 | 0.72 | ΔE ITP 30.74; everyday colours matched 3.4 |
| `p84_dvh1` | True | ITU_R_2100_HLG, ITU_R_2020, ITU_R_2020 | off by up to 0 | 0.33 | ΔE ITP 60.29; everyday colours matched 10.7 |
| `p5_dvh1` | True | SMPTE_ST_2084_PQ, ITU_R_2020, ITU_R_2020 | off by up to 0 | 180.50 | ΔE ITP 105.83; everyday colours matched 99.1 |
| `p5_hvc1` | True | SMPTE_ST_2084_PQ, ITU_R_2020, ITU_R_2020 | off by up to 0 | 180.50 | ΔE ITP 105.83; everyday colours matched 99.1 |
| `p5_noRPU` | True | SMPTE_ST_2084_PQ, ITU_R_2020, ITU_R_2020 | off by up to 0 | 180.50 | ΔE ITP 105.83; everyday colours matched 99.1 |
| `p5unspec_dvh1` | True | SMPTE_ST_2084_PQ, none, none | off by up to 0 | not converted: frames came back untagged | ΔE ITP 81.31; everyday colours matched 65.0 |
| `hdr10notrc` | False | none, ITU_R_2020, ITU_R_2020 | off by up to 0 | not converted: frames came back untagged | ΔE ITP 58.79; everyday colours matched 37.2 |
| `hdr10untagged` | False | ITU_R_709_2, SMPTE_C, ITU_R_601_4 | off by up to 0 | 105.32 | ΔE ITP 58.25; everyday colours matched 37.3 |
| `hdr10untagged720` | False | ITU_R_709_2, ITU_R_709_2, ITU_R_709_2 | off by up to 0 | 108.63 | ΔE ITP 58.87; everyday colours matched 37.2 |
| `hdr10untagged1080` | False | ITU_R_709_2, ITU_R_709_2, ITU_R_709_2 | off by up to 0 | 108.63 | ΔE ITP 58.87; everyday colours matched 37.2 |
| `sdr10untagged` | False | ITU_R_709_2, SMPTE_C, ITU_R_601_4 | off by up to 0 | 21.30 | ΔE ITP 4.84; everyday colours matched 6.9 |
| `sdr10untagged720` | False | ITU_R_709_2, ITU_R_709_2, ITU_R_709_2 | off by up to 0 | 0.23 | ΔE ITP 0.2; everyday colours matched 0.2 |
| `sdr10untagged1080` | False | ITU_R_709_2, ITU_R_709_2, ITU_R_709_2 | off by up to 0 | 0.23 | ΔE ITP 0.2; everyday colours matched 0.2 |

What this shows:

1. **Profile 5 comes back unreshaped through the video output, and tagged as ordinary PQ BT.2020.** Same result with `dvh1`, `hvc1` and no RPU at all, and the codes are untouched. So tags can't reveal this. If an app renders from these frames, it shows wrong colours.
2. **This doesn't show `AVPlayerLayer` is wrong.** It may apply Dolby Vision at display time. Testing that needs a window, which this spike doesn't open. It belongs on the [checklist](#device-checklist-one-page).
3. **HDR10, HLG and SDR all convert correctly to PQ** (0.33 to 0.86). HLG to PQ also confirms route 2d works in principle.
4. **Apple's HDR10-to-BT.709 route anchors near ours.** 26 nits shows as 13, 100 as 49, 203 as 79. Then it clips: 1,000, 2,000 and 4,000 nits all show as 100, despite ST 2086 saying 4,000.
5. **Missing tags follow frame size.** At 360p: BT.601 matrix and SMPTE C primaries. At 720p and 1080p: BT.709. I didn't look for the exact cut-off. Neither reads 10-bit as HDR. PQ with no tags is treated as SDR, so it washes out.
6. **ST 2086 alone doesn't make it HDR.** With the transfer tag missing, the HDR flag is false.
7. **The 8.1 and 8.4 clips look the same as their base layers.** Their RPUs are stock identity ones, so this shows nothing about real Dolby Vision.

## What wasn't tested

- **Any real screen.** No TV, HDMI signal, or display tone-map.
- **Any real film or series.** All content is synthetic. Sean's collection wasn't used.
- **Real profile 5 reshaping curves, and real 7 or 8.1 grades.**
- **TV gamut limits, ambient light, and TV picture modes.** The panels are ideal, and a real panel is roughly P3.
- **MaxFALL.** It only affects TV power limiting, which isn't modelled.
- **4:2:0 chroma effects at edges.** Patches are uniform.
- **Windows, Android, tvOS, iOS and web paths.**
- **Video encoding, GPU tone-mapping, and `libplacebo`.**
- **Whether viewers actually notice.** ΔE predicts differences, not how much anyone minds.

## Proposed engine changes

Made 2026-11-04 under [DR-57](../../product/00-product-plan.md#120-decision-log), in `core/crates/decision`.

1. **New Unknown rule** in `hdr10_path`, per (b). `p5_like_path` then uses the same test, not its own.
2. **A new per-platform fact:** the chain converts HDR for SDR screens. Default Unknown.
3. **Route HLG to PQ when the screen says HDR10 yes and HLG no.** `hlg_path` sends it as `HlgAsSdr` today, losing range on a TV that could show it. Conversion scored 0.5.
4. **`ServerToneMap` for P5 must not exist without a reshaping step.** Today it reads as available. Until then, fail plainly.
5. **Treat frame tags as untrustworthy for P5.** Decide from the DV profile.
6. **`core-mediainfo`:** record primaries, matrix and range, which it doesn't today. Keep "no evidence means SDR", which matches macOS and never infers from bit depth. Consider ST 2086 or MaxCLL present with no transfer tag as evidence of PQ.
7. **Comments to correct in `engine.rs`:** "the base layer is safe" only holds where HDR10 is safe. "HLG is made to look right on a screen that doesn't know it" overstates: ΔE2000 12.6 and 77% colour on BT.709.

## Proposed tickets

IDs are the next free numbers when this was written. Another session is adding tickets too, so check them before use.

| ID | Title | Priority | Acceptance |
|---|---|---|---|
| CORE-163 | Unknown-screen rule for HDR, P5 and HLG | P0 | Sean approves the trade-off. Golden rows updated. Raw P5 is never an outcome |
| CORE-164 | Capability fact: chain converts HDR for SDR screens | P0 | Stays Unknown until the checklist passes on that platform |
| CORE-165 | Mediainfo records primaries, matrix and range, with the evidence rule | P1 | Reference library read correctly. Missing tags logged |
| CORE-166 | Move colour checks into CI | P1 | Items 1 to 3 of (c) run on every change. Mac runner runs item 7 |
| SRV-265 | P5 converter that applies RPU curves and matrices | P0 | Non-identity test passes. Rows 1f, 1g and 1h fail as they should. Licence question recorded for [PGM-012](../../backlog/program.md) |
| SRV-266 | Rewrite SRV-077 acceptance with a named reference and hue limits | P0 | Reference named. Default intent banned. Clip test included |
| SRV-267 | Tags and HDR metadata survive every path | P0 | Automated comparison on remux and re-encode. Never writes a default of 10,000 |
| SRV-268 | HLG to PQ route for HDR10-only screens | P1 | ΔE ITP under 1 on patches |
| APL-159 | P5 through `AVPlayerLayer` and through the video output | P0 | Device result recorded. No frame-reading renderer takes P5 until it reshapes |
| APL-160, AND-157, DSK-099 | SDR UI and subtitles over HDR: one mapping step, per platform | P1 | Scrim and white patches read back correctly on each platform's composited path |
| PGM-051 | Run the device colour checklist in the lab | P0 | Each platform has a recorded result per item |
| PGM-052 | Get a non-identity P5 sample into [PGM-021](../../backlog/program.md) | P1 | Legal source, in line with [DR-54](../../product/00-product-plan.md#120-decision-log) |

## A repeatable test

Three tiers. Nothing here needs media in the repo.

| Tier | What | Needs | Time |
|---|---|---|---|
| 1 | `run.py --check`: maths, controls, every verdict against [expected.csv](results/expected.csv) | Python standard library | About 2 s |
| 2 | `run_filters.py`: real filter routes, known-curve limits and known traps | LGPL FFmpeg libraries, clang | About 10 s |
| 3 | `make_clips.py`, `ColourProbe`, `analyse_probe.py`: change detectors | Mac runner with video decode, an encoder for sources | A few minutes |

A change in a verdict fails the run, and someone either fixes the bug or re-blesses it knowingly. To add a device result later, keep the same patches and add its measured values next to the model's.

## Device checklist (one page)

**Setup.** Run `make_clips.py` to get patch clips with known values. Patch order is in [content.py](content.py), in a grid of 16 across. A colorimeter gives real numbers. Without one, compare side by side against a known-good source. A phone photo is only good for hue and gross faults. Record device, OS, TV model, picture mode, HDMI mode, and the signal the TV says it's receiving. Pass means the expected result below, and any other result gets recorded, not assumed.

| Check | Rows | How real hardware could differ from the model | Test | Expected |
|---|---|---|---|---|
| **D1** PQ on SDR | 3a, 3b, 3j, 5c, 8a, 8e, 8f, 1i | Most players read the screen's EDID and won't send PQ to SDR. Others convert. Fills the new "chain converts" fact | SDR TV or monitor, and HDMI through a non-HDR device. Play `hdr10`. Then force the mode if possible | Converted picture, not washed out. Mode reports match |
| **D2** P5 raw | 1a to 1e, O1, O2 | A DV-capable path may reshape at display. Others may refuse | `p5_dvh1` on each player path, including `AVPlayerLayer`. Needs a real reshaped sample for a full test | Greys and hues right, or a clean refusal. Never purple skin |
| **D3** Conversion and tone-map | 1f to 1j, 6, S and T routes, O3, O5 | Encoder, GPU and driver can change the output | Server route output against the reference on a real SDR screen. Real footage for the highlight look | Hue limits met. Sean approves the look |
| **D4** DV base layers | 2a, 2b | Real base layers may not match a true HDR10 grade | Real 8.1 and 7 samples, DV on then forced off, on a DV TV | Close match with DV off, minus tone-map differences |
| **D5** HLG on PQ paths | 2d, 4c to 4f | TVs differ in HLG support and gamma | HDR10-only TV: `hlg`. Measure 75% patch | About 203 nits on a 1,000-nit TV, or SDR fallback. Never blown out |
| **D6** HLG on SDR | 2e, 4a, 4b, 4g, O6 | Many SDR screens ignore BT.2020 | SDR TV: `hlg`. Compare skin patches | Normal look, note the saturation loss |
| **D7** HDR10 metadata | 3c to 3g | Many TVs ignore or treat metadata differently. Modes change roll-off | Same picture with right, missing and wrong ST 2086 on 2 or more TVs. Read top grey patches | Know which TVs use it |
| **D8** HDR10+ | 3h, 3i | Only some TVs read it | Real HDR10+ sample on a Samsung TV: on, then stripped | Difference only in highlights |
| **D9** Tags and matrices | 5a, 5b, 5i, 5j, 5k, 5l, 5m, 5n, O4, O7 | Each decoder has its own defaults | `hdr10untagged`, `sdr10untagged` at 360p, 720p and 1080p on each platform | Matches platform defaults found on macOS, or record the difference |
| **D10** SDR in HDR mode | 5d, 8b, 8c, 8d | OS may convert, or the TV may stay stuck | Play HDR then SDR. Check TV mode and greys. Try match-content off and on | Correct SDR. White at about 203 nits if in HDR mode |
| **D11** Range | 5e to 5h | HDMI RGB range is a common fault. [SRV-002](../server-media/RESULT.md) saw ExoPlayer report "Full range" on a limited stream | `sdr709` and `sdr709full` on each platform. Check the darkest greys | Blacks and whites separate. No crush or lift |
| **D12** Overlays | 7a to 7g | System compositors may handle this correctly | Show subtitles and controls over `hdr10` and `hlg`. Measure white text and a scrim over a highlight | White text about 203 nits. Scrim halves light in linear terms |

## To rerun

```bash
cd /Users/snds/Projects/media-player/spikes/colour-scenarios && python3 -I run.py --check
```

```bash
cd /Users/snds/Projects/media-player/spikes/colour-scenarios && filters/build.sh && python3 -I make_clips.py && python3 -I run_filters.py
```

```bash
cd /Users/snds/Projects/media-player/spikes/colour-scenarios && DEVELOPER_DIR=/Applications/Xcode_26.1.1.app/Contents/Developer xcrun swiftc -O -parse-as-library -framework AVFoundation apple/ColourProbe.swift -o build/ColourProbe && build/ColourProbe build/probe.json build/clips/*.mp4 && python3 -I analyse_probe.py && python3 -I report_tables.py
```

- These need `../server-media/scripts/build-ffmpeg-lgpl.sh` and `get-dv-tools.sh` to have run, and Homebrew's FFmpeg with x265 for the clips.
- The probe failed with "Cannot Decode" inside Claude Code's command sandbox, because the system decoder was blocked. It works in a normal terminal, and no window opens.
- `build/` holds the intermediates and is safe to delete.
