#!/usr/bin/python3 -I
"""Part 1.3: speed and quality per encoder on this Mac. Synthetic moving 4K source, tone-mapped to
1080p SDR. Apple-silicon results: they say nothing about an N100. Kept short on purpose."""
import json
import os
import resource
import subprocess
import sys
import time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from lib import BUILD, CLIPS, FF, GPL, OUT, TAGS709, make_cube, sdr_chain  # noqa: E402

RESULTS = os.path.join(os.path.dirname(BUILD), "results")
SRC = os.path.join(CLIPS, "bench_4k.mkv")
SECS = 5
FRAMES = SECS * 24
REALTIME = 24.0
CUBE = make_cube(os.path.join(BUILD, "luts", "ref4000.cube"), 4000.0)
Q = os.path.join(OUT, "q")
os.makedirs(Q, exist_ok=True)
HW = ["-hwaccel", "videotoolbox"]
NV = sdr_chain(CUBE, 1920, 1080, "nv12")
P = sdr_chain(CUBE, 1920, 1080, "yuv420p")

# name, codec, chain, args (rate filled in), hardware?
ENC = {
    "h264_videotoolbox": (NV, ["-c:v", "h264_videotoolbox", "-bf", "0"], True),
    "hevc_videotoolbox": (NV, ["-c:v", "hevc_videotoolbox", "-bf", "0", "-tag:v", "hvc1"], True),
    "libopenh264": (P, ["-c:v", "libopenh264", "-threads", "4"], False),
    "libkvazaar ultrafast": (P, ["-c:v", "libkvazaar", "-kvazaar-params", "preset=ultrafast"], False),
    "libvpx-vp9 realtime": (P, ["-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-row-mt", "1", "-threads", "8"], False),
    "libsvtav1 preset 12": (P, ["-c:v", "libsvtav1", "-preset", "12"], False),
    "libsvtav1 preset 8": (P, ["-c:v", "libsvtav1", "-preset", "8"], False),
}


def ff(*a):
    r0 = resource.getrusage(resource.RUSAGE_CHILDREN)
    t = time.time()
    p = subprocess.run([FF, "-v", "error", "-y", *a], capture_output=True, text=True)
    wall = time.time() - t
    r1 = resource.getrusage(resource.RUSAGE_CHILDREN)
    return p, wall, (r1.ru_utime + r1.ru_stime) - (r0.ru_utime + r0.ru_stime)


def stage_rows():
    rows = []
    cases = [
        ("decode only, software", ["-t", SECS, "-i", SRC, "-f", "null", "-"]),
        ("decode only, VideoToolbox", [*HW, "-t", SECS, "-i", SRC, "-f", "null", "-"]),
        ("decode + scale + lut3d, software decode", ["-t", SECS, "-i", SRC, "-vf", NV, "-f", "null", "-"]),
        ("decode + scale + lut3d, VideoToolbox decode", [*HW, "-t", SECS, "-i", SRC, "-vf", NV, "-f", "null", "-"]),
    ]
    for name, a in cases:
        p, wall, cpu = ff(*[str(x) for x in a])
        rows.append({"stage": name, "fps": round(FRAMES / wall, 1), "cpu_cores": round(cpu / wall, 1), "ok": p.returncode == 0, "err": p.stderr[-200:]})
        print(rows[-1])
    return rows


def encode_rows():
    rows = []
    for rate in ("8M", "4M"):
        for name, (chain, args, hw) in ENC.items():
            out = os.path.join(Q, f"{name.replace(' ', '_')}_{rate}.mkv")
            dec = HW if hw else []
            p, wall, cpu = ff(*dec, "-t", str(SECS), "-i", SRC, "-an", "-vf", chain, *args, "-b:v", rate, *TAGS709, out)
            row = {"encoder": name, "rate": rate, "fps": round(FRAMES / wall, 1), "cpu_cores": round(cpu / wall, 1), "ok": p.returncode == 0, "bytes": os.path.getsize(out) if os.path.exists(out) else 0, "file": out}
            if p.returncode:
                row["err"] = p.stderr[-300:]
            rows.append(row)
            print(row)
    return rows


