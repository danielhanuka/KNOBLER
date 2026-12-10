# Report T42

1. Task T42, branch `task-T42`, base revision `bed748cadeaf838036b395539c564c244f703f0e` (HEAD and `git merge-base HEAD main`), attempt 1 tool OpenCode, model Kimi K3.1 Pro (commit `17f2e27`). Attempt 2: Claude Code, Claude Sonnet 5.5, HEAD `10ea0da`.

**Status: T42 acceptance passes; supervisor checks FAIL on a test that also fails on `main`, outside T42's paths. Merge is BLOCKED until that is fixed (section 6).**

Attempt 2 changed no file under `harness/`. It reran the commands below (all exit 0; only timings differ from the quoted attempt-1 output), refreshed the logs in `evidence/T42/`, and diagnosed `CHECKS.txt`.

**Attempt 4** (Claude Code, Claude Sonnet 5.5, HEAD `6caf924`, 2026-12-06): still BLOCKED for the same cause. No file under `harness/` changed.

- Rerun, all exit 0: `role_contracts.py check` (16 PASS lines), compiler tests (3/3), T40 probe (16 ACTIVE, 16 REFUSED, 2 passed), `cargo test -p knobler-harness` (9 + 7 passed), `shasum -a 256 -c fixtures.sha256` (96 OK), `plan.py scope T42` (0 out of scope). Logs in `evidence/T42/` are refreshed.
- Clean export of current main `a60e0e7`, `cargo test -p knobler-policy --test redact_acceptance`: 5 passed, 1 failed. `files=227 ... files_with_fp=3 ... fp_rate_files=1.3216%`, limit 1%, same three hits as in section 6. Output of the failing test is appended to `main-redact-failure.txt`.
- `ci.sh`, clippy, fmt and the workspace test run were not rerun in attempt 4 (unverified for this attempt).
- T68, which added the redaction scanner, is already ticked, so this fix needs a lead action; do not redispatch T42 until it is on main.

**Attempt 7** (Claude Code, Claude Sonnet 5.5, HEAD `c9d0382`, base `bed748c`, 2026-12-06): **BLOCKED**, same cause. No file under `harness/` changed.

- Rerun on this worktree: `python3 harness/role_contracts.py check` (OK, 16 roles); `python3 -m unittest discover -s harness/checks` (3 tests, OK); `cargo test --offline -q --manifest-path harness/probes/t40-registry/Cargo.toml -- --test-threads=1` (2 passed, 0 failed); `python3 scripts/plan.py scope T42` (114 files, 0 out of scope).
- Clean export of current main `ab04c84`, `cargo test --offline -q -p knobler-policy --test redact_acceptance`: exit 101, 5 passed, 1 failed; `files=232 files_with_fp=3 fp_rate_files=1.2931%`, limit 1%, same three hits (appended to `main-redact-failure.txt`).
- The rate is falling only because main gains files (210, 227, 232). With these three hits it would pass at 300 files; that would hide the problem, not fix it.
- Unverified this attempt: `ci.sh`, clippy, fmt, `cargo test -p knobler-harness`, fixture hashes, merge with current main.
- Request to lead: stop redispatching T42 until section 6 is resolved on main; each further attempt spends quota and cannot change the outcome.

**Attempt 8** (Claude Code, Claude Sonnet 5.5, HEAD `5fb1deb`, 2026-12-06): **BLOCKED**, same cause. No file under `harness/` changed.

- Rerun on this worktree: `python3 harness/role_contracts.py check` (16 PASS lines, `OK: 16 roles...`); `python3 -m unittest discover -s harness/checks -v` (3 tests, OK); `cargo test --offline --manifest-path harness/probes/t40-registry/Cargo.toml -- --test-threads=1` (`2 passed; 0 failed`); `python3 scripts/plan.py scope T42` (`114 files changed, 0 out of scope`).
- Clean export of current main `fdff96c`, `cargo test --offline -q -p knobler-policy --test redact_acceptance -- --nocapture`: exit 101, `5 passed; 1 failed`, `fp_rate_files=1.2931%`, same three hits (appended to `main-redact-failure.txt`). The only change since `ab04c84` is `tasks/executors.json`.
- Unverified this attempt: `ci.sh`, clippy, fmt, `cargo test -p knobler-harness`, fixture hashes, merge with current main.
- Request to lead (unchanged): fix section 6 on main before dispatching T42 again.

