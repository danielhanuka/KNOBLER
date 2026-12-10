# Checkpoint T91 — 2026-12-09 19:15 — Antigravity CLI / Gemini 4 Neon (High)
## Done
- Attempt 2 fixes applied:
  - `scripts/ci.sh`: replaced Bash-only process substitution (`< <(...)`) and here-strings (`<<<`) in `intl_scan()` and `--scan-only` with POSIX `sh`-compatible pipelines and `printf`, fixing `sh scripts/ci.sh --fast` under macOS `/bin/sh`.
  - `packaging/THIRD_PARTY_NOTICES.md`: fixed Markdown table separator from 8 columns to 7 columns to match header and rows.
  - `packaging/update.py`: made `apply()` idempotent when re-applying the active release (preserving `previous` for rollback), added `verify_bundled_apps(previous_path)` to `rollback()`, and covered idempotent re-apply in `selftest()`.
- Main acceptance: seeded non-allowlisted Cargo and transitive vendored npm dependencies are rejected (`scripts/license_check.py --selftest`).
- Main acceptance: v1 -> v2 -> v2 (re-apply) -> rollback v1 leaves the separate data-tree digest unchanged (`sha256:8c1ebe6ab5c4baa26619f7a65ed01bd982fe7e04e4a533500ff6fd1013be50c5`); tampered archives and extra installed files are rejected (`packaging/update.py selftest`).
- REL-02: 180-component CycloneDX 1.6 SBOM (164 Cargo, 12 npm, 4 SwiftPM), exact notice/pin comparison, supplemental notices and verbatim license files (`scripts/license_check.py`).
- REL-06: asset/product-brand audit clean; upstream marks, missing provenance and digest drift fail (`packaging/audit_assets.py` + `--selftest`). `sh scripts/ci.sh --scan-only target/debug/kn` and `bash scripts/ci.sh --scan-only target/debug/kn` both scan 1 binary cleanly; `sh scripts/ci.sh --fast` scans 18 binaries and passes the poisoned libintl selftest.
- Fast CI under POSIX `sh`: `CARGO_TARGET_DIR="${TMPDIR}target" KNOBLER_PROBE_SCRATCH="${TMPDIR}probe" sh scripts/ci.sh --fast` -> `ci: PASS in 105s (--fast)` (after an initial run hit a transient `pty::tests::interactive_input_resize_and_incremental_reads` `os error 6` in `knobler-workspace`; SwiftPM `apps/mac` skipped inside nested Seatbelt sandbox).
- Syntax/validation: `shellcheck scripts/ci.sh`, `sh -n scripts/ci.sh`, `bash -n scripts/ci.sh`, Ruby YAML parse of `.github/workflows/release.yml`, `python3 scripts/plan.py validate`, `python3 scripts/plan.py scope T91` (34 files changed, 0 out of scope), and `git diff --check` all pass.
- Refreshed evidence: `evidence/T91/release-checks.txt`, `evidence/T91/sbom.json`, `evidence/T91/ci-fast.txt`, `evidence/T91/REPORT.md`, `evidence/T91/CHECKPOINT.md`.
## Next
- Supervisor reruns `sh scripts/ci.sh --fast` and independent reviewer verifies `evidence/T91/release-checks.txt`, scope, and full `bash scripts/ci.sh` outside nested Seatbelt.
- After review, merge, and tag, the owner follows `packaging/RELEASE.md` §§2–3 outside the sandbox for Mac/iPhone clean installs and records signing expiry plus launch results (REL-01).
## Decisions
- Attempt 2 kept attempt 1's architecture and notice split (`docs/THIRD_PARTY_NOTICES.md` + `packaging/THIRD_PARTY_NOTICES.md`) and fixed POSIX `sh` compatibility, table formatting, and updater idempotency/rollback verification.
- Ad-hoc Mac signing is not represented as notarization; no paid Apple route was purchased or used.
## Open questions / blockers
- REL-01 physical Mac/iPhone clean installs and launches from a tagged revision remain unverified (open at requirement level; requires owner device/signing handoff per D-02/D-13/D-14 after merge/tag).
- Full `bash scripts/ci.sh` outside nested Seatbelt and hosted GitHub Actions workflow execution (`actionlint` unavailable) remain unverified.
## How to verify what is done
- `sh scripts/ci.sh --fast` -> `ci: PASS` (with SwiftPM `apps/mac` skipped inside nested Seatbelt).
- `PYTHONDONTWRITEBYTECODE=1 python3 scripts/license_check.py --selftest` -> seeded GPL Cargo/npm rejected.
- `PYTHONDONTWRITEBYTECODE=1 python3 scripts/license_check.py` -> `license check: ok (allowlist, pins and notices match 180 SBOM components)`.
- `PYTHONDONTWRITEBYTECODE=1 python3 packaging/update.py selftest` -> rollback/data-integrity PASS.
- `PYTHONDONTWRITEBYTECODE=1 python3 packaging/audit_assets.py` and `--selftest` -> asset/brand/provenance checks PASS.
- `PYTHONDONTWRITEBYTECODE=1 python3 packaging/apple_release.py selftest` -> D-02/D-14 route PASS.
- `sh scripts/ci.sh --scan-only target/debug/kn` -> `libintl scan: 1 binaries`.
- `shellcheck scripts/ci.sh && sh -n scripts/ci.sh && bash -n scripts/ci.sh` -> exit 0.
- Reviewer: all clauses rerun, PASS (see REVIEW.md)
