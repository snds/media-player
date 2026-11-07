#!/bin/zsh
# Makes truehd-tone.thd: nine seconds of raw TrueHD, one quiet synthetic sine wave in stereo. Tests and
# the server's self-test only read this file, so they don't need an encoder.
#
#   make-truehd-tone.sh <an ffmpeg with the truehd encoder> <output.thd>
#
# Our LGPL build has no TrueHD encoder, because the server never makes TrueHD: it only copies it. The
# committed file came from a Homebrew FFmpeg, run as a tool, on input FFmpeg generates itself. Nothing
# from any film is in it. docs/legal-check-list.md has the assumption this rests on.
set -euo pipefail
"$1" -y -hide_banner -v error \
  -f lavfi -i "sine=frequency=440:sample_rate=48000:duration=9.1,volume=0.002,aformat=channel_layouts=stereo:sample_fmts=s16" \
  -c:a truehd -strict -2 -bitexact -f truehd "$2"
