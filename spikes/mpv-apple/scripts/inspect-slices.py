#!/usr/bin/env python3
"""Reports, for each xcframework, its slices and whether each iOS and tvOS binary is dynamic or static.
Reads files only. Usage: inspect-slices.py <xcframeworks dir>"""
import glob, os, plistlib, subprocess, sys

root = sys.argv[1]
for x in sorted(glob.glob(os.path.join(root, "*.xcframework"))):
    name = os.path.basename(x)[:-len(".xcframework")]
    info = plistlib.load(open(os.path.join(x, "Info.plist"), "rb"))
    ids = sorted(l["LibraryIdentifier"] for l in info["AvailableLibraries"])
    print(f"## {name}: {' '.join(ids)}")
    for lib in info["AvailableLibraries"]:
        lid = lib["LibraryIdentifier"]
        if lid not in ("ios-arm64", "tvos-arm64"):
            continue
        path = os.path.join(x, lid, lib["LibraryPath"])
        binary = path
        if path.endswith(".framework"):
            stem = os.path.basename(path)[:-len(".framework")]
            binary = os.path.join(path, stem)
            if not os.path.exists(binary):
                binary = os.path.join(path, "Versions", "A", stem)
        kind = subprocess.run(["file", "-b", binary], capture_output=True, text=True).stdout.strip()[:70]
        size = os.path.getsize(binary) if os.path.exists(binary) else -1
        print(f"  {lid:12} {size:>11} {kind} [{lib['LibraryPath']}]")
