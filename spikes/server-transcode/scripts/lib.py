"""Shared helpers for the transcode spike. Colour maths and patches come from ../colour-scenarios."""
import json
import os
import statistics
import struct
import subprocess
import sys

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(HERE, "..", "colour-scenarios"))
import colour as c  # noqa: E402
import content  # noqa: E402
import evaluate as ev  # noqa: E402
import scenarios as sc  # noqa: E402

BUILD = os.path.join(HERE, "build")
CLIPS = os.path.join(BUILD, "clips")
OUT = os.path.join(BUILD, "out")
FF = os.path.join(BUILD, "ffmpeg", "bin", "ffmpeg")
PROBE = os.path.join(BUILD, "ffmpeg", "bin", "ffprobe")
GPL = "/opt/homebrew/bin/ffmpeg"  # test sources and the VMAF measurement only. Never ships (DR-51)
TOOLS = os.path.join(HERE, "..", "server-media", "build", "tools")  # read only
DOVI = os.path.join(TOOLS, "dovi_tool-src/target/release/dovi_tool")
MKV = os.path.join(TOOLS, "mkvtoolnix/MacOS/mkvmerge")
ASSETS = os.path.join(TOOLS, "dovi_tool-src/assets")
CELL, COLS = 40, 16
PATCHES = content.hdr_patches()


def run(*a, **k):
    return subprocess.run([str(x) for x in a], check=True, capture_output=True, text=True, **k)


def make_cube(path, peak, size=65):
    """The colour test's reference curve, baked: PQ BT.2020 in, gamma 2.4 BT.709 out."""
    if os.path.exists(path):
        return path
    with open(path, "w") as f:
        f.write(f"LUT_3D_SIZE {size}\n")
        for bi in range(size):
            for gi in range(size):
                for ri in range(size):
                    e = (ri / (size - 1), gi / (size - 1), bi / (size - 1))
                    lin = tuple(c.nits_from_pq(v) for v in e)
                    out = c.to709(c.ref_sdr(lin, peak))
                    f.write("%.6f %.6f %.6f\n" % tuple((min(max(v, 0), 100) / 100) ** (1 / 2.4) for v in out))
    return path


STRIP = ",".join(f"sidedata=mode=delete:type={t}" for t in
                 ("MASTERING_DISPLAY_METADATA", "CONTENT_LIGHT_LEVEL", "DYNAMIC_HDR_PLUS", "DOVI_METADATA", "DOVI_RPU_BUFFER"))
TAGS709 = ["-color_primaries", "bt709", "-color_trc", "bt709", "-colorspace", "bt709", "-color_range", "tv"]


def sdr_chain(cube, w, h, pix="yuv420p", rgb="gbrp16le"):
    return (f"{STRIP},scale={w}:{h}:flags=bicubic+accurate_rnd+full_chroma_int:in_color_matrix=bt2020nc:in_range=tv,format={rgb},"
            f"lut3d=file={cube}:interp=tetrahedral,setparams=color_primaries=bt709:color_trc=bt709:colorspace=gbr:range=pc,"
            f"scale=flags=accurate_rnd:out_color_matrix=bt709:out_range=tv,format={pix},"
            "setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv")


def decode_frame(path, frame_at, w, h, pix="yuv420p", init=None):
    """One frame's planes via the LGPL decoder, as stored. No conversion when pix matches."""
    src = path
    if init:
        src = path + ".joined.mp4"
        with open(src, "wb") as o:
            o.write(open(init, "rb").read())
            o.write(open(path, "rb").read())
    bits = 10 if "10" in pix else 8
    out = run(FF, "-v", "error", "-y", "-ss", frame_at, "-i", src, "-frames:v", "1", "-f", "rawvideo", "-", text=False) if False else \
        subprocess.run([FF, "-v", "error", "-ss", str(frame_at), "-i", src, "-frames:v", "1", "-pix_fmt", pix, "-f", "rawvideo", "-"],
                       check=True, capture_output=True).stdout
    if init:
        os.remove(src)
    return out, bits


def sample_patches(raw, w, h, bits):
    """Median code per patch over the middle of each cell, as (Y, Cb, Cr)."""
    scale = w // (CELL * COLS)
    bps = 2 if bits > 8 else 1
    fmt = "<%dH" if bits > 8 else "<%dB"
    cw, ch = w // 2, h // 2
    y0, cb0, cr0 = 0, w * h * bps, w * h * bps + cw * ch * bps
    out = []

    def plane(base, stride, x, y, n):
        vals = []
        for j in range(y - n, y + n):
            row = base + j * stride * bps + (x - n) * bps
            vals.extend(struct.unpack_from(fmt % (2 * n), raw, row))
        return statistics.median(vals)
    for k in range(len(PATCHES)):
        cx, cy = (k % COLS * CELL + CELL // 2) * scale, (k // COLS * CELL + CELL // 2) * scale
        n = 8 * scale
        out.append((plane(y0, w, cx, cy, n), plane(cb0, cw, cx // 2, cy // 2, n // 2), plane(cr0, cw, cx // 2, cy // 2, n // 2)))
    return out


def score_sdr(codes, peak=4000.0, bits=8, want=None, matrix="709"):
    """Scores coded Y'CbCr, read as tagged, on an ideal BT.1886 screen, against the reference."""
    want = want or (lambda x: c.ref_sdr(x, peak))
    rows = []
    for (name, group, x), code in zip(PATCHES, codes):
        rgbp = c.ycc_to_rgb(c.dequantise(code, bits, "narrow"), matrix)
        rows.append((name, group, c.sdr_screen(c.clip01(rgbp), "709"), want(x)))
    r = ev.score_rows(rows, sc.SDR_FLOOR, True)
    d, words = ev.direction(rows, sc.SDR_FLOOR)
    hi = [x for x in rows if x[1] in ("highlight", "saturated")]
    dh, _ = ev.direction(hi, sc.SDR_FLOOR)
    grey = {n: round(ev.luminance(o), 1) for n, g, o, _ in rows if g == "grey"}
    return {"mean": r["mean"], "worst": r["worst"], "de2000": r.get("mean_2000"), "verdict": r["verdict"], "everyday": r.get("fit_everyday"),
            "words": words, "hue_p90_highlights": dh["hue_p90"], "grey": grey, "worst_patch": r.get("worst_patch")}


def probe_tags(path):
    p = subprocess.run([PROBE, "-v", "error", "-select_streams", "v:0", "-show_streams", "-show_frames", "-read_intervals", "%+#1", "-of", "json", path],
                       check=True, capture_output=True, text=True)
    j = json.loads(p.stdout)
    s, fr = j["streams"][0], (j.get("frames") or [{}])[0]
    return {"codec": s.get("codec_name"), "tag": s.get("codec_tag_string"), "profile": s.get("profile"), "pix_fmt": s.get("pix_fmt"),
            "size": f'{s.get("width")}x{s.get("height")}', "range": s.get("color_range"), "matrix": s.get("color_space"), "transfer": s.get("color_transfer"),
            "primaries": s.get("color_primaries"), "stream_side_data": [x.get("side_data_type") for x in s.get("side_data_list", [])],
            "frame_side_data": [x.get("side_data_type") for x in fr.get("side_data_list", [])],
            "frame_mastering": next((x for x in fr.get("side_data_list", []) if "Mastering" in x.get("side_data_type", "")), None),
            "frame_cll": next((x for x in fr.get("side_data_list", []) if "Content light" in x.get("side_data_type", "")), None)}
