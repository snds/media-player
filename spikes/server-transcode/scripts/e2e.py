#!/usr/bin/python3 -I
"""Part 1.2: HDR clips to tone-mapped SDR or lower-bitrate HDR, packaged to fMP4 HLS, read back by the
LGPL decoder and by macOS AVPlayerItemVideoOutput, scored with the colour test's patches.

Tolerance, set from the colour test's own check of this curve before these runs (run_filters.py):
mean Delta E ITP <= 2 and worst patch <= 8 for SDR. For HDR kept: mean <= 2, worst <= 8 against the
source itself. A row marked control must FAIL that tolerance, or the test can't catch anything."""
import http.server
import json
import os
import shutil
import socketserver
import subprocess
import sys
import threading
import time
from functools import partial
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from lib import BUILD, CLIPS, FF, OUT, PATCHES, STRIP, TAGS709, c, decode_frame, ev, make_cube, probe_tags, sample_patches, sc, score_sdr, sdr_chain  # noqa: E402

RESULTS = os.path.join(os.path.dirname(BUILD), "results")
SWIFT_PROBE = os.path.join(BUILD, "TranscodeProbe")
TOL_MEAN, TOL_WORST = 2.0, 8.0
CUBE = make_cube(os.path.join(BUILD, "luts", "ref4000.cube"), 4000.0)
W, H = 1920, 1080
HEVC_TAG = ["-tag:v", "hvc1"]
VT8 = ["-b:v", "8M", "-bf", "0"]
TAGS_PQ = ["-color_primaries", "bt2020", "-color_trc", "smpte2084", "-colorspace", "bt2020nc", "-color_range", "tv"]
HDR_CHAIN = (f"scale={W}:{H}:flags=bicubic+accurate_rnd+full_chroma_int:in_color_matrix=bt2020nc:out_color_matrix=bt2020nc:in_range=tv:out_range=tv,"
             "format=p010le,sidedata=mode=delete:type=DOVI_METADATA,sidedata=mode=delete:type=DOVI_RPU_BUFFER")

SDR = sdr_chain(CUBE, W, H, "nv12")
SDRP = sdr_chain(CUBE, W, H, "yuv420p")
RELABEL = f"scale={W}:{H},format=yuv420p,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv"
DEFAULT_SCALE = f"{STRIP},scale={W}:{H}:out_transfer=bt709:out_primaries=bt709:out_color_matrix=bt709,format=yuv420p"

ROWS = [
    # id, source, kind, filter, encoder, encoder args, what it shows
    ("sdr-h264-vt", "hdr10_4k", "sdr", SDR, "h264_videotoolbox", VT8, "HDR10 4K to SDR 1080p, H.264, VideoToolbox"),
    ("sdr-hevc-vt", "hdr10_4k", "sdr", SDR, "hevc_videotoolbox", VT8 + HEVC_TAG, "HDR10 4K to SDR 1080p, HEVC, VideoToolbox"),
    ("sdr-h264-oh264", "hdr10_4k", "sdr", SDRP, "libopenh264", ["-b:v", "8M"], "HDR10 4K to SDR 1080p, H.264, OpenH264 (software)"),
    ("sdr-hevc-kvz", "hdr10_1080", "sdr", SDRP, "libkvazaar", ["-b:v", "8M", "-kvazaar-params", "preset=ultrafast"] + HEVC_TAG, "HDR10 1080p to SDR, HEVC, Kvazaar (software)"),
    ("hdr10plus", "hdr10plus", "sdr", SDR, "h264_videotoolbox", VT8, "HDR10+ to SDR"),
    ("dv81", "p81", "sdr", SDR, "h264_videotoolbox", VT8, "Dolby Vision 8.1 base layer to SDR"),
    ("dv7-mel", "p7_mel", "sdr", SDR, "h264_videotoolbox", VT8, "Dolby Vision 7 MEL base layer to SDR"),
    ("dv7-fel", "p7_fel", "sdr", SDR, "h264_videotoolbox", VT8, "Dolby Vision 7 FEL base layer to SDR. FEL itself is dropped"),
    ("ctl-relabel", "hdr10_1080", "control", RELABEL, "h264_videotoolbox", VT8, "CONTROL, known wrong: PQ relabelled BT.709, no conversion"),
    ("ctl-scale", "hdr10_1080", "control", DEFAULT_SCALE, "h264_videotoolbox", VT8, "CONTROL, known wrong: scale filter default, clips above about 203 nits"),
    ("ctl-p5", "p5", "control", SDR, "h264_videotoolbox", VT8, "CONTROL, known wrong: profile 5 with no reshaping"),
    ("hdr-hevc-vt", "hdr10_4k", "hdr", HDR_CHAIN, "hevc_videotoolbox", ["-b:v", "8M", "-bf", "0", "-profile:v", "main10"] + HEVC_TAG, "HDR kept: 4K to 1080p, 10-bit HEVC, PQ"),
    ("ctl-hdr", "hdr10_1080", "hdr-control", SDR + ",format=p010le", "hevc_videotoolbox", ["-b:v", "8M", "-bf", "0", "-profile:v", "main10"] + HEVC_TAG, "CONTROL, known wrong: an SDR picture labelled PQ, scored as HDR kept"),
    ("hdr-dv81", "p81", "hdr", HDR_CHAIN, "hevc_videotoolbox", ["-b:v", "8M", "-bf", "0", "-profile:v", "main10"] + HEVC_TAG, "HDR kept from DV 8.1 base layer: Dolby Vision must not survive"),
]


