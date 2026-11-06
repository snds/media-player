#!/usr/bin/python3 -I
"""SRV-003 and SRV-070 on one real, privately owned file (DR-53). Read only. Prints measurements, never the file's name.
Part 1: profile 8.1 with TrueHD in Matroska, and HLS played by macOS's own player, no window. Uses mkvmerge, a test tool.
Part 2: the product's conversion (server/crates/transcode example) on the whole file and on a cut.
usage: srv-003-real-play.py <file> <empty work folder>"""
import http.server
import os
import re
import subprocess
import sys
import threading
import time
import urllib.request
from functools import partial

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ROOT = os.path.dirname(os.path.dirname(HERE))
LGPL = os.path.join(HERE, "build", "ffmpeg", "bin")
FF = os.path.join(LGPL, "ffmpeg")
PROBE = os.path.join(LGPL, "ffprobe")
DOVI = os.path.join(HERE, "build", "tools", "dovi_tool-src", "target", "release", "dovi_tool")
MKV = os.path.join(HERE, "build", "tools", "mkvtoolnix", "MacOS", "mkvmerge")
EXAMPLE = os.path.join(ROOT, "server", "target", "debug", "examples", "serve_hls")
PRODUCT_FF = os.path.join(ROOT, "server", "target", "ffmpeg-lgpl", "bin", "ffmpeg")
SWIFT_SRC = os.path.join(HERE, "apple", "HlsProbe.swift")
F, W = sys.argv[1], sys.argv[2]
os.makedirs(W, exist_ok=True)


def run(*a, **k):
    return subprocess.run(list(a), capture_output=True, text=True, **k)


def clean(text):
    return text.replace(F, "<file>")


def part1(at):
    print(f"== Dolby Vision 8.1 with TrueHD, 60 s at {at} s")
    p7, e81, aud, mk = [os.path.join(W, n) for n in ("p7.hevc", "81.hevc", "a.mka", "m.mkv")]
    with open(p7, "wb") as out:
        subprocess.run([FF, "-nostdin", "-v", "fatal", "-ss", str(at), "-t", "60", "-i", F, "-map", "0:v:0", "-c", "copy", "-bsf:v", "hevc_mp4toannexb", "-f", "hevc", "-"], stdout=out)
    run(DOVI, "-m", "2", "convert", "--discard", p7, "-o", e81)
    run(FF, "-nostdin", "-y", "-v", "fatal", "-ss", str(at), "-t", "60", "-i", F, "-map", "0:a:0", "-c", "copy", "-f", "matroska", aud)
    r = run(MKV, "-q", "-o", mk, "--default-duration", "0:24000/1001p", e81, aud)
    print("mkvmerge exit", r.returncode)
    r = run(PROBE, "-v", "error", "-count_packets", "-show_entries", "stream=codec_name,profile,channels,nb_read_packets:stream_side_data=dv_profile,dv_level,el_present_flag,rpu_present_flag,dv_bl_signal_compatibility_id", "-show_entries", "format=duration", "-of", "default=nw=1", mk)
    print(" ".join(clean(r.stdout).split()))
    hls = os.path.join(W, "hls")
    os.makedirs(hls, exist_ok=True)
    r = run(FF, "-nostdin", "-y", "-v", "error", "-i", mk, "-map", "0:v:0", "-c:v", "copy", "-tag:v", "hvc1", "-strict", "unofficial", "-f", "hls", "-hls_segment_type", "fmp4", "-hls_time", "6", "-hls_playlist_type", "vod", "-hls_fmp4_init_filename", "init.mp4", "-hls_segment_filename", os.path.join(hls, "seg%05d.m4s"), os.path.join(hls, "index.m3u8"))
    init = open(os.path.join(hls, "init.mp4"), "rb").read()
    segs = [n for n in os.listdir(hls) if n.endswith(".m4s")]
    print("hls exit", r.returncode, "segments", len(segs), "boxes", [b for b in ("dvcC", "dvvC", "hvcC", "hvc1") if b.encode() in init])
    with open(os.path.join(hls, "master.m3u8"), "w") as o:
        o.write('#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-INDEPENDENT-SEGMENTS\n#EXT-X-STREAM-INF:BANDWIDTH=90000000,CODECS="hvc1.2.4.L153.B0",SUPPLEMENTAL-CODECS="dvh1.08.06/db1p",RESOLUTION=3840x2160,FRAME-RATE=23.976,VIDEO-RANGE=PQ\nindex.m3u8\n')
    class Quiet(http.server.SimpleHTTPRequestHandler):
        def log_message(self, *a):
            pass
    handler = partial(Quiet, directory=hls)
    srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    probe = os.path.join(W, "HlsProbe")
    if not os.path.exists(probe):
        env = dict(os.environ, DEVELOPER_DIR="/Applications/Xcode_26.1.1.app/Contents/Developer")
        sdk = run("xcrun", "--sdk", "macosx", "--show-sdk-path", env=env).stdout.strip()
        r = run("xcrun", "swiftc", "-O", "-swift-version", "5", "-parse-as-library", "-sdk", sdk, "-target", "arm64-apple-macos26.0", SWIFT_SRC, "-o", probe, env=env)
        print("probe build exit", r.returncode, r.stderr[-300:] if r.returncode else "")
    try:
        r = run(probe, f"http://127.0.0.1:{srv.server_address[1]}/master.m3u8", timeout=120)
        print(r.stdout[:1600])
    except subprocess.TimeoutExpired:
        print("macOS player: stopped by the 120 s limit")
    srv.shutdown()
    for n in segs:
        os.unlink(os.path.join(hls, n))
    for n in (p7, e81, aud):
        os.unlink(n)


