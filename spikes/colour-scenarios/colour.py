"""Colour maths for the colour-scenarios spike. Standard library only.

Everything is written from the published standards:
  SMPTE ST 2084 (PQ), ITU-R BT.2100 (PQ, HLG, ICtCp), BT.709, BT.2020, BT.1886,
  BT.601, BT.2124 (Delta E ITP), BT.2390 (EETF, the reference roll-off),
  BT.2408 (203-nit reference white), BT.2446 Method A (second SDR reference),
  CIEDE2000 (Sharma, Wu and Dalal 2005), Ebner and Fairchild 1998 (IPT).
Light is in nits (cd/m2). Linear RGB triples are plain tuples.
"""
import math

# ---------- PQ, SMPTE ST 2084 ----------
M1 = 2610 / 16384
M2 = 2523 / 4096 * 128
C1 = 3424 / 4096
C2 = 2413 / 4096 * 32
C3 = 2392 / 4096 * 32


def pq_from_nits(l):
    """Inverse EOTF: nits to signal 0..1."""
    if l <= 0:
        return 0.0
    y = (min(l, 10000.0) / 10000.0) ** M1
    return ((C1 + C2 * y) / (1 + C3 * y)) ** M2


def nits_from_pq(e):
    """EOTF: signal 0..1 to nits. Below-zero signal gives 0, above-one is clipped."""
    if e <= 0:
        return 0.0
    p = min(e, 1.0) ** (1 / M2)
    return 10000.0 * (max(p - C1, 0.0) / (C2 - C3 * p)) ** (1 / M1)


# ---------- HLG, BT.2100 ----------
HA = 0.17883277
HB = 1 - 4 * HA
HC = 0.5 - HA * math.log(4 * HA)


def hlg_oetf(e):
    """Scene light 0..1 to signal 0..1."""
    if e <= 0:
        return 0.0
    if e <= 1 / 12:
        return math.sqrt(3 * e)
    return HA * math.log(12 * e - HB) + HC


def hlg_inv_oetf(s):
    if s <= 0:
        return 0.0
    if s <= 0.5:
        return s * s / 3
    return (math.exp((s - HC) / HA) + HB) / 12


def hlg_gamma(peak):
    """BT.2100 extended system gamma for a display of this peak."""
    return 1.2 + 0.42 * math.log10(peak / 1000.0)


LUMA_2020 = (0.2627, 0.6780, 0.0593)
LUMA_709 = (0.2126, 0.7152, 0.0722)
LUMA_601 = (0.299, 0.587, 0.114)


def hlg_display(signal, peak=1000.0, gamma=None, luma=LUMA_2020):
    """HLG signal R'G'B' to display light, per BT.2100 (black lift ignored)."""
    if gamma is None:
        gamma = hlg_gamma(peak)
    e = [hlg_inv_oetf(min(max(s, 0.0), 1.0)) for s in signal]
    ys = luma[0] * e[0] + luma[1] * e[1] + luma[2] * e[2]
    if ys <= 0:
        return (0.0, 0.0, 0.0)
    k = peak * ys ** (gamma - 1)
    return (k * e[0], k * e[1], k * e[2])


def hlg_signal_from_display(rgb, peak=1000.0, gamma=None):
    """Display light to HLG signal: the inverse of hlg_display."""
    if gamma is None:
        gamma = hlg_gamma(peak)
    r, g, b = [max(c, 0.0) / peak for c in rgb]
    yd = LUMA_2020[0] * r + LUMA_2020[1] * g + LUMA_2020[2] * b
    if yd <= 0:
        return (0.0, 0.0, 0.0)
    ys = yd ** (1 / gamma)
    k = ys ** (1 - gamma)
    return (hlg_oetf(k * r), hlg_oetf(k * g), hlg_oetf(k * b))


# ---------- Matrices ----------
def mul(m, v):
    return (m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
            m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
            m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2])


def matmul(a, b):
    return [[sum(a[i][k] * b[k][j] for k in range(3)) for j in range(3)] for i in range(3)]


def inv(m):
    a, b, c = m[0]
    d, e, f = m[1]
    g, h, i = m[2]
    det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g)
    return [[(e * i - f * h) / det, (c * h - b * i) / det, (b * f - c * e) / det],
            [(f * g - d * i) / det, (a * i - c * g) / det, (c * d - a * f) / det],
            [(d * h - e * g) / det, (b * g - a * h) / det, (a * e - b * d) / det]]


def rgb_to_xyz_matrix(prim, white=(0.3127, 0.3290)):
    def xyz(x, y):
        return (x / y, 1.0, (1 - x - y) / y)
    r, g, b = xyz(*prim[0]), xyz(*prim[1]), xyz(*prim[2])
    m = [[r[0], g[0], b[0]], [r[1], g[1], b[1]], [r[2], g[2], b[2]]]
    s = mul(inv(m), xyz(*white))
    return [[m[i][j] * s[j] for j in range(3)] for i in range(3)]


