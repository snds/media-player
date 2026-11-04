#!/bin/zsh
# Runs every native scenario against one server on this Mac. Writes results/native*.txt.
set -uo pipefail
cd "$(dirname "$0")/.."
B=target/release; T=build/ticket.json; OUT=results/native.jsonl; rm -f $T; : > $OUT
$B/iroh-server $T 900 > results/native-server.txt 2>&1 &
S=$!
trap "kill $S 2>/dev/null" EXIT
for i in {1..100}; do [[ -f $T ]] && grep -q SERVER-READY results/native-server.txt && break; perl -e 'select(undef,undef,undef,0.2)'; done
run() { # label prefix... opts
  local opts=$1; shift
  print -r -- "--- $opts" >&2
  "$@" $B/iroh-client $T "$opts" >> $OUT 2>> results/native-client-stderr.txt || echo "{\"failed\":$opts}" >> $OUT
}
: > results/native-client-stderr.txt
for i in 1 2 3 4 5; do
  run "{\"label\":\"direct-$i\",\"wait_direct_secs\":15,\"pings\":20,\"download_mb\":[256]}"
done
for i in 1 2 3; do
  run "{\"label\":\"ip-only-no-internet-services-$i\",\"ip_only\":true,\"wait_direct_secs\":5,\"pings\":20,\"download_mb\":[64]}"
done
for i in 1 2 3; do
  run "{\"label\":\"by-id-lookup-$i\",\"by_id\":true,\"wait_direct_secs\":15,\"pings\":10}"
done
for i in 1 2 3 4 5; do
  run "{\"label\":\"relay-only-$i\",\"relay_only\":true,\"pings\":20,\"download_mb\":[4]}"
done
for i in 1 2 3; do
  run "{\"label\":\"udp-blocked-$i\",\"wait_direct_secs\":20,\"pings\":20,\"download_mb\":[4]}" sandbox-exec -f scripts/block-udp.sb
done
