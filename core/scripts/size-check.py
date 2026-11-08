#!/usr/bin/env python3
"""CORE-014: the core's binary size per target and architecture, against a committed baseline.

Each package job measures its own files and checks them:

  size-check.py measure <out.tsv> <target>/<arch>/<name>=<file> ...
  size-check.py check <baseline.tsv> <measured.tsv> ...
  size-check.py update <baseline.tsv> <measured.tsv> ...

`check` prints a table (and a Markdown copy to $GITHUB_STEP_SUMMARY when set) and fails when
any file grew by more than LIMIT_BYTES over its baseline. A file with no baseline row yet is
listed as "new" and passes; baseline rows a job did not measure are skipped. `update` writes
the measured sizes into the baseline, for a deliberate change: commit it with the reason.
"""

import os
import sys
from pathlib import Path

# 6 MB per architecture (ticket CORE-014), in decimal megabytes: 6,000,000 bytes.
LIMIT_BYTES = 6_000_000


def read_tsv(path: Path) -> dict[str, int]:
    """Rows of `key<TAB>bytes`; blank lines and `#` comments are skipped."""
    sizes = {}
    for line in path.read_text().splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        key, value = line.split("\t")
        sizes[key] = int(value)
    return sizes


def write_tsv(path: Path, sizes: dict[str, int], header: str = "") -> None:
    rows = "".join(f"{k}\t{v}\n" for k, v in sorted(sizes.items()))
    path.write_text(header + rows)


def mb(n: int) -> str:
    return f"{n / 1_000_000:.2f} MB"


def evaluate(baseline: dict[str, int], measured: dict[str, int], limit: int = LIMIT_BYTES):
    """Returns (ok, rows); a row is (key, baseline or None, now, change or None, verdict)."""
    ok, rows = True, []
    for key in sorted(measured):
        now, base = measured[key], baseline.get(key)
        if base is None:
            rows.append((key, None, now, None, "new"))
            continue
        change = now - base
        verdict = "ok"
        if change > limit:
            verdict = f"TOO BIG: grew {change:,} B, limit {limit:,} B"
            ok = False
        rows.append((key, base, now, change, verdict))
    return ok, rows


def table(rows) -> tuple[str, str]:
    """The rows as a plain table and as Markdown."""
    head = ("target/arch/file", "baseline", "now", "change", "result")
    cells = [
        (k, mb(b) if b is not None else "-", mb(n), f"{c:+,} B" if c is not None else "-", v)
        for k, b, n, c, v in rows
    ]
    widths = [max(len(r[i]) for r in [head, *cells]) for i in range(len(head))]
    plain = "\n".join("  ".join(c.ljust(w) for c, w in zip(r, widths)).rstrip() for r in [head, *cells])
    md = "\n".join(
        ["| " + " | ".join(head) + " |", "|" + "---|" * len(head)] + ["| " + " | ".join(r) + " |" for r in cells]
    )
    return plain, md


HEADER = (
    "# CORE-014: core binary size per target/arch/file, in bytes, from CI's package jobs.\n"
    "# CI fails when a file grows more than 6,000,000 bytes over its row here.\n"
    "# Change rows only on purpose: scripts/size-check.py update, then commit with the reason.\n"
)


def main(argv: list[str]) -> int:
    if len(argv) < 3 or argv[1] not in ("measure", "check", "update"):
        print(__doc__, file=sys.stderr)
        return 2
    if argv[1] == "measure":
        sizes = {}
        for arg in argv[3:]:
            key, _, file = arg.partition("=")
            if key.count("/") != 2 or not file:
                print(f"expected <target>/<arch>/<name>=<file>, got {arg!r}", file=sys.stderr)
                return 2
            sizes[key] = Path(file).stat().st_size
        write_tsv(Path(argv[2]), sizes)
        return 0
    if len(argv) < 4:
        print(__doc__, file=sys.stderr)
        return 2
    baseline_path = Path(argv[2])
    baseline = read_tsv(baseline_path) if baseline_path.is_file() else {}
    measured = {}
    for m in argv[3:]:
        measured.update(read_tsv(Path(m)))
    if argv[1] == "update":
        write_tsv(baseline_path, {**baseline, **measured}, HEADER)
        print(f"wrote {len(measured)} rows into {baseline_path}")
        return 0
    ok, rows = evaluate(baseline, measured)
    plain, md = table(rows)
    print(plain)
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a") as f:
            f.write(f"### Core binary size (CORE-014)\n\n{md}\n\n")
    if not ok:
        print(f"\nA file grew more than {mb(LIMIT_BYTES)} over core/size-baseline.tsv.", file=sys.stderr)
        print("If that is intended, run scripts/size-check.py update and commit why.", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