2. Environment: Apple M3 Pro, arm64 macOS/Darwin 27.2.0; Python 3.12.16; rustc 1.100.1 (20ddd0171 2026-11-25); cargo 1.100.1 (3acc79c0c 2026-11-05). Rust build and temporary files stayed under `harness/target`, inside the task write scope.

3. Acceptance

Clause: `each role has contract, capability set and passing test; the T40 registry refuses to activate a role whose test fails.`

Command:

```bash
python3 harness/role_contracts.py check
```

Output, verbatim:

```text
PASS MGR: contract + capability set + portable skill + contract test
PASS ARC: contract + capability set + portable skill + contract test
PASS COR: contract + capability set + portable skill + contract test
PASS APL: contract + capability set + portable skill + contract test
PASS WEB: contract + capability set + portable skill + contract test
PASS HEB: contract + capability set + portable skill + contract test
PASS SEC: contract + capability set + portable skill + contract test
PASS PRV: contract + capability set + portable skill + contract test
PASS ORC: contract + capability set + portable skill + contract test
PASS HAR: contract + capability set + portable skill + contract test
PASS QA: contract + capability set + portable skill + contract test
PASS REL: contract + capability set + portable skill + contract test
PASS INT: contract + capability set + portable skill + contract test
PASS LRN: contract + capability set + portable skill + contract test
PASS AUT: contract + capability set + portable skill + contract test
PASS RNT: contract + capability set + portable skill + contract test
OK: 16 roles, 16 capability sets, 16 portable skills and 16 exact-byte contract tests
```

The check validates the exact D-06 role inventory, names, tiers, purposes and capabilities; purpose/inputs/outputs/capability-set/required-gates/test fields; independent semantic versions; portable Agent Skills front matter; exact source copies; and test subject and assertions. Generated files are checked byte-for-byte against deterministic regeneration.

Compiler lifecycle and adversarial tests:

```bash
mkdir -p harness/target/tmp
TMPDIR="$PWD/harness/target/tmp" python3 -m unittest discover -s harness/checks -v
```

Output, verbatim:

```text
test_generation_refuses_symlink_components (test_role_contracts.RoleContractCompilerTests.test_generation_refuses_symlink_components) ... ok
test_role_and_capability_versions_are_independent (test_role_contracts.RoleContractCompilerTests.test_role_and_capability_versions_are_independent) ... ok
test_stale_projection_is_rejected (test_role_contracts.RoleContractCompilerTests.test_stale_projection_is_rejected) ... ok

----------------------------------------------------------------------
Ran 3 tests in 0.152s

OK
```

Command:

```bash
mkdir -p harness/target/tmp
CARGO_TARGET_DIR="$PWD/harness/target" TMPDIR="$PWD/harness/target/tmp" \
  cargo test --manifest-path harness/probes/t40-registry/Cargo.toml -- \
  --test-threads=1 --nocapture
```

Output, verbatim deciding lines (the other 14 `ACTIVE` lines are retained in `evidence/T42/t40-role-acceptance.txt`):

