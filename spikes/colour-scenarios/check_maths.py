#!/usr/bin/env python3
"""Checks the colour maths against published values. Exits non-zero on any miss."""
import os
import sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import colour as c  # noqa: E402

ROWS = []


def check(what, got, want, tol, source):
    ok = abs(got - want) <= tol
    ROWS.append((ok, what, got, want, tol, source))


def narrow10(e):
    return round(64 + 876 * e)


def main():
    # PQ code values
    check("PQ signal for 100 nits", c.pq_from_nits(100), 0.5081, 0.0001, "ST 2084")
    check("PQ signal for 203 nits", c.pq_from_nits(203), 0.5807, 0.0002, "BT.2408: 58%")
    check("PQ signal for 1,000 nits", c.pq_from_nits(1000), 0.7518, 0.0001, "ST 2084")
    check("PQ signal for 10,000 nits", c.pq_from_nits(10000), 1.0, 1e-9, "ST 2084")
    check("PQ 10-bit full code, 100 nits", round(1023 * c.pq_from_nits(100)), 520, 0, "widely tabulated")
    check("PQ 10-bit full code, 1,000 nits", round(1023 * c.pq_from_nits(1000)), 769, 0, "widely tabulated")
    check("PQ 10-bit narrow code, 100 nits", narrow10(c.pq_from_nits(100)), 509, 0, "derived: 64+876E")
    check("PQ 10-bit narrow code, 203 nits", narrow10(c.pq_from_nits(203)), 573, 1, "BT.2408 about 572")
    check("PQ round trip, 26 nits", c.nits_from_pq(c.pq_from_nits(26)), 26, 1e-6, "self")
    # HLG
    check("HLG signal at scene 1.0", c.hlg_oetf(1.0), 1.0, 1e-6, "BT.2100")
    check("HLG signal at scene 1/12", c.hlg_oetf(1 / 12), 0.5, 1e-9, "BT.2100")
    check("HLG round trip", c.hlg_inv_oetf(c.hlg_oetf(0.3)), 0.3, 1e-9, "self")
    white = c.hlg_display((0.75, 0.75, 0.75), 1000)[1]
    check("HLG 75% on 1,000-nit display, nits", white, 203, 1.0, "BT.2408: 75% = 203 nits")
    check("HLG 100% on 1,000-nit display, nits", c.hlg_display((1, 1, 1), 1000)[1], 1000, 1e-3, "BT.2100")
    check("HLG system gamma at 1,000 nits", c.hlg_gamma(1000), 1.2, 1e-9, "BT.2100")
    check("HLG system gamma at 400 nits", c.hlg_gamma(400), 1.0329, 0.0001, "BT.2100 formula")
    s = c.hlg_signal_from_display((300, 120, 40))
    d = c.hlg_display(s)
    check("HLG display round trip, red channel", d[0], 300, 1e-6, "self")
    # BT.2087 matrix, published to 4 places
    want = [[0.6274, 0.3293, 0.0433], [0.0691, 0.9195, 0.0114], [0.0164, 0.0880, 0.8956]]
    for i in range(3):
        for j in range(3):
            check(f"BT.709 to BT.2020 [{i}][{j}]", c.M709_TO_2020[i][j], want[i][j], 0.0001, "BT.2087")
    # Luma coefficients from primaries
    check("BT.2020 luma R", c.RGB2020_TO_XYZ[1][0], 0.2627, 0.0001, "BT.2020")
    check("BT.709 luma G", c.RGB709_TO_XYZ[1][1], 0.7152, 0.0001, "BT.709")
    # ICtCp: neutrals have no chroma and I is the PQ value
    i, ct, cp = c.ictcp((100, 100, 100))
    check("ICtCp I for 100-nit grey", i, 0.5081, 0.0001, "BT.2100")
    check("ICtCp Ct for grey", ct, 0, 1e-3, "BT.2100")
    check("ICtCp Cp for grey", cp, 0, 1e-3, "BT.2100")
    rt = c.rgb2020_from_ictcp(c.ictcp((300, 40, 8)))
    check("ICtCp round trip, red", rt[0], 300, 1e-6, "self")
    check("Delta E ITP same colour", c.de_itp((80, 70, 60), (80, 70, 60)), 0, 1e-9, "BT.2124")
    # BT.2124 definition, by hand: 720 * |I difference| for two greys
    check("Delta E ITP of two greys", c.de_itp((100, 100, 100), (203, 203, 203)),
          720 * (c.pq_from_nits(203) - c.pq_from_nits(100)), 1e-3, "BT.2124 formula")
    # CIEDE2000 test pairs, Sharma, Wu and Dalal 2005 table 1
    for a, b, want_de in [((50, 2.6772, -79.7751), (50, 0, -82.7485), 2.0425),
                          ((50, 3.1571, -77.2803), (50, 0, -82.7485), 2.8615),
                          ((50, 2.8361, -74.0200), (50, 0, -82.7485), 3.4412),
                          ((50, 2.5, 0), (73, 25, -18), 27.1492),
                          ((60.2574, -34.0099, 36.2677), (60.4626, -34.1751, 39.4387), 1.2644),
                          ((2.0776, 0.0795, -1.1350), (0.9033, -0.0636, -0.5514), 0.9082)]:
        check(f"CIEDE2000 {a[0]} {a[1]}", c.ciede2000(a, b), want_de, 0.0001, "Sharma 2005")
    # 10-bit coding
    check("Narrow 10-bit black", c.quantise((0, 0, 0))[0], 64, 0, "BT.2100")
    check("Narrow 10-bit white", c.quantise((1, 0, 0))[0], 940, 0, "BT.2100")
    check("Narrow 10-bit neutral chroma", c.quantise((0, 0, 0))[1], 512, 0, "BT.2100")
    check("Narrow 10-bit max chroma", c.quantise((0, 0.5, 0))[1], 960, 0, "BT.2100")
    # EETF behaviour
    check("EETF below the knee is unchanged", c.eetf(c.pq_from_nits(100), 4000, 1000),
          c.pq_from_nits(100), 1e-9, "BT.2390")
    check("EETF source peak lands on target peak", c.nits_from_pq(c.eetf(c.pq_from_nits(4000), 4000, 1000)),
          1000, 1e-6, "BT.2390")
    # BT.2446 Method A: its documented anchor, 203 nits at 1,000-nit peak gives about 0.68 Y'
    ys = c.ref_sdr_2446a((203, 203, 203), 1000)[1]
    check("BT.2446-A: HDR white on SDR, signal", (ys / 100) ** (1 / 2.4), 0.68, 0.02, "BT.2446-1 Method A")
    bad = [r for r in ROWS if not r[0]]
    for ok, what, got, wantv, tol, source in ROWS:
        print(f"{'ok  ' if ok else 'FAIL'} {what}: got {got:.5f}, want {wantv} ± {tol} ({source})")
    print(f"{len(ROWS) - len(bad)} of {len(ROWS)} passed")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
