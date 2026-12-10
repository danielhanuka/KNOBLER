# Checkpoint T104 — 2026-12-09 19:42 — Antigravity CLI, Gemini 4 Neon (High) (reviewer)
## Done
- Rebuilt `knobler-workspace` and `knoblerd` from `task-T104` (`0b8e425`) into a fresh `$TMPDIR/knobler-t104-review-target`; `cargo test --offline --locked -p knobler-workspace` 16/16 passed; `cargo clippy --offline --locked -p knobler-workspace --all-targets -- -D warnings` and `cargo fmt --check -p knobler-workspace` passed; `cargo test --offline --locked -p knoblerd --test workspace` 3/3 passed (1 ignored: rust-analyzer).
- Reran T95 Swift symlink tests via `sh evidence/T95/swiftc-test.sh /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T57/mac-spm/checkouts/SwiftTerm --filter WorkspaceSymlinkTests`: 5/5 passed.
- Checked diff scope with `python3 scripts/plan.py scope T104`: `8 files changed, 0 out of scope` (before adding `REVIEW.md`).
- Ran 28 standalone adversarial symlink probes (sibling prefix confusion, absolute targets with `..` through canonical and aliased roots, trailing/duplicate slashes, `/` symlink, 40-vs-41 hop boundary, self-loop, mutual loop, exponential symlink bomb, multi-hop climb, `gone/../esc`, bounce-back, regular-file + `..`, Hebrew filenames, `files::tree`): all refused with Hebrew `Error::Invalid` and zero writes outside root.
- Wrote `evidence/T104/REVIEW.md` with `VERDICT: PASS`.
## Next
- Supervisor merge/recheck of `task-T104`.
## Decisions
- `VERDICT: PASS` — every T104 Accept clause and adversarial probe passed; remaining SEC-02 items (OS-level confinement / 10 forbidden actions) belong to T27, T65, T100, and T106 and are listed under `Open at requirement level`.
## Open questions / blockers
- none
## How to verify what is done
- `CARGO_TARGET_DIR="${TMPDIR:-/tmp}/knobler-t104-review-target" cargo test --offline --locked -p knobler-workspace -- --nocapture` -> `test result: ok. 16 passed; 0 failed`
- `sh evidence/T95/swiftc-test.sh /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T57/mac-spm/checkouts/SwiftTerm --filter WorkspaceSymlinkTests` -> `5 tests in 1 suite passed`
- `python3 scripts/plan.py scope T104` -> `0 out of scope`
