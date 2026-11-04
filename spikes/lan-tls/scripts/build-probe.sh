#!/bin/zsh
# usage: build-probe.sh ios|tvos|macos <variant>. Builds a bundle whose Info.plist has one App Transport Security setting.
set -euo pipefail
cd "$(dirname "$0")/.."
export DEVELOPER_DIR=${DEVELOPER_DIR:-/Applications/Xcode_26.1.1.app/Contents/Developer}
P=$1; V=$2; NAME=${3:-unused.local}
case $V in
  default)   ATS="" ;;
  local)     ATS="<key>NSAppTransportSecurity</key><dict><key>NSAllowsLocalNetworking</key><true/></dict>" ;;
  media)     ATS="<key>NSAppTransportSecurity</key><dict><key>NSAllowsArbitraryLoadsForMedia</key><true/></dict>" ;;
  arbitrary) ATS="<key>NSAppTransportSecurity</key><dict><key>NSAllowsArbitraryLoads</key><true/></dict>" ;;
  exception) ATS="<key>NSAppTransportSecurity</key><dict><key>NSExceptionDomains</key><dict><key>$NAME</key><dict><key>NSExceptionAllowsInsecureHTTPLoads</key><true/></dict></dict></dict>" ;;
  *) exit 2 ;;
esac
case $P in
  ios)   SDKN=iphonesimulator;  TRIPLE=arm64-apple-ios26.0-simulator;  FAMILY="<key>UIDeviceFamily</key><array><integer>1</integer></array>" ; MAINF=apple/AppMain.swift ;;
  tvos)  SDKN=appletvsimulator; TRIPLE=arm64-apple-tvos26.0-simulator; FAMILY="<key>UIDeviceFamily</key><array><integer>3</integer></array>" ; MAINF=apple/AppMain.swift ;;
  macos) SDKN=macosx;           TRIPLE=arm64-apple-macos15.0; FAMILY=""; MAINF=apple/CliMain.swift ;;
  *) exit 2 ;;
esac
APP=build/$P/$V/Probe.app
BIN=$APP/Probe; PL=$APP/Info.plist
[[ $P == macos ]] && { BIN=$APP/Contents/MacOS/Probe; PL=$APP/Contents/Info.plist; }
mkdir -p ${BIN:h}
cat > $PL <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>design.snds.spike.lantls.$V</string>
<key>CFBundleExecutable</key><string>Probe</string>
<key>CFBundleName</key><string>Probe</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>1</string>
<key>CFBundleShortVersionString</key><string>0.0.1</string>
$FAMILY
<key>UILaunchScreen</key><dict/>
<key>UIApplicationSceneManifest</key><dict><key>UIApplicationSupportsMultipleScenes</key><false/></dict>
$ATS
</dict></plist>
PLIST
SDK=$(xcrun --sdk $SDKN --show-sdk-path)
xcrun swiftc -O -swift-version 5 -sdk "$SDK" -target $TRIPLE -parse-as-library apple/Probe.swift $MAINF -o $BIN
codesign -f -s - $APP >/dev/null 2>&1
echo built $APP
