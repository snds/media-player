#!/bin/zsh
# Downloads pinned official source tarballs, each into its own new empty folder, and records/verifies SHA-256.
set -euo pipefail
cd "$(dirname "$0")/.."
LOCK=results/sources.sha256
touch $LOCK
get() { # name url
  local d=downloads/$1 f=${2:t}
  mkdir -p $d
  [[ -s $d/$f ]] || curl -sSLf -o $d/$f "$2"
  local h=$(shasum -a 256 $d/$f | cut -d' ' -f1)
  local want=$(awk -v n="$1/$f" '$2==n{print $1}' $LOCK)
  if [[ -z $want ]]; then echo "$h  $1/$f" >> $LOCK; elif [[ $want != $h ]]; then echo "CHECKSUM MISMATCH $1/$f"; exit 1; fi
  mkdir -p src/$1
  [[ -n "$(ls -A src/$1)" ]] || tar -xf $d/$f -C src/$1 --strip-components=1 --exclude .gitmodules --exclude .gitattributes --exclude .idea --exclude .github --exclude .vscode
}
get ffmpeg     https://ffmpeg.org/releases/ffmpeg-9.0.2.tar.xz
get mpv        https://github.com/mpv-player/mpv/archive/refs/tags/v0.41.0.tar.gz
get libplacebo https://github.com/haasn/libplacebo/archive/refs/tags/v7.351.0.tar.gz
get libass     https://github.com/libass/libass/releases/download/0.17.5/libass-0.17.5.tar.xz
get harfbuzz   https://github.com/harfbuzz/harfbuzz/releases/download/15.1.0/harfbuzz-15.1.0.tar.xz
get fribidi    https://github.com/fribidi/fribidi/releases/download/v1.0.18/fribidi-1.0.18.tar.xz
get freetype   https://github.com/freetype/freetype/archive/refs/tags/VER-2-14-3.tar.gz
get meson      https://github.com/mesonbuild/meson/releases/download/1.9.1/meson-1.9.1.tar.gz
get pkgconf    https://github.com/pkgconf/pkgconf/archive/refs/tags/pkgconf-3.0.10.tar.gz
get media3     https://github.com/androidx/media/archive/refs/tags/1.11.1.tar.gz
cat $LOCK
# libplacebo's git submodules are not in its tarball. Headers only.
get vulkan-headers https://github.com/KhronosGroup/Vulkan-Headers/archive/refs/tags/vulkan-sdk-1.4.313.0.tar.gz
get fast-float     https://github.com/fastfloat/fast_float/archive/refs/tags/v8.0.2.tar.gz
rmdir src/libplacebo/3rdparty/Vulkan-Headers src/libplacebo/3rdparty/fast_float 2>/dev/null || true
ln -sfn $PWD/src/vulkan-headers src/libplacebo/3rdparty/Vulkan-Headers
ln -sfn $PWD/src/fast-float src/libplacebo/3rdparty/fast_float
# Used for jni.h and a JVM smoke test, and later for Gradle. Checksum as published by Adoptium.
d=downloads/jdk; f=OpenJDK21U-jdk_aarch64_mac_hotspot_21.0.13_9.tar.gz
mkdir -p $d; [[ -s $d/$f ]] || curl -sSLf -o $d/$f "https://github.com/adoptium/temurin21-binaries/releases/download/jdk-21.0.13%2B9/$f"
echo "bf036b35b071bfb2f54f2c0af8ee8d88afa95ee6eb3dce02c0f94cfc2524d04a  $d/$f" | shasum -a 256 -c -
grep -q "jdk/$f" $LOCK || echo "bf036b35b071bfb2f54f2c0af8ee8d88afa95ee6eb3dce02c0f94cfc2524d04a  jdk/$f" >> $LOCK
mkdir -p src/jdk; [[ -n "$(ls -A src/jdk)" ]] || tar -xf $d/$f -C src/jdk --strip-components=1
# Gradle for the Android test app and tokens/kotlin/ds-tokens. Checksum as published by Gradle.
d=downloads/gradle; f=gradle-9.8.2-bin.zip
mkdir -p $d build/tools; [[ -s $d/$f ]] || curl -sSLf -o $d/$f "https://services.gradle.org/distributions/$f"
echo "21bd5da2de49b642904077f38c0efdc7778e92b3ed0889392dca61b97e389607  $d/$f" | shasum -a 256 -c -
grep -q "gradle/$f" $LOCK || echo "21bd5da2de49b642904077f38c0efdc7778e92b3ed0889392dca61b97e389607  gradle/$f" >> $LOCK
[[ -d build/tools/gradle-9.8.2 ]] || unzip -q $d/$f -d build/tools
