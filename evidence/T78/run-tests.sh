#!/bin/bash
# SwiftPM cannot write its build directory in the agent sandbox, so this compiles KnoblerKit + the iPhone
# features + the T78 tests with swiftc and runs Swift Testing directly (same method as evidence/T19/run-tests.sh).
# It builds the Rust verifier harness (offline), type-checks every app source against the iPhone SDK, and runs.
# Outside the sandbox the normal command is `cd apps/ios && swift test` (the T78 tests need T78_VERIFIER).
set -e
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"; R="$ROOT/apps"; W=${TMPDIR:-/tmp}/t78sc
DEV=$(xcode-select -p); P=$DEV/Platforms/MacOSX.platform/Developer
mkdir -p "$W/kk" "$W/run" "$W/cargo"
CARGO_TARGET_DIR="$W/cargo" cargo build --offline --manifest-path "$ROOT/evidence/T78/interop/Cargo.toml" 2>&1 | tail -2
export T78_VERIFIER="$W/cargo/debug/t78-verifier"
printf 'import Testing\n@main struct Runner { static func main() async { await Testing.__swiftPMEntryPoint() as Never } }\n' > "$W/run/main.swift"
find "$R/KnoblerKit/Sources/KnoblerKit" -name '*.swift' > "$W/kk.rsp"
find "$R/ios/Features" -name '*.swift' > "$W/feat.rsp"
IOS=$(xcrun --sdk iphoneos --show-sdk-path); mkdir -p "$W/ios"
swiftc -disable-sandbox -sdk "$IOS" -target arm64-apple-ios17.0 -parse-as-library -module-name KnoblerKit -emit-module -emit-module-path "$W/ios/KnoblerKit.swiftmodule" @"$W/kk.rsp"
swiftc -disable-sandbox -sdk "$IOS" -target arm64-apple-ios17.0 -parse-as-library -typecheck -module-name KnoblerIOS -I "$W/ios" @"$W/feat.rsp" "$R/ios/App/KnoblerApp.swift"
echo "iPhone SDK type-check: ok"
{ echo "$ROOT/evidence/T78/tests/ApprovalTests.swift"; echo "$W/run/main.swift"; } > "$W/tests.rsp"
swiftc -disable-sandbox -enable-testing -parse-as-library -module-name KnoblerKit -static -emit-module -emit-library @"$W/kk.rsp" -o "$W/kk/libKnoblerKit.a" -emit-module-path "$W/kk/KnoblerKit.swiftmodule"
swiftc -disable-sandbox -enable-testing -parse-as-library -module-name KnoblerPhone -I "$W/kk" @"$W/feat.rsp" -emit-module -emit-library -static -o "$W/kk/libKnoblerPhone.a" -emit-module-path "$W/kk/KnoblerPhone.swiftmodule"
swiftc -disable-sandbox -parse-as-library -module-name T78Tests -F "$P/Library/Frameworks" -I "$P/usr/lib" -plugin-path "$DEV/Toolchains/XcodeDefault.xctoolchain/usr/lib/swift/host/plugins/testing" -I "$W/kk" -L "$W/kk" -lKnoblerPhone -lKnoblerKit @"$W/tests.rsp" -Xlinker -rpath -Xlinker "$P/Library/Frameworks" -o "$W/run/tests"
"$W/run/tests"
