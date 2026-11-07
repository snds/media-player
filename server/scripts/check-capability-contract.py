#!/usr/bin/python3 -I
"""Fails if the server starts keeping device profiles (SRV-218): check-capability-contract.py [repo root]

Clients report what they can do, and the server decides from that report alone. So two things must not
appear:

- A file or folder named like a device profile, anywhere in the repo.
- Code under server/crates, outside tests, that reads which device a report says it is: its `model` or its
  `surface`. Only tests may touch those, and that's to show they change nothing.

It's a pattern check. It can't see a profile with an innocent name, or a lookup keyed on something else, such
as an engine's name. It reads names under the repo and the text of server/crates. It never opens research/
teardown or _teardown-cache, which nothing in the product may read.
"""
import os
import re
import sys
from pathlib import Path

NOT_OURS = {".git", "target", "node_modules", "_teardown-cache", "build", ".gradle", "DerivedData"}
PROFILE_NAME = re.compile(r"(device|client|player|tv|model)[-_ ]?(profile|quirk)s?", re.I)
READS_THE_DEVICE = re.compile(r"\b(DeviceModel|capabilities\.model|caps\.model|capabilities\.surface|caps\.surface|\.model\.(make|model))\b")


def names_like_a_profile(root):
    found = []
    for folder, dirs, files in os.walk(root):
        here = Path(folder)
        relative = here.relative_to(root)
        dirs[:] = [d for d in dirs if d not in NOT_OURS and relative / d != Path("research/teardown")]
        for name in dirs + files:
            if PROFILE_NAME.search(name):
                found.append(str(relative / name))
    return found


def code_reading_the_device(root):
    found = []
    crates = Path(root) / "server" / "crates"
    for path in sorted(crates.rglob("*.rs")):
        relative = path.relative_to(crates)
        if "tests" in relative.parts or "target" in relative.parts:
            continue
        code = path.read_text(encoding="utf-8", errors="replace").split("#[cfg(test)]")[0]
        for number, line in enumerate(code.splitlines(), 1):
            if line.lstrip().startswith("//"):
                continue
            if READS_THE_DEVICE.search(line):
                found.append(f"server/crates/{relative}:{number}: {line.strip()}")
    return found


def main(argv):
    if len(argv) > 1:
        print("usage: check-capability-contract.py [repo root]", file=sys.stderr)
        return 2
    root = Path(argv[0]) if argv else Path(__file__).resolve().parent.parent.parent
    problems = [f"named like a device profile: {n}" for n in names_like_a_profile(root)]
    problems += [f"reads which device a report says it is: {c}" for c in code_reading_the_device(root)]
    for problem in problems:
        print(f"FAILED: {problem}")
    if not problems:
        print("check-capability-contract: passed.")
    return 1 if problems else 0


sys.exit(main(sys.argv[1:]))
