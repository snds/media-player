#!/usr/bin/env python3
"""Offline checks on an archived device .app. None of this is Apple's validation: that needs a paid account.
Checks each embedded framework for: dynamic type, architectures, platform, minimum OS, bundle fields, stripped headers,
link paths. Private-API scan: every imported symbol must be exported by the SDK's .tbd files. Selectors go in a report.
Usage: check-store.py <path to .app> <sdk name>"""
import glob, os, plistlib, re, subprocess, sys

app, sdk_name = sys.argv[1:3]


def run(*a):
    return subprocess.run(a, capture_output=True, text=True, errors="replace").stdout


sdk = run("xcrun", "--sdk", sdk_name, "--show-sdk-path").strip()
want_platform = {"iphoneos": "IOS", "appletvos": "TVOS"}[sdk_name]
want_bundle_platform = {"iphoneos": "iPhoneOS", "appletvos": "AppleTVOS"}[sdk_name]

print("building list of symbols the SDK exports...", flush=True)
exported = set()
tbds = glob.glob(sdk + "/usr/lib/**/*.tbd", recursive=True) + glob.glob(sdk + "/System/Library/Frameworks/**/*.tbd", recursive=True)
for t in tbds:
    text = open(t, errors="replace").read()
    for kind, body in re.findall(r"(objc-classes|objc-eh-types|objc-ivars|symbols|weak-symbols|thread-local-symbols):\s*\[(.*?)\]", text, re.S):
        for s in body.replace("\n", " ").split(","):
            s = s.strip().strip("'\"")
            if not s:
                continue
            if kind == "objc-classes":
                exported |= {"_OBJC_CLASS_$_" + s, "_OBJC_METACLASS_$_" + s}
            elif kind == "objc-eh-types":
                exported.add("_OBJC_EHTYPE_$_" + s)
            elif kind == "objc-ivars":
                exported.add("_OBJC_IVAR_$_" + s)
            else:
                exported.add(s)
print(f"  {len(tbds)} tbd files, {len(exported)} exported symbols")

print("reading words used in the SDK's public headers...", flush=True)
words = set()
for h in glob.glob(sdk + "/System/Library/Frameworks/**/*.h", recursive=True) + glob.glob(sdk + "/usr/include/**/*.h", recursive=True):
    words |= set(re.findall(r"[A-Za-z_][A-Za-z0-9_]*", open(h, errors="replace").read()))
print(f"  {len(words)} distinct words")

fail = []
fwdir = os.path.join(app, "Frameworks")
fws = sorted(os.listdir(fwdir))
binaries = [(os.path.basename(app)[:-4], os.path.join(app, os.path.basename(app)[:-4]))]
for f in fws:
    p = os.path.join(fwdir, f)
    if not f.endswith(".framework"):
        fail.append(f"{f}: not a framework")
        continue
    stem = f[:-len(".framework")]
    b = os.path.join(p, stem)
    binaries.append((stem, b))
    kind = run("file", "-b", b).strip()
    archs = run("lipo", "-archs", b).strip()
    build = run("vtool", "-show-build", b)
    plat = re.search(r"platform (\w+)", build)
    minos = re.search(r"minos ([\d.]+)", build)
    info = plistlib.load(open(os.path.join(p, "Info.plist"), "rb"))
    items = sorted(os.listdir(p))
    problems = []
    if "dynamically linked shared library" not in kind:
        problems.append("not dynamic: " + kind)
    if archs != "arm64":
        problems.append("architectures: " + archs)
    if not plat or plat.group(1) != want_platform:
        problems.append("platform: " + (plat.group(1) if plat else "?"))
    if info.get("CFBundleSupportedPlatforms") != [want_bundle_platform]:
        problems.append(f"CFBundleSupportedPlatforms {info.get('CFBundleSupportedPlatforms')}")
    if info.get("CFBundleExecutable") != stem or info.get("CFBundlePackageType") != "FMWK":
        problems.append("bundle fields wrong")
    if info.get("MinimumOSVersion") != (minos.group(1) if minos else None):
        problems.append(f"plist minimum OS {info.get('MinimumOSVersion')} vs binary {minos and minos.group(1)}")
    if not re.fullmatch(r"[A-Za-z0-9.-]+", info.get("CFBundleIdentifier", "")):
        problems.append("bad bundle id " + str(info.get("CFBundleIdentifier")))
    for extra in ("Headers", "Modules", "PrivateHeaders"):
        if extra in items:
            problems.append(extra + " left in bundle")
    if glob.glob(p + "/**/*.a", recursive=True):
        problems.append("static library inside")
    print(f"{stem:22} {os.path.getsize(b):>10} {archs:6} {plat.group(1) if plat else '?':5} minos={minos.group(1) if minos else '?'} dynamic={'yes' if 'dynamically' in kind else 'NO'} bundle_items={','.join(items)} {'PROBLEMS: ' + '; '.join(problems) if problems else 'ok'}")
    fail += [f"{stem}: {x}" for x in problems]

