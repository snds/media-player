#!/bin/zsh
# usage: build-apple.sh <rust-target> <sdk> <swift-triple>. Links the Swift hello with iroh and with the baseline, then reports sizes.
set -euo pipefail
cd "$(dirname "$0")/.."
export DEVELOPER_DIR=${DEVELOPER_DIR:-/Applications/Xcode_26.1.1.app/Contents/Developer}
RT=$1; SDKN=$2; TRIPLE=$3
SDK=$(xcrun --sdk $SDKN --show-sdk-path)
O=build/apple/$RT; mkdir -p $O
for v in iroh base $( [[ -d build/libs/$RT/slim ]] && echo slim ); do
  xcrun swiftc -O -swift-version 5 -sdk "$SDK" -target $TRIPLE -parse-as-library \
    -Xcc -fmodule-map-file=gen/remote_irohFFI.modulemap -Igen \
    gen/remote_iroh.swift apple/Hello.swift -Lbuild/libs/$RT/$v -lremote_iroh_static \
    -framework Network -framework SystemConfiguration -framework Security -framework CoreFoundation -lresolv -Xlinker -dead_strip -o $O/hello-$v 2>$O/link-$v.log
  cp $O/hello-$v $O/hello-$v.stripped; xcrun strip -x $O/hello-$v.stripped 2>/dev/null || true
  codesign -f -s - $O/hello-$v >/dev/null 2>&1 || true
done
xcrun swiftc -O -swift-version 5 -sdk "$SDK" -target $TRIPLE -parse-as-library apple/Baseline.swift -Xlinker -dead_strip -o $O/noffi
xcrun strip -x $O/noffi 2>/dev/null || true
i=$(stat -f %z $O/hello-iroh.stripped); b=$(stat -f %z $O/hello-base.stripped); n=$(stat -f %z $O/noffi)
gi=$(gzip -9c $O/hello-iroh.stripped | wc -c); gb=$(gzip -9c $O/hello-base.stripped | wc -c)
[[ -f $O/hello-slim.stripped ]] && echo "$RT slim-no-portmap $(stat -f %z $O/hello-slim.stripped) added-by-iroh $(( $(stat -f %z $O/hello-slim.stripped)-b ))"
echo "$RT with-iroh $i baseline-uniffi $b swift-only $n added-by-iroh $((i-b)) gzip-added $((gi-gb))"
