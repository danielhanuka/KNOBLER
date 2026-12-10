# Review T104 — Antigravity CLI, Gemini 4 Neon (High) (implementer: agy-claude:claude-opus-5-5-high)

## 1. Rebuilt from the task branch at `0b8e4259e7dcc136f9dd0fd40b7e94cec77fbea2` (`task-T104`)

- `CARGO_TARGET_DIR="${TMPDIR:-/tmp}/knobler-t104-review-target" cargo test --offline --locked -p knobler-workspace -- --nocapture`
  - `Finished 'test' profile [unoptimized + debuginfo] target(s) in 2.09s`
  - `test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s`
- `CARGO_TARGET_DIR="${TMPDIR:-/tmp}/knobler-t104-review-target" cargo test --offline --locked -p knoblerd --test workspace`
  - `Finished 'test' profile [unoptimized + debuginfo] target(s) in 8.62s`
  - `test result: ok. 3 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.11s` (`real_rust_analyzer_definition` ignored: needs `rust-analyzer` on PATH)
- `CARGO_TARGET_DIR="${TMPDIR:-/tmp}/knobler-t104-review-target" cargo clippy --offline --locked -p knobler-workspace --all-targets -- -D warnings && cargo fmt --check -p knobler-workspace`
  - `Finished 'dev' profile [unoptimized + debuginfo] target(s) in 1.06s` (exit 0)
- Supervisor checks in `evidence/T104/CHECKS.txt` (`sh scripts/ci.sh --fast`): `CHECKS: PASS` (`ci: PASS in 140s (--fast)`).

## 2. Each `Accept:` clause rerun by me

### Clause 2a: regression tests for a dangling symlink to `../outside`, a symlink chain and a symlinked parent directory all refuse with a Hebrew error and create nothing outside the root
- Command: `CARGO_TARGET_DIR="${TMPDIR:-/tmp}/knobler-t104-review-target" cargo test --offline --locked -p knobler-workspace -- --nocapture`
- Verbatim output:
  ```
  test tests::confine_refuses_escapes ... ok
  test tests::lexical_escapes_are_refused_in_hebrew ... ok
  test tests::dangling_symlink_to_outside_is_refused ... ok
  test tests::symlinked_parent_directory_is_refused ... ok
  test tests::links_that_stay_inside_still_resolve ... ok
  test tests::symlink_chain_leaving_the_root_is_refused ... ok
  test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s
  ```
- Code audit verified: `crates/knobler-workspace/src/lib.rs` walks each component with `fs::symlink_metadata` + `fs::read_link`, never climbs above `canonical_root`, validates absolute targets via component-wise `strip_prefix`, caps total hops at `MAX_SYMLINK_HOPS = 40`, checks components even after missing ones, and emits Hebrew `Error::Invalid` constants (`ERR_NOT_RELATIVE`, `ERR_ESCAPES`, `ERR_SYMLINK_ESCAPES`, `ERR_SYMLINK_LOOP`) meeting `docs/HEBREW_UX.md` rule 10 (what happened, what was preserved, what to do next, plain gender-neutral Hebrew with English technical term beside Hebrew).
- Result: pass

### Clause 2b: the T95 symlink tests still pass
- Command: `sh evidence/T95/swiftc-test.sh /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T57/mac-spm/checkouts/SwiftTerm --filter WorkspaceSymlinkTests`
- Verbatim output:
  ```
  SwiftTerm checkout: ec2cb009ad72ff56ef7046c5977278ea674f4f85
  built: SwiftTerm KnoblerKit KnoblerMac Knobler
  ✔ Test "a symlinked directory and a symlinked file cannot be read" passed after 0.002 seconds.
  ✔ Test "a link target that climbs out through another link is refused" passed after 0.002 seconds.
  ✔ Test "a dangling directory link that points outside, and a link loop, are refused" passed after 0.003 seconds.
  ✔ Test "writes through a symlink are refused and nothing lands outside" passed after 0.004 seconds.
  ✔ Test "ordinary files and new files inside the project still work" passed after 0.005 seconds.
  ✔ Suite "Workspace confinement (T95: symlink escape from T54 review)" passed after 0.006 seconds.
  ✔ Test run with 5 tests in 1 suite passed after 0.006 seconds.
  ```
- Note: `swift test --package-path apps/mac` via SwiftPM is `unverified` inside the nested Seatbelt sandbox (same reason `scripts/ci.sh` skips it), so the direct-`swiftc` T95 harness was used against the pinned SwiftTerm revision (`ec2cb009ad72ff56ef7046c5977278ea674f4f85`).
- Result: pass

## 3. Scope
- Command: `python3 scripts/plan.py scope T104`
- Verbatim output (prior to adding `REVIEW.md`): `8 files changed, 0 out of scope` (only `crates/knobler-workspace/src/lib.rs` and `evidence/T104/*` changed vs `main`).

## 4. Adversarial probe
- Compiled and executed a standalone Rust probe binary against the freshly built `libknobler_workspace.rlib` in a temporary directory (28 refusal cases + 3 positive boundary cases + `files::tree` caller checks):
  - Sibling prefix confusion (`root-evil` beside `root`, via canonical absolute, non-canonical absolute, and relative symlinks)
  - Absolute symlink targets containing `..` after matching `canonical_root` or a symlinked `root-alias` (`<canonical_root>/../outside-abs-dd`, `<canonical_root>/sub/../../outside-abs-sub-dd`, `<root-alias>/../outside-alias-dd`)
  - Trailing slashes, dot segments, and duplicate slashes (`tslash`, `tslash/`, `tslash/.`, `./tslash`, `tslash//a`, `messy -> ./sub/./../..//outside-messy`)
  - Symlink to filesystem root (`/`, `fsroot`, `fsroot/etc/passwd`)
  - Exact `MAX_SYMLINK_HOPS` boundary: 40-hop in-root chain (`h0 -> ... -> h40`) allowed and resolves inside `canonical_root`; 41-hop chain (`h_minus1`), self-loop (`selfloop -> selfloop`), mutual loop with nested suffix (`l1/sub/file.txt`), and 10-level exponential symlink bomb (`b0 -> b1/b1 ... b10 -> ../outside-bomb`) all refused in Hebrew
  - Multi-hop climb across intermediate links (`a/b/link1 -> ../link2 -> ../../outside-climb`), missing-dir backtrack (`sub/missing/../../esc`), bounce-back (`../root/inside.txt`), regular-file + `..` escape (`reg.txt/../../outside-reg`), and non-ASCII/Hebrew symlink names (`קישור -> ../מחוץ` refused; `קישור-פנימי -> sub/קובץ.txt` allowed)
  - `knobler_workspace::files::tree` against symlinked parent (`parent-out`) and dangling symlink (`tslash`) refused with `Error::Invalid`
- Verbatim final output line: `ALL ADVERSARIAL PROBES PASSED (0 escapes, 0 outside writes)`

## 5. Defects
- None.
- Non-blocking architectural note (also noted in `REPORT.md` §7): a path-based check (`confine`) cannot prevent TOCTOU symlink swaps between `confine` and a subsequent write; closing that requires `openat`/`O_NOFOLLOW`-style I/O at write sites, which is outside T104's specified scope.

## 6. Open at requirement level
- `SEC-02`: T104 closes T93 finding NEW-1 in `knobler-workspace::confine`. Full `SEC-02` (OS-level worker confinement for filesystem roots and network egress, with 10 forbidden actions blocked and logged) is covered by T27, T65, T100, and T106.

VERDICT: PASS
