#!/bin/zsh
# SRV-003: Dolby Vision profile 7 to 8.1 with dovi_tool (MIT). Tests the conversion path only.
# The P7 streams are synthetic: upstream's sample RPUs repeated, and an enhancement layer made from a test pattern. A real P7 player would not show a sensible picture.
# Needs srv-002-remux.sh and srv-002-dv.sh to have run.
set -uo pipefail
cd "$(dirname "$0")/.."
L=$PWD/build/ffmpeg/bin
D=$PWD/build/tools/dovi_tool-src/target/release/dovi_tool
M=$PWD/build/tools/mkvtoolnix/MacOS/mkvmerge
T=build/tools/dovi_tool-src/assets/tests
S=build/srv002; B=$S/dv/bl.hevc; W=$S/p7; H=$S/hls/p7
rm -rf $W $H; mkdir -p $W $H
now() { perl -MTime::HiRes=time -e 'print time'; }

echo "--- 1. known answer: upstream's real FEL and MEL RPU samples against upstream's expected output"
echo '{"mode":2}' > $W/mode2.json; echo '{"mode":1}' > $W/mode1.json
for k in fel mel; do
  $D editor -i $T/${k}_orig.bin -j $W/mode2.json -o $W/${k}_81.bin >/dev/null 2>&1
  echo "$k input: profile $($D info -i $T/${k}_orig.bin -f 0 2>/dev/null | grep -m1 dovi_profile | tr -dc 0-9), $($D info -i $T/${k}_orig.bin -f 0 2>/dev/null | grep -m1 el_type | tr -d ' ,')"
  echo "$k mode 2 output: profile $($D info -i $W/${k}_81.bin -f 0 2>/dev/null | grep -m1 dovi_profile | tr -dc 0-9), $(wc -c < $W/${k}_81.bin | tr -d ' ') bytes"
done
cmp $W/mel_81.bin $T/mel_to_81.bin && echo "MEL mode 2: byte-identical to upstream's expected file"
# Upstream's FEL expected file comes from a chain: FEL to MEL, then to 8.1. That chain keeps the mapping curves.
$D editor -i $T/fel_orig.bin -j $W/mode1.json -o $W/fel_mel.bin >/dev/null 2>&1
$D editor -i $W/fel_mel.bin -j $W/mode2.json -o $W/fel_chain.bin >/dev/null 2>&1
cmp $W/fel_chain.bin $T/fel_to_81.bin && echo "FEL chain (mode 1 then 2): byte-identical to upstream's expected file"
cmp -s $W/fel_81.bin $T/fel_to_81.bin && echo "FEL direct mode 2: same as chain" || echo "FEL direct mode 2: differs from the chain, by design (upstream docs: removes luma and chroma mapping for FEL)"
python3 -I - "$D" $T/fel_orig.bin $W/fel_81.bin $W/fel_chain.bin <<'CURVES'
import json, subprocess, sys
for p in sys.argv[2:]:
    o = subprocess.run([sys.argv[1], "info", "-i", p, "-f", "0"], capture_output=True, text=True).stdout
    c = json.loads(o[o.index("{"):])["rpu_data_mapping"]["curves"]
    print(p.rsplit("/", 1)[-1], [(x["mapping_idc"], len(x["pivots"])) for x in c])
CURVES

N=$(python3 -I -c "import json;print(json.load(open('$S/dv/gen.json'))['length'])")
echo "--- 2. build dual-layer P7 streams: 4K base layer + 1080p enhancement layer, $N frames"
ffmpeg -y -v error -f lavfi -i "testsrc2=s=1920x1080:r=24000/1001" -frames:v $N -c:v libx265 -preset ultrafast -pix_fmt yuv420p10le -profile:v main10 \
  -x265-params "log-level=error:keyint=48:min-keyint=48:scenecut=0:no-open-gop=1" -f hevc $W/el.hevc
for k in fel mel; do
  python3 -I -c "d=open('$T/${k}_orig.bin','rb').read();open('$W/${k}_rpu.bin','wb').write(d*$N)"
  $D inject-rpu -i $W/el.hevc --rpu-in $W/${k}_rpu.bin -o $W/${k}_el.hevc 2>&1 | tail -1
  $D mux --bl $B --el $W/${k}_el.hevc -o $W/${k}_p7.hevc 2>&1 | tail -1
done
python3 -I scripts/nal-stats.py $B $W/fel_p7.hevc $W/mel_p7.hevc

