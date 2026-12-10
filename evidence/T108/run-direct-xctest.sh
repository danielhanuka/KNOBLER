#!/bin/bash
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
OUT="$ROOT/evidence/T108/.direct"
DEVELOPER_DIR=${DEVELOPER_DIR:-/Applications/Xcode-27.2.0.app/Contents/Developer}
MACOS_DEVELOPER="$DEVELOPER_DIR/Platforms/MacOSX.platform/Developer"
TOOLCHAIN="$DEVELOPER_DIR/Toolchains/XcodeDefault.xctoolchain/usr"
XCTEST="$MACOS_DEVELOPER/Library/Xcode/Agents/xctest"
: "${CARGO_TARGET_DIR:?Set CARGO_TARGET_DIR to a Cargo target containing debug/knoblerd}"
test -x "$CARGO_TARGET_DIR/debug/knoblerd"

mkdir -p "$OUT/tmp" "$OUT/KnoblerKitTests.xctest/Contents/MacOS"

swiftc -swift-version 5 -parse-as-library \
  -module-name KnoblerKit -enable-testing -emit-module -emit-library \
  -emit-module-path "$OUT/KnoblerKit.swiftmodule" \
  -o "$OUT/libKnoblerKit.dylib" \
  $(find "$ROOT/apps/KnoblerKit/Sources/KnoblerKit" -name '*.swift' -print | sort)

cat > "$OUT/KnoblerKitTests.xctest/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleExecutable</key><string>KnoblerKitTests</string>
  <key>CFBundleIdentifier</key><string>org.knobler.tests.T108</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>KnoblerKitTests</string>
  <key>CFBundlePackageType</key><string>BNDL</string>
  <key>CFBundleShortVersionString</key><string>1.0</string>
</dict></plist>
PLIST

swiftc -swift-version 5 -parse-as-library -emit-library \
  -module-name KnoblerKitTests \
  -I "$OUT" -I "$MACOS_DEVELOPER/usr/lib" \
  -F "$MACOS_DEVELOPER/Library/Frameworks" \
  -L "$OUT" -L "$MACOS_DEVELOPER/usr/lib" \
  -lKnoblerKit -lXCTestSwiftSupport -framework XCTest \
  -Xlinker -bundle \
  -Xlinker -rpath -Xlinker "$OUT" \
  -Xlinker -rpath -Xlinker "$MACOS_DEVELOPER/Library/Frameworks" \
  -Xlinker -rpath -Xlinker "$MACOS_DEVELOPER/usr/lib" \
  -o "$OUT/KnoblerKitTests.xctest/Contents/MacOS/KnoblerKitTests" \
  "$ROOT/apps/KnoblerKit/Tests/KnoblerKitTests/ScriptedProjectFlowTests.swift" \
  "$ROOT/apps/KnoblerKit/Tests/KnoblerKitTests/RealDaemonProjectTests.swift"

for run in $(seq 1 "${TEST_RUNS:-1}"); do
  echo "=== T108 direct XCTest run $run ==="
  KNOBLER_TEST_TMP="${KNOBLER_TEST_TMP:-$OUT/tmp}" "$XCTEST" "$OUT/KnoblerKitTests.xctest"
done
