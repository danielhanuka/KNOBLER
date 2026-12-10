# Review T91

## Commands and observed output (all rerun by reviewer)
- `python3 scripts/license_check.py --selftest` -> `license selftest: PASS (seeded GPL Cargo and transitive vendored npm dependencies rejected; 12 shipped npm modules)`
- `python3 scripts/license_check.py` -> `license check: ok (allowlist, pins and notices match 180 SBOM components)`
- `python3 packaging/update.py selftest` -> `update selftest: PASS (v1 -> v2 -> rollback v1; data sha256:8c1e...0c5 unchanged; tampered archive and extra installed file rejected)`
- `python3 packaging/apple_release.py selftest` -> PASS (D-02/D-14 defaults; unsafe notarization and missing team rejected)
- `python3 packaging/audit_assets.py` -> `asset audit: ok (0 shipped assets; product branding clean)`; `--selftest` PASS
- `python3 scripts/plan.py scope T91` -> `34 files changed, 0 out of scope`
- CHECKS.txt: `sh scripts/ci.sh --fast` PASS, includes `libintl scan: 9 binaries`, scan selftest ok.

## Adversarial (done on a scratch `git archive` copy, since the worktree is read-only outside evidence/; copy deleted afterwards)
- Changed the first `"MIT"` in `packaging/dependency-pins.json` to `GPL-3.0-only` -> `LICENSE VIOLATION: swiftpm swiftterm 1.99.5: GPL-3.0-only`, plus MISSING/STALE NOTICE, rc=1. Non-allowlisted dependency fails the check; CI invokes it.
- Appended a stray line to `packaging/THIRD_PARTY_NOTICES.md` -> check still ok (rc=0). Trailing junk is tolerated; row mismatch is caught (see STALE/MISSING above). Minor, not an Accept failure.

## Accept clauses
- Non-allowlisted dependency fails CI: PASS (selftest + real-pins mutation).
- Update then rollback leaves data intact: PASS (selftest; data hash unchanged, tamper rejected).
- REL-02 notices match SBOM: PASS. REL-06 libintl scan + asset audit: PASS.

## Defects
- None blocking. Nit: notices checker ignores non-table trailing text.

## Open at requirement level
- REL-01: signed install on Mac/iPhone from a tagged revision, signing expiry recording on real devices, notarization: needs owner device/Apple account (packaging/RELEASE.md). Not in this task's Accept.
- Full `bash scripts/ci.sh` (apps/mac SwiftPM skipped in sandbox) and hosted release.yml run unverified.
- No libghostty artifact exists yet; `-Di18n=false` must be enforced when it is built.

VERDICT: PASS
