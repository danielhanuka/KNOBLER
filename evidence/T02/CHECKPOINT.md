# Checkpoint T02 — 2026-12-06 — Claude Code, Sonnet 5.5
## Done
- Cargo workspace `crates/Cargo.toml` (members `*` + `knobler-providers/sim`): 14 lib crates, `knoblerd`, `kn`, sim provider skeleton.
- `apps/KnoblerKit` Swift package; `apps/mac|ios/project.yml` (XcodeGen) with App/Features skeletons.
- `web/` npm workspace (surface, app, spikes/*), dependency-free.
- `scripts/ci.sh [--fast]`, `license_check.py` (+`--selftest` seeded GPL), `advisory_check.py`, `contract_drift.py`, `perf_smoke.py`; `docs/THIRD_PARTY_NOTICES.md`.
## Next
- Lead applies the root Cargo.toml request in REPORT.md.
## Decisions
- Workspace lives in crates/ because root Cargo.toml is outside T02 paths (EPERM).
## Open questions / blockers
- Root Cargo.toml needed for `cargo build --workspace` from the repo root.
## How to verify what is done
- `scripts/ci.sh --fast` -> PASS; `python3 scripts/license_check.py --selftest` -> PASS

## Attempt 2 (2026-12-06)
- Re-ran `scripts/ci.sh --fast` -> `ci: PASS in 2s`; `cargo build --manifest-path crates/Cargo.toml --workspace --quiet` rc=0. The CHECKS.txt cargo failures were the supervisor sandbox denying `crates/target` locks, plus no root manifest.
- Root `Cargo.toml` still EPERM (`touch Cargo.toml: Operation not permitted`). Not worked around. Blocker remains: lead must add it (REPORT.md Requests).

## Attempt 3 (2026-12-06)
- `scripts/ci.sh --fast` PASS again. Root Cargo.toml still EPERM; task BLOCKED on lead action (REPORT.md Requests). No further changes made.

## Attempt 4 (2026-12-06)
- `scripts/ci.sh --fast` PASS. Root Cargo.toml still EPERM; BLOCKED on lead (REPORT.md Requests). No code changes.

## Attempt 5
- Root Cargo.toml/Cargo.lock created (now permitted); crates/Cargo.toml removed; scripts updated. ci --fast PASS. Remaining: plain root build needs ./target (sandbox EPERM), verify outside sandbox.

## Independent review (Codex GPT-6)
- Scope rerun flagged root Cargo.toml and Cargo.lock. Xcode and XcodeGen are unavailable.
- Next: rebuild a clean export and exercise the license gate with an independent fixture.
- Clean export: Rust, npm, plan validation and fast CI passed in 2 s. SwiftPM was blocked by sandbox permissions. App builds remain blocked on T03.
- License acceptance: full CI's license step rejected an npm GPL lockfile entry. A GPL Rust path dependency under crates/ passed the license step. The explicit allowlist also admits Unicode-3.0 and the parser accepts trailing garbage.
- Shared manifests: a new Rust workspace crate and module built from the export without shared manifest edits. Swift package and app source discovery reviewed statically.
- REL-02: Cargo metadata reported 17 workspace members and no external packages. No web lockfile or separate SBOM was present.
- REL-05: The current companion files exist. The rest of the plan's document set is assigned to T05. No tag exists for revision comparison.
- Next: return REVIEW.md to the supervisor. No product code changes.

## Attempt 6
- Scope passes after the lead reconciled the ledger with the root Cargo files.
- Clean export plus current patch: root Cargo build and plan validation passed. Fast CI passed in 2 s.
- Full CI invoked SwiftPM separately from Xcode. SwiftPM and the supervisor selftest failed at nested `sandbox-exec: sandbox_apply: Operation not permitted`. App builds remain blocked on T03.
- License parser now consumes the full expression and uses the exact allowlist. A workspace-member GPL fixture fails the built-in selftest probe as intended. SBOM output is empty and checked against the notices; XcodeGen is pinned to its 2.46.0 release archive.
- Next: run independent GPL fixtures through full CI and check source discovery again in the export.
- Full CI returned 1 for both the independent GPL Rust workspace/path dependency and the GPL npm lock entry.
- A new Cargo crate and module compiled, and a newly added web spike's build detected an invalid source file then passed when corrected. Shared manifests were untouched for these source-discovery probes.
- The pinned XcodeGen archive hash and version were verified. Generation was blocked by macOS denying the tool a temp-file write, so Apple source discovery is unverified at runtime.
- Next: lead reruns full CI in a session that permits nested `sandbox-exec` and macOS temporary-file writes. T03 supplies full Xcode for the app builds.
- review attempt 3 done: PASS
