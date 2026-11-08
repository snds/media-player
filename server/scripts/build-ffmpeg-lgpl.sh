#!/bin/sh
# Builds the FFmpeg the server ships: LGPL only, from pinned source, as a separate program.
# Output goes to target/ffmpeg-lgpl (bin/ffmpeg, bin/ffprobe, BUILD-INFO.txt). FFMPEG_LGPL_OUT and
# FFMPEG_LGPL_WORK move the output and the build folder, and must be absolute paths. CI uses them, so
# the build lives outside Cargo's target folder.
#
# Never adds --enable-gpl or --enable-nonfree, and stops if either appears. No x264, no x265.
# Hardware: VideoToolbox on macOS, tested. VA-API and Quick Sync on Linux are only attempted if
# their libraries are found, and SKIP_LINUX_HW=1 leaves them out whatever is installed. CI sets that,
# so its build doesn't change with what the machine image happens to hold. **Linux: written for
# .github/workflows/server.yml (SRV-276), which runs it on Ubuntu 24.04. No other Linux has run it.**
# On x86, FFmpeg and OpenH264 both need nasm. See spikes/server-transcode/RESULT.md.
#
# OpenH264 is BSD-licensed. Cisco's patent cover applies only to Cisco's own binary, and this builds
# from source. Working assumption while the legal check list is open: fine to build and test, not to
# publish. SKIP_OPENH264=1 builds without it.
#
# zlib has a permissive licence and is always on (SRV-278). mkvmerge compresses PGS subtitle tracks
# with it by default, and without it FFmpeg can't read them. Every target builds the same pinned
# source as a static library rather than taking the system's copy: same version everywhere, nothing
# to install first.
#
# Windows (SRV-285): run from an MSYS2 UCRT64 shell with MinGW-w64 GCC, make and nasm, and MSYS2's
# own python for the pkg-config stand-in. zlib is built with its win32/Makefile.gcc, OpenH264 with
# OS=mingw_nt, and FFmpeg with its own Windows threads, linked with -static so ffmpeg.exe needs no
# MinGW DLL beside it. No hardware encoder is enabled there: the encoder list in
# crates/transcode/src/encoders.rs has none for Windows yet, so OpenH264 is the only H.264 encoder.
# **Written for .github/workflows/server.yml, which runs it on windows-2025. Nothing else has run it.**
set -eu

FFMPEG_VERSION=9.0.2
FFMPEG_SHA256=8c3850283eb25fa026482078a04051e0be17347b09ef81a0849bec15a96e002e
OPENH264_VERSION=2.6.0
OPENH264_SHA256=558544ad358283a7ab2930d69a9ceddf913f4a51ee9bf1bfb9e377322af81a69
ZLIB_VERSION=1.3.2
ZLIB_SHA256=bb329a0a2cd0274d05519d61c667c062e06990d72e125ee2dfa8de64f0119d16
ZLIB_URL=https://github.com/madler/zlib/releases/download/v$ZLIB_VERSION/zlib-$ZLIB_VERSION.tar.gz

here=$(cd "$(dirname "$0")" && pwd)
server=$(dirname "$here")
work=${FFMPEG_LGPL_WORK:-$server/target/ffmpeg-build}
out=${FFMPEG_LGPL_OUT:-$server/target/ffmpeg-lgpl}
prefix=$work/prefix
jobs=$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 4)
uname_s=$(uname -s)
uname_m=$(uname -m)

die() { echo "build-ffmpeg-lgpl: $*" >&2; exit 1; }

sha256() { if command -v shasum >/dev/null; then shasum -a 256 "$1"; else sha256sum "$1"; fi | cut -d' ' -f1; }

# Each download gets its own new folder, and nothing runs until its checksum matches.
#   fetch name checksum url [url ...]
# Every url after the first is another copy of the very same file, tried when the ones before it fail.
# The pinned checksum is the same for all of them, so it doesn't matter which one served the file.
#
# How a download is tried:
# - curl retries each source 4 times, waiting 1, 2, 4 and 8 seconds (its own backoff). --retry alone
#   leaves out a connection reset, which ffmpeg.org gave GitHub's machine on the first CI run, so every
#   error is retried. That's safe because the checksum catches anything wrong.
# - Then the next source. When every source has failed, wait (60 s, then 120 s) and go round again,
#   3 rounds in all. Then stop.
# - A file that arrives but has the wrong checksum stops the build at once. It is never a network
#   fault, so the next source is not tried and nothing falls through to a build.
# Saved under another name first, so a download that dies leaves nothing a later run would take for
# the whole file.
fetch() {
  f_name=$1
  f_sum=$2
  shift 2
  dir=$work/dl/$f_name
  file=$dir/$(basename "$1")
  mkdir -p "$dir"
  f_round=0
  until [ -f "$file" ]; do
    f_round=$((f_round + 1))
    for f_url in "$@"; do
      echo "Downloading $f_url"
      rm -f "$file.part"
      if curl -sSLf --retry 4 --retry-all-errors --connect-timeout 30 --max-time 1200 -o "$file.part" "$f_url"; then
        got=$(sha256 "$file.part")
        [ "$got" = "$f_sum" ] || die "checksum mismatch for $f_url: got $got, pinned $f_sum. Stopping: a wrong file is never retried from another source"
        mv "$file.part" "$file"
        break
      fi
      echo "build-ffmpeg-lgpl: $f_url failed" >&2
    done
    if [ ! -f "$file" ]; then
      [ "$f_round" -lt 3 ] || die "every source for $f_name failed, 3 rounds"
      echo "build-ffmpeg-lgpl: every source for $f_name failed; trying again in $((f_round * 60)) s" >&2
      sleep $((f_round * 60))
    fi
  done
  # Checked again here, for a file a previous run left in the folder.
  got=$(sha256 "$file")
  [ "$got" = "$f_sum" ] || die "checksum mismatch for $file: got $got, pinned $f_sum"
  rm -rf "$work/src/$f_name"
  mkdir -p "$work/src/$f_name"
  tar -xf "$file" -C "$work/src/$f_name" --strip-components=1
}

