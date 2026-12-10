# Review T52 — Antigravity CLI, Gemini 4 Neon (implementer: claude:sonnet)

Environment: macOS 27.2.1 (Darwin 27.2.0 arm64), `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`, `git version 2.56.1`, `Apple clangd version 21.0.0 (clang-2100.4.1.1)`. PTYs are available in this review environment (`pty.openpty()` succeeded).

## 1. Rebuilt from the task branch at `b678f7593f29fd86794f6b3c81064e488e2e8a29`

- Clean offline rebuild + test with PTYs required:
  ```bash
  CARGO_TARGET_DIR=/tmp/t52-review-target KNOBLER_REQUIRE_PTY=1 cargo test -p knobler-workspace -p knoblerd --offline
  ```
  Result: exit 0 (`Finished test profile [unoptimized + debuginfo] target(s) in 6.10s`; `knobler-workspace` 11 passed, `knoblerd` lib 2 passed, bin 3 passed, `tests/daemon.rs` 2 passed, `tests/workspace.rs` 3 passed / 1 ignored `real_rust_analyzer_definition`).

- Strict clippy:
  ```bash
  CARGO_TARGET_DIR=/tmp/t52-review-target cargo clippy -p knobler-workspace -p knoblerd --all-targets --offline -- -D warnings
  ```
  Result: exit 0, 0 warnings.

- Full fast CI suite with PTYs required:
  ```bash
  KNOBLER_REQUIRE_PTY=1 sh scripts/ci.sh --fast
  ```
  Result: exit 0 (`ci: PASS in 77s (--fast)`).

- Dependencies & safety: `git diff 7cdef42..HEAD -- Cargo.lock` confirms zero new external crates were added (reuses pinned `rustix = "=1.1.6"` already in workspace); `#![forbid(unsafe_code)]` holds across workspace.

## 2. Each `Accept:` clause rerun by me

### Clause 1: PTY survives client close (MAC-04)

