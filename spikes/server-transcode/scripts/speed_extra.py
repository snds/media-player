#!/usr/bin/python3 -I
"""Part 1.3, second pass: cheaper filter chains, whether their colour still holds, a rough
no-hardware stand-in on efficiency cores, and owner-supplied x264 for comparison. x264 runs only
through Homebrew's GPL FFmpeg as a test tool (DR-51). It never ships."""
import json
import os
import resource
import subprocess
import sys
import time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from lib import BUILD, CLIPS, FF, GPL, OUT, STRIP, TAGS709, decode_frame, make_cube, sample_patches, score_sdr  # noqa: E402

RESULTS = os.path.join(os.path.dirname(BUILD), "results")
SRC = os.path.join(CLIPS, "bench_4k.mkv")
PATCH = os.path.join(CLIPS, "hdr10_4k.mkv")
CUBE = make_cube(os.path.join(BUILD, "luts", "ref4000.cube"), 4000.0)
Q = os.path.join(OUT, "q")
SECS, FRAMES = 5, 120
HW = ["-hwaccel", "videotoolbox"]
POST = (f"lut3d=file={CUBE}:interp=tetrahedral,setparams=color_primaries=bt709:color_trc=bt709:colorspace=gbr:range=pc,"
        "scale=flags=accurate_rnd:out_color_matrix=bt709:out_range=tv,format={pix},setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv")
CHAINS = {
    "bicubic accurate (first pass)": (HW, f"{STRIP},scale=1920:1080:flags=bicubic+accurate_rnd+full_chroma_int:in_color_matrix=bt2020nc:in_range=tv,format=gbrp16le," + POST),
    "bilinear": (HW, f"{STRIP},scale=1920:1080:flags=bilinear:in_color_matrix=bt2020nc:in_range=tv,format=gbrp16le," + POST),
    "bilinear, cheap RGB back": (HW, f"{STRIP},scale=1920:1080:flags=bilinear:in_color_matrix=bt2020nc:in_range=tv,format=gbrp16le," + POST.replace("flags=accurate_rnd", "flags=bilinear")),
    "scale_vt then lut3d": (HW + ["-hwaccel_output_format", "videotoolbox_vld"], "scale_vt=1920:1080,hwdownload,format=p010le," + f"{STRIP},scale=flags=bilinear:in_color_matrix=bt2020nc:in_range=tv,format=gbrp16le," + POST),
}


def timed(cmd):
    r0 = resource.getrusage(resource.RUSAGE_CHILDREN)
    t = time.time()
    p = subprocess.run(cmd, capture_output=True, text=True)
    wall = time.time() - t
    r1 = resource.getrusage(resource.RUSAGE_CHILDREN)
    return p, wall, (r1.ru_utime + r1.ru_stime) - (r0.ru_utime + r0.ru_stime)


