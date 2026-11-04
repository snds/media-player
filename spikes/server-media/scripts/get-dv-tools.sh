#!/bin/zsh
# Fetches the Dolby Vision test tools allowed by DR-51 into the ignored build folder. Test-only: nothing here is linked or shipped.
# dovi_tool 2.3.4 (MIT), built from the release tarball. Its --version prints this repo's commit, because its build reads git from the parent folder.
# MKVToolNix 103.0 (GPL-2.0-or-later), from the official Mac image. Mounting the image doesn't work inside the sandbox.
set -euo pipefail
cd "$(dirname "$0")/../build"
mkdir -p tools; cd tools

curl -sSL -m 120 -o dovi_tool-2.3.4.tar.gz https://github.com/quietvoid/dovi_tool/archive/refs/tags/2.3.4.tar.gz
echo "15b5cb68b3598e51ca968316443c9fb9597b6230e9d692cb4e641d54505a97ec  dovi_tool-2.3.4.tar.gz" | shasum -a 256 -c
mkdir -p dovi_tool-src
tar -xzf dovi_tool-2.3.4.tar.gz -C dovi_tool-src --strip-components=1
(cd dovi_tool-src && CARGO_HOME=$PWD/../cargo-home cargo build --release --locked)

D=MKVToolNix-103.0-1-arm64.dmg
curl -sS -m 300 -o $D https://mkvtoolnix.download/macos/releases/103.0/$D
echo "05670ef070783a4afa23b9a289373472ac168112c83926dae17e29ab32198501  $D" | shasum -a 256 -c
hdiutil attach -nobrowse -readonly -mountpoint "$PWD/mkv-mnt" $D >/dev/null
mkdir -p mkvtoolnix
cp -R mkv-mnt/MKVToolNix.app/Contents/MacOS mkvtoolnix/
hdiutil detach "$PWD/mkv-mnt" >/dev/null

dovi_tool-src/target/release/dovi_tool --help | head -1
mkvtoolnix/MacOS/mkvmerge --version
