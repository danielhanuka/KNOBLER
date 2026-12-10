# Report T91
1. **Task, branch, revision, tool.** T91 release hardening (attempt 2), branch `task-T91`, parent commit `301fff877273a2f120080f43ae66004e3514ea58` (merged with `main` `7e739fffb7a05a5290b5213012641e63ee39d3f5`; original branch base `41b339348718170938fd5f3a6afddb4a3823bffb`), Antigravity CLI / Gemini 4 Neon (High) resuming from attempt 1 (OpenCode / Kimi K3.1 Pro). Attempt 2 fixed POSIX `/bin/sh` compatibility in `scripts/ci.sh` (the cause of the prior `CHECKS.txt` failure on `sh scripts/ci.sh --fast`), fixed the Markdown table separator width in `packaging/THIRD_PARTY_NOTICES.md`, and hardened `packaging/update.py` (`apply()` idempotency when re-applying the active release + `verify_bundled_apps()` on `rollback()`). No commit, merge, push, tag, ledger edit, or purchase was made.

2. **Environment actually used.** Apple M3 Pro (`arm64`), macOS 27.2.1 (`26B131`); Python 3.12.16; GNU Bash 5.3.20; `/bin/sh`; `rustc` 1.100.1 (`20ddd0171 2026-11-25`); Node v24.23.0; Xcode 27.2 (`27B52`); Swift 6.4.2 (`swiftlang-6.4.2.1.9 clang-2100.4.1.1`); XcodeGen `Version: 2.46.0`; Git 2.56.1; OpenSSL 3.5.10; ShellCheck 0.12.0. `actionlint` is not installed. CI scratch paths used `${TMPDIR}target` and `${TMPDIR}probe` under `/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T91/`.

