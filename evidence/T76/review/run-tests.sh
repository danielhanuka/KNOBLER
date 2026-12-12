#!/bin/sh
# Reviewer harness (attempt 16): builds apps/ios with plain swiftc, because SwiftPM cannot write inside the task sandbox,
# and runs the Swift Testing suites through Testing.__swiftPMEntryPoint.
# Usage: KNOBLERD_BIN=target/debug/knoblerd evidence/T76/review/run-tests.sh OUT_DIR [test files...]  (default: every file in apps/ios/Tests)
set -eu
ROOT=$(cd "$(dirname "$0")/../../.." && pwd); O=$1; shift; mkdir -p "$O"
P=$(xcrun --show-sdk-platform-path)/Developer; TC=$(dirname "$(xcrun -f swiftc)")/..
swiftc -disable-sandbox -module-name KnoblerKit -enable-testing -emit-module -emit-library -parse-as-library \
  -o "$O/libKnoblerKit.dylib" -emit-module-path "$O/KnoblerKit.swiftmodule" $(find "$ROOT/apps/KnoblerKit/Sources/KnoblerKit" -name '*.swift')
swiftc -disable-sandbox -module-name KnoblerPhone -enable-testing -emit-module -emit-library -parse-as-library -I "$O" -L "$O" -lKnoblerKit \
  -Xlinker -install_name -Xlinker @rpath/libKnoblerPhone.dylib -o "$O/libKnoblerPhone.dylib" -emit-module-path "$O/KnoblerPhone.swiftmodule" \
  $(find "$ROOT/apps/ios/Features" -name '*.swift')
cat > "$O/main.swift" <<'M'
import Testing
import Foundation
@main struct Runner { static func main() async { let code: CInt = await Testing.__swiftPMEntryPoint(passing: nil); exit(code) } }
M
TESTS=${*:-$(find "$ROOT/apps/ios/Tests" -name '*.swift')}
swiftc -disable-sandbox -parse-as-library -module-name KnoblerPhoneTests -plugin-path "$TC/lib/swift/host/plugins/testing" \
  -I "$O" -L "$O" -lKnoblerKit -lKnoblerPhone -F "$P/Library/Frameworks" -framework XCTest -L "$P/usr/lib" -I "$P/usr/lib" \
  -Xlinker -rpath -Xlinker "$O" -Xlinker -rpath -Xlinker "$P/Library/Frameworks" -Xlinker -rpath -Xlinker "$P/usr/lib" \
  -o "$O/tests" $TESTS "$O/main.swift"
"$O/tests"