PRIM_709 = ((0.64, 0.33), (0.30, 0.60), (0.15, 0.06))
PRIM_2020 = ((0.708, 0.292), (0.170, 0.797), (0.131, 0.046))
PRIM_P3 = ((0.68, 0.32), (0.265, 0.69), (0.15, 0.06))
RGB709_TO_XYZ = rgb_to_xyz_matrix(PRIM_709)
RGB2020_TO_XYZ = rgb_to_xyz_matrix(PRIM_2020)
RGBP3_TO_XYZ = rgb_to_xyz_matrix(PRIM_P3)
XYZ_TO_2020 = inv(RGB2020_TO_XYZ)
XYZ_TO_709 = inv(RGB709_TO_XYZ)
M709_TO_2020 = matmul(XYZ_TO_2020, RGB709_TO_XYZ)
M2020_TO_709 = inv(M709_TO_2020)
MP3_TO_2020 = matmul(XYZ_TO_2020, RGBP3_TO_XYZ)


def to2020(rgb709):
    return mul(M709_TO_2020, rgb709)


def to709(rgb2020):
    return mul(M2020_TO_709, rgb2020)


# ---------- ICtCp and Delta E ITP, BT.2100 and BT.2124 ----------
RGB_TO_LMS = [[1688 / 4096, 2146 / 4096, 262 / 4096],
              [683 / 4096, 2951 / 4096, 462 / 4096],
              [99 / 4096, 309 / 4096, 3688 / 4096]]
LMS_TO_RGB = inv(RGB_TO_LMS)
LMSP_TO_ICTCP = [[0.5, 0.5, 0.0],
                 [6610 / 4096, -13613 / 4096, 7003 / 4096],
                 [17933 / 4096, -17390 / 4096, -543 / 4096]]
ICTCP_TO_LMSP = inv(LMSP_TO_ICTCP)


def ictcp(rgb2020):
    lms = mul(RGB_TO_LMS, rgb2020)
    return mul(LMSP_TO_ICTCP, tuple(pq_from_nits(c) for c in lms))


def rgb2020_from_ictcp(itp):
    lmsp = mul(ICTCP_TO_LMSP, itp)
    return mul(LMS_TO_RGB, tuple(nits_from_pq(c) for c in lmsp))


def de_itp(a, b, floor=0.0):
    """Delta E ITP (BT.2124) between two BT.2020 linear-light colours in nits.

    `floor` is a display black level, added to both colours in nits.
    """
    if floor:
        a = (a[0] + floor, a[1] + floor, a[2] + floor)
        b = (b[0] + floor, b[1] + floor, b[2] + floor)
    x, y = ictcp(a), ictcp(b)
    return 720 * math.sqrt((x[0] - y[0]) ** 2 + (0.5 * (x[1] - y[1])) ** 2 + (x[2] - y[2]) ** 2)


def itp_parts(rgb2020, floor=0.0):
    i, ct, cp = ictcp((rgb2020[0] + floor, rgb2020[1] + floor, rgb2020[2] + floor))
    return i, 0.5 * ct, cp


# ---------- CIELAB and CIEDE2000, for SDR ----------
def lab_from_2020(rgb2020, white=100.0, floor=0.0):
    x, y, z = mul(RGB2020_TO_XYZ, tuple(c + floor for c in rgb2020))
    xn, yn, zn = 0.95047 * white, white, 1.08883 * white

    def f(t):
        return t ** (1 / 3) if t > (6 / 29) ** 3 else t / (3 * (6 / 29) ** 2) + 4 / 29
    fx, fy, fz = f(x / xn), f(y / yn), f(z / zn)
    return 116 * fy - 16, 500 * (fx - fy), 200 * (fy - fz)