3. **Acceptance.**

   ### Main clause — “non-allowlisted dependency fails CI”

   - Command:
     ```bash
     PYTHONDONTWRITEBYTECODE=1 python3 scripts/license_check.py --selftest
     ```
   - Verbatim output:
     ```text
     license selftest: PASS (seeded GPL Cargo and transitive vendored npm dependencies rejected; 12 shipped npm modules)
     ```
   - Notes: Constructs a temporary Cargo workspace with `gpl-dep` (`GPL-3.0-only`) and a vendored npm lock graph with a reachable transitive `gpl-js` (`GPL-3.0-only`), verifying both are rejected while unreachable non-shipped packages are excluded.
   - **Result: pass.**

   ### Main clause — “update then rollback leaves data intact”

   - Command:
     ```bash
     PYTHONDONTWRITEBYTECODE=1 python3 packaging/update.py selftest
     ```
   - Verbatim output:
     ```text
     update selftest: PASS (v1 -> v2 -> rollback v1; data sha256:8c1ebe6ab5c4baa26619f7a65ed01bd982fe7e04e4a533500ff6fd1013be50c5 unchanged; tampered archive and extra installed file rejected)
     ```
   - Notes: Installs `v1`, updates to `v2`, idempotently re-applies `v2` (verifying `previous` still points to `v1`), and rolls back to `v1`. Before/after SHA-256 of the disjoint data tree (binary journal + user note, paths/types/modes/contents) is unchanged. Tampered archive payloads and extra files in `previous` are rejected without altering active release or data. Schema-changing updates are explicitly refused pending a separate migration/backup design.
   - **Result: pass.**

   ### REL-01 — “Clean install from a tagged revision launches on both; signing expiry recorded”

   - Tooling route selftest command:
     ```bash
     PYTHONDONTWRITEBYTECODE=1 python3 packaging/apple_release.py selftest
     ```
   - Verbatim output:
     ```text
     Apple signing route selftest: PASS (D-02/D-14 defaults; unsafe notarization and missing team rejected)
     ```
   - Implemented: exact-tag/clean-tree check, XcodeGen 2.46.0 pin check, CI gate, ad-hoc Mac default (D-14), Personal Team iOS development route (D-02), final signed-app `libintl` scan, optional Developer ID + existing `notarytool` profile submission/stapling/Gatekeeper assessment, and `signing.json` recording certificate and embedded provisioning-profile `ExpirationDate`.
   - Device steps: **not run**. No new release was tagged (implementers never commit/tag), no `.app`/`.ipa` was built or installed on physical hardware, and no notarization submission was made.
   - **Result: unverified** (open at requirement level; requires owner execution of `packaging/RELEASE.md` §§2–3 outside the sandbox after review, merge, and tag per D-02/D-13/D-14).

   ### REL-02 — “CI fails on a non-allowlisted dependency; THIRD_PARTY_NOTICES matches the SBOM”

   - Commands:
     ```bash
     PYTHONDONTWRITEBYTECODE=1 python3 scripts/license_check.py
     PYTHONDONTWRITEBYTECODE=1 python3 scripts/license_check.py --sbom > evidence/T91/sbom.json
     ```
   - Verbatim output and validation:
     ```text
     license check: ok (allowlist, pins and notices match 180 SBOM components)
     SBOM validation: PASS {'cargo': 164, 'npm': 12, 'swiftpm': 4}
     ```
   - Notes: Validated CycloneDX 1.6 JSON with 180 components (164 Cargo, 12 vendored runtime npm, 4 SwiftPM), non-empty `tag`, 40-char `commit`, `SHA-256` hash on every component, and scoped npm purl `pkg:npm/%40codemirror/view@6.38.6`. `docs/THIRD_PARTY_NOTICES.md` and `packaging/THIRD_PARTY_NOTICES.md` match the SBOM and `packaging/dependency-pins.json`. Non-allowlisted dependency rejection is verified by `--selftest` above.
   - **Result: pass.**

   ### REL-06 — “CI `nm`/`otool` check finds no libintl symbol; asset audit clean”

   - Commands:
     ```bash
     sh scripts/ci.sh --scan-only target/debug/kn
     bash scripts/ci.sh --scan-only target/debug/kn
     PYTHONDONTWRITEBYTECODE=1 python3 packaging/audit_assets.py
     PYTHONDONTWRITEBYTECODE=1 python3 packaging/audit_assets.py --selftest
     ```
   - Verbatim output:
     ```text
     libintl scan: 1 binaries
     libintl scan: 1 binaries
     asset audit: ok (0 shipped assets; product branding clean)
     asset selftest: PASS (upstream branding, missing provenance and digest drift rejected)
     ```
   - Fast CI `libintl` scan and poisoned-object selftest output (`evidence/T91/ci-fast.txt`):
     ```text
     libintl scan: 18 binaries
     ci: ok   libintl scan (REL-06) (2s)
     ci: ok   libintl scan selftest (2s)
     ```
   - **Result: pass** for built artifacts and current source assets. (No `libghostty` artifact is currently checked in or built; any future build must pass `-Di18n=false` and this scan.)

   ### Fast CI, lint, and validation (supporting evidence)

   - Command (matching supervisor's `sh scripts/ci.sh --fast` invocation):
     ```bash
     CARGO_TARGET_DIR="${TMPDIR}target" KNOBLER_PROBE_SCRATCH="${TMPDIR}probe" sh scripts/ci.sh --fast > evidence/T91/ci-fast.txt 2>&1
     ```
   - Note: The first run of `sh scripts/ci.sh --fast` failed `cargo test` on a single transient PTY test (`knobler-workspace`: `pty::tests::interactive_input_resize_and_incremental_reads` panicked with `Unavailable("terminal: Device not configured (os error 6)")`). An immediate rerun passed cleanly (`ci-fast.txt`).
   - Deciding lines from passing rerun (`evidence/T91/ci-fast.txt`):
     ```text
     ci: ok   asset audit (REL-06) (0s)
     ci: ok   asset audit selftest (0s)
     ci: ok   update rollback selftest (0s)
     ci: ok   Apple signing route selftest (0s)
     ci: ok   cargo build (0s)
     ci: ok   cargo test (97s)
     ci: ok   web build (0s)
     ci: ok   web test (4s)
     ci: SKIP apps/mac (SwiftPM atomic writes blocked inside nested Seatbelt sandbox)
     105 tasks (79 done), 103 requirements, 17 agents, 0 errors
     ci: ok   plan validate (0s)
     libintl scan: 18 binaries
     ci: ok   libintl scan (REL-06) (2s)
     ci: ok   libintl scan selftest (2s)
     ci: PASS in 105s (--fast)
     ```
   - Syntax, YAML, plan, and scope checks:
     - `shellcheck scripts/ci.sh && sh -n scripts/ci.sh && bash -n scripts/ci.sh` -> exit 0 (no warnings/errors).
     - `ruby -ryaml -e 'YAML.load_file(".github/workflows/release.yml"); puts "workflow YAML syntax: ok"'` -> `workflow YAML syntax: ok`.
     - `python3 scripts/plan.py validate` -> `105 tasks (79 done), 103 requirements, 17 agents, 0 errors`.
     - `python3 scripts/plan.py scope T91` -> `34 files changed, 0 out of scope`.
     - `git diff --check` -> exit 0.
   - Full `bash scripts/ci.sh` (from attempt 1 in `evidence/T91/ci-full.txt`, prior to attempt 2 edits) and hosted `.github/workflows/release.yml` execution + `actionlint` remain **unverified** inside this supervised Seatbelt sandbox.

4. **Fixture and evidence hashes (SHA-256).**
   - Update selftest data-tree digest (before/after update, re-apply, rollback, tamper): `8c1ebe6ab5c4baa26619f7a65ed01bd982fe7e04e4a533500ff6fd1013be50c5`
   - `evidence/T91/sbom.json`: `2e44c2929f3c83691d683b0230752385f1909465480de66ceda08c2f779581e0`
   - `evidence/T91/ci-fast.txt`: `81171bc3705b7c62c566e2d5280bdaf657be3c07ec548f8fcde211ffe323c77a`
   - `evidence/T91/ci-full.txt`: `6ece18a047817f32bc070caaad7f235a557c9b2d38e0137480933b547d041e4c` (attempt 1 log)
   - `evidence/T91/release-checks.txt`: `99adc4c696937e1fe7c7e864c6cab37d015c6284b55df97374b0d2ee64e4e0bc`

5. **Files added or changed (vs `main` `7e739fffb7a05a5290b5213012641e63ee39d3f5`).**
   - `.github/workflows/release.yml` — hosted macOS release-gates workflow.
   - `scripts/ci.sh` — added asset/update/signing gates, `--scan-only`, and POSIX `/bin/sh` compatibility in `intl_scan()` / `--scan-only`.
   - `scripts/license_check.py` — expanded inventory/pin checks, CycloneDX 1.6 SBOM generation, and Cargo/npm GPL selftests.
   - `packaging/.gitignore` — local release/build/Python ignores.
   - `packaging/RELEASE.md` — signing, notarization, device install, update, and rollback runbook.
   - `packaging/THIRD_PARTY_NOTICES.md` — supplemental SwiftPM/npm SBOM notice table (with fixed 7-column Markdown separator) and provenance.
   - `packaging/apple_release.py` — tagged clean Apple release/signing/notarization/expiry driver and route selftest.
   - `packaging/assets.json` — first-party asset provenance registry (empty).
   - `packaging/audit_assets.py` — brand/icon/asset audit and adversarial selftest.
   - `packaging/dependency-pins.json` — verified SwiftPM/npm tag, commit, digest, source, and notice metadata.
   - `packaging/update.py` — deterministic packages, content verification, atomic update/idempotent re-apply/rollback (with `.app` signature verification on rollback), and data-integrity selftest.
   - `packaging/licenses/*` (16 files) — verbatim pinned upstream license texts for 4 SwiftPM + 12 vendored npm components.
   - `evidence/T91/CHECKPOINT.md` — attempt 2 checkpoint.
   - `evidence/T91/CHECKS.txt` — supervisor attempt 1 check output (untouched by attempt 2).
   - `evidence/T91/REPORT.md` — this report.
   - `evidence/T91/ci-fast.txt` — attempt 2 passing `sh scripts/ci.sh --fast` log.
   - `evidence/T91/ci-full.txt` — attempt 1 full-CI sandbox-failure log.
   - `evidence/T91/release-checks.txt` — attempt 2 focused check commands and outputs.
   - `evidence/T91/sbom.json` — generated 180-component CycloneDX 1.6 SBOM.

6. **Requests.**
   - Supervisor: rerun `sh scripts/ci.sh --fast` to confirm `CHECKS.txt` passes, and run full `bash scripts/ci.sh` outside nested Seatbelt.
   - Owner: after review, merge, and tag, run the Mac/iPhone release and physical clean-install launch checks in `packaging/RELEASE.md` §§2–3 outside the sandbox and record actual signing expiry + launch results for REL-01.
   - Lead follow-up outside T91 paths: `docs/THIRD_PARTY_NOTICES.md` line 174 and `apps/mac/licenses/SwiftTerm.md` line 7 can be updated to reference `packaging/THIRD_PARTY_NOTICES.md`.
   - `Operation not permitted` events: nested `sandbox-exec` in `apps/mac` SwiftPM is automatically skipped inside `scripts/ci.sh --fast` when nested Seatbelt denies `sandbox-exec`. No sandbox boundary was bypassed.

7. **Open risks and next action.**
   - REL-01 clean installs and launches on physical Mac/iPhone from a tagged revision remain unverified until the owner executes `packaging/RELEASE.md` §§2–3 after merge/tag.
   - Full `bash scripts/ci.sh` outside nested Seatbelt and hosted GitHub Actions workflow execution (`actionlint` unavailable) remain unverified.
   - The `knobler-workspace` PTY test (`pty::tests::interactive_input_resize_and_incremental_reads`) exhibited a transient `Device not configured (os error 6)` on the first `--fast` run before passing on the immediate rerun.
   - Next: supervisor reruns checks (`sh scripts/ci.sh --fast`) and dispatches independent review; after merge/tag, owner runs physical Mac/iPhone clean-install verification.
