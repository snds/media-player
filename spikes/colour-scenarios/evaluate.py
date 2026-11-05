"""Scores a scenario: Delta E ITP on all, CIEDE2000 on SDR, and plain-terms direction."""
import math
import os
import sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import colour as c  # noqa: E402


def luminance(rgb):
    return c.LUMA_2020[0] * rgb[0] + c.LUMA_2020[1] * rgb[1] + c.LUMA_2020[2] * rgb[2]


def median(v):
    v = sorted(v)
    return v[len(v) // 2] if v else None


def verdict(mean, worst):
    """Thresholds stated in RESULT.md."""
    if mean <= 1 and worst <= 3:
        return "pass"
    if mean < 5:
        return "fail: subtle"
    if mean < 15:
        return "fail: visible"
    if mean < 40:
        return "fail: obvious"
    return "fail: severe"


def direction(rows, floor):
    """rows: (name, group, out, ref). Returns measurements and words."""
    mid, chroma, hue = [], [], []
    cast_max, cast_rgb = 0.0, None
    greys = []
    for name, group, out, ref in rows:
        yo, yr = luminance(out), luminance(ref)
        if group in ("grey", "ui", "text", "scrim"):
            greys.append((yr, yo, name))
        if group == "grey" and 5 <= yr <= 150:
            mid.append(math.log2(max(yo + floor, 1e-6) / (yr + floor)))
        io, to, po = c.itp_parts(out, floor)
        ir, tr, pr = c.itp_parts(ref, floor)
        co, cr = math.hypot(to, po), math.hypot(tr, pr)
        if group == "grey" and yr >= 1:
            cast = co * 720
            if cast > cast_max:
                cast_max, cast_rgb = cast, out
        elif group not in ("grey",) and cr > 0.015:
            chroma.append(co / cr)
            dh = math.degrees(math.atan2(po, to) - math.atan2(pr, tr))
            dh = (dh + 180) % 360 - 180
            hue.append(dh)
    stops = sum(mid) / len(mid) if mid else 0.0
    greys.sort()
    dark = greys[0] if greys else None
    top = greys[-3:]
    clipped = False
    if len(top) == 3 and top[-1][0] > top[0][0] * 1.3 and top[-1][1] > 0:
        clipped = (top[-1][1] - top[0][1]) / top[-1][1] < 0.02
    cr = median(chroma)
    h = median([abs(x) for x in hue])
    h90 = sorted(abs(x) for x in hue)[int(0.9 * (len(hue) - 1))] if hue else None
    words = []
    lift = bool(dark and dark[0] <= 1.1 and dark[1] > max(2 * dark[0], dark[0] + 0.08))
    crush = bool(dark and dark[0] >= 0.09 and dark[1] < dark[0] / 3)
    if stops > 0.3:
        words.append(f"too bright, {stops:+.1f} stops in midtones")
    elif stops < -0.3:
        words.append(f"too dark, {stops:+.1f} stops in midtones")
    if lift:
        words.append(f"blacks lifted ({dark[0]:g} shows as {dark[1]:.1f} nits)")
    if crush:
        words.append(f"shadows crushed ({dark[0]:g} shows as {dark[1]:.2f} nits)")
    if clipped:
        words.append("highlights clipped")
    peak_ratio = None
    if len(greys) > 2 and greys[-1][0] > 0:
        peak_ratio = greys[-1][1] / greys[-1][0]
        if peak_ratio < 0.85:
            words.append(f"top grey only {greys[-1][1]:.0f} of {greys[-1][0]:.0f} nits")
    if cr is not None and cr < 0.85:
        words.append(f"undersaturated, chroma {cr * 100:.0f}%")
    if cr is not None and cr > 1.15:
        words.append(f"oversaturated, chroma {cr * 100:.0f}%")
    if h is not None and h > 6:
        words.append(f"hue shift, median {h:.0f}°")
    if cast_max > 5 and cast_rgb:
        r, g, b = cast_rgb
        name = "green" if g > (r + b) / 2 else "purple or magenta"
        words.append(f"{name} cast on greys")
    if cr is not None and cr < 0.75 and (lift or stops < -0.3 or (peak_ratio or 1) < 0.85):
        words.insert(0, "washed out")
    return {"stops": round(stops, 2), "dark_ref": dark[0] if dark else None,
            "dark_out": round(dark[1], 3) if dark else None, "clipped": clipped,
            "chroma_ratio": None if cr is None else round(cr, 2),
            "hue_median": None if h is None else round(h, 1),
            "hue_p90": None if h90 is None else round(h90, 1),
            "grey_cast": round(cast_max, 1)}, "; ".join(words) or "no clear direction"


def best_fit(rows, floor, groups=None):
    """Mean Delta E after the best single brightness change to the output picture, searched in
    eighths of a stop. It removes a plain level difference, which the eye mostly adapts to, and
    leaves what's wrong with colour and contrast. groups limits it to some patch groups."""
    use = [r for r in rows if groups is None or r[1] in groups]
    if not use:
        return None, None
    best, best_k = None, 0
    for k in range(-32, 33):
        s = 2 ** (k / 8)
        m = sum(c.de_itp(tuple(v * s for v in r[2]), r[3], floor) for r in use) / len(use)
        if best is None or m < best:
            best, best_k = m, k
    return round(best, 1), round(best_k / 8, 2)


def hue_vs_source(triples, floor=0.05, min_chroma=0.01):
    """Hue of the shown colour against the source's own hue, for (source, shown) pairs, plus how
    much colour is left. Colours that end up nearly white have no real hue, so they count as
    'whitened' rather than in the hue figures."""
    hues, kept, whitened = [], [], 0
    for src, out in triples:
        _, ts, ps = c.itp_parts(src, 0.005)
        _, to, po = c.itp_parts(out, floor)
        cs, co = math.hypot(ts, ps), math.hypot(to, po)
        if cs < 0.02:
            continue
        if co < min_chroma:
            whitened += 1
            continue
        dh = math.degrees(math.atan2(po, to) - math.atan2(ps, ts))
        hues.append(abs((dh + 180) % 360 - 180))
    hues.sort()
    return {"median": round(hues[len(hues) // 2], 1) if hues else None,
            "p90": round(hues[int(0.9 * (len(hues) - 1))], 1) if hues else None,
            "max": round(hues[-1], 1) if hues else None, "whitened": whitened, "count": len(hues) + whitened}


def score_rows(rows, floor, sdr):
    per = []
    for name, group, out, ref in rows:
        d = c.de_itp(out, ref, floor)
        d2000 = None
        if sdr:
            d2000 = c.ciede2000(c.lab_from_2020(ref, floor=floor), c.lab_from_2020(out, floor=floor))
        per.append((d, d2000, name, group))
    mean = sum(p[0] for p in per) / len(per)
    worst = max(per, key=lambda p: p[0])
    groups = {}
    for p in per:
        groups.setdefault(p[3], []).append(p[0])
    out = {"mean": round(mean, 2), "worst": round(worst[0], 1), "worst_patch": worst[2],
           "groups": {k: round(sum(v) / len(v), 1) for k, v in groups.items()},
           "verdict": verdict(mean, worst[0]), "patches": len(per)}
    out["fit_all"], out["fit_stops"] = best_fit(rows, floor)
    out["fit_everyday"], _ = best_fit(rows, floor, ("skin", "colour", "ui"))
    out["rank"] = round((mean + (out["fit_all"] or 0)) / 2, 1)
    if sdr:
        m2 = sum(p[1] for p in per) / len(per)
        w2 = max(per, key=lambda p: p[1])
        out.update({"mean_2000": round(m2, 2), "worst_2000": round(w2[1], 1), "worst_2000_patch": w2[2],
                    "verdict_2000": "pass" if m2 <= 1 and w2[1] <= 3 else "fail"})
    return out
