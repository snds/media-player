#!/usr/bin/env python3
"""Prints one row per case and one column per results file. Y = worked, n = failed."""
import glob, json, sys
files = sorted(f for a in sys.argv[1:] for f in glob.glob(a))
rows, cols = {}, []
for f in files:
    c = f.split("/")[-1].replace(".jsonl", ""); cols.append(c)
    for l in open(f):
        if not l.startswith("{"): continue
        r = json.loads(l)
        if r["case"] == "env": continue
        rows.setdefault(r["case"], {})[c] = r
print("| Case | " + " | ".join(cols) + " |")
print("|---|" + "---|" * len(cols))
for k, v in rows.items():
    cells = []
    for c in cols:
        r = v.get(c)
        if not r: cells.append("-"); continue
        if r["ok"]:
            cells.append(f"Y {r.get('first_frame_ms', r.get('ms'))}ms")
        else:
            cells.append("n " + r.get("err", "").split(" < ")[0].replace("NSURLErrorDomain ", "").replace("CoreMediaErrorDomain ", "CM"))
    print(f"| {k} | " + " | ".join(cells) + " |")
