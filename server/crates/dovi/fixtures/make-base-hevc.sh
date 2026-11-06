#!/bin/zsh
# Makes base-hevc.mkv: a small 10-bit HEVC clip with reordered B-frames and a keyframe every 1.5 s.
# Everything in it is synthetic: FFmpeg's test pattern, through Apple's hardware encoder, on the LGPL build.
# Tests and the server's self-test only read this file, so they don't need an encoder.
#
#   make-base-hevc.sh <our ffmpeg> <output.mkv>
#
# VideoToolbox doesn't work inside a sandbox. Without `-bf 3` it writes no B-frames at all, and
# timestamps out of decode order are the very thing this clip is for.
set -euo pipefail
"$1" -y -hide_banner -v error \
  -filter_complex "testsrc2=s=128x72:r=24000/1001:d=9,format=p010le[v]" -map "[v]" \
  -c:v hevc_videotoolbox -profile:v main10 -bf 3 -b:v 40k -tag:v hvc1 \
  -force_key_frames "expr:gte(t,n_forced*1.5)" \
  -color_primaries bt2020 -color_trc smpte2084 -colorspace bt2020nc -color_range tv \
  -bitexact -map_metadata -1 -f matroska "$2"
