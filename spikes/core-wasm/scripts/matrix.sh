#!/bin/zsh
# Timing runs. Each run is a fresh process and a fresh profile. See RESULT.md for what these do not show.
cd "${0:A:h}/.."
B() { print -r -- $PWD/build/dl/chromium/$1/chrome-mac/Chromium.app/Contents/MacOS/Chromium; }
F=(--single-process --disable-breakpad)
R() { node scripts/serve-run.mjs "$@" 2>&1 | grep -v 'ps: ' ; }
# Rate 20 on the page never finished within 180 s on Chromium 76 (three of three timed out), so main stops at 10.
R floor-m79 $(B m79) 1,4,10,20 7 tvlite-mvponly worker $F
R floor-m79 $(B m79) 1,4,10 7 tvlite-mvponly main $F
R forms-m76 $(B m76) 1,10 5 decision-mvponly,tvlite-z,tvlite-m76,tvlite-o3,full-mvponly worker,main $F
# Worst-case bracket: V8 does all compiling on the throttled thread.
R onecore-m76 $(B m76) 1,4,10 5 tvlite-mvponly,decision-mvponly main $F --js-flags=--single-threaded
R onecore-m79 $(B m79) 1,4,10 5 tvlite-mvponly main $F --js-flags=--single-threaded
# Optimising compiler only, in case a TV engine ships without the baseline compiler.
R noliftoff-m76 $(B m76) 1,10 3 tvlite-mvponly main $F --no-liftoff
# Rosetta cost: the same Chromium 94, Intel under Rosetta against Arm native.
R rosetta-m94x $(B m94) 1 7 tvlite-mvponly worker,main $F
R rosetta-m94a $(B m94arm) 1 7 tvlite-mvponly worker,main $F
R rosetta-m94x1 $(B m94) 1 5 tvlite-mvponly main $F --js-flags=--single-threaded
R rosetta-m94a1 $(B m94arm) 1 5 tvlite-mvponly main $F --js-flags=--single-threaded
# Modern control, Arm native.
R modern ~/Library/Caches/ms-playwright/chromium_headless_shell-1234/chrome-headless-shell-mac-arm64/chrome-headless-shell 1 3 tvlite-default,tvlite-mvponly,full-default,full-mvponly worker --single-process --disable-breakpad
print ALLDONE
