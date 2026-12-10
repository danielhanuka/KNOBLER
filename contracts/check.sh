#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
build="$(mktemp -d "${1:-${TMPDIR:-/tmp}}/knobler-kcp.XXXXXXXX")"
trap 'rm -rf "$build"' EXIT

bash contracts/generate.sh --check
cargo test -p knobler-proto --locked --offline --target-dir "$build/rust"
swiftc -module-cache-path "$build/swift-cache" \
  contracts/generated/KCP.swift contracts/JSONValue.swift contracts/RoundTrip.swift \
  -o "$build/swift-roundtrip"
"$build/swift-roundtrip" fixtures/contracts/golden.json
tsc --strict --target es2022 --module commonjs --outDir "$build/ts" \
  -p contracts/tsconfig.json
node contracts/round-trip.cjs "$build/ts/round-trip.js"
