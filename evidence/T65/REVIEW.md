# Review T65

Reviewer: claude-api-sonnet (different model from implementer). Branch task-T65.

## Commands and observed output
- `python3 scripts/plan.py scope T65`: "11 files changed, 0 out of scope".
- Accept clause: `CARGO_TARGET_DIR=.../target-t65 cargo test --offline -p knobler-sandbox --lib --test vm -- --nocapture --test-threads=1`
  - lib: 17 passed. vm: 2 passed (149s).
  - Qualification: macOS 27.2.1, arm64, 19327352832 bytes, hypervisor=1, limactl present, portable_vm=true.
  - `uname status=Some(0) stdout=Linux`; `allow ... stdout=knobler-ok`; `unlisted ... HTTP/1.1 403 Forbidden`;
    `direct ... Network unreachable`; `ssh status=Some(1) ... Permission denied`; `restored ... Linux`;
    `RESULT vm-workload pass portable_vm=1 default_stays_host=1`.
- `cargo clippy --offline -p knobler-sandbox --all-targets -- -D warnings`: clean. `cargo fmt -p knobler-sandbox --check`: clean.
- CHECKS.txt: `ci.sh --fast` PASS.

## Test reading
tests/vm.rs really boots the guest through `open_portable`, asserts Linux, allowlisted fetch body, unlisted host not fetched and
audited as deny (audit chain verified), direct egress fails closed, host ~/.ssh not created, and snapshot/destroy/restore works.
`host_backend_stays_the_default` asserts `open_default` returns the host backend. Both halves of the Accept clause are covered.

## Own probe
Checked no leftover Lima/VM processes after the run (none), and `lima.rs` mounts only the profile roots from `config_yaml`
(unit test `lima_yaml_mounts_only_granted_roots` and `home_root_is_refused_before_any_guest_boots` pass in the 17 lib tests).

## Defects
None.

## Open at requirement level
- SEC-02 10-forbidden-action suite on the host backend was not run live here (nested sandbox-exec not permitted in the implementer's
  session); the Apple `container` boot path is compiled and unit-tested only (CLI absent). Neither is in this task's Accept text.

VERDICT: PASS
