#!/bin/zsh
# usage: make-test-media.sh FFMPEG_BIN - makes loops of the reference clips (stream copy only) and a styled ASS clip.
set -euo pipefail
cd "$(dirname "$0")/.."
FF=$1; R=../reference-media/build; O=build/media; mkdir -p $O
$FF -v error -y -stream_loop 4 -i $R/video/mpeg2.ts -c copy $O/mpeg2_10s.ts
$FF -v error -y -stream_loop 4 -i $R/subs/ass_font.mkv -map 0:v -map 0:a -map 0:s -map 0:t -c copy $O/ass_font_10s.mkv
cat > $O/styled.ass <<'ASS'
[Script Info]
ScriptType: v4.00+
PlayResX: 1280
PlayResY: 720

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: Default,Noto Sans,96,&H000000FF,&H000000FF,&H0000FF00,&H00000000,0,0,0,0,100,100,0,0,1,6,0,5,10,10,10,1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
Dialogue: 0,0:00:00.00,0:00:09.00,Default,,0,0,0,,{\frz20}Styled ASS
ASS
$FF -v error -y -i $O/ass_font_10s.mkv -i $O/styled.ass -map 0:v -map 0:a -map 1:s -map 0:t -c copy -metadata:s:s:0 title=styled $O/styled_10s.mkv
ls -l $O
# For Media3's FFmpeg audio renderer (AND-002 Android run).
$FF -v error -y -stream_loop 4 -i $R/audio/ac3.mkv -map 0:a -c copy $O/ac3_10s.mkv
$FF -v error -y -i $R/audio/truehd.mkv -map 0:a -c copy $O/truehd.mkv
ls -l $O
