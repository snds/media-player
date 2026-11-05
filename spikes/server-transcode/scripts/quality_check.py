#!/usr/bin/python3 -I
"""Part 1.3, third pass: a fair quality comparison. All encoders through the same filter chain,
against the same lossless reference, on two synthetic clips: one with film-like noise, one without.
x264 runs only through Homebrew's GPL FFmpeg as a test tool (DR-51). It never ships."""
import json
import os
import subprocess
import sys
import time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from lib import BUILD, CLIPS, FF, GPL, OUT, TAGS709, make_cube, sdr_chain  # noqa: E402

RESULTS = os.path.join(os.path.dirname(BUILD), "results")
CUBE = make_cube(os.path.join(BUILD, "luts", "ref4000.cube"), 4000.0)
Q = os.path.join(OUT, "q2")
os.makedirs(Q, exist_ok=True)
SECS, FRAMES = 5, 120
TAGS = "colorprim=9:transfer=16:colormatrix=9"
CLEAN = os.path.join(CLIPS, "bench_clean_4k.mkv")
if not os.path.exists(CLEAN):
    g = ("gradients=s=3840x2160:r=24:c0=0x402010:c1=0x2060a0:c2=0xa04020:c3=0x20a040:n=4:speed=0.02:d=6,format=yuv420p10le[a];"
         "testsrc2=s=3840x2160:r=24:d=6,format=yuv420p10le[b];[a][b]blend=all_mode=average,format=yuv420p10le[v]")
    subprocess.run([GPL, "-y", "-v", "error", "-filter_complex", g, "-map", "[v]", "-c:v", "libx265", "-preset", "ultrafast", "-b:v", "40M", "-pix_fmt", "yuv420p10le",
                    "-x265-params", f"log-level=error:keyint=48:min-keyint=48:scenecut=0:{TAGS}", CLEAN], check=True)
P = sdr_chain(CUBE, 1920, 1080, "yuv420p")
ENC = [
    ("h264_videotoolbox", FF, ["-c:v", "h264_videotoolbox", "-bf", "0"]),
    ("hevc_videotoolbox", FF, ["-c:v", "hevc_videotoolbox", "-bf", "0", "-tag:v", "hvc1"]),
    ("libopenh264", FF, ["-c:v", "libopenh264", "-threads", "4"]),
    ("x264 veryfast (Homebrew's GPL FFmpeg)", GPL, ["-c:v", "libx264", "-preset", "veryfast"]),
    ("x265 veryfast (Homebrew's GPL FFmpeg)", GPL, ["-c:v", "libx265", "-preset", "veryfast", "-x265-params", "log-level=error"]),
]
out = []
for clip, src in (("noisy", os.path.join(CLIPS, "bench_4k.mkv")), ("clean", CLEAN)):
    ref = os.path.join(Q, f"ref_{clip}.mkv")
    subprocess.run([FF, "-v", "error", "-y", "-t", str(SECS), "-i", src, "-an", "-vf", P, "-c:v", "ffv1", *TAGS709, ref], check=True)
    for rate in ("8M", "4M"):
        for name, tool, args in ENC:
            f = os.path.join(Q, "o.mkv")
            t = time.time()
            p = subprocess.run([tool, "-v", "error", "-y", "-t", str(SECS), "-i", src, "-an", "-vf", P, *args, "-b:v", rate, *TAGS709, f], capture_output=True, text=True)
            wall = time.time() - t
            row = {"clip": clip, "encoder": name, "rate": rate, "fps": round(FRAMES / wall, 1), "ok": p.returncode == 0, "mbps": round(os.path.getsize(f) * 8 / SECS / 1e6, 2) if p.returncode == 0 else None}
            if p.returncode == 0:
                log = os.path.join(Q, "vmaf.json")
                g = "[0:v]setpts=PTS-STARTPTS[d];[1:v]setpts=PTS-STARTPTS[r];[d][r]libvmaf=log_fmt=json:log_path=%s:n_threads=8:feature=name=psnr" % log
                q = subprocess.run([GPL, "-v", "error", "-y", "-i", f, "-i", ref, "-lavfi", g, "-f", "null", "-"], capture_output=True, text=True)
                if q.returncode == 0:
                    j = json.load(open(log))["pooled_metrics"]
                    row.update(vmaf=round(j["vmaf"]["mean"], 1), vmaf_min=round(j["vmaf"]["min"], 1), psnr_y=round(j["psnr_y"]["mean"], 1))
            out.append(row)
            print(row)
with open(os.path.join(RESULTS, "quality.json"), "w") as f:
    json.dump(out, f, indent=1)