```text
running 2 tests
test every_failed_role_contract_test_refuses_activation_and_restore_recovers ... REFUSED MGR active=false reason=role-mgr-contract:contains
REFUSED ARC active=false reason=role-arc-contract:contains
REFUSED COR active=false reason=role-cor-contract:contains
REFUSED APL active=false reason=role-apl-contract:contains
REFUSED WEB active=false reason=role-web-contract:contains
REFUSED HEB active=false reason=role-heb-contract:contains
REFUSED SEC active=false reason=role-sec-contract:contains
REFUSED PRV active=false reason=role-prv-contract:contains
REFUSED ORC active=false reason=role-orc-contract:contains
REFUSED HAR active=false reason=role-har-contract:contains
REFUSED QA active=false reason=role-qa-contract:contains
REFUSED REL active=false reason=role-rel-contract:contains
REFUSED INT active=false reason=role-int-contract:contains
REFUSED LRN active=false reason=role-lrn-contract:contains
REFUSED AUT active=false reason=role-aut-contract:contains
REFUSED RNT active=false reason=role-rnt-contract:contains
PASS: all 16 roles refused a failed contract test and recovered only after restoration
ok
test every_role_contract_test_passes_and_activates ... ACTIVE MGR skill=mgr test=role-mgr-contract sha256=5c5f745082954ba9d40f6067f42adc38aa4109736febad70a12155fe269a21ce
ACTIVE ARC skill=arc test=role-arc-contract sha256=f6fdc7647660cb7a2d3c9aa1ae2e72e03944c42353c58b04b7691179469e691a
ACTIVE COR skill=cor test=role-cor-contract sha256=5db12be5b173df4ae58505b7e449565492da8a70d303bd518017ce2054691ae2
ACTIVE APL skill=apl test=role-apl-contract sha256=ec8afa44da78b3c66d0ea3f9304e7da0c6abe9b2a97bcb2fb113304cefc21c4a
ACTIVE WEB skill=web test=role-web-contract sha256=413fd0610ccdb1463f639fd3760b65e2b6246d2e2e247e823e3fb6e224b12d0c
ACTIVE HEB skill=heb test=role-heb-contract sha256=e435447a991fa5a103ca42e168d6c25df3fc6c0377a8a369d495e06a2f43c2ac
ACTIVE SEC skill=sec test=role-sec-contract sha256=637339a01a4c18fc6fa19153c44f0cabd23cf71c6ad3fb3aad8326bf8d9349d6
ACTIVE PRV skill=prv test=role-prv-contract sha256=268c8ca8d205eb17f0818907fdb35555667103193bbfede2f28fe66a9026db95
ACTIVE ORC skill=orc test=role-orc-contract sha256=c6e1a195bc9a3ebd314166e7efd95cfcfeda6653d574f404f24c1c05a2a5ef81
ACTIVE HAR skill=har test=role-har-contract sha256=e41a514fe8dee71d982beb895abebd5daa2cfd79a144ee9214bf2c798f288749
ACTIVE QA skill=qa test=role-qa-contract sha256=5125dc40c5eb0481e50c166f52f4aa0029979ae26635c42c9f5e92e1e6c9085c
ACTIVE REL skill=rel test=role-rel-contract sha256=0354440f878303f5a1bd80de17b6d53b34944cd0a2eced1d64687ec6eca4a5be
ACTIVE INT skill=int test=role-int-contract sha256=35e1bb66800a230c7d9e6c04d146b34461f013a59640a704ff613ae13d246100
ACTIVE LRN skill=lrn test=role-lrn-contract sha256=f0ff14323ce0a781b779f6bf37b50194915d3eb2a7376ac5aefe3c880d8c83c6
ACTIVE AUT skill=aut test=role-aut-contract sha256=d10d44744a81425b0963f183c2d0de3a8ffecce8474e4af3a76c8db504d35cff
ACTIVE RNT skill=rnt test=role-rnt-contract sha256=569c668242d92a457b95589d7a2a270a778e772e726097d05ea88f02bbb55880
PASS: all 16 D-06 role contract tests activated; receipt=1a017134a52062e62b0939f8397388c73bae219fa4838ae03d4eb47ddef1aa5c
ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.91s
```

This uses the actual merged T40 `Registry::dispatch`, not a mock activation implementation. The first test requires 32 effective entries (16 gated role skills + 16 tests), no load errors, 16 passing test executions, 16 active roles and a receipt digest equal to the effective manifest digest. The second test changes each role's bundled contract bytes without changing its test. For every role it requires `active == false`, a failed `contains` execution and rejection, no contamination of the other 15 roles, then reactivation and restoration of the prior digest only after the original bytes return.

