#!/bin/zsh
# Makes a 24-second 720p H.264 + AAC stream as HLS with fMP4 segments.
set -euo pipefail
cd "$(dirname "$0")/.."
D=build/hls; [[ -f $D/master.m3u8 ]] && exit 0
mkdir -p $D
ffmpeg -hide_banner -loglevel error -f lavfi -i testsrc2=s=1280x720:r=24 -f lavfi -i sine=f=440:r=48000 -t 24 \
  -c:v libx264 -profile:v main -level 4.0 -pix_fmt yuv420p -g 48 -keyint_min 48 -sc_threshold 0 -b:v 2500k -tag:v avc1 \
  -c:a aac -b:a 128k -f hls -hls_time 2 -hls_playlist_type vod -hls_segment_type fmp4 \
  -hls_fmp4_init_filename init.mp4 -hls_segment_filename $D/seg%03d.m4s $D/media.m3u8
cat > $D/master.m3u8 <<M
#EXTM3U
#EXT-X-VERSION:7
#EXT-X-INDEPENDENT-SEGMENTS
#EXT-X-STREAM-INF:BANDWIDTH=6000000,CODECS="avc1.4d4028,mp4a.40.2",RESOLUTION=1280x720,FRAME-RATE=24.000
media.m3u8
M
ls $D | wc -l; du -sh $D
