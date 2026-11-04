#!/usr/bin/env python3
"""For every slice used here: file type, architectures, minimum OS from the object files.
Also prints FFmpeg's configure string, FFmpeg's licence string and mpv build options found in the shipped binaries.
Reads files only. Usage: inspect-archives.py <xcframeworks dir>"""
import glob, os, plistlib, re, subprocess, sys

def run(*a):
    return subprocess.run(a, capture_output=True, text=True, errors="replace").stdout

SLICES = ["ios-arm64", "ios-arm64_x86_64-simulator", "tvos-arm64_arm64e", "tvos-arm64_x86_64-simulator"]
root = sys.argv[1]
for x in sorted(glob.glob(os.path.join(root, "*.xcframework"))):
    name = os.path.basename(x)[:-len(".xcframework")]
    info = plistlib.load(open(os.path.join(x, "Info.plist"), "rb"))
    for lib in info["AvailableLibraries"]:
        if lib["LibraryIdentifier"] not in SLICES:
            continue
        p = os.path.join(x, lib["LibraryIdentifier"], lib["LibraryPath"])
        b = p
        if p.endswith(".framework"):
            b = os.path.join(p, os.path.basename(p)[:-len(".framework")])
        kind = "static" if "ar archive" in run("file", "-b", b) else "DYNAMIC?"
        arch = run("lipo", "-archs", b).strip()
        load = run("otool", "-l", b)
        minos = sorted(set(re.findall(r"minos ([\d.]+)", load)) | set(re.findall(r"version ([\d.]+)\n\s+sdk", load)))
        print(f"{name:20} {lib['LibraryIdentifier']:30} {kind:8} {arch:14} minos={','.join(minos)} size={os.path.getsize(b)}")

print()
for name in ["Libavcodec", "Libavutil", "Libmpv", "Libplacebo"]:
    b = os.path.join(root, f"{name}.xcframework", "ios-arm64", f"{name}.framework", name)
    s = run("strings", "-n", "8", b)
    if name == "Libavcodec":
        for line in s.splitlines():
            if "--prefix" in line or "--enable-" in line:
                print("FFMPEG CONFIG:", line)
    for line in s.splitlines():
        if re.search(r"(^|\s)(L?GPL)\b.*(version|later)", line) and len(line) < 120:
            print(f"{name} licence string: {line}")
    if name == "Libmpv":
        for line in s.splitlines():
            if line.startswith("-D") or "-Dgpl" in line or "Dlibmpv" in line:
                print("MPV CONFIG:", line)
