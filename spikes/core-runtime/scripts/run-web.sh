#!/bin/zsh
# Serves the page from the fake server and drives it in headless Chromium.
set -uo pipefail
source "$(dirname "$0")/common.sh"
cd "$SPIKE"; mkdir -p results
start_server
CHROMIUM=${CHROMIUM:-$(ls -d $HOME/Library/Caches/ms-playwright/chromium-*/chrome-mac*/*.app/Contents/MacOS/* 2>/dev/null | tail -1)}
(cd web && node drive.mjs "$CHROMIUM" http://127.0.0.1:$SERVER_PORT/ "$SPIKE/results")
grep -E 'CHECK|STALL|LOAD|SNAPSHOT|SPIKE-DONE|DIGEST Z|FOCUS|BANNER|BROWSER|ERROR' results/browser.txt | cut -c1-170
