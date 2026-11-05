#!/usr/bin/python3 -I
"""Rough no-hardware stand-in at 720p output: OpenH264 on the 4 efficiency cores. Not calibrated
against an N100 or a Pi. Adds its rows to results/speed-extra.json."""
import json
import os
import subprocess
import sys
import time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from lib import BUILD, CLIPS, FF, OUT, TAGS709, make_cube, sdr_chain  # noqa: E402

RESULTS = os.path.join(os.path.dirname(BUILD), "results")
CUBE = make_cube(os.path.join(BUILD, "luts", "ref4000.cube"), 4000.0)
rows = []
for label, src in (("4K to 720p", "bench_4k.mkv"), ("1080p to 720p", "bench_1080.mkv")):
    for bg in (False, True):
        t = time.time()
        p = subprocess.run((["taskpolicy", "-b"] if bg else []) + [FF, "-v", "error", "-y", "-t", "5", "-i", os.path.join(CLIPS, src), "-an", "-vf", sdr_chain(CUBE, 1280, 720, "yuv420p"),
                            "-c:v", "libopenh264", "-threads", "4", "-b:v", "4M", *TAGS709, os.path.join(OUT, "q", "e720.mkv")], capture_output=True, text=True)
        rows.append({"case": f"{label}, OpenH264, 4 Mbit/s, {'4 efficiency cores' if bg else 'all cores'}", "fps": round(120 / (time.time() - t), 1), "ok": p.returncode == 0})
        print(rows[-1])
path = os.path.join(RESULTS, "speed-extra.json")
data = json.load(open(path))
data["ecore_720"] = rows
with open(path, "w") as f:
    json.dump(data, f, indent=1)