def hdr_keep_row():
    chain = ("scale=1920:1080:flags=bicubic+accurate_rnd:in_color_matrix=bt2020nc:out_color_matrix=bt2020nc:in_range=tv:out_range=tv,format=p010le,"
             "sidedata=mode=delete:type=DOVI_METADATA,sidedata=mode=delete:type=DOVI_RPU_BUFFER")
    out = os.path.join(Q, "hdr_keep.mkv")
    p, wall, cpu = ff(*HW, "-t", str(SECS), "-i", SRC, "-an", "-vf", chain, "-c:v", "hevc_videotoolbox", "-profile:v", "main10", "-bf", "0", "-b:v", "8M", out)
    return {"encoder": "hevc_videotoolbox main10, HDR kept", "fps": round(FRAMES / wall, 1), "cpu_cores": round(cpu / wall, 1), "ok": p.returncode == 0, "err": p.stderr[-200:]}


def concurrency(name):
    chain, args, hw = ENC[name]
    rows = []
    for n in (1, 2, 3, 4, 6, 8, 10, 12):
        procs, t = [], time.time()
        for i in range(n):
            out = os.path.join(Q, f"c{i}.mkv")
            dec = HW if hw else []
            procs.append(subprocess.Popen([FF, "-v", "error", "-y", *dec, "-t", str(SECS), "-i", SRC, "-an", "-vf", chain, *args, "-b:v", "8M", *TAGS709, out], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
        times = []
        for pr in procs:
            pr.wait()
            times.append(time.time() - t)
        slowest = max(times)
        ok = all(pr.returncode == 0 for pr in procs)
        row = {"encoder": name, "at_once": n, "slowest_fps": round(FRAMES / slowest, 1), "all_ok": ok}
        rows.append(row)
        print(row)
        if row["slowest_fps"] < REALTIME or not ok:
            break
    return rows


def quality(rows):
    ref = os.path.join(Q, "reference.mkv")
    p, _, _ = ff("-t", str(SECS), "-i", SRC, "-an", "-vf", P, "-c:v", "ffv1", *TAGS709, ref)
    assert p.returncode == 0, p.stderr
    for row in rows:
        if not row["ok"]:
            continue
        log = os.path.join(Q, "vmaf.json")
        g = "[0:v]setpts=PTS-STARTPTS[d];[1:v]setpts=PTS-STARTPTS[r];[d][r]libvmaf=log_fmt=json:log_path=%s:n_threads=8:feature=name=psnr" % log
        p = subprocess.run([GPL, "-v", "error", "-y", "-i", row["file"], "-i", ref, "-lavfi", g, "-f", "null", "-"], capture_output=True, text=True)
        if p.returncode:
            row["vmaf_err"] = p.stderr[-200:]
            continue
        j = json.load(open(log))["pooled_metrics"]
        row["vmaf"] = round(j["vmaf"]["mean"], 1)
        row["vmaf_min"] = round(j["vmaf"]["min"], 1)
        row["psnr_y"] = round(j["psnr_y"]["mean"], 1)
        print(row["encoder"], row["rate"], row["vmaf"], row["psnr_y"])


def main():
    res = {"machine": "Apple M3 Max, 14 CPU cores (10 performance, 4 efficiency), macOS 26.5.2", "source": "synthetic 4K 10-bit HEVC, moving detail with film-like noise, 40 Mbit/s", "seconds_each": SECS, "output": "1080p SDR through lut3d"}
    res["stages"] = stage_rows()
    res["encoders"] = encode_rows()
    res["hdr_keep"] = hdr_keep_row()
    print(res["hdr_keep"])
    quality(res["encoders"])
    res["concurrency"] = concurrency("h264_videotoolbox") + concurrency("hevc_videotoolbox") + concurrency("libopenh264")
    for r in res["encoders"]:
        r.pop("file", None)
    with open(os.path.join(RESULTS, "speed.json"), "w") as f:
        json.dump(res, f, indent=1)


main()
