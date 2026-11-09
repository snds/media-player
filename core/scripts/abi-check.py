#!/usr/bin/env python3
"""CORE-101: the ABI-diff gate on core/bindings/api.

The exported surface is the Swift that UniFFI generates, with comments and blank lines
removed, so a doc change never trips the gate. It is kept in core/bindings/abi-surface.txt,
whose first line is the CORE_ABI it was written for.

  abi-check.py write  <swift-dir>                 refresh the snapshot after a change
  abi-check.py check  <swift-dir> [base-snapshot] what CI runs

`write` also refreshes the published adapter interfaces in core/bindings/adapters (CORE-127,
publish_adapters.py), which sit next to core/generated/swift's parent.

`check` fails when:
  1. the snapshot, or core/bindings/adapters, does not match the generated code (run `write`
     and commit it), or
  2. an enum breaks the stable-number rule on its own (see below), or
  3. against the base branch's snapshot, the surface changed but CORE_ABI did not go up:
     any removed or changed line needs a MAJOR bump, additions alone need at least MINOR.
     Separately, an enum case that was removed, or whose wire number or raw value changed,
     needs a MAJOR bump, and the message names each one.

The stable-number rule (core/01 section 8.2). UniFFI 0.32 sends an enum case across the
boundary as its 1-based place in the declaration (`case 19: return .x` in the generated
converter), whatever its Rust discriminant is. So enum cases are append-only: a new case
goes at the end, and an existing case is never moved or removed without a MAJOR bump. Every
enum of plain names also carries explicit numbers (`#[repr(u8)]` or `#[repr(u16)]` with
`= N`), which become the Swift raw value and the Kotlin `value`, and each number must equal
the case's wire number, so a case put anywhere but the end fails here at once.

The rule is deliberately cautious. A changed line counts as a removal, so adding a field
to a record (which changes its initialiser) needs MAJOR, as it does for Swift callers.
"""

from __future__ import annotations

import re
import sys
from collections import Counter
from pathlib import Path
from typing import Optional, Tuple

ROOT = Path(__file__).resolve().parent.parent
SNAPSHOT = ROOT / "bindings" / "abi-surface.txt"
LIB = ROOT / "bindings" / "api" / "src" / "lib.rs"

Version = Tuple[int, int]


def core_abi() -> Version:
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


def parse_snapshot(text: str) -> tuple[Version, list[str]]:
    head, *body = text.splitlines()
    m = re.fullmatch(r"core-abi (\d+)\.(\d+)", head)
    if not m:
        raise ValueError("a snapshot must start with 'core-abi MAJOR.MINOR'")
    return (int(m.group(1)), int(m.group(2))), body


def read_snapshot(path: Path) -> tuple[Version, list[str]]:
    try:
        return parse_snapshot(path.read_text())
    except ValueError as e:
        sys.exit(f"abi-check: {path}: {e}")


def render(abi: Version, body: list[str]) -> str:
    return f"core-abi {abi[0]}.{abi[1]}\n" + "\n".join(body) + "\n"


def removed_and_added(old: list[str], new: list[str]) -> tuple[list[str], list[str]]:
    # Multiset difference: order changes alone do not count, duplicates do.
    o, n = Counter(old), Counter(new)
    return list((o - n).elements()), list((n - o).elements())


# The parts of the generated Swift that carry enum numbers.
CONVERTER = re.compile(r"^public struct FfiConverterType(\w+): FfiConverterRustBuffer \{")
WIRE_CASE = re.compile(r"^\s+case (\d+): return \.`?(\w+)`?(\()?")
RAW_ENUM = re.compile(r"^public (?:indirect )?enum (\w+): U?Int(?:8|16|32|64)\b")
RAW_CASE = re.compile(r"^\s+case `?(\w+)`? = (-?\d+)")


class Enums:
    """Each enum's cases, read from the generated Swift."""

    def __init__(self, body: list[str]):
        self.wire: dict[str, dict[str, int]] = {}  # enum -> case -> number on the wire
        self.raw: dict[str, dict[str, int]] = {}  # enum -> case -> Swift raw value
        self.has_payload: dict[str, bool] = {}
        converter = raw_enum = None
        for line in body:
            if line.startswith("}"):
                converter = raw_enum = None
            elif m := CONVERTER.match(line):
                converter = m.group(1)
            elif m := RAW_ENUM.match(line):
                raw_enum = m.group(1)
                self.raw[raw_enum] = {}
            elif converter and (m := WIRE_CASE.match(line)):
                self.wire.setdefault(converter, {})[m.group(2)] = int(m.group(1))
                self.has_payload[converter] = self.has_payload.get(converter, False) or bool(m.group(3))
            elif raw_enum and (m := RAW_CASE.match(line)):
                self.raw[raw_enum][m.group(1)] = int(m.group(2))


def rule_problems(enums: Enums) -> list[str]:
    """Breaks of the stable-number rule visible in one surface, with no base needed."""
    problems = []
    for name, cases in sorted(enums.wire.items()):
        if enums.has_payload.get(name):
            continue  # Swift can't give raw values to cases with fields; only the order holds.
        raw = enums.raw.get(name)
        if raw is None:
            problems.append(f"enum {name} has plain names but no explicit numbers: give it #[repr(u8)] or #[repr(u16)] and `= N` on every case")
            continue
        for case, wire in sorted(cases.items(), key=lambda kv: kv[1]):
            if raw.get(case) != wire:
                problems.append(
                    f"{name}.{case} is number {raw.get(case)} but goes on the wire as {wire}: "
                    "new cases go at the end, numbered one past the last"
                )
    return problems


