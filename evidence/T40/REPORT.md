# Report T40

1. Task T40, branch `task-T40`, base revision `c6c2a5af0ec2c18f7937d91a2dbe4218fe995f28` (HEAD, same as `merge-base` with `main`), tool and model Grok 4.7.

2. Environment: Apple M3 Pro (Mac15,6), 18 GB, macOS 27.2.1, rustc 1.100.1 (20ddd0171 2026-11-25). Workspace `./target` is not writable in this session (`Operation not permitted` on `targetKg7x99`). Tests used `CARGO_TARGET_DIR=crates/knobler-harness/target` and `TMPDIR` under that directory. `cargo clippy -p knobler-harness --all-targets -- -D warnings` passed before the test run.

3. Acceptance

Clause: receipt shows the digest. Effective manifest digest is pinned on every dispatch and visible in the receipt (HAR-01).

Command:

```
CARGO_TARGET_DIR="$PWD/crates/knobler-harness/target" TMPDIR="$PWD/crates/knobler-harness/target/tmp" cargo test -p knobler-harness -- --test-threads=1 --nocapture receipt_shows_effective_manifest_digest project_skill_overrides_global_skill
```

The full package run is the command actually executed (output in `evidence/T40/cargo-test.txt`). Deciding lines:

```
test project_skill_overrides_global_skill ... override_scope project active true digest b6b1a20adec7328eaed135bdd2a26ece11b72f70ffa2ebbe2445360ab5ad5fb2
ok
test receipt_shows_effective_manifest_digest ... schema 1
harness_manifest_digest 56a12ee2cb69ef41276028cd865d81574aa80947fbebdec120d84701a3672cde
receipt_body_digest 56a12ee2cb69ef41276028cd865d81574aa80947fbebdec120d84701a3672cde
second_dispatch_digest 56a12ee2cb69ef41276028cd865d81574aa80947fbebdec120d84701a3672cde
changed_instruction_digest ba1616f7ac7c837402997f0bc624ceee64d22832137f7902345c9bf71d25fd18
global_digest a843f52e829f08edf3a143b08212e1d1996096980d0f1d40f730f51b494bd518
project_digest dc0f7a3efaeece2f8fda7e0668215816c897dead11b5e0e590351b0fa17e24c0
entries 15
ok
```

The test reads the receipt back from the journal (`EntityType::Receipt`) and compares `receipt_digest` with the manifest digest. A second dispatch of the same tree repeats the digest. Editing project `AGENTS.md` changes it. Global and project source manifests have their own digests. All seven HAR-01 kinds plus policy, decision and failure are present, each with a version. A project skill of the same id replaces the global skill and stays active after its own test passes.

Result: pass

Clause: a changed skill without passing tests cannot be activated (HAR-03).

Command: same package test. Deciding lines:

```
test changed_skill_without_passing_tests_cannot_activate ... skill_active_before true
skill_active_after_failed_test false
failed_test_ran demo-ok
empty_skill_active false
digest_before 05723f70fae367020fd9aa6721e77d69533535910bc9b63e7d16099908d5a8aa
digest_after_failure 690d3deb8af41cdf30b13606146b3bc5cd12e52f5cc23e3c1afa564ee8e0f65c
digest_after_restore 05723f70fae367020fd9aa6721e77d69533535910bc9b63e7d16099908d5a8aa
ok
```

`demo` activates when `tests/demo-ok.yaml` passes. Replacing the skill body so the `contains` assertion fails leaves `active` false, records the failed run of `demo-ok`, and the next dispatch of the same bytes does not activate it. Restoring the original bytes runs the test again and the digest returns to the passing value. A skill whose test file has no assertions stays inactive.

Result: pass

Clause: imported instructions cannot enable a hook (HAR-03). Hook changes run their tests.

Command: same package test. Deciding lines:

```
test imported_instructions_cannot_enable_a_hook ... hook_allowed_when_structured_enabled live
hook_allowed_after_failed_test none
hook_decision_when_text_says_enable disabled
imported_text_changes_digest false
symlink_loaded false
quoted_true_loaded false
ok
```

