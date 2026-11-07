#!/usr/bin/python3 -I
"""A tiny stand-in for pkg-config, which this Mac doesn't have, on Linux too so a build reads only the
libraries it built itself. FFmpeg's configure only needs
--exists, --cflags and --libs, optionally with --static, and one package with an optional version
test. Written for the spike and the server build script: reads .pc files in PKG_CONFIG_LIBDIR."""
import os
import re
import sys


def read_pc(name):
    for d in os.environ.get("PKG_CONFIG_LIBDIR", "").split(":"):
        p = os.path.join(d, name + ".pc")
        if os.path.exists(p):
            vars_, fields = {}, {}
            for line in open(p):
                line = line.split("#")[0].strip()
                m = re.match(r"^([A-Za-z0-9_.]+)=(.*)$", line)
                if m:
                    vars_[m[1]] = sub(m[2], vars_)
                    continue
                m = re.match(r"^([A-Za-z.]+):\s*(.*)$", line)
                if m:
                    fields[m[1]] = sub(m[2], vars_)
            return fields
    return None


def sub(s, v):
    return re.sub(r"\$\{(\w+)\}", lambda m: v.get(m[1], ""), s)


def vtuple(s):
    return [int(x) for x in re.findall(r"\d+", s)]


def main(argv):
    flags = [a for a in argv if a.startswith("--")]
    words = " ".join(a for a in argv if not a.startswith("--")).split()
    if "--version" in flags:
        print("0.29.2")
        return 0
    if not words:
        return 1
    name = words[0]
    pc = read_pc(name)
    if pc is None:
        print(f"Package {name} was not found", file=sys.stderr)
        return 1
    if len(words) >= 3:
        have, want = vtuple(pc.get("Version", "0")), vtuple(words[2])
        ok = {">=": have >= want, "<=": have <= want, "=": have == want, ">": have > want, "<": have < want}[words[1]]
        if not ok:
            print(f"{name} {pc.get('Version')} fails {words[1]} {words[2]}", file=sys.stderr)
            return 1
    out = []
    if "--cflags" in flags:
        out.append(pc.get("Cflags", ""))
    if "--libs" in flags:
        out.append(pc.get("Libs", ""))
        if "--static" in flags:
            out.append(pc.get("Libs.private", ""))
    if "--modversion" in flags:
        out.append(pc.get("Version", ""))
    if out:
        print(" ".join(x for x in out if x))
    return 0


sys.exit(main(sys.argv[1:]))
