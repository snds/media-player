#!/bin/zsh
# Compares dovi_tool's two ways of taking FEL metadata to profile 8.1. Evidence for SRV-005 and SRV-250.
# Works on one upstream metadata sample repeated, so it shows what the bytes do. It can't show which looks right.
# Needs: ./generate.py DV-P7-FEL-PLUMB, and dovi_tool from ../server-media/scripts/get-dv-tools.sh (test-only, DR-51).
set -euo pipefail
cd "$(dirname "$0")"
D=$PWD/../server-media/build/tools/dovi_tool-src/target/release/dovi_tool
T=$PWD/../server-media/build/tools/dovi_tool-src/assets/tests
P=$PWD/build/_work/fel_p7.hevc
W=$PWD/build/_work/modes; mkdir -p $W
echo '{"mode":1}' > $W/m1.json; echo '{"mode":2}' > $W/m2.json; echo '{"mode":5}' > $W/m5.json
for m in 2 5; do
  $D -m $m convert --discard $P -o $W/conv$m.hevc >/dev/null 2>&1
  $D extract-rpu -i $W/conv$m.hevc -o $W/conv$m.bin >/dev/null 2>&1
done
$D editor -i $T/fel_orig.bin -j $W/m1.json -o $W/chain1.bin >/dev/null 2>&1
$D editor -i $W/chain1.bin -j $W/m2.json -o $W/chain.bin >/dev/null 2>&1
$D editor -i $T/fel_orig.bin -j $W/m5.json -o $W/editor5.bin >/dev/null 2>&1
python3 -I - "$D" "$T" "$W" <<'PY'
import json, subprocess, sys
d, t, w = sys.argv[1:]
def show(label, path):
    o = subprocess.run([d, "info", "-i", path, "-f", "0"], capture_output=True, text=True).stdout
    j = json.loads(o[o.index("{"):])
    curves = [(c["mapping_idc"], len(c["pivots"])) for c in j["rpu_data_mapping"]["curves"]]
    print(f"{label}: profile {j['dovi_profile']}, EL type {j.get('el_type')}, curves {curves}")
show("source sample (FEL)", f"{t}/fel_orig.bin")
show("convert -m 2", f"{w}/conv2.bin")
show("convert -m 5", f"{w}/conv5.bin")
show("editor mode 1 then mode 2 (upstream's chain)", f"{w}/chain.bin")
show("editor mode 5", f"{w}/editor5.bin")
rd = lambda p: open(p, "rb").read()
chain = rd(f"{w}/chain.bin"); up = rd(f"{t}/fel_to_81.bin"); c5 = rd(f"{w}/conv5.bin")
n = len(c5) // len(chain)
print("chain equals upstream's fel_to_81.bin:", chain == up)
print(f"convert -m 5 equals the chain on all {n} frames:", c5 == chain * n)
print("editor mode 5 changed the input:", rd(f"{w}/editor5.bin") != rd(f"{t}/fel_orig.bin"))
PY
