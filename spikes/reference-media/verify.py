#!/usr/bin/env python3
"""Checks each generated file against the facts its manifest row claims.

The `expected` column holds ';'-separated checks such as
    v.codec_name=hevc;v.pix_fmt=yuv420p10le;v.dv_profile=8;a.channels=6
v, a and s mean the first video, audio and subtitle stream; f means the container.
`nofacts` means the row only checks that the file exists (sidecars, broken files).
Facts come from ffprobe, so this checks what FFmpeg reports. It says nothing about
how a real player renders the file. Usage: verify.py [--write-results FILE]
"""
import csv
import json
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
MANIFEST = HERE.parent.parent / "research/reference-media/manifest.csv"
BUILD = HERE / "build"


def probe(path):
    out = subprocess.run(
        ["ffprobe", "-v", "error", "-show_streams", "-show_format", "-of", "json", str(path)],
        capture_output=True, text=True)
    if out.returncode:
        return None
    return json.loads(out.stdout)


def facts(info):
    found = {"f": dict(info.get("format", {}))}
    for s in info.get("streams", []):
        key = {"video": "v", "audio": "a", "subtitle": "s", "attachment": "t"}.get(s.get("codec_type"))
        if not key or key in found:
            continue
        d = dict(s)
        for side in s.get("side_data_list", []):
            for k, val in side.items():
                d.setdefault(k, val)
        for k, val in s.get("disposition", {}).items():
            d["disp_" + k] = val
        found[key] = d
    return found


def main():
    lines = []
    bad = missing = good = 0
    for row in csv.DictReader(MANIFEST.open(newline="")):
        if not row["recipe"]:
            continue
        path = BUILD / row["file"]
        if not path.exists():
            lines.append(f"missing  {row['id']}  {row['file']}")
            missing += 1
            continue
        want = row["expected"]
        problems = []
        if want != "nofacts":
            info = probe(path)
            if info is None:
                problems.append("ffprobe could not read it")
            else:
                got = facts(info)
                for check in want.split(";"):
                    name, _, value = check.partition("=")
                    group, _, field = name.partition(".")
                    actual = str(got.get(group, {}).get(field, ""))
                    if actual != value:
                        problems.append(f"{name}: expected {value}, got {actual or 'nothing'}")
        if problems:
            lines.append(f"FAIL     {row['id']}  " + "; ".join(problems))
            bad += 1
        else:
            lines.append(f"ok       {row['id']}  {path.stat().st_size // 1024} KB  {want}")
            good += 1
    lines.append(f"ok {good}, failed {bad}, missing {missing}")
    text = "\n".join(lines) + "\n"
    print(text, end="")
    if len(sys.argv) > 2 and sys.argv[1] == "--write-results":
        Path(sys.argv[2]).write_text(text)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
