#!/usr/bin/env bash
# Local CI: no hosted service. `--fast` = build, unit tests, validate (the supervisor reruns it per branch).
# Full = fast + selftest, contract drift, license + advisory, perf smoke, SwiftPM and unsigned app builds when the toolchain is installed.
# Functions are invoked indirectly through `step`, which ShellCheck cannot see.
# shellcheck disable=SC2329
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
export PYTHONDONTWRITEBYTECODE=1
# The live sandbox suite needs a scratch directory under $HOME (it checks home-directory reads).
# Default one when the caller did not, so a plain `bash scripts/ci.sh` does not fail on the
# runner's TMPDIR; a sandboxed session that cannot write there keeps the test's own default.
if [ -z "${KNOBLER_PROBE_SCRATCH:-}" ] && mkdir -p "$HOME/.knobler-sandbox-probe" 2>/dev/null \
   && [ -w "$HOME/.knobler-sandbox-probe" ]; then
  export KNOBLER_PROBE_SCRATCH="$HOME/.knobler-sandbox-probe"
fi
FAST=0; [ "${1:-}" = "--fast" ] && FAST=1
# `--installed` (any position, or KNOBLER_CI_INSTALLED=1): also run the installed-build gate (T116).
# It starts the built daemon under launchd's environment and needs real OS confinement, so it
# is for plain-shell runs (the lead, a release build), never for a sandboxed agent session.
INSTALLED="${KNOBLER_CI_INSTALLED:-0}"; for arg in "$@"; do [ "$arg" = "--installed" ] && INSTALLED=1; done
MANIFEST=Cargo.toml
# Sandboxed sessions cannot create ./target; fall back to crates/target (gitignored).
if [ -z "${CARGO_TARGET_DIR:-}" ] && ! mkdir -p target 2>/dev/null; then export CARGO_TARGET_DIR=crates/target; fi
fail=0; start=$SECONDS
step() { local name=$1; shift; local t=$SECONDS
  if "$@"; then
    echo "ci: ok   $name ($((SECONDS-t))s)"
  else
    echo "ci: FAIL $name"
    fail=1
    return 1
  fi
}
skip() { echo "ci: SKIP $1 ($2)"; }

