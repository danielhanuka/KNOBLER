# Checkpoint T26 — 2026-12-06 — Codex GPT-6
## Done
- T26 acceptance passed. The offline replay suite reproduces all seven scenarios and round-trips typed events through the KCP v0 codec.
- ORC-07 verification: the T26 tests passed offline in an isolated workspace containing only the provider crates and KCP crate, with no provider credentials or CLI required. The project-wide acceptance suites remain unverified.
- ORC-05 verification: ten seeded false claims emitted no DONE events and exposed failing artifacts. Production gate state and evidence persistence remain unverified pending T31 and T16.
## Next
- Independent review can rerun the command in REPORT.md. T31 and T16 can consume the false-success replay in their integration tests.
## Decisions
- One scripted turn per adapter instance. The scenario selects the event script and the seed sets stable session and artifact identity.
- The replay clock advances only when explicitly driven during an active turn.
## Open questions / blockers
- Production ORC-05 checks depend on T31 and T16.
## How to verify what is done
- Run the isolated `cargo test --offline` command reproduced in REPORT.md.
- review complete: PASS
