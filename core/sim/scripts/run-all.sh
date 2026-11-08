#!/usr/bin/env bash
# Reruns the matrix and overwrites sim/results/. The SQLite and key-value runs take the longest.
set -euo pipefail
cd "$(dirname "$0")/../.."
R=sim/results
mkdir -p "$R"
cargo build -q --release -p core-sim
SIM=target/release/core-sim
{ rustc --version; cargo --version; uname -sm; } > "$R/environment.txt"
"$SIM" attacks | tee "$R/attacks.txt" | tail -1
"$SIM" matrix --runs 10000 > "$R/matrix-10000.txt"
SHIPPED=$(grep -oE '"p[0-9]+[a-z0-9-]*"' sim/src/scenario.rs | tr -d '"' | sort -u | paste -sd, -)
"$SIM" matrix --runs 10000 --only "$SHIPPED" --store sqlite > "$R/matrix-sqlite-10000.txt"
"$SIM" matrix --runs 10000 --only "$SHIPPED" --store kv > "$R/matrix-kv-10000.txt"
"$SIM" matrix --runs 100000 --only a1-plan-no-reset,a2-plan-with-reset,f1-observed-reset,p1-shipped-10min,p3-shipped-future-1y > "$R/soak-100000.txt"
python3 sim/scripts/compare-with-spike.py > "$R/compare-with-spike.txt" && tail -1 "$R/compare-with-spike.txt"
