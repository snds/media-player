#!/bin/zsh
# Builds a small static LGPL FFmpeg from the official source. No GPL parts, no x264/x265.
set -euo pipefail
cd "$(dirname "$0")/.."
V=${1:-9.0.2}
mkdir -p build/ffmpeg-src build/ffmpeg
[[ -f build/ffmpeg-$V.tar.xz ]] || curl -sSLf -o build/ffmpeg-$V.tar.xz https://ffmpeg.org/releases/ffmpeg-$V.tar.xz
tar -xJf build/ffmpeg-$V.tar.xz -C build/ffmpeg-src --strip-components=1
cd build/ffmpeg-src
./configure --prefix="$PWD/../ffmpeg" --disable-doc --disable-debug --disable-shared --enable-static \
  --disable-autodetect --disable-network --disable-ffplay \
  --disable-encoders --enable-encoder=aac,ac3,eac3,flac,pcm_s16le,pcm_s24le,mov_text,webvtt \
  --disable-hwaccels --disable-indevs --disable-outdevs --disable-devices > ../ffmpeg-configure.log 2>&1
make -j8 > ../ffmpeg-make.log 2>&1
make install > /dev/null 2>&1
