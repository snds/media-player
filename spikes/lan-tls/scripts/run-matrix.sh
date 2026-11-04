#!/bin/zsh
# usage: run-matrix.sh <ios-udid> <tvos-udid>. Full matrix on throwaway simulators: before and after installing the local CA.
set -uo pipefail
cd "$(dirname "$0")/.."
export DEVELOPER_DIR=${DEVELOPER_DIR:-/Applications/Xcode_26.1.1.app/Contents/Developer}
IOS=$1; TV=$2
VARIANTS=(default local media arbitrary exception)
./scripts/run-macos.sh
./scripts/run-sim.sh ios $IOS noca $VARIANTS
./scripts/run-sim.sh tvos $TV noca $VARIANTS
xcrun simctl keychain $IOS add-root-cert build/certs/ca.pem; echo "ios add-root-cert exit $?"
xcrun simctl keychain $TV add-root-cert build/certs/ca.pem; echo "tvos add-root-cert exit $?"
./scripts/run-sim.sh ios $IOS ca $VARIANTS
./scripts/run-sim.sh tvos $TV ca $VARIANTS
