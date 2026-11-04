#!/bin/zsh
# Reruns everything and overwrites results/. Needs only the Rust 1.99.0 toolchain.
set -e
setopt pipefail
cd "$(dirname "$0")/.."
export CARGO_HOME="$PWD/build/cargo-home"
export CARGO_NET_OFFLINE=true
mkdir -p results
{ rustc --version; cargo --version; uname -sm; } > results/environment.txt
cargo test --release 2>&1 | tee results/cargo-test.txt
./target/release/core-sync attacks | tee results/attacks.txt
./target/release/core-sync matrix --runs 10000 | tee results/matrix-10000.txt
./target/release/core-sync matrix --runs 100000 --only a1-plan-no-reset,a2-plan-with-reset,f1-observed-reset | tee results/soak-100000.txt
SEED=$(grep '^a2-plan-with-reset' results/matrix-10000.txt | tail -1 | sed -E 's/.*first_lost=Some\(([0-9]+)\).*/\1/')
./target/release/core-sync replay --config a2-plan-with-reset --seed "$SEED" > results/trace-a2-first-lost-seed.txt
echo "trace seed $SEED" | tee -a results/environment.txt
