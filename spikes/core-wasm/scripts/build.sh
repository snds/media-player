#!/bin/zsh
# Builds every form and flavour. Usage: scripts/build.sh [form ...]
# Output: build/out/<form>-<flavour>/{core.wasm,core.js} and results/sizes.tsv
set -e
cd "${0:A:h}/.."
S=$PWD
export RUSTUP_HOME=$S/build/rustup CARGO_HOME=$S/build/cargo RUSTUP_TOOLCHAIN=1.99.0 PATH=$HOME/.cargo/bin:$S/build/tools/bin:$PATH
TGT=wasm32-unknown-unknown
# sqlite-wasm-rs in the full form compiles C and Apple clang has no wasm backend.
W=(build/dl/wasi-sdk/*/bin/clang(N)); [[ -n $W ]] && export CC_wasm32_unknown_unknown=$S/$W[1]
one() { # form flavour
  local form=$1 fl=$2 out=build/out/$1-$2 td=$S/build/t/$1-$2 features profile=release
  mkdir -p $out
  local -a extra; extra=()
  local rf=""; local boot=""
  case $fl in
    default)  ;;
    z)        profile=release-z; rf="-C target-cpu=mvp" ;;
    o3)       profile=release-3; rf="-C target-cpu=mvp" ;;
    # Rebuilds std without the newer features. Nightly flag on a stable compiler, spike only.
    m76)      boot=1; extra=(-Zbuild-std=std,panic_abort); rf="-C target-cpu=mvp -C target-feature=+mutable-globals,+sign-ext,+nontrapping-fptoint,+bulk-memory" ;;
    mvp)      boot=1; extra=(-Zbuild-std=std,panic_abort); rf="-C target-cpu=mvp" ;;
    mvponly)  rf="-C target-cpu=mvp" ;;
  esac
  case $form in decision) features=decision-only ;; tvlite) features=tv-lite ;; full) features=full ;; esac
  RUSTC_BOOTSTRAP=$boot RUSTFLAGS="$rf" CARGO_TARGET_DIR=$td cargo build --quiet --profile $profile --target $TGT --no-default-features --features $features $extra 2>&1 | grep -v '^warning' | tail -20 || true
  cp $td/$TGT/$profile/core_wasm_spike.wasm $out/raw.wasm
  # no-modules: Samsung lists ES modules only as "partially" supported.
  wasm-bindgen --target no-modules --no-typescript --out-dir $out --out-name core $out/raw.wasm
  mv $out/core_bg.wasm $out/bindgen.wasm
  # Tell wasm-opt exactly what this flavour allows, so it can neither reject nor introduce anything else.
  local -a wf
  case $fl in
    m76|mvponly|z|o3) wf=(--enable-mutable-globals --enable-sign-ext --enable-nontrapping-float-to-int --enable-bulk-memory --enable-bulk-memory-opt) ;;
    mvp) wf=(--mvp-features) ;;
    *)   wf=(--enable-mutable-globals --enable-sign-ext --enable-nontrapping-float-to-int --enable-bulk-memory --enable-bulk-memory-opt --enable-multivalue --enable-reference-types --enable-call-indirect-overlong) ;;
  esac
  local lvl=-Os; [[ $fl == z ]] && lvl=-Oz; [[ $fl == o3 ]] && lvl=-O3
  wasm-opt $lvl --strip-debug --strip-producers $wf $out/bindgen.wasm -o $out/core.wasm
  local rawsz=$(stat -f%z $out/raw.wasm) sz=$(stat -f%z $out/core.wasm) gz=$(gzip -9c $out/core.wasm | wc -c | tr -d ' ') js=$(stat -f%z $out/core.js) jsgz=$(gzip -9c $out/core.js | wc -c | tr -d ' ')
  local br=$(node -e "const z=require('zlib'),f=require('fs');process.stdout.write(String(z.brotliCompressSync(f.readFileSync('$out/core.wasm')).length))")
  print -r -- "$form\t$fl\t$rawsz\t$sz\t$gz\t$br\t$js\t$jsgz" | tee -a results/sizes.tsv
}
[[ -s results/sizes.tsv ]] || print -r -- "form\tflavour\tcargo_raw\twasm_opt_raw\twasm_opt_gzip\twasm_opt_brotli\tjs_glue\tjs_glue_gzip" > results/sizes.tsv
forms=(${@:-decision tvlite full})
[[ $# -eq 0 ]] && forms=(decision tvlite full)
for f in $forms; do for fl in ${=FLAVOURS:-default mvponly m76 mvp z o3}; do one $f $fl; done; done
