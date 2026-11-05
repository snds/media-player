"""Every modelled scenario: source signal, what the decoder or engine does, what the display
assumes, and the correct picture to compare with. Pure arithmetic: no video is decoded here."""
import os
import sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import colour as c  # noqa: E402
import content  # noqa: E402
import dv_p5 as p5  # noqa: E402

M = 4000.0   # peak of the HDR master
PANEL = 1000.0
HDR_FLOOR = 0.005  # nits: display black added to both pictures when comparing
SDR_FLOOR = 0.05


# ---- sources ----
def hdr10(rgb, matrix="2020", rng="narrow"):
    rgbp = tuple(c.pq_from_nits(v) for v in rgb)
    return c.quantise(c.rgb_to_ycc(rgbp, matrix), 10, rng)


def hlg(rgb, rng="narrow"):
    return c.quantise(c.rgb_to_ycc(c.hlg_signal_from_display(rgb), "2020"), 10, rng)


def sdr709(rgb2020, matrix="709", rng="narrow", bits=8):
    lin = c.to709(rgb2020)
    rgbp = tuple((min(max(v, 0.0), 100.0) / 100) ** (1 / 2.4) for v in lin)
    return c.quantise(c.rgb_to_ycc(rgbp, matrix), bits, rng)


# ---- decode ----
def dec(code, matrix="2020", rng="narrow", bits=10):
    return c.ycc_to_rgb(c.dequantise(code, bits, rng), matrix)


# ---- correct pictures ----
def ref_hdr1000(rgb):
    return c.ref_hdr(rgb, M, PANEL)


def ref_identity(rgb):
    return tuple(rgb)


def ref_sdr4000(rgb):
    return c.ref_sdr(rgb, M)


def ref_sdr1000(rgb):
    return c.ref_sdr(rgb, 1000.0)


def sdr_on_hdr(rgb):
    """BT.2408: SDR 100% sits at 203 nits on an HDR display."""
    return tuple(v * c.HDR_WHITE / 100 for v in rgb)


def per_scene(lw, panel):
    return lambda rgb: c.ref_hdr(rgb, lw, panel)


# ---- displays ----
def tv(code_or_rgbp, primaries="2020", declared=M, panel=PANEL, mode="eetf"):
    return c.pq_panel(code_or_rgbp, primaries, declared, panel, mode)


def sdr_panel(rgbp, primaries="709"):
    return c.sdr_screen(rgbp, primaries)


def hlg_panel(rgbp, peak=PANEL, gamma=None):
    return c.hlg_display(rgbp, peak, gamma)


# ---- P5 helpers ----
def p5_raw_pq(alpha, gain, rng):
    return lambda rgb: tv(dec(p5.base_layer(rgb, alpha, gain), "2020", rng))


def p5_raw_sdr(alpha, gain, rng):
    return lambda rgb: sdr_panel(dec(p5.base_layer(rgb, alpha, gain), "709", rng))


def p5_reshaped(alpha, gain):
    def fn(rgb):
        light = p5.light_from_ipt(p5.reshape_back(p5.base_layer(rgb, alpha, gain), alpha, gain))
        return c.ref_hdr(light, M, PANEL)
    return fn


def p5_matrix_no_reshape(alpha, gain):
    """The IPT matrix is applied, but the RPU curves are not."""
    def fn(rgb):
        ipt = c.dequantise(p5.base_layer(rgb, alpha, gain), 10, "full")
        return c.ref_hdr(p5.light_from_ipt(ipt), M, PANEL)
    return fn


def p5_no_crosstalk(rgb):
    ipt = p5.reshape_back(p5.base_layer(rgb))
    lmsp = c.mul(p5.YCC_TO_LMSP, ipt)
    lms = tuple(c.nits_from_pq(v) for v in lmsp)  # 2% mix not undone
    return c.ref_hdr(tuple(max(v, 0.0) for v in c.mul(p5.LMS_TO_RGB2020, lms)), M, PANEL)


def p5_ictcp_matrix(rgb):
    """Read IPT as if it were BT.2100 ICtCp: right idea, wrong matrices."""
    i, p, t = p5.reshape_back(p5.base_layer(rgb))
    return c.ref_hdr(tuple(max(v, 0.0) for v in c.rgb2020_from_ictcp((i, t, p))), M, PANEL)


