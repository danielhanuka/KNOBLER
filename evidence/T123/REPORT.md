# Report T123
1. Task T123, branch `task-T123`, base 89df444, Claude Code / Sonnet 5.5.
2. Environment: macOS (Darwin 27.2.0), `cargo`/`rustc` from rustup (see below). Built with `CARGO_TARGET_DIR` outside the worktree (the sandbox denies writes to `T123/target`).
3. Acceptance
   - Clause: integration test pairs a test peer over the TLS listener, reads PTY output in order, is refused another project's PTY, is refused `workspace.pty.write` with no grant (zero bytes reach the PTY), writes under a grant, and is refused again after expiry and after `device.revoke`.
     - Command: `cargo test -p kn --test phone_pty`
     - Output: `test phone_reads_ptys_and_types_only_under_a_bounded_grant ... ok` / `test result: ok. 1 passed; 0 failed` (about 4.6 s).
     - What it checks: list shows only the project's PTY. `line-1..3` arrive in order. Reads with project `other-p` are `not_authorized`. Reading another project's PTY id inside our project returns an error. A write with no grant is `not_authorized` and the later read lacks the marker. The phone cannot call `device.grant`. The owner's grants for a foreign PTY or for more than 3600 s fail. A 2 s grant lets the write land and echo. After 3.2 s the write is refused with no echo. A new grant followed by `device.revoke` gives a `device_revoked` refusal and no write. The event order is `issued, expired, issued, revoked`. A local-socket write needs no grant.
     - Result: pass
   - Clause: local-socket clients behave as before; `cargo test -p knoblerd -p kn` passes.
     - Command: `cargo test -p knoblerd -p kn`
     - Output: every `test result:` line is `ok` (0 failed), including `tests/workspace.rs`, `tests/daemon.rs` and `kn/tests/phone.rs`.
     - Result: pass
   - `cargo clippy -p knoblerd -p kn --all-targets`: the only warnings are in `knobler-store` and `knobler-projects` (not touched). Warnings from my files: none seen. The output was cut by `head`, so the clippy run is unverified beyond that.
4. Fixtures: none.
5. Files
   - `crates/knoblerd/src/phone.rs`: `phone_method` adds `workspace.pty.list|read|write`.
   - `crates/knoblerd/src/rpc/grants.rs` (new): grant table, `device.grant`, `device.grant.revoke`, phone PTY calls, expiry sweep, events.
   - `crates/knoblerd/src/rpc.rs`: fields, dispatch arms, sweep in `handle`, grants dropped on `device.revoke`.
   - `crates/knoblerd/src/rpc/phone.rs`: owner-only list; web sessions denied `workspace.*`.
   - `crates/knoblerd/src/main.rs`: shares the workspace service with the runtime; sweeps expiry on socket polls.
   - `crates/kn/src/main.rs`: `kn device grant|grant-revoke`, `--pty`, `--seconds`.
   - `crates/kn/tests/phone_pty.rs` (new): acceptance test.
6. Requests: no `Operation not permitted` events apart from the `target/` write noted in section 2. Contract text for the lead to add to `docs/CONTRACTS.md` (additive to the frozen version):

   ### Phone PTY channel and input grant (additive)
   **Methods a paired device may call (in addition to the existing list):**
   - `workspace.pty.list` — payload `{}`. Result `{terminals:[{id,title,pid,end,exit}]}` for the device's project only.
   - `workspace.pty.read` — payload `{id, from?, limit?}`. Result `{text,next,start,exit}` as on the local socket. `limit` is capped at 8192 bytes on the phone channel. `project_id` must equal the device's project, else `not_authorized`. A PTY id unknown in that project gives `invalid`.
   - `workspace.pty.write` — payload `{id, data}`. Allowed only under a live grant for (device, project, `id`). Otherwise `not_authorized` (Hebrew message: no typing grant) and nothing is written.
   - All other `workspace.*` methods stay local-socket only. Web sessions are refused all `workspace.*`.

   **Owner-only methods (local socket only; any device or web session gets `not_authorized`):**
   - `device.grant` — payload `{device_id, pty_id, seconds?}`. `seconds` is 1..3600 (default 300). The device must be paired, not revoked and not expired, and the PTY must exist in the project's workspace; otherwise `invalid`. Result `{expires_at}` (unix seconds). Re-issuing replaces the expiry.
   - `device.grant.revoke` — payload `{device_id, pty_id?}`. Without `pty_id`, all of the device's grants. Result `{revoked}` (count).
   - `device.revoke` also removes every grant of the revoked device (every device of the project when it revokes all) and emits `device.grant.revoked` for each.

   **Events** (entity type `grant`, entity id `pty-grant/<device_id>/<pty_id>`, payload `{grantee, pty_id, expires_at}`):
   - `device.grant.issued`
   - `device.grant.expired` — emitted when the daemon next sweeps (any command, a phone write, or a local-socket poll) after `expires_at`. Writes are refused from `expires_at` on regardless of when the event appears.
   - `device.grant.revoked`

   **Errors:** `not_authorized` for a write with no live grant, or for the wrong project. `invalid` for an unknown PTY or a bad grant request. A revoked or expired device is refused with the existing `device_revoked` or `expired` frame and the connection closes.
   Grants live in daemon memory only, because PTYs do not survive a restart.

   MEMORY: build in a task worktree needs `CARGO_TARGET_DIR` outside the worktree, because the sandbox denies writes to `<worktree>/target`.
7. Open risks: `device.grant.expired` appears with a delay if the daemon is idle. A phone with a grant on a PTY that later closes keeps the grant until it expires; writes then fail with `invalid`.
