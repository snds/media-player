#!/usr/bin/python3 -I
"""The product code, played: starts server/crates/transcode's example on 127.0.0.1, plays its HLS
through macOS AVPlayerItemVideoOutput with no window, reads colours, seeks, and stops it."""
import json
import os
import subprocess
import sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from lib import BUILD, CLIPS, PATCHES, c, ev, sc, score_sdr  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(BUILD)))
EXAMPLE = os.path.join(ROOT, "server", "target", "debug", "examples", "serve_hls")
FFMPEG = os.path.join(ROOT, "server", "target", "ffmpeg-lgpl", "bin", "ffmpeg")
RESULTS = os.path.join(os.path.dirname(BUILD), "results")
PROBE = os.path.join(BUILD, "TranscodeProbe")
WORK = os.path.join(BUILD, "out", "product")


def looped(name, src, times):
    out = os.path.join(CLIPS, name)
    if not os.path.exists(out):
        subprocess.run([FFMPEG, "-v", "error", "-y", "-stream_loop", str(times), "-i", os.path.join(CLIPS, src), "-map", "0:v:0", "-c", "copy", out], check=True)
    return out


def play(label, source, codec, mode, secs, encoder, probe_mode, url_key="READY"):
    server = subprocess.Popen([EXAMPLE, FFMPEG, source, codec, mode, str(secs), WORK, encoder], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    url, folder, abilities, enc = None, None, None, []
    for line in server.stdout:
        line = line.strip()
        if line.startswith(url_key + " "):
            url = line.split(" ", 1)[1]
        if line.startswith("abilities"):
            abilities = line
        if line.startswith("encoder ") and "NotInBuild" not in line:
            enc.append(line)
        if line.startswith("FOLDER"):
            folder = line.split(" ", 1)[1]
            break
    assert url, "the example didn't start"
    pj = os.path.join(BUILD, "probe-product.json")
    p = subprocess.run([PROBE, pj, f"{probe_mode}:{url}"], capture_output=True, text=True, timeout=120)
    server.stdin.close()
    server.wait(timeout=30)
    r = json.load(open(pj))[0]
    rec = {"label": label, "encoder": encoder, "segment_secs": secs, "status": r.get("status"), "firstFrameMs": r.get("firstFrameMs"), "tags": r.get("tags"), "codec": r.get("codec"),
           "size": r.get("size"), "containsHDRVideo": r.get("containsHDRVideo"), "seekMs": r.get("seekMs"), "seekLandedAt": r.get("seekLandedAt"), "playedSecondsIn8": r.get("playedSecondsIn8"), "stalls": r.get("stalls"), "error": r.get("error"),
           "folder_gone_after_stop": not os.path.exists(folder), "exit": server.returncode}
    if r.get("samples") and "patches" in label:
        s = [tuple(x) for x in r["samples"]]
        if mode == "hdr":
            rows = []
            for (name, group, x), code in zip(PATCHES, s):
                rgbp = c.ycc_to_rgb(c.dequantise(code, 10, "narrow"), "2020")
                rows.append((name, group, tuple(c.nits_from_pq(v) for v in c.clip01(rgbp)), x))
            q = ev.score_rows(rows, sc.HDR_FLOOR, False)
            rec["colour"] = {"mean": q["mean"], "worst": q["worst"]}
        else:
            q = score_sdr(s)
            rec["colour"] = {"mean": q["mean"], "worst": q["worst"], "grey_203_shows_as": q["grey"]["grey 203"]}
    print(rec)
    return rec, abilities, enc


def main():
    patches = looped("patches_long.mkv", "hdr10_1080.mkv", 7)
    moving = looped("bench_long.mkv", "bench_4k.mkv", 5)
    out = []
    a = None
    for label, src, codec, mode, secs, enc, pm in [
        ("patches SDR H.264 VT, 2 s", patches, "h264", "sdr", 2, "h264_videotoolbox", "sdr+seek"),
        ("patches SDR HEVC VT, 2 s", patches, "hevc", "sdr", 2, "hevc_videotoolbox", "sdr+seek"),
        ("patches SDR OpenH264, 2 s", patches, "h264", "sdr", 2, "libopenh264", "sdr+seek"),
        ("patches HDR kept HEVC VT, 2 s", patches, "hevc", "hdr", 2, "hevc_videotoolbox", "hdr+seek"),
        ("moving 4K SDR H.264 VT, 2 s", moving, "h264", "sdr", 2, "h264_videotoolbox", "sdr+seek"),
        ("moving 4K SDR H.264 VT, 4 s", moving, "h264", "sdr", 4, "h264_videotoolbox", "sdr+seek"),
        ("moving 4K SDR OpenH264, 2 s", moving, "h264", "sdr", 2, "libopenh264", "sdr+seek"),
    ]:
        rec, ab, enc_lines = play(label, src, codec, mode, secs, enc, pm)
        out.append(rec)
    rec, ab, enc_lines = play("auto choice, what the server reports", patches, "hevc", "sdr", 2, "auto", "sdr")
    out.append(rec)
    with open(os.path.join(RESULTS, "product-play.json"), "w") as f:
        json.dump({"abilities": ab, "self_test": enc_lines, "runs": out}, f, indent=1)
    print(ab)
    for e in enc_lines:
        print(e)


main()
