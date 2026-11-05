#!/bin/zsh
# Downloads pinned sources, each into its own new empty folder, and records their checksums.
# LGPL or BSD-style only. No x264, no x265.
set -euo pipefail
cd "$(dirname "$0")/.."
get() { # name url
  local d=build/dl/$1 f=${2:t}
  mkdir -p "$d"
  [[ -f $d/$f ]] || curl -sSLf -o "$d/$f" "$2"
  shasum -a 256 "$d/$f"
}
{
  get ffmpeg https://ffmpeg.org/releases/ffmpeg-9.0.2.tar.xz
  get openh264 https://github.com/cisco/openh264/archive/refs/tags/v2.6.0.tar.gz
  get kvazaar https://github.com/ultravideo/kvazaar/releases/download/v2.3.2/kvazaar-2.3.2.tar.xz
  get libvpx https://github.com/webmproject/libvpx/archive/refs/tags/v1.16.0.tar.gz
  get svtav1 https://gitlab.com/AOMediaCodec/SVT-AV1/-/archive/v4.1.0/SVT-AV1-v4.1.0.tar.gz
} | tee results/sources.sha256