def main():
    res = {"load_before": os.getloadavg(), "chains": [], "ecore": [], "x264": []}
    for name, (dec, chain) in CHAINS.items():
        vf = chain.format(pix="nv12")
        rates = []
        for _ in range(2):
            p, wall, cpu = timed([FF, "-v", "error", "-y", *dec, "-t", str(SECS), "-i", SRC, "-an", "-vf", vf, "-c:v", "h264_videotoolbox", "-bf", "0", "-b:v", "8M", *TAGS709, os.path.join(Q, "ch.mkv")])
            rates.append({"fps": round(FRAMES / wall, 1), "cpu_cores": round(cpu / wall, 1)})
        row = {"chain": name, "ok": p.returncode == 0, "runs": rates, "err": p.stderr[-200:]}
        out = os.path.join(Q, "chp.mkv")
        p, _, _ = timed([FF, "-v", "error", "-y", *dec, "-t", "2", "-i", PATCH, "-an", "-vf", vf, "-c:v", "h264_videotoolbox", "-bf", "0", "-b:v", "8M", *TAGS709, out])
        if p.returncode == 0:
            raw, bits = decode_frame(out, 1, 1920, 1080)
            s = score_sdr(sample_patches(raw, 1920, 1080, bits))
            row["colour"] = {k: s[k] for k in ("mean", "worst", "worst_patch")}
        else:
            row["colour_err"] = p.stderr[-200:]
        res["chains"].append(row)
        print(row)
    # Rough no-hardware stand-in: the 4 efficiency cores at background priority. Not calibrated
    # against an N100 or a Pi. It shows the order of magnitude and nothing finer.
    best = CHAINS["bilinear, cheap RGB back"][1].format(pix="yuv420p")
    # A 1080p source of the same content, because no-hardware boxes will mostly see 1080p.
    b1080 = os.path.join(CLIPS, "bench_1080.mkv")
    if not os.path.exists(b1080):
        subprocess.run([GPL, "-y", "-v", "error", "-i", SRC, "-vf", "scale=1920:1080", "-c:v", "libx265", "-preset", "ultrafast", "-b:v", "12M", "-pix_fmt", "yuv420p10le",
                        "-x265-params", "log-level=error:keyint=48:min-keyint=48:scenecut=0:colorprim=9:transfer=16:colormatrix=9", b1080], check=True)
    chain1080 = best
    for label, src, enc, tp in [
        ("4K to 1080p, OpenH264, all cores", SRC, ["-c:v", "libopenh264", "-threads", "4"], []),
        ("4K to 1080p, OpenH264, 4 efficiency cores", SRC, ["-c:v", "libopenh264", "-threads", "4"], ["taskpolicy", "-b"]),
        ("1080p to 1080p, OpenH264, all cores", b1080, ["-c:v", "libopenh264", "-threads", "4"], []),
        ("1080p to 1080p, OpenH264, 4 efficiency cores", b1080, ["-c:v", "libopenh264", "-threads", "4"], ["taskpolicy", "-b"]),
    ]:
        p, wall, cpu = timed([*tp, FF, "-v", "error", "-y", "-t", str(SECS), "-i", src, "-an", "-vf", chain1080, *enc, "-b:v", "8M", *TAGS709, os.path.join(Q, "e.mkv")])
        row = {"case": label, "fps": round(FRAMES / wall, 1), "cpu_cores": round(cpu / wall, 1), "ok": p.returncode == 0}
        res["ecore"].append(row)
        print(row)
    # Owner-supplied route, measured with Homebrew's GPL FFmpeg as a test tool.
    ref = os.path.join(Q, "reference.mkv")
    for preset in ("veryfast", "ultrafast"):
        for tp, core in (([], "all cores"), (["taskpolicy", "-b"], "4 efficiency cores")):
            out = os.path.join(Q, f"x264_{preset}.mkv")
            chain = chain1080
            p, wall, cpu = timed([*tp, GPL, "-v", "error", "-y", "-t", str(SECS), "-i", SRC, "-an", "-vf", chain, "-c:v", "libx264", "-preset", preset, "-b:v", "8M", "-maxrate", "8M", "-bufsize", "16M", *TAGS709, out])
            row = {"case": f"x264 {preset}, 4K to 1080p, {core}, Homebrew's GPL FFmpeg", "fps": round(FRAMES / wall, 1), "cpu_cores": round(cpu / wall, 1), "ok": p.returncode == 0, "err": p.stderr[-200:]}
            if p.returncode == 0 and not tp:
                log = os.path.join(Q, "vmaf.json")
                g = "[0:v]setpts=PTS-STARTPTS[d];[1:v]setpts=PTS-STARTPTS[r];[d][r]libvmaf=log_fmt=json:log_path=%s:n_threads=8:feature=name=psnr" % log
                q = subprocess.run([GPL, "-v", "error", "-y", "-i", out, "-i", ref, "-lavfi", g, "-f", "null", "-"], capture_output=True, text=True)
                if q.returncode == 0:
                    j = json.load(open(log))["pooled_metrics"]
                    row["vmaf"], row["psnr_y"] = round(j["vmaf"]["mean"], 1), round(j["psnr_y"]["mean"], 1)
            res["x264"].append(row)
            print(row)
    res["load_after"] = os.getloadavg()
    with open(os.path.join(RESULTS, "speed-extra.json"), "w") as f:
        json.dump(res, f, indent=1)
    print(res["load_before"], res["load_after"])


main()
