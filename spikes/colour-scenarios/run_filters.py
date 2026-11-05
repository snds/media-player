#!/usr/bin/env python3
"""Scenario 6: pushes the test patterns through real filters in the LGPL FFmpeg libraries, reads
the pixels back and scores them. Arithmetic on real filter output, not on a TV."""
import json
import os
import struct
import subprocess
import sys
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import colour as c  # noqa: E402
import content  # noqa: E402
import evaluate as ev  # noqa: E402
import scenarios as sc  # noqa: E402

BUILD = os.path.join(HERE, "build")
TOOL = os.path.join(BUILD, "lgpl_filter")
CELL, COLS = 16, 10


def patch_frame(path):
    pats = content.hdr_patches()
    rows = (len(pats) + COLS - 1) // COLS
    w, h = COLS * CELL, rows * CELL
    codes = [sc.hdr10(p[2]) for p in pats]
    # 4:2:0 10-bit, as a decoder would hand it over. Uniform cells, so chroma siting can't matter.
    y = bytearray()
    for j in range(h):
        for i in range(w):
            k = (j // CELL) * COLS + i // CELL
            y += struct.pack("<H", codes[k][0] if k < len(codes) else 64)
    cb, cr = bytearray(), bytearray()
    for j in range(h // 2):
        for i in range(w // 2):
            k = (j * 2 // CELL) * COLS + i * 2 // CELL
            cb += struct.pack("<H", codes[k][1] if k < len(codes) else 512)
            cr += struct.pack("<H", codes[k][2] if k < len(codes) else 512)
    with open(path, "wb") as f:
        f.write(y + cb + cr)
    return w, h, pats


def scene_frame(path):
    px = [sc.hdr10(p) for p in content.hdr_scene()]
    with open(path, "wb") as f:
        for pl in range(3):
            f.write(b"".join(struct.pack("<H", p[pl]) for p in px))


def read_gbr(path, w, h):
    n = w * h
    v = struct.unpack("<%df" % (3 * n), open(path, "rb").read())
    g, b, r = v[:n], v[n:2 * n], v[2 * n:]
    return r, g, b


def make_lut(path, size=65):
    if os.path.exists(path):
        return
    with open(path, "w") as f:
        f.write(f"LUT_3D_SIZE {size}\n")
        for bi in range(size):
            for gi in range(size):
                for ri in range(size):
                    e = (ri / (size - 1), gi / (size - 1), bi / (size - 1))
                    lin = tuple(c.nits_from_pq(v) for v in e)
                    out = c.to709(c.ref_sdr(lin, 4000.0))
                    f.write("%.6f %.6f %.6f\n" % tuple((min(max(v, 0), 100) / 100) ** (1 / 2.4) for v in out))


def eotf_expr(ch, npl):
    return (f"st(0\\,pow(max({ch}(X\\,Y)\\,0)\\,0.012683313515656)); "
            f"pow(max(ld(0)-0.8359375\\,0)/(18.8515625-18.6875*ld(0))\\,6.277394636015326)*{10000 / npl:.6f}")


def linearise(npl):
    return "geq=r='%s':g='%s':b='%s'" % (eotf_expr("r", npl), eotf_expr("g", npl), eotf_expr("b", npl))


def to709_gamma():
    m = c.M2020_TO_709
    mix = ("colorchannelmixer=rr=%f:rg=%f:rb=%f:gr=%f:gg=%f:gb=%f:br=%f:bg=%f:bb=%f"
           % (m[0][0], m[0][1], m[0][2], m[1][0], m[1][1], m[1][2], m[2][0], m[2][1], m[2][2]))
    g = "pow(max(min({0}(X\\,Y)\\,1)\\,0)\\,0.416667)"
    return mix + ",geq=r='%s':g='%s':b='%s'" % (g.format("r"), g.format("g"), g.format("b"))


def routes(lut):
    r = []
    target = "out_transfer=bt709:out_primaries=bt709"
    r.append(("S1", "swscale, perceptual intent, ST 2086 says 4,000", f"scale={target}:intent=perceptual", "4000"))
    r.append(("S2", "swscale, perceptual intent, no mastering metadata", f"scale={target}:intent=perceptual", None))
    r.append(("S3", "swscale, default intent (relative colorimetric)", f"scale={target}", "4000"))
    r.append(("S4", "swscale, saturation intent", f"scale={target}:intent=saturation", "4000"))
    r.append(("S5", "swscale, absolute colorimetric intent", f"scale={target}:intent=absolute_colorimetric", "4000"))
    r.append(("S6", "swscale, perceptual, flags=unstable", f"scale={target}:intent=perceptual:flags=unstable", "4000"))
    for op in ("hable", "mobius", "reinhard", "clip", "gamma", "linear"):
        r.append((f"T-{op}", f"tonemap={op}, nominal 100 nits, peak 4,000",
                  f"format=gbrpf32le,{linearise(100)},tonemap={op}:peak=40,{to709_gamma()}", "4000"))
    r.append(("T-hable203", "tonemap=hable, nominal 203 nits, peak 4,000",
              f"format=gbrpf32le,{linearise(203)},tonemap=hable:peak=19.7,{to709_gamma()}", "4000"))
    r.append(("T-hable0", "tonemap=hable, desat=0, nominal 100 nits",
              f"format=gbrpf32le,{linearise(100)},tonemap=hable:peak=40:desat=0,{to709_gamma()}", "4000"))
    r.append(("T-naive", "scale to linear, then tonemap=hable (highlights already clipped)",
              f"scale=out_transfer=linear,format=gbrpf32le,tonemap=hable:peak=40,{to709_gamma()}", "4000"))
    r.append(("L1", "lut3d, our reference curve baked into a 65-point cube",
              f"format=gbrpf32le,lut3d=file={lut}:interp=tetrahedral", "4000"))
    r.append(("X1", "colorspace filter told PQ is BT.2020 gamma, BT.709 out",
              "colorspace=all=bt709:format=yuv444p10:iall=bt2020", "4000"))
    r.append(("X2", "setparams relabels PQ as BT.709, nothing converted",
              "setparams=color_trc=bt709:color_primaries=bt709", "4000"))
    return r


def run_route(flt, peak, raw, w, h, fmt, out):
    env = dict(os.environ)
    env.pop("MASTER_PEAK", None)
    if peak:
        env["MASTER_PEAK"] = peak
    p = subprocess.run([TOOL, str(w), str(h), fmt, "smpte2084", "bt2020", "bt2020nc", "tv", flt, "gbrpf32le", raw, out],
                       capture_output=True, text=True, env=env)
    return p


def p5_route(results, out):
    """A real profile 5 clip through the real decoder, then the same swscale tone-map: what the
    server route would do with no reshaping step. Skipped if make_clips.py hasn't run."""
    clip = os.path.join(BUILD, "clips", "p5_dvh1.mp4")
    if not os.path.exists(clip):
        return
    raw = os.path.join(BUILD, "p5.raw")
    p = subprocess.run([os.path.join(BUILD, "lgpl_decode"), clip, raw], capture_output=True, text=True)
    decode_log = p.stdout.strip().splitlines()
    env = dict(os.environ, MASTER_PEAK="4000")
    q = subprocess.run([TOOL, "640", "360", "yuv420p10le", "smpte2084", "bt2020", "bt2020nc", "pc",
                        "scale=out_transfer=bt709:out_primaries=bt709:intent=perceptual", "gbrpf32le", raw, out],
                       capture_output=True, text=True, env=env)
    r_, g_, b_ = read_gbr(out, 640, 360)
    rows = []
    for k, (name, group, x) in enumerate(content.hdr_patches()):
        px, py = (k % 16) * 40 + 20, (k // 16) * 40 + 20
        i = py * 640 + px
        rows.append((name, group, c.sdr_screen((r_[i], g_[i], b_[i]), "709"), sc.ref_sdr4000(x)))
    res = ev.score_rows(rows, sc.SDR_FLOOR, True)
    d, words = ev.direction(rows, sc.SDR_FLOOR)
    res["hue_vs_source"] = ev.hue_vs_source([(x[2], q[2]) for x, q in zip(content.hdr_patches(), rows) if x[1] in ("highlight", "saturated")])
    results.append({"id": "P5-real", "title": "Real P5 clip, LGPL decoder, swscale perceptual, no reshaping",
                    "filter": "decode, then scale intent=perceptual", "peak_meta": "4000", **res, "scene_mean": None,
                    "direction": d, "words": words, "hue_highlight": ev.direction([x for x in rows if x[1] in ("highlight", "saturated")], sc.SDR_FLOOR)[0],
                    "mean_vs_2446": 0, "grey": {n: round(ev.luminance(o), 1) for n, gr, o, _ in rows if gr == "grey"},
                    "out": {n: [round(v, 1) for v in o] for n, gr, o, _ in rows if n in ("skin 3", "blue sky", "grey 203")},
                    "decode_log": decode_log, "tile": None})


def contact_sheet(results):
    import png
    import run as runmod
    tiles = [r for r in results if r.get("tile")]
    w, h, k = content.SCENE_W, content.SCENE_H, 2
    tw, th, per = w * k + 6, h * k + 16, 7
    rows = (len(tiles) + per) // per
    can = png.Canvas(per * tw + 6, rows * th + 22)
    can.text(6, 6, "TONE-MAP ROUTES IN THE LGPL BUILD. FIRST TILE IS THE REFERENCE", (255, 220, 120))
    ref = [{"id": "REF", "tile": [sc.ref_sdr4000(p) for p in content.hdr_scene()]}]
    for n, r in enumerate(ref + tiles):
        ox, oy = 6 + (n % per) * tw, 20 + (n // per) * th
        can.text(ox, oy, r["id"].replace("T-", ""), (235, 235, 235))
        for j in range(h):
            for i in range(w):
                col = runmod.preview_sdr(r["tile"][j * w + i])
                for a in range(k):
                    for b in range(k):
                        can.set(ox + i * k + a, oy + 9 + j * k + b, col)
    can.save(os.path.join(HERE, "results", "contact-sheet-tonemap.png"))


def conformance(results):
    """The checks a CI run would hold the LGPL route to. Prints each, returns the misses."""
    by = {r["id"]: r for r in results}
    checks = [
        ("Reference curve in lut3d stays within 2 mean, 8 worst", by["L1"]["mean"] <= 2 and by["L1"]["worst"] <= 8),
        ("Reference curve in lut3d keeps hue within 2 degrees at p90", by["L1"]["hue_highlight"]["hue_p90"] <= 2),
        ("swscale default intent still clips 1,000 to 4,000 nits (known trap)",
         abs(by["S3"]["grey"]["grey 4000"] - by["S3"]["grey"]["grey 1000"]) < 1),
        ("Relabelling PQ as BT.709 still fails (known trap)", by["X2"]["verdict"] != "pass"),
        ("P5 with no reshaping still fails (known trap)", by["P5-real"]["verdict"] != "pass"
         if "P5-real" in by else True),
    ]
    bad = []
    for what, ok in checks:
        print(("ok   " if ok else "FAIL ") + what)
        if not ok:
            bad.append(what)
    return bad


def main():
    os.makedirs(BUILD, exist_ok=True)
    raw = os.path.join(BUILD, "patches.raw")
    w, h, pats = patch_frame(raw)
    sraw = os.path.join(BUILD, "scene.raw")
    scene_frame(sraw)
    lut = os.path.join(BUILD, "ref.cube")
    make_lut(lut)
    out = os.path.join(BUILD, "out.raw")
    results = []
    scene = content.hdr_scene()
    for rid, title, flt, peak in routes(lut):
        p = run_route(flt, peak, raw, w, h, "yuv420p10le", out)
        if p.returncode:
            results.append({"id": rid, "title": title, "filter": flt, "error": p.stderr.strip()[-200:]})
            continue
        r, g, b = read_gbr(out, w, h)
        rows, rows2446 = [], []
        for k, (name, group, x) in enumerate(pats):
            i = (k % COLS) * CELL + CELL // 2 + (k // COLS) * CELL * w + (CELL // 2) * w
            o = c.sdr_screen((r[i], g[i], b[i]), "709")
            rows.append((name, group, o, sc.ref_sdr4000(x)))
            rows2446.append((name, group, o, c.ref_sdr_2446a(x, 4000.0)))
        res = ev.score_rows(rows, sc.SDR_FLOOR, True)
        d, words = ev.direction(rows, sc.SDR_FLOOR)
        src_pairs = [(x, q[2]) for (n, g, x), q in zip(pats, rows) if g in ("highlight", "saturated")]
        res["hue_vs_source"] = ev.hue_vs_source(src_pairs)
        hi = [x for x in rows if x[1] in ("highlight", "saturated")]
        dh, _ = ev.direction(hi, sc.SDR_FLOOR)
        p = run_route(flt, peak, sraw, content.SCENE_W, content.SCENE_H, "yuv444p10le", out)
        scene_mean, tile = None, None
        if not p.returncode:
            sr, sg, sb = read_gbr(out, content.SCENE_W, content.SCENE_H)
            lst = [c.sdr_screen((sr[i], sg[i], sb[i]), "709") for i in range(len(scene))]
            scene_mean = round(sum(c.de_itp(a, sc.ref_sdr4000(x), sc.SDR_FLOOR) for a, x in zip(lst, scene)) / len(lst), 2)
            tile = lst
        results.append({"id": rid, "title": title, "filter": flt, "peak_meta": peak, **res, "scene_mean": scene_mean,
                        "direction": d, "words": words, "hue_highlight": dh,
                        "hue_skin_colour": ev.direction([x for x in rows if x[1] in ("skin", "colour")], sc.SDR_FLOOR)[0],
                        "mean_vs_2446": round(sum(c.de_itp(x[2], x[3], sc.SDR_FLOOR) for x in rows2446) / len(rows2446), 1),
                        "grey": {n: round(ev.luminance(o), 1) for n, gr, o, _ in rows if gr == "grey"},
                        "out": {n: [round(v, 1) for v in o] for n, gr, o, _ in rows if n in ("flame", "red neon", "skin 3", "grey 203")},
                        "tile": tile and [[round(v, 3) for v in t] for t in tile]})
    p5_route(results, out)
    with open(os.path.join(BUILD, "filters_full.json"), "w") as f:
        json.dump(results, f)
    with open(os.path.join(HERE, "results", "filters.json"), "w") as f:
        json.dump([{k: v for k, v in r.items() if k != "tile"} for r in results], f, indent=1)
    contact_sheet(results)
    for r in results:
        if "error" in r:
            print(r["id"], "ERROR", r["error"])
        else:
            print(f"{r['id']:11} itp {r['mean']:6.1f} wrst {r['worst']:6.1f} scn {r['scene_mean']} de00 {r['mean_2000']:5.1f} v2446 {r['mean_vs_2446']:6.1f} hueHi med {r['hue_highlight']['hue_median']} p90 {r['hue_highlight']['hue_p90']} "
                  f"chroma {r['hue_highlight']['chroma_ratio']} g203={r['grey']['grey 203']} g4000={r['grey']['grey 4000']} g26={r['grey']['grey 26']} fit {r['fit_all']} fitE {r['fit_everyday']} | {r['words']}")
    return 1 if conformance(results) else 0


if __name__ == "__main__":
    sys.exit(main())