Result: **pass** for both parts of the clause.

Additional regression and quality checks actually run:

```text
CARGO_TARGET_DIR="$PWD/harness/target" TMPDIR="$PWD/harness/target/tmp" cargo test -p knobler-harness -- --test-threads=1
unit tests:       test result: ok. 9 passed; 0 failed
acceptance tests: test result: ok. 7 passed; 0 failed
doc tests:        test result: ok. 0 passed; 0 failed

CARGO_TARGET_DIR="$PWD/harness/target" TMPDIR="$PWD/harness/target/tmp" cargo clippy --manifest-path harness/probes/t40-registry/Cargo.toml --all-targets -- -D warnings
Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.23s

CARGO_TARGET_DIR="$PWD/harness/target" TMPDIR="$PWD/harness/target/tmp" cargo clippy -p knobler-harness --all-targets -- -D warnings
Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.04s

cargo fmt --manifest-path harness/probes/t40-registry/Cargo.toml -- --check
(no output, exit 0)

python3 scripts/plan.py scope T42      (attempt 2)
112 files changed, 0 out of scope
```

Workspace tests, attempt 2 (`CARGO_TARGET_DIR="$PWD/harness/target" cargo test --workspace --no-fail-fast --quiet`, exit 101, full log `workspace-tests.txt`). One target fails:

```text
test result: FAILED. 5 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.77s
error: test failed, to rerun pass `-p knobler-policy --test redact_acceptance`
error: 1 target failed:
    `-p knobler-policy --test redact_acceptance`
```

So `sh scripts/ci.sh --fast` is **fail** for this branch. `ci.sh` itself was not rerun in attempt 2; its last output is `CHECKS.txt`.

The standalone probe lockfile was compared programmatically with the workspace `Cargo.lock`: `probe locked packages: 56; third-party packages not already in workspace lock: 0`. No dependency or root workspace file was edited.

4. Fixture hashes

The 96 canonical and generated role fixtures used by the tests are hashed individually in `evidence/T42/fixtures.sha256` (16 role contracts, 16 capability sets, 48 skill-bundle files and 16 tests). The aggregate command and output were:

```text
shasum -a 256 evidence/T42/fixtures.sha256
23d3bdb085bf6cb6bad2c7cf7f242c923c9eb8c85cc9e1a8de2f6c646de356e0  evidence/T42/fixtures.sha256

wc -l evidence/T42/fixtures.sha256
96 evidence/T42/fixtures.sha256
```

After the final regeneration, every hash was recomputed and compared: `fixture hash verification: 96/96 matched`; the aggregate SHA-256 above remained unchanged.

The T40 probe also prints each activated role skill's content SHA-256; those values are in the acceptance output above and full log.

5. Files added or changed

Core definitions and documentation:

- `harness/README.md` — role schemas, inventory, generation, fail-closed activation and adapter requirements
- `harness/role_contracts.py` — standard-library deterministic compiler and no-write validator/drift check
- `harness/checks/test_role_contracts.py` — independent-version, stale-output and symlink-refusal tests
- `harness/probes/t40-registry/Cargo.toml` — standalone acceptance-probe package
- `harness/probes/t40-registry/Cargo.lock` — pinned probe dependency graph; no package versions beyond the workspace lock
- `harness/probes/t40-registry/tests/activation.rs` — real T40 activation, per-role corruption/refusal and restoration tests

Canonical role contracts:

