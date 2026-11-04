#!/bin/zsh
# Runs the probe on this Mac: real frames through libmpv's software renderer. Not Android.
set -uo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD; P=$ROOT/build/host/prefix; R=$ROOT/results/host; M=$ROOT/build/media; S=$ROOT/build/host/stills; mkdir -p $S
clang -O2 -I$P/include harness/mpvprobe.c -L$P/lib -lmpv -Wl,-rpath,$P/lib -o build/host/mpvprobe 2>/dev/null
PR=$ROOT/build/host/mpvprobe
$PR $M/mpeg2_10s.ts $S/x play > $R/play-mpeg2.txt 2>&1; echo "mpeg2 rc=$?"
$PR $M/ass_font_10s.mkv $S/x play 1 > $R/play-ass_font.txt 2>&1; echo "ass_font rc=$?"
$PR $M/styled_10s.mkv $S/x play 1 > $R/play-styled.txt 2>&1; echo "styled rc=$?"
$PR $M/styled_10s.mkv $S/with still=1.0 1 > $R/still-with.txt 2>&1; echo "still with rc=$?"
$PR $M/styled_10s.mkv $S/without still=1.0 no > $R/still-without.txt 2>&1; echo "still without rc=$?"
scripts/ppm-diff.py $S/with.ppm $S/without.ppm > $R/styled-diff.txt
scripts/ppm2png.py $S/with.ppm $R/styled-with.png
for f in play-mpeg2 play-ass_font play-styled; do echo "$f: $(grep -E '^(video-codec|hwdec-current|current-tracks/sub/codec|FRAMES_RENDERED|DISTINCT_HASHES|RENDER_ERRORS|LOG_WARN|LOG_ERROR|END_ERROR_CODE)=' $R/$f.txt | tr '\n' ' ')"; done | tee $R/summary.txt
grep -h -E '^STILL_' $R/still-with.txt $R/still-without.txt | tee -a $R/summary.txt; cat $R/styled-diff.txt | tee -a $R/summary.txt
