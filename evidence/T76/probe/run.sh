#!/bin/sh
# Builds KnoblerKit and the T76 Terminal sources with swiftc (no SwiftPM) and runs probe/main.swift.
# Usage: evidence/T76/probe/run.sh [OUT_DIR]   (KNOBLERD_BIN=/path/to/knoblerd adds the real-daemon section)
set -eu
ROOT=$(cd "$(dirname "$0")/../../.." && pwd)
OUT=${1:-${TMPDIR:-/tmp}/t76-probe}
mkdir -p "$OUT"
KIT_SRC=$(find "$ROOT/apps/KnoblerKit/Sources/KnoblerKit" -name '*.swift')
swiftc -module-name KnoblerKit -emit-module -emit-library -parse-as-library -o "$OUT/libKnoblerKit.dylib" \
  -emit-module-path "$OUT/KnoblerKit.swiftmodule" $KIT_SRC
# MacChannel (paired transport) is compiled too so KCPPhoneTransport's MacRefusal exists for TerminalCopy.
swiftc -disable-sandbox -parse-as-library -I "$OUT" -L "$OUT" -lKnoblerKit -Xlinker -rpath -Xlinker "$OUT" \
  -o "$OUT/probe" "$ROOT"/apps/ios/Features/Terminal/*.swift "$ROOT"/apps/ios/Features/Pairing/*.swift \
  "$ROOT/evidence/T76/probe/main.swift"
"$OUT/probe"
