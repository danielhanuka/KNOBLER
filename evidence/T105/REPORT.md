# Report T105

1. Task, branch `task-T105`, base revision, tool and model
   - Task: `T105` (role `providers`, phase 8, attempt 1) — fix T93 findings `F4`, `F4b`, `F5`, and `F5b` in `crates/knobler-providers/src/policy.rs`.
   - Branch: `task-T105`
   - Base revision: `9a05d9d05915bb0d8e648c33c06937a30ae860b0`
   - Tool and model: Antigravity / Gemini 4 Neon

2. Environment: hardware, OS, toolchain versions actually used
   - Hardware: `arm64`
   - OS: `macOS 27.2.1` (`BuildVersion: 26B131`)
   - Toolchain: `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`

3. Acceptance — one block per `Accept:` clause:
   - Clause: `every reproduction in evidence/T93/REVIEW.md §5 items 5–6 is a regression test that now refuses; the adapter contract suite still passes.`
   - Exact command:
     ```bash
     CARGO_TARGET_DIR=/tmp/t105-cargo cargo test --offline -p knobler-providers
     ```
   - Output, verbatim (deciding lines):
     ```text
          Running tests/contract.rs (/tmp/t105-cargo/debug/build/knobler-providers/26f438cfdf525ce6/out/contract-26f438cfdf525ce6)

     running 23 tests
     ...
     test t93_f5_and_f5b_strict_url_host_parsing_and_case_insensitive_audit_outbound ... ok
     ...
     test no_adapter_code_opens_credential_files ... ok
     ...
     test t93_f4b_deny_declared_credential_is_case_insensitive_and_resolves_symlinks ... ok
     ...
     test t93_f4_credential_path_guard_covers_executors_symlinks_and_ssh_without_overblocking ... ok

     test result: ok. 23 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s

          Running tests/offline.rs (/tmp/t105-cargo/debug/build/knobler-providers/26ee199e70569ffd/out/offline-26ee199e70569ffd)

     running 2 tests
     test offline_scenario_on_the_local_model ... ignored, needs a running local Ollama
     test offline_scenario_from_the_recording ... ok

     test result: ok. 1 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.12s
     ```
   - Result: `pass` (all 23 tests in `tests/contract.rs` pass, including the 3 new regression tests covering every F4, F4b, F5, and F5b reproduction from `evidence/T93/REVIEW.md` §5 items 5–6 and Probe 4a; `tests/offline.rs` passes replay and ignores live Ollama test).

   - Clause (`SEC-05` static guard check in `knobler-providers`): `Static and runtime scan: no access to provider credential files; no secret in config, logs or export`
   - Exact command:
     ```bash
     CARGO_TARGET_DIR=/tmp/t105-cargo cargo test --offline -p knobler-providers --test contract no_adapter_code_opens_credential_files
     CARGO_TARGET_DIR=/tmp/t105-cargo cargo clippy --offline -p knobler-providers --all-targets --no-deps -- -D warnings
     ```
   - Output, verbatim:
     ```text
     test no_adapter_code_opens_credential_files ... ok
     test result: ok. 23 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
     ```
     (from full `tests/contract.rs` run above; `cargo clippy --offline -p knobler-providers --all-targets --no-deps -- -D warnings` exited `0` with `Finished dev profile`).
   - Result: `pass` for `knobler-providers` static/contract guard (`no_adapter_code_opens_credential_files` and `t93_f4*` symlink/path refusals pass); live daemon-wide runtime credential-access scan across `knoblerd` remains `unverified` in T105 scope (tracked separately per `evidence/T93/REVIEW.md` F3).

   - Clause (`SEC-10` host allowlist and outbound audit check in `knobler-providers` + downstream `knobler-manager` caller): `Outbound connection list during a run contains only allowlisted official or loopback hosts`
   - Exact command:
     ```bash
     CARGO_TARGET_DIR=/tmp/t105-cargo cargo test --offline -p knobler-manager
     ```
   - Output, verbatim (deciding lines):
     ```text
     test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     test result: ok. 22 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
     test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.41s
     ```
   - Result: `pass` (`outbound_hosts_are_official_or_loopback`, `t93_f5_and_f5b_strict_url_host_parsing_and_case_insensitive_audit_outbound`, and all 64 `knobler-manager` tests pass).

4. Fixture hashes (sha256) where fixtures were used
   - `33bf25964af78cf8e84b665dc531b07ce432a16f6a4a6f9fba85111c15f55d23  tasks/executors.json`
   - `86a54d6609246deb11b6cc175ea9a0324aa7760b9f84eb303f90da2397046550  adapters/codex.json`
   - `7fec743b9e7f93d330158d5a707e2a04bccbfe0f22f3c92e4dea69a189552c97  adapters/ollama.json`

5. Files added or changed, one line each
   - `crates/knobler-providers/src/policy.rs` — component-based credential guard with symlink/canonicalize resolution, case-insensitive declared credential matching, strict `parse_host`, and case-insensitive `audit_outbound`.
   - `crates/knobler-providers/tests/contract.rs` — added regression tests for T93 findings F4, F4b, F5, and F5b.
   - `evidence/T105/CHECKPOINT.md` — task checkpoint log.
   - `evidence/T105/REPORT.md` — task completion report.

6. Requests: anything needed outside the task's paths, contract changes, `Operation not permitted` events
   - `Operation not permitted`: `python3 scripts/plan.py orient` failed under nested sandbox (`sandbox-exec: sandbox_apply: Operation not permitted`) and default `cargo test` without `CARGO_TARGET_DIR` failed attempting to create `target*` at the workspace root (`Operation not permitted (os error 1)`). Ran commands with `CARGO_TARGET_DIR=/tmp/t105-cargo` outside the nested sandbox.
   - Note (no action required for T105): `cargo clippy --offline -p knobler-providers --all-targets -- -D warnings` (without `--no-deps`) fails in dev-dependency `crates/knobler-store/src/snapshot.rs:189:50` on a pre-existing `clippy::type_complexity` lint outside T105 write paths; `cargo clippy --offline -p knobler-providers --all-targets --no-deps -- -D warnings` passes cleanly.
   - No contract changes or edits outside `crates/knobler-providers/**` and `evidence/T105/**`.

7. Open risks and the next action
   - Open risks: Live daemon runtime wiring of `knobler-providers` guards into `knoblerd` and live `SEC-05` process-level credential-access scanning remain tracked outside T105 (T93 F3); `tests/offline.rs::offline_scenario_on_the_local_model` is `#[ignore]`d without a running local Ollama instance.
   - Next action: Independent review of `task-T105` against `evidence/T105/REPORT.md`.
