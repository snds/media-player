#!/usr/bin/python3 -I
"""Makes zlib-pgs.mkv, the checked-in clip for tests/zlib_tracks.rs. Everything in it is synthetic.

Tests can't run this, because mkvmerge is a test-only tool (DR-51) that product tests can't depend on.
It's only here to show where the clip came from, and to remake it.

    make-zlib-pgs.py <our ffmpeg> <mkvmerge> <output.mkv>

The subtitles are written by hand here, as PGS (the bitmap format Blu-ray uses), in its public .sup
layout: "PG", two 90 kHz times, then typed segments. The picture is 4 seconds of plain grey H.264.
"""
import pathlib
import struct
import subprocess
import sys
import tempfile

W, H = 320, 180
OBJECT_W, OBJECT_H = 64, 16
PTS_PER_SECOND = 90000
PCS, WDS, PDS, ODS, END = 0x16, 0x17, 0x14, 0x15, 0x80


def segment(kind, seconds, data=b""):
    pts = int(seconds * PTS_PER_SECOND)
    return b"PG" + struct.pack(">IIBH", pts, 0, kind, len(data)) + data


def composition(number, state, objects):
    head = struct.pack(">HHBHBBBB", W, H, 0x10, number, state, 0, 0, len(objects))
    return head + b"".join(struct.pack(">HBBHH", o, 0, 0, 128, 140) for o in objects)


def window():
    return b"\x01" + struct.pack(">BHHHH", 0, 128, 140, OBJECT_W, OBJECT_H)


def palette():
    # Palette entries are id, Y, Cr, Cb, alpha. Entry 1 is opaque white.
    return b"\x00\x00" + bytes([1, 235, 128, 128, 255])


def bitmap():
    # Each line: 8 clear pixels, 48 white, 8 clear, then the end-of-line code.
    line = b"\x00\x08" + b"\x00\xb0\x01" + b"\x00\x08" + b"\x00\x00"
    rle = line * OBJECT_H
    length = (len(rle) + 4).to_bytes(3, "big")
    return struct.pack(">HBB", 0, 0, 0xC0) + length + struct.pack(">HH", OBJECT_W, OBJECT_H) + rle


def sup():
    out = b""
    for n, start in enumerate((0.5, 2.0)):
        out += segment(PCS, start, composition(n * 2, 0x80, [0]))
        out += segment(WDS, start, window())
        out += segment(PDS, start, palette())
        out += segment(ODS, start, bitmap())
        out += segment(END, start)
        stop = start + 1.0
        out += segment(PCS, stop, composition(n * 2 + 1, 0x00, []))
        out += segment(WDS, stop, window())
        out += segment(END, stop)
    return out


def main(ffmpeg, mkvmerge, output):
    with tempfile.TemporaryDirectory() as tmp:
        tmp = pathlib.Path(tmp)
        (tmp / "subs.sup").write_bytes(sup())
        (tmp / "frame.raw").write_bytes(bytes([128]) * (W * H) + bytes([128]) * (W * H // 2))
        subprocess.run(
            [ffmpeg, "-hide_banner", "-nostdin", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "yuv420p",
             "-s", f"{W}x{H}", "-r", "2", "-stream_loop", "7", "-i", tmp / "frame.raw",
             "-c:v", "libopenh264", "-b:v", "50k", "-an", tmp / "video.mkv"],
            check=True,
        )
        subprocess.run(
            [mkvmerge, "--quiet", "--deterministic", "278", "--no-date", "--disable-track-statistics-tags",
             "-o", output, tmp / "video.mkv",
             "--language", "0:eng", "--compression", "0:zlib", tmp / "subs.sup"],
            check=True,
        )


if __name__ == "__main__":
    main(*sys.argv[1:])
