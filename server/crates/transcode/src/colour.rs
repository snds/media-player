//! Colour maths, written from the published standards, as `spikes/colour-scenarios/colour.py` was:
//! SMPTE ST 2084 (PQ), ITU-R BT.2100 (PQ, HLG, ICtCp), BT.2124 (Delta E ITP), BT.2390 (the
//! brightness roll-off), BT.2408 (203-nit reference white). A test holds this file to that spike's
//! numbers. Light is in nits. RGB triples are linear unless a name says otherwise.

use std::sync::LazyLock;

/// Three numbers.
pub type V3 = [f64; 3];
type M3 = [[f64; 3]; 3];

/// BT.2408's reference white in HDR, in nits.
pub const HDR_WHITE: f64 = 203.0;
/// SDR white, in nits.
pub const SDR_WHITE: f64 = 100.0;
/// BT.2020 luma weights.
pub const LUMA_2020: V3 = [0.2627, 0.6780, 0.0593];
/// BT.709 luma weights.
pub const LUMA_709: V3 = [0.2126, 0.7152, 0.0722];

const M1: f64 = 2610.0 / 16384.0;
const M2: f64 = 2523.0 / 4096.0 * 128.0;
const C1: f64 = 3424.0 / 4096.0;
const C2: f64 = 2413.0 / 4096.0 * 32.0;
const C3: f64 = 2392.0 / 4096.0 * 32.0;

/// PQ's inverse EOTF: nits to a signal from 0 to 1.
pub fn pq_from_nits(l: f64) -> f64 {
    if l <= 0.0 {
        return 0.0;
    }
    let y = (l.min(10_000.0) / 10_000.0).powf(M1);
    ((C1 + C2 * y) / (1.0 + C3 * y)).powf(M2)
}

/// PQ's EOTF: a signal from 0 to 1 to nits.
pub fn nits_from_pq(e: f64) -> f64 {
    if e <= 0.0 {
        return 0.0;
    }
    let p = e.min(1.0).powf(1.0 / M2);
    10_000.0 * ((p - C1).max(0.0) / (C2 - C3 * p)).powf(1.0 / M1)
}

const HA: f64 = 0.17883277;
const HB: f64 = 1.0 - 4.0 * HA;
fn hc() -> f64 {
    0.5 - HA * (4.0 * HA).ln()
}

fn hlg_oetf(e: f64) -> f64 {
    if e <= 0.0 {
        0.0
    } else if e <= 1.0 / 12.0 {
        (3.0 * e).sqrt()
    } else {
        HA * (12.0 * e - HB).ln() + hc()
    }
}

fn hlg_inv_oetf(s: f64) -> f64 {
    if s <= 0.0 {
        0.0
    } else if s <= 0.5 {
        s * s / 3.0
    } else {
        (((s - hc()) / HA).exp() + HB) / 12.0
    }
}

/// The BT.2100 HLG picture on a display of this peak: signal R'G'B' to light in nits.
pub fn hlg_display(signal: V3, peak: f64) -> V3 {
    let gamma = 1.2 + 0.42 * (peak / 1000.0).log10();
    let e = signal.map(|s| hlg_inv_oetf(s.clamp(0.0, 1.0)));
    let ys = dot(LUMA_2020, e);
    if ys <= 0.0 {
        return [0.0; 3];
    }
    let k = peak * ys.powf(gamma - 1.0);
    e.map(|v| k * v)
}

