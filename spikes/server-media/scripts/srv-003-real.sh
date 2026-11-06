#!/bin/zsh
# SRV-003: profile 7 to 8.1 on one real, privately owned file (DR-53). The file stays outside the repo and is opened read only.
# Prints measurements only, never the file's name. Temporary output goes in the work folder, and the caller deletes it.
# usage: srv-003-real.sh <file> <empty work folder>
set -uo pipefail
cd "$(dirname "$0")/.."
F=$1; W=$2; mkdir -p "$W"
L=$PWD/build/ffmpeg/bin
D=$PWD/build/tools/dovi_tool-src/target/release/dovi_tool
now() { perl -MTime::HiRes=time -e 'print time'; }
to_hevc() { $L/ffmpeg -nostdin -v fatal "$@" -map 0:v:0 -c copy -bsf:v hevc_mp4toannexb -f hevc -; }
summary() { $D info -i "$1" --summary 2>/dev/null | grep -E 'Frames|Profile|DM version|mastering display|L6 metadata|L5 offsets'; }

DUR=$($L/ffprobe -v fatal -show_entries format=duration -of csv=p=0 "$F")
echo "duration_s $DUR"

echo "--- 1. whole film: read every frame's metadata as it stands"
t0=$(now)
to_hevc -i "$F" | $D extract-rpu - -o "$W/p7.bin" >/dev/null 2>"$W/err1.txt"
echo "pipe exit ${pipestatus[*]}"
t1=$(now)
perl -e "printf \"%.0f s, %.1f x real time\n\", $t1-$t0, $DUR/($t1-$t0)"
summary "$W/p7.bin"
tail -2 "$W/err1.txt"

echo "--- 2. whole film: convert to 8.1 as one live pipe, drop the enhancement layer, no temp video"
mkfifo "$W/fifo"
t0=$(now)
{ to_hevc -i "$F" | $D -m 2 convert --discard - -o "$W/fifo" >/dev/null 2>"$W/err2.txt"; echo "convert pipe exit ${pipestatus[*]}"; } &
cat "$W/fifo" | $D extract-rpu - -o "$W/81.bin" >/dev/null 2>"$W/err3.txt"
echo "read pipe exit ${pipestatus[*]}"
wait
t1=$(now)
perl -e "printf \"%.0f s, %.1f x real time\n\", $t1-$t0, $DUR/($t1-$t0)"
summary "$W/81.bin"
tail -2 "$W/err2.txt" "$W/err3.txt"

echo "--- 3. samples from three places: what changed, and does the output hold together"
for AT in 600 4000 9000; do
  S=$W/s$AT
  echo "== sample at $AT s, 60 s long"
  to_hevc -ss $AT -t 60 -i "$F" > $S.p7.hevc
  t0=$(now); $D -m 2 convert --discard $S.p7.hevc -o $S.81.hevc >/dev/null 2>&1; t1=$(now)
  perl -e "printf \"convert %.2f s, %.0f x real time\n\", $t1-$t0, 60/($t1-$t0)"
  python3 -I scripts/nal-stats.py $S.p7.hevc $S.81.hevc
  # Base layer picture check: the decoder must take every frame with no errors.
  $L/ffmpeg -nostdin -v error -hwaccel videotoolbox -f hevc -framerate 24000/1001 -i $S.81.hevc -map 0:v:0 -f null - 2>$S.dec.txt
  echo "decode exit $? errors $(wc -l < $S.dec.txt | tr -d ' ')"
  # DR-56: Dolby Vision and TrueHD Atmos together in streamed Matroska.
  $L/ffmpeg -nostdin -y -v error -f hevc -framerate 24000/1001 -i $S.81.hevc -ss $AT -t 60 -i "$F" -map 0:v:0 -map 1:a:0 -c copy -strict unofficial -f matroska $S.mkv 2>$S.mux.txt
  echo "matroska exit $? messages $(wc -l < $S.mux.txt | tr -d ' ')"
  $L/ffprobe -v error -show_entries stream=codec_name,profile,channels:stream_side_data=dv_profile,dv_level,el_present_flag,rpu_present_flag,dv_bl_signal_compatibility_id -of default=nw=1 $S.mkv 2>&1 | sort -u
  echo "audio packets $($L/ffprobe -v error -select_streams a:0 -count_packets -show_entries stream=nb_read_packets -of csv=p=0 $S.mkv)"
  # Live: dovi_tool's output straight into fMP4 HLS, as SRV-081 needs.
  mkdir -p $S.hls
  $L/ffmpeg -nostdin -y -v error -f hevc -framerate 24000/1001 -i $S.81.hevc -map 0:v:0 -c:v copy -tag:v hvc1 -strict unofficial -f hls -hls_segment_type fmp4 -hls_time 6 -hls_playlist_type vod \
    -hls_fmp4_init_filename init.mp4 -hls_segment_filename "$S.hls/seg%05d.m4s" $S.hls/index.m3u8 2>$S.hls.txt
  echo "hls exit $? segments $(ls $S.hls/*.m4s | wc -l | tr -d ' ') init boxes $(strings -a $S.hls/init.mp4 | grep -oE 'dvcC|dvvC|hvcC|hvc1' | sort -u | tr '\n' ' ')"
  rm -f $S.p7.hevc $S.81.hevc $S.mkv
done
du -sh "$W"
