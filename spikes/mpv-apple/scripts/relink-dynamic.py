#!/usr/bin/env python3
"""Re-links MPVKit's published static archives, unchanged, into one dynamic framework each, for one platform.

Nothing is compiled from source. Each archive goes through the Apple linker with -force_load. Dependencies between
archives are worked out from their symbol tables. Archives that need each other are merged into one framework.

Usage: relink-dynamic.py <platform> <xcframeworks dir> <output dir>
Platform is one of: ios, ios-sim, tvos, tvos-sim
"""
import collections, os, plistlib, re, shutil, subprocess, sys

PLATFORMS = {
    "ios":      dict(slice="ios-arm64", sdk="iphoneos", target="arm64-apple-ios15.0", plist="iPhoneOS"),
    "ios-sim":  dict(slice="ios-arm64_x86_64-simulator", sdk="iphonesimulator", target="arm64-apple-ios15.0-simulator", plist="iPhoneSimulator"),
    "tvos":     dict(slice="tvos-arm64_arm64e", sdk="appletvos", target="arm64-apple-tvos15.0", plist="AppleTVOS"),
    "tvos-sim": dict(slice="tvos-arm64_x86_64-simulator", sdk="appletvsimulator", target="arm64-apple-tvos15.0-simulator", plist="AppleTVSimulator"),
}
SYSTEM = """-framework Foundation -framework CoreFoundation -framework CoreMedia -framework CoreVideo -framework CoreGraphics
-framework CoreText -framework AudioToolbox -framework AVFoundation -framework VideoToolbox -framework Metal -framework QuartzCore
-framework IOSurface -framework Security -framework UIKit -framework OpenGLES
-lz -lbz2 -liconv -lexpat -lresolv -lxml2 -lc++""".split()


def run(cmd):
    r = subprocess.run(cmd, capture_output=True, text=True, errors="replace")
    if r.returncode:
        sys.exit("FAILED: " + " ".join(cmd[:8]) + "\n" + r.stderr[-6000:])
    return r.stdout


def sccs(graph):
    """Groups of archives that depend on each other, dependencies first (Tarjan)."""
    index, low, stack, on, out, n = {}, {}, [], set(), [], [0]
    def go(v):
        index[v] = low[v] = n[0]; n[0] += 1
        stack.append(v); on.add(v)
        for w in sorted(graph[v]):
            if w not in index:
                go(w); low[v] = min(low[v], low[w])
            elif w in on:
                low[v] = min(low[v], index[w])
        if low[v] == index[v]:
            c = []
            while True:
                w = stack.pop(); on.discard(w); c.append(w)
                if w == v:
                    break
            out.append(sorted(c))
    sys.setrecursionlimit(10000)
    for v in sorted(graph):
        if v not in index:
            go(v)
    return out


