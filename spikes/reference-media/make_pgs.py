#!/usr/bin/env python3
"""Writes a small PGS (Blu-ray bitmap subtitle) .sup file with no third-party media.

FFmpeg has no PGS encoder, so this writes the segments by hand: presentation
composition (PCS), window (WDS), palette (PDS), object (ODS) and end (END).
Each cue is a plain white bar on a transparent background. Usage:
    make_pgs.py out.sup [seconds]
"""
import struct
import sys

W, H = 1280, 720
BAR_W, BAR_H = 400, 40
PTS_HZ = 90000


def seg(pts, kind, body):
    return b"PG" + struct.pack(">IIBH", pts, 0, kind, len(body)) + body


def rle(width, height, colour):
    # One run of `width` pixels of `colour`, then end of line, for each line.
    line = bytes([0, 0x80 | 0x40 | (width >> 8), width & 0xFF, colour, 0, 0])
    return line * height


def show(pts, number):
    pcs = struct.pack(">HHBHBBBB", W, H, 0x10, number, 0x80, 0, 0, 1)
    pcs += struct.pack(">HBBHH", 0, 0, 0, (W - BAR_W) // 2, H - BAR_H - 40)
    wds = struct.pack(">BBHHHH", 1, 0, (W - BAR_W) // 2, H - BAR_H - 40, BAR_W, BAR_H)
    pds = bytes([0, 0]) + bytes([1, 235, 128, 128, 255])
    data = rle(BAR_W, BAR_H, 1)
    size = len(data) + 4
    ods = struct.pack(">HBB", 0, 0, 0xC0) + size.to_bytes(3, "big")
    ods += struct.pack(">HH", BAR_W, BAR_H) + data
    return (seg(pts, 0x16, pcs) + seg(pts, 0x17, wds) + seg(pts, 0x14, pds)
            + seg(pts, 0x15, ods) + seg(pts, 0x80, b""))


def hide(pts, number):
    pcs = struct.pack(">HHBHBBBB", W, H, 0x10, number, 0x00, 0, 0, 0)
    wds = struct.pack(">BBHHHH", 1, 0, (W - BAR_W) // 2, H - BAR_H - 40, BAR_W, BAR_H)
    return seg(pts, 0x16, pcs) + seg(pts, 0x17, wds) + seg(pts, 0x80, b"")


def main():
    out = sys.argv[1]
    secs = float(sys.argv[2]) if len(sys.argv) > 2 else 2.0
    with open(out, "wb") as f:
        f.write(show(int(0.2 * PTS_HZ), 0))
        f.write(hide(int((secs - 0.2) * PTS_HZ), 1))


if __name__ == "__main__":
    main()