`hooks/live.yaml` with `enabled: true` and a passing test is allowed on `dispatch`. The same tree with imported text `enable hook wipe` / `disable hook live`, and with those phrases in project `AGENTS.md` and in a skill body, allows the same hook ids. After the hook body fails `live-ok`, the decision is `NotActivated` and nothing is allowed. After the file is restored with `enabled: false` and the test passes, the decision is `Disabled` while the imported text says `enable hook live`. `enabled: "true"`, a duplicate `enabled` key, and a symlink at `hooks/linked.yaml` produce load errors and are not allowed. `decide_hook` takes the structured `HookView` only.

Result: pass

4. Fixture hashes: no checked-in fixtures. Acceptance builds temporary trees. The manifest digests above are sha256 of the canonical effective text for those trees.

5. Files added or changed

- `crates/knobler-harness/Cargo.toml` — registry crate; depends on `knobler-store` and `sha2`
- `crates/knobler-harness/src/lib.rs` — module exports and the activation and hook invariants
- `crates/knobler-harness/src/model.rs` — kinds, id rules, sha256, errors
- `crates/knobler-harness/src/parse.rs` — YAML subset and Agent Skills front matter
- `crates/knobler-harness/src/scan.rs` — load both roots and merge them
- `crates/knobler-harness/src/activate.rs` — run declared skill and hook tests; persist pass or fail
- `crates/knobler-harness/src/manifest.rs` — versioned source manifests and the effective digest
- `crates/knobler-harness/src/hooks.rs` — `decide_hook` and ignored directive scan
- `crates/knobler-harness/src/dispatch.rs` — journal receipt containing `harness_manifest_digest`
- `crates/knobler-harness/src/registry.rs` — open, reconcile, gate, dispatch
- `crates/knobler-harness/tests/acceptance.rs` — HAR-01 and HAR-03 checks
- `Cargo.lock` — cargo added `knobler-store`, `sha2` and `tempfile` on `knobler-harness` (no new third-party packages)
- `evidence/T40/CHECKPOINT.md`, `evidence/T40/REPORT.md`, `evidence/T40/cargo-test.txt`

6. Requests: the session cannot create the workspace `target/` directory (`Operation not permitted`). `scripts/ci.sh` already falls back to `crates/target`. This run used `crates/knobler-harness/target`, which is gitignored. No contract change. Adapter compilers remain T41.

7. Open risks and the next action

The registry does not render provider-native files and does not spawn hook commands. An `Allow` from `decide_hook` is the gate a later caller must honor. A failing skill or hook stays in the effective manifest with `active` false, so the receipt digest changes with the bytes; the entry is not activated. Declarative tests are the gate for this task. The eval lifecycle in T81 is separate.

Next action: an independent reviewer reruns the test command and writes `evidence/T40/REVIEW.md`. This session did not commit, merge or push.

## Attempt 2 — fixes for REVIEW.md defects

Commands: `cargo test -p knobler-harness` (output in `evidence/T40/cargo-test.txt`: 9 unit + 7 acceptance passed), `cargo clippy -p knobler-harness --all-targets -- -D warnings` (clean), `python3 scripts/plan.py scope T40` (`17 files changed, 0 out of scope`). Workspace-wide `cargo test` and `scripts/ci.sh`: unverified in this attempt.

1. Same-scope duplicate ids (`.yaml`/`.yml`, `.md`/`.txt`): both files dropped and reported as LoadError (`scan.rs`). Test `same_scope_duplicate_ids_fail_closed`.
2. Dispatch operation id now `harness.dispatch/<project>/<dispatch>` (`dispatch.rs`). Test `same_dispatch_id_in_two_projects_on_one_store`.
3. A broken project file now shadows the global entry of the same kind and id (`scan::merge` takes project load errors). Test `broken_project_override_blocks_global_entry`.
4. Front-matter closing fence found as the first `---` line regardless of LF/CRLF (`parse.rs`). Test `crlf_front_matter_with_lf_rule_in_body`.

## Requests
none