def main():
    plat, xcdir, outroot = sys.argv[1:4]
    p = PLATFORMS[plat]
    out = os.path.join(outroot, plat)
    thin = os.path.join(outroot, "thin", plat)
    shutil.rmtree(out, ignore_errors=True)
    os.makedirs(out); os.makedirs(thin, exist_ok=True)

    archives, headers = {}, {}
    for x in sorted(os.listdir(xcdir)):
        if not x.endswith(".xcframework"):
            continue
        name = x[:-len(".xcframework")]
        sl = os.path.join(xcdir, x, p["slice"])
        if name == "MoltenVK":
            src = os.path.join(sl, "libMoltenVK.a")
        else:
            src = os.path.join(sl, name + ".framework", name)
            if os.path.isdir(os.path.join(sl, name + ".framework", "Headers")):
                headers[name] = os.path.join(sl, name + ".framework", "Headers")
        dst = os.path.join(thin, name + ".a")
        if not os.path.exists(dst):
            archs = run(["lipo", "-archs", src]).split()
            if archs == ["arm64"]:
                shutil.copyfile(src, dst)
            else:
                run(["lipo", src, "-thin", "arm64", "-output", dst])
        archives[name] = dst

    defined, undefined, hidden = {}, {}, {}
    for name, a in archives.items():
        d, u, h = set(), set(), set()
        for line in run(["nm", "-m", a]).splitlines():
            sym = line.split(" ")[-1]
            if "non-external" in line:
                continue
            if "(undefined)" in line:
                u.add(sym)
            elif "private external" in line:
                h.add(sym)
            elif "external" in line:
                d.add(sym)
        defined[name], undefined[name], hidden[name] = d, u - d - h, h
    owner, hidden_owner = {}, {}
    for name in archives:
        for s in defined[name]:
            owner.setdefault(s, name)
        for s in hidden[name]:
            hidden_owner.setdefault(s, name)
    graph = {n: {owner[s] for s in undefined[n] if s in owner and owner[s] != n} for n in archives}
    # A hidden symbol can't cross a dynamic library boundary. Edges both ways force the two archives into one framework.
    for n in archives:
        for s in undefined[n]:
            if s not in owner and s in hidden_owner and hidden_owner[s] != n:
                graph[n].add(hidden_owner[s])
                graph[hidden_owner[s]].add(n)
    groups = sccs(graph)

    fw_of = {}
    for g in groups:
        for n in g:
            fw_of[n] = g[0]
    report = []
    sdk = run(["xcrun", "--sdk", p["sdk"], "--show-sdk-path"]).strip()
    for g in groups:
        main_name = g[0]
        fw = os.path.join(out, main_name + ".framework")
        os.makedirs(fw)
        deps = sorted({fw_of[w] for n in g for w in graph[n]} - {main_name})
        cmd = ["xcrun", "--sdk", p["sdk"], "clang", "-dynamiclib", "-target", p["target"], "-isysroot", sdk,
               "-install_name", f"@rpath/{main_name}.framework/{main_name}", "-F", out,
               "-Wl,-dead_strip_dylibs", "-Wl,-headerpad_max_install_names", "-Wl,-w",
               "-o", os.path.join(fw, main_name)]
        if len(g) == 1:
            cmd.append("-Wl,-force_load," + archives[g[0]])
        else:
            # Merged archives repeat some internal objects, so force_load would clash. Ask for every public
            # symbol instead: the linker pulls what those need and takes each duplicate object only once.
            rsp = os.path.join(thin, main_name + ".rsp")
            with open(rsp, "w") as f:
                for s in sorted(set().union(*(defined[n] for n in g))):
                    f.write(f"-Wl,-u,{s}\n")
            cmd += ["@" + rsp] + [archives[n] for n in g]
        for d in deps:
            cmd += ["-framework", d]
        cmd += SYSTEM
        run(cmd)
        for n in g:
            if n in headers:
                shutil.copytree(headers[n], os.path.join(fw, "Headers"), dirs_exist_ok=True)
        with open(os.path.join(fw, "Info.plist"), "wb") as f:
            plistlib.dump({
                "CFBundleDevelopmentRegion": "en", "CFBundleExecutable": main_name,
                "CFBundleIdentifier": "spike.mpvapple." + main_name.replace("_", "-"),
                "CFBundleInfoDictionaryVersion": "6.0", "CFBundleName": main_name[:15], "CFBundlePackageType": "FMWK",
                "CFBundleShortVersionString": "1.0.0", "CFBundleVersion": "1",
                "CFBundleSupportedPlatforms": [p["plist"]], "MinimumOSVersion": "15.0",
            }, f)
        size = os.path.getsize(os.path.join(fw, main_name))
        report.append((main_name, "+".join(g), size, deps))
        print(f"{main_name:22} {size:>10} merged={'+'.join(g) if len(g)>1 else '-'} deps={','.join(deps)}", flush=True)
    print(f"TOTAL {sum(r[2] for r in report)} bytes in {len(report)} frameworks")


main()
