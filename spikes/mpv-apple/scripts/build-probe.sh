#!/bin/zsh
# Compiles the probe for one simulator against the re-linked dynamic frameworks. Usage: build-probe.sh ios-sim|tvos-sim
set -euo pipefail
cd "$(dirname "$0")/.."
export DEVELOPER_DIR=${DEVELOPER_DIR:-/Applications/Xcode_26.1.1.app/Contents/Developer}
P=$1
case $P in
  ios-sim) SDK=iphonesimulator; T=arm64-apple-ios15.0-simulator ;;
  tvos-sim) SDK=appletvsimulator; T=arm64-apple-tvos15.0-simulator ;;
  *) echo "unknown platform"; exit 2 ;;
esac
D=$PWD/build/dyn/$P
mkdir -p build/probe
xcrun --sdk $SDK clang -fobjc-arc -O1 -target $T -F "$D" -I "$D/Libmpv.framework/Headers" \
  -DGLES_SILENCE_DEPRECATION -Wno-deprecated-declarations probe/mpv_probe.m -o build/probe/mpv_probe-$P \
  -framework Libmpv -framework Libavcodec \
  -framework Foundation -framework QuartzCore -framework Metal -framework OpenGLES \
  -Wl,-rpath,"$D"
echo "built build/probe/mpv_probe-$P"
xcrun otool -L build/probe/mpv_probe-$P | grep -E "Libmpv|Libavcodec"
