#!/usr/bin/env python3
"""Prints the ranked tables in RESULT.md from results/*.json, so they can be regenerated."""
import json
import os
HERE = os.path.dirname(os.path.abspath(__file__))
R = os.path.join(HERE, "results")
scen = {r["id"]: r for r in json.load(open(os.path.join(R, "scenarios.json")))}
filt = {r["id"]: r for r in json.load(open(os.path.join(R, "filters.json")))}
mac = {r["clip"]: r for r in json.load(open(os.path.join(R, "macos-probe.json")))}

MERGE = {"3a": ["8a", "1i"], "3c": ["3d"], "3h": ["2b"]}
HIDDEN = {x for v in MERGE.values() for x in v}
FALLBACK = ["8e", "8f", "2c", "6a", "6c"]
SYMPTOM = {
    "1a": "Skin purple, blue sky green, green goes orange. Greys near right but shadows crushed",
    "1b": "Skin purple, blue sky green, green goes orange. Hues about 75° off, greys almost right",
    "1c": "As 1b, and midtones 0.6 stops dark",
    "1d": "As 1b, and midtones 0.6 stops bright",
    "1e": "Hues about 80° off, as 1b, and 0.7 stops dark",
    "1f": "Hues right, oversaturated by 30%, midtones 0.6 stops dark",
    "1g": "Saturated colours drift. Everyday colours just visible",
    "1h": "Hues about 75° off",
    "3a": "Washed out: flat and dim. Everyday chroma 39%, hue 11° off, 4,000 nits shows as 78",
    "3b": "As 3a",
    "5k": "As 3a",
    "5l": "As 5d",
    "3j": "As 3a, slightly worse: chroma 39%, hue 11° off",
    "5c": "Washed out and flat, hue about right",
    "5a": "Undersaturated, chroma 72%",
    "5b": "Oversaturated, chroma 150%",
    "5d": "Far too bright and contrasty, oversaturated, whites blown out",
    "8b": "Far too bright and contrasty, oversaturated, whites blown out",
    "5e": "Raised blacks and dull whites, lower contrast",
    "5f": "Crushed shadows and blown whites",
    "5g": "Raised blacks, lower contrast",
    "5h": "Crushed shadows, whites too bright",
    "5i": "Small shift in reds and greens. Greys right",
    "5j": "Small shift in saturated colours, greens most. Greys right",
    "5n": "Small shift in saturated colours. Greys right",
    "3c": "Highlights above 1,000 nits clip. Rest correct",
    "3e": "Highlights dimmed a little. Rest correct",
    "3f": "Highlights too dim: the brightest grey shows as 479, should be 600",
    "3g": "Highlights lose detail. Rest correct",
    "3h": "Highlight detail compressed. Rest correct",
    "3i": "Highlights compressed: the brightest grey shows as 504, should be 600. Rest correct",
    "4c": "Bright parts far too bright, shadows crushed, oversaturated",
    "4a": "Picture looks normal, about 0.3 stops dark. Worst figures come from BT.2020 colours an ideal screen would show",
    "4b": "Looks normal, slightly dark, slight hue shift",
    "2e": "Looks normal but less saturated: chroma 77%, hue 9° off, slightly dark",
    "4d": "Flat look, 0.9 stops bright in midtones",
    "4e": "Too contrasty, 0.9 stops dark in midtones",
    "4f": "Too contrasty, 0.6 stops dark in midtones",
    "7a": "Subtitles and UI blazing at near-peak. Colours oversaturated",
    "7b": "UI one stop dimmer than it should be next to the video. Colours right",
    "7c": "White text at 1,000 nits, 2.3 stops too bright. Dazzling in dark scenes",
    "7d": "UI colours oversaturated. Grey and white right",
    "7e": "Scrim lets far too little through: 500 nits under a 50% scrim shows as 25",
    "7f": "UI blazing: SDR white reaches near the 1,000-nit peak",
    "8d": "SDR content one stop dim against HDR. Colours right",
    "6b": "Dimmer, saturated highlights shift hue",
}
WHEN = {"6b": "Simple per-channel server tone-map."}


