#!/bin/bash
# SwiftPM cannot write its build manifest in the agent sandbox (XCBuild "Operation not permitted"), so this
# compiles KnoblerKit + the iPhone features + tests with swiftc and runs Swift Testing directly.
# It also type-checks every app source, SwiftUI views included, against the iPhone SDK.
# Usage: KNOBLERD_BIN=<knoblerd> evidence/T19/run-tests.sh
# Outside the sandbox the normal command is `cd apps/ios && swift test`.
set -e
R="/Users/owner/Developer/KNOBLER-wt/T19/apps"; W=${TMPDIR:-/tmp}/sc
DEV=$(xcode-select -p); P=$DEV/Platforms/MacOSX.platform/Developer
mkdir -p "$W/kk" "$W/run"
printf 'import Testing\n@main struct Runner { static func main() async { await Testing.__swiftPMEntryPoint() as Never } }\n' > "$W/run/main.swift"
find "$R/KnoblerKit/Sources/KnoblerKit" -name '*.swift' > "$W/kk.rsp"
find "$R/ios/Features" -name '*.swift' > "$W/feat.rsp"
# iPhone type-check. -disable-sandbox lets the SwiftUI macro plugins run inside the agent sandbox.
IOS=$(xcrun --sdk iphoneos --show-sdk-path); mkdir -p "$W/ios"
swiftc -disable-sandbox -sdk "$IOS" -target arm64-apple-ios17.0 -parse-as-library -module-name KnoblerKit -emit-module -emit-module-path "$W/ios/KnoblerKit.swiftmodule" @"$W/kk.rsp"
swiftc -disable-sandbox -sdk "$IOS" -target arm64-apple-ios17.0 -parse-as-library -typecheck -module-name KnoblerIOS -I "$W/ios" @"$W/feat.rsp" "$R/ios/App/KnoblerApp.swift"
echo "iPhone SDK type-check: ok"
find "$R/ios/Tests" -name "*.swift" > "$W/tests.rsp"; echo "/Users/owner/Developer/KNOBLER-wt/T19/evidence/T19/adversarial/AdversarialTests.swift" >> "$W/tests.rsp"; echo "$W/run/main.swift" >> "$W/tests.rsp"
swiftc -disable-sandbox -enable-testing -parse-as-library -module-name KnoblerKit -static -emit-module -emit-library @"$W/kk.rsp" -o "$W/kk/libKnoblerKit.a" -emit-module-path "$W/kk/KnoblerKit.swiftmodule"
swiftc -disable-sandbox -enable-testing -parse-as-library -module-name KnoblerPhone -I "$W/kk" @"$W/feat.rsp" -emit-module -emit-library -static -o "$W/kk/libKnoblerPhone.a" -emit-module-path "$W/kk/KnoblerPhone.swiftmodule"
swiftc -disable-sandbox -parse-as-library -module-name T19Tests -F "$P/Library/Frameworks" -I "$P/usr/lib" -plugin-path "$DEV/Toolchains/XcodeDefault.xctoolchain/usr/lib/swift/host/plugins/testing" -I "$W/kk" -L "$W/kk" -lKnoblerPhone -lKnoblerKit @"$W/tests.rsp" -Xlinker -rpath -Xlinker "$P/Library/Frameworks" -o "$W/run/tests"
"$W/run/tests" --filter ReviewerAdversarialTests
