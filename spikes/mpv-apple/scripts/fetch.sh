#!/bin/zsh
# Downloads the pinned LGPL xcframeworks into downloads/, checks each SHA-256 against pins.tsv, and unpacks into xcframeworks/.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p downloads xcframeworks
while IFS=$'\t' read -r name url sum; do
  z=downloads/$name.xcframework.zip
  [[ -f $z ]] || curl -fsSL --retry 3 -m 900 "$url" -o "$z"
  got=$(shasum -a 256 "$z" | cut -d' ' -f1)
  [[ $got == "$sum" ]] || { echo "CHECKSUM MISMATCH $name $got"; exit 1; }
  [[ -d xcframeworks/$name.xcframework ]] || /usr/bin/ditto -x -k "$z" xcframeworks/
  echo "ok $name $(stat -f %z "$z") $got"
done < pins.tsv
