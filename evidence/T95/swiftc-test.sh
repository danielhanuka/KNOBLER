#!/bin/sh
# Builds apps/mac and its tests with swiftc, for sandboxes where SwiftPM cannot write (see REPORT.md).
# Needs the pinned SwiftTerm checkout: pass its directory (a SwiftPM scratch path's checkouts/SwiftTerm).
# Run from the repository root: sh evidence/T95/swiftc-test.sh SWIFTTERM_DIR [test args]
set -eu
ST=$1; shift
ROOT=$PWD
O=$(mktemp -d "${TMPDIR:-/tmp}/t95-swiftc.XXXXXX")
DEV=$(xcode-select -p)
PLAT=$DEV/Platforms/MacOSX.platform/Developer
echo "SwiftTerm checkout: $(git -C "$ST" rev-parse HEAD)"
sc() { swiftc -swift-version 5 -target arm64-apple-macosx14.0 -module-cache-path "$O/mc" -I "$O" "$@"; }
lib() { name=$1; shift; sc -parse-as-library -emit-library -static -enable-testing -emit-module \
  -module-name "$name" -emit-module-path "$O/$name.swiftmodule" -o "$O/lib$name.a" "$@"; }
# SwiftPM generates Bundle.module for SwiftTerm's resources; this stand-in is enough for headless tests.
echo 'import Foundation
extension Bundle { static var module: Bundle { .main } }' > "$O/bundle.swift"
# SwiftTerm's build plugin generates two sources; run its generator the way SwiftPM would. The generator
# writes atomically, which this sandbox denies, so its writes are made plain.
mkdir "$O/gensrc"
for f in "$ST"/Sources/SwiftTermBuildInfoGenerator/*.swift; do
  sed 's/atomically: true/atomically: false/g; s/options: \.atomic/options: []/g' "$f" > "$O/gensrc/$(basename "$f")"
done
sc -parse-as-library -o "$O/gen" "$O"/gensrc/*.swift
"$O/gen" "$ST" "$O/SwiftTermBuildInfo.swift" "$O/SwiftTermTerminfo.swift"
lib SwiftTerm $(find "$ST/Sources/SwiftTerm" -name '*.swift') "$O/bundle.swift" "$O/SwiftTermBuildInfo.swift" "$O/SwiftTermTerminfo.swift" -suppress-warnings
lib KnoblerKit $(find apps/KnoblerKit/Sources/KnoblerKit -name '*.swift')
lib KnoblerMac $(find apps/mac/Features -name '*.swift')
sc -parse-as-library -o "$O/Knobler" $(find apps/mac/App -name '*.swift') -L "$O" -lKnoblerMac -lKnoblerKit -lSwiftTerm
echo "built: SwiftTerm KnoblerKit KnoblerMac Knobler"
echo 'import Foundation
import Testing
@main struct Runner { static func main() async { exit(await Testing.__swiftPMEntryPoint() as CInt) } }' > "$O/runner.swift"
sc -parse-as-library -o "$O/tests" $(find apps/mac/Tests/KnoblerMacTests -name '*.swift') "$O/runner.swift" \
  -F "$PLAT/Library/Frameworks" -I "$PLAT/usr/lib" -L "$PLAT/usr/lib" \
  -plugin-path "$DEV/Toolchains/XcodeDefault.xctoolchain/usr/lib/swift/host/plugins/testing" \
  -L "$O" -lKnoblerMac -lKnoblerKit -lSwiftTerm \
  -Xlinker -rpath -Xlinker "$PLAT/Library/Frameworks" -Xlinker -rpath -Xlinker "$PLAT/usr/lib"
cd "$ROOT" && "$O/tests" "$@"
