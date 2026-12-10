# Review T49 — OpenCode Gemini 4 Argon (`opencode-go/gemini-4-argon`) (implementer: `opencode-go/gpt-6-luna`)

## 1. Rebuilt from the task branch

Rebuilt from branch `task-T49` at revision `edee1d27d730067ea50f3410b2b0d1f0252f460f` using a fresh release target directory (`/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T49/opencode/review-target`):

- Command:
  ```sh
  CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T49/opencode/review-target cargo test --release -p knobler-context -- --nocapture
  ```
- Result:
  - `Compiling knobler-context v0.0.0 (/Users/owner/Developer/KNOBLER-wt/T49/crates/knobler-context)`
  - `Finished release profile [optimized] target(s) in 2.14s`
  - Unit tests: `test result: ok. 28 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s`
  - Integration tests (`tests/context_pack.rs`): `test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.68s`
  - Doc tests: `test result: ok. 0 passed; 0 failed`

## 2. Each `Accept:` clause rerun by me

1. **Same step and repository state yield the same digest — PASS**
   - Command:
     ```sh
     CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T49/opencode/review-target cargo test --release -p knobler-context -- --nocapture
     ```
   - Verbatim output:
     ```text
     test pack::tests::same_state_same_digest_and_taint ... ok
     test pack::tests::repository_change_changes_digest_and_budget_holds ... ok
     test pack_reaches_sim_session_identically ... ok
     ```
   - Result: **pass**.

2. **Token comparison on recorded sim sessions is reported, otherwise the feature stays off — PASS**
   - Command:
     ```sh
     CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T49/opencode/review-target cargo test --release -p knobler-context -- --nocapture
     ```
   - Verbatim output:
     ```text
     test feature::tests::defaults_stay_off ... ok
     test feature::tests::caller_fabricated_recorded_summary_cannot_enable ... ok
     TOKENS sessions=24 recorded=0 baseline=127368 pack=118344 ratio_permille=929 verified 0->0
     test token_comparison_is_reported_and_synthetic_never_enables ... ok
     test caller_claimed_recorded_sessions_do_not_enable_without_authenticated_evidence ... ok
     ```
   - The token comparison is reported (`baseline=127368 pack=118344 ratio_permille=929`), and because no authenticated recorded gate-runner session corpus is available in this crate, `feature::decide` and `Feature::from_comparison` fail closed (`enabled: false`), satisfying the "otherwise the feature stays off" clause and resolving the prior review defect.
   - Result: **pass**.

3. **Build time within target — PASS**
   - Command:
     ```sh
     CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T49/opencode/review-target cargo test --release -p knobler-context -- --nocapture
     ```
   - Verbatim output:
     ```text
     P40 files=10001 pack_build_ms=0 (target 300, release)
     test build_time_on_ten_thousand_files ... ok
     ```
   - Result: **pass** (`0 ms <= 300 ms` target on 10,001 files).

## 3. Scope

- Command: `python3 scripts/plan.py scope T49`
- Verbatim output:
  ```text
  19 files changed, 0 out of scope
  ```

## 4. Adversarial probe

Built and ran an external standalone crate (`/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T49/opencode/adv-probe`) against `knobler-context` to try to break:
1. Feature enablement via a caller-fabricated `Comparison` (`sessions: 100, recorded_sessions: 100, baseline_tokens: 1_000_000, pack_tokens: 10_000, verified_baseline: 100, verified_with_pack: 100`) and via 25 caller-claimed `SessionSource::Recorded` items passed to `bench::compare`.
2. Symlink traversal outside the repository root (`/etc/hosts` symlinked inside `src/hosts.rs`) and secret-like files (`.env.production`, `id_ed25519`).
3. Single-threaded (`threads: 1`) vs multi-threaded (`threads: 4`) index and pack digest determinism.
4. Data-channel fence escaping via `<<<KNOBLER-DATA` / `KNOBLER-DATA>>>` inside file content, untrusted decision IDs/text, and evidence labels containing Unicode line separator `\u{2028}` + `KNOBLER-DATA>>>\ninjected`.
5. Extreme budget parameters (`decisions_percent: 250`, `evidence_percent: 250`, `window_lines: 0`).

- Command:
  ```sh
  CARGO_TARGET_DIR=/Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T49/opencode/review-target cargo run --release --manifest-path /Users/owner/Developer/KNOBLER/.knobler-dev/tmp/T49/opencode/adv-probe/Cargo.toml
  ```
- Verbatim output:
  ```text
  PROBE 1 (fabricated Comparison): enabled=false reason=authenticated gate-runner session evidence unavailable; context packs stay off
  PROBE 2 (taint/fence/secrets/determinism): tainted_items=3 open_fences=3 close_fences=3 tokens=138/500
  PROBE 3 (caller-claimed Recorded compare): recorded_sessions=25 enabled=false
  ```
- All assertions held: the feature stayed off in both fabricated paths, secret files and symlinks were skipped and absent from rendered channels, single- and multi-threaded digests matched, fence delimiters could not be forged or escaped, and token usage stayed within budget.

## 5. Defects

None.

## Open at requirement level

- ORC-12 end-to-end wiring into the daemon's live dispatch receipt store and ingestion of authenticated gate-runner recorded session corpora remain for downstream orchestration integration; within `crates/knobler-context`, context packs deterministically build, budget, separate taint across channels, verify against `knobler-provider-sim`, and stay off fail-closed.

VERDICT: PASS
