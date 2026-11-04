#!/bin/zsh
# netdev 0.46.3 and netwatch 0.19.3 have no tvOS code. This copies them to build/patched and treats tvOS like iOS. Spike use only.
set -euo pipefail
cd "$(dirname "$0")/.."
for pair in netdev-0.46.3:netdev netwatch-0.19.3:netwatch; do
  SRC=$(ls -d build/cargo/registry/src/*/${pair%%:*}); D=build/patched/${pair##*:}
  rm -rf $D; mkdir -p build/patched; cp -R $SRC $D; chmod -R u+w $D
  grep -rlE 'target_os = "ios"' $D/src $D/Cargo.toml $D/build.rs | while read f; do
    perl -pi -e 's/target_os = "ios"/target_os = "ios", target_os = "tvos"/g; s/cfg\(target_os = "ios", target_os = "tvos"\)/cfg(any(target_os = "ios", target_os = "tvos"))/g; s/cfg_attr\(target_os = "ios", target_os = "tvos",/cfg_attr(any(target_os = "ios", target_os = "tvos"),/g' $f
  done
done
# netwatch also picks its platform module from lists that name "macos" but not "ios".
for f in build/patched/netwatch/src/interfaces.rs build/patched/netwatch/src/netmon.rs build/patched/netwatch/src/netmon/actor.rs; do
  perl -pi -e 's/target_os = "macos"(?!, target_os = "tvos")/target_os = "macos", target_os = "tvos"/g unless /target_os = "tvos"/' $f
done
