#!/bin/zsh
# SRV-002 (HDR10 + TrueHD part): make a synthetic source, remux with the LGPL FFmpeg, inspect.
# Homebrew's GPL ffmpeg only makes the test source. The remux itself uses the LGPL build.
set -uo pipefail
cd "$(dirname "$0")/.."
L=$PWD/build/ffmpeg/bin
S=build/srv002; H=$S/hls; rm -rf $S; mkdir -p $H/video $H/eac3 $H/truehd
echo "--- source (synthetic, 60 s, 4K HEVC 10-bit PQ + TrueHD 5.1)"
ffmpeg -y -v error -f lavfi -i "testsrc2=s=3840x2160:r=24000/1001:d=60" -f lavfi -i "sine=f=440:d=60:r=48000" \
  -filter_complex "[1:a]aformat=channel_layouts=5.1[a]" -map 0:v -map "[a]" \
  -c:v libx265 -preset ultrafast -pix_fmt yuv420p10le -profile:v main10 \
  -x265-params "log-level=error:keyint=48:min-keyint=48:scenecut=0:no-open-gop=1:hdr10=1:hdr10-opt=1:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc:master-display=G(13250,34500)B(7500,3000)R(34000,16000)WP(15635,16450)L(10000000,1):max-cll=1000,400" \
  -color_primaries bt2020 -color_trc smpte2084 -colorspace bt2020nc \
  -c:a truehd -strict -2 $S/source.mkv
ls -lh $S/source.mkv | awk '{print $5}'
$L/ffprobe -v error -show_entries stream=codec_name,profile,pix_fmt,color_transfer,color_primaries,channels -of compact $S/source.mkv
echo "--- remux video: copy into fMP4 HLS (LGPL ffmpeg)"
t0=$(perl -MTime::HiRes=time -e 'print time')
$L/ffmpeg -y -v warning -i $S/source.mkv -map 0:v:0 -c:v copy -tag:v hvc1 -f hls -hls_segment_type fmp4 -hls_time 6 -hls_playlist_type vod \
  -hls_fmp4_init_filename init.mp4 -hls_segment_filename $H/video/seg%05d.m4s $H/video/index.m3u8
t1=$(perl -MTime::HiRes=time -e 'print time')
echo "video remux: $(perl -e "printf '%.2f', $t1-$t0") s for 60 s of 4K video"
echo "--- audio A: convert TrueHD to E-AC-3 (LGPL encoder), for Apple and browsers"
$L/ffmpeg -y -v warning -i $S/source.mkv -map 0:a:0 -c:a eac3 -b:a 640k -f hls -hls_segment_type fmp4 -hls_time 6 -hls_playlist_type vod \
  -hls_fmp4_init_filename init.mp4 -hls_segment_filename $H/eac3/seg%05d.m4s $H/eac3/index.m3u8
t2=$(perl -MTime::HiRes=time -e 'print time')
echo "audio convert: $(perl -e "printf '%.2f', $t2-$t1") s"
echo "--- audio B: copy TrueHD into fMP4, for passthrough clients"
$L/ffmpeg -y -v warning -i $S/source.mkv -map 0:a:0 -c:a copy -strict -2 -f hls -hls_segment_type fmp4 -hls_time 6 -hls_playlist_type vod \
  -hls_fmp4_init_filename init.mp4 -hls_segment_filename $H/truehd/seg%05d.m4s $H/truehd/index.m3u8; echo "truehd exit=$?"
cat > $H/master.m3u8 <<'M3U'
#EXTM3U
#EXT-X-VERSION:7
#EXT-X-INDEPENDENT-SEGMENTS
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="ec3",NAME="English 5.1",LANGUAGE="en",DEFAULT=YES,AUTOSELECT=YES,CHANNELS="6",URI="eac3/index.m3u8"
#EXT-X-STREAM-INF:BANDWIDTH=30000000,CODECS="hvc1.2.4.L153.B0,ec-3",RESOLUTION=3840x2160,FRAME-RATE=23.976,VIDEO-RANGE=PQ,AUDIO="ec3"
video/index.m3u8
M3U
cat > $H/truehd.m3u8 <<'M3U'
#EXTM3U
#EXT-X-VERSION:7
#EXT-X-INDEPENDENT-SEGMENTS
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="mlp",NAME="English TrueHD",LANGUAGE="en",DEFAULT=YES,AUTOSELECT=YES,CHANNELS="6",URI="truehd/index.m3u8"
#EXT-X-STREAM-INF:BANDWIDTH=30000000,CODECS="hvc1.2.4.L153.B0,mlpa",RESOLUTION=3840x2160,FRAME-RATE=23.976,VIDEO-RANGE=PQ,AUDIO="mlp"
video/index.m3u8
M3U
echo "--- inspect output"
for d in video eac3 truehd; do
  echo "[$d] segments: $(ls $H/$d/*.m4s 2>/dev/null | wc -l | tr -d ' '), size: $(du -sh $H/$d | cut -f1)"
  $L/ffprobe -v error -show_entries stream=codec_name,codec_tag_string,profile,pix_fmt,color_transfer,color_primaries,channels:stream_side_data=side_data_type -of compact $H/$d/index.m3u8 2>&1 | head -6 | cut -c1-170
  $L/ffprobe -v error -show_entries format=duration -of csv=p=0 $H/$d/index.m3u8 2>&1 | head -1
done
echo "hvcC HDR SEI kept in samples: $($L/ffmpeg -v error -i $H/video/index.m3u8 -map 0:v -c copy -frames:v 1 -f hevc - 2>/dev/null | wc -c | tr -d ' ') bytes first frame"
grep -E 'EXTINF' $H/video/index.m3u8 | sort | uniq -c | head -4
