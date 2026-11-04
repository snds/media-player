#!/bin/zsh
# SRV-001: builds a 50k-file fixture, scans it on efficiency cores with 4 workers, then measures.
set -uo pipefail
cd "$(dirname "$0")/.."
B=target/release/server_media_spike
F=${FFPROBE:-$PWD/build/ffmpeg/bin/ffprobe}
rm -rf build/library build/scan.db build/scan.db-wal build/scan.db-shm
$B fixture build/templates build/library ${1:-50000}
$F -version | head -1
echo "--- first scan (background QoS: efficiency cores, 4 workers)"
taskpolicy -b $B scan build/library build/scan.db 4 $F
$B seed build/scan.db
echo "--- home queries, background QoS"
taskpolicy -b $B query build/scan.db 1000
echo "--- rescan with nothing changed"
taskpolicy -b $B scan build/library build/scan.db 4 $F
echo "--- query plans"
sqlite3 build/scan.db "EXPLAIN QUERY PLAN SELECT i.id FROM items i WHERE i.kind='movie' ORDER BY i.added_at DESC, i.id DESC LIMIT 20;"
