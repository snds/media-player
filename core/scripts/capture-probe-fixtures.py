#!/usr/bin/env python3
"""Records what ffprobe says about each reference-library file, for mediainfo's tests.

Run after spikes/reference-media/generate.py. Writes crates/mediainfo/tests/fixtures/<manifest id>.json.
Only ffprobe's facts enter the repo, never media. Every file is our own synthetic test pattern.
`frames` holds the first video frame's side data, because HDR10+ only shows there. The two ffprobe
calls below are the probe mediainfo expects, and the server's scanner needs the same two.
"""
import csv
import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BUILD = ROOT / "spikes/reference-media/build"
OUT = ROOT / "core/crates/mediainfo/tests/fixtures"
BASE = ["ffprobe", "-v", "error", "-print_format", "json"]


def run(args):
    done = subprocess.run(BASE + args, capture_output=True, text=True)
    return json.loads(done.stdout) if done.returncode == 0 else None


OUT.mkdir(exist_ok=True)
written = failed = 0
with open(ROOT / "research/reference-media/manifest.csv", newline="") as f:
    for row in csv.DictReader(f):
        if not row["file"]:
            continue
        path = str(BUILD / row["file"])
        probe = run(["-show_format", "-show_streams", path])
        if probe is None:
            failed += 1  # A broken file: ffprobe refuses it, which is what its row expects.
            continue
        probe["format"]["filename"] = Path(row["file"]).name
        first = run(["-show_frames", "-read_intervals", "%+#1", "-select_streams", "v:0", path]) or {}
        probe["frames"] = [
            {"side_data_list": [{"side_data_type": s.get("side_data_type")} for s in fr.get("side_data_list", [])]}
            for fr in first.get("frames", [])[:1]
        ]
        (OUT / f"{row['id']}.json").write_text(json.dumps(probe, indent=1, sort_keys=True) + "\n")
        written += 1
print(f"wrote {written}, ffprobe refused {failed}")