# REL-06: no LGPL libintl linked into anything that ships. Scans every Mach-O or
# static archive under the given roots. A libghostty build has to pass
# -Di18n=false; this scan is what rejects the gettext symbols that flag leaves out.
# Prints the count scanned; fails on a libintl load command or libintl/gettext symbol.
# Cargo build-script objects live under <profile>/build and are not linked.
# A library dropped in apps/build (or any other build/ directory) is scanned.
intl_scan() {
  local tool
  for tool in file otool nm; do
    command -v "$tool" >/dev/null || { echo "libintl scan: required tool missing: $tool"; return 1; }
  done
  # No temp file: sandboxed sessions cannot write to $TMPDIR. The subshell prints
  # findings, the final line is the count, and the verdict is read from the output.
  local out
  out=$(find "$@" -type f \( -name '*.a' -o -name '*.dylib' -o -name '*.o' -o -perm -u+x \) \
      -not -path '*/.git/*' -not -path '*/node_modules/*' -not -path '*/.build/checkouts/*' \
      -not -path '*/deps/*' -not -path '*/incremental/*' \
      -not -path '*/debug/build/*' -not -path '*/release/build/*' 2>/dev/null | {
    scanned=0
    while IFS= read -r f; do
      case "$(file -b "$f" 2>/dev/null)" in
        (*Mach-O*|*"current ar archive"*) ;;
        (*) continue ;;
      esac
      scanned=$((scanned+1))
      if { otool -L "$f" 2>/dev/null || true; nm -A "$f" 2>/dev/null || true; } | grep -E 'libintl|_libintl_|_gettext|_dgettext|_ngettext|_bindtextdomain|_textdomain' >/dev/null; then
        echo "libintl symbol or load command in $f"
      fi
    done
    echo "libintl scan: $scanned binaries"
  })
  echo "$out"
  ! printf '%s\n' "$out" | grep '^libintl symbol' >/dev/null
}
intl_selftest() {
  command -v cc >/dev/null || return 0
  # macOS mktemp uses /var/folders, which a sandbox blocks. $TMPDIR is writable.
  local d; d=$(mktemp -d "${TMPDIR:-/tmp}/intl-selftest.XXXXXX" 2>/dev/null) \
    || { d=${CARGO_TARGET_DIR:-target}/intl-selftest.$$; mkdir -p "$d" || return 1; }
  printf 'extern char *libintl_gettext(const char *);\nchar *f(void){return libintl_gettext("x");}\n' > "$d/s.c"
  cc -c "$d/s.c" -o "$d/s.o" 2>/dev/null || { rm -rf "$d"; return 0; }
  local seeded=0 clean=0 layout=0 caught=0
  intl_scan "$d" >/dev/null || seeded=1
  rm -f "$d/s.o"; printf 'int g(void){return 1;}\n' > "$d/c.c"; cc -c "$d/c.c" -o "$d/c.o" 2>/dev/null
  intl_scan "$d" >/dev/null && clean=1
  # apps/build is a place a libghostty archive can land. Cargo's
  # target/<profile>/build holds build-script objects and is skipped.
  # target/debug itself is where --fast writes the binary, so an object there fails.
  mkdir -p "$d/apps/build" "$d/target/debug/build/crate" || { rm -rf "$d"; return 1; }
  cc -c "$d/s.c" -o "$d/s.o" 2>/dev/null || { rm -rf "$d"; return 1; }
  cp "$d/s.o" "$d/apps/build/libghostty-probe.o"
  cp "$d/s.o" "$d/target/debug/build/crate/s.o"
  cp "$d/s.o" "$d/target/debug/poison.o"
  local apps_bad=0 cargo_clean=0 debug_bad=0
  intl_scan "$d/apps" >/dev/null || apps_bad=1
  intl_scan "$d/target/debug/build" >/dev/null && cargo_clean=1
  intl_scan "$d/target/debug" >/dev/null || debug_bad=1
  [ "$apps_bad" -eq 1 ] && [ "$cargo_clean" -eq 1 ] && [ "$debug_bad" -eq 1 ] && layout=1
  local probe="${CARGO_TARGET_DIR:-target}/debug/intl-selftest-probe.$$"
  if ! mkdir -p "$probe" || ! cp "$d/s.o" "$probe/s.o"; then
    rm -rf "$d" "$probe"
    return 1
  fi
  # Drop the layout fixtures first. The only poison left is beside the binary
  # --fast just built, which is the root the reviewer's object occupied.
  rm -rf "$d"
  intl_scan_product >/dev/null || caught=1
  rm -rf "$probe"
  [ "$seeded" -eq 1 ] && [ "$clean" -eq 1 ] && [ "$layout" -eq 1 ] && [ "$caught" -eq 1 ]
}
# --fast writes target/debug (or $CARGO_TARGET_DIR/debug). target/release is often
# absent, so a libintl object beside the binary just built must still fail the scan.
intl_scan_product() {
  local dir roots=() seen=" "
  for dir in apps packaging ${CARGO_TARGET_DIR:-} target crates/target; do
    [ -n "$dir" ] && [ -d "$dir" ] || continue
    case "$seen" in
      *" $dir "*) continue ;;
    esac
    seen="$seen$dir "
    roots+=("$dir")
  done
  if [ ${#roots[@]} -eq 0 ]; then
    echo "libintl scan: 0 binaries"
    return 0
  fi
  intl_scan "${roots[@]}"
}

# Release builds reuse exactly this check on the final signed .app. Keeping the
# mode here avoids a second, subtly different nm/otool implementation.
if [ "${1:-}" = "--scan-only" ]; then
  shift
  [ "$#" -gt 0 ] || { echo "usage: sh scripts/ci.sh --scan-only PATH..."; exit 2; }
  scan_out=$(intl_scan "$@"); scan_status=$?
  echo "$scan_out"
  [ "$scan_status" -eq 0 ] || exit "$scan_status"
  if printf '%s\n' "$scan_out" | grep -F 'libintl scan: 0 binaries' >/dev/null; then
    echo "libintl scan: FAIL (no Mach-O/static archive found at the explicit release path)"
    exit 1
  fi
  exit 0
fi

step "asset audit (REL-06)" python3 packaging/audit_assets.py
step "asset audit selftest" python3 packaging/audit_assets.py --selftest
step "update rollback selftest" python3 packaging/update.py selftest
step "Apple signing route selftest" python3 packaging/apple_release.py selftest

if [ "$FAST" -eq 0 ]; then
  step "license allowlist" python3 scripts/license_check.py
  if [ "$fail" -ne 0 ]; then exit "$fail"; fi
fi

step "cargo build" cargo build --workspace --quiet --manifest-path "$MANIFEST"
step "cargo test"  cargo test  --workspace --quiet --manifest-path "$MANIFEST"
step "cargo clippy" cargo clippy --workspace --all-targets --quiet --manifest-path "$MANIFEST" -- -D warnings
if [ -f web/package.json ] && command -v npm >/dev/null; then
  step "web build" npm --prefix web run --silent build
  step "web test"  npm --prefix web run --silent test
else skip web "npm missing"; fi
# The Mac app package (SwiftTerm pinned in apps/mac/Package.swift). The terminal pane tests start the
# daemon cargo just built (target/debug or crates/target/debug knoblerd).
if command -v swift >/dev/null; then
  # The scratch path sits under cargo's target: a sandboxed session cannot create apps/mac/.build, and
  # `plan.py validate` must not walk into the dependency checkouts.
  mac=(--package-path apps/mac --scratch-path "${CARGO_TARGET_DIR:-target}/mac-spm")
  # Inside a Seatbelt session (supervisor checks) SwiftPM cannot nest its own manifest sandbox, so it runs
  # with --disable-sandbox under the stricter session profile. Its atomic writes and XCTest temp files need
  # the per-user temporary directory, which devloop.py grants to Swift tasks only; elsewhere apps/mac is
  # skipped and says why.
  if sandbox-exec -p '(version 1)(allow default)' /usr/bin/true 2>/dev/null; then
    step "mac build" swift build "${mac[@]}"
    step "mac test"  swift test  "${mac[@]}"
  elif probe=$(mktemp -d "$(getconf DARWIN_USER_TEMP_DIR)knobler-ci.XXXXXX" 2>/dev/null); then
    rmdir "$probe"
    step "mac build (session sandbox)" swift build --disable-sandbox "${mac[@]}"
    step "mac test (session sandbox)"  swift test  --disable-sandbox "${mac[@]}"
  else
    skip "apps/mac" "not a Swift task: its session sandbox has no per-user temporary directory"
  fi
else skip "apps/mac" "swift missing"; fi
step "plan validate" python3 scripts/plan.py validate

if [ $FAST -eq 0 ]; then
  step "devloop selftest" python3 scripts/devloop.py selftest
  step "devloop limits" python3 -B scripts/test_devloop_limits.py
  step "contract drift"   python3 scripts/contract_drift.py
  step "license seeded-GPL selftest" python3 scripts/license_check.py --selftest
  step "advisories"       python3 scripts/advisory_check.py
  step "perf smoke"       python3 scripts/perf_smoke.py
  if command -v swift >/dev/null; then
    step "swift build" swift build --package-path apps/KnoblerKit
    step "swift test" swift test --package-path apps/KnoblerKit
    # The phone client against the real daemon over TLS (T19, T126): pairing, one dispatch from two approvals, STOP, revoke.
    step "build knoblerd for the phone suite" cargo build -q -p knoblerd
    step "ios test (real daemon)" env KNOBLERD_BIN="$PWD/target/debug/knoblerd" swift test --package-path apps/ios
  else skip "SwiftPM" "swift missing"; fi
  if xcodebuild -version >/dev/null 2>&1; then
    if command -v xcodegen >/dev/null && [ "$(xcodegen --version)" = "Version: 2.46.0" ]; then
      for app in mac ios; do
        target=Knobler
        dest="platform=macOS"
        if [ "$app" = ios ]; then target=KnoblerIOS; dest="generic/platform=iOS Simulator"; fi
        if step "xcodegen $app" xcodegen generate --quiet --spec "apps/$app/project.yml"; then
          # -skipPackagePluginValidation: D-15 (pinned SwiftTerm build-tool plugin, no interactive trust prompt)
          # by scheme: a `-target` build does not build the local KnoblerKit package (measured with Xcode 27.2)
          step "xcodebuild $app" xcodebuild -quiet -project "apps/$app/$target.xcodeproj" -scheme "$target" \
            -destination "$dest" -derivedDataPath "$PWD/apps/$app/.build/xcode" CODE_SIGNING_ALLOWED=NO -skipPackagePluginValidation build
        fi
      done
    else
      step "xcodegen 2.46.0 (see docs/THIRD_PARTY_NOTICES.md)" false
    fi
  else skip "app targets" "BLOCKED until T03 installs Xcode"; fi
fi
# After cargo and, on a full run, after the Swift and Xcode links, so a
# libintl symbol in the binary just produced is visible to nm/otool.
installed_gate() {
  local bins="${CARGO_TARGET_DIR:-target}/debug"
  cargo build --offline --locked -q -p knoblerd -p kn && python3 tests/installed/gate.py --bin-dir "$bins"
}
if [ "$INSTALLED" = 1 ]; then step "installed-build gate (T116)" installed_gate; fi
step "libintl scan (REL-06)" intl_scan_product
step "libintl scan selftest" intl_selftest
echo "ci: $([ $fail -eq 0 ] && echo PASS || echo FAIL) in $((SECONDS-start))s$([ $FAST -eq 1 ] && echo ' (--fast)')"
exit $fail
