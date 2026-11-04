#!/bin/zsh
# Generates longer MPEG-2 test clips: own synthetic pattern and tone, no third-party content.
# The reference clip is only 2 s, so these give several seconds of decoding. Homebrew's FFmpeg only makes the files.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p build/media
F=/opt/homebrew/bin/ffmpeg
# 10 s of 720p in a transport stream with MP2 audio.
$F -y -v error -f lavfi -i "testsrc2=s=1280x720:r=24000/1001:d=10" -f lavfi -i "sine=f=440:d=10" \
  -c:v mpeg2video -pix_fmt yuv420p -b:v 6M -c:a mp2 -b:a 192k -f mpegts build/media/mpeg2-720p-10s.ts
# 10 s of DVD-shaped interlaced PAL in a program stream with AC-3 audio.
$F -y -v error -f lavfi -i "testsrc2=s=720x576:r=25:d=10" -f lavfi -i "sine=f=440:d=10" \
  -c:v mpeg2video -pix_fmt yuv420p -flags +ilme+ildct -b:v 5M -c:a ac3 -b:a 192k -f vob build/media/mpeg2-576i-10s.mpg
for c in build/media/*; do
  /opt/homebrew/bin/ffprobe -v error -count_frames -select_streams v:0 -show_entries stream=codec_name,width,height,field_order,nb_read_frames -of csv=p=0 "$c" | tr '\n' ' '
  echo " $(shasum -a 256 "$c" | cut -c1-16) $c"
done
