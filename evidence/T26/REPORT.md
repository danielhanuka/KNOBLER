# Report T26

## Task and environment

- Deterministic sim provider, attempt 1 on `task-T26`, base `9981ebeaf96e69103ad8b25c0482df4dd5fa5a9c`. Implementer: Codex GPT-6.
- Mac15,6 (arm64), macOS 27.2.1, Darwin 27.2.0. Rust `rustc 1.100.1 (20ddd0171 2026-11-25)`, Cargo `cargo 1.100.1 (3acc79c0c 2026-11-05)`.

## Verification command

This isolated copy uses the workspace settings and keeps build artifacts and the generated lockfile inside the task's writable area. Cargo runs offline with a minimal environment.

```sh
SIM_REPLAY_WORKSPACE="$(mktemp -d "$PWD/evidence/T26/.verify.XXXXXX")" &&
trap 'rm -r -- "$SIM_REPLAY_WORKSPACE"' EXIT &&
mkdir -p "$SIM_REPLAY_WORKSPACE/crates" &&
cp Cargo.toml "$SIM_REPLAY_WORKSPACE/" &&
cp -R crates/knobler-proto crates/knobler-providers "$SIM_REPLAY_WORKSPACE/crates/" &&
env -i TMPDIR="$SIM_REPLAY_WORKSPACE" PATH="$(dirname "$(command -v rustc)"):/usr/bin:/bin" cargo test --offline --manifest-path "$SIM_REPLAY_WORKSPACE/Cargo.toml" -p knobler-provider-sim
```

## Acceptance

### Each scenario is reproducible from a seed and emits typed events per the adapter contract

Command: verification command above. Verbatim deciding output:

```text
test all_seven_scenarios_replay_as_typed_events ... ok
```

Result: pass. The test exercises all seven scenarios, compares two complete replays with the same seed, checks session identity varies by seed, and round-trips every event with T06's codec. It checks virtual stream boundaries, fresh resume grants, quota details and terminal behavior, and preservation of the simulated artifact after a crash.

### ORC-07 — All acceptance suites pass with no real provider installed

Command: verification command above. Verbatim deciding output:

```text
running 2 tests
test ten_false_claims_provide_failing_artifacts_without_done_events ... ok
test all_seven_scenarios_replay_as_typed_events ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

Result: pass for the T26 replay suite, which launches no provider process. Project-wide acceptance suites and running on a host with every real binary uninstalled are unverified.

### ORC-05 — 10 seeded false-success claims produce 0 DONE; failing fixture blocks completion and saves evidence

Command: verification command above. Verbatim deciding output:

```text
test ten_false_claims_provide_failing_artifacts_without_done_events ... ok
```

Result: pass at the provider boundary. Every seed in 0–9 produces the same success claim as the passing control, a broken artifact, and zero DONE events. Production DONE state, blocking completion, and persisted failure evidence are unverified; T31 owns the gate runner and T16 owns the independent auditor fixture.

## Fixture hash

- `scenarios/replays.txt`: SHA-256 `02cbb097a40ee7c2601b1a1259a77008d4a3bb715383ac3fcb80cf1e9b8e4f9f`.

## Files

- `crates/knobler-providers/sim/Cargo.toml` uses the in-tree KCP crate.
- `crates/knobler-providers/sim/src/lib.rs` implements the adapter, its virtual clock, and the simulated artifact.
- `crates/knobler-providers/sim/scenarios/replays.txt` scripts the seven replays.
- `crates/knobler-providers/sim/tests/replay.rs` verifies replay behavior and the ten false claims.
- `evidence/T26/CHECKPOINT.md` records progress and handoff.
- `evidence/T26/REPORT.md` records acceptance evidence.

## Requests

- Regenerate the workspace lockfile at merge to record the existing in-tree dependency.
- The default macOS temp directory returned `Operation not permitted` for both `mktemp` and rustdoc. The successful run used scratch space under `evidence/T26/`.

## Open risks and next action

- The simulator runs one scripted turn per instance. The seed supplies session and artifact identity while the selected script determines timing and outcomes.
- The crash artifact is simulated in memory. Tests for filesystem persistence and daemon-level recovery belong at the integration boundary.
- Independent review should rerun the replay suite. T31 and T16 should replay the false-success fixture through the production gates.
