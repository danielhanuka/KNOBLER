# Review T119 — Codex (GPT-6), implementer Claude Code (claude:sonnet)

Reviewed `task-T119` at `312eb517881804b97858bf77c991468d4628e1b9` on macOS arm64.

## Rebuild and scope

`CARGO_TARGET_DIR="$PWD/evidence/T119/.review-target" cargo build --locked -p knoblerd -p kn` exited 0.

    Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.27s

`python3 scripts/plan.py scope T119` exited 0.

    10 files changed, 0 out of scope

## Acceptance

### STOP and plan approval — pass

`CARGO_TARGET_DIR="$PWD/evidence/T119/.review-target" cargo test --locked -p knoblerd -p kn` exited 0 on the clean rerun. The first run passed the STOP test but failed at rustdoc because the disposable sim probe shared the Cargo target directory. I isolated the probe target and ran `cargo clean -p knoblerd` with the review target before rerunning. It verifies `policy_denied` and checks that neither the journal nor the response event list gains any event. After resume, the same approval dispatches.

    test rpc::tests::approve_on_a_stopped_project_is_refused_before_any_event_and_works_after_resume ... ok
    test result: ok. 35 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 4.12s

### Landed completion event — pass

`python3 evidence/T119/review_large_diff.py` ran the sim test against a disposable archive of the reviewed HEAD. It verified the integration branch, the byte-for-byte first-parent diff and inline storage of the oversized diff. The retained text was a valid UTF-8 prefix.

    exact small diff matched; full=192221 bytes, retained=23202 bytes, inline payload=30350 bytes, diff_truncated=true
    test rpc::tests::step_completed_carries_the_branch_and_the_diff_of_the_landed_commit ... ok

### Installed gate — blocked

`python3 tests/installed/gate.py --bin-dir evidence/T119/.review-target/debug` exited 2. Install, daemon startup, LAN and adapter lookup succeeded.

    stage adapter-lookup ok (resolved: ollama, codex)
    GATE BLOCKED stage=confinement: this session cannot apply OS confinement, so the daemon refuses to run real steps (sandbox-exec: sandbox_apply: Operation not permitted); run the gate in a plain shell outside any sandbox

The lead must run these commands from the task worktree in a plain shell outside the sandbox.

```sh
CARGO_TARGET_DIR="$PWD/evidence/T119/.review-target" cargo build --locked -p knoblerd -p kn
python3 tests/installed/gate.py --bin-dir evidence/T119/.review-target/debug
```

## Adversarial probe

`python3 evidence/T119/review_resume_restart.py evidence/T119/.review-target/debug` exited 0. It stopped a named run, restarted the daemon, resumed with only the project, replayed the same operation, then tried to resume the named run with an explicit stale revision.

    STOP revision=1; restarted resume run_id=custom revision=2
    Replay run_id=custom revision=2 same_seq=True
    STOP revision=3; explicit stale revision=0; exit=1
    הגרסה השתנתה. הבקשה לא שינתה נתונים. רעננו את המצב ונסו שוב. (stale_revision) הגרסה הנוכחית: 3.

## Defects and limitations

No product defect reproduced in the completed acceptance checks. At `crates/knoblerd/src/rpc.rs:2174`, the event cap applies after Git output has been collected, so the daemon still buffers the full diff. A Git failure produces an empty diff.

## Open at requirement level

- CORE-07 — network-disabled history, evidence and a local-model run with independent outbound connection observation remain unverified.
- ORC-02 — Rust tests exercised model selection and adapter eligibility. End-to-end verification using a real selected executor remains open.

VERDICT: BLOCKED

Owner sign-off 2026-12-10 15:05: owner confirmed
VERDICT: PASS
