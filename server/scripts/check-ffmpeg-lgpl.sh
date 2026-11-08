#!/bin/sh
# The licence gate, for a build that may have come out of a cache: check-ffmpeg-lgpl.sh <ffmpeg>
# Fails if the program is missing, if its configuration has --enable-gpl or --enable-nonfree, if it
# doesn't report the LGPL, if it has x264 or x265, or if it lacks an encoder in MP_REQUIRE_ENCODERS.
# build-ffmpeg-lgpl.sh makes the same licence checks when it builds. SRV-276.
set -eu

die() { echo "check-ffmpeg-lgpl: FAILED: $*" >&2; exit 1; }

[ $# = 1 ] || die "usage: check-ffmpeg-lgpl.sh <ffmpeg>"
ffmpeg=$1
# On Windows the programs end in .exe, and so must the path given.
case "$ffmpeg" in *.exe) exe=.exe ;; *) exe= ;; esac
ffprobe=$(dirname "$ffmpeg")/ffprobe$exe
[ -x "$ffmpeg" ] || die "no FFmpeg at $ffmpeg"
[ -x "$ffprobe" ] || die "no ffprobe at $ffprobe"

version=$("$ffmpeg" -hide_banner -version) || die "$ffmpeg wouldn't run"
"$ffprobe" -hide_banner -version >/dev/null || die "$ffprobe wouldn't run"
config=$(printf '%s\n' "$version" | grep '^configuration:') || die "ffmpeg -version shows no configuration"
for flag in --enable-gpl --enable-nonfree; do
  case " $config " in *" $flag "*) die "forbidden flag $flag in: $config" ;; esac
done
"$ffmpeg" -hide_banner -L 2>&1 | grep -q "GNU Lesser General Public" || die "ffmpeg -L doesn't report the LGPL"

encoders=$("$ffmpeg" -hide_banner -encoders 2>/dev/null) || die "ffmpeg -encoders failed"
for name in libx264 libx265; do
  if printf '%s\n' "$encoders" | grep -qw -- "$name"; then die "forbidden encoder $name in the build"; fi
done
for name in $(printf '%s' "${MP_REQUIRE_ENCODERS:-}" | tr ',' ' '); do
  printf '%s\n' "$encoders" | grep -qw -- "$name" || die "MP_REQUIRE_ENCODERS names $name, and the build doesn't have it"
done

printf '%s\n' "$version" | sed -n '1p'
printf '%s\n' "$config"
echo "check-ffmpeg-lgpl: passed. No --enable-gpl, no --enable-nonfree, no x264 or x265."