def ciede2000(l1, l2):
    L1, a1, b1 = l1
    L2, a2, b2 = l2
    c1, c2 = math.hypot(a1, b1), math.hypot(a2, b2)
    cbar = (c1 + c2) / 2
    g = 0.5 * (1 - math.sqrt(cbar ** 7 / (cbar ** 7 + 25 ** 7)))
    a1p, a2p = (1 + g) * a1, (1 + g) * a2
    c1p, c2p = math.hypot(a1p, b1), math.hypot(a2p, b2)
    h1 = math.degrees(math.atan2(b1, a1p)) % 360 if c1p else 0.0
    h2 = math.degrees(math.atan2(b2, a2p)) % 360 if c2p else 0.0
    dL = L2 - L1
    dC = c2p - c1p
    if c1p * c2p == 0:
        dh = 0.0
    else:
        dh = h2 - h1
        if dh > 180:
            dh -= 360
        elif dh < -180:
            dh += 360
    dH = 2 * math.sqrt(c1p * c2p) * math.sin(math.radians(dh / 2))
    Lb = (L1 + L2) / 2
    Cb = (c1p + c2p) / 2
    if c1p * c2p == 0:
        hb = h1 + h2
    elif abs(h1 - h2) <= 180:
        hb = (h1 + h2) / 2
    elif h1 + h2 < 360:
        hb = (h1 + h2 + 360) / 2
    else:
        hb = (h1 + h2 - 360) / 2
    t = (1 - 0.17 * math.cos(math.radians(hb - 30)) + 0.24 * math.cos(math.radians(2 * hb))
         + 0.32 * math.cos(math.radians(3 * hb + 6)) - 0.20 * math.cos(math.radians(4 * hb - 63)))
    dtheta = 30 * math.exp(-(((hb - 275) / 25) ** 2))
    rc = 2 * math.sqrt(Cb ** 7 / (Cb ** 7 + 25 ** 7))
    sl = 1 + 0.015 * (Lb - 50) ** 2 / math.sqrt(20 + (Lb - 50) ** 2)
    sc = 1 + 0.045 * Cb
    sh = 1 + 0.015 * Cb * t
    rt = -math.sin(math.radians(2 * dtheta)) * rc
    return math.sqrt((dL / sl) ** 2 + (dC / sc) ** 2 + (dH / sh) ** 2
                     + rt * (dC / sc) * (dH / sh))


# ---------- YCbCr coding ----------
MATRIX = {"2020": LUMA_2020, "709": LUMA_709, "601": LUMA_601}


def rgb_to_ycc(rgbp, matrix):
    kr, kg, kb = MATRIX[matrix]
    y = kr * rgbp[0] + kg * rgbp[1] + kb * rgbp[2]
    return y, (rgbp[2] - y) / (2 * (1 - kb)), (rgbp[0] - y) / (2 * (1 - kr))


def ycc_to_rgb(ycc, matrix):
    kr, kg, kb = MATRIX[matrix]
    y, cb, cr = ycc
    r = y + 2 * (1 - kr) * cr
    b = y + 2 * (1 - kb) * cb
    return r, (y - kr * r - kb * b) / kg, b


def quantise(ycc, bits=10, rng="narrow"):
    """Normalised Y'CbCr to integer codes, with the standard clipping."""
    top = (1 << bits) - 1
    s = 1 << (bits - 8)
    y, cb, cr = ycc
    if rng == "narrow":
        code = (round(219 * s * y + 16 * s), round(224 * s * cb + 128 * s),
                round(224 * s * cr + 128 * s))
    else:
        code = (round(top * y), round(top * cb + (1 << (bits - 1))),
                round(top * cr + (1 << (bits - 1))))
    return tuple(min(max(c, 0), top) for c in code)


def dequantise(code, bits=10, rng="narrow"):
    top = (1 << bits) - 1
    s = 1 << (bits - 8)
    if rng == "narrow":
        return ((code[0] - 16 * s) / (219 * s), (code[1] - 128 * s) / (224 * s),
                (code[2] - 128 * s) / (224 * s))
    return (code[0] / top, (code[1] - (1 << (bits - 1))) / top,
            (code[2] - (1 << (bits - 1))) / top)


def clip01(v):
    return tuple(min(max(c, 0.0), 1.0) for c in v)


# ---------- Reference roll-off: BT.2390 EETF applied to ICtCp I ----------
def eetf(e, lw, lmax):
    """BT.2390 EETF on a PQ value, source peak lw nits, target peak lmax nits. Black 0."""
    pw = pq_from_nits(lw)
    if lw <= lmax:
        return min(e, pq_from_nits(lmax))  # nothing to compress
    pm = pq_from_nits(lmax)
    max_lum = pm / pw
    e1 = min(max(e / pw, 0.0), 1.0)  # source above the declared peak clips here
    ks = 1.5 * max_lum - 0.5
    if e1 < ks:
        e2 = e1
    else:
        t = (e1 - ks) / (1 - ks)
        e2 = ((2 * t ** 3 - 3 * t ** 2 + 1) * ks + (t ** 3 - 2 * t ** 2 + t) * (1 - ks)
              + (-2 * t ** 3 + 3 * t ** 2) * max_lum)
    return e2 * pw


def eetf_rgb(rgb, lw, lmax):
    """Roll a BT.2020 colour off in ICtCp. Chroma scaled as BT.2390 suggests."""
    rgb = tuple(max(c, 0.0) for c in rgb)
    i, ct, cp = ictcp(rgb)
    if i <= 0:
        return (0.0, 0.0, 0.0)
    i2 = eetf(i, lw, lmax)
    s = min(i / i2, i2 / i) if i2 > 0 else 0.0
    out = rgb2020_from_ictcp((i2, ct * s, cp * s))
    return tuple(max(c, 0.0) for c in out)


