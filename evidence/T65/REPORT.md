# Report T65

1. Task, branch `task-T65`, HEAD `7da069e8fe78110a6880e86daa5993fe5380556b` plus this evidence update, tool and model: Grok 4.7. Attempt 3. Product code is the attempt 2 commit `dd4c13a` and was kept. This attempt re-ran the acceptance and traced the supervisor check failure.

2. Environment: Apple silicon (`arm64`), macOS 27.2.1 (26B131), `hw.memsize=19327352832` (18 GiB), `kern.hv_support=1`. `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`. `limactl version 2.3.0` at `/opt/homebrew/bin/limactl`. `container` CLI absent. `sudo` is `Operation not permitted`. Guest image pinned in the Lima config: Alpine 3.24.4 aarch64 cloud, sha512 `a30a4f096adcdc193f27f15b3b6f3e84ec42aa1bc2b98042baa36f48bd9ae9b3175b4f18b8825992eea18304ed90e92d25f74fa6584d4267a4f5bcf8d6defb0d`.

3. Acceptance:

   - Clause: "portable workload runs in the VM with egress allowlist; otherwise BLOCKED with measurements and the host backend stays default."
     - Qualification printed by the test: macOS 27.2.1, major 27, arm64, 19327352832 bytes, hypervisor 1. `os_ok=true`, `ram_ok=true` against macOS 26+ on Apple silicon and 8 GiB. `container_cli=absent`. `limactl=/opt/homebrew/bin/limactl`. `portable_vm=true`.
     - Command:
       ```text
       CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T65/target-t65 cargo test --offline -p knobler-sandbox --lib --test vm -- --nocapture --test-threads=1
       ```
     - Output, deciding lines verbatim:
       ```text
       test host_backend_stays_the_default ... os=macOS version=27.2.1 major=Some(27) arch=arm64 ram_bytes=19327352832 hypervisor=1 os_ok=true ram_ok=true container_cli=absent container_running=false limactl=/opt/homebrew/bin/limactl portable_vm=true detail=portable workloads use the Lima vz guest; Apple container is not running
       ok
       test portable_workload_runs_in_the_vm_with_egress_allowlist ... os=macOS version=27.2.1 major=Some(27) arch=arm64 ram_bytes=19327352832 hypervisor=1 os_ok=true ram_ok=true container_cli=absent container_running=false limactl=/opt/homebrew/bin/limactl portable_vm=true detail=portable workloads use the Lima vz guest; Apple container is not running
       uname status=Some(0) stdout=Linux stderr=
       allow status=Some(0) stdout=knobler-ok stderr=
       unlisted status=Some(0) stdout=unlisted_exit=1 stderr=wget: server returned error: HTTP/1.1 403 Forbidden
       direct status=Some(0) stdout=direct_exit=1 stderr=wget: can't connect to remote host: Network unreachable
       ssh status=Some(1) stdout= stderr=mkdir: can't create directory '/Users/': Permission denied
       restored status=Some(0) stdout=Linux stderr=
       RESULT vm-workload pass portable_vm=1 default_stays_host=1
       ok

       test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 97.95s
       ```
       Library tests in the same command: `ok. 17 passed; 0 failed; finished in 6.90s`.
     - Result: pass. The portable workload ran in a Linux guest. Allowlisted HTTP returned `knobler-ok`. The unlisted host was refused by the egress proxy with 403 and the audit log recorded the deny (the test asserts `example.com` and `"decision":"deny"`). A proxy bypass could not route. The host `~/.ssh` path was not created. After snapshot, destroy and restore, `uname` was Linux. `open_default` stayed the host backend in the same run.

   - Clause: "SEC-02: OS-level confinement of workers (filesystem roots, network egress) independent of worktrees. Accept: 10 forbidden actions (e.g. `~/.ssh` write, unlisted host, `git push --force`) blocked and logged."
     - Result: unverified as a fresh live run of the 10 host actions. Attempt 2 ran `cargo test --offline -p knobler-sandbox --test forbidden forbidden_actions_blocked_and_logged_on_fresh_and_resumed_workers` and recorded `SKIP live suite: kernel will not apply a profile here: exit Some(71): sandbox-exec: sandbox_apply: Operation not permitted`. This session did not re-run that binary. The host path is unchanged aside from `mod vm`. The VM workload above did block the named filesystem and egress examples (`~/.ssh` write, unlisted host logged, direct egress unreachable). `git push --force` is refused before exec by `git_ops_needed` in the library tests (17 passed, including `force_push_is_recognised_in_every_spelling`); it was not re-run inside the guest.

   - `cargo clippy --offline -p knobler-sandbox --all-targets -- -D warnings` and `cargo fmt -p knobler-sandbox --check`: unverified this session. Attempt 2 recorded clippy exit 0 and an empty fmt diff. Product sources are unchanged since that run.

   - Supervisor check (`evidence/T65/CHECKS.txt`, `sh scripts/ci.sh --fast`, exit 1). Reproduced this session:
     ```text
     CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T65/target-t65 cargo test --offline -p knobler-policy --test redact_acceptance real_project_corpus_false_positive_rate_reported -- --nocapture --test-threads=1
     ```
     Deciding lines:
     ```text
     real-project corpus: files=216 lines=51861 bytes=1871644 files_with_fp=3 findings=3 fp_rate_files=1.3889% fp_per_1k_lines=0.0578
       fp: crates/knobler-projects/src/tests.rs:38 [url-credentials]
       fp: crates/knobler-providers/tests/contract.rs:308 [openai-key]
       fp: crates/knobler-store/src/tests.rs:369 [openai-key]
     false-positive rate too high: 1.3889% of files, 0.0578/1k lines
     test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.05s
     ```
     Result: fail for `ci.sh`, and the failing test is outside this task. The three hits are seeded fixtures in other crates' tests. The per-1k-lines rate is under the 0.5 ceiling; the file rate is over 1% because those fixtures are counted in the benign corpus. `main` commit `d3c5666` ("redaction false-positive test counts seeded test fixtures apart") reports them separately. `git merge-tree $(git merge-base HEAD main) HEAD main` prints no conflict. After that merge the corpus assertion is the one already on `main`.