def package(row):
    rid, src, kind, vf, enc, args, _ = row
    d = os.path.join(OUT, "hls", rid)
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d)
    tags = TAGS_PQ if kind.startswith("hdr") else TAGS709
    t = time.time()
    p = subprocess.run([FF, "-v", "error", "-y", "-i", os.path.join(CLIPS, src + ".mkv"), "-map", "0:v:0", "-an", "-vf", vf,
                        "-c:v", enc, *args, *tags, "-force_key_frames", "expr:gte(t,n_forced*4)",
                        "-f", "hls", "-hls_time", "4", "-hls_playlist_type", "vod", "-hls_segment_type", "fmp4",
                        "-hls_fmp4_init_filename", "init.mp4", "-hls_segment_filename", os.path.join(d, "seg%05d.m4s"),
                        "-hls_flags", "independent_segments", os.path.join(d, "index.m3u8")], capture_output=True, text=True)
    return p, round(time.time() - t, 2), d


def score_hdr(codes):
    rows = []
    for (name, group, x), code in zip(PATCHES, codes):
        rgbp = c.ycc_to_rgb(c.dequantise(code, 10, "narrow"), "2020")
        rows.append((name, group, tuple(c.nits_from_pq(v) for v in c.clip01(rgbp)), x))
    r = ev.score_rows(rows, sc.HDR_FLOOR, False)
    return {"mean": r["mean"], "worst": r["worst"], "worst_patch": r.get("worst_patch"), "verdict": r["verdict"]}


class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *a):
        pass


def main():
    out = []
    for row in ROWS:
        rid, src, kind, vf, enc, args, what = row
        p, secs, d = package(row)
        rec = {"id": rid, "what": what, "source": src, "kind": kind, "encoder": enc, "seconds": secs, "ok": p.returncode == 0}
        if p.returncode:
            rec["error"] = p.stderr.strip()[-300:]
            out.append(rec)
            print(rid, "ENCODE FAILED", rec["error"])
            continue
        segs = sorted(x for x in os.listdir(d) if x.endswith(".m4s"))
        rec["segments"] = len(segs)
        joined = os.path.join(d, "joined.mp4")
        with open(joined, "wb") as o:
            for f in ["init.mp4"] + segs:
                o.write(open(os.path.join(d, f), "rb").read())
        rec["tags"] = probe_tags(joined)
        pix = "yuv420p10le" if kind.startswith("hdr") else "yuv420p"
        raw, bits = decode_frame(joined, 1, W, H, pix)
        codes = sample_patches(raw, W, H, bits)
        rec["ffmpeg_read"] = score_hdr(codes) if kind.startswith("hdr") else score_sdr(codes)
        os.remove(joined)
        out.append(rec)
    # Serve everything on loopback, then let macOS read it.
    handler = partial(Quiet, directory=os.path.join(OUT, "hls"))
    socketserver.ThreadingTCPServer.allow_reuse_address = True
    srv = socketserver.ThreadingTCPServer(("127.0.0.1", 0), handler)
    port = srv.server_address[1]
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    args = [f"{'hdr' if r['kind'].startswith('hdr') else 'sdr'}:http://127.0.0.1:{port}/{r['id']}/index.m3u8" for r in out if r["ok"]]
    pj = os.path.join(BUILD, "probe.json")
    p = subprocess.run([SWIFT_PROBE, pj, *args], capture_output=True, text=True, timeout=400)
    srv.shutdown()
    srv.server_close()
    print(p.stdout[-200:], p.stderr[-300:])
    for pr in json.load(open(pj)):
        rid = pr["url"].split("/")[-2]
        rec = next(r for r in out if r["id"] == rid)
        rec["avplayer"] = {k: pr.get(k) for k in ("status", "firstFrameMs", "tags", "pixelFormat", "size", "codec", "containsHDRVideo", "error")}
        if pr.get("samples"):
            bits = 10 if rec["kind"].startswith("hdr") else 8
            s = [tuple(x) for x in pr["samples"]]
            rec["avplayer"]["score"] = score_hdr(s) if bits == 10 else score_sdr(s)
    # Verdicts
    for r in out:
        for reader in ("ffmpeg_read", "avplayer"):
            sc_ = r.get(reader, {}) if reader == "ffmpeg_read" else r.get(reader, {}).get("score", {})
            if not sc_:
                continue
            within = sc_["mean"] <= TOL_MEAN and sc_["worst"] <= TOL_WORST
            sc_["within_tolerance"] = within
        ok = r.get("ffmpeg_read", {}).get("within_tolerance")
        ok2 = r.get("avplayer", {}).get("score", {}).get("within_tolerance")
        expect = "control" not in r["kind"]
        r["as_expected"] = (ok == expect) and (ok2 == expect)
    with open(os.path.join(RESULTS, "e2e.json"), "w") as f:
        json.dump(out, f, indent=1)
    for r in out:
        a = r.get("avplayer", {})
        print(f"{r['id']:16} {r['seconds']:6}s ffmpeg {r.get('ffmpeg_read', {}).get('mean')}/{r.get('ffmpeg_read', {}).get('worst')} avplayer {a.get('score', {}).get('mean')}/{a.get('score', {}).get('worst')} "
              f"{a.get('status')} {a.get('size')} {a.get('codec')} {a.get('tags')} hdrflag={a.get('containsHDRVideo')} stream={r.get('tags', {}).get('primaries')},{r.get('tags', {}).get('transfer')},{r.get('tags', {}).get('matrix')},{r.get('tags', {}).get('range')},{r.get('tags', {}).get('pix_fmt')},{r.get('tags', {}).get('tag')} side={r.get('tags', {}).get('stream_side_data')}/{r.get('tags', {}).get('frame_side_data')} expected={r.get('as_expected')}")
    return 0 if all(r.get("as_expected") for r in out) else 1


sys.exit(main())
