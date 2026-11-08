#!/usr/bin/env python3
"""AND-135's rule for the core's Android libraries (CORE-011).

  check-android-libs.py <jni-dir> [abi ...]

Fails unless every required ABI folder holds at least one .so, each .so is an ELF file for
that ABI, and every loadable segment is aligned to at least 16 KB (0x4000). Android 15+
devices with 16 KB pages refuse libraries aligned to 4 KB, and Google Play requires 16 KB.

The rule applies to every ABI, 32-bit included, as AND-135 asks. Reads the ELF headers
itself, so it needs no NDK tools. Default ABIs: arm64-v8a armeabi-v7a x86_64.
"""

import struct
import sys
from pathlib import Path

PAGE = 0x4000
PT_LOAD = 1
# ABI folder -> (ELF class: 1 = 32-bit, 2 = 64-bit, e_machine)
ABIS = {
    "arm64-v8a": (2, 183),  # EM_AARCH64
    "armeabi-v7a": (1, 40),  # EM_ARM
    "x86_64": (2, 62),  # EM_X86_64
    "x86": (1, 3),  # EM_386
}


def load_aligns(path: Path) -> tuple[int, int, list[int]]:
    data = path.read_bytes()
    if data[:4] != b"\x7fELF":
        raise ValueError("not an ELF file")
    cls, endian = data[4], data[5]
    if endian != 1:
        raise ValueError("not little-endian")
    if cls == 1:
        machine, phoff, phentsize, phnum = (
            struct.unpack_from("<H", data, 18)[0],
            struct.unpack_from("<I", data, 28)[0],
            *struct.unpack_from("<HH", data, 42),
        )
    elif cls == 2:
        machine, phoff, phentsize, phnum = (
            struct.unpack_from("<H", data, 18)[0],
            struct.unpack_from("<Q", data, 32)[0],
            *struct.unpack_from("<HH", data, 54),
        )
    else:
        raise ValueError(f"unknown ELF class {cls}")
    aligns = []
    for i in range(phnum):
        off = phoff + i * phentsize
        if struct.unpack_from("<I", data, off)[0] != PT_LOAD:
            continue
        # p_align is the last field of a program header in both classes.
        aligns.append(
            struct.unpack_from("<I", data, off + 28)[0]
            if cls == 1
            else struct.unpack_from("<Q", data, off + 48)[0]
        )
    return cls, machine, aligns


def main(argv: list[str]) -> int:
    if len(argv) < 2:
        print(__doc__, file=sys.stderr)
        return 2
    root = Path(argv[1])
    required = argv[2:] or ["arm64-v8a", "armeabi-v7a", "x86_64"]
    problems = []
    for abi in required:
        if abi not in ABIS:
            problems.append(f"{abi}: unknown ABI")
            continue
        libs = sorted((root / abi).glob("*.so"))
        if not libs:
            problems.append(f"{abi}: no .so files in {root / abi}")
            continue
        want_cls, want_machine = ABIS[abi]
        for lib in libs:
            try:
                cls, machine, aligns = load_aligns(lib)
            except (ValueError, struct.error) as e:
                problems.append(f"{abi}/{lib.name}: {e}")
                continue
            if (cls, machine) != (want_cls, want_machine):
                problems.append(f"{abi}/{lib.name}: built for the wrong ABI (class {cls}, machine {machine})")
                continue
            low = [a for a in aligns if a < PAGE]
            if not aligns or low:
                problems.append(
                    f"{abi}/{lib.name}: LOAD segment aligned to {', '.join(hex(a) for a in low) or 'nothing'}, needs at least 0x4000"
                )
                continue
            print(f"ok {abi}/{lib.name}: {len(aligns)} LOAD segments, smallest alignment {hex(min(aligns))}, {lib.stat().st_size} bytes")
    extra = sorted(p.name for p in root.iterdir() if p.is_dir() and p.name not in required) if root.is_dir() else []
    if extra:
        problems.append(f"unexpected ABI folders: {', '.join(extra)}")
    for p in problems:
        print(f"FAIL {p}", file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