case "$work:$out" in /*:/*) ;; *) die "FFMPEG_LGPL_WORK and FFMPEG_LGPL_OUT must be absolute paths" ;; esac
case "$uname_m" in x86_64|amd64|i?86) command -v nasm >/dev/null || die "FFmpeg and OpenH264 on x86 need nasm" ;; esac

mkdir -p "$work/logs" "$prefix"
rm -rf "$out"

fetch zlib "$ZLIB_SHA256" "$ZLIB_URL"
case "$uname_s" in
  MINGW*|MSYS*)
    # zlib's configure is for Unix. Its MinGW makefile builds the same static library, and FFmpeg
    # finds zlib by header and library, not by a .pc file.
    (cd "$work/src/zlib" && make -j"$jobs" -f win32/Makefile.gcc libz.a \
      && mkdir -p "$prefix/include" "$prefix/lib" \
      && cp zlib.h zconf.h "$prefix/include/" && cp libz.a "$prefix/lib/") > "$work/logs/zlib.log" 2>&1 || die "zlib build failed: see $work/logs/zlib.log"
    ;;
  *)
    # -fPIC because Linux compilers often build FFmpeg's programs as position-independent.
    (cd "$work/src/zlib" && CFLAGS="-O3 -fPIC" ./configure --static --prefix="$prefix" && make -j"$jobs" install) > "$work/logs/zlib.log" 2>&1 || die "zlib build failed: see $work/logs/zlib.log"
    ;;
esac

# --disable-autodetect means nothing gets zlib unless it's asked for by name.
extra="--enable-zlib"
# rawvideo, wrapped_avframe and ffv1 do no real encoding: the self-test and tests read pixels with them.
encoders="aac,ac3,eac3,flac,pcm_s16le,pcm_s24le,mov_text,webvtt,ffv1,rawvideo,wrapped_avframe"

if [ "${SKIP_OPENH264:-0}" != 1 ]; then
  fetch openh264 "$OPENH264_SHA256" "https://github.com/cisco/openh264/archive/refs/tags/v$OPENH264_VERSION.tar.gz"
  case "$uname_s" in Darwin) o_os=darwin; cxx=-lc++ ;; MINGW*|MSYS*) o_os=mingw_nt; cxx=-lstdc++ ;; *) o_os=linux; cxx=-lstdc++ ;; esac
  case "$uname_m" in arm64|aarch64) o_arch=arm64 ;; *) o_arch=$uname_m ;; esac
  (cd "$work/src/openh264" && make -j"$jobs" OS=$o_os ARCH=$o_arch PREFIX="$prefix" BUILDTYPE=Release install-static) > "$work/logs/openh264.log" 2>&1 || die "OpenH264 build failed: see $work/logs/openh264.log"
  # Its .pc file names the wrong C++ library on macOS. On Linux this changes nothing.
  sed "s/-lstdc++/$cxx/" "$prefix/lib/pkgconfig/openh264.pc" > "$prefix/lib/pkgconfig/openh264.pc.new"
  mv "$prefix/lib/pkgconfig/openh264.pc.new" "$prefix/lib/pkgconfig/openh264.pc"
  extra="$extra --enable-libopenh264"
  encoders="$encoders,libopenh264"
fi

# Reads only the .pc files built above, so nothing on the machine can change the result.
pkg_config=$here/pkg-config-shim.py
ffmpeg_pc_libdir=$prefix/lib/pkgconfig
ldflags="-L$prefix/lib"

case "$uname_s" in
  Darwin)
    extra="$extra --enable-videotoolbox --enable-audiotoolbox"
    encoders="$encoders,h264_videotoolbox,hevc_videotoolbox"
    ;;
  Linux)
    # Unverified, and CI skips it. Enabled only if the system has these development files. Those are
    # outside the prefix, where the stand-in can't see them, so this route uses the real pkg-config.
    if [ "${SKIP_LINUX_HW:-0}" != 1 ] && command -v pkg-config >/dev/null; then
      if pkg-config --exists libva libdrm 2>/dev/null; then
        extra="$extra --enable-vaapi --enable-libdrm"
        encoders="$encoders,h264_vaapi,hevc_vaapi"
        pkg_config=pkg-config
      fi
      if pkg-config --exists vpl 2>/dev/null; then
        extra="$extra --enable-libvpl"
        encoders="$encoders,h264_qsv,hevc_qsv"
        pkg_config=pkg-config
      fi
      if [ "$pkg_config" = pkg-config ]; then
        ffmpeg_pc_libdir=$prefix/lib/pkgconfig:$(pkg-config --variable pc_path pkg-config)
      fi
    fi
    ;;
  MINGW*|MSYS*)
    # Threads asked for by name, so they don't rest on autodetection, which is off. They're Windows'
    # own, with no licence of their own. -static takes libstdc++ (for OpenH264) and winpthread in too.
    extra="$extra --enable-w32threads"
    ldflags="$ldflags -static"
    ;;
esac

# ffmpeg.org first. It answered HTTP 504 for hours on 2026-11-08, so two mirrors keep copies of the
# same release file: Buildroot's source mirror (a plain folder) and Gentoo's (a folder named by the
# first byte of the BLAKE2b hash of the file name). Both were checked against FFMPEG_SHA256 on
# 2026-11-08. They're only places to fetch from: the checksum decides what gets built, and BUILD-INFO
# names ffmpeg.org as the source. If python3 is missing, the Gentoo copy is left out.
ffmpeg_file=ffmpeg-$FFMPEG_VERSION.tar.xz
gentoo_dir=$(python3 -I -c 'import hashlib, sys; print(hashlib.blake2b(sys.argv[1].encode()).hexdigest()[:2])' "$ffmpeg_file" 2>/dev/null || true)
fetch ffmpeg "$FFMPEG_SHA256" \
  "https://ffmpeg.org/releases/$ffmpeg_file" \
  "https://sources.buildroot.net/ffmpeg/$ffmpeg_file" \
  ${gentoo_dir:+"https://distfiles.gentoo.org/distfiles/$gentoo_dir/$ffmpeg_file"}

# shellcheck disable=SC2086
(
  cd "$work/src/ffmpeg"
  PKG_CONFIG_LIBDIR="$ffmpeg_pc_libdir" ./configure --prefix="$out" \
    --pkg-config="$pkg_config" --pkg-config-flags=--static \
    --extra-cflags="-I$prefix/include" --extra-ldflags="$ldflags" \
    --disable-doc --disable-debug --disable-shared --enable-static --disable-autodetect \
    --disable-network --disable-ffplay --disable-indevs --disable-outdevs --disable-devices \
    --disable-encoders --enable-encoder="$encoders" $extra
  make -j"$jobs"
  make install
) > "$work/logs/ffmpeg.log" 2>&1 || die "FFmpeg build failed: see $work/logs/ffmpeg.log"

# The licence gate (ADR SRV-004, rule 5). A forbidden flag fails the build here.
conf=$("$out/bin/ffmpeg" -hide_banner -buildconf 2>&1)
for flag in --enable-gpl --enable-nonfree; do
  if printf '%s' "$conf" | grep -q -- "$flag"; then die "forbidden flag $flag in the build"; fi
done
# configure stops if it can't find a library asked for by name. This catches the flag being dropped.
printf '%s' "$conf" | grep -q -- --enable-zlib || die "zlib is missing from the build (SRV-278)"
"$out/bin/ffmpeg" -hide_banner -L 2>&1 | grep -q "GNU Lesser General Public" || die "ffmpeg -L doesn't report the LGPL"

{
  echo "FFmpeg $FFMPEG_VERSION sha256 $FFMPEG_SHA256 https://ffmpeg.org/releases/ffmpeg-$FFMPEG_VERSION.tar.xz"
  if [ "${SKIP_OPENH264:-0}" != 1 ]; then
    echo "OpenH264 $OPENH264_VERSION sha256 $OPENH264_SHA256 https://github.com/cisco/openh264/archive/refs/tags/v$OPENH264_VERSION.tar.gz"
  fi
  echo "zlib $ZLIB_VERSION sha256 $ZLIB_SHA256 $ZLIB_URL (zlib licence, static)"
  echo "Licence check: passed. No --enable-gpl, no --enable-nonfree."
  printf '%s\n' "$conf"
} > "$out/BUILD-INFO.txt"

# Only the programs are needed from here on. Delete the intermediates by hand if space matters:
# rm -rf target/ffmpeg-build
du -sh "$out/bin/ffmpeg" "$out/bin/ffprobe"
echo "Built $out"
