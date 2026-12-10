BLOCKED: REL-02 gate fails on the clean revision, so no release can be tagged or built. The fix is in `scripts/` and `docs/`, outside T22's write paths (`evidence/T22/**`). The lead or owner must apply it (see Requests).

# Report T22
1. Task T22 (release), branch `task-T22`, base revision 7a2e5f008edef3954a1d099850d401114e2e9eb6, Claude Code / Sonnet 5.5. Worktree clean at start.
2. Environment: macOS (Darwin 27.2.0). xcodegen at ~/.local/bin, xcodebuild present. cargo-cyclonedx, cargo-deny, syft are not installed.
3. Acceptance
   - "tagged clean build artifacts with SBOM and notices matching the tag are in evidence/T22/"
     - Command: `bash scripts/ci.sh` (full)
     - Output (deciding lines, full output in `evidence/T22/ci-full.txt`):
       ```
       LICENSE VIOLATION: cargo fallible-iterator 0.3.0: MIT/Apache-2.0
       LICENSE VIOLATION: cargo unicode-ident 1.0.27: (MIT OR Apache-2.0) AND Unicode-3.0
       ... (9 violations in total)
       MISSING NOTICE: Component(ecosystem='cargo', name='zeroize', version='1.8.1', ...)
       ... (164 missing notices in total)
       ci: FAIL license allowlist
       ```
     - Result: fail. REL-02 ("THIRD_PARTY_NOTICES matches the SBOM") is not met. The artifact steps were not attempted.
     - `git tag` lists no tags, so there is no tagged revision. Tagging and committing are not permitted for this role.
   - "install, launch and signing expiry are an owner step in T23": not applicable here; unverified (depends on a build).
   - The 9 violations are mostly the checker reading `MIT/Apache-2.0` and `Apache-2.0 / MIT` as non-SPDX strings, plus `Unicode-3.0` (not in the allowlist). Which of those is the real cause is unverified.
4. Fixture hashes: none used.
5. Files added: `evidence/T22/ci-full.txt`, `CHECKPOINT.md`, `REPORT.md`.
6. Requests (outside my paths):
   - `scripts/license_check.py`: normalize legacy `/` separators and `A / B` forms as OR expressions. Owner decision needed on whether `Unicode-3.0` (unicode-ident) joins the allowlist in `docs/DECISIONS.md`; otherwise pin or replace that crate.
   - `docs/THIRD_PARTY_NOTICES.md`: add the 164 missing shipped-dependency entries so it matches `python3 scripts/license_check.py --sbom`. Ideally generate them from the SBOM instead of by hand.
   - Create the release tag on a clean revision after `bash scripts/ci.sh` passes, then rerun T22.
   - Optionally install `cargo-cyclonedx` or `syft` for a standard SBOM format. This needs an owner decision under rule 10 and was not done.
7. Open risks and next action: lead applies the Requests, tags the revision, and reruns T22 to build the Mac artifacts (xcodegen + xcodebuild, signing recorded) with SBOM and notices matching the tag. T23 stays blocked until then.
