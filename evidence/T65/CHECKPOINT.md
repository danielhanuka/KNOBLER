# Checkpoint T65 — 2026-12-06 05:36 IST — Grok 4.7
## Done
- Linux VM backend is `crates/knobler-sandbox/src/vm/`. `vm::open_default` is always the host backend. `vm::open_portable` uses a guest only when OS, RAM and a runtime qualify. On this Mac that runtime is Lima 2.3.0 `vz` (`container` CLI absent). `LIMA_HOME` is a short directory under `$TMPDIR`.
- Acceptance re-run this session (code unchanged since `dd4c13a`): guest `uname` is Linux, allowlisted `wget` returned `knobler-ok`, `example.com` via the proxy got HTTP 403 and an audit deny, direct `wget -Y off` got `Network unreachable`, a write to the host `~/.ssh` path failed with `Permission denied` and created no host file, and a restored guest printed `Linux`. `open_default` stayed `Host`. Lib tests: 17 passed. VM tests: 2 passed in 97.95s.
- `evidence/T65/CHECKS.txt` fails in `crates/knobler-policy/tests/redact_acceptance.rs` (`real_project_corpus_false_positive_rate_reported`). Reproduced: 216 files, 3 hits, 1.3889% of files, 0.0578/1k lines. Hits are only `crates/knobler-projects/src/tests.rs:38`, `crates/knobler-providers/tests/contract.rs:308`, `crates/knobler-store/src/tests.rs:369`. No T65 file is in that list.
- `main` (`0697901`) already has the corpus fix (`d3c5666`, test sources stay out of the benign corpus) and runs checks after merging main (`51eea65`). `git merge-tree` of `task-T65` with `main` reports no conflicts. Writing `crates/knobler-policy/**` and the git directory is `Operation not permitted` here.
## Next
- Supervisor: merge `main` into `task-T65` (the `update_from_base` step from `51eea65`) and rerun `sh scripts/ci.sh --fast`. Do not rebuild the VM backend.
## Decisions
- Host stays the default provider. The VM is only `open_portable`.
- RAM floor is 8 GiB. Guest memory request is 1 GiB.
- Do not vendor Apple container or Lima. Shell out to the installed CLI.
- Fail closed when the Lima guest still has a default route or passwordless sudo.
- The corpus test is not this task's file. Leave it for the main commit that already fixes it.
## Open questions / blockers
- This session cannot merge `main` and cannot edit the policy test. If the running supervisor was started before `51eea65`, it still checks this branch without that merge, and the same corpus test fails again until the supervisor process is restarted on current `main`.
## How to verify what is done
- `CARGO_TARGET_DIR="$TMPDIR/target-t65" cargo test --offline -p knobler-sandbox --lib --test vm -- --nocapture --test-threads=1` -> `RESULT vm-workload pass`, 17 lib passed, 2 vm passed.
