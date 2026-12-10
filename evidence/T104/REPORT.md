# Report T104

1. Task T104 (fix T93 finding NEW-1: `confine` dangling-symlink escape), branch `task-T104`, base revision `9a05d9d`, Antigravity CLI with Claude Opus 5.5 (High).
2. Environment: Apple M3 Pro (`Mac15,6`), macOS 27.2.1, rustc 1.100.1 (20ddd0171 2026-11-25), cargo 1.100.1 (3acc79c0c 2026-11-05), Apple Swift 6.4.2 (swift-driver 1.168.6). Cargo used `CARGO_TARGET_DIR=$TMPDIR/knobler-t104-target`, because the task sandbox does not allow writes to the worktree's `target/`.

## What changed

`confine(root, rel)` in `crates/knobler-workspace/src/lib.rs` no longer calls `canonicalize` on a path and pops components off it until the call succeeds. That approach accepted a dangling link: canonicalising `root/link` failed, so the code popped back to `root` and returned `root/link`, and the write then followed the link to `../outside`. The new version walks the path one component at a time, starting at the canonical root, the same way the kernel does:
- each component is checked with `fs::symlink_metadata`. A symlink is expanded with `fs::read_link`, and the parts of its target go back on the stack to be walked. Whether the target exists makes no difference.
- `..`, which only a link target can contain because it is refused in caller paths, can never climb above the canonical root.
- an absolute link target must lie under the canonical root (or under the root as given).
- a walk that follows more than 40 links (the kernel's MAXSYMLINKS) is refused as a loop.
- every component is checked, including those after a missing one, so a target like `gone/../x` cannot land on an escaping link `x`.
- the result is the physical path, with no symlinks in it at the time of the check.

Every refusal is now a Hebrew `Error::Invalid` that says what happened, what was preserved and what to do next. The texts are the public constants `ERR_NOT_RELATIVE`, `ERR_ESCAPES`, `ERR_SYMLINK_ESCAPES` and `ERR_SYMLINK_LOOP`, and none of them contains an inserted value. Before this change all refusals were English. The only daemon caller, `knoblerd/src/workspace/mod.rs:126`, still works; the daemon prefixes its own Hebrew KCP message and isolates the detail.

## 3. Acceptance

### Regression tests: a dangling symlink to `../outside`, a symlink chain and a symlinked parent directory all refuse with a Hebrew error and create nothing outside the root
- Command: `CARGO_TARGET_DIR=$TMPDIR/knobler-t104-target cargo test --offline --locked -p knobler-workspace`
- Tests: `dangling_symlink_to_outside_is_refused` (`link -> ../outside`, `deep/link -> ../../outside-deep`, an absolute dangling link, and writes beneath each), `symlink_chain_leaving_the_root_is_refused` (`a -> b -> c -> ../outside-chain`, `d -> e -> ../outdir` (existing), `up -> sub/../..`, `hop -> sub` + `sub/out -> ../../outside-hop`, `trick -> gone/../out`, loop `l1 <-> l2`), `symlinked_parent_directory_is_refused` (`parent -> ../outdir` (existing), `ghost -> ../nowhere/deep` (dangling), nested `real/inner -> ../../outdir`, multi-level writes beneath each). Each test writes the way a caller does: `confine`, then `create_dir_all(parent)`, then `fs::write`. It asserts `Error::Invalid` with Hebrew text containing "שום קובץ לא נקרא ולא נכתב", and checks that no entry, not even a dangling link, appears beside the root and that `../outdir` stays empty. `links_that_stay_inside_still_resolve` checks that links inside the root still work: a dir alias, a dangling link to a new in-root file, an absolute in-root link, `sub/back -> ../made`, and `self -> .`. `lexical_escapes_are_refused_in_hebrew` covers `..`, absolute paths and NUL.
- Before the fix (`evidence/T104/before-fix.txt`), deciding lines:
  ```
  link: expected a Hebrew refusal, got Ok(".../kw-t104-81937-dangling/root/link")
  a: expected a Hebrew refusal, got Ok(".../kw-t104-81937-chain/root/a")
  parent/new.txt: refusal is not Hebrew: path escapes the project
  test result: FAILED. 11 passed; 5 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s
  ```
- After the fix (`evidence/T104/after-fix.txt`):
  ```
  test tests::dangling_symlink_to_outside_is_refused ... ok
  test tests::symlinked_parent_directory_is_refused ... ok
  test tests::links_that_stay_inside_still_resolve ... ok
  test tests::symlink_chain_leaving_the_root_is_refused ... ok
  test tests::lexical_escapes_are_refused_in_hebrew ... ok
  test tests::confine_refuses_escapes ... ok
  test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.33s
  ```
- result: pass

### The T95 symlink tests still pass
- The T95 tests are Swift tests in `apps/mac/Tests/KnoblerMacTests/WorkspaceSymlinkTests.swift`, which use the Swift `WorkspacePaths` and not this crate. I did not edit them. I ran them with the T95 harness against a SwiftTerm checkout at the pinned revision `ec2cb009ad72ff56ef7046c5977278ea674f4f85`, which matches `apps/mac/Package.resolved`. The checkout came from an existing scratch build and was only read.
- Command: `sh evidence/T95/swiftc-test.sh /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T57/mac-spm/checkouts/SwiftTerm --filter WorkspaceSymlinkTests` (full output in `evidence/T104/t95-symlink-tests.txt`)
  ```
  ✔ Test "a symlinked directory and a symlinked file cannot be read" passed after 0.002 seconds.
  ✔ Test "a link target that climbs out through another link is refused" passed after 0.003 seconds.
  ✔ Test "a dangling directory link that points outside, and a link loop, are refused" passed after 0.003 seconds.
  ✔ Test "writes through a symlink are refused and nothing lands outside" passed after 0.003 seconds.
  ✔ Test "ordinary files and new files inside the project still work" passed after 0.006 seconds.
  ✔ Test run with 5 tests in 1 suite passed after 0.007 seconds.
  exit: 0
  ```
- `swift test --package-path apps/mac` through SwiftPM: unverified. SwiftPM's atomic writes are blocked in a nested sandbox (see `scripts/ci.sh`).
- result: pass (direct-`swiftc` harness)

### Supporting checks (`evidence/T104/clippy-and-daemon.txt`)
- `cargo clippy --offline --locked -p knobler-workspace --all-targets -- -D warnings` → `clippy exit: 0`
- `cargo test --offline --locked -p knoblerd --test workspace` → `test result: ok. 3 passed; 0 failed; 1 ignored` (the ignored test needs rust-analyzer on PATH)
- `cargo fmt --check -p knobler-workspace` → exit 0
- Full `scripts/ci.sh --fast`: unverified, not run.

### SEC-02 (10 forbidden actions blocked and logged)
- T104 covers only the workspace-path part of filesystem confinement. The other forbidden actions and the logging belong to other tasks; I did not check them here.

## 4. Fixture hashes
- None. All fixtures are temporary directories created and removed by the tests.

## 5. Files added or changed
- `crates/knobler-workspace/src/lib.rs`: `confine` rewritten as a component-wise symlink walk; Hebrew refusal constants; regression tests.
- `evidence/T104/CHECKPOINT.md`, `REPORT.md`, `before-fix.txt`, `after-fix.txt`, `clippy-and-daemon.txt`, `t95-symlink-tests.txt`: evidence.

## 6. Requests
- `python3 scripts/plan.py scope T104` fails with `KeyError: 'T104'`, because T104 is not in this worktree's `IMPLEMENTATION_TODOS.md` at `9a05d9d`. `git status --short` shows changes only in `crates/knobler-workspace/src/lib.rs` and `evidence/T104/`.
- The tool's own command sandbox could not start inside the supervisor sandbox (`sandbox-exec: sandbox_apply: Operation not permitted`), so commands ran directly under the supervisor's OS sandbox. A write to `target/` in the worktree was denied (`Operation not permitted ... target4NCIde`); I built in `$TMPDIR` and did not work around the denial.
- MEMORY: cargo in a task sandbox: `CARGO_TARGET_DIR=$TMPDIR/knobler-<id>-target cargo test --offline --locked -p <crate>` works without touching root `target/` or `Cargo.lock`.

## 7. Open risks and the next action
- TOCTOU: a link swapped in between `confine` and the caller's write is not covered. A path check cannot prevent this; closing it needs `openat`/`O_NOFOLLOW`-style I/O at the write site.
- The check is conservative. A link target that leaves the root and comes back (`../root/x`), or an absolute target spelled through a different alias of the root, is refused.
- Next: independent review reruns the commands above.
