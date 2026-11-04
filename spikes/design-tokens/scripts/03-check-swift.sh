#!/bin/zsh
# Compile the generated Swift for macOS, iOS and tvOS, then run it on macOS and dump every value.
set -u
cd "$(dirname "$0")/.."
export DEVELOPER_DIR=/Applications/Xcode_26.1.1.app/Contents/Developer
export SWIFT_CACHE=$PWD/build/swift-cache CLANG_MODULE_CACHE_PATH=$PWD/build/swift-cache
mkdir -p build/swift build/swift-cache
G=build/generated/DSTokens.swift
for pair in "macosx arm64-apple-macos14" "iphoneos arm64-apple-ios17" "appletvos arm64-apple-tvos17"; do
  sdk=${pair% *}; tgt=${pair#* }
  if xcrun --sdk $sdk swiftc -typecheck -module-cache-path build/swift-cache -target $tgt -swift-version 6 $G 2>build/swift/$sdk.err; then echo "typecheck $sdk ($tgt) with Swift 6 mode: OK"; else echo "typecheck $sdk: FAIL"; head -20 build/swift/$sdk.err; fi
done
cat > build/swift/main.swift <<'S'
import SwiftUI
import AppKit
func c(_ x: Color) -> String { let n = NSColor(x).usingColorSpace(.sRGB)!; return String(format: "%02x%02x%02x/%.2f", Int((n.redComponent*255).rounded()), Int((n.greenComponent*255).rounded()), Int((n.blueComponent*255).rounded()), n.alphaComponent) }
for form in DSForm.allCases { for theme in DSTheme.allCases { for motion in DSMotion.allCases {
  guard DSTokens.isAllowed(theme: theme, form: form) else { continue }
  let t = DSTokens(form: form, theme: theme, motion: motion)
  print("\(form.rawValue)|\(theme.rawValue)|\(motion.rawValue) colorSurfaceRaised=\(c(t.colorSurfaceRaised)) colorScrim=\(c(t.colorScrim)) focusRingWidth=\(t.focusRingWidth) focusScale=\(t.focusScale) sizeTypeBody=\(t.sizeTypeBody) sizeHitMin=\(t.sizeHitMin) motionRailDistance=\(t.motionRailDistance) motionFocusEnter=\(t.motionFocusEnter.duration) posterCardGap=\(t.posterCardGap)")
}}}
S
xcrun --sdk macosx swiftc -module-cache-path build/swift-cache -target arm64-apple-macos14 -parse-as-library -o /dev/null -typecheck $G >/dev/null 2>&1
xcrun --sdk macosx swiftc -module-cache-path build/swift-cache -target arm64-apple-macos14 $G build/swift/main.swift -o build/swift/check 2>&1 | head -20
build/swift/check > build/swift/dump.txt && wc -l build/swift/dump.txt
