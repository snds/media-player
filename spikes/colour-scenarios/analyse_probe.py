#!/usr/bin/env python3
"""Scenario 9: compares what macOS handed back with what each clip contains. macOS only."""
import json
import os
import sys
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import colour as c  # noqa: E402
import content  # noqa: E402
import dv_p5 as p5  # noqa: E402
import evaluate as ev  # noqa: E402
import scenarios as sc  # noqa: E402

HDR = content.hdr_patches()
HLG = content.hlg_patches()
SDR = content.sdr_patches()
SET = {"hdr10": HDR, "hdr10untagged": HDR, "hdr10notrc": HDR, "hlg": HLG, "sdr709": SDR, "sdr709full": SDR,
       "sdr10untagged": SDR, "p81_dvh1": HDR, "p81_hvc1": HDR, "p84_dvh1": HLG, "p5_dvh1": HDR, "p5_hvc1": HDR,
       "p5_noRPU": HDR, "p5unspec_dvh1": HDR, "hdr10untagged720": HDR, "hdr10untagged1080": HDR,
       "sdr10untagged720": SDR, "sdr10untagged1080": SDR}


def light_pq2020(s):
    return tuple(c.nits_from_pq(max(v, 0.0)) for v in s[:3])


def light_709(s):
    """BT.709-tagged RGB as an SDR screen would show it: BT.1886 gamma 2.4, 100-nit white."""
    return c.sdr_screen(tuple(s[:3]), "709")


def score(samples, pats, shown, want, floor):
    rows = [(n, g, shown(s), want(x)) for (n, g, x), s in zip(pats, samples)]
    r = ev.score_rows(rows, floor, False)
    d, w = ev.direction(rows, floor)
    r["words"] = w
    r["direction"] = d
    return r


def checks(out):
    """Change detectors for a macOS CI runner. A failure means macOS or our clips changed."""
    by = {r["clip"]: r["outputs"] for r in out}
    want = [("HDR10 keeps its pixels in the PQ output", by["hdr10"]["rgbaPQ2020"]["vs_true"]["mean"] <= 1.5),
            ("HLG converts to PQ correctly", by["hlg"]["rgbaPQ2020"]["vs_true"]["mean"] <= 1.5),
            ("SDR converts to PQ at 203 nits", by["sdr709"]["rgbaPQ2020"]["vs_true"]["mean"] <= 1.5),
            ("P5 in the video output is still the unreshaped base layer", by["p5_dvh1"]["rgbaPQ2020"]["vs_raw_misread_full"]["mean"] <= 1.5),
            ("Untagged HD SDR is read as BT.709", by["sdr10untagged1080"]["rgba709"]["vs_true"]["mean"] <= 1.5),
            ("Untagged 360p SDR is read as BT.601 by size", by["sdr10untagged"]["rgba709"]["vs_true"]["mean"] > 2)]
    bad = 0
    for what, ok in want:
        print(("ok   " if ok else "FAIL ") + what)
        bad += 0 if ok else 1
    return bad


