# Review T26

## Environment
Reviewer: Claude Sonnet 5.5 (implementer: codex). Worktree `task-T26`, Darwin 27.2.0, offline cargo.

## Commands and observed output
1. `cargo test --offline -p knobler-provider-sim`
   - `test ten_false_claims_provide_failing_artifacts_without_done_events ... ok`
   - `test all_seven_scenarios_replay_as_typed_events ... ok`
   - `test result: ok. 2 passed; 0 failed`
2. `shasum -a 256 crates/knobler-providers/sim/scenarios/replays.txt` -> `02cbb097...e4f9f`, matches REPORT.
3. Adversarial (scratch copy under evidence/T26/.adv, since deleted): send/cancel before start return `Invalid`; stream_events with no send emits nothing even after advancing 5 s; `u64::MAX` seed constructs fine; billing is `Included`. All passed, and the original 2 tests passed again in that copy.
4. CHECKS.txt: `ci: ok cargo test`, exit 0.

## Acceptance
- Each scenario reproducible from a seed, typed events per adapter contract: PASS. All 7 scenarios replay identically for the same seed, session identity differs by seed, events round-trip through T06's codec, and the adapter methods match docs/CONTRACTS.md. Grants are re-supplied on resume, quota is a typed event and is not retried, and crash gives `outcome_unknown`.
- ORC-07 (no provider installed): PASS for this crate. No process is launched.
- ORC-05 (10 false claims, 0 DONE): PASS at the provider boundary. Seeds 0-9 give a success claim with a "broken" artifact and no done event. Gate runner and persisted evidence belong to T31/T16 (unverified here, as the report states).

## Defects / notes (non-blocking)
- The seed affects only session and artifact ids. Timing and outcomes come from fixed scripts. This is reproducible but not seed-varied.
- Cargo.lock change is in the diff, though the report asks for regeneration at merge. Harmless.

VERDICT: PASS
