#!/usr/bin/env python3
"""Turn the ticket tables in backlog/*.md into backlog/tickets.csv.

Each backlog file groups tickets under "### <EPIC-ID> ..." headings, followed by a
markdown table with the columns defined in plans/00-program-plan.md §8.
Usage: python3 tools/backlog_to_csv.py [--check]
--check validates IDs, columns, priorities and dependencies without writing.
"""
import csv
import re
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BACKLOG = ROOT / "backlog"
COLUMNS = ["ID", "Title", "Type", "Priority", "Phase", "Size", "Depends on", "Links", "Acceptance"]
TYPES = {"spike", "feature", "design", "infra", "test", "docs", "decision"}
PRIORITIES = {"P0", "P1", "P2", "P3"}
SIZES = {"S", "M", "L", "XL"}
EPIC_RE = re.compile(r"^###\s+(?:Epic\s+)?([A-Z]+-E\d+)\b[\s:—–-]*(.*)$")
ID_RE = re.compile(r"\b[A-Z]{2,5}-\d{3}\b")


def cells(line):
    return [c.strip() for c in line.strip().strip("|").split("|")]


def parse(path):
    epic, epic_title, header = "", "", None
    for n, line in enumerate(path.read_text().splitlines(), 1):
        m = EPIC_RE.match(line)
        if m:
            epic, epic_title, header = m.group(1), m.group(2).strip(), None
            continue
        if not line.startswith("|"):
            header = None
            continue
        row = cells(line)
        if row and row[0] == "ID":
            header = row
            continue
        if header is None or set("".join(row)) <= set("-: "):
            continue
        if header != COLUMNS:
            yield {"_error": f"{path.name}:{n}: table columns {header} != {COLUMNS}"}
            header = None
            continue
        rec = dict(zip(COLUMNS, row))
        rec.update(Epic=epic, **{"Epic title": epic_title}, File=path.name, _line=n)
        yield rec


def main():
    check = "--check" in sys.argv
    tickets, errors = [], []
    for path in sorted(BACKLOG.glob("*.md")):
        if path.name.startswith("00-"):
            continue
        for rec in parse(path):
            if "_error" in rec:
                errors.append(rec["_error"])
            else:
                tickets.append(rec)

    ids = Counter(t["ID"] for t in tickets)
    known = set(ids)
    for t in tickets:
        where = f'{t["File"]}:{t["_line"]} {t["ID"]}'
        if ids[t["ID"]] > 1:
            errors.append(f"{where}: duplicate ID")
        if t["Type"] not in TYPES:
            errors.append(f'{where}: type {t["Type"]!r}')
        if t["Priority"] not in PRIORITIES:
            errors.append(f'{where}: priority {t["Priority"]!r}')
        if t["Size"] not in SIZES:
            errors.append(f'{where}: size {t["Size"]!r}')
        for dep in ID_RE.findall(t["Depends on"]):
            if dep not in known:
                errors.append(f"{where}: depends on unknown {dep}")

    by_file = Counter((t["File"], t["Priority"]) for t in tickets)
    for f in sorted({t["File"] for t in tickets}):
        counts = " ".join(f"{p}={by_file[(f, p)]}" for p in sorted(PRIORITIES))
        print(f"{f}: {sum(by_file[(f, p)] for p in PRIORITIES)} tickets ({counts})")
    print(f"total: {len(tickets)} tickets, {len(errors)} problems")
    for e in errors[:50]:
        print("  " + e)

    if not check:
        out = BACKLOG / "tickets.csv"
        with out.open("w", newline="") as fh:
            w = csv.DictWriter(fh, fieldnames=["Epic", "Epic title", *COLUMNS, "File"], extrasaction="ignore")
            w.writeheader()
            w.writerows(sorted(tickets, key=lambda t: (t["Priority"], t["Phase"], t["ID"])))
        print(f"wrote {out.relative_to(ROOT)}")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
