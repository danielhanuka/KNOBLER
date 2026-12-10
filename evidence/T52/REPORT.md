# Report T52
1. Task T52, branch `task-T52`, base 7cdef42, Claude Code / Sonnet 5.5.
2. Environment: macOS (Darwin 27.2.0), cargo 1.100.1, CARGO_TARGET_DIR=/tmp/t52-target (default target dir is write-denied by the sandbox).

3. Acceptance
- **Search, stage-hunk and go-to-definition work through KCP on a real repo.**
  - `cargo test -p knoblerd --offline --test workspace`
  - `test search_stage_hunk_and_definition_through_kcp ... ok`; `test language_server_broker_speaks_lsp ... ok` (daemon binary, Unix socket, temp git repo; stages hunk 2 of 2 and checks `git diff --cached`)
  - result: **pass**, with two limits: definition against a real language server is **unverified** (rust-analyzer not installed: `rust-analyzer is unavailable for the active toolchain`; `real_rust_analyzer_definition` is `#[ignore]`d and failed here for that reason). The LSP path is proven against a protocol-faithful fake stdio server (Content-Length framing, initialize, didOpen, definition, publishDiagnostics); the lexical fallback is proven on the real repo.
- **PTY survives client close** (MAC-04).
  - `cargo test -p knoblerd --offline --test workspace terminal`
  - test returned ok but **skipped**: stderr `SKIPPED (unverified)`; with `KNOBLER_REQUIRE_PTY=1` it fails with "no pseudo-terminal can be allocated"; `python3 -c 'import pty; pty.openpty()'` -> `out of pty devices` in this sandbox.
  - result: **unverified**. PTY manager unit tests (echo/exit code, cat with Hebrew input, resize, incremental read, close) also skipped here. Run outside the sandbox with `KNOBLER_REQUIRE_PTY=1`.
- Other: `cargo test -p knobler-workspace -p knoblerd -p kn` -> 11 + 2 + 3 + 2 + 3 pass, kn acceptance 1 pass; `cargo clippy --all-targets` 0 warnings; `plan.py scope T52` -> 0 out of scope.

4. Fixtures: none.
5. Files
- crates/knobler-workspace/src/{lib,pty,files,search,git,lsp}.rs, Cargo.toml: services (rustix pty/termios, system git).
- crates/knoblerd/src/workspace/mod.rs: KCP `workspace.{open,pty.*,files.tree|watch,search,git.status|hunks|stage_hunk|stage|unstage,lsp.configure|definition|diagnostics}` and `intercept`.
- crates/knoblerd/src/main.rs, Cargo.toml: module + dependency + interception in `serve_unix`.
- crates/knoblerd/tests/workspace.rs: acceptance tests. Cargo.lock changed by cargo (lockfile regenerated at merge).

6. Requests
- `Operation not permitted`: editing crates/knoblerd/src/rpc.rs (outside paths) -> worked around only by an in-scope interceptor in main.rs, not by writing it. The web gateway (gateway.rs) does not route `workspace.*`, which is intended (local only); the v0 `public_method` list in rpc.rs does not know the family, so a later task may want to add `workspace` there and a schema entry in docs/CONTRACTS.md.
- Sandbox forbids pseudo-terminals (see above).
- MEMORY: PTY tests need an unsandboxed run; use KNOBLER_REQUIRE_PTY=1 so a skip cannot pass silently.

7. Open risks: errors map to kind `invalid` with the English detail isolated in the Hebrew message; no controlling terminal for PTY children (no job control); `workspace.open` takes any absolute directory from the local owner; file watch is polling; LSP requests hold only the workspace lock, not the store.
