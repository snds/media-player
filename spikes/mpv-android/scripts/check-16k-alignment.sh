#!/bin/zsh
# usage: check-16k-alignment.sh - checks the libraries inside the built APKs, not the build folder, because the APK is what ships.
# For each .so: every LOAD segment must be aligned to at least 16384, with offset and address agreeing modulo 16384.
# In the APK: stored uncompressed, starting on a 16384 boundary. Exits 1 if anything fails. Needs ANDROID_HOME.
set -uo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD; TC=$ANDROID_HOME/ndk/30.0.16248370/toolchains/llvm/prebuilt/darwin-x86_64/bin; BAD=0
R=$ROOT/results/arm64-v8a-16k; mkdir -p $R
{
for T in arm64-v8a armeabi-v7a; do
  F=$ROOT/android/app/build/outputs/apk/release/app-$T-release.apk; O=$ROOT/build/apk-libs/$T
  rm -rf $O; mkdir -p $O; unzip -q -o -j $F "lib/$T/*.so" -d $O
  echo "# $T  $(ls $O | wc -l | tr -d ' ') libraries in the APK"
  for f in $O/*.so; do
    n=${f:t}; res=PASS; aligns=""
    while read -r off vaddr al; do
      aligns+=" $al"
      (( al < 16384 )) && res=FAIL
      (( (off - vaddr) % 16384 != 0 )) && res=FAIL
    done < <($TC/llvm-readelf -lW $f | awk '$1=="LOAD"{print $2, $3, $NF}')
    [[ -z $aligns ]] && res=FAIL
    z=$(/usr/bin/python3 -I -c '
import struct,sys,zipfile
z=zipfile.ZipFile(sys.argv[1]); i=z.getinfo(sys.argv[2]); f=open(sys.argv[1],"rb"); f.seek(i.header_offset)
h=f.read(30); o=i.header_offset+30+struct.unpack("<H",h[26:28])[0]+struct.unpack("<H",h[28:30])[0]
print(o, o%16384, i.compress_type)' $F lib/$T/$n)
    read -r zo zm zc <<< $z
    (( zm != 0 || zc != 0 )) && res=FAIL
    [[ $res == FAIL ]] && BAD=1
    printf '%-4s %-18s LOAD_align=%s apk_offset=%s offset_mod_16384=%s compression=%s\n' $res $n "$(print -r -- $aligns | tr ' ' '\n' | grep . | sort -u | tr '\n' ' ')" $zo $zm $zc
  done
  $ANDROID_HOME/build-tools/37.0.0/zipalign -c -P 16 -v 4 $F | grep -E 'Verification' | sed 's/^/zipalign -c -P 16: /'
done
echo "overall: $([[ $BAD == 0 ]] && echo PASS || echo FAIL)"
} | tee $R/alignment.txt
exit $BAD
