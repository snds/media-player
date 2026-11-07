#!/bin/sh
# Makes h264-bframes.mp4, the checked-in clip for tests/plain_remux.rs. Everything in it is synthetic: six
# seconds of FFmpeg's own test pattern at 23.976 frames a second, as H.264 High with two B-frames and a
# keyframe every 24 frames. 90 KB.
#
# Tests can't run this. The only H.264 encoder in the Linux CI build is OpenH264, which makes no B-frames,
# and a remux is only worth testing on a clip whose frames are stored out of show order. VideoToolbox, on a
# Mac, makes them. Its show times are a little uneven (some B-frames land a tick late), and that's kept: the
# tests compare the output with this file, whatever it holds.
#
#     make-h264-bframes.sh <our ffmpeg> <output.mp4>
#
# Run it outside any sandbox that blocks VideoToolbox.
set -eu
"$1" -hide_banner -v error -y \
    -filter_complex "testsrc2=s=256x144:r=24000/1001:d=6,format=yuv420p[v]" -map "[v]" \
    -c:v h264_videotoolbox -profile:v high -bf 2 -g 24 -q:v 20 \
    -map_metadata -1 -fflags +bitexact -flags:v +bitexact "$2"