def part2(label, source, codec, mode, segments):
    print(f"== product conversion: {label}, {codec} {mode}")
    work = os.path.join(W, "product")
    s = subprocess.Popen([EXAMPLE, PRODUCT_FF, source, codec, mode, "6", work, "auto"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    url = None
    for line in s.stdout:
        line = line.strip()
        if line.startswith("READY "):
            url = line.split(" ", 1)[1]
        if line.startswith(("encoder ", "abilities")) and "NotInBuild" not in line:
            print(clean(line)[:220])
        if line.startswith("FOLDER"):
            break
    if not url:
        print("did not start:", clean(s.stderr.read())[-800:])
        s.wait()
        return
    # The playlist lists every segment before any exists, so only downloading a segment measures the work.
    media = url
    text = urllib.request.urlopen(media, timeout=20).read().decode()
    m = re.search(r"^(?!#)(\S+\.m3u8\S*)$", text, re.M)
    if m:
        media = urllib.parse.urljoin(media, m.group(1))
        text = urllib.request.urlopen(media, timeout=20).read().decode()
    rows = re.findall(r"#EXTINF:([\d.]+),?\s*\n(\S+)", text)
    init = re.search(r'#EXT-X-MAP:URI="([^"]+)"', text)
    print(f"playlist: {len(rows)} segments, {sum(float(d) for d, _ in rows):.0f} s, init {bool(init)}")
    head = urllib.request.urlopen(urllib.parse.urljoin(media, init.group(1)), timeout=60).read() if init else b""
    picks = list(range(min(segments, len(rows))))
    t0 = time.time()
    made, size, first, joined = 0.0, 0, None, head
    for i in picks:
        t = time.time()
        data = urllib.request.urlopen(urllib.parse.urljoin(media, rows[i][1]), timeout=120).read()
        if first is None:
            first = time.time() - t
        made += float(rows[i][0])
        size += len(data)
        joined += data
    t = time.time() - t0
    print(f"{len(picks)} segments in order: first took {first:.2f} s; {made:.0f} s of video in {t:.1f} s, {made / t:.1f} x real time, {size * 8 / 1e6 / made:.1f} Mbit/s")
    out = os.path.join(W, "out.mp4")
    open(out, "wb").write(joined)
    r = run(PROBE, "-v", "error", "-count_frames", "-show_entries", "stream=codec_name,profile,width,height,pix_fmt,color_transfer,color_primaries,channels,nb_read_frames", "-of", "default=nw=1", out)
    print(" ".join(r.stdout.split()), clean(r.stderr)[:200])
    os.unlink(out)
    if len(rows) > 400:
        i = len(rows) // 2
        t = time.time()
        data = urllib.request.urlopen(urllib.parse.urljoin(media, rows[i][1]), timeout=120).read()
        print(f"jump to segment {i} of {len(rows)}: {time.time() - t:.2f} s, {len(data) / 1e6:.1f} MB")
    s.stdin.close()
    s.wait(timeout=30)
    print("exit", s.returncode)
    err = clean(s.stderr.read())
    if err.strip():
        print("stderr tail:", err[-500:])


import urllib.parse  # noqa: E402
if "--part2" not in sys.argv:
    for at in (600, 4000, 9000):
        part1(at)
part2("whole file, from the start", F, "h264", "sdr", 8)
cut = os.path.join(W, "cut.mkv")
print("cut exit", run(FF, "-nostdin", "-y", "-v", "fatal", "-ss", "4000", "-t", "90", "-i", F, "-map", "0:v:0", "-map", "0:a:0", "-c", "copy", "-f", "matroska", cut).returncode)
part2("90 s from the middle", cut, "h264", "sdr", 99)
part2("90 s from the middle", cut, "hevc", "sdr", 99)
part2("90 s from the middle", cut, "hevc", "hdr", 99)
os.unlink(cut)
