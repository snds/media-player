#!/usr/bin/python3 -I
# usage: compare-16k.py WORK_DIR BASELINE_DIR CONTROL_DIR OUT_DIR RUNS - judges the 16 KB runs. Prints PASS or FAIL for each check.
# BASELINE_DIR is the earlier 4 KB run. CONTROL_DIR is this build on 4 KB, which also has the no-clock clips and per-frame hashes.
# Real-time frame counts are reported, not judged. Real-time hashes are judged against the earlier 4 KB run.
# No-clock clips must match the 4 KB control frame for frame, because that's the only fair reference for that mode.
import os, re, shutil, subprocess, sys

work, base, control, out, runs = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4], int(sys.argv[5])
here = os.path.dirname(os.path.abspath(sys.argv[0]))
os.makedirs(out, exist_ok=True)
lines, bad = [], 0
def check(name, ok, detail=""):
    global bad
    bad += 0 if ok else 1
    lines.append(f"{'PASS' if ok else 'FAIL'}  {name}{'  ' + detail if detail else ''}")
def kv(path):
    d = {}
    if os.path.exists(path):
        for l in open(path, errors="replace"):
            if "=" in l: k, v = l.rstrip("\n").split("=", 1); d[k] = v
    return d
base_spike = open(f"{base}/spike.txt", errors="replace").read()
VIDEO = {"mpeg2": 236, "ass_font": 240, "styled": 240, "mpeg2_with_media3": 236}
STILL = ["still_with", "still_without"]
EXACT = {"mpeg2_exact": ("mpeg2", 236), "ass_font_exact": ("ass_font", 240), "styled_exact": ("styled", 240)}
summary = []
for r in range(1, runs + 1):
    d = f"{work}/run{r}"; s = open(f"{d}/spike.txt", errors="replace").read() if os.path.exists(f"{d}/spike.txt") else ""
    summary.append(f"run {r}")
    dev = open(f"{d}/device.txt", errors="replace").read() if os.path.exists(f"{d}/device.txt") else ""
    check(f"run {r} getconf PAGE_SIZE is 16384", "getconf PAGE_SIZE: 16384" in dev)
    check(f"run {r} the app's own sysconf says 16384", "pagesize=16384" in s)
    check(f"run {r} no alignment complaint in the system log", "program alignment" not in dev and "cannot be smaller" not in dev)
    check(f"run {r} app is not in page size compatibility mode", "pageSizeCompat=0" in dev)
    check(f"run {r} no load failure or crash in the app's log", not re.search(r"dlopen failed|cannot locate symbol|UnsatisfiedLink|FATAL EXCEPTION|fdsan|signal \d+", dev.split("this app's process only")[-1]))
    check(f"run {r} app finished", "SPIKE-DONE" in s and "SPIKE-FAILED" not in s)
    check(f"run {r} Media3 loaded its FFmpeg wrapper", "MEDIA3 isAvailable=true" in s)
    check(f"run {r} all six FFmpeg libraries report LGPL", len(re.findall(r"LICENCE \S+ \d+: LGPL version 2.1 or later", s)) == 6)
    for c, pk in VIDEO.items():
        p = kv(f"{d}/out/{c}.txt"); b = kv(os.path.join(base, f"play-{c}.txt"))
        summary.append(f"  {c}: FRAMES_RENDERED={p.get('FRAMES_RENDERED')} packets={pk} VO_DROPS={p.get('VO_DROPS')} DECODER_DROPS={p.get('DECODER_DROPS')} DISTINCT_HASHES={p.get('DISTINCT_HASHES')} HASH_OF_DISTINCT={p.get('HASH_OF_DISTINCT')} RENDER_ERRORS={p.get('RENDER_ERRORS')} LOG_WARN={p.get('LOG_WARN')} LOG_ERROR={p.get('LOG_ERROR')}")
        check(f"run {r} {c} played to the end with no errors", f"PROBE {c} rc=0" in s and p.get("ENDED") == "1" and p.get("END_ERROR_CODE") == "0" and p.get("RENDER_ERRORS") == "0" and p.get("LOG_ERROR") == "0", f"frames={p.get('FRAMES_RENDERED')}")
        ctl = kv(f"{control}/play-{c}.txt").get("FRAME_HASHES", "").split(",")
        got = set(p.get("FRAME_HASHES", "").split(","))
        missing = [i for i, h in enumerate(ctl) if h not in got]
        extra = len(got - set(ctl))
        check(f"run {r} {c} same distinct frames as the 4 KB run", p.get("DISTINCT_HASHES") == b.get("DISTINCT_HASHES") and p.get("HASH_OF_DISTINCT") == b.get("HASH_OF_DISTINCT"), f"{p.get('HASH_OF_DISTINCT')} vs {b.get('HASH_OF_DISTINCT')}; of {len(ctl)} control frames, positions missing here: {missing}; frames not in control: {extra}")
    # No clock, nothing dropped: this judges decoding alone, against the 4 KB control running the same mode.
    for c, (clip, pk) in EXACT.items():
        p = kv(f"{d}/out/{c}.txt"); b = kv(f"{control}/play-{c}.txt")
        summary.append(f"  {c}: FRAMES_RENDERED={p.get('FRAMES_RENDERED')} packets={pk} VO_DROPS={p.get('VO_DROPS')} DECODER_DROPS={p.get('DECODER_DROPS')} DISTINCT_HASHES={p.get('DISTINCT_HASHES')} HASH_OF_DISTINCT={p.get('HASH_OF_DISTINCT')} LOG_WARN={p.get('LOG_WARN')} LOG_ERROR={p.get('LOG_ERROR')}")
        check(f"run {r} {c} played to the end, none dropped, no errors", f"PROBE {c} rc=0" in s and p.get("ENDED") == "1" and p.get("LOG_ERROR") == "0" and p.get("VO_DROPS") == "0" and p.get("DECODER_DROPS") == "0", f"frames={p.get('FRAMES_RENDERED')}")
        check(f"run {r} {c} identical to the 4 KB control, frame for frame", bool(p.get("FRAME_HASHES")) and p.get("FRAME_HASHES") == b.get("FRAME_HASHES"), f"{p.get('FRAMES_RENDERED')} frames vs {b.get('FRAMES_RENDERED')}")
    for c in STILL:
        p = kv(f"{d}/out/{c}.txt"); b = kv(os.path.join(base, f"play-{c}.txt"))
        summary.append(f"  {c}: STILL_HASH={p.get('STILL_HASH')} RENDER_ERRORS={p.get('RENDER_ERRORS')} LOG_ERROR={p.get('LOG_ERROR')}")
        check(f"run {r} {c} same frame hash as the 4 KB run", p.get("STILL_HASH") is not None and p.get("STILL_HASH") == b.get("STILL_HASH"), str(p.get("STILL_HASH")))
    # Sharing: same set of libraries, once each, at the same base, and both engines resolve to the same addresses.
    parts = s.split("MAPPED_WHILE_BOTH_PLAY")
    dl = lambda t: re.findall(r"^DL (\S+) base=(\S+)$", t, re.M)
    a, w = dl(parts[0]), dl(parts[1]) if len(parts) > 1 else []
    names = [os.path.basename(n) for n, _ in a]
    check(f"run {r} nine libraries, each listed once", len(names) == 9 and len(set(names)) == 9, ",".join(sorted(names)))
    check(f"run {r} same libraries at same addresses while both engines play", sorted(a) == sorted(w) and bool(a))
    for t, label in ((parts[0], "after load"), (parts[1] if len(parts) > 1 else "", "while both play")):
        syms = re.findall(r"^SYM (\S+) (\S+) addr=(\S+) file=(\S+)$", t, re.M)
        by = {}
        for lib, sym, addr, f in syms: by.setdefault(sym, set()).add((addr, f))
        check(f"run {r} both engines resolve FFmpeg names to one address, {label}", len(by) == 4 and all(len(v) == 1 for v in by.values()) and "0x0" not in str(by))
        ex = re.findall(r"^MAP \S+ r-xp .*base\.apk$", t, re.M)
        check(f"run {r} nine executable mappings from the APK, {label}", len(ex) == 9, str(len(ex)))
    # Audio through Media3's own renderer.
    for name, frames, dec in (("ac3_alone", 483840, "ac3"), ("ac3_with_mpv", 483840, "ac3"), ("truehd_alone", 96000, "truehd")):
        m = re.search(rf"^MEDIA3 {name} .*$", s, re.M); t = m.group(0) if m else ""
        summary.append("  " + t[:230])
        b = re.search(rf"^MEDIA3 {name} .*?(queuedInputBuffers=.* peak=\S+)", base_spike, re.M).group(1)
        check(f"run {r} Media3 {name} decoded the same PCM as the 4 KB run", "finished=true" in t and "ended=true" in t and "error=null" in t and f"framesDecoded={frames} " in t and f"-{dec} " in t and b in t)
    # The styled frame.
    w, wo = f"{d}/out/with.ppm", f"{d}/out/without.ppm"
    if os.path.exists(w) and os.path.exists(wo):
        got = subprocess.run(["/usr/bin/python3", "-I", f"{here}/ppm-diff.py", w, wo], capture_output=True, text=True).stdout
        check(f"run {r} styled ASS pixel counts equal the 4 KB run", got == open(f"{base}/styled-diff.txt").read(), got.splitlines()[0] if got else "no output")
        if r == 1:
            open(f"{out}/styled-diff.txt", "w").write(got)
            subprocess.run(["/usr/bin/python3", "-I", f"{here}/ppm2png.py", w, f"{out}/styled-with.png"])
    else:
        check(f"run {r} styled ASS frame files exist", False)
    # The Android linker, without the app.
    dlo = open(f"{d}/dlopen.txt", errors="replace").read() if os.path.exists(f"{d}/dlopen.txt") else ""
    check(f"run {r} control: 4 KB library refused", "REFUSED /data/local/tmp/mpv16k/libcontrol4k.so" in dlo)
    check(f"run {r} control: 16 KB library loaded", "LOADED /data/local/tmp/mpv16k/libcontrol16k.so" in dlo)
    loaded = re.findall(r"^LOADED \S+/(lib\S+\.so)$", dlo, re.M)
    check(f"run {r} all nine shipped libraries load with the linker directly", len([x for x in loaded if "control" not in x]) == 9 and "REFUSED" not in dlo.replace("REFUSED /data/local/tmp/mpv16k/libcontrol4k.so", ""))
open(f"{out}/three-runs.txt", "w").write("\n".join(summary) + "\n")
last = f"{work}/run{runs}"
# Saved evidence leaves out local paths and the random install folder, as the earlier results do.
def scrub(t):
    t = re.sub(r"/data/app/[^ \n]*?/(base\.apk|lib/arm64)", r"/data/app/.../\1", t)
    t = t.replace(os.environ.get("ANDROID_HOME", "\0"), "ANDROID_HOME").replace(os.path.dirname(here) + "/", "")
    return t
for f in ("spike.txt", "device.txt", "dlopen.txt"):
    if os.path.exists(f"{last}/{f}"): open(f"{out}/{f}", "w").write(scrub(open(f"{last}/{f}", errors="replace").read()))
for c in list(VIDEO) + STILL + list(EXACT):
    if os.path.exists(f"{last}/out/{c}.txt"): shutil.copy(f"{last}/out/{c}.txt", f"{out}/play-{c}.txt")
lines.append(f"overall: {'PASS' if bad == 0 else f'FAIL, {bad} checks failed'}")
open(f"{out}/checks.txt", "w").write("\n".join(lines) + "\n")
print("\n".join(lines))
sys.exit(1 if bad else 0)
