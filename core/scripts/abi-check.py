#!/usr/bin/env python3
"""CORE-101: the ABI-diff gate on core/bindings/api.

The exported surface is the Swift that UniFFI generates, with comments and blank lines
removed, so a doc change never trips the gate. It is kept in core/bindings/abi-surface.txt,
whose first line is the CORE_ABI it was written for.

  abi-check.py write  <swift-dir>                 refresh the snapshot after a change
  abi-check.py check  <swift-dir> [base-snapshot] what CI runs

`check` fails when:
  1. the snapshot does not match the generated Swift (run `write` and commit it), or
  2. against the base branch's snapshot, the surface changed but CORE_ABI did not go up:
     any removed or changed line needs a MAJOR bump, additions alone need at least MINOR.

The rule is deliberately cautious. A changed line counts as a removal, so adding a field
to a record (which changes its initialiser) needs MAJOR, as it does for Swift callers.
"""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SNAPSHOT = ROOT / "bindings" / "abi-surface.txt"
LIB = ROOT / "bindings" / "api" / "src" / "lib.rs"


def core_abi() -> tuple[int, int]:
    m = re.search(r'pub const CORE_ABI: &str = "(\d+)\.(\d+)";', LIB.read_text())
    if not m:
        sys.exit(f"abi-check: no CORE_ABI = \"MAJOR.MINOR\" in {LIB}")
    return int(m.group(1)), int(m.group(2))


def strip_swift(text: str) -> list[str]:
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    out = []
    for line in text.splitlines():
        s = line.rstrip()
        if not s.strip() or s.lstrip().startswith("//"):
            continue
        out.append(s)
    return out


def surface(swift_dir: Path) -> list[str]:
    files = sorted(swift_dir.glob("*.swift"))
    if not files:
        sys.exit(f"abi-check: no .swift files in {swift_dir}")
    lines = []
    for f in files:
        lines.append(f"== {f.name}")
        lines.extend(strip_swift(f.read_text()))
    return lines


def read_snapshot(path: Path) -> tuple[tuple[int, int], list[str]]:
    head, *body = path.read_text().splitlines()
    m = re.fullmatch(r"core-abi (\d+)\.(\d+)", head)
    if not m:
        sys.exit(f"abi-check: {path} must start with 'core-abi MAJOR.MINOR'")
    return (int(m.group(1)), int(m.group(2))), body


def render(abi: tuple[int, int], body: list[str]) -> str:
    return f"core-abi {abi[0]}.{abi[1]}\n" + "\n".join(body) + "\n"


def removed_and_added(old: list[str], new: list[str]) -> tuple[list[str], list[str]]:
    # Multiset difference: order changes alone do not count, duplicates do.
    from collections import Counter

    o, n = Counter(old), Counter(new)
    return list((o - n).elements()), list((n - o).elements())


def main(argv: list[str]) -> int:
    if len(argv) < 3 or argv[1] not in ("write", "check"):
        print(__doc__, file=sys.stderr)
        return 2
    abi, body = core_abi(), surface(Path(argv[2]))
    if argv[1] == "write":
        SNAPSHOT.write_text(render(abi, body))
        print(f"wrote {SNAPSHOT} for core-abi {abi[0]}.{abi[1]} ({len(body)} lines)")
        return 0

    if not SNAPSHOT.exists() or SNAPSHOT.read_text() != render(abi, body):
        print(
            f"FAIL {SNAPSHOT.relative_to(ROOT.parent)} is out of date with the generated Swift or CORE_ABI.\n"
            "     Run: core/scripts/generate-bindings.sh && core/scripts/abi-check.py write core/generated/swift\n"
            "     then commit it, with a CORE_ABI bump if the surface changed.",
            file=sys.stderr,
        )
        return 1
    if len(argv) < 4 or not Path(argv[3]).is_file():
        print(f"ok snapshot matches core-abi {abi[0]}.{abi[1]}; no base snapshot to compare with")
        return 0

    base_abi, base_body = read_snapshot(Path(argv[3]))
    removed, added = removed_and_added(base_body, body)
    ver = lambda v: f"{v[0]}.{v[1]}"  # noqa: E731
    if not removed and not added:
        if abi < base_abi:
            print(f"FAIL CORE_ABI went down from {ver(base_abi)} to {ver(abi)}", file=sys.stderr)
            return 1
        print(f"ok surface unchanged since the base (core-abi {ver(abi)})")
        return 0
    # Show lines that say something; braces and #endif alone only add noise.
    telling = lambda ls: [x.strip() for x in ls if re.search(r"\w", x) and x.strip() != "#endif"]  # noqa: E731
    for line in telling(removed)[:20]:
        print(f"  - {line}")
    for line in telling(added)[:20]:
        print(f"  + {line}")
    if removed and abi[0] <= base_abi[0]:
        print(
            f"FAIL {len(removed)} surface line(s) removed or changed, so CORE_ABI needs a MAJOR bump "
            f"(base {ver(base_abi)}, now {ver(abi)})",
            file=sys.stderr,
        )
        return 1
    if abi <= base_abi:
        print(
            f"FAIL {len(added)} surface line(s) added, so CORE_ABI needs at least a MINOR bump "
            f"(base {ver(base_abi)}, now {ver(abi)})",
            file=sys.stderr,
        )
        return 1
    print(f"ok surface changed ({len(removed)} removed, {len(added)} added) with core-abi {ver(base_abi)} -> {ver(abi)}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