4. Fixture hashes: none. The Alpine image digest is the pin in `crates/knobler-sandbox/src/vm/lima.rs`, copied from Lima 2.3.0's alpine-3.24 template. Lima verifies it when it opens the cached image.

5. Files added or changed (product, commit `dd4c13a`; this attempt changes only evidence):
   - `crates/knobler-sandbox/src/vm/mod.rs` — qualification, `open_default` / `open_portable`, `VmProvider`.
   - `crates/knobler-sandbox/src/vm/lima.rs` — Lima vz guest, mounts limited to profile roots, route and sudo lock.
   - `crates/knobler-sandbox/src/vm/container.rs` — Apple `container` argv (`--internal` network, 1 GiB, cap drop). Used when that service is running.
   - `crates/knobler-sandbox/src/vm/forward.rs` — TCP door from the guest gateway onto the loopback egress proxy.
   - `crates/knobler-sandbox/src/vm/wait.rs` — timed child capture.
   - `crates/knobler-sandbox/src/lib.rs` — `pub mod vm`.
   - `crates/knobler-sandbox/Cargo.toml` — crate description.
   - `crates/knobler-sandbox/tests/vm.rs` — default-backend test and the portable workload.
   - `evidence/T65/CHECKPOINT.md`, `evidence/T65/REPORT.md`.

6. Requests:
   - `Operation not permitted` writing `crates/knobler-policy/tests/redact_acceptance.rs`. The corpus fix belongs to `main` commit `d3c5666`.
   - `Operation not permitted` writing the git directory (`/Users/owner/Developer/KNOBLER/.git`). This session cannot merge `main` into `task-T65`.
   - `Operation not permitted` for `sudo`, so the signed Apple container package was not installed. The guest that ran is Lima's vz driver. `open_portable` prefers `container` when `container system status` reports running.
   - `Operation not permitted` creating `~/.lima`. The provider sets `LIMA_HOME` under `$TMPDIR`.
   - `Operation not permitted` from nested `sandbox-exec` (`sandbox_apply`, exit 71). The host forbidden suite skips.
   - `main` commit `51eea65` merges main into the task branch before checks, so this corpus failure stops once the supervisor process is running that code. `merge-tree` shows the merge is clean. A supervisor started before that commit still checks the unmerged branch and fails the same test.
   - MEMORY: T65's Linux guest is selected on the Mac when macOS is 26 or newer, the CPU is Apple silicon and RAM is at least 8 GiB. A missing `/dev/kvm` is not a reason to block; Darwin is the host.

7. Open risks and the next action: the Apple container boot path is compiled and its argv is unit-tested; it was not executed because the CLI is absent. The guest watcher deletes a returning default route about every 0.2s, and `exec` refuses to start while a default route is present. The door listens on `0.0.0.0` and only forwards to the loopback allowlist proxy. Next action is the supervisor's merge of `main` and a fresh `sh scripts/ci.sh --fast`. No further change to the VM backend.