- `harness/roles/MGR.yaml` — Manager contract v1.0.0
- `harness/roles/ARC.yaml` — Architect contract v1.0.0
- `harness/roles/COR.yaml` — Core Engineer contract v1.0.0
- `harness/roles/APL.yaml` — Apple Platforms contract v1.0.0
- `harness/roles/WEB.yaml` — Web & Surface contract v1.0.0
- `harness/roles/HEB.yaml` — Hebrew UX contract v1.0.0
- `harness/roles/SEC.yaml` — Security contract v1.0.0
- `harness/roles/PRV.yaml` — Providers contract v1.0.0
- `harness/roles/ORC.yaml` — Orchestration contract v1.0.0
- `harness/roles/HAR.yaml` — Harness contract v1.0.0
- `harness/roles/QA.yaml` — Quality contract v1.0.0
- `harness/roles/REL.yaml` — Release contract v1.0.0
- `harness/roles/INT.yaml` — Integrations contract v1.0.0
- `harness/roles/LRN.yaml` — Learning contract v1.0.0
- `harness/roles/AUT.yaml` — Automation contract v1.0.0
- `harness/roles/RNT.yaml` — Runtime & Workspace contract v1.0.0

Canonical capability sets:

- `harness/capabilities/MGR.yaml` — plan, dispatch, critique, routing
- `harness/capabilities/ARC.yaml` — review, decide, document
- `harness/capabilities/COR.yaml` — implement, verify, optimize
- `harness/capabilities/APL.yaml` — implement, test, ship
- `harness/capabilities/WEB.yaml` — implement, test, ship
- `harness/capabilities/HEB.yaml` — audit, measure, fix
- `harness/capabilities/SEC.yaml` — design, verify, enforce
- `harness/capabilities/PRV.yaml` — wrap, test, fallback
- `harness/capabilities/ORC.yaml` — schedule, monitor, propose
- `harness/capabilities/HAR.yaml` — register, compile, gate
- `harness/capabilities/QA.yaml` — test, verify, measure
- `harness/capabilities/REL.yaml` — build, ship, audit
- `harness/capabilities/INT.yaml` — isolate, grant, verify
- `harness/capabilities/LRN.yaml` — evaluate, propose, promote
- `harness/capabilities/AUT.yaml` — spawn, confine, stop
- `harness/capabilities/RNT.yaml` — serve, index, watch

Generated portable Agent Skills and exact contract/capability copies (three files per role):

