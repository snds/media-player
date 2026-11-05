#!/usr/bin/python3 -I
"""Synthetic test clips with known patch values. Homebrew's GPL FFmpeg encodes the sources only, as
in the other spikes (DR-51). Nothing here is a real film. Output: build/clips, which git ignores."""
import json
import os
import struct
import subprocess
import sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from lib import ASSETS, CELL, CLIPS, COLS, DOVI, GPL, MKV, PATCHES, run, sc  # noqa: E402
import dv_p5 as p5  # noqa: E402

W, H, FRAMES = 640, 360, 192
MASTER = ("master-display=G(13250,34500)B(7500,3000)R(34000,16000)WP(15635,16450)L(40000000,1):max-cll=4000,400")
TAGS = "colorprim=9:transfer=16:colormatrix=9"


def frame(codes, bg, scale):
    w, h, cl = W * scale, H * scale, CELL * scale

    def cell(i, j, pl):
        k = (j // cl) * COLS + i // cl
        return codes[k][pl] if k < len(codes) else bg[pl]

    def rows(pl, step):
        memo, out = {}, bytearray()
        for j in range(0, h, step):
            key = j // cl
            if key not in memo:
                memo[key] = b"".join(struct.pack("<H", cell(i, j, pl)) for i in range(0, w, step))
            out += memo[key]
        return out
    return bytes(rows(0, 1) + rows(1, 2) + rows(2, 2))


def encode(name, codes, x265, bg=(64, 512, 512), scale=3):
    out = os.path.join(CLIPS, name + ".hevc")
    if os.path.exists(out):
        return out
    one = frame(codes, bg, scale)
    p = subprocess.Popen([GPL, "-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "yuv420p10le", "-s", f"{W * scale}x{H * scale}", "-r", "24", "-i", "-",
                          "-c:v", "libx265", "-preset", "ultrafast", "-pix_fmt", "yuv420p10le",
                          "-x265-params", "log-level=error:keyint=24:min-keyint=24:scenecut=0:qp=4:" + x265, "-f", "hevc", out], stdin=subprocess.PIPE)
    for _ in range(FRAMES):
        p.stdin.write(one)
    p.stdin.close()
    assert p.wait() == 0
    return out


def mkv(hevc, name):
    out = os.path.join(CLIPS, name + ".mkv")
    run(MKV, "-q", "-o", out, "--default-duration", "0:24p", hevc)
    return out


def dv(hevc, profile, name):
    cfg = os.path.join(CLIPS, f"gen_{name}.json")
    with open(cfg, "w") as f:
        json.dump({"profile": profile, "cm_version": "V40", "length": FRAMES,
                   "level6": {"max_display_mastering_luminance": 1000, "min_display_mastering_luminance": 1,
                              "max_content_light_level": 1000, "max_frame_average_light_level": 400}}, f)
    rpu = os.path.join(CLIPS, f"rpu_{name}.bin")
    run(DOVI, "generate", "-j", cfg, "-o", rpu)
    inj = os.path.join(CLIPS, f"inj_{name}.hevc")
    run(DOVI, "inject-rpu", "-i", hevc, "--rpu-in", rpu, "-o", inj)
    return inj


def p7(base, kind):
    """Dual-layer plumbing stream, as the SRV-003 spike built it. The base layer is the patches."""
    el = os.path.join(CLIPS, "el.hevc")
    if not os.path.exists(el):
        run(GPL, "-y", "-v", "error", "-f", "lavfi", "-i", f"testsrc2=s=640x360:r=24:d={FRAMES / 24}", "-c:v", "libx265", "-preset", "ultrafast", "-pix_fmt", "yuv420p10le",
            "-x265-params", "log-level=error:keyint=24:min-keyint=24:scenecut=0", "-f", "hevc", el)
    sample = open(os.path.join(ASSETS, f"tests/{kind}_orig.bin"), "rb").read()
    rpu = os.path.join(CLIPS, f"{kind}_rpu.bin")
    with open(rpu, "wb") as f:
        f.write(sample * FRAMES)
    el_rpu = os.path.join(CLIPS, f"{kind}_el.hevc")
    run(DOVI, "inject-rpu", "-i", el, "--rpu-in", rpu, "-o", el_rpu)
    dual = os.path.join(CLIPS, f"{kind}_p7.hevc")
    run(DOVI, "mux", "--bl", base, "--el", el_rpu, "-o", dual)
    return mkv(dual, f"p7_{kind}")


def hdr10plus():
    meta = os.path.join(ASSETS, "tests/hdr10plus_metadata.json")
    codes = [sc.hdr10(x[2]) for x in PATCHES]
    return mkv(encode("hdr10plus", codes, f"{TAGS}:{MASTER}:dhdr10-info={meta}"), "hdr10plus")


def bench():
    """Moving synthetic detail at 4K, tagged PQ. Not a film: a rough stand-in for encoder load."""
    out = os.path.join(CLIPS, "bench_4k.mkv")
    if os.path.exists(out):
        return
    g = ("gradients=s=3840x2160:r=24:c0=0x402010:c1=0x2060a0:c2=0xa04020:c3=0x20a040:n=4:speed=0.02:d=10,format=yuv420p10le[a];"
         "testsrc2=s=3840x2160:r=24:d=10,format=yuv420p10le[b];"
         "[a][b]blend=all_mode=average,noise=alls=7:allf=t,format=yuv420p10le[v]")
    run(GPL, "-y", "-v", "error", "-filter_complex", g, "-map", "[v]", "-c:v", "libx265", "-preset", "ultrafast", "-b:v", "40M", "-pix_fmt", "yuv420p10le",
        "-x265-params", f"log-level=error:keyint=48:min-keyint=48:scenecut=0:{TAGS}:{MASTER}", out)


def main():
    os.makedirs(CLIPS, exist_ok=True)
    codes = [sc.hdr10(x[2]) for x in PATCHES]
    tags = f"{TAGS}:{MASTER}"
    a = encode("hdr10_1080", codes, tags)
    mkv(a, "hdr10_1080")
    mkv(encode("hdr10_4k", codes, tags, scale=6), "hdr10_4k")
    mkv(dv(a, "8.1", "p81"), "p81")
    p7(a, "fel")
    p7(a, "mel")
    hdr10plus()
    # Profile 5, stock identity metadata: the known-wrong control for the "no reshaper" refusal.
    pcodes = [p5.base_layer(x[2]) for x in PATCHES]
    mkv(dv(encode("p5base", pcodes, f"{TAGS}:range=full", bg=(0, 512, 512)), "5", "p5"), "p5")
    bench()
    for f in os.listdir(CLIPS):
        if not f.endswith(".mkv"):
            os.remove(os.path.join(CLIPS, f))
    print({f: os.path.getsize(os.path.join(CLIPS, f)) for f in sorted(os.listdir(CLIPS))})


main()
