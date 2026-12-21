#!/usr/bin/env bash
# Type-checks the generated TypeScript strictly, then runs the smoke script through the
# generated CoreClient and the WebAssembly build. Run generate-bindings.sh first.
set -euo pipefail
cd "$(dirname "$0")/../.."
B=target/smoke/ts; rm -rf "$B"; mkdir -p "$B"
TS=build-tools/ts
[[ -x $TS/node_modules/.bin/tsc ]] || (mkdir -p "$TS" && cd "$TS" && npm install --ignore-scripts --no-audit --no-fund --silent typescript@5.9.3)
"$TS/node_modules/.bin/tsc" --strict --target es2022 --module commonjs --moduleResolution node10 --ignoreDeprecations 5.0 --skipLibCheck --lib es2022,dom --outDir "$B" scripts/smoke/smoke.ts scripts/smoke/adapters.ts
node "$B/scripts/smoke/smoke.js" "$PWD/generated/wasm/core_wasm.js"
