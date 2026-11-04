#!/bin/zsh
# SRV-002 (Dolby Vision part): make a synthetic DV 8.1 + TrueHD MKV, remux with the LGPL FFmpeg, check the DV data survives.
# dovi_tool (MIT) and mkvmerge (GPL-2.0) only make the test source. They are separate test programs, not linked or shipped.
# Needs build/srv002/source.mkv and hls/eac3 from srv-002-remux.sh.
set -uo pipefail
cd "$(dirname "$0")/.."
L=$PWD/build/ffmpeg/bin
D=$PWD/build/tools/dovi_tool-src/target/release/dovi_tool
M=$PWD/build/tools/mkvtoolnix/MacOS/mkvmerge
S=build/srv002; W=$S/dv; H=$S/hls
rm -rf $W $H/dv; mkdir -p $W $H/dv/dvh1 $H/dv/hvc1

echo "--- source: HDR10 base layer + generated 8.1 metadata, muxed by mkvmerge"
$L/ffmpeg -y -v error -i $S/source.mkv -map 0:v:0 -c copy -bsf:v hevc_mp4toannexb -f hevc $W/bl.hevc
N=$($L/ffprobe -v error -count_packets -select_streams v:0 -show_entries stream=nb_read_packets -of csv=p=0 $S/source.mkv | tr -d ',')
echo "frames: $N"
cat > $W/gen.json <<JSON
{"cm_version":"V40","length":$N,"level6":{"max_display_mastering_luminance":1000,"min_display_mastering_luminance":1,"max_content_light_level":1000,"max_frame_average_light_level":400}}
JSON
$D generate -j $W/gen.json -o $W/rpu.bin 2>&1 | tail -1
$D inject-rpu -i $W/bl.hevc --rpu-in $W/rpu.bin -o $W/dv81.hevc 2>&1 | tail -1
$M -q -o $W/dv81.mkv --default-duration 0:24000/1001p $W/dv81.hevc -D -a 0 $S/source.mkv; echo "mkvmerge exit=$?"
$L/ffprobe -v error -select_streams v:0 -show_entries stream=codec_name,profile,pix_fmt,color_transfer:stream_side_data=dv_profile,dv_level,rpu_present_flag,el_present_flag,bl_present_flag,dv_bl_signal_compatibility_id -of default=nw=1 $W/dv81.mkv
LV=$($L/ffprobe -v error -select_streams v:0 -show_entries stream_side_data=dv_level -of csv=p=0 $W/dv81.mkv | head -1 | tr -d ',')
LV2=$(printf %02d ${LV:-6}); echo "codec string: dvh1.08.$LV2"

echo "--- remux with the LGPL FFmpeg, two ways of labelling the video"
for tag in dvh1 hvc1; do
  t0=$(perl -MTime::HiRes=time -e 'print time')
  $L/ffmpeg -y -v warning -i $W/dv81.mkv -map 0:v:0 -c:v copy -tag:v $tag -strict unofficial -f hls -hls_segment_type fmp4 -hls_time 6 -hls_playlist_type vod \
    -hls_fmp4_init_filename init.mp4 -hls_segment_filename $H/dv/$tag/seg%05d.m4s $H/dv/$tag/index.m3u8; echo "$tag exit=$?"
  t1=$(perl -MTime::HiRes=time -e 'print time')
  echo "$tag remux: $(perl -e "printf '%.2f', $t1-$t0") s, segments $(ls $H/dv/$tag/*.m4s | wc -l | tr -d ' ')"
  echo "$tag init boxes: $(strings -a $H/dv/$tag/init.mp4 | grep -oE 'dvcC|dvvC|dvwC|hvcC|dvh1|hvc1' | sort -u | tr '\n' ' ')"
done

echo "--- does the DV metadata survive? compare the source with what comes back out of the HLS"
for tag in dvh1 hvc1; do
  $L/ffmpeg -y -v error -i $H/dv/$tag/index.m3u8 -map 0:v:0 -c copy -bsf:v hevc_mp4toannexb -f hevc $W/back-$tag.hevc
done
python3 -I scripts/nal-stats.py $W/dv81.hevc $W/back-dvh1.hevc $W/back-hvc1.hevc
$D extract-rpu -i $W/back-dvh1.hevc -o $W/back.bin 2>&1 | tail -1
cmp $W/rpu.bin $W/back.bin && echo "RPU file identical to the generated one"
$D info -i $W/back.bin -f 0 2>/dev/null | grep -E '"(dovi_profile|el_type)"'

echo "--- playlists"
python3 -I - "$H/dv" "$LV2" <<'PY'
import sys
out, lv = sys.argv[1:3]
aud = '#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="ec3",NAME="English 5.1",LANGUAGE="en",DEFAULT=YES,AUTOSELECT=YES,CHANNELS="6",URI="../eac3/index.m3u8"\n'
sup = f'SUPPLEMENTAL-CODECS="dvh1.08.{lv}/db1p",'
for name, codecs, extra, audio, uri in [
    ("dvh1-video", f"dvh1.08.{lv}", "", False, "dvh1"),
    ("dvh1-full", f"dvh1.08.{lv},ec-3", "", True, "dvh1"),
    ("hvc1-video", "hvc1.2.4.L153.B0", sup, False, "hvc1"),
    ("hvc1-full", "hvc1.2.4.L153.B0,ec-3", sup, True, "hvc1"),
]:
    group = ',AUDIO="ec3"' if audio else ""
    text = "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-INDEPENDENT-SEGMENTS\n" + (aud if audio else "")
    text += f'#EXT-X-STREAM-INF:BANDWIDTH=30000000,CODECS="{codecs}",{extra}RESOLUTION=3840x2160,FRAME-RATE=23.976,VIDEO-RANGE=PQ{group}\n{uri}/index.m3u8\n'
    open(f"{out}/{name}.m3u8", "w").write(text)
PY
cat $H/dv/hvc1-full.m3u8
