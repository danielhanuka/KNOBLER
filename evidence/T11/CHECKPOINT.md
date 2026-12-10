# Checkpoint T11 — 2026-12-06 — Claude Code, Opus 5.5 (attempt 2)
## Done
- Daemon binary `crates/knoblerd/src/main.rs`: one instance per data root (exclusive `flock` on `daemon.lock`), data root 0700 enforced (fails closed, exit 77), Unix socket 0600 under umask 077, loopback gateway on 127.0.0.1, ready line on stdout.
- Runtime `crates/knoblerd/src/rpc.rs`: KCP dispatch over T07 store (`project.create|update|get`, `events.subscribe` with exact replay), other KCP families refused with `policy_denied`, local-only `local.doctor|web_session|shutdown`, web sessions bound to one project, persisted as SHA-256 only, injected clock.
- Gateway `crates/knoblerd/src/gateway.rs`: Host allow-list (DNS rebinding → 421), Origin check (foreign/null/missing on upgrade → 403), session required on HTTP and upgrade (→ 401), duplicate Host/Origin → 400.
- `kn` CLI `crates/kn/src/main.rs`: every KCP family, `events`, `web`, `service start|stop|status|plist|install`, `doctor` in Hebrew with the next step per failure.
- LaunchAgent plist generator (`knoblerd --print-launch-agent`, `kn service plist|install`); launchd/login acceptance is T30.
- All three Accept clauses pass: `crates/kn/tests/acceptance.rs` (output `evidence/T11/acceptance-output.txt`).
- Notices: `crates/knoblerd/THIRD_PARTY.md`.
## Next
- Nothing; REPORT.md written. Reviewer reruns the commands below.
## Decisions
- Root `Cargo.lock` and `target/` are not writable in the sandbox, so checks run in `evidence/T11/.verify` (copied `Cargo.toml` + `Cargo.lock`, `crates` is a symlink to the real `crates/`). Attempt 1's full source copy there was replaced by the symlink.
- `from_seq` = last applied sequence (contract schema + kcp-mock); replay is strictly after it.
- Web token transport: `Authorization: Bearer`, `?token=` (sets an HttpOnly SameSite=Strict cookie on `GET /`) or the cookie. Tokens stay valid across daemon restarts (only hashes on disk, 12 h TTL).
- Error codes match kcp-mock: stale -32001, snapshot -32002, not_authorized -32003, invalid -32602, others -32000.
## Open questions / blockers
- none
## How to verify what is done
- `cd evidence/T11/.verify && CARGO_TARGET_DIR=$PWD/target cargo build --offline -p knoblerd && CARGO_TARGET_DIR=$PWD/target cargo test --offline -p knoblerd -p kn -- --nocapture` -> all tests ok, acceptance test prints each probe status
review done: PASS
