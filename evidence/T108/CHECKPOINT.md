# Checkpoint T108 — 2026-12-10 — OpenCode, GPT-6 Luna (review)
## Done
- Accept clause: independently rebuilt `knoblerd` with `CARGO_TARGET_DIR="$PWD/evidence/T108/cargo" cargo build -p knoblerd`; real-daemon direct XCTest rerun passed 7/7, including create, same-client reopen, fresh-client reopen and symlink adversarial case.
- SwiftPM rerun attempts for both `apps/KnoblerKit` and `apps/mac` failed before manifest evaluation with `sandbox-exec: sandbox_apply: Operation not permitted`; the lead must rerun the exact `swift test` commands outside this sandbox.
- Harness assertions are present in SwiftPM test targets; historical evidence/T102 archive remains intact. Adversarial checks and `python3 scripts/plan.py scope T108` completed; REVIEW.md written with BLOCKED verdict pending outside-sandbox SwiftPM reruns.
## Next
- Lead runs the two SwiftPM test commands in REVIEW.md outside the sandbox, then reruns review/checks if needed.
## Decisions
- Reviewer is read-only on product files; only evidence/T108 may be written.
## Open questions / blockers
- SwiftPM acceptance condition remains for lead; from repo root outside the sandbox run `cargo build -p knoblerd`, `KNOBLERD_BIN="$PWD/target/debug/knoblerd" swift test --package-path apps/KnoblerKit`, then `swift test --package-path apps/mac`.
## How to verify what is done
- `CARGO_TARGET_DIR="$PWD/evidence/T108/cargo" KNOBLER_TEST_TMP="$PWD/evidence/T108/test-tmp" bash evidence/T108/run-direct-xctest.sh` -> `Executed 7 tests, with 0 failures`.
