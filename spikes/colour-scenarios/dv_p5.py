"""Dolby Vision profile 5 base layer, modelled from public descriptions.

What is and isn't known:
- ycc_to_rgb and rgb_to_lms come from a stock profile 5 RPU as written by dovi_tool (MIT).
  ycc_to_rgb is the inverse of the published IPT matrix (Ebner and Fairchild 1998).
  rgb_to_lms is the inverse of a 2% crosstalk mix, which is the "c2" in IPTPQc2.
- XYZ to LMS is the Hunt-Pointer-Estevez D65 matrix from the same paper. The RPU doesn't
  carry it, so this is an approximation of what real encoders use.
- Forward reshaping. Real files carry per-scene curves in the RPU. No real file is used
  here. The model is a power curve on I and a gain on P and T, in the form Dolby's public
  papers describe, and the numbers are swept because the true values vary by title.
"""
import os
import sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import colour as c  # noqa: E402

YCC_TO_LMSP = [[8192 / 8192, 799 / 8192, 1681 / 8192],
               [8192 / 8192, -933 / 8192, 1091 / 8192],
               [8192 / 8192, 267 / 8192, -5545 / 8192]]
LMS_UNMIX = [[17081 / 16384, -349 / 16384, -349 / 16384],
             [-349 / 16384, 17081 / 16384, -349 / 16384],
             [-349 / 16384, -349 / 16384, 17081 / 16384]]
XYZ_TO_LMS = [[0.4002, 0.7075, -0.0807], [-0.2280, 1.1500, 0.0612], [0.0, 0.0, 0.9184]]
LMSP_TO_YCC = c.inv(YCC_TO_LMSP)
LMS_MIX = c.inv(LMS_UNMIX)
RGB2020_TO_LMS = c.matmul(XYZ_TO_LMS, c.RGB2020_TO_XYZ)
LMS_TO_RGB2020 = c.inv(RGB2020_TO_LMS)


def ipt_from_light(rgb2020):
    lms = c.mul(LMS_MIX, c.mul(RGB2020_TO_LMS, tuple(max(v, 0.0) for v in rgb2020)))
    return c.mul(LMSP_TO_YCC, tuple(c.pq_from_nits(v) for v in lms))


def light_from_ipt(ipt):
    lmsp = c.mul(YCC_TO_LMSP, ipt)
    lms = c.mul(LMS_UNMIX, tuple(c.nits_from_pq(v) for v in lmsp))
    return tuple(max(v, 0.0) for v in c.mul(LMS_TO_RGB2020, lms))


def base_layer(rgb2020, alpha=1.0, gain=1.0):
    """Light to base-layer 10-bit full-range codes (Y=I, Cb=P, Cr=T), after forward reshaping."""
    i, p, t = ipt_from_light(rgb2020)
    i = max(i, 0.0) ** alpha
    return c.quantise((i, gain * p, gain * t), 10, "full")


def reshape_back(code, alpha=1.0, gain=1.0):
    i, p, t = c.dequantise(code, 10, "full")
    return (max(i, 0.0) ** (1 / alpha), p / gain, t / gain)
