"""Test content with known values. All of it is computed here; nothing comes from a file."""
import math
import os
import sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import colour as c  # noqa: E402


def srgb_linear(v):
    v /= 255
    return v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4


# X-Rite ColorChecker Classic, published sRGB values
CHECKER = [("dark skin", 115, 82, 68), ("light skin", 194, 150, 130), ("blue sky", 98, 122, 157),
           ("foliage", 87, 108, 67), ("blue flower", 133, 128, 177), ("bluish green", 103, 189, 170),
           ("orange", 214, 126, 44), ("purplish blue", 80, 91, 166), ("moderate red", 193, 90, 99),
           ("purple", 94, 60, 108), ("yellow green", 157, 188, 64), ("orange yellow", 224, 163, 46),
           ("blue", 56, 61, 150), ("green", 70, 148, 73), ("red", 175, 54, 60), ("yellow", 231, 199, 31),
           ("magenta", 187, 86, 149), ("cyan", 8, 133, 161)]
# Skin tones across a range of depths, sRGB, chosen by hand to span light to deep
SKIN = [("skin 1", 244, 208, 177), ("skin 2", 231, 180, 143), ("skin 3", 210, 153, 108),
        ("skin 4", 165, 110, 75), ("skin 5", 120, 75, 50), ("skin 6", 75, 50, 38)]
SKIN_NAMES = {"dark skin", "light skin"} | {s[0] for s in SKIN}
GREYS = [0.1, 0.5, 1, 5, 10, 26, 50, 100, 203, 400, 600, 1000, 2000, 4000]


def hdr_patches():
    """HDR master: BT.2020 linear light in nits, peak 4,000. SDR-range colours sit at
    the BT.2408 anchor, so 100% sRGB white would be 203 nits."""
    out = []
    for name, r, g, b in SKIN + CHECKER:
        lin = tuple(srgb_linear(v) * c.HDR_WHITE for v in (r, g, b))
        group = "skin" if name in SKIN_NAMES else "colour"
        out.append((name, group, c.to2020(lin)))
    for level in (100, 400, 1000):
        for name, rgb in [("red", (1, 0, 0)), ("green", (0, 1, 0)), ("blue", (0, 0, 1)),
                          ("cyan", (0, 1, 1)), ("magenta", (1, 0, 1)), ("yellow", (1, 1, 0))]:
            out.append((f"BT.2020 {name} {level}", "saturated", tuple(v * level for v in rgb)))
    for level in (203, 600):
        for name, rgb in [("red", (1, 0, 0)), ("green", (0, 1, 0)), ("blue", (0, 0, 1))]:
            out.append((f"P3 {name} {level}", "saturated", c.mul(c.MP3_TO_2020, tuple(v * level for v in rgb))))
    for g in GREYS:
        out.append((f"grey {g}", "grey", (g, g, g)))
    for name, rgb in [("flame", (4000, 1200, 100)), ("red neon", (1000, 40, 40)),
                      ("green neon", (40, 1000, 60)), ("blue neon", (60, 60, 1000)),
                      ("sunset", (1600, 700, 200)), ("gold glint", (2500, 1900, 500)),
                      ("sky glare", (900, 1100, 1500)), ("white spec", (3000, 3000, 3000))]:
        out.append((name, "highlight", tuple(float(v) for v in rgb)))
    return out


def hlg_patches():
    """The same picture as an HLG source can hold it. Nothing above 1,000 nits, and colours the
    signal can't reach are clipped by the signal itself, which is not a pipeline error."""
    return [(n, g, hlg_hold(rgb)) for n, g, rgb in hdr_patches()]


def hlg_hold(rgb):
    limited = tuple(min(v, 1000.0) for v in rgb)
    return c.hlg_display(c.clip01(c.hlg_signal_from_display(limited)), 1000.0)


def sdr_patches():
    """SDR master: BT.709 at 100-nit white, stored as BT.2020 light for comparison."""
    out = []
    for name, r, g, b in SKIN + CHECKER:
        lin = tuple(srgb_linear(v) * 100 for v in (r, g, b))
        group = "skin" if name in SKIN_NAMES else "colour"
        out.append((name, group, c.to2020(lin)))
    for name, rgb in [("red", (1, 0, 0)), ("green", (0, 1, 0)), ("blue", (0, 0, 1)),
                      ("cyan", (0, 1, 1)), ("magenta", (1, 0, 1)), ("yellow", (1, 1, 0))]:
        out.append((f"BT.709 {name}", "saturated", c.to2020(tuple(v * 100.0 for v in rgb))))
    for g in (0.05, 0.1, 0.5, 1, 2, 5, 10, 18, 40, 60, 80, 100):
        out.append((f"grey {g}", "grey", c.to2020((float(g),) * 3)))
    return out


SCENE_W, SCENE_H = 64, 36


def scene_pixel(x, y):
    """A small made-up scene: sky, sun, shadowed ground, a face, a shirt and neon signs."""
    u, v = (x + 0.5) / SCENE_W, (y + 0.5) / SCENE_H
    # sky, brighter near the horizon
    sky = 40 + 500 * v ** 2
    col = c.to2020((sky * 0.55, sky * 0.72, sky * 1.0))
    # sun with a warm halo
    d = math.hypot((u - 0.78) * 16 / 9, v - 0.2)
    if d < 0.05:
        col = (4000.0, 3800.0, 3200.0)
    elif d < 0.16:
        k = (0.16 - d) / 0.11
        col = tuple(a + (b - a) * k for a, b in zip(col, (1800.0, 1100.0, 380.0)))
    # ground, deep shadow to dim
    if v > 0.62:
        g = 0.2 + 18 * ((v - 0.62) / 0.38) ** 3
        col = c.to2020((g * 1.0, g * 0.95, g * 0.8))
    # face: an oval of skin with a soft highlight
    d = math.hypot((u - 0.24) / 0.09, (v - 0.46) / 0.2)
    if d < 1:
        lin = tuple(srgb_linear(k) * c.HDR_WHITE for k in (222, 170, 135))
        col = c.to2020(tuple(k * (0.65 + 0.35 * (1 - d)) for k in lin))
    # shirt at reference white
    if 0.14 < u < 0.34 and v > 0.68:
        col = (c.HDR_WHITE,) * 3
    # neon signs, saturated BT.2020 highlights
    if 0.46 < u < 0.54 and 0.70 < v < 0.92:
        col = (1000.0, 40.0, 40.0)
    if 0.57 < u < 0.65 and 0.70 < v < 0.92:
        col = (40.0, 800.0, 60.0)
    if 0.68 < u < 0.76 and 0.70 < v < 0.92:
        col = (60.0, 60.0, 900.0)
    # grey wedge along the bottom
    if v > 0.94:
        col = (max(0.1, 4000 * (u ** 4)),) * 3
    return tuple(max(k, 0.0) for k in col)


def hdr_scene():
    return [scene_pixel(x, y) for y in range(SCENE_H) for x in range(SCENE_W)]


def hlg_scene():
    return [hlg_hold(p) for p in hdr_scene()]


def sdr_scene():
    return [c.ref_sdr(p, 4000.0) for p in hdr_scene()]
