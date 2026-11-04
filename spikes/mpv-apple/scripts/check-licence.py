#!/usr/bin/env python3
"""Looks inside the frameworks of a built .app for GPL parts: known GPL library symbols, GPL text, and whether mpv and
FFmpeg report a GPL build. A clean result here shows those markers are absent. It isn't a licence audit.
Usage: check-licence.py <path to .app>"""
import os, re, subprocess, sys
app = sys.argv[1]
fw = os.path.join(app, "Frameworks")
SYMS = re.compile(r"^_(x264_|x265_|smbc_|rubberband_|fftw|xvid|vapoursynth|zimg_|cdio_|dvdcss_|mp3lame|fdk|aacEnc|aacDec)", re.M)
TEXT = re.compile(r"GNU General Public License|GPL version|Dgpl=true|--enable-gpl|--enable-nonfree|license: GPL|nonfree and unredistributable")
names = sorted(d[:-len(".framework")] for d in os.listdir(fw))
print("frameworks:", " ".join(names))
for n in names:
    b = os.path.join(fw, n + ".framework", n)
    d = subprocess.run(["nm", "-g", "-j", b], capture_output=True, text=True, errors="replace").stdout
    sym = sorted(set(m.group(0) for m in SYMS.finditer(d)))
    s = subprocess.run(["strings", "-n", "6", b], capture_output=True, text=True, errors="replace").stdout
    hits = sorted({l.strip()[:160] for l in s.splitlines() if TEXT.search(l) and len(l) < 400})
    print(f"{n:16} gpl_symbols={sym or 'none'} gpl_text={hits or 'none'}")
