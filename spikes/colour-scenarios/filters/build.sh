#!/bin/sh
# Builds the small programs that drive the LGPL FFmpeg libraries.
set -e
HERE=$(cd "$(dirname "$0")/.." && pwd)
FF=$HERE/../server-media/build/ffmpeg
mkdir -p "$HERE/build"
for p in lgpl_filter lgpl_decode; do
  clang -O2 -I"$FF/include" "$HERE/filters/$p.c" -o "$HERE/build/$p" -L"$FF/lib" -lavfilter -lavformat -lavcodec -lswresample -lswscale -lavutil -lm -lz -lbz2 -liconv -lpthread -framework CoreFoundation -framework CoreVideo -framework CoreMedia -framework VideoToolbox -framework Security -framework AudioToolbox
done
