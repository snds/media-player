#!/usr/bin/env python3
"""CORE-127: publishes the generated adapter interfaces in core/bindings/adapters/.

The adapter contract (engineering/core/05-surface-adapter-contract.md) is defined once, in
`core_adapters!` in core/bindings/api. generate-bindings.sh turns it into Swift, Kotlin and
TypeScript inside core/generated/, which is never committed. This script copies the adapter part
of that output into core/bindings/adapters/, where surface teams read it and the contract links:

  swift/CoreAdapters.swift   the protocols and the types they use, from generated core_api.swift
  kotlin/CoreAdapters.kt     the interfaces and types, from generated core_api.kt
  ts/                        adapters.ts and every type file it needs, whole and compilable

The Swift and Kotlin files are excerpts for reading: an app builds against the whole generated
module. abi-check.py runs this: `write` refreshes the copy, `check` fails when it is stale.

  publish_adapters.py write <generated-dir>
  publish_adapters.py check <generated-dir>
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "bindings" / "adapters"

HEADER = (
    "{c} The surface adapter contract v0 (CORE-127, engineering/core/05-surface-adapter-contract.md).\n"
    "{c} Copied from the generated {src} by core/scripts/publish_adapters.py. Do not edit.\n"
    "{c} For reading: an app builds against the whole generated module, which has these and more.\n"
)
TS_IMPORT = re.compile(r'^import type \{ (\w+) \} from "\./(\w+)";', re.M)
TS_INTERFACE = re.compile(r"^export interface (\w+) \{", re.M)


def ts_files(ts_dir: Path) -> dict[str, str]:
    """adapters.ts and every type file it imports, directly or not."""
    out: dict[str, str] = {}
    todo = ["adapters"]
    while todo:
        name = todo.pop()
        if name in out:
            continue
        path = ts_dir / f"{name}.ts"
        if not path.is_file():
            sys.exit(f"publish_adapters: {path} is missing; run core/scripts/generate-bindings.sh")
        out[name] = path.read_text()
        todo += [m.group(2) for m in TS_IMPORT.finditer(out[name])]
    return out


def names(ts: dict[str, str]) -> tuple[list[str], list[str]]:
    """The interfaces, in the contract's order, and the types they use, sorted."""
    adapters = TS_INTERFACE.findall(ts["adapters"])
    types = sorted(n for n in ts if n != "adapters")
    return adapters, types


def blocks(text: str, decl: re.Pattern, wanted: list[str]) -> str:
    """Each wanted declaration, with the doc comment just above it, in the order of `wanted`."""
    lines = text.splitlines()
    found: dict[str, list[str]] = {}
    for i, line in enumerate(lines):
        m = decl.match(line)
        if not m or m.group(1) not in wanted or m.group(1) in found:
            continue
        start = i
        j = i - 1
        while j >= 0 and not lines[j].strip():
            j -= 1
        if j >= 0 and lines[j].strip() == "*/":
            while j >= 0 and lines[j].strip() != "/**":
                j -= 1
            start = j
        depth, opened, end = 0, False, i
        for end in range(i, len(lines)):
            depth += lines[end].count("{") - lines[end].count("}")
            opened = opened or "{" in lines[end]
            if opened and depth <= 0:
                break
        block = [l.rstrip() for l in lines[start : end + 1] if l.strip()]
        found[m.group(1)] = block
    missing = [w for w in wanted if w not in found]
    if missing:
        sys.exit(f"publish_adapters: not found in the generated code: {', '.join(missing)}")
    return "\n\n".join("\n".join(found[w]) for w in wanted) + "\n"


SWIFT_DECL = re.compile(r"^public (?:protocol|struct|enum) (\w+)\b")
KOTLIN_DECL = re.compile(r"^(?:public interface|data class|sealed class|enum class) (\w+)\b")


def kotlin_name(name: str) -> str:
    # UniFFI names an error type `…Exception` in Kotlin.
    return re.sub(r"Error$", "Exception", name)


def published(generated: Path) -> dict[str, str]:
    """Every file under core/bindings/adapters, by path relative to it."""
    ts = ts_files(generated / "ts")
    adapters, types = names(ts)
    wanted = adapters + types
    # UniFFI writes an error enum as `public \nenum X`.
    swift = re.sub(r"^public \n(enum )", r"public \1", (generated / "swift" / "core_api.swift").read_text(), flags=re.M)
    kotlin = (generated / "kotlin" / "uniffi" / "core_api" / "core_api.kt").read_text()
    out = {f"ts/{n}.ts": text for n, text in ts.items()}
    out["swift/CoreAdapters.swift"] = (
        HEADER.format(c="//", src="core_api.swift")
        + "// Module: the core's Swift package (core-uniffi).\n\nimport Foundation\n\n"
        + blocks(swift, SWIFT_DECL, wanted)
    )
    out["kotlin/CoreAdapters.kt"] = (
        HEADER.format(c="//", src="core_api.kt")
        + "\npackage uniffi.core_api\n\n"
        + blocks(kotlin, KOTLIN_DECL, [kotlin_name(n) for n in wanted])
    )
    return out


def on_disk() -> dict[str, str]:
    return {
        str(p.relative_to(OUT)): p.read_text()
        for p in sorted(OUT.rglob("*"))
        if p.is_file() and p.suffix in (".ts", ".swift", ".kt")
    }


def write(generated: Path) -> None:
    files = published(generated)
    for rel in on_disk():
        if rel not in files:
            (OUT / rel).unlink()
    for rel, text in files.items():
        (OUT / rel).parent.mkdir(parents=True, exist_ok=True)
        (OUT / rel).write_text(text)
    print(f"wrote {len(files)} files to {OUT.relative_to(ROOT.parent)}")


def stale(generated: Path) -> list[str]:
    """Files in core/bindings/adapters that don't match the generated code. Empty when current."""
    want, have = published(generated), on_disk()
    return sorted(
        [f"{rel} differs" for rel in want if rel in have and have[rel] != want[rel]]
        + [f"{rel} is missing" for rel in want if rel not in have]
        + [f"{rel} is no longer generated" for rel in have if rel not in want]
    )


def main(argv: list[str]) -> int:
    if len(argv) != 3 or argv[1] not in ("write", "check"):
        print(__doc__, file=sys.stderr)
        return 2
    generated = Path(argv[2])
    if argv[1] == "write":
        write(generated)
        return 0
    problems = stale(generated)
    for p in problems:
        print(f"  ! {p}", file=sys.stderr)
    if problems:
        print(
            "FAIL core/bindings/adapters is out of date. Run: core/scripts/generate-bindings.sh && "
            "core/scripts/abi-check.py write core/generated/swift",
            file=sys.stderr,
        )
        return 1
    print("ok core/bindings/adapters matches the generated code")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
