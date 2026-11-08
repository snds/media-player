#!/bin/zsh
# Reruns every check for the Dolby Vision Matroska stream (SRV-264). Nothing opens a window.
#
#   check-dv-matroska.sh tests                 the synthetic tests, with FFmpeg required
#   check-dv-matroska.sh plain-tests           the same for the plain copy with no rewrite (SRV-283)
#   check-dv-matroska.sh no-faults             no build of the server has the deliberate faults in it
#   check-dv-matroska.sh seeks <film>          24 seeks, HTTP behaviour, a real reader
#   check-dv-matroska.sh whole <film>          all of that, after the whole film compared over HTTP
#   check-dv-matroska.sh fault-picture <film>  a one-bit fault mid-film in the picture. Must fail
#   check-dv-matroska.sh fault-sound <film>    a one-bit fault mid-film in the sound. Must fail
#   check-dv-matroska.sh film-unchanged <film> <size> <sha256>
#
# The film is only read. The film's path never appears in the output, and nothing it writes outlives the
# run. A run needs the sandbox off, for VideoToolbox and for reading the film. The real reader is any
# FFmpeg with network, because our LGPL build has none: REAL_READER, /opt/homebrew/bin/ffmpeg by default.
set -euo pipefail
here="${0:A:h}"
server="${here:h}"
ffmpeg="$server/target/ffmpeg-lgpl/bin/ffmpeg"
export CARGO_HOME="$server/target/cargo-verify"
trap 'rm -rf "$CARGO_HOME"' EXIT
cd "$server"

run_film() {
  export F="$1"
  shift
  cargo build -p mp-transcode --locked --example dv_matroska_check
  local work; work="$(mktemp -d)/work"
  "$server/target/debug/examples/dv_matroska_check" check "$ffmpeg" "$F" "$work" "$@" 2>&1 \
    | perl -pe 's/\Q$ENV{F}\E/<file>/g'
}

must_fail() {
  # The run's status is what's wanted here, and the last word is what it printed.
  local log; log="$(mktemp)"
  run_film "$@" | tee "$log" || true
  grep -q '^FAILED' "$log" || { rm -f "$log"; echo "THE CHECK MISSED THE FAULT"; exit 1; }
  rm -f "$log"
  echo "As it should: the check caught the fault."
}

case "${1:-}" in
  tests)
    MP_REQUIRE_TRANSCODE=1 cargo test -p mp-transcode --locked --test dv_matroska --no-fail-fast -- --nocapture
    ;;
  plain-tests)
    # There's no real-film mode for the plain copy: no film here is plain with TrueHD, and none may be used.
    MP_REQUIRE_TRANSCODE=1 cargo test -p mp-transcode --locked --test plain_matroska --no-fail-fast -- --nocapture
    ;;
  no-faults)
    # With no dev-dependencies, which is what a shipped build is. The server has used this crate since
    # SRV-273, through mp-api, so this is the check that the faults don't come along with it.
    found="$(cargo tree --workspace --locked -e features,normal | grep -c rule-variants || true)"
    echo "rule-variants in normal builds of the workspace: $found"
    [[ "$found" == 0 ]]
    ;;
  seeks)
    run_film "$2" --seeks 24 --real-reader "${REAL_READER:-/opt/homebrew/bin/ffmpeg}"
    ;;
  whole)
    run_film "$2" --whole --seeks 24 --real-reader "${REAL_READER:-/opt/homebrew/bin/ffmpeg}"
    ;;
  fault-picture)
    export MP_DV_CHECK_WRONG=picture-mid-film
    must_fail "$2" --whole --seeks 0
    ;;
  fault-sound)
    export MP_DV_CHECK_WRONG=sound-mid-film
    must_fail "$2" --whole --seeks 0
    ;;
  film-unchanged)
    size="$(stat -f %z "$2")"
    sum="$(shasum -a 256 "$2" | cut -d' ' -f1)"
    echo "size $size, sha256 ${sum:0:8}...${sum: -4}"
    [[ "$size" == "$3" && "$sum" == "$4"* ]]
    ;;
  *)
    sed -n '2,11p' "$0"
    exit 2
    ;;
esac
