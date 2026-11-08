#!/bin/zsh
# Makes the synthetic HLS clip the browser test plays: 8 s of a moving colour pattern and a 1 kHz tone,
# 192x108 H.264 (OpenH264) and AAC, in fMP4 segments of 2 s. No outside media: the frames and the tone
# are drawn by make-raw.mjs. The output is checked in, so CI needs no FFmpeg. Rerun only to change it:
#   zsh web/packages/player/browser-test/make-clip.sh /path/to/ffmpeg
set -euo pipefail
ffmpeg=${1:?usage: make-clip.sh /path/to/ffmpeg}
here=${0:A:h}
out=$here/fixtures/clip
raw=$here/.raw
rm -rf "$raw" && mkdir -p "$raw"
trap 'rm -rf "$raw"' EXIT
node "$here/make-raw.mjs" "$raw"
rm -rf "$out" && mkdir -p "$out"
"$ffmpeg" -hide_banner -loglevel error \
  -f rawvideo -pix_fmt yuv420p -video_size 192x108 -framerate 24 -i "$raw/frames.yuv" \
  -f s16le -ar 48000 -ac 2 -i "$raw/tone.pcm" \
  -map 0:v -map 1:a \
  -c:v libopenh264 -b:v 120k -g 48 \
  -c:a aac -b:a 48k \
  -map_metadata -1 -fflags +bitexact \
  -f hls -hls_time 2 -hls_playlist_type vod -hls_segment_type fmp4 \
  -hls_fmp4_init_filename init.mp4 -hls_segment_filename "$out/seg%d.m4s" \
  "$out/media.m3u8"
# A master playlist like the server's, naming the codecs (OpenH264 writes Constrained Baseline, level 1.1).
cat > "$out/master.m3u8" <<'EOF'
#EXTM3U
#EXT-X-VERSION:7
#EXT-X-STREAM-INF:BANDWIDTH=200000,CODECS="avc1.42C00B,mp4a.40.2",RESOLUTION=192x108
media.m3u8
EOF
ls -l "$out"