# ---- tone-mappers in the model ----
def hable(x):
    a, b, cc, d, e, f = 0.15, 0.5, 0.1, 0.2, 0.02, 0.3
    return (x * (a * x + cc * b) + d * e) / (x * (a * x + b) + d * f) - e / f


def rgb_curve_sdr(curve, peak=M):
    """A curve applied to each of R, G and B on its own, then a plain clip into BT.709."""
    def fn(rgb):
        lin = tuple(curve(max(v, 0.0) / c.HDR_WHITE) for v in rgb)
        r709 = c.mul(c.M2020_TO_709, lin)
        return c.to2020(tuple(min(max(v, 0.0), 1.0) * 100 for v in r709))
    return fn


def reinhard_rgb(v):
    return v / (1 + v) * 1.0 * (1 + 1 / (M / c.HDR_WHITE) ** 2 * v)


def hable_rgb(v):
    return hable(v * 2.0) / hable(M / c.HDR_WHITE * 2.0)


# ---- overlays ----
def blend_set():
    """(name, group, (foreground SDR linear 0..100 grey, alpha, background grey nits))."""
    out = []
    for bg in (0.1, 26.0, 203.0, 1000.0, 4000.0):
        out.append((f"50% scrim over {bg:g} nits", "scrim", (0.0, 0.5, bg)))
        out.append((f"white text 90% over {bg:g} nits", "text", (100.0, 0.9, bg)))
    return out


def blend_correct(rgb):
    fg, a, bg = rgb
    bg_shown = c.ref_hdr((bg, bg, bg), M, PANEL)[0]
    v = a * fg * c.HDR_WHITE / 100 + (1 - a) * bg_shown
    return (v, v, v)


def blend_gamma(rgb):
    """Blend the SDR code value straight into the PQ code value."""
    fg, a, bg = rgb
    fgp = c.pq_from_nits(fg * c.HDR_WHITE / 100)
    bgp = c.pq_from_nits(c.ref_hdr((bg, bg, bg), M, PANEL)[0])
    v = c.nits_from_pq(a * fgp + (1 - a) * bgp)
    return (v, v, v)


def ui_set():
    """UI colours, stored as BT.2020 light at SDR 100-nit level."""
    out = []
    for name, r, g, b in [("UI white", 255, 255, 255), ("subtitle white", 235, 235, 235),
                          ("accent token d0d0d0", 208, 208, 208), ("muted text 808080", 128, 128, 128),
                          ("subtitle yellow", 255, 235, 60), ("sample red accent", 220, 60, 60),
                          ("sample blue accent", 60, 110, 240), ("sample green accent", 60, 190, 100)]:
        lin = tuple(content.srgb_linear(v) * 100 for v in (r, g, b))
        out.append((name, "ui", c.to2020(lin)))
    return out


def ui_code(rgb):
    return tuple((max(min(v, 100.0), 0.0) / 100) ** (1 / 2.2) for v in c.to709(rgb))


SETS = {"hdr": content.hdr_patches, "hlg": content.hlg_patches, "sdr": content.sdr_patches,
        "ui": ui_set, "blend": blend_set,
        "dim": lambda: [(n, g, tuple(min(v, 800.0) for v in rgb)) for n, g, rgb in content.hdr_patches()]}
SCENES = {"hdr": content.hdr_scene, "hlg": content.hlg_scene, "sdr": content.sdr_scene,
          "dim": lambda: [tuple(min(v, 800.0) for v in p) for p in content.hdr_scene()]}


class S:
    def __init__(self, id, family, title, src, fn, ref, sdr=False, when="", action="", dev="", note=""):
        self.id, self.family, self.title, self.src = id, family, title, src
        self.fn, self.ref, self.sdr = fn, ref, sdr
        self.when, self.action, self.dev, self.note = when, action, dev, note
        self.floor = SDR_FLOOR if sdr else HDR_FLOOR