def breaking_enum_changes(base: Enums, new: Enums) -> list[str]:
    """Enum changes against the base that need a MAJOR bump: a case removed or renumbered."""
    out = []
    for kind, old_map, new_map in (("wire number", base.wire, new.wire), ("raw value", base.raw, new.raw)):
        for name, cases in sorted(old_map.items()):
            now = new_map.get(name)
            if now is None:
                if kind == "wire number":
                    out.append(f"enum {name} was removed")
                continue
            for case, number in sorted(cases.items(), key=lambda kv: kv[1]):
                if case not in now:
                    if kind == "wire number":
                        out.append(f"{name}.{case} (number {number}) was removed")
                elif now[case] != number:
                    out.append(f"{name}.{case} changed {kind} from {number} to {now[case]}")
    return out


def ver(v: Version) -> str:
    return f"{v[0]}.{v[1]}"


def evaluate(abi: Version, body: list[str], base: Optional[Tuple[Version, list]]) -> Tuple[bool, list]:
    """The gate's decision for a surface (and the base branch's snapshot, if any).

    Returns (passed, lines to print). Separate from the file handling so it can be tested.
    """
    msgs: list[str] = []
    enums = Enums(body)
    problems = rule_problems(enums)
    if problems:
        msgs += [f"  ! {p}" for p in problems]
        msgs.append(f"FAIL {len(problems)} problem(s) with the stable enum number rule (core/01 section 8.2)")
        return False, msgs
    if base is None:
        msgs.append(f"ok snapshot matches core-abi {ver(abi)}; no base snapshot to compare with")
        return True, msgs

    base_abi, base_body = base
    removed, added = removed_and_added(base_body, body)
    if not removed and not added:
        if abi < base_abi:
            return False, [f"FAIL CORE_ABI went down from {ver(base_abi)} to {ver(abi)}"]
        return True, [f"ok surface unchanged since the base (core-abi {ver(abi)})"]

    breaking = breaking_enum_changes(Enums(base_body), enums)
    # Show lines that say something; braces and #endif alone only add noise.
    telling = lambda ls: [x.strip() for x in ls if re.search(r"\w", x) and x.strip() != "#endif"]  # noqa: E731
    msgs += [f"  ! {b}" for b in breaking]
    msgs += [f"  - {line}" for line in telling(removed)[:20]]
    msgs += [f"  + {line}" for line in telling(added)[:20]]
    if breaking and abi[0] <= base_abi[0]:
        msgs.append(
            f"FAIL {len(breaking)} enum case(s) removed or renumbered, so CORE_ABI needs a MAJOR bump "
            f"(base {ver(base_abi)}, now {ver(abi)})"
        )
        return False, msgs
    if removed and abi[0] <= base_abi[0]:
        msgs.append(
            f"FAIL {len(removed)} surface line(s) removed or changed, so CORE_ABI needs a MAJOR bump "
            f"(base {ver(base_abi)}, now {ver(abi)})"
        )
        return False, msgs
    if abi <= base_abi:
        msgs.append(
            f"FAIL {len(added)} surface line(s) added, so CORE_ABI needs at least a MINOR bump "
            f"(base {ver(base_abi)}, now {ver(abi)})"
        )
        return False, msgs
    msgs.append(f"ok surface changed ({len(removed)} removed, {len(added)} added) with core-abi {ver(base_abi)} -> {ver(abi)}")
    return True, msgs


def main(argv: list[str]) -> int:
    if len(argv) < 3 or argv[1] not in ("write", "check"):
        print(__doc__, file=sys.stderr)
        return 2
    abi, body = core_abi(), surface(Path(argv[2]))
    # The published adapter interfaces (CORE-127) are part of the same surface: kept with it.
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import publish_adapters

    generated = Path(argv[2]).resolve().parent
    if argv[1] == "write":
        problems = rule_problems(Enums(body))
        SNAPSHOT.write_text(render(abi, body))
        print(f"wrote {SNAPSHOT} for core-abi {ver(abi)} ({len(body)} lines)")
        publish_adapters.write(generated)
        for p in problems:
            print(f"  ! {p}", file=sys.stderr)
        return 1 if problems else 0

    if not SNAPSHOT.exists() or SNAPSHOT.read_text() != render(abi, body):
        print(
            f"FAIL {SNAPSHOT.relative_to(ROOT.parent)} is out of date with the generated Swift or CORE_ABI.\n"
            "     Run: core/scripts/generate-bindings.sh && core/scripts/abi-check.py write core/generated/swift\n"
            "     then commit it, with a CORE_ABI bump if the surface changed.",
            file=sys.stderr,
        )
        return 1
    stale = publish_adapters.stale(generated)
    if stale:
        for s in stale:
            print(f"  ! core/bindings/adapters/{s}", file=sys.stderr)
        print(
            "FAIL core/bindings/adapters is out of date with the generated code.\n"
            "     Run: core/scripts/generate-bindings.sh && core/scripts/abi-check.py write core/generated/swift\n"
            "     then commit it.",
            file=sys.stderr,
        )
        return 1
    base = read_snapshot(Path(argv[3])) if len(argv) >= 4 and Path(argv[3]).is_file() else None
    passed, msgs = evaluate(abi, body, base)
    for m in msgs:
        print(m, file=sys.stdout if passed or not m.startswith("FAIL") else sys.stderr)
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
