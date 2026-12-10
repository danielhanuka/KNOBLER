# Review T110
Reviewer: Claude Code / claude-opus-5-5. The implementer was claude-sonnet-5-5. Base `d64cfef`, head `0d3b34f`. Cargo target `$TMPDIR/t110-review-target`, because `target/` in the worktree is not writable.

## Rebuild and full run
- `cargo build --offline --locked -p knoblerd -p kn` → `Finished dev profile`.
- `cargo test --offline --locked -p knoblerd -p kn` → every `test result: ok`, 0 failed. Counts: kn adapters 4, acceptance 1, daily 3, phone 5; knoblerd lib 5, bin 24 (1 ignored), daemon 2, daily 3, exec 15, guard 8, media 4, notify 3, notify_sim 2, workspace 3 (1 ignored).
- `python3 scripts/plan.py scope T110` → `8 files changed, 0 out of scope`.
- `evidence/T110/CHECKS.txt` → `CHECKS: PASS`.

## Accept clauses
1. **An uninstalled Ollama model is refused with a Hebrew error, and the stored choice is unchanged.** PASS.
   - Test `an_ollama_model_that_is_not_installed_is_refused_and_the_stored_choice_stays ... ok`.
   - Live run: real Ollama 0.40.21 under the daemon started with `env -i PATH=/usr/bin:/bin:/usr/sbin:/sbin`.
     - `kn adapter select --adapter ollama --model qwen2.5-coder:1.5b` (installed) → `הבחירה נשמרה`, exit 0.
     - `... --model nope:x` → `המודל ⁨nope:x⁩ אינו מותקן, ולכן הבחירה לא נשמרה. הבחירה הקודמת נשארה. ...`, exit 1.
     - After the refusal, `adapter-selection` still holds `{"adapter":"ollama","model":"qwen2.5-coder:1.5b"}`.
   - Adversarial: `--model qwen2.5-coder` (no tag, so it means `:latest`, which is not installed) → refused, exit 1. This is correct.
2. **`kn doctor` marks ollama not eligible while its server is unreachable.** PASS.
   - Test `doctor_marks_ollama_not_eligible_while_its_server_is_unreachable ... ok`. The test uses a fake `ollama` and checks:
     - the line starts with `✗` and says `אינו מוצע לבחירה`, and `kn doctor` exits 1;
     - ollama is absent from `adapter list`;
     - selection is refused with Hebrew text;
     - ollama is eligible again when the server returns, without a daemon restart.
   - `rpc::tests::an_unreachable_server_is_refused_before_anything_is_dispatched ... ok`.
   - I did not stop the owner's real Ollama server to check this live: unverified live, covered by the test.
3. **A failed gate is reported as a gate failure, not `provider_unavailable`.** PASS.
   - Test `rpc::tests::a_failed_gate_is_reported_as_a_gate_failure_not_a_provider_failure ... ok`. It checks kind `policy_denied` and message `GATE_FAILED` (Hebrew, names the gate).
   - Code reading: a gate failure is detected from the `alone:` and `queue:` reasons that `exec.rs::gate` produces (`exec.rs:813`, `exec.rs:940`). Worker and provider failures still map to `provider_unavailable`.
4. **Under the LaunchAgent PATH, adapter binaries in `/opt/homebrew/bin` or `/usr/local/bin` are found without a user shell, and `kn doctor` shows the absolute path.** PASS.
   - The plist written in `crates/knoblerd/src/lib.rs` has no `EnvironmentVariables` key, so the daemon gets the launchd default PATH.
   - Tests pass: `providers::tests::a_binary_outside_the_launchd_path_is_found_in_a_fallback_directory`, `doctor_shows_the_resolved_absolute_path_of_the_adapter_binary`, and `under_the_launchd_path_a_homebrew_install_is_found_without_a_shell`. The last one really ran here, because `/opt/homebrew/bin/ollama` exists.
   - Live run with `env -i PATH=/usr/bin:/bin:/usr/sbin:/sbin`: `kn doctor` →
     `✓ מתאם (adapter): ⁨ollama⁩ כשיר לבחירה (⁨ollama version is 0.40.21⁩); ... נתיב: ⁨/opt/homebrew/bin/ollama⁩.`
     It also shows `נתיב: ⁨/opt/homebrew/bin/codex⁩`. There is no `No such file or directory`.
   - Adversarial run with `PATH=<tmp>/bin:relbin:/usr/bin:...`, where `<tmp>/bin/ollama` is a non-executable file (mode 644) and `<tmp>/bin/codex` is a directory. Both entries were skipped and the relative PATH entry was ignored. Doctor resolved `/opt/homebrew/bin/ollama` and `/opt/homebrew/bin/codex`.

## Defects (none block the verdict)
- Minor: in `execute_model_steps`, any `ExecError::Denied(_)` on a retry run (`run > 1`) is labelled `gate_failed`. That includes a scope denial or a policy denial. In practice a retry exists only after a gate failure, so the label is accurate, but the match is broader than the comment says.
- Note: the frozen `ErrorKind` has no gate kind, so a gate failure travels as `policy_denied` with gate-specific text. A distinct kind would need a contract change. The implementer listed this under Requests, which is correct.
- Note: `kn doctor` and `adapter list` now run one version probe per eligible adapter on every call.

## Open at requirement level
- ORC-02 is also served by other tasks: client pickers that show only eligible adapters, and recording the executor per session. Not judged here.

VERDICT: PASS