def all_scenarios():
    r = []

    def add(*a, **k):
        r.append(S(*a, **k))

    # ======= Controls =======
    add("C1", "Control", "HDR10 on an ideal 4,000-nit PQ display", "hdr",
        lambda x: tv(dec(hdr10(x)), mode="ideal"), ref_identity, note="must pass: only 10-bit rounding")
    add("C2", "Control", "HDR10, right metadata, 1,000-nit TV, BT.2390 roll-off", "hdr",
        lambda x: tv(dec(hdr10(x))), ref_hdr1000, note="must pass")
    add("C3", "Control", "SDR BT.709 on an SDR screen", "sdr",
        lambda x: sdr_panel(dec(sdr709(x), "709", bits=8)), ref_identity, sdr=True, note="must pass: 8-bit rounding")
    add("C4", "Control", "HLG on a 1,000-nit HLG display", "hlg",
        lambda x: hlg_panel(dec(hlg(x))), ref_identity, note="must pass")
    add("C5", "Control", "Profile 5 correctly reshaped, stock metadata, HDR display", "hdr",
        p5_reshaped(1.0, 1.0), ref_hdr1000, note="must pass")
    add("C6", "Control", "Profile 5, reshaping modelled and undone, HDR display", "hdr",
        p5_reshaped(1.1, 1.3), ref_hdr1000, note="must pass")
    add("C7", "Control", "Sensitivity: 1% too bright", "hdr",
        lambda x: tuple(v * 1.01 for v in ref_hdr1000(x)), ref_hdr1000, note="must pass: small change stays small")
    add("C8", "Control", "Known wrong: R, G and B swapped", "hdr",
        lambda x: (lambda t: (t[1], t[2], t[0]))(ref_hdr1000(x)), ref_hdr1000, note="must fail")
    add("C9", "Control", "Known wrong: everything one stop too dark", "hdr",
        lambda x: tuple(v * 0.5 for v in ref_hdr1000(x)), ref_hdr1000, note="must fail")

    # ======= 1. Profile 5 =======
    w_raw = "A profile 5 stream reaches a decoder that doesn't apply Dolby Vision, on a device or path that plays it as plain HEVC. Also our server if it copied or re-encoded without reshaping."
    a_raw = "Never send profile 5 to anything but a confirmed DV path. Keep Mutant::P5HasBaseLayer failing in golden tests."
    add("1a", "1 Profile 5", "P5 base layer read as narrow PQ BT.2020, no reshaping", "hdr",
        p5_raw_pq(1.0, 1.0, "narrow"), ref_hdr1000, when=w_raw, action=a_raw, dev="D2")
    add("1b", "1 Profile 5", "P5 base layer read as full-range PQ BT.2020, no reshaping", "hdr",
        p5_raw_pq(1.0, 1.0, "full"), ref_hdr1000, when=w_raw, action=a_raw, dev="D2")
    add("1c", "1 Profile 5", "As 1b with a modelled reshape, I power 1.1, chroma gain 1.3", "hdr",
        p5_raw_pq(1.1, 1.3, "full"), ref_hdr1000, when=w_raw, action=a_raw, dev="D2")
    add("1d", "1 Profile 5", "As 1b with a modelled reshape, I power 0.9, chroma gain 1.3", "hdr",
        p5_raw_pq(0.9, 1.3, "full"), ref_hdr1000, when=w_raw, action=a_raw, dev="D2")
    add("1e", "1 Profile 5", "P5 base layer read as BT.709 SDR on an SDR screen", "hdr",
        p5_raw_sdr(1.0, 1.0, "narrow"), ref_sdr4000, sdr=True, when=w_raw, action=a_raw, dev="D2")
    add("1f", "1 Profile 5", "IPT matrix applied, RPU curves skipped, I power 1.1, gain 1.3", "hdr",
        p5_matrix_no_reshape(1.1, 1.3), ref_hdr1000,
        when="Our own converter reads the matrix but drops the per-scene curves.",
        action="A P5 converter must apply RPU curves. Test it with a non-identity RPU.", dev="D3")
    add("1g", "1 Profile 5", "Reshaped, but the 2% crosstalk mix not undone", "hdr",
        p5_no_crosstalk, ref_hdr1000, when="Our converter takes a shortcut.",
        action="Use the RPU's rgb_to_lms values.", dev="D3")
    add("1h", "1 Profile 5", "Reshaped, but read with BT.2100 ICtCp matrices", "hdr",
        p5_ictcp_matrix, ref_hdr1000, when="Our converter treats IPT as ICtCp, an easy mistake.",
        action="Use the RPU's own matrices, not ICtCp.", dev="D3")
    add("1i", "1 Profile 5", "Correctly converted to HDR10, then sent to an SDR screen", "hdr",
        lambda x: sdr_panel(dec(hdr10(p5.light_from_ipt(p5.reshape_back(p5.base_layer(x)))))), ref_sdr4000, sdr=True,
        when="Unknown screen, guess HDR, guess wrong, with a correct P5 converter.",
        action="Same numbers as 3a, so the P5 guess is no riskier than the HDR10 guess.", dev="D1")
    add("1j", "1 Profile 5", "Correctly converted and tone-mapped to SDR, SDR screen", "hdr",
        lambda x: c.ref_sdr(p5.light_from_ipt(p5.reshape_back(p5.base_layer(x))), M), ref_sdr4000, sdr=True,
        when="The engine's working call, on a screen that really is SDR.",
        action="Keep, but only once a real converter exists.", dev="D3")

    # ======= 2. Base layers =======
    add("2a", "2 DV base layers", "Profile 8.1 or 7 base layer shown as HDR10, RPU ignored", "hdr",
        lambda x: tv(dec(hdr10(x))), ref_hdr1000,
        when="DV can't reach the screen and the base layer is used. Compared with the HDR10 grade of the same picture.",
        action="Safe. Keep the base-layer rule. The picture is the HDR10 grade, not the DV one.", dev="D4",
        note="assumes the base layer is a true HDR10 grade, so this is a floor")
    add("2b", "2 DV base layers", "Same, compared with a DV per-scene map on a dim scene", "dim",
        lambda x: tv(dec(hdr10(x)), declared=M), per_scene(800.0, PANEL),
        when="Same path, a scene peaking at 800 nits. DV would keep it, a static TV curve rolls it off.",
        action="Expected loss. Report it in the stream panel, don't call it wrong colour.", dev="D4",
        note="stands in for losing DV per-scene mapping")
    add("2c", "2 DV base layers", "Profile 8.4 HLG base layer, HDR10-only TV stays in SDR mode", "hlg",
        lambda x: sdr_panel(dec(hlg(x)), "2020"), ref_identity,
        when="HLG sent to a TV that takes PQ but not HLG, and the TV treats it as SDR BT.2020.",
        action="Convert HLG to PQ when the screen is known PQ-only.", dev="D5",
        note="reference is the 1,000-nit HLG picture, so part of this is lost range")
    add("2d", "2 DV base layers", "Profile 8.4 or HLG converted properly to PQ, HDR10 TV", "hlg",
        lambda x: tv(dec(hdr10(hlg_panel(dec(hlg(x))))), declared=1000.0), ref_identity,
        when="The server or client rewrites HLG to PQ for an HDR10-only screen.",
        action="Use this route for known HDR10-only screens. Today hlg_path sends HLG as SDR there.", dev="D5",
        note="must pass")
    add("2e", "2 DV base layers", "Profile 8.4 or HLG on an SDR BT.709 screen, no conversion", "hlg",
        lambda x: sdr_panel(dec(hlg(x)), "709"), ref_sdr1000, sdr=True,
        when="Engine's Picture::HlgAsSdr when the path ignores BT.2020.",
        action="Convert primaries at least. Don't call this the correct picture.", dev="D6")

    # ======= 3. HDR10 =======
    a_blind = "Don't send PQ blind unless the platform is known to convert or the screen said yes."
    add("3a", "3 HDR10", "HDR10 code values on an SDR BT.709 screen, no tone-map, no signal", "hdr",
        lambda x: sdr_panel(dec(hdr10(x))), ref_sdr4000, sdr=True,
        when="Unknown screen, guess HDR, guess wrong, and nothing in the chain converts.",
        action=a_blind, dev="D1")
    add("3b", "3 HDR10", "As 3a, and the screen also uses the BT.709 matrix", "hdr",
        lambda x: sdr_panel(dec(hdr10(x), "709")), ref_sdr4000, sdr=True,
        when="As 3a, with YCbCr passed through to the screen.", action=a_blind, dev="D1")
    add("3c", "3 HDR10", "HDR10 on a TV that hard-clips at 1,000 nits, no roll-off", "hdr",
        lambda x: tv(dec(hdr10(x)), mode="clip"), ref_hdr1000,
        when="A TV in a game mode, or one with dynamic tone-mapping off.",
        action="Nothing the engine can do. Not a bug in our path.", dev="D7")
    add("3d", "3 HDR10", "4,000-nit master, metadata missing, TV assumes 1,000", "hdr",
        lambda x: tv(dec(hdr10(x)), declared=1000.0), ref_hdr1000,
        when="Our remux or a re-encode drops ST 2086 and MaxCLL.",
        action="Golden test: remux keeps ST 2086 and MaxCLL, byte for byte.", dev="D7")
    add("3e", "3 HDR10", "1,000-nit master, metadata says 4,000, 600-nit TV", "hlg",
        lambda x: tv(dec(hdr10(x)), declared=M, panel=600.0), per_scene(1000.0, 600.0),
        when="Wrong metadata in the file, or written by us.",
        action="Pass through what the file says. If we write it, measure MaxCLL.", dev="D7")
    add("3f", "3 HDR10", "1,000-nit master, metadata says 10,000, 600-nit TV", "hlg",
        lambda x: tv(dec(hdr10(x)), declared=10000.0, panel=600.0), per_scene(1000.0, 600.0),
        when="A default of 10,000 written by an encoder.",
        action="Never write a default of 10,000 in our re-encodes.", dev="D7")
    add("3g", "3 HDR10", "4,000-nit master, metadata missing, 600-nit TV clips above 1,000", "hdr",
        lambda x: tv(dec(hdr10(x)), declared=1000.0, panel=600.0), per_scene(M, 600.0),
        when="As 3d on a dimmer TV.", action="As 3d.", dev="D7")
    add("3h", "3 HDR10", "HDR10+ ignored on a 1,000-nit TV, 800-nit scene, static 4,000", "dim",
        lambda x: tv(dec(hdr10(x)), declared=M), per_scene(800.0, PANEL),
        when="HDR10+ file on a screen or path that only reads static metadata.",
        action="Fine to send. Note 'HDR10+ not used' in the stream panel.", dev="D8")
    add("3i", "3 HDR10", "HDR10+ ignored on a 600-nit TV, 800-nit scene, static 4,000", "dim",
        lambda x: tv(dec(hdr10(x)), declared=M, panel=600.0), per_scene(800.0, 600.0),
        when="As 3h on a dimmer TV.", action="As 3h.", dev="D8")

    add("3j", "3 HDR10", "1,000-nit HDR10 master on an SDR BT.709 screen, no tone-map", "hlg",
        lambda x: sdr_panel(dec(hdr10(x))), ref_sdr1000, sdr=True,
        when="As 3a. The more common master, for comparison with HLG rows.",
        action=a_blind, dev="D1")

    # ======= 4. HLG =======
    add("4a", "4 HLG", "HLG on an SDR BT.2020-aware screen, no conversion", "hlg",
        lambda x: sdr_panel(dec(hlg(x)), "2020"), ref_sdr1000, sdr=True,
        when="Unknown screen, send HLG, it's SDR but reads BT.2020 correctly (few do).",
        action="Acceptable. This is HLG's designed fallback.", dev="D6",
        note="the only case the engine's 'made to look right' comment covers")
    add("4b", "4 HLG", "HLG on an SDR P3 phone or laptop panel, read as gamma", "hlg",
        lambda x: sdr_panel(dec(hlg(x)), "p3"), ref_sdr1000, sdr=True,
        when="A wide-colour SDR screen with no BT.2020 handling.",
        action="Convert primaries.", dev="D6")
    add("4c", "4 HLG", "HLG read as PQ on a PQ-only path", "hlg",
        lambda x: tv(dec(hlg(x)), declared=M), ref_identity,
        when="A chain that forces PQ mode and drops the HLG flag, or a mistaken 'HDR is PQ' shortcut in our code.",
        action="Test our own code path. Convert HLG to PQ rather than relabel it.", dev="D5")
    add("4d", "4 HLG", "HLG with system gamma 1.0 instead of 1.2", "hlg",
        lambda x: hlg_panel(dec(hlg(x)), gamma=1.0), ref_identity,
        when="A display or shader with no HLG system gamma.",
        action="Client tone-map shaders must apply the BT.2100 gamma.", dev="D5")
    add("4e", "4 HLG", "HLG with system gamma 1.4 instead of 1.2", "hlg",
        lambda x: hlg_panel(dec(hlg(x)), gamma=1.4), ref_identity,
        when="A display using a gamma for a far brighter panel.",
        action="As 4d.", dev="D5")
    add("4f", "4 HLG", "HLG on a 400-nit display using fixed gamma 1.2, not 1.03", "hlg",
        lambda x: hlg_panel(dec(hlg(x)), peak=400.0, gamma=1.2),
        lambda x: hlg_panel(dec(hlg(x)), peak=400.0),
        when="A client shader hard-codes gamma 1.2.", action="Use the formula with the real panel peak.", dev="D5")
    add("4g", "4 HLG", "HLG properly converted to SDR BT.709", "hlg",
        lambda x: c.ref_sdr(hlg_panel(dec(hlg(x))), 1000.0), ref_sdr1000, sdr=True,
        when="Known SDR screen, and we convert.", action="The right answer for a known SDR screen.", dev="D6")

    # ======= 5. Colour-signal mistakes =======
    add("5a", "5 Signal mistakes", "BT.2020 treated as BT.709 primaries, HDR10 on HDR TV", "hdr",
        lambda x: tv(dec(hdr10(x)), primaries="709"), ref_hdr1000,
        when="Primaries tag lost or ignored, on a TV or by us in HLS.",
        action="Golden test: output tags equal input tags on every path.", dev="D9")
    add("5b", "5 Signal mistakes", "BT.709 treated as BT.2020, SDR on a wide-gamut screen", "sdr",
        lambda x: sdr_panel(dec(sdr709(x), "709", bits=8), "2020"), ref_identity, sdr=True,
        when="Wrong tag on SDR, or a compositor that skips the conversion.",
        action="Convert or tag properly. Same test as 5a.", dev="D9")
    add("5c", "5 Signal mistakes", "PQ treated as SDR gamma, primaries still BT.2020", "hdr",
        lambda x: sdr_panel(dec(hdr10(x)), "2020"), ref_sdr4000, sdr=True,
        when="Transfer tag lost, on a wide-gamut screen.",
        action="See 5k for the rule on missing tags.", dev="D1")
    add("5d", "5 Signal mistakes", "SDR gamma treated as PQ, BT.2020, TV in HDR mode", "sdr",
        lambda x: tv(dec(sdr709(x), "709", bits=8), primaries="2020", declared=M), sdr_on_hdr,
        when="SDR frames tagged as HDR, or display stuck in HDR mode.",
        action="Never tag SDR as HDR. See 8b.", dev="D10")
    add("5e", "5 Signal mistakes", "Limited range read as full, SDR", "sdr",
        lambda x: sdr_panel(dec(sdr709(x), "709", "full", 8)), ref_identity, sdr=True,
        when="Range flag wrong or ignored, common with HDMI RGB and some decoders.",
        action="Golden test on range flags. Pass flags through.", dev="D11")
    add("5f", "5 Signal mistakes", "Full range read as limited, SDR", "sdr",
        lambda x: sdr_panel(dec(sdr709(x, rng="full"), "709", "narrow", 8)), ref_identity, sdr=True,
        when="A full-range source, like a screen recording, read as limited.",
        action="As 5e.", dev="D11")
    add("5g", "5 Signal mistakes", "Limited range read as full, HDR10", "hdr",
        lambda x: tv(dec(hdr10(x), "2020", "full")), ref_hdr1000,
        when="As 5e on HDR.", action="As 5e.", dev="D11")
    add("5h", "5 Signal mistakes", "Full range read as limited, HDR10", "hdr",
        lambda x: tv(dec(hdr10(x, rng="full"), "2020", "narrow")), ref_hdr1000,
        when="As 5f on HDR. SRV-002 saw ExoPlayer report 'Full range' on a limited stream.",
        action="As 5e. Check what ExoPlayer really does on a device.", dev="D11")
    add("5i", "5 Signal mistakes", "BT.709 content decoded with the BT.601 matrix", "sdr",
        lambda x: sdr_panel(dec(sdr709(x, "709"), "601", bits=8)), ref_identity, sdr=True,
        when="Missing matrix tag and a size-based guess that picks SD.",
        action="Default by height: 720 and up is BT.709, below is BT.601.", dev="D9")
    add("5j", "5 Signal mistakes", "BT.601 content decoded with the BT.709 matrix", "sdr",
        lambda x: sdr_panel(dec(sdr709(x, "601"), "709", bits=8)), ref_identity, sdr=True,
        when="SD file with missing tag, always decoded as BT.709.", action="As 5i.", dev="D9")
    add("5k", "5 Signal mistakes", "Untagged HDR10 assumed SDR BT.709, our current default", "hdr",
        lambda x: sdr_panel(dec(hdr10(x), "709")), ref_sdr4000, sdr=True,
        when="A PQ file missing colour tags. core-mediainfo reads anything but PQ or HLG as SDR.",
        action="If tags are missing and ST 2086 or MaxCLL is present, treat as PQ. Log it.", dev="D9",
        note="same pipeline as 3b")
    add("5l", "5 Signal mistakes", "Untagged 10-bit SDR assumed HDR10", "sdr",
        lambda x: tv(dec(sdr709(x, bits=10), "2020", bits=10), declared=M), sdr_on_hdr,
        when="A player that treats 10-bit as meaning HDR.",
        action="Never infer HDR from bit depth. Keep the current default for files with no HDR evidence.", dev="D9")
    add("5m", "5 Signal mistakes", "Untagged 10-bit SDR assumed SDR BT.709", "sdr",
        lambda x: sdr_panel(dec(sdr709(x, bits=10), "709", bits=10)), ref_identity, sdr=True,
        when="The usual case: re-encoded SDR, often anime.", action="Current default. Correct.", dev="D9")
    add("5n", "5 Signal mistakes", "HDR10 with the BT.709 matrix on an HDR TV", "hdr",
        lambda x: tv(dec(hdr10(x), "709")), ref_hdr1000,
        when="Matrix tag missing, transfer tag right.", action="Same test as 5a.", dev="D9")

    # ======= 6. Tone-mapping, the model's part =======
    add("6a", "6 Tone-map (model)", "Second standard's SDR picture: BT.2446-1 Method A vs reference", "hdr",
        lambda x: c.ref_sdr_2446a(x, M), ref_sdr4000, sdr=True,
        when="Any server tone-map. This shows how far two published methods differ.",
        action="Below this gap, calling a tone-map wrong is a matter of taste.", dev="D3",
        note="not an error: the distance between two reasonable pictures")
    add("6c", "6 Tone-map (model)", "BT.2446-1 Method A vs reference, 1,000-nit master, its intended peak", "hlg",
        lambda x: c.ref_sdr_2446a(x, 1000.0), ref_sdr1000, sdr=True,
        when="As 6a at the peak BT.2446 is written for.",
        action="As 6a.", dev="D3", note="not an error: the distance between two reasonable pictures")
    add("6b", "6 Tone-map (model)", "Hable on each of R, G, B, then BT.709 clip, vs reference", "hdr",
        rgb_curve_sdr(hable_rgb), ref_sdr4000, sdr=True,
        when="Simple per-channel server tone-map.", action="See section on tone-map operators.", dev="D3")

    # ======= 7. Overlays =======
    ui_when = "Subtitles and player controls over HDR, where our code composites: mpv's on-screen layer, Android surface overlays, burn-in."
    add("7a", "7 Overlays", "SDR UI code values written straight into a PQ layer", "ui",
        lambda x: tv(ui_code(x), primaries="2020", declared=M), sdr_on_hdr, when=ui_when,
        action="All UI goes through one 'SDR to display' step. Test it with a pixel readback.", dev="D12")
    add("7b", "7 Overlays", "SDR white shown at 100 nits on PQ, not 203", "ui",
        lambda x: tuple(v for v in x), sdr_on_hdr, when=ui_when,
        action="Anchor at 203 nits (BT.2408), or the platform's reference white.", dev="D12")
    add("7c", "7 Overlays", "SDR white stretched to the panel peak, 1,000 nits", "ui",
        lambda x: tuple(v * 10 for v in x), sdr_on_hdr, when=ui_when,
        action="Never scale UI by display peak.", dev="D12")
    add("7d", "7 Overlays", "UI BT.709 colours not converted to BT.2020 (right brightness)", "ui",
        lambda x: tuple(v * 2.03 for v in c.to709(x)), sdr_on_hdr, when=ui_when,
        action="Same one step as 7a.", dev="D12")
    add("7e", "7 Overlays", "Scrim and text blended in PQ code values, not linear light", "blend",
        blend_gamma, blend_correct, when=ui_when + " A shader blending in the wrong space.",
        action="Blend in linear light, or the platform's blend space, and test with scrim patches.", dev="D12")
    add("7f", "7 Overlays", "SDR UI code values written straight into an HLG layer", "ui",
        lambda x: hlg_panel(ui_code(x)), sdr_on_hdr, when=ui_when + " HLG video.",
        action="SDR white goes to HLG 75%.", dev="D12")
    add("7g", "7 Overlays", "UI correctly mapped to 203 nits, then through TV roll-off", "ui",
        lambda x: tuple(min(v * 2.03, PANEL) for v in x), sdr_on_hdr, when="The correct path, as a control.",
        action="This is the target.", dev="D12", note="must pass")

    # ======= 8. Display mode =======
    add("8a", "8 Display mode", "Display stays SDR while HDR frames arrive", "hdr",
        lambda x: sdr_panel(dec(hdr10(x))), ref_sdr4000, sdr=True,
        when="Mode switch refused or not requested, app still sends PQ.",
        action="Check the mode after a request. On failure, re-decide, don't keep sending PQ.", dev="D1",
        note="same pipeline as 3a")
    add("8b", "8 Display mode", "Display in HDR while SDR frames arrive, no conversion", "sdr",
        lambda x: tv(dec(sdr709(x), "709", bits=8), primaries="709", declared=M), sdr_on_hdr,
        when="Video ends or a trailer starts, and the display doesn't return to SDR.",
        action="Switch mode back before SDR frames, or convert them.", dev="D10")
    add("8c", "8 Display mode", "Display in HDR, SDR converted properly to 203-nit PQ", "sdr",
        lambda x: tv(dec(hdr10(sdr_on_hdr(sdr_panel(dec(sdr709(x), "709", bits=8)))))), sdr_on_hdr,
        when="tvOS or Android with the mode locked to HDR, system converts.",
        action="Fine.", dev="D10", note="control")
    add("8d", "8 Display mode", "Display in HDR, SDR at 100 nits absolute instead of 203", "sdr",
        lambda x: tuple(v for v in x), sdr_on_hdr,
        when="A converter using 100 nits as SDR white.", action="Anchor at 203 nits.", dev="D10")
    add("8e", "8 Display mode", "SDR tone-map on an HDR-capable TV in SDR mode, vs its HDR picture", "hdr",
        ref_sdr4000, ref_hdr1000,
        when="Unknown screen, send SDR, it could have done HDR. The fallback's cost.",
        action="Accept for Unknown. Upgrade once the screen says yes.", dev="D1",
        note="right hues, less range. A level difference, not a colour fault")
    add("8f", "8 Display mode", "SDR tone-map shown on HDR TV via correct conversion, 203 anchor", "hdr",
        lambda x: tuple(v * 2.03 for v in ref_sdr4000(x)), ref_hdr1000,
        when="As 8e where the system converts SDR for an HDR-mode TV.",
        action="As 8e.", dev="D1", note="the fair version of the fallback's cost")
    return r
