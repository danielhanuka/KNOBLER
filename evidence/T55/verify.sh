#!/bin/sh
# Builds KnoblerKit + KnoblerMac with swiftc (SwiftPM cannot run inside the agent sandbox, see
# evidence/T17/REPORT.md), then runs the T55 tests and the existing Mac tests. Run from the repo root.
set -eu
OUT="${1:-${TMPDIR:-/tmp}/t55-verify}"
mkdir -p "$OUT/cache"
CLT=/Library/Developer/CommandLineTools
FW=$CLT/Library/Developer/Frameworks
LIB=$CLT/Library/Developer/usr/lib
COMMON="-swift-version 5 -module-cache-path $OUT/cache -I $OUT -L $OUT"
TESTING="-F $FW -L $LIB -plugin-path $CLT/usr/lib/swift/host/plugins/testing -framework Testing"
for mod in KnoblerKit KnoblerMac; do
  if [ $mod = KnoblerKit ]; then src=apps/KnoblerKit/Sources/KnoblerKit; deps=; else src=apps/mac/Features; deps=-lKnoblerKit; fi
  swiftc $COMMON -module-name $mod -emit-library -emit-module -enable-testing \
    -emit-module-path "$OUT/$mod.swiftmodule" -o "$OUT/lib$mod.dylib" $(find $src -name '*.swift') $deps
done
echo "build swift5: ok"
swiftc -swift-version 6 -module-cache-path "$OUT/cache" -I "$OUT" -module-name KnoblerMac -typecheck $(find apps/mac/Features -name '*.swift')
echo "typecheck swift6: ok"
export DYLD_LIBRARY_PATH="$OUT:$LIB" DYLD_FRAMEWORK_PATH="$FW"
swiftc $COMMON $TESTING -parse-as-library -module-name PreviewFeatureTests -o "$OUT/PreviewFeatureTests" \
  evidence/T55/PreviewFeatureTests.swift evidence/T55/PreviewEndToEndTests.swift \
  evidence/T55/PreviewTestRunner.swift -lKnoblerKit -lKnoblerMac
"$OUT/PreviewFeatureTests"
swiftc $COMMON $TESTING -parse-as-library -module-name KnoblerMacTests -o "$OUT/KnoblerMacTests" \
  apps/mac/Tests/KnoblerMacTests/*.swift evidence/T55/PreviewTestRunner.swift -lKnoblerKit -lKnoblerMac
"$OUT/KnoblerMacTests"
