#!/bin/zsh
# Compares what each surface drew from its own binding's types, phase by phase.
set -uo pipefail
source "$(dirname "$0")/common.sh"
cd "$SPIKE/results"
OUT=compare.txt; : > $OUT
for f in macos tvos ios browser android-tv; do
  [[ -f $f.txt ]] || { echo "$f: no log" | tee -a $OUT; continue; }
  grep -E '^RENDER ' $f.txt > render-$f.txt
  grep -E '^DIGEST ' $f.txt > digests-$f.txt
  echo "$f: $(wc -l < render-$f.txt | tr -d ' ') render lines, sha $(shasum -a 256 render-$f.txt | cut -c1-16), digests sha $(shasum -a 256 digests-$f.txt | cut -c1-16), $(grep -c 'CHECK PASS' $f.txt) pass, $(grep -c 'CHECK FAIL' $f.txt) fail" | tee -a $OUT
done
n=$(cat render-*.txt | wc -l); [[ $n -gt 0 ]] || exit 1
u=$(shasum -a 256 render-*.txt | cut -d' ' -f1 | sort -u | wc -l | tr -d ' ')
d=$(shasum -a 256 digests-*.txt | cut -d' ' -f1 | sort -u | wc -l | tr -d ' ')
echo "distinct render files: $u (1 means identical); distinct digest files: $d (1 means identical)" | tee -a $OUT
cat digests-macos.txt | tee -a $OUT