def num(x, d=1):
    return "–" if x is None else f"{x:.{d}f}"


def row_scen(r):
    ids = ", ".join([r["id"]] + MERGE.get(r["id"], []))
    sym = SYMPTOM.get(r["id"]) or ("Correct" if r["verdict"] == "pass" else r["words"])
    return {"rank": r["rank"], "ids": ids, "title": r["title"], "when": r["when"], "sym": sym,
            "mag": f"{r['mean']:.1f} / {num(r['fit_everyday'])} / {r['worst']:.0f}", "de": num(r["mean_2000"]),
            "verdict": r["verdict"], "source": "arithmetic", "action": r["action"], "dev": r["device"]}


def extras():
    out = []
    p = mac["p5_dvh1"]["outputs"]
    e = p["rgbaPQ2020"]["vs_true"]
    out.append({"rank": e["rank"], "ids": "O1", "title": "Real P5 clip through AVPlayerItemVideoOutput, `dvh1` and `hvc1`, asked for PQ",
                "when": "A client reading frames itself, such as a custom renderer, on macOS.",
                "sym": f"Base layer handed over unreshaped and tagged PQ BT.2020. Matches the model of 1b to {p['rgbaPQ2020']['vs_raw_misread_full']['mean']}",
                "mag": f"{e['mean']:.1f} / {num(e['fit_everyday'])} / {e['worst']:.0f}", "de": "–", "verdict": e["verdict"],
                "source": "observed, macOS", "action": "Never treat a frame's PQ tag as proof it's HDR10. Check the DV profile.", "dev": "D2"})
    e = p["rgba709"]["vs_ref_sdr"]
    out.append({"rank": e["rank"], "ids": "O2", "title": "Same clip, asked for BT.709", "when": "Same.",
                "sym": "macOS tone-maps the unreshaped picture. Hues about 85° off the source", "mag": f"{e['mean']:.1f} / {num(e['fit_everyday'])} / {e['worst']:.0f}",
                "de": "–", "verdict": e["verdict"], "source": "observed, macOS", "action": "As O1.", "dev": "D2"})
    r = filt["P5-real"]
    out.append({"rank": r["rank"], "ids": "O3", "title": "Real P5 clip, LGPL decoder, swscale tone-map to SDR", "when": "Our server's P5 route if built only from this FFmpeg build.",
                "sym": "Decoder attaches DV data but doesn't apply it, so hues stay about 85° off. **SDR doesn't rescue P5**", "mag": f"{r['mean']:.1f} / {num(r['fit_everyday'])} / {r['worst']:.0f}",
                "de": num(r["mean_2000"]), "verdict": r["verdict"], "source": "real filter, arithmetic on its output", "action": "ServerToneMap for P5 needs a reshaping step that doesn't exist yet.", "dev": "D3"})
    e = mac["hdr10notrc"]["outputs"]["rgba709"]["vs_ref_sdr"]
    out.append({"rank": e["rank"], "ids": "O4", "title": "HDR10 with transfer tag missing, ST 2086 present, asked for BT.709", "when": "A badly tagged file on macOS.",
                "sym": "macOS calls it not HDR and passes the values through. Washed out, matching the model of 3a", "mag": f"{e['mean']:.1f} / {num(e['fit_everyday'])} / {e['worst']:.0f}",
                "de": "–", "verdict": e["verdict"], "source": "observed, macOS", "action": "See 5k.", "dev": "D9"})
    e = mac["hdr10"]["outputs"]["rgba709"]["vs_ref_sdr"]
    out.append({"rank": e["rank"], "ids": "O5", "title": "HDR10 asked for BT.709: Apple's own tone-map vs our reference", "when": "macOS converting for an SDR target, in the video output path.",
                "sym": "Skin and everyday colours close to the reference. Keeps colour in highlights, clips above about 1,000 nits", "mag": f"{e['mean']:.1f} / {num(e['fit_everyday'])} / {e['worst']:.0f}",
                "de": "–", "verdict": e["verdict"], "source": "observed, macOS", "action": "Trust this path once tested on an SDR Mac screen.", "dev": "D3"})
    e = mac["hlg"]["outputs"]["rgba709"]["vs_ref_sdr"]
    out.append({"rank": e["rank"], "ids": "O6", "title": "HLG asked for BT.709: Apple's own conversion vs our reference", "when": "As O5, HLG.",
                "sym": "About a stop darker than our reference (203 shows as 30 nits). Colours right after brightness match", "mag": f"{e['mean']:.1f} / {num(e['fit_everyday'])} / {e['worst']:.0f}",
                "de": "–", "verdict": e["verdict"], "source": "observed, macOS", "action": "Shows how wide the fair range for HLG on SDR is.", "dev": "D6"})
    e = mac["sdr10untagged"]["outputs"]["rgba709"]["vs_true"]
    out.append({"rank": e["rank"], "ids": "O7", "title": "Untagged 360p SDR, 10-bit, content actually BT.709", "when": "A small file with no tags. macOS picks BT.601 and SMPTE C by size.",
                "sym": "Small shift, matches the model of 5i", "mag": f"{e['mean']:.1f} / {num(e['fit_everyday'])} / {e['worst']:.0f}",
                "de": "–", "verdict": e["verdict"], "source": "observed, macOS", "action": "Size-based default, same as the platform. See 5i.", "dev": "D9"})
    for fid, text, sym in [("S3", "swscale default intent, the setting you get if you don't choose", "Everything above about 203 nits clips to white. Midtones fine"),
                           ("T-naive", "Convert to linear with swscale, then `tonemap=hable`", "Highlights already clipped before tonemap sees them. Dark"),
                           ("T-hable", "`tonemap=hable`, default desat=2, fed correct linear light", "Saturated highlights turn white or pastel: hue p90 25°"),
                           ("S1", "swscale perceptual intent with ST 2086", "Dim, 203 nits shows as 31. Keeps colour. Hue p90 12°"),
                           ("S6", "swscale perceptual with `flags=unstable`", "Broken output on this build: hues about 105° off, green greys")]:
        r = filt[fid]
        out.append({"rank": r["rank"], "ids": fid, "title": text, "when": "A server tone-map built on this FFmpeg build.", "sym": sym,
                    "mag": f"{r['mean']:.1f} / {num(r['fit_everyday'])} / {r['worst']:.0f}", "de": num(r["mean_2000"]), "verdict": r["verdict"],
                    "source": "real filter, arithmetic on its output", "action": "See the tone-map section.", "dev": "D3"})
    return out


