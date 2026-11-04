#!/bin/zsh
# Reruns the whole spike. Needs network, Xcode 26.1.1, iOS and tvOS 26.1 simulators, Homebrew FFmpeg, and the reference clips.
set -euo pipefail
cd "$(dirname "$0")/.."
export DEVELOPER_DIR=${DEVELOPER_DIR:-/Applications/Xcode_26.1.1.app/Contents/Developer}
zsh scripts/fetch.sh | tee results/fetch.txt
python3 -I scripts/inspect-slices.py xcframeworks > results/slices.txt
python3 -I scripts/inspect-archives.py xcframeworks > results/archives.txt
zsh scripts/make-media.sh
for p in ios ios-sim tvos tvos-sim; do python3 -I scripts/relink-dynamic.py $p xcframeworks build/dyn | tee results/relink-$p.txt; done
zsh scripts/build-probe.sh ios-sim
zsh scripts/build-probe.sh tvos-sim
zsh scripts/run-playback.sh > results/playback.txt 2>&1
python3 -I scripts/make-project.py .
PROJECT=build/project/MpvSpike.xcodeproj
for L in iOS tvOS; do
  xcodebuild archive -project $PROJECT -scheme MpvSpike$L -configuration Release -destination "generic/platform=$L" \
    -archivePath $PWD/build/archives/$L.xcarchive -derivedDataPath $PWD/build/dd CODE_SIGNING_ALLOWED=NO > build/archive-$L.log 2>&1
done
for pair in "iOS iphoneos" "tvOS appletvos"; do
  L=${pair% *}; S=${pair#* }
  A=build/archives/$L.xcarchive/Products/Applications/MpvSpike$L.app
  python3 -I scripts/check-store.py $A $S > results/store-checks-$L.txt 2>&1
  python3 -I scripts/check-licence.py $A > results/licence-$L.txt 2>&1
done
echo "Done. Simulator app-bundle runs and intermediates cleanup are separate; see RESULT.md."
