#!/usr/bin/env python3
"""Makes short clips with known patch values, for the macOS and LGPL-decoder observations.

Homebrew's GPL FFmpeg only encodes the test sources here, as in the other spikes. Nothing from
it counts as evidence of what we'd ship. Output goes to build/clips, which git ignores.
"""
import json
import os
import struct
import subprocess
import sys
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import content  # noqa: E402
import dv_p5 as p5  # noqa: E402
import scenarios as sc  # noqa: E402

BUILD = os.path.join(HERE, "build", "clips")
TOOLS = os.path.join(HERE, "..", "server-media", "build")
DOVI = os.path.join(TOOLS, "tools/dovi_tool-src/target/release/dovi_tool")
MKV = os.path.join(TOOLS, "tools/mkvtoolnix/MacOS/mkvmerge")
LGPL = os.path.join(TOOLS, "ffmpeg/bin/ffmpeg")
GPL = "/opt/homebrew/bin/ffmpeg"
CELL, COLS, W, H = 40, 16, 640, 360   # patch grid; `scale` enlarges it for size-based defaults
FRAMES = 48
MASTER = ("master-display=G(13250,34500)B(7500,3000)R(34000,16000)WP(15635,16450)"
          "L(40000000,1):max-cll=4000,400")


def run(*a):
    subprocess.run([str(x) for x in a], check=True, capture_output=True, text=True)


def frame(codes, bg, bits, scale=1):
    """Grid of uniform patches, 4:2:0."""
    fmt = "<H" if bits > 8 else "<B"
    w, h, cl = W * scale, H * scale, CELL * scale

    def cell(i, j, pl):
        k = (j // cl) * COLS + i // cl
        return codes[k][pl] if k < len(codes) else bg[pl]

    def rows(pl, step):
        row_for = {}
        out = bytearray()
        for j in range(0, h, step):
            key = j // cl
            if key not in row_for:
                row_for[key] = b"".join(struct.pack(fmt, cell(i, j, pl)) for i in range(0, w, step))
            out += row_for[key]
        return out
    return bytes(rows(0, 1) + rows(1, 2) + rows(2, 2))


def encode(name, codes, bits, x265, bg, scale=1):
    raw = os.path.join(BUILD, name + ".yuv")
    one = frame(codes, bg, bits, scale)
    with open(raw, "wb") as f:
        for _ in range(FRAMES):
            f.write(one)
    pix = "yuv420p10le" if bits > 8 else "yuv420p"
    out = os.path.join(BUILD, name + ".hevc")
    run(GPL, "-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", pix, "-s", f"{W * scale}x{H * scale}", "-r", "24", "-i", raw,
        "-c:v", "libx265", "-preset", "ultrafast", "-pix_fmt", pix,
        "-x265-params", "log-level=error:keyint=24:min-keyint=24:scenecut=0:qp=6:" + x265, "-f", "hevc", out)
    os.remove(raw)
    return out


def mp4(hevc, name, tag="hvc1"):
    mkv = os.path.join(BUILD, name + ".mkv")
    run(MKV, "-q", "-o", mkv, "--default-duration", "0:24p", hevc)
    out = os.path.join(BUILD, name + ".mp4")
    run(LGPL, "-y", "-v", "error", "-i", mkv, "-map", "0:v:0", "-c:v", "copy", "-tag:v", tag, "-strict", "unofficial", out)
    return out


def dv(hevc, profile, name):
    cfg = os.path.join(BUILD, f"gen_{name}.json")
    with open(cfg, "w") as f:
        json.dump({"profile": profile, "cm_version": "V40", "length": FRAMES,
                   "level6": {"max_display_mastering_luminance": 1000, "min_display_mastering_luminance": 1,
                              "max_content_light_level": 1000, "max_frame_average_light_level": 400}}, f)
    rpu = os.path.join(BUILD, f"rpu_{name}.bin")
    run(DOVI, "generate", "-j", cfg, "-o", rpu)
    inj = os.path.join(BUILD, f"inj_{name}.hevc")
    run(DOVI, "inject-rpu", "-i", hevc, "--rpu-in", rpu, "-o", inj)
    return inj


def main():
    os.makedirs(BUILD, exist_ok=True)
    hdr = content.hdr_patches()
    hlgp = content.hlg_patches()
    sdr = content.sdr_patches()
    n10 = (64, 512, 512)
    tags = "colorprim=9:transfer=16:colormatrix=9"
    # HDR10, HLG, SDR
    a = encode("hdr10", [sc.hdr10(x[2]) for x in hdr], 10, f"{tags}:{MASTER}", n10)
    mp4(a, "hdr10")
    b = encode("hlg", [sc.hlg(x[2]) for x in hlgp], 10, "colorprim=9:transfer=18:colormatrix=9", n10)
    mp4(b, "hlg")
    mp4(encode("sdr709", [sc.sdr709(x[2]) for x in sdr], 8, "colorprim=1:transfer=1:colormatrix=1", (16, 128, 128)), "sdr709")
    mp4(encode("sdr709full", [sc.sdr709(x[2], rng="full") for x in sdr], 8,
               "colorprim=1:transfer=1:colormatrix=1:range=full", (0, 128, 128)), "sdr709full")
    # Missing tags
    mp4(encode("hdr10untagged", [sc.hdr10(x[2]) for x in hdr], 10, "colorprim=2:transfer=2:colormatrix=2", n10), "hdr10untagged")
    mp4(encode("sdr10untagged", [sc.sdr709(x[2], bits=10) for x in sdr], 10, "colorprim=2:transfer=2:colormatrix=2", n10), "sdr10untagged")
    mp4(encode("hdr10notrc", [sc.hdr10(x[2]) for x in hdr], 10, f"colorprim=9:transfer=2:colormatrix=9:{MASTER}", n10), "hdr10notrc")
    untag = "colorprim=2:transfer=2:colormatrix=2"
    for scale, size in ((2, "720"), (3, "1080")):
        mp4(encode("hdr10untagged" + size, [sc.hdr10(x[2]) for x in hdr], 10, untag, n10, scale), "hdr10untagged" + size)
        mp4(encode("sdr10untagged" + size, [sc.sdr709(x[2], bits=10) for x in sdr], 10, untag, n10, scale), "sdr10untagged" + size)
    # Dolby Vision: 8.1 and 8.4 on the same pictures, with stock generated RPUs
    mp4(dv(a, "8.1", "p81"), "p81_dvh1", "dvh1")
    mp4(dv(a, "8.1", "p81b"), "p81_hvc1", "hvc1")
    mp4(dv(b, "8.4", "p84"), "p84_dvh1", "dvh1")
    # Profile 5: IPT base layer, identity reshaping, full range, two sets of VUI tags
    codes = [p5.base_layer(x[2]) for x in hdr]
    f0 = (0, 512, 512)
    c = encode("p5base", codes, 10, f"{tags}:range=full", f0)
    mp4(dv(c, "5", "p5"), "p5_dvh1", "dvh1")
    mp4(dv(c, "5", "p5b"), "p5_hvc1", "hvc1")
    mp4(c, "p5_noRPU", "hvc1")
    d = encode("p5unspec", codes, 10, "colorprim=2:transfer=2:colormatrix=2:range=full", f0)
    mp4(dv(d, "5", "p5u"), "p5unspec_dvh1", "dvh1")
    # Keep the mp4s only
    for f in os.listdir(BUILD):
        if not f.endswith(".mp4"):
            os.remove(os.path.join(BUILD, f))
    print(sorted(os.listdir(BUILD)))


if __name__ == "__main__":
    main()
