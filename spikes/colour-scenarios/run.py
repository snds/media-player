#!/usr/bin/env python3
"""Runs every modelled scenario. Writes results/scenarios.csv and a contact sheet.

    python3 -I run.py           run and write results
    python3 -I run.py --check   also compare verdicts with results/expected.csv; exit 1 on change
    python3 -I run.py --bless   write results/expected.csv from this run

Standard library only, about 1 second per scenario on one core, so it can run in CI.
"""
import csv
import json
import multiprocessing
import os
import sys
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import check_maths  # noqa: E402
import colour as c  # noqa: E402
import content  # noqa: E402
import evaluate as ev  # noqa: E402
import png  # noqa: E402
import scenarios as sc  # noqa: E402

RESULTS = os.path.join(HERE, "results")


def run_one(i):
    s = sc.all_scenarios()[i]
    pats = sc.SETS[s.src]()
    rows = [(n, g, s.fn(x), s.ref(x)) for n, g, x in pats]
    r = ev.score_rows(rows, s.floor, s.sdr)
    d, words = ev.direction(rows, s.floor)
    scene_mean, tile, ref_tile = None, None, None
    if s.src in sc.SCENES:
        scene = sc.SCENES[s.src]()
        tile = [s.fn(p) for p in scene]
        ref_tile = [s.ref(p) for p in scene]
        scene_mean = sum(c.de_itp(a, b, s.floor) for a, b in zip(tile, ref_tile)) / len(scene)
        scene_mean = round(scene_mean, 1)
    everyday = [q for q in rows if q[1] in ("skin", "colour")]
    hue_all = ev.direction(everyday, s.floor)[0] if everyday else {}
    return {"id": s.id, "family": s.family, "title": s.title, "mean": r["mean"], "worst": r["worst"],
            "fit_all": r["fit_all"], "fit_stops": r["fit_stops"], "fit_everyday": r["fit_everyday"], "rank": r["rank"],
            "worst_patch": r["worst_patch"], "scene_mean": scene_mean, "groups": r["groups"],
            "mean_2000": r.get("mean_2000"), "worst_2000": r.get("worst_2000"), "verdict": r["verdict"],
            "verdict_2000": r.get("verdict_2000"), "words": words, "direction": d, "everyday": hue_all,
            "when": s.when, "action": s.action, "device": s.dev, "note": s.note, "tile": tile, "ref_tile": ref_tile}


def preview(rgb2020):
    """Display light to an sRGB picture. Illustrative only: HDR is squeezed so it fits on any
    screen, the same way for every tile, which keeps comparisons fair but isn't accurate."""
    lin = c.to709(rgb2020)
    out = []
    for v in lin:
        v = max(v, 0.0) / 203.0
        v = v * (1 + v / 25) / (1 + v)  # gentle shoulder, reaches 1 near 5,000 nits
        v = min(v * 1.6, 1.0)
        out.append(int(255 * (12.92 * v if v <= 0.0031308 else 1.055 * v ** (1 / 2.4) - 0.055) + 0.5))
    return tuple(out)


def preview_sdr(rgb2020):
    """An SDR picture for a screen: BT.1886 light re-coded as sRGB."""
    out = []
    for v in c.to709(rgb2020):
        v = min(max(v, 0.0) / 100.0, 1.0)
        out.append(int(255 * (12.92 * v if v <= 0.0031308 else 1.055 * v ** (1 / 2.4) - 0.055) + 0.5))
    return tuple(out)


def contact_sheet(res, path, per_row=7):
    w, h, sc_ = content.SCENE_W, content.SCENE_H, 2
    tw, th = w * sc_ + 6, h * sc_ + 16
    tiles = [r for r in res if r["tile"]]
    rows = (len(tiles) + per_row - 1) // per_row
    can = png.Canvas(per_row * tw + 6, rows * th + 22)
    can.text(6, 6, "COLOUR SCENARIOS: WHAT EACH PIPELINE WOULD SHOW. PREVIEW ONLY, NOT A TV", (255, 220, 120))
    for k, r in enumerate(tiles):
        ox, oy = 6 + (k % per_row) * tw, 20 + (k // per_row) * th
        can.text(ox, oy, f"{r['id']} {r['rank']:.0f}", (235, 235, 235))
        for j in range(h):
            for i in range(w):
                col = preview(r["tile"][j * w + i])
                for a in range(sc_):
                    for b in range(sc_):
                        can.set(ox + i * sc_ + a, oy + 9 + j * sc_ + b, col)
    can.save(path)


def expected_verdicts(res):
    return {r["id"]: r["verdict"] for r in res}


def main():
    if check_maths.main() != 0:
        print("maths checks failed, stopping")
        return 2
    n = len(sc.all_scenarios())
    with multiprocessing.get_context("fork").Pool() as pool:
        res = pool.map(run_one, range(n))
    os.makedirs(RESULTS, exist_ok=True)
    cols = ["id", "family", "title", "rank", "mean", "fit_all", "fit_stops", "fit_everyday", "worst", "worst_patch", "scene_mean", "skin", "colour", "grey",
            "saturated", "highlight", "mean_2000", "worst_2000", "verdict", "chroma", "hue_median", "stops", "words"]
    with open(os.path.join(RESULTS, "scenarios.csv"), "w", newline="") as f:
        w = csv.writer(f, lineterminator="\n")
        w.writerow(cols)
        for r in sorted(res, key=lambda x: -x["rank"]):
            g = r["groups"]
            ev2 = r["everyday"] or {}
            w.writerow([r["id"], r["family"], r["title"], r["rank"], r["mean"], r["fit_all"], r["fit_stops"], r["fit_everyday"], r["worst"], r["worst_patch"], r["scene_mean"],
                        g.get("skin"), g.get("colour"), g.get("grey"), g.get("saturated"), g.get("highlight"),
                        r["mean_2000"], r["worst_2000"], r["verdict"], ev2.get("chroma_ratio"), ev2.get("hue_median"),
                        r["direction"]["stops"], r["words"]])
    contact_sheet(res, os.path.join(RESULTS, "contact-sheet.png"))
    with open(os.path.join(RESULTS, "scenarios.json"), "w") as f:
        json.dump([{k: v for k, v in r.items() if k not in ("tile", "ref_tile")} for r in res], f, indent=1)
    # Controls must behave
    bad = []
    for r in res:
        if r["note"].startswith("must pass") and r["verdict"] != "pass":
            bad.append(f"{r['id']} should pass, got {r['verdict']} (mean {r['mean']}, worst {r['worst']})")
        if r["note"].startswith("must fail") and r["verdict"] == "pass":
            bad.append(f"{r['id']} should fail, but passed")
    for b in bad:
        print("CONTROL PROBLEM:", b)
    exp = os.path.join(RESULTS, "expected.csv")
    if "--bless" in sys.argv:
        with open(exp, "w", newline="") as f:
            w = csv.writer(f, lineterminator="\n")
            w.writerow(["id", "verdict"])
            for r in res:
                w.writerow([r["id"], r["verdict"]])
    if "--check" in sys.argv:
        with open(exp) as f:
            want = {row["id"]: row["verdict"] for row in csv.DictReader(f)}
        got = expected_verdicts(res)
        for k in sorted(set(want) | set(got)):
            if want.get(k) != got.get(k):
                bad.append(f"{k}: expected {want.get(k)}, got {got.get(k)}")
                print("CHANGED:", bad[-1])
    print(f"{n} scenarios, {sum(1 for r in res if r['verdict'] == 'pass')} pass, {len(bad)} problems")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