def main_table():
    rows = [row_scen(r) for k, r in scen.items() if not k.startswith("C") and k not in HIDDEN and k not in FALLBACK]
    rows += extras()
    rows.sort(key=lambda x: -x["rank"])
    print("| # | ID | What goes wrong | When it could happen in our product | Symptom | ΔE ITP: mean / everyday colours matched / worst | ΔE2000 mean | Verdict | Source | What the engine should do | Device check |")
    print("|---|---|---|---|---|---|---|---|---|---|---|")
    for i, r in enumerate(rows, 1):
        print(f"| {i} | {r['ids']} | {r['title']} | {r['when']} | {r['sym']} | {r['mag']} | {r['de']} | {r['verdict']} | {r['source']} | {r['action']} | {r['dev']} |")


def fallback_table():
    print("| ID | Comparison | ΔE ITP mean | Everyday colours matched | Chroma, everyday | Hue, everyday | Why it isn't a fault |")
    print("|---|---|---|---|---|---|---|")
    why = {"8e": "SDR on a TV that could do HDR, TV in SDR mode. Mostly a level difference plus lost highlights",
           "8f": "Same, with the system showing SDR at 203 nits. The fair version of the cost",
           "2c": "HLG read as SDR on a PQ-only TV. Lost range, colours fine",
           "6a": "Two published tone-maps compared, 4,000-nit source. BT.2446-A is about 1.75 stops darker here",
           "6c": "Same at 1,000 nits, the peak BT.2446 is written for"}
    for k in FALLBACK:
        r = scen[k]
        e = r["everyday"]
        print(f"| {k} | {r['title']} | {r['mean']:.1f} | {num(r['fit_everyday'])} | {e.get('chroma_ratio')} | {e.get('hue_median')}° | {why[k]} |")