def desat_into(rgb, y):
    """Pull a linear RGB colour toward grey of luminance y until it fits 0..1."""
    r, g, b = rgb
    y = min(max(y, 0.0), 1.0)
    s = 1.0
    for c in (r, g, b):
        if c > 1 and c != y:
            s = min(s, (1 - y) / (c - y))
        if c < 0 and c != y:
            s = min(s, y / (y - c))
    return tuple(min(max(y + s * (c - y), 0.0), 1.0) for c in (r, g, b))


def gamut_709_from_2020(rgb2020_rel):
    """BT.2020 relative light to BT.709 relative light, desaturating rather than clipping."""
    r709 = mul(M2020_TO_709, rgb2020_rel)
    y = LUMA_709[0] * r709[0] + LUMA_709[1] * r709[1] + LUMA_709[2] * r709[2]
    return desat_into(r709, y)


# ---------- Reference pictures for each display ----------
HDR_WHITE = 203.0   # BT.2408 HDR reference white
SDR_WHITE = 100.0


def ref_hdr(rgb2020, master_peak, panel=1000.0):
    """Correct picture on an HDR panel: BT.2390 roll-off to the panel, ideal BT.2020 gamut."""
    if master_peak <= panel:
        return tuple(min(max(c, 0.0), panel) for c in rgb2020)
    return tuple(min(c, panel) for c in eetf_rgb(rgb2020, master_peak, panel))


def ref_sdr(rgb2020, master_peak):
    """Reference SDR picture: BT.2390 roll-off so 203-nit-anchored light fits, in ICtCp,
    scaled so 203 nits is SDR white, then BT.709 with hue-keeping desaturation."""
    t = eetf_rgb(rgb2020, master_peak, HDR_WHITE)
    rel = tuple(c / HDR_WHITE for c in t)
    r709 = gamut_709_from_2020(rel)
    return to2020(tuple(c * SDR_WHITE for c in r709))


def ref_sdr_2446a(rgb2020, peak):
    """Second SDR reference, BT.2446-1 Method A, with its own gamma pre-coding.
    Input light normalised to the HDR peak (BT.2446 specifies 1,000 nits; a higher peak
    is passed through the same formula). Output shown on the BT.1886 screen."""
    rp = tuple((min(max(c, 0.0), peak) / peak) ** (1 / 2.4) for c in rgb2020)
    y = LUMA_2020[0] * rp[0] + LUMA_2020[1] * rp[1] + LUMA_2020[2] * rp[2]
    rho_h = 1 + 32 * (peak / 10000) ** (1 / 2.4)
    rho_s = 1 + 32 * (100 / 10000) ** (1 / 2.4)
    yp = math.log(1 + (rho_h - 1) * y) / math.log(rho_h)
    if yp <= 0.7399:
        yc = 1.0770 * yp
    elif yp < 0.9909:
        yc = -1.1510 * yp * yp + 2.7811 * yp - 0.6302
    else:
        yc = 0.5 * yp + 0.5
    ys = (rho_s ** yc - 1) / (rho_s - 1)
    cb = (rp[2] - y) / 1.8814
    cr = (rp[0] - y) / 1.4746
    fy = ys / (1.1 * y) if y > 0 else 0.0
    cbt, crt = fy * cb, fy * cr
    yt = ys - max(0.1 * crt, 0.0)
    r = yt + 1.4746 * crt
    b = yt + 1.8814 * cbt
    g = (yt - 0.2627 * r - 0.0593 * b) / 0.6780
    rel = tuple(max(c, 0.0) ** 2.4 for c in (r, g, b))
    return to2020(tuple(c * SDR_WHITE for c in gamut_709_from_2020(rel)))


# ---------- Screens ----------
def sdr_screen(rgbp, primaries="709", peak=SDR_WHITE):
    """An SDR panel: signal to light by BT.1886 gamma 2.4 on its own primaries.
    Returns BT.2020 light, so everything is compared in one space."""
    lin = tuple(c ** 2.4 * peak for c in clip01(rgbp))
    if primaries == "709":
        return to2020(lin)
    if primaries == "p3":
        return mul(MP3_TO_2020, lin)
    return lin


def pq_panel(rgbp, primaries="2020", declared=None, panel=1000.0, mode="eetf"):
    """An HDR panel in PQ mode. `declared` is the peak it believes from metadata."""
    lin = tuple(nits_from_pq(c) for c in clip01(rgbp))
    if primaries == "709":
        lin = to2020(lin)
    if mode == "ideal":
        return lin
    if mode == "clip" or declared is None:
        return tuple(min(c, panel) for c in lin)
    return ref_hdr(lin, declared, panel)