echo "--- 3. carry P7 in MKV, as real files do, and read it back with the LGPL FFmpeg"
$M -q -o $W/fel_p7.mkv --default-duration 0:24000/1001p $W/fel_p7.hevc; echo "mkvmerge exit=$?"
$L/ffprobe -v error -select_streams v:0 -show_entries stream=codec_name:stream_side_data=dv_profile,el_present_flag,dv_bl_signal_compatibility_id -of default=nw=1 $W/fel_p7.mkv
$L/ffmpeg -y -v error -i $W/fel_p7.mkv -map 0:v:0 -c copy -bsf:v hevc_mp4toannexb -f hevc $W/fel_back.hevc
python3 -I scripts/nal-stats.py $W/fel_back.hevc

echo "--- 4. convert to 8.1, dropping the enhancement layer"
for k in fel mel; do
  t0=$(now)
  $D -m 2 convert --discard $W/${k}_p7.hevc -o $W/${k}_81.hevc 2>&1 | tail -1
  t1=$(now)
  MB=$(($(wc -c < $W/${k}_p7.hevc) / 1000000))
  echo "$k: $(perl -e "printf '%.2f s, %.0f MB/s, %.0f x real time', $t1-$t0, $MB/($t1-$t0), ($N*1001/24000)/($t1-$t0)") on a $MB MB file"
  $D extract-rpu -i $W/${k}_81.hevc -o $W/${k}_81rpu.bin 2>&1 | tail -1
  echo "$k: output profile $($D info -i $W/${k}_81rpu.bin -f 0 2>/dev/null | grep -m1 dovi_profile | tr -dc 0-9)"
  python3 -I -c "e=open('$W/${k}_81.bin','rb').read()*$N;a=open('$W/${k}_81rpu.bin','rb').read();print('$k: every frame RPU equals the known-answer output:',a==e)"
done
python3 -I scripts/nal-stats.py $B $W/fel_81.hevc $W/mel_81.hevc

echo "--- 5. feed the conversion into the same HLS remux"
$M -q -o $W/fel_81.mkv --default-duration 0:24000/1001p $W/fel_81.hevc; echo "mkvmerge exit=$?"
$L/ffprobe -v error -select_streams v:0 -show_entries stream_side_data=dv_profile,dv_level,el_present_flag,dv_bl_signal_compatibility_id -of default=nw=1 $W/fel_81.mkv
$L/ffmpeg -y -v warning -i $W/fel_81.mkv -map 0:v:0 -c:v copy -tag:v hvc1 -strict unofficial -f hls -hls_segment_type fmp4 -hls_time 6 -hls_playlist_type vod \
  -hls_fmp4_init_filename init.mp4 -hls_segment_filename $H/seg%05d.m4s $H/index.m3u8; echo "hls exit=$?"
echo "init boxes: $(strings -a $H/init.mp4 | grep -oE 'dvcC|dvvC|hvcC|hvc1' | sort -u | tr '\n' ' ')"

echo "--- 6. can it run live? MKV to dovi_tool to HLS as one pipeline, no temp files (what SRV-081 needs). Named pipe, because the sandbox refuses /dev/stdout"
LV=$H-live; mkdir -p $LV; mkfifo $W/fifo
t0=$(now)
{ $L/ffmpeg -v error -i $W/fel_p7.mkv -map 0:v:0 -c copy -bsf:v hevc_mp4toannexb -f hevc - | $D -m 2 convert --discard - -o $W/fifo >/dev/null 2>$W/live-err.txt } &
$L/ffmpeg -y -v warning -f hevc -framerate 24000/1001 -i $W/fifo -map 0:v:0 -c:v copy -tag:v hvc1 -strict unofficial -f hls -hls_segment_type fmp4 -hls_time 6 -hls_playlist_type vod \
  -hls_fmp4_init_filename init.mp4 -hls_segment_filename $LV/seg%05d.m4s $LV/index.m3u8; echo "hls exit=$?"
wait
t1=$(now)
echo "live pipeline: $(perl -e "printf '%.2f s', $t1-$t0"), segments $(ls $LV | grep -c m4s)"
tail -2 $W/live-err.txt
echo "init boxes: $(strings -a $LV/init.mp4 | grep -oE 'dvcC|dvvC|hvcC|hvc1' | sort -u | tr '\n' ' ')"
$L/ffprobe -v error -select_streams v:0 -show_entries format=duration:stream_side_data=dv_profile -of default=nw=1 $LV/index.m3u8
$L/ffmpeg -y -v error -i $LV/index.m3u8 -map 0:v:0 -c copy -bsf:v hevc_mp4toannexb -f hevc $W/live_back.hevc
python3 -I scripts/nal-stats.py $W/live_back.hevc
echo "--- bitstream filters in the LGPL build that touch DV: $($L/ffmpeg -hide_banner -bsfs 2>/dev/null | grep -E 'dovi|dv' | tr '\n' ' ')"
