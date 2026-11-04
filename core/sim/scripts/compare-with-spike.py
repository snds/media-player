#!/usr/bin/env python3
"""Compares matrix rows with the spike's saved results, row by row."""
import os
import re

HERE = os.path.dirname(os.path.abspath(__file__))
SPIKE = os.path.join(HERE, "../../../spikes/core-sync/results/matrix-10000.txt")
OURS = os.path.join(HERE, "../results/matrix-10000.txt")
COLUMNS = ["diverged", "replay!", "shuffle!", "truth!", "lost-runs", "max-lost", "undone", "cw-hid", "lww-wrong", "causal!"]


def rows(path):
    found = {}
    pattern = r"^([a-z]\d+-\S+) +(\d+) +(\d+) +(\d+) +(\d+) +(\d+) +(\d+) +(\d+)(?: +[\d.]+%)? +(\d+) +([\d.]+)% +(\d+)\s*$"
    for line in open(path):
        m = re.match(pattern, line)
        if m:
            found[m.group(1)] = m.groups()[1:]
    return found


spike = rows(SPIKE)
ours = rows(OURS)
same = 0
for name, want in spike.items():
    got = ours.get(name)
    if got == want:
        same += 1
        print(f"same  {name}")
    else:
        diff = [f"{c}: spike {a}, now {b}" for c, a, b in zip(COLUMNS, want, got or [""] * 10) if a != b]
        print(f"DIFF  {name}: {'; '.join(diff)}")
print(f"{same} of {len(spike)} spike rows match on every column of the headline table")