def main():
    path = sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, "build", "probe.json")
    data = json.load(open(path))
    out = []
    for clip in data:
        name = clip["clip"].replace(".mp4", "")
        pats = SET[name]
        row = {"clip": name, "status": clip.get("status"), "error": clip.get("error"), "track": clip.get("track"),
               "eligibleForHDR": clip.get("eligibleForHDR"), "outputs": {}}
        sdr_src = name.startswith("sdr")
        for oname, o in clip.get("outputs", {}).items():
            s = o.get("samples") or []
            e = {"format": o["format"], "tags": {k: v for k, v in o["tags"].items() if k != "cgColorSpace"},
                 "colourspace": o["tags"].get("cgColorSpace", "").split(";")[-1].strip(" )")}
            if s:
                e["first_grey_sample"] = s[len(pats) - 1 - 8 if not sdr_src else len(pats) - 5]
                if oname == "ycc":
                    # Are the Y'CbCr codes untouched?
                    if name.startswith("p5"):
                        want = [p5.base_layer(x[2]) for x in pats]
                    elif name.startswith("sdr709full"):
                        want = [c.quantise(c.rgb_to_ycc(tuple(0.0 + (min(max(v, 0), 100) / 100) ** (1 / 2.4) for v in c.to709(x[2])), "709"), 10, "full") for x in pats]
                    elif name.startswith("sdr"):
                        want = [c.quantise(c.rgb_to_ycc(tuple((min(max(v, 0), 100) / 100) ** (1 / 2.4) for v in c.to709(x[2])), "709"), 10, "narrow") for x in pats]
                    elif name in ("hlg", "p84_dvh1"):
                        want = [sc.hlg(x[2]) for x in pats]
                    else:
                        want = [sc.hdr10(x[2]) for x in pats]
                    diffs = [max(abs(a - b) for a, b in zip(u[:3], v[:3])) for u, v in zip(s, want)]
                    e["max_code_difference_from_source"] = max(diffs)
                    e["mean_code_difference_from_source"] = round(sum(diffs) / len(diffs), 2)
                elif oname in ("rgbaPQ2020", "rgbaDefault") and o["tags"].get("transfer") == "SMPTE_ST_2084_PQ":
                    if sdr_src:
                        e["vs_true"] = score(s, pats, light_pq2020, sc.sdr_on_hdr, sc.HDR_FLOOR)
                    else:
                        e["vs_true"] = score(s, pats, light_pq2020, lambda x: x, sc.HDR_FLOOR)
                    if name.startswith("p5"):
                        e["vs_raw_misread_full"] = score(s, pats, light_pq2020,
                            lambda x: tuple(c.nits_from_pq(max(v, 0.0)) for v in sc.dec(p5.base_layer(x), "2020", "full")), sc.HDR_FLOOR)
                        e["vs_raw_misread_narrow"] = score(s, pats, light_pq2020,
                            lambda x: tuple(c.nits_from_pq(max(v, 0.0)) for v in sc.dec(p5.base_layer(x), "2020", "narrow")), sc.HDR_FLOOR)
                elif oname == "rgba709":
                    if sdr_src:
                        e["vs_true"] = score(s, pats, light_709, lambda x: x, sc.SDR_FLOOR)
                    else:
                        peak = 1000.0 if name in ("hlg", "p84_dvh1") else 4000.0
                        e["vs_ref_sdr"] = score(s, pats, light_709, lambda x: c.ref_sdr(x, peak), sc.SDR_FLOOR)
                        rows = [(n, g, light_709(v), c.ref_sdr(x, peak)) for (n, g, x), v in zip(pats, s)]
                        e["vs_ref_sdr"]["hue_highlight"] = ev.direction([q for q in rows if q[1] in ("highlight", "saturated")], sc.SDR_FLOOR)[0]
                        e["vs_ref_sdr"]["hue_vs_source"] = ev.hue_vs_source([(x, light_709(v)) for (n, g, x), v in zip(pats, s) if g in ("highlight", "saturated")])
                        e["grey_nits"] = {n: round(ev.luminance(o2), 1) for n, g, o2, _ in rows if g == "grey"}
                        if name.startswith("p5"):
                            e["vs_raw_misread"] = score(s, pats, light_709,
                                lambda x: c.sdr_screen(sc.dec(p5.base_layer(x), "709", "full"), "709"), sc.SDR_FLOOR)
            row["outputs"][oname] = e
        out.append(row)
    with open(os.path.join(HERE, "results", "macos-probe.json"), "w") as f:
        json.dump(out, f, indent=1)
    for r in out:
        print("==", r["clip"], r["status"], r["error"] or "", {k: v for k, v in (r["track"] or {}).items() if k != "atoms"}, (r["track"] or {}).get("atoms"), "HDR-eligible", r["eligibleForHDR"])
        for k, e in r["outputs"].items():
            bits = [k, e["format"], e["tags"].get("transfer"), e["tags"].get("primaries"), e["tags"].get("matrix")]
            for f2 in ("max_code_difference_from_source", "mean_code_difference_from_source"):
                if f2 in e:
                    bits.append(f"{f2[:9]}={e[f2]}")
            for v in ("vs_true", "vs_ref_sdr", "vs_raw_misread_full", "vs_raw_misread_narrow", "vs_raw_misread"):
                if v in e:
                    bits.append(f"{v} mean={e[v]['mean']} worst={e[v]['worst']}[{e[v]['worst_patch']}] {e[v]['words']}")
            if "grey_nits" in e:
                g = e["grey_nits"]
                bits.append(f"greys 26={g['grey 26']} 203={g['grey 203']} 1000={g['grey 1000']} 4000={g.get('grey 4000')}")
            print("  ", " | ".join(str(b) for b in bits))
    return 1 if checks(out) else 0


if __name__ == "__main__":
    sys.exit(main())