print("\n== link paths and imported symbols ==")
private_links, missing_all, sim_refs, dl_users, bitcode = [], {}, [], [], []
selector_hits = {}
for stem, b in binaries:
    lines = run("otool", "-L", b).splitlines()[1:]
    for l in lines:
        path = l.strip().split(" (")[0]
        if "PrivateFrameworks" in path:
            private_links.append(f"{stem}: {path}")
        if not re.match(r"^(@rpath/|/usr/lib/|/System/Library/Frameworks/)", path):
            fail.append(f"{stem}: odd link path {path}")
    loads = run("otool", "-l", b)
    if "__LLVM" in loads or "__bitcode" in loads:
        bitcode.append(stem)
    missing = []
    # With -m, nm says which library an undefined symbol comes from. Those from our own frameworks are skipped.
    for l in run("nm", "-um", b).splitlines():
        m = re.search(r"(?:external|weak external)\s+(\S+)\s+\(from (\S+)\)", l)
        if not m:
            continue
        sym, lib = m.groups()
        if os.path.exists(os.path.join(fwdir, lib + ".framework")):
            continue
        if sym not in exported:
            missing.append(f"{sym} (from {lib})")
    if missing:
        missing_all[stem] = sorted(missing)
    und = run("nm", "-u", b)
    if re.search(r"^_dlsym$|^_dlopen$", und, re.M):
        dl_users.append(stem)
    strs = run("strings", "-n", "8", b)
    if "PrivateFrameworks" in strs or "iPhoneSimulator.platform" in strs or "AppleTVSimulator.platform" in strs:
        sim_refs.append(stem)
    names = run("otool", "-v", "-s", "__TEXT", "__objc_methname", b)
    sels = set(re.findall(r"^[0-9a-f]+\s+(\S+)$", names, re.M))
    def public(sel):
        head = sel.split(":")[0]
        # setFoo: is the setter of a public property foo.
        alt = head[3].lower() + head[4:] if head.startswith("set") and len(head) > 3 else head
        return head in words or alt in words or head.lstrip("_") in words
    unknown = sorted(s for s in sels if not public(s) and not s.startswith(("T@", "T#", "T^", "TB", "TQ", "Tf", "Tq", "Tr", "T{", ".cxx")) and not s.endswith("MVK") and not s.endswith("MVK:"))
    if unknown:
        selector_hits[stem] = unknown

print("links to private frameworks:", private_links or "none")
print("no bitcode:", "yes" if not bitcode else bitcode)
print("mention PrivateFrameworks or simulator paths in strings:", sim_refs or "none")
print("import dlopen or dlsym (could look up anything at run time; not proof of private use):", dl_users or "none")
print("imported symbols not exported by the SDK:", "none" if not missing_all else "")
for k, v in missing_all.items():
    print(f"  {k}: {len(v)}: {', '.join(v[:40])}")
print("Objective-C selector names not found as a word in any public SDK header (includes each library's own methods; MoltenVK's own *MVK names left out):")
for k, v in selector_hits.items():
    print(f"  {k}: {len(v)}: {' '.join(v)}")
print("\nfailed checks:", fail or "none")
print("app size bytes, uncompressed:", sum(os.path.getsize(os.path.join(d, f)) for d, _, fs in os.walk(app) for f in fs))
print("frameworks size bytes, uncompressed:", sum(os.path.getsize(os.path.join(d, f)) for d, _, fs in os.walk(fwdir) for f in fs))
