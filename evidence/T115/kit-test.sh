#!/bin/sh
# KnoblerKit XCTest run with swiftc, for sandboxes where SwiftPM cannot write (same reason as evidence/T95/swiftc-test.sh).
# Run from the repository root: KNOBLERD_BIN=/path/to/knoblerd sh evidence/T115/kit-test.sh [Class[/test]]
set -eu
ROOT=$PWD
O=$(mktemp -d "${TMPDIR:-/tmp}/t115-kit.XXXXXX")
DEV=$(xcode-select -p)
PLAT=$DEV/Platforms/MacOSX.platform/Developer
sc() { swiftc -swift-version 5 -target arm64-apple-macosx14.0 -module-cache-path "$O/mc" -I "$O" "$@"; }
sc -parse-as-library -emit-library -static -enable-testing -emit-module -module-name KnoblerKit \
  -emit-module-path "$O/KnoblerKit.swiftmodule" -o "$O/libKnoblerKit.a" $(find apps/KnoblerKit/Sources/KnoblerKit -name '*.swift')
cat > "$O/main.swift" <<'EOS'
import Foundation
import XCTest
let only = CommandLine.arguments.dropFirst().first
let suite = only.map { XCTestSuite(forTestCaseWithName: $0) } ?? XCTestSuite.default
suite.run()
exit((suite.testRun?.totalFailureCount ?? 1) == 0 ? 0 : 1)
EOS
sc -o "$O/tests" "$O/main.swift" $(find apps/KnoblerKit/Tests/KnoblerKitTests apps/KnoblerKit/Tests/HebrewCorpusTests -name '*.swift') \
  -F "$PLAT/Library/Frameworks" -I "$PLAT/usr/lib" -L "$PLAT/usr/lib" -L "$O" -lKnoblerKit \
  -plugin-path "$DEV/Toolchains/XcodeDefault.xctoolchain/usr/lib/swift/host/plugins/testing" \
  -Xlinker -rpath -Xlinker "$PLAT/Library/Frameworks" -Xlinker -rpath -Xlinker "$PLAT/usr/lib"
cd "$ROOT" && "$O/tests" "$@"