def control_table():
    print("| ID | Control | Expected | ΔE ITP mean / worst | Result |")
    print("|---|---|---|---|---|")
    for k, r in scen.items():
        if k.startswith("C") or k in ("7g", "8c"):
            exp = "fail" if "fail" in r["note"] else "pass"
            print(f"| {k} | {r['title']} | {exp} | {r['mean']:.2f} / {r['worst']:.1f} | {r['verdict']} |")


def tonemap_table():
    print("| Route | Filter settings | 26 / 203 / 1,000 / 4,000 nits shows as | ΔE ITP mean | ΔE ITP, everyday colours matched | Hue vs source, saturated: median / p90 | Colours turned white, of 31 |")
    print("|---|---|---|---|---|---|---|")
    order = sorted((r for r in filt.values() if r["id"] != "P5-real"), key=lambda r: r["rank"])
    for r in order:
        g = r["grey"]
        h = r["hue_vs_source"]
        print(f"| {r['id']} | {r['title']} | {g['grey 26']:.0f} / {g['grey 203']:.0f} / {g['grey 1000']:.0f} / {g['grey 4000']:.0f} | {r['mean']:.1f} | {num(r['fit_everyday'])} | {h['median']}° / {h['p90']}° | {h['whitened']} |")
    e = mac["hdr10"]["outputs"]["rgba709"]
    h = e["vs_ref_sdr"]["hue_vs_source"]
    g = e["grey_nits"]
    print(f"| macOS, for comparison | AVPlayerItemVideoOutput asked for BT.709. Observed, not ours to ship on a server | {g['grey 26']:.0f} / {g['grey 203']:.0f} / {g['grey 1000']:.0f} / {g['grey 4000']:.0f} | {e['vs_ref_sdr']['mean']:.1f} | {num(e['vs_ref_sdr']['fit_everyday'])} | {h['median']}° / {h['p90']}° | {h['whitened']} |")


def mac_table():
    print("| Clip | HDR flag on the track | What the frames are tagged (transfer, primaries, matrix) | Y'CbCr codes vs source | Asked for PQ BT.2020 vs the right picture, ΔE ITP | Asked for BT.709 |")
    print("|---|---|---|---|---|---|")
    for name in ("hdr10", "hlg", "sdr709", "sdr709full", "p81_dvh1", "p81_hvc1", "p84_dvh1", "p5_dvh1", "p5_hvc1", "p5_noRPU", "p5unspec_dvh1", "hdr10notrc", "hdr10untagged", "hdr10untagged720", "hdr10untagged1080", "sdr10untagged", "sdr10untagged720", "sdr10untagged1080"):
        m = mac[name]
        o = m["outputs"]
        y = o.get("ycc", {})
        t = y.get("tags", {})
        pq = o.get("rgbaPQ2020", {})
        v = pq.get("vs_true", {})
        pqs = f"{v['mean']:.2f}" if v else "not converted: frames came back untagged"
        rec = o.get("rgba709", {})
        v7 = rec.get("vs_true") or rec.get("vs_ref_sdr") or {}
        print(f"| `{name}` | {m['track'].get('containsHDRVideo')} | {t.get('transfer')}, {t.get('primaries')}, {t.get('matrix')} | off by up to {y.get('max_code_difference_from_source')} | {pqs} | ΔE ITP {v7.get('mean')}; everyday colours matched {v7.get('fit_everyday')} |")


if __name__ == "__main__":
    print("<!-- MAIN -->")
    main_table()
    print("<!-- FALLBACK -->")
    fallback_table()
    print("<!-- CONTROLS -->")
    control_table()
    print("<!-- TONEMAP -->")
    tonemap_table()
    print("<!-- MAC -->")
    mac_table()
