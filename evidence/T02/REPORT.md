# Report T02

BLOCKED: macOS denied nested `sandbox-exec` for SwiftPM and the supervisor selftest. XcodeGen could report its version, but macOS denied its temporary-file write during project generation. The supervisor needs to rerun full CI from an environment that permits these operations. The unsigned app builds additionally require full Xcode and the pinned XcodeGen on PATH after T03.

Branch `task-T02`, merge base `fa01be9cbd4381097eae77f0cc3d0432f4fea4d7`. Attempt 6, Codex GPT-6. Apple Silicon arm64, macOS 27.2.1 (26B131), Rust and Cargo 1.100.1, Swift 6.4.2 via Command Line Tools, Node 24.23.0, npm 11.21.3. XcodeGen 2.46.0 was tested from a scratch copy of the verified upstream release.

## Clean starter builds

Exported `git archive HEAD` to a fresh directory and copied in the attempt 6 patch and new npm lockfile. Ran commands in that export with `TMPDIR` pointing to the task evidence scratch directory.

- `cargo build --workspace --quiet` exited 0 with no output.
- `python3 scripts/plan.py validate` exited 0 and printed `96 tasks (4 done), 103 requirements, 17 agents, 0 errors`.
- `scripts/ci.sh --fast` exited 0, within P33.

  ```text
  ci: ok   cargo build (0s)
  ci: ok   cargo test (1s)
  ci: ok   web build (0s)
  ci: ok   web test (1s)
  ci: ok   plan validate (0s)
  ci: PASS in 2s (--fast)
  ```

- `scripts/ci.sh` exited 1. Deciding output:

  ```text
  license check: ok (allowlist and SBOM notices match)
  sandbox-exec: sandbox_apply: Operation not permitted
  ci: FAIL devloop selftest
  contract drift: no generator yet (T06); schema JSON validity only
  contract drift: ok
  license selftest: PASS (seeded GPL workspace dependency rejected)
  advisory: cargo-audit SKIPPED (not installed or no Cargo.lock)
  advisory: npm audit SKIPPED (offline or no package-lock.json)
  perf smoke: plan.py validate 0.04s (budget 30s)
  ci: FAIL swift build
  ci: FAIL swift test
  ci: SKIP app targets (BLOCKED until T03 installs Xcode)
  ci: FAIL in 5s
  ```

- `xcodebuild -version` exited 1 with `xcode-select: error: tool 'xcodebuild' requires Xcode, but active developer directory '/Library/Developer/CommandLineTools' is a command line tools instance`.
- The archive SHA-256 check printed `xcodegen.zip: OK` (display path shortened). `xcodegen --version` printed `Version: 2.46.0`. `xcodegen generate --quiet --spec apps/mac/project.yml` exited 1 with `Error Domain=NSCocoaErrorDomain Code=513` and `Operation not permitted` for a system temporary-file write.
- Result: Rust and web pass. SwiftPM, Xcode generation, app builds, advisory scanning and the full supervisor selftest remain unverified. Contract drift currently covers JSON validity pending T06.

## CI rejects a seeded GPL dependency and notices match the SBOM (REL-02)

- `python3 scripts/license_check.py --selftest` exited 0 with `license selftest: PASS (seeded GPL workspace dependency rejected)`. It also checks valid SPDX alternatives and rejects malformed expressions and Unicode-3.0.
- In the clean export, created `crates/t02-probe` with version `0.0.0`, edition `2024`, license `GPL-3.0-only`, and an empty library. Added it to `crates/kn/Cargo.toml` as a path dependency. Ran `cargo generate-lockfile --offline`, then `scripts/ci.sh`. Exit 1:

  ```text
  LICENSE VIOLATION: cargo t02-probe 0.0.0: GPL-3.0-only
  ci: FAIL license allowlist
  ```

- Changed the Rust probe to MIT, and added `node_modules/t02-gpl` to the npm lock with version `1.0.0` and license `GPL-3.0-only`. Ran `scripts/ci.sh`. Exit 1:

  ```text
  LICENSE VIOLATION: npm t02-gpl 1.0.0: GPL-3.0-only
  MISSING NOTICE: Component(ecosystem='npm', name='t02-gpl', version='1.0.0', license='GPL-3.0-only')
  ci: FAIL license allowlist
  ```

- `python3 scripts/license_check.py --sbom` emitted `{"components": []}` (whitespace normalized) against the unseeded tree. `python3 scripts/license_check.py` printed `license check: ok (allowlist and SBOM notices match)`. The check uses the resolved Cargo and npm inventories, including development dependencies. SwiftPM has no third-party dependencies at this revision.
- Result: pass for the T02 starters. The XcodeGen archive tag, commit, digest and license are in the notices. No third-party libraries ship at this revision.

## Source discovery without a shared manifest edit

- Retained the Rust probe crate after changing its license to MIT. Added `crates/kn/src/t02_probe.rs` and declared it in `crates/kn/src/main.rs`. `cargo build --workspace --quiet` exited 0. Cargo warned `missing \`[lints]\` to inherit \`[workspace.lints]\`` for the temporary crate.
- Added `web/spikes/t02-probe/package.json` with a build script `node --check probe.js`. `npm --prefix web run build` returned 1 with `SyntaxError: Unexpected token '='` for `export const =;`. It returned 0 after replacing the line with `export const probe = true;`. This exercises workspace package discovery.
- Both app specs declare `sources: [App, Features]`. SwiftPM uses conventional `Sources/KnoblerKit` and `Tests/KnoblerKitTests` directories. Apple runtime verification is blocked as above.
- Result: Rust and web pass. Apple source discovery verified statically only.

## Documents and tagged revision (REL-05)

The current plan companion documents are tracked. `git for-each-ref refs/tags` printed no output. The complete document set and tag comparison are unverified. T05 owns completion of the document set.

## Fixture SHA-256

- GPL Rust probe manifest: `b6fb6929a67c46223dda663384f39f518de622d874e2e3d091f1c76990ec5bca`
- Seeded npm lock: `144037c2ab7b056e2aa49bc45f79dc06f9755b0f602d16e9e0165307fbabec61`
- Official XcodeGen release archive: `4d9e34b62172d645eed6457cac13fc222569974098ef4ee9c3368bedf0196806`

## Attempt 6 files

- `.gitignore` ignores both generated Xcode projects.
- `docs/THIRD_PARTY_NOTICES.md` adds the inventory table and pinned XcodeGen provenance.
- `scripts/ci.sh` checks licenses before building, runs SwiftPM independently of Xcode and builds both unsigned app targets after project generation.
- `scripts/license_check.py` closes the workspace-license bypass, validates the full SPDX expression and checks notices against the resolved SBOM.
- `web/package-lock.json` records the web workspace resolution.
- `evidence/T02/CHECKPOINT.md` records attempt 6 progress.
- `evidence/T02/REPORT.md` records attempt 6 acceptance evidence.

## Requests and next action

- Rerun `scripts/ci.sh` with normal macOS temp-file access and nested sandbox support, full Xcode selected after T03, the pinned XcodeGen on PATH and advisory tooling configured. The full script reports missing tools and offline advisory scans as skipped.
- `python3 scripts/plan.py scope T02` reported `68 files changed, 0 out of scope` based on the recorded branch diff. The previously reported root Cargo scope mismatch is resolved in the current ledger.
