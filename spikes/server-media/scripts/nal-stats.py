#!/usr/bin/env python3
# Counts HEVC NAL units in an Annex B file and hashes the parts we compare between files.
# Types: 0-31 picture slices, 32-34 parameter sets, 62 Dolby Vision RPU, 63 Dolby Vision enhancement layer.
import collections
import hashlib
import mmap
import re
import sys

for path in sys.argv[1:]:
    with open(path, "rb") as f:
        data = mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ)
    starts = [m.end() for m in re.finditer(b"\x00\x00\x01", data)]
    counts = collections.Counter()
    slices = hashlib.sha256()
    rpus = hashlib.sha256()
    for i, s in enumerate(starts):
        end = starts[i + 1] - 3 if i + 1 < len(starts) else len(data)
        nal = data[s:end].rstrip(b"\x00")
        kind = (nal[0] >> 1) & 0x3F
        layer = ((nal[0] & 1) << 5) | (nal[1] >> 3)
        counts[(kind, layer)] += 1
        if kind <= 31 and layer == 0:
            slices.update(nal)
        elif kind == 62:
            rpus.update(nal)
    frames = sum(n for (k, l), n in counts.items() if k <= 31 and l == 0)
    print(f"{path.rsplit('/', 1)[-1]}: {len(data) / 1e6:.1f} MB")
    print(f"  base layer slices {frames}, RPU {sum(n for (k, _), n in counts.items() if k == 62)}, enhancement {sum(n for (k, _), n in counts.items() if k == 63)}")
    print(f"  base slices sha256 {slices.hexdigest()[:16]}")
    print(f"  RPU sha256 {rpus.hexdigest()[:16]}")