- `harness/skills/mgr/SKILL.md` — MGR portable skill
- `harness/skills/mgr/contract.yaml` — exact MGR contract copy bound into the T40 skill digest
- `harness/skills/mgr/capabilities.yaml` — exact MGR capability copy bound into the T40 skill digest
- `harness/skills/arc/SKILL.md` — ARC portable skill
- `harness/skills/arc/contract.yaml` — exact ARC contract copy bound into the T40 skill digest
- `harness/skills/arc/capabilities.yaml` — exact ARC capability copy bound into the T40 skill digest
- `harness/skills/cor/SKILL.md` — COR portable skill
- `harness/skills/cor/contract.yaml` — exact COR contract copy bound into the T40 skill digest
- `harness/skills/cor/capabilities.yaml` — exact COR capability copy bound into the T40 skill digest
- `harness/skills/apl/SKILL.md` — APL portable skill
- `harness/skills/apl/contract.yaml` — exact APL contract copy bound into the T40 skill digest
- `harness/skills/apl/capabilities.yaml` — exact APL capability copy bound into the T40 skill digest
- `harness/skills/web/SKILL.md` — WEB portable skill
- `harness/skills/web/contract.yaml` — exact WEB contract copy bound into the T40 skill digest
- `harness/skills/web/capabilities.yaml` — exact WEB capability copy bound into the T40 skill digest
- `harness/skills/heb/SKILL.md` — HEB portable skill
- `harness/skills/heb/contract.yaml` — exact HEB contract copy bound into the T40 skill digest
- `harness/skills/heb/capabilities.yaml` — exact HEB capability copy bound into the T40 skill digest
- `harness/skills/sec/SKILL.md` — SEC portable skill
- `harness/skills/sec/contract.yaml` — exact SEC contract copy bound into the T40 skill digest
- `harness/skills/sec/capabilities.yaml` — exact SEC capability copy bound into the T40 skill digest
- `harness/skills/prv/SKILL.md` — PRV portable skill
- `harness/skills/prv/contract.yaml` — exact PRV contract copy bound into the T40 skill digest
- `harness/skills/prv/capabilities.yaml` — exact PRV capability copy bound into the T40 skill digest
- `harness/skills/orc/SKILL.md` — ORC portable skill
- `harness/skills/orc/contract.yaml` — exact ORC contract copy bound into the T40 skill digest
- `harness/skills/orc/capabilities.yaml` — exact ORC capability copy bound into the T40 skill digest
- `harness/skills/har/SKILL.md` — HAR portable skill
- `harness/skills/har/contract.yaml` — exact HAR contract copy bound into the T40 skill digest
- `harness/skills/har/capabilities.yaml` — exact HAR capability copy bound into the T40 skill digest
- `harness/skills/qa/SKILL.md` — QA portable skill
- `harness/skills/qa/contract.yaml` — exact QA contract copy bound into the T40 skill digest
- `harness/skills/qa/capabilities.yaml` — exact QA capability copy bound into the T40 skill digest
- `harness/skills/rel/SKILL.md` — REL portable skill
- `harness/skills/rel/contract.yaml` — exact REL contract copy bound into the T40 skill digest
- `harness/skills/rel/capabilities.yaml` — exact REL capability copy bound into the T40 skill digest
- `harness/skills/int/SKILL.md` — INT portable skill
- `harness/skills/int/contract.yaml` — exact INT contract copy bound into the T40 skill digest
- `harness/skills/int/capabilities.yaml` — exact INT capability copy bound into the T40 skill digest
- `harness/skills/lrn/SKILL.md` — LRN portable skill
- `harness/skills/lrn/contract.yaml` — exact LRN contract copy bound into the T40 skill digest
- `harness/skills/lrn/capabilities.yaml` — exact LRN capability copy bound into the T40 skill digest
- `harness/skills/aut/SKILL.md` — AUT portable skill
- `harness/skills/aut/contract.yaml` — exact AUT contract copy bound into the T40 skill digest
- `harness/skills/aut/capabilities.yaml` — exact AUT capability copy bound into the T40 skill digest
- `harness/skills/rnt/SKILL.md` — RNT portable skill
- `harness/skills/rnt/contract.yaml` — exact RNT contract copy bound into the T40 skill digest
- `harness/skills/rnt/capabilities.yaml` — exact RNT capability copy bound into the T40 skill digest

Generated T40 contract tests:

- `harness/tests/role-mgr-contract.yaml` — MGR exact contract/capability and front-matter test
- `harness/tests/role-arc-contract.yaml` — ARC exact contract/capability and front-matter test
- `harness/tests/role-cor-contract.yaml` — COR exact contract/capability and front-matter test
- `harness/tests/role-apl-contract.yaml` — APL exact contract/capability and front-matter test
- `harness/tests/role-web-contract.yaml` — WEB exact contract/capability and front-matter test
- `harness/tests/role-heb-contract.yaml` — HEB exact contract/capability and front-matter test
- `harness/tests/role-sec-contract.yaml` — SEC exact contract/capability and front-matter test
- `harness/tests/role-prv-contract.yaml` — PRV exact contract/capability and front-matter test
- `harness/tests/role-orc-contract.yaml` — ORC exact contract/capability and front-matter test
- `harness/tests/role-har-contract.yaml` — HAR exact contract/capability and front-matter test
- `harness/tests/role-qa-contract.yaml` — QA exact contract/capability and front-matter test
- `harness/tests/role-rel-contract.yaml` — REL exact contract/capability and front-matter test
- `harness/tests/role-int-contract.yaml` — INT exact contract/capability and front-matter test
- `harness/tests/role-lrn-contract.yaml` — LRN exact contract/capability and front-matter test
- `harness/tests/role-aut-contract.yaml` — AUT exact contract/capability and front-matter test
- `harness/tests/role-rnt-contract.yaml` — RNT exact contract/capability and front-matter test

Evidence: `evidence/T42/CHECKPOINT.md`, this report, `role-check.txt`, `compiler-tests.txt`, `t40-role-acceptance.txt`, `t40-regression.txt`, `clippy-probe.txt`, `clippy-t40.txt` and `fixtures.sha256`.