Command:
```bash
KNOBLER_REQUIRE_PTY=1 cargo test -p knobler-workspace -p knoblerd -- --nocapture
```
Verbatim output (deciding lines):
```text
running 11 tests
test pty::tests::interactive_input_resize_and_incremental_reads ... ok
test pty::tests::runs_a_command_and_keeps_scrollback_after_exit ... ok
test pty::tests::utf8_tail_is_held_back ... ok
...
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.15s
...
running 4 tests
test real_rust_analyzer_definition ... ignored, needs rust-analyzer on PATH; run with --ignored
test language_server_broker_speaks_lsp ... ok
test terminal_and_scrollback_survive_client_close ... ok
test search_stage_hunk_and_definition_through_kcp ... ok

test result: ok. 3 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.11s
```
Additional live disconnect/reconnect probe (client 1 starts a running shell outputting before, during, and after disconnect; client 2 reconnects and reads scrollback):
```text
3A scrollback intact: True
3A pid alive after pty.close: False
3B stty size after resize: True
```
Result: **pass** (resolved the implementer's sandbox-only `unverified` gap with `KNOBLER_REQUIRE_PTY=1`).

### Clause 2: Search, stage-hunk and go-to-definition work through KCP on a real repo (MAC-08)

Command:
```bash
KNOBLER_REQUIRE_PTY=1 cargo test -p knoblerd -- --nocapture
```
Verbatim output (deciding lines):
```text
test language_server_broker_speaks_lsp ... ok
test search_stage_hunk_and_definition_through_kcp ... ok
test result: ok. 3 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.11s
```
Additional verification on the real KNOBLER repo (`/Users/owner/Developer/KNOBLER-wt/T52`) and against a real language server (`Apple clangd 21.0.0` via `workspace.lsp.configure`):
```text
3D search in real KNOBLER repo: [{'column': 23, 'line': 251, 'path': 'crates/knobler-workspace/src/pty.rs', 'text': '            let keep = incomplete_tail(&bytes);'}, ...]
3D definition in real KNOBLER repo: [{'character': 3, 'line': 309, 'path': 'crates/knobler-workspace/src/pty.rs', 'source': 'lexical'}]
3D git status on real KNOBLER repo ok: True
clangd definition: {'id': '3', 'jsonrpc': '2.0', 'result': {'locations': [{'character': 4, 'line': 0, 'path': 'helper.h', 'source': 'lsp'}]}}
clangd diagnostics: {'id': '4', 'jsonrpc': '2.0', 'result': {'diagnostics': [{'code': 'undeclared_var_use', 'message': "Use of undeclared identifier 'undeclared_sym'", 'range': {'end': {'character': 35, 'line': 0}, 'start': {'character': 21, 'line': 0}}, 'severity': 1, 'source': 'clang'}]}}
```
Note: `rust-analyzer` is still unavailable for the active rustup toolchain on this host (`error: infinite recursion detected` from rustup shim), so `real_rust_analyzer_definition` remains `unverified`; real LSP broker interoperability (Content-Length framing, `initialize`, `didOpen`/`didChange`, cross-file `textDocument/definition`, and `textDocument/publishDiagnostics`) was directly verified against real `clangd 21.0.0`.

Result: **pass**.

## 3. Scope

Command:
```bash
python3 scripts/plan.py scope T52
```
Verbatim output:
```text
15 files changed, 0 out of scope
```

## 4. Adversarial probe

All probes ran directly against the compiled `knoblerd` binary over its Unix socket (and loopback WebSocket for gateway checks):

1. **Git stage-hunk edge cases**:
   - Staged hunk 1 when hunk 0 added 10 lines (line-number shift): succeeded; staged diff contained only `+MODIFIED 38` and unstaged retained `+added 0`.
   - File without trailing newline (`\ No newline at end of file`), staged hunk 1: succeeded.
   - Hebrew + spaces path (`sub dir/שלום world.txt`): `workspace.git.status`, `workspace.git.stage_hunk`, and `workspace.search` (`query: "שונתה"`) all succeeded with accurate character columns.
2. **Real LSP (`clangd 21.0.0`) + crashing LSP**:
   - Real `clangd` resolved `compute_val` from `main.c` to `helper.h:0:4` (`source: "lsp"`) and returned `undeclared_var_use` diagnostics on `bad.c`.
   - After fixing `bad.c` on disk, an immediate `workspace.lsp.diagnostics` call returned the previous cached diagnostic; a subsequent call 0.5s later returned `[]` (see minor defect #2).
   - A crashing LSP server (`python3 -c 'import sys; sys.exit(1)'`) recovered cleanly: `workspace.lsp.definition` fell back to `"source": "lexical"`, and `workspace.lsp.diagnostics` returned a clean KCP `invalid` error.
3. **PTY stress & edge cases**:
   - Command printing before, during, and after client disconnect kept running; reconnected client saw all output (including Hebrew `START-שלום`) and `workspace.pty.close` terminated the OS process cleanly.
   - `workspace.pty.resize(45, 132)` verified via `stty size` inside the PTY (`45 132`).
   - Scrollback overflow (>1.2 MiB output): ring buffer capped at 1 MiB (`start: 151439`, `end: 1200015`), tail (`TAIL_MARKER`) intact.
   - Reopening the same root kept existing PTYs; switching a project to a new root replaced the workspace and killed the previous PTY process.
   - Calling `workspace.pty.read` with `limit: 1` on a running PTY whose next byte starts a 2-byte Hebrew character returned `{'exit': None, 'next': 0, 'start': 0, 'text': ''}` (see minor defect #1).
4. **Confinement, malformed KCP, and WebSocket isolation**:
   - All 11 escape/invalid probes (`../..`, `/etc`, symlink-to-outside across `files.tree`, `git.hunks`, `git.stage`, `lsp.definition`, `pty.start` cwd, relative `workspace.open` root, unknown method) were refused with Hebrew-prefixed KCP `invalid` (`-32602`) errors.
   - Dangling symlink pointing outside the repo did not crash `files.tree`, `files.watch`, or `search`.
   - Unknown schema major (`1.0`) was refused with `invalid`.
   - Sending `workspace.open` over an authenticated `/kcp` WebSocket was refused with `invalid` (local Unix socket only).

## 5. Defects

No blocking defects were found. Minor non-blocking issues observed for future follow-up:

1. **Minor — `crates/knobler-workspace/src/pty.rs:241-259` and `crates/knoblerd/src/workspace/mod.rs:144`**: `workspace.pty.read` clamps `limit` to `1..=READ_CHUNK`, and `incomplete_tail` holds back incomplete trailing UTF-8 bytes while the PTY is alive. Passing `limit` < 4 (e.g., `limit: 1`) when the next byte starts a multi-byte UTF-8 sequence (such as Hebrew `ש`) yields `text: ""` and `next == from` without advancing. Repro: start `/bin/sh -c "printf 'שלום'; sleep 10"` and call `workspace.pty.read` with `from: 0, limit: 1`. Fix: clamp `limit` to `>= 4`.
2. **Minor — `crates/knobler-workspace/src/lsp.rs:478-492`**: `Broker::diagnostics` checks `while !state.diagnostics.contains_key(&u)` without clearing or versioning prior diagnostics after `sync_document` sends `didChange`. Repro: call `workspace.lsp.diagnostics` on a file with a syntax error using `clangd`, fix the file, and immediately call `workspace.lsp.diagnostics` again; the first call after the edit returns the stale error until a subsequent call reads the updated publish notification.
3. **Minor — `crates/knobler-workspace/src/lib.rs:73-99`**: `confine()` walks up via `canonicalize()` until an existing ancestor is found, so a path traversing a dangling symlink pointing outside the root resolves under `root` without rejecting the symlink target. Not exploitable in T52 (no write-file API exists, and `files.rs`/`search.rs` use `symlink_metadata`), but should inspect intermediate symlinks with `symlink_metadata` before any write endpoint uses `confine()`.
4. **Minor — `crates/knoblerd/src/workspace/mod.rs:285` and `crates/knoblerd/src/main.rs:292`**: A single global `Mutex<Service>` serializes all `workspace.*` calls across projects (so a slow LSP `initialize`/`definition` call stalls `pty.write`/`pty.read` on other projects, though not the store runtime), and `local.shutdown` exits with `std::process::exit(0)` without running `Drop` on `workspace` PTYs/LSPs (relying on OS fd closure).
5. **Known documented limitation — `crates/knobler-workspace/src/pty.rs:4-7`**: PTY children run without a controlling terminal (`NOCTTY`, no `pre_exec` due to `unsafe_code = "forbid"`), so interactive job control and `SIGWINCH` delivery on resize are limited.

VERDICT: PASS
