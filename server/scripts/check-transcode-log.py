#!/usr/bin/python3 -I
"""Reads the log of `cargo test -p mp-transcode -- --nocapture`, with `cargo test -p mp-api --test media
--test media_logs --test playback_ffmpeg -- --nocapture` added to it, and fails the CI job if it proves
less than it should (SRV-276, SRV-273, SRV-060, SRV-074, SRV-283): check-transcode-log.py <log>

A test that can't run prints a line with SKIPPED: and passes. Each skip allowed on CI is listed here by
its exact words, with the reason. Any other skip fails the job. MP_CI_PLATFORM=macos takes the HDR-kept
skip off the list, because the macOS CI machine encodes 10-bit HEVC with VideoToolbox (SRV-285), so
there that test must run. So does a test binary that
didn't run, an ignored test, or an encoder in MP_REQUIRE_ENCODERS that the main test didn't really use.
"""
import os
import re
import sys

ALLOWED_SKIPS = {
    "hdr_kept_stays_10_bit_pq_with_right_colours: no encoder here passed at 10 bits. HDR kept wasn't tested.":
        "Keeping HDR needs a 10-bit HEVC encoder. Linux CI has no GPU, and OpenH264 is 8-bit H.264 only.",
    "hdr_kept_clip_keeps_metadata: MP_TEST_HDR_CLIP not set. Metadata survival wasn't tested in this run.":
        "Run by hand with a real HEVC clip. No such clip is in the repo, and FFV1 can't carry the metadata.",
}
HDR_KEPT_SKIP = ("hdr_kept_stays_10_bit_pq_with_right_colours: no encoder here passed at 10 bits. "
                 "HDR kept wasn't tested.")
# Platforms where the HDR-kept test has an encoder, so its skip isn't allowed.
MUST_KEEP_HDR = {"macos"}
# tests/media.rs, tests/media_logs.rs and tests/playback_ffmpeg.rs are mp-api's: the same sessions through
# sign-in, and started through its own route.
BINARIES = ["src/lib.rs", "tests/dv_matroska.rs", "tests/dv_rewrite.rs", "tests/dv_session.rs",
            "tests/hdr_to_sdr.rs", "tests/plain_matroska.rs", "tests/plain_remux.rs",
            "tests/zlib_tracks.rs", "tests/media.rs", "tests/media_logs.rs", "tests/playback_ffmpeg.rs"]
RESULT = re.compile(r"test result: (\w+)\. (\d+) passed; (\d+) failed; (\d+) ignored")
RAN = re.compile(r"RAN hdr10_becomes_correct_sdr on: \[(.*)\]")
COLOUR = re.compile(r"\x1b\[[0-9;]*m")


def check(text, required, platform=""):
    allowed = dict(ALLOWED_SKIPS)
    if platform in MUST_KEEP_HDR:
        del allowed[HDR_KEPT_SKIP]
    problems, skips, ran = [], {}, None
    passed = failed = ignored = 0
    for line in COLOUR.sub("", text).splitlines():
        # Running one at a time, a test's first line shares the line with "test name ... ".
        if "SKIPPED:" in line:
            words = line.split("SKIPPED:", 1)[1].strip()
            skips[words] = skips.get(words, 0) + 1
        m = RESULT.search(line)
        if m:
            passed, failed, ignored = passed + int(m[2]), failed + int(m[3]), ignored + int(m[4])
        m = RAN.search(line)
        if m:
            ran = re.findall(r'"([^"]+)"', m[1])

    print(f"Tests: {passed} passed, {failed} failed, {ignored} ignored")
    print(f"SKIPPED lines: {sum(skips.values())}, allowed: {len(allowed)}")
    for words, count in sorted(skips.items()):
        reason = allowed.get(words)
        print(f"  {count} x {words}")
        print(f"      {reason or 'NOT ON THE LIST'}")
        if reason is None:
            problems.append(f"a skip that isn't on the list: {words}")
        elif count > 1:
            problems.append(f"{count} skips where the list allows 1: {words}")
    for words in allowed:
        if words not in skips:
            print(f"  Note: this listed skip didn't happen, so the list can shrink: {words}")

    for binary in BINARIES:
        # Windows writes the path with `\`.
        name = re.escape(binary).replace("/", r"[/\\]")
        if not re.search(rf"Running (unittests )?{name}\b", COLOUR.sub("", text)):
            problems.append(f"{binary} didn't run")
    if passed == 0:
        problems.append("no test passed")
    if failed:
        problems.append(f"{failed} failed")
    if ignored:
        problems.append(f"{ignored} ignored, and none is allowed")
    print(f"The main test ran on: {ran}")
    for name in required:
        if name not in (ran or []):
            problems.append(f"MP_REQUIRE_ENCODERS names {name}, and hdr10_becomes_correct_sdr didn't run on it")
    return problems


def main(argv):
    if len(argv) != 1:
        print("usage: check-transcode-log.py <log>", file=sys.stderr)
        return 2
    with open(argv[0], encoding="utf-8", errors="replace") as f:
        text = f.read()
    required = [n.strip() for n in os.environ.get("MP_REQUIRE_ENCODERS", "").split(",") if n.strip()]
    problems = check(text, required, os.environ.get("MP_CI_PLATFORM", "").strip().lower())
    for p in problems:
        print(f"FAILED: {p}")
    if not problems:
        print("check-transcode-log: passed.")
    return 1 if problems else 0


sys.exit(main(sys.argv[1:]))