6. Requests

**Blocking: fix `real_project_corpus_false_positive_rate_reported` on `main`** (lead, or whoever owns `crates/knobler-policy/**`).

- The test scans `crates/`, `scripts/`, `docs/`, `contracts/`, `tasks/` and four root files. T42 changes none of them: `git diff --name-only bed748c 10ea0da -- <those paths>` lists 0 files.
- On a clean `git archive` export of `main` (`0e84ec898ad1b2c13dc09e61e926672bc99d6528`) it fails too (`main-redact-failure.txt`):

```text
real-project corpus: files=210 lines=50100 bytes=1813759 files_with_fp=3 findings=3 fp_rate_files=1.4286% fp_per_1k_lines=0.0599
  fp: crates/knobler-projects/src/tests.rs:38 [url-credentials] ...
  fp: crates/knobler-providers/tests/contract.rs:308 [openai-key] ...
  fp: crates/knobler-store/src/tests.rs:369 [openai-key] ...
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.05s
```

- The limit is 1.0% of files. All three hits are in test code. Suggested direction, not tried: decide whether synthetic secrets in other crates' tests count as false positives; either leave test sources out of this corpus or build those fixture strings so they do not match. That is a decision for the owner of the test, since it changes what T68 measures.
- After the fix reaches `main`, resubmit T42; no change to `harness/` is expected.

Otherwise, no contract change, additional dependency, credential, paid service or `Operation not permitted` workaround was needed. No writes outside the task paths occurred.

Integration requirement for the supervisor/adapter dispatch path, whose code is outside T42's write scope: run `python3 harness/role_contracts.py check` as the pre-dispatch generation/drift check and consume T40's `active` flags as the role-selection decision. This is documented in `harness/README.md`. T40 does not scan the canonical `roles/` directory directly; the exact source copies inside each gated skill are the deliberate T40 binding. Adapter compilers must report any required gate they cannot enforce before dispatch.

7. Open risks and next action

The canonical-to-skill projection is deterministic and checked, but an external dispatch caller that skips the documented pre-dispatch `check` could use stale generated input after an uncompiled source edit. The integration request above is therefore required when T41/supervisor dispatch is wired. Within the checked-in consistent tree, the actual T40 registry was proven to activate all 16 roles and refuse every role after its bundled contract changed.

The standalone probe under `harness/probes/` is its own Cargo workspace, so `scripts/ci.sh` does not run it or `role_contracts.py check`; wiring both into CI is also outside T42's paths.

Next action: lead fixes the `main` test (section 6), then an independent reviewer reruns the role check, three compiler tests, T40 integration probe and T40 regression, inspects the generated-file drift check and writes `evidence/T42/REVIEW.md`. This session did not commit, merge, push, tick the ledger or submit paid work.

**Attempt 9** (Claude Code, Claude Sonnet 5.5, HEAD `e69de6b`, 2026-12-06): **BLOCKED**, same cause. No file under `harness/` changed.

- Rerun on this worktree: `python3 harness/role_contracts.py check` (16 PASS lines, `OK: 16 roles, 16 capability sets, 16 portable skills and 16 exact-byte contract tests`, exit 0); `python3 -m unittest discover -s harness/checks` (`Ran 3 tests`, `OK`); `cargo test --offline -q --manifest-path harness/probes/t40-registry/Cargo.toml -- --test-threads=1` (`2 passed; 0 failed`); `python3 scripts/plan.py scope T42` (`114 files changed, 0 out of scope`).
- `git rev-parse main` is `fdff96c2d7216f0f5feee126e72d491144bd467d`, unchanged since attempt 8, where a clean export failed the redact test. That test was not rerun.
- Unverified this attempt: redact test, `ci.sh`, clippy, fmt, `cargo test -p knobler-harness`, fixture hashes.
- Request to lead (unchanged): fix section 6 on main, then resubmit T42 for checks and review without a new implementation attempt.
