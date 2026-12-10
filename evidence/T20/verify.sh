#!/bin/sh
# Builds KnoblerKit + the T20 HebrewCorpusTests suite with swiftc (SwiftPM cannot run
# inside the agent sandbox; see evidence/T17/REPORT.md), then runs the corpus suite.
# Run from the repository root: sh evidence/T20/verify.sh
set -eu
OUT="${1:-${TMPDIR:-/tmp}/t20-verify}"
mkdir -p "$OUT/cache"
DEV=/Applications/Xcode-27.2.0.app/Contents/Developer
PLATFORM="$DEV/Platforms/MacOSX.platform/Developer"
FW="$PLATFORM/Library/Frameworks"
LIB="$PLATFORM/usr/lib"
PLUGIN="$DEV/Toolchains/XcodeDefault.xctoolchain/usr/lib/swift/host/plugins/testing"
SDK="$PLATFORM/SDKs/MacOSX.sdk"
COMMON="-swift-version 5 -sdk $SDK -module-cache-path $OUT/cache -I $OUT -L $OUT"
TESTING="-F $FW -L $LIB -plugin-path $PLUGIN -framework Testing"

swiftc $COMMON -module-name KnoblerKit -emit-library -emit-module -enable-testing \
  -emit-module-path "$OUT/KnoblerKit.swiftmodule" -o "$OUT/libKnoblerKit.dylib" \
  $(find apps/KnoblerKit/Sources/KnoblerKit -name '*.swift')
echo "build: KnoblerKit library (swift 5, -enable-testing) ok"

export DYLD_LIBRARY_PATH="$OUT:$LIB"
export DYLD_FRAMEWORK_PATH="$FW"

swiftc $COMMON $TESTING -parse-as-library -module-name HebrewCorpusTests -o "$OUT/HebrewCorpusTests" \
  apps/KnoblerKit/Tests/HebrewCorpusTests/HebrewCorpusTests.swift evidence/T20/HebrewCorpusRunner.swift \
  -lKnoblerKit
echo "build: HebrewCorpusTests binary ok"

"$OUT/HebrewCorpusTests"
