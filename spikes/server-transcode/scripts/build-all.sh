#!/bin/zsh
# Spike build: LGPL FFmpeg with VideoToolbox, plus BSD-licensed software encoders, all from source.
# Never --enable-gpl, never --enable-nonfree. Logs go to build/logs.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD/build; P=$ROOT/prefix; L=$ROOT/logs; S=$ROOT/src; J=8
mkdir -p $P $L $S
unpack() { rm -rf $S/$1; mkdir -p $S/$1; tar -xf build/dl/$1/* -C $S/$1 --strip-components=1; }
step=${1:-all}
if [[ $step == all || $step == openh264 ]]; then
  unpack openh264; ( cd $S/openh264
    make -j$J OS=darwin ARCH=arm64 PREFIX=$P BUILDTYPE=Release install-static ) > $L/openh264.log 2>&1
  # Its .pc names libstdc++, which macOS doesn't have.
  sed -i '' 's/-lstdc++/-lc++/' $P/lib/pkgconfig/openh264.pc; echo openh264 ok
fi
if [[ $step == all || $step == kvazaar ]]; then
  unpack kvazaar; ( cd $S/kvazaar
    ./configure --prefix=$P --disable-shared --enable-static && make -j$J && make install ) > $L/kvazaar.log 2>&1; echo kvazaar ok
fi
if [[ $step == all || $step == libvpx ]]; then
  unpack libvpx; ( cd $S/libvpx
    ./configure --prefix=$P --disable-shared --enable-static --disable-examples --disable-tools --disable-docs --disable-unit-tests --enable-vp9-highbitdepth --enable-pic && make -j$J && make install ) > $L/libvpx.log 2>&1; echo libvpx ok
fi
if [[ $step == all || $step == svtav1 ]]; then
  unpack svtav1; ( cd $S/svtav1
    cmake -S . -B out -G Ninja -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF -DBUILD_APPS=OFF -DBUILD_TESTING=OFF -DCMAKE_INSTALL_PREFIX=$P -DCMAKE_INSTALL_LIBDIR=lib && ninja -C out install ) > $L/svtav1.log 2>&1; echo svtav1 ok
fi
if [[ $step == all || $step == ffmpeg ]]; then
  unpack ffmpeg; ( cd $S/ffmpeg
    PKG_CONFIG_LIBDIR=$P/lib/pkgconfig ./configure --prefix=$ROOT/ffmpeg --pkg-config=$PWD/../../../scripts/pkg-config-shim.py --pkg-config-flags=--static \
      --extra-cflags=-I$P/include --extra-ldflags=-L$P/lib \
      --disable-doc --disable-debug --disable-shared --enable-static --disable-autodetect --disable-network --disable-ffplay \
      --disable-indevs --disable-outdevs --disable-devices \
      --enable-videotoolbox --enable-audiotoolbox --enable-libopenh264 --enable-libkvazaar --enable-libvpx --enable-libsvtav1 \
      --disable-encoders --enable-encoder=aac,ac3,eac3,flac,pcm_s16le,pcm_s24le,mov_text,webvtt,ffv1,rawvideo,wrapped_avframe,h264_videotoolbox,hevc_videotoolbox,libopenh264,libkvazaar,libvpx_vp8,libvpx_vp9,libsvtav1
    make -j$J && make install ) > $L/ffmpeg.log 2>&1; echo ffmpeg ok
fi
