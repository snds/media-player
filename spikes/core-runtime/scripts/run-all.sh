#!/bin/zsh
# Builds and runs every surface in one go against one fake server, then compares them.
set -uo pipefail
source "$(dirname "$0")/common.sh"
cd "$SPIKE"; mkdir -p build results
cargo test --lib 2>&1 | tail -2 | tee results/unit-tests.txt
./scripts/build-apple.sh 2>&1 | grep -v sysroot
./scripts/build-web.sh 2>&1 | tail -6
./scripts/build-android.sh 2>&1 | tail -6
start_server
for t in macos tvos ios; do echo "--- $t"; ./scripts/run-apple.sh $t; done
echo "--- browser"; ./scripts/run-web.sh
echo "--- android-tv"; ./scripts/run-android.sh
./scripts/compare.sh
