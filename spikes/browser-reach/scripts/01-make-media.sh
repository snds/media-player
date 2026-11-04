#!/bin/zsh
# Build the synthetic matrix. Every clip: 3 s, 1280x720, 24 fps, moving test pattern, 1 kHz tone.
# Files go in media/ (ignored by git). Homebrew FFmpeg is used only to make test files.
cd "$(dirname "$0")/.."
mkdir -p media
V='-f lavfi -i testsrc2=size=1280x720:rate=24:duration=3'
A='-f lavfi -i sine=frequency=1000:sample_rate=48000:duration=3'
AC6="-f lavfi -i 'sine=frequency=1000:sample_rate=48000:duration=3,pan=5.1|c0=c0|c1=c0|c2=c0|c3=c0|c4=c0|c5=c0'"
X264='-c:v libx264 -preset veryfast -pix_fmt yuv420p -profile:v high -g 24'
X26410='-c:v libx264 -preset veryfast -pix_fmt yuv420p10le -profile:v high10 -g 24'
X265='-c:v libx265 -preset veryfast -pix_fmt yuv420p -tag:v hvc1 -x265-params log-level=error:keyint=24'
X26510='-c:v libx265 -preset veryfast -pix_fmt yuv420p10le -tag:v hvc1 -x265-params log-level=error:keyint=24'
HDR10='-c:v libx265 -preset veryfast -pix_fmt yuv420p10le -tag:v hvc1 -color_primaries bt2020 -color_trc smpte2084 -colorspace bt2020nc -x265-params "log-level=error:keyint=24:hdr10=1:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc:master-display=G(13250,34500)B(7500,3000)R(34000,16000)WP(15635,16450)L(10000000,1):max-cll=1000,400"'
VP9='-c:v libvpx-vp9 -row-mt 1 -cpu-used 8 -deadline realtime -b:v 1M -pix_fmt yuv420p -g 24'
VP910='-c:v libvpx-vp9 -row-mt 1 -cpu-used 8 -deadline realtime -b:v 1M -pix_fmt yuv420p10le -profile:v 2 -g 24'
VP8='-c:v libvpx -cpu-used 8 -deadline realtime -b:v 1M -pix_fmt yuv420p -g 24'
AV1='-c:v libsvtav1 -preset 12 -pix_fmt yuv420p -g 24 -svtav1-params lp=4'
AV110='-c:v libsvtav1 -preset 12 -pix_fmt yuv420p10le -g 24 -svtav1-params lp=4'
MP2='-c:v mpeg2video -b:v 4M -pix_fmt yuv420p -g 24'
MP4V='-c:v mpeg4 -b:v 3M -pix_fmt yuv420p -g 24'
FM='-movflags +frag_keyframe+empty_moov+default_base_moof'
FS='-movflags +faststart'
make() { # name, video args, audio input, audio args, extra
  local out=media/$1; shift
  [ -s "$out" ] && return
  eval ffmpeg -nostdin -hide_banner -loglevel fatal -y $V $2 $1 $3 -shortest $4 $out || echo "FAILED $out"
}
# Group A: video codec + AAC in MP4. This row answers "can the browser decode this video at all?"
make a-h264-aac.mp4            "$X264"   "$A" "-c:a aac -b:a 128k" "$FS"
make a-h264-10bit-aac.mp4      "$X26410" "$A" "-c:a aac -b:a 128k" "$FS"
make a-hevc-aac.mp4            "$X265"   "$A" "-c:a aac -b:a 128k" "$FS"
make a-hevc-10bit-aac.mp4      "$X26510" "$A" "-c:a aac -b:a 128k" "$FS"
make a-hevc-hdr10-aac.mp4      "$HDR10"  "$A" "-c:a aac -b:a 128k" "$FS"
make a-vp9-aac.mp4             "$VP9"    "$A" "-c:a aac -b:a 128k" "$FS"
make a-vp9-10bit-aac.mp4       "$VP910"  "$A" "-c:a aac -b:a 128k" "$FS"
make a-av1-aac.mp4             "$AV1"    "$A" "-c:a aac -b:a 128k" "$FS"
make a-av1-10bit-aac.mp4       "$AV110"  "$A" "-c:a aac -b:a 128k" "$FS"
make a-mpeg2-aac.mp4           "$MP2"    "$A" "-c:a aac -b:a 128k" "$FS"
make a-mpeg4asp-aac.mp4        "$MP4V"   "$A" "-c:a aac -b:a 128k" "$FS"
# Group B: H.264 in MP4 with each audio codec. This row answers "does the audio play, or is it silently dropped?"
make b-h264-mp3.mp4            "$X264" "$A"   "-c:a libmp3lame -b:a 128k" "$FS"
make b-h264-opus.mp4           "$X264" "$A"   "-c:a libopus -b:a 128k" "$FS"
make b-h264-flac.mp4           "$X264" "$A"   "-c:a flac -strict -2" "$FS"
make b-h264-ac3.mp4            "$X264" "$A"   "-c:a ac3 -b:a 384k" "$FS"
make b-h264-eac3.mp4           "$X264" "$A"   "-c:a eac3 -b:a 384k" "$FS"
make b-h264-aac51.mp4          "$X264" "$AC6" "-c:a aac -b:a 384k" "$FS"
# Group C: the common Matroska (MKV) shapes in a home library.
make c-h264-aac.mkv            "$X264"   "$A" "-c:a aac -b:a 128k" ""
make c-h264-ac3.mkv            "$X264"   "$A" "-c:a ac3 -b:a 384k" ""
make c-h264-dts.mkv            "$X264"   "$A" "-c:a dca -strict -2 -b:a 768k" ""
make c-h264-flac.mkv           "$X264"   "$A" "-c:a flac" ""
make c-hevc-10bit-eac3.mkv     "$X26510" "$A" "-c:a eac3 -b:a 384k" ""
make c-hevc-10bit-truehd.mkv   "$X26510" "$AC6" "-c:a truehd -strict -2" ""
make c-vp9-opus.mkv            "$VP9"    "$A" "-c:a libopus -b:a 128k" ""
make c-av1-opus.mkv            "$AV1"    "$A" "-c:a libopus -b:a 128k" ""
# Group D: WebM.
make d-vp8-vorbis.webm         "$VP8"   "$A" "-c:a vorbis -strict -2 -ac 2 -b:a 128k" ""
make d-vp9-opus.webm           "$VP9"   "$A" "-c:a libopus -b:a 128k" ""
make d-vp9-10bit-opus.webm     "$VP910" "$A" "-c:a libopus -b:a 128k" ""
make d-av1-opus.webm           "$AV1"   "$A" "-c:a libopus -b:a 128k" ""
# Group E: older containers.
make e-h264-aac.ts             "$X264" "$A" "-c:a aac -b:a 128k" ""
make e-mpeg2-ac3.ts            "$MP2"  "$A" "-c:a ac3 -b:a 384k" ""
make e-mpeg4asp-mp3.avi        "$MP4V" "$A" "-c:a libmp3lame -b:a 128k" ""
# Group F: fragmented MP4 played through Media Source Extensions (MSE). This is the remux path: video copied, not transcoded.
make f-h264-aac.fmp4.mp4       "$X264"   "$A" "-c:a aac -b:a 128k" "$FM"
make f-hevc-10bit-aac.fmp4.mp4 "$X26510" "$A" "-c:a aac -b:a 128k" "$FM"
make f-hevc-hdr10-aac.fmp4.mp4 "$HDR10"  "$A" "-c:a aac -b:a 128k" "$FM"
make f-vp9-aac.fmp4.mp4        "$VP9"    "$A" "-c:a aac -b:a 128k" "$FM"
make f-av1-aac.fmp4.mp4        "$AV1"    "$A" "-c:a aac -b:a 128k" "$FM"
make f-av1-10bit-aac.fmp4.mp4  "$AV110"  "$A" "-c:a aac -b:a 128k" "$FM"
