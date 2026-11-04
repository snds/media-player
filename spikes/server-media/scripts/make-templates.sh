#!/bin/zsh
# Makes small synthetic template files for the scan fixture. No third-party media.
set -euo pipefail
cd "$(dirname "$0")/.."
T=build/templates; mkdir -p $T
gen() { ffmpeg -y -v error -f lavfi -i "testsrc2=s=${2}:r=24:d=10" -f lavfi -i "sine=f=440:d=10" "${@:3}" "$T/$1"; }
gen a.mkv 1920x1080 -c:v libx264 -preset ultrafast -c:a aac -ac 6 -metadata:s:a:0 language=eng
gen b.mp4 1280x720 -c:v libx264 -preset ultrafast -c:a aac
gen c.mkv 3840x2160 -c:v libx265 -preset ultrafast -pix_fmt yuv420p10le -x265-params log-level=error -color_trc smpte2084 -color_primaries bt2020 -colorspace bt2020nc -c:a ac3 -ac 6
gen d.mkv 1920x1080 -c:v libx265 -preset ultrafast -x265-params log-level=error -c:a aac
ls -lh $T | awk 'NR>1{print $5,$9}'
