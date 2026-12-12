# Checkpoint T126 — 2026-12-10 — Codex

## Done
- Swift acceptance: traced the observed replies to the missing initial commit and the missing resume after STOP. The exact Swift patch is in REPORT.md and passed git apply --check. Five successful runs are unverified because SwiftPM was denied before test execution.
- Daemon concurrency acceptance: added concurrent_local_and_phone_approvals_record_one_dispatch in crates/knoblerd/src/rpc.rs. Formatting and diff checks passed. Test execution is unverified because Cargo could not create its target directory.
- Cargo suite acceptance: cargo test -p knoblerd exited 101 before compiling. The error is in REPORT.md.

## Next
- Lead applies the Swift fixture patch and verifies five consecutive RealDaemon runs plus the daemon suite with normal build and sandbox access.

## Decisions
- Keep the installed daemon and Ollama active. Record the Swift patch under Requests because the iOS test is outside T126 write scope.

## Open questions / blockers
- Task sandbox denies workspace-root target writes, SwiftPM build writes and nested SwiftPM sandbox application. The two integration failures are diagnosed from source; the live confirmation and broader post-record error guarantee remain open.

## How to verify what is done
- git diff --check and rustfmt --edition 2024 --check crates/knoblerd/src/rpc.rs pass.
- cargo test -p knoblerd concurrent_local_and_phone_approvals_record_one_dispatch exercises the race.
- KNOBLERD_BIN=$PWD/target/debug/knoblerd swift test --package-path apps/ios --filter RealDaemon passes five times after applying the patch and rebuilding.

## Review (Claude Sonnet 5.5)
- cargo test -p knoblerd and the new concurrent test pass. Swift RealDaemon x5 cannot run in this sandbox. REVIEW.md has VERDICT: BLOCKED.