/// The HLG signal for display light: the inverse of [`hlg_display`], on a 1,000-nit display.
pub fn hlg_signal_from_display(rgb: V3) -> V3 {
    let gamma = 1.2;
    let c = rgb.map(|v| v.max(0.0) / 1000.0);
    let yd = dot(LUMA_2020, c);
    if yd <= 0.0 {
        return [0.0; 3];
    }
    let ys = yd.powf(1.0 / gamma);
    let k = ys.powf(1.0 - gamma);
    c.map(|v| hlg_oetf(k * v))
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// A matrix times a vector.
fn mul(m: &M3, v: V3) -> V3 {
    [dot(m[0], v), dot(m[1], v), dot(m[2], v)]
}

fn matmul(a: &M3, b: &M3) -> M3 {
    let mut out = [[0.0; 3]; 3];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, cell) in row.iter_mut().enumerate() {
            *cell = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    out
}

fn inv(m: &M3) -> M3 {
    let [[a, b, c], [d, e, f], [g, h, i]] = *m;
    let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    [
        [
            (e * i - f * h) / det,
            (c * h - b * i) / det,
            (b * f - c * e) / det,
        ],
        [
            (f * g - d * i) / det,
            (a * i - c * g) / det,
            (c * d - a * f) / det,
        ],
        [
            (d * h - e * g) / det,
            (b * g - a * h) / det,
            (a * e - b * d) / det,
        ],
    ]
}

fn rgb_to_xyz(prim: [(f64, f64); 3]) -> M3 {
    let xyz = |(x, y): (f64, f64)| [x / y, 1.0, (1.0 - x - y) / y];
    let (r, g, b) = (xyz(prim[0]), xyz(prim[1]), xyz(prim[2]));
    let m = [[r[0], g[0], b[0]], [r[1], g[1], b[1]], [r[2], g[2], b[2]]];
    let s = mul(&inv(&m), xyz((0.3127, 0.3290)));
    [
        [m[0][0] * s[0], m[0][1] * s[1], m[0][2] * s[2]],
        [m[1][0] * s[0], m[1][1] * s[1], m[1][2] * s[2]],
        [m[2][0] * s[0], m[2][1] * s[1], m[2][2] * s[2]],
    ]
}

const PRIM_709: [(f64, f64); 3] = [(0.64, 0.33), (0.30, 0.60), (0.15, 0.06)];
const PRIM_2020: [(f64, f64); 3] = [(0.708, 0.292), (0.170, 0.797), (0.131, 0.046)];
const PRIM_P3: [(f64, f64); 3] = [(0.68, 0.32), (0.265, 0.69), (0.15, 0.06)];

static M709_TO_2020: LazyLock<M3> =
    LazyLock::new(|| matmul(&inv(&rgb_to_xyz(PRIM_2020)), &rgb_to_xyz(PRIM_709)));
static M2020_TO_709: LazyLock<M3> = LazyLock::new(|| inv(&M709_TO_2020));
static MP3_TO_2020: LazyLock<M3> =
    LazyLock::new(|| matmul(&inv(&rgb_to_xyz(PRIM_2020)), &rgb_to_xyz(PRIM_P3)));

/// BT.709 light to BT.2020 light.
pub fn to2020(rgb709: V3) -> V3 {
    mul(&M709_TO_2020, rgb709)
}

/// BT.2020 light to BT.709 light. Can leave the 0 to 1 range.
pub fn to709(rgb2020: V3) -> V3 {
    mul(&M2020_TO_709, rgb2020)
}

/// P3 light to BT.2020 light.
pub fn p3_to2020(rgbp3: V3) -> V3 {
    mul(&MP3_TO_2020, rgbp3)
}

const RGB_TO_LMS: M3 = [
    [1688.0 / 4096.0, 2146.0 / 4096.0, 262.0 / 4096.0],
    [683.0 / 4096.0, 2951.0 / 4096.0, 462.0 / 4096.0],
    [99.0 / 4096.0, 309.0 / 4096.0, 3688.0 / 4096.0],
];
const LMSP_TO_ICTCP: M3 = [
    [0.5, 0.5, 0.0],
    [6610.0 / 4096.0, -13613.0 / 4096.0, 7003.0 / 4096.0],
    [17933.0 / 4096.0, -17390.0 / 4096.0, -543.0 / 4096.0],
];
static LMS_TO_RGB: LazyLock<M3> = LazyLock::new(|| inv(&RGB_TO_LMS));
static ICTCP_TO_LMSP: LazyLock<M3> = LazyLock::new(|| inv(&LMSP_TO_ICTCP));

fn ictcp(rgb2020: V3) -> V3 {
    mul(&LMSP_TO_ICTCP, mul(&RGB_TO_LMS, rgb2020).map(pq_from_nits))
}

fn rgb2020_from_ictcp(itp: V3) -> V3 {
    mul(&LMS_TO_RGB, mul(&ICTCP_TO_LMSP, itp).map(nits_from_pq))
}

/// Delta E ITP (BT.2124) between two BT.2020 colours in nits. `floor` is a display black level.
/// About 1 is a just-noticeable step in the most sensitive side-by-side conditions.
pub fn de_itp(a: V3, b: V3, floor: f64) -> f64 {
    let x = ictcp(a.map(|v| v + floor));
    let y = ictcp(b.map(|v| v + floor));
    720.0 * ((x[0] - y[0]).powi(2) + (0.5 * (x[1] - y[1])).powi(2) + (x[2] - y[2]).powi(2)).sqrt()
}

/// BT.2390's roll-off on a PQ value: source peak `lw` nits, target peak `lmax` nits, black 0.
fn eetf(e: f64, lw: f64, lmax: f64) -> f64 {
    let pw = pq_from_nits(lw);
    if lw <= lmax {
        return e.min(pq_from_nits(lmax));
    }
    let max_lum = pq_from_nits(lmax) / pw;
    let e1 = (e / pw).clamp(0.0, 1.0);
    let ks = 1.5 * max_lum - 0.5;
    let e2 = if e1 < ks {
        e1
    } else {
        let t = (e1 - ks) / (1.0 - ks);
        (2.0 * t.powi(3) - 3.0 * t.powi(2) + 1.0) * ks
            + (t.powi(3) - 2.0 * t.powi(2) + t) * (1.0 - ks)
            + (-2.0 * t.powi(3) + 3.0 * t.powi(2)) * max_lum
    };
    e2 * pw
}

fn eetf_rgb(rgb: V3, lw: f64, lmax: f64) -> V3 {
    let rgb = rgb.map(|v| v.max(0.0));
    let [i, ct, cp] = ictcp(rgb);
    if i <= 0.0 {
        return [0.0; 3];
    }
    let i2 = eetf(i, lw, lmax);
    let s = if i2 > 0.0 { (i / i2).min(i2 / i) } else { 0.0 };
    rgb2020_from_ictcp([i2, ct * s, cp * s]).map(|v| v.max(0.0))
}

fn desat_into(rgb: V3, y: f64) -> V3 {
    let y = y.clamp(0.0, 1.0);
    let mut s: f64 = 1.0;
    for c in rgb {
        if c > 1.0 && c != y {
            s = s.min((1.0 - y) / (c - y));
        }
        if c < 0.0 && c != y {
            s = s.min(y / (y - c));
        }
    }
    rgb.map(|c| (y + s * (c - y)).clamp(0.0, 1.0))
}

/// The reference SDR picture, as BT.709 light where 1 is SDR white. The colour test's reference:
/// BT.2390 roll-off in ICtCp so 203-nit-anchored light fits, then BT.709 by desaturating, which
/// keeps hue, rather than clipping.
///
/// It is one defensible SDR picture, not the only one. SRV-266 still has to name the reference.
pub fn reference_sdr_709(rgb2020: V3, master_peak: f64) -> V3 {
    let rel = eetf_rgb(rgb2020, master_peak, HDR_WHITE).map(|c| c / HDR_WHITE);
    let r709 = to709(rel);
    desat_into(r709, dot(LUMA_709, r709))
}

/// BT.709 light as an ideal SDR screen shows it, back in BT.2020 nits, for comparing.
pub fn sdr_light_2020(signal709: V3) -> V3 {
    to2020(signal709.map(|c| c.clamp(0.0, 1.0).powf(2.4) * SDR_WHITE))
}

/// Normalised Y'CbCr from R'G'B'.
pub fn rgb_to_ycc(rgbp: V3, luma: V3) -> V3 {
    let y = dot(luma, rgbp);
    [
        y,
        (rgbp[2] - y) / (2.0 * (1.0 - luma[2])),
        (rgbp[0] - y) / (2.0 * (1.0 - luma[0])),
    ]
}

/// R'G'B' from normalised Y'CbCr.
pub fn ycc_to_rgb(ycc: V3, luma: V3) -> V3 {
    let [y, cb, cr] = ycc;
    let r = y + 2.0 * (1.0 - luma[0]) * cr;
    let b = y + 2.0 * (1.0 - luma[2]) * cb;
    [r, (y - luma[0] * r - luma[2] * b) / luma[1], b]
}

/// Normalised Y'CbCr to limited-range integer codes.
pub fn quantise_narrow(ycc: V3, bits: u32) -> [u16; 3] {
    let s = f64::from(1u32 << (bits - 8));
    let top = f64::from((1u32 << bits) - 1);
    [
        (219.0 * s * ycc[0] + 16.0 * s).round().clamp(0.0, top) as u16,
        (224.0 * s * ycc[1] + 128.0 * s).round().clamp(0.0, top) as u16,
        (224.0 * s * ycc[2] + 128.0 * s).round().clamp(0.0, top) as u16,
    ]
}

/// Limited-range codes back to normalised Y'CbCr.
pub fn dequantise_narrow(code: [f64; 3], bits: u32) -> V3 {
    let s = f64::from(1u32 << (bits - 8));
    [
        (code[0] - 16.0 * s) / (219.0 * s),
        (code[1] - 128.0 * s) / (224.0 * s),
        (code[2] - 128.0 * s) / (224.0 * s),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} vs {b}");
    }

    #[test]
    fn pq_matches_the_published_values() {
        close(pq_from_nits(100.0), 0.5081, 0.0001);
        close(pq_from_nits(1000.0), 0.7518, 0.0001);
        close(nits_from_pq(pq_from_nits(203.0)), 203.0, 1e-6);
    }

    #[test]
    fn hlg_75_percent_is_203_nits() {
        let [r, _, _] = hlg_display([0.75; 3], 1000.0);
        close(r, 203.0, 1.0);
        let s = hlg_signal_from_display([203.0; 3]);
        close(s[0], 0.75, 0.002);
    }

    /// Values printed by spikes/colour-scenarios/colour.py, so this port can't drift from the
    /// curve that spike measured. See tonemap.rs for the matching cube values.
    #[test]
    fn de_itp_and_the_reference_match_the_python_original() {
        close(
            de_itp([100.0, 50.0, 25.0], [90.0, 50.0, 25.0], 0.05),
            DE_ITP_PY,
            1e-6,
        );
        let got = reference_sdr_709([1000.0, 40.0, 40.0], 4000.0);
        for (a, b) in got.iter().zip(REF_NEON_PY) {
            close(*a, b, 1e-9);
        }
    }

    const DE_ITP_PY: f64 = 10.420342125161252;
    const REF_NEON_PY: V3 = [0.9999999999999999, 0.6442250565139023, 0.6615989234398785];
}
